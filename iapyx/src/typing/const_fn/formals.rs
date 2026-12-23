//! Resolve the argument types of a constant function before binding actual values.
//! The ports and the declarations of a non-ANSI body are read in source order,
//! each with what the body declares above it (IEEE 1364-2005 clause 10, IEEE
//! 1800-2017 §13.3). A direction and its completing declaration can be
//! separated by declarations that query the types of other arguments.

use std::collections::{BTreeMap, HashMap, HashSet};

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::{TextRange, TextSize};
use iapyx_syntax::{SyntaxKind, SyntaxNode};
use iapyx_value::Sign;

use super::{validate, Evaluator, Frame, FrameMode, Local, SignatureNames, SignatureScope};
use crate::typing::data_type::DataType;
use crate::typing::declaration::name_range;
use crate::typing::scope::{identifier_key, Binding, Resolver};

pub(super) fn resolve(
    evaluator: &mut Evaluator<'_>,
    function: &ast::FunctionDecl,
    ports: &[ast::TfPort],
    declaring_scope: &dyn Resolver,
    range: TextRange,
) -> Option<Vec<Option<DataType>>> {
    let mut signature = FormalTypes::new(evaluator, function, ports);
    // The ports of a header stand above the whole body.
    signature.read_ready(evaluator, declaring_scope)?;
    if signature.unresolved() {
        signature.read_body(evaluator, function, declaring_scope, range)?;
    }
    Some(
        signature
            .formals
            .into_iter()
            .map(|formal| formal.ty)
            .collect(),
    )
}

/// The written base (inherited by a comma continuation) and the final
/// argument type are distinct: only the latter includes a body completion.
struct Formal<'a> {
    port: &'a ast::TfPort,
    base: Option<(DataType, bool)>,
    completion: Option<(ast::VarDecl, ast::DeclItem)>,
    body_type: Option<DataType>,
    ty: Option<DataType>,
    /// Whether the frame of the body holds the argument, and then whether
    /// it holds the final type.
    bound: Option<bool>,
}

impl Formal<'_> {
    fn finish(
        &mut self,
        signature: &mut Evaluator<'_>,
        header: Option<&SyntaxNode>,
        item: Option<&ast::DeclItem>,
    ) -> Option<()> {
        let Some((base, implicit)) = &self.base else {
            return Some(());
        };
        let Some((_, var)) = &self.completion else {
            self.ty =
                Some(item.map_or_else(|| base.clone(), |i| signature.with_dimensions(base, i)));
            return Some(());
        };
        let in_header = header.is_some_and(|h| {
            h.text_range()
                .contains(self.port.syntax().text_range().start)
        });
        let unpacked = item.is_some_and(|i| i.unpacked_dimensions().next().is_some());
        if *implicit && !in_header && !unpacked {
            let Some(ty) = self.body_type.take() else {
                return Some(());
            };
            if ty == DataType::Error || *base == DataType::Error {
                return None;
            }
            if compatible_port_range(base, &ty) {
                self.ty = Some(if base.sign() == Some(Sign::Signed) {
                    ty.with_sign(Sign::Signed)
                } else {
                    ty
                });
                return Some(());
            }
        }
        signature.invalid_function_body(validate::declared_twice(
            var.name()?,
            name_range(var.syntax()),
        ));
        None
    }
}

struct FormalTypes<'a> {
    formals: Vec<Formal<'a>>,
    by_name: BTreeMap<&'a str, usize>,
    header: Option<SyntaxNode>,
    /// What the body declares above the item being read, and its arguments.
    frame: Frame<'a>,
    /// Where the body first declares each name of the frame.
    declared: BTreeMap<String, TextSize>,
    /// The end of the last port declaration read from the body.
    reached: TextSize,
}

impl<'a> FormalTypes<'a> {
    fn new(
        evaluator: &Evaluator<'a>,
        function: &ast::FunctionDecl,
        ports: &'a [ast::TfPort],
    ) -> Self {
        let mut formals: Vec<_> = ports
            .iter()
            .map(|port| Formal {
                port,
                base: None,
                completion: None,
                body_type: None,
                ty: None,
                bound: None,
            })
            .collect();
        let by_name: BTreeMap<_, _> = ports
            .iter()
            .enumerate()
            .filter_map(|(i, p)| Some((identifier_key(p.name()?), i)))
            .collect();
        for item in function.items() {
            if let ast::Item::Var(decl) = ast::Item::from_node(item) {
                for var in decl.names() {
                    if let Some(i) = var.name().and_then(|n| by_name.get(identifier_key(n))) {
                        formals[*i]
                            .completion
                            .get_or_insert_with(|| (decl.clone(), var));
                    }
                }
            }
        }
        Self {
            formals,
            by_name,
            header: function.syntax().child_node(SyntaxKind::ARG_LIST),
            frame: Frame::declarations(evaluator.scope, function, FrameMode::Signature),
            declared: BTreeMap::new(),
            reached: TextSize::default(),
        }
    }

    fn unresolved(&self) -> bool {
        self.formals
            .iter()
            .any(|f| f.port.name().is_some() && f.ty.is_none())
    }

    /// Read every direction the walk of the body has reached whose earlier
    /// arguments have their final types. A port written after a pending one
    /// can already be in scope when a declaration of the body needs it (IEEE
    /// 1800-2017 §13.4). A port that waited still reads the names declared
    /// above it alone, whatever the walk has bound since.
    fn read_ready(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        declaring: &dyn Resolver,
    ) -> Option<()> {
        let mut earlier = BTreeMap::new();
        let mut pending = HashSet::new();
        let mut previous = Some((DataType::logic(), true));
        for formal in &mut self.formals {
            let port = formal.port;
            let start = port.syntax().text_range().start;
            if self.header.is_none() && start >= self.reached {
                break;
            }
            let Some(name) = port.name().map(identifier_key) else {
                continue;
            };
            let item = port
                .syntax()
                .child_node(SyntaxKind::DECL_ITEM)
                .and_then(ast::DeclItem::cast);
            let names = if self.header.is_some() {
                SignatureNames::Arguments(&earlier)
            } else {
                SignatureNames::Body {
                    locals: self.frame.bindings.get_mut(),
                    above: Some((&self.declared, start)),
                }
            };
            let scope = SignatureScope {
                parent: declaring,
                names,
                values: None,
                // An argument gives its type alone. The frame of the body
                // holds no value but those of its parameters.
                constant_call: self.header.is_some(),
                default: None,
            };
            let mut signature = evaluator.in_scope(&scope);
            if formal.base.is_none() {
                if !pending.is_empty()
                    && type_names(port.syntax(), item.as_ref())
                        .any(|name| pending.contains(identifier_key(&name)))
                {
                    previous = None;
                } else if let Some(base) = signature.port_base_type(port) {
                    previous = Some(base);
                }
                formal.base.clone_from(&previous);
            } else {
                previous.clone_from(&formal.base);
            }
            if formal.ty.is_none() {
                formal.finish(&mut signature, self.header.as_ref(), item.as_ref())?;
            }
            if formal.ty == Some(DataType::Error) {
                return None;
            }
            if formal.bound != Some(formal.ty.is_some()) {
                formal.bound = Some(formal.ty.is_some());
                self.frame.bind_argument_type(name, formal.ty.as_ref());
                self.declared.entry(name.to_owned()).or_insert(start);
            }
            if let Some(ty) = &formal.ty {
                earlier.insert(name.to_owned(), Binding::variable(ty.clone()));
            } else {
                pending.insert(name);
            }
        }
        Some(())
    }

    /// Whether the type of each port is known where the port stands: no
    /// declaration of the body completes it, and its type names no argument
    /// that waits for one.
    fn known_at_port(&self) -> Vec<bool> {
        let mut waiting = HashSet::new();
        let mut base_known = true;
        self.formals
            .iter()
            .map(|formal| {
                let port = formal.port.syntax();
                let item = port
                    .child_node(SyntaxKind::DECL_ITEM)
                    .and_then(ast::DeclItem::cast);
                let names_waiting = type_names(port, item.as_ref())
                    .any(|name| waiting.contains(identifier_key(&name)));
                // A comma continuation inherits the type before it.
                base_known = !names_waiting && (base_known || formal.port.direction().is_some());
                let known = base_known && formal.completion.is_none();
                if let Some(name) = formal.port.name().filter(|_| !known) {
                    waiting.insert(identifier_key(name));
                }
                known
            })
            .collect()
    }

    /// Group completions by the earliest body item at which the names in
    /// their types have the same meaning as at the written declaration.
    /// A type that needs another unfinished port stays at the declaration.
    fn completion_schedule(&self, items: &[SyntaxNode]) -> BTreeMap<usize, Vec<usize>> {
        let known = self.known_at_port();
        let mut declared = HashMap::new();
        let mut after_enum_range = 0;
        let mut schedule = BTreeMap::<usize, Vec<usize>>::new();
        for (position, item) in items.iter().enumerate() {
            for part in item.descendants() {
                if part.kind() == SyntaxKind::NAME {
                    if let Some(name) = part.first_token_text() {
                        declared.insert(identifier_key(name).to_owned(), position + 1);
                    }
                } else if ast::EnumName::cast(part).is_some_and(|member| member.range().is_some()) {
                    // An enum range declares names beyond its written identifier.
                    after_enum_range = position + 1;
                }
            }
            let ast::Item::Var(decl) = ast::Item::from_node(item.clone()) else {
                continue;
            };
            for var in decl.names() {
                let Some(&index) = var.name().and_then(|n| self.by_name.get(identifier_key(n)))
                else {
                    continue;
                };
                let mut after = 0;
                for name in type_names(decl.syntax(), Some(&var)) {
                    let key = identifier_key(&name);
                    if self.by_name.get(key).is_some_and(|&i| !known[i]) {
                        after = position + 1;
                        break;
                    }
                    after = after
                        .max(*declared.get(key).unwrap_or(&0))
                        .max(after_enum_range);
                }
                if after <= position {
                    schedule.entry(after).or_default().push(index);
                }
            }
        }
        schedule
    }

    /// Walk the body until every argument has its type.
    fn read_body(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        function: &ast::FunctionDecl,
        declaring: &dyn Resolver,
        range: TextRange,
    ) -> Option<()> {
        let items: Vec<_> = function.items().collect();
        let mut ahead = self.completion_schedule(&items);
        for (position, item) in items.into_iter().enumerate() {
            for index in ahead.remove(&position).unwrap_or_default() {
                self.read_completion(evaluator, index, range)?;
            }
            if item.child_node(SyntaxKind::TF_PORT).is_some() {
                self.reached = item.text_range().end;
            }
            self.read_ready(evaluator, declaring)?;
            if !self.unresolved() {
                return Some(());
            }
            let start = item.text_range().start;
            self.frame.shadowed.push(Vec::new());
            let read = evaluator.one_call_deep(range, |evaluator| {
                self.read_item(evaluator, ast::Item::from_node(item))
            });
            for (name, _) in self.frame.shadowed.pop().unwrap_or_default() {
                self.declared.entry(name).or_insert(start);
            }
            read?;
            self.read_ready(evaluator, declaring)?;
            if !self.unresolved() {
                return Some(());
            }
        }
        evaluator.diags.error(
            function.syntax().text_range(),
            "could not resolve the types of the function arguments",
        );
        None
    }

    /// Read the declaration that completes an argument, with what the frame
    /// holds.
    fn read_completion(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        index: usize,
        range: TextRange,
    ) -> Option<()> {
        let formal = &mut self.formals[index];
        let (decl, var) = formal.completion.as_ref()?;
        let ty = evaluator.one_call_deep(range, |evaluator| {
            Some(self.frame.read_declarations(evaluator, |inner| {
                let base = inner.type_in(decl.syntax()).unwrap_or_else(DataType::logic);
                inner.with_dimensions(&base, var)
            }))
        })?;
        if ty == DataType::Error {
            return None;
        }
        formal.body_type = Some(ty);
        Some(())
    }

    /// Bind only what a declaration after `item` can read: parameter values,
    /// the names of a typedef and variable types. Variable declaration
    /// assignments run with the body.
    fn read_item(&mut self, evaluator: &mut Evaluator<'_>, item: ast::Item) -> Option<()> {
        let frame = &mut self.frame;
        match item {
            ast::Item::Param(decl) => frame
                .declare_parameters(evaluator, &decl, FrameMode::Signature)
                .ok()?,
            ast::Item::Typedef(decl) => frame.declare_typedef(evaluator, &decl).ok()?,
            ast::Item::Var(decl) => {
                let base = frame.variable_type(evaluator, &decl)?;
                for var in decl.names() {
                    let Some(name) = var.name().map(identifier_key) else {
                        continue;
                    };
                    let waiting = self
                        .by_name
                        .get(name)
                        .map(|&index| &mut self.formals[index])
                        .filter(|formal| formal.ty.is_none() && formal.body_type.is_none());
                    let unbound = frame.declared(name).is_none();
                    if waiting.is_none() && !unbound {
                        continue;
                    }
                    let ty = frame
                        .read_declarations(evaluator, |inner| inner.with_dimensions(&base, &var));
                    if unbound {
                        frame.bind_argument_type(name, Some(&ty));
                    }
                    if let Some(formal) = waiting {
                        formal.body_type = Some(ty);
                    }
                }
            }
            _ => {}
        }
        Some(())
    }
}

/// References in the shared type and the unpacked dimensions of this
/// declarator. An initializer or a default is not part of the type.
fn type_names(node: &SyntaxNode, item: Option<&ast::DeclItem>) -> impl Iterator<Item = String> {
    let dimensions = item
        .cloned()
        .into_iter()
        .flat_map(|i| i.unpacked_dimensions());
    node.children()
        .filter(|part| {
            !matches!(
                part.kind(),
                SyntaxKind::DECL_ITEM | SyntaxKind::EXPR | SyntaxKind::ATTRIBUTE
            )
        })
        .chain(dimensions)
        .flat_map(|part| part.descendants())
        .filter(|node| node.kind() == SyntaxKind::PATH_NAME)
        .filter_map(|node| node.first_token_text().map(str::to_owned))
}

/// A non-ANSI port with an implicit data type can be completed by a
/// separate variable declaration. Its written packed bounds must agree
/// with those on the variable (IEEE 1364-2005 §10.3.1, §12.3.3).
fn compatible_port_range(port: &DataType, body: &DataType) -> bool {
    let DataType::Vector(port) = port else {
        return false;
    };
    port.dims.is_empty()
        || matches!(body, DataType::Vector(var) if var.element.width() == 1 && var.dims == port.dims)
}

impl Frame<'_> {
    /// A direction is visible at its declaration, including while waiting
    /// for the declaration that gives an argument its final type.
    fn bind_argument_type(&mut self, name: &str, ty: Option<&DataType>) {
        let ty = ty.cloned().unwrap_or(DataType::Error);
        self.bind(name, Local::Variable(Binding::variable(ty), None));
    }
}
