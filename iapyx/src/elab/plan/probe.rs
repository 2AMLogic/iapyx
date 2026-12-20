//! The `$display` probes of a design's processes, as the reference simulators
//! print them: what the differential test compares the hierarchy against.
//!
//! A probe is a `$display` whose format holds `%m` (IEEE 1364-2005 §17.1.1.2),
//! text, and `%0d` for the arguments that follow. Elaboration evaluates each
//! argument in the scope the process stands in, so a probe prints the path of
//! its scope and the parameters and the specparams it names, `top.u0 P=7`.
//!
//! Name resolution reads a constant from a finished plan through
//! [`Plan::constant`]: the size of a dimension of an array of interface ports
//! and of the array connected to it (IEEE 1800 §23.3.3.5) is the value of a
//! constant expression written in a scope the plan elaborates, so the plan
//! gives it, per instance.

use crate::design::{Design, ObjectId};
use crate::elab::{Elaborated, ProceduralBlocks};
use iapyx_syntax::ast::AstNode;
use iapyx_syntax::SyntaxKind::{
    BLOCK_ITEM, CALL, DECL_ITEM, EVENT_DECL, FOR_SPEC, FOR_STMT, NAME, PARAM_ASSIGN, PARAM_DECL,
    PATH_EXPR, PATH_NAME, SELECT, UNPACKED_DIMENSION, VAR_DECL,
};
use iapyx_syntax::{SyntaxNode, SyntaxToken, TextRange};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;

use super::eval::{self, Constant, Constants, TypedExpression};
use super::hierarchy::const_fn::{self, Declaration};
use super::value::Value;
use super::{
    evaluate_literal_resolved, expression_resolved, render_path, selection_resolved, Plan, ScopeId,
    Site,
};
use crate::typing::data_type::DataType;

impl Plan {
    /// Every probe of the design, one line each, in the order of the scopes.
    /// `Err` names the first probe elaboration cannot print.
    pub fn probe_lines(&self) -> Result<Vec<String>, String> {
        let lowered = OnceCell::new();
        let mut lines = Vec::new();
        for scope in self.scopes() {
            for process in &self.scopes[scope].processes {
                let scoped_blocks: Vec<_> = super::blocks::scoped_blocks(process).collect();
                for call in process.descendants().filter(|node| node.kind() == CALL) {
                    let call = iapyx_syntax::ast::Call::from_syntax(call.clone());
                    let Some(callee) = call.callee() else {
                        continue;
                    };
                    if !callee.is_system() || callee.name() != Some("$display") {
                        continue;
                    }
                    let Some(args) = call.args() else {
                        continue;
                    };
                    let mut arguments = args.exprs();
                    // What the blocks and the `for` headers around the call
                    // declare, innermost first: a name they declare hides
                    // the one of the module (IEEE 1800 §6.20, §23.9).
                    let at = call.syntax().text_range();
                    let around: Vec<_> = scoped_blocks
                        .iter()
                        .filter(|(block, _)| block.text_range().cover(at) == block.text_range())
                        .collect();
                    let mut blocks = Vec::new();
                    for (block, label) in &around {
                        if let Some(name) = label.as_ref().and_then(SyntaxNode::first_token_text) {
                            let (_, blocks_by_site) =
                                lowered.get_or_init(|| super::super::lower(self));
                            if let Some(n) = blocks_by_site
                                .get(&(scope, block.text_range()))
                                .and_then(|block| block.segment)
                            {
                                blocks.push(format!("unnamedblk{n}"));
                            }
                            blocks.push(name.to_owned());
                        }
                    }
                    let mut locals = Vec::new();
                    for (block, _) in around.into_iter().rev() {
                        let decls = if block.kind() == FOR_STMT {
                            block
                                .child_node(FOR_SPEC)
                                .into_iter()
                                .flat_map(|spec| spec.child_nodes(VAR_DECL))
                                .collect::<Vec<_>>()
                        } else {
                            block
                                .child_nodes(BLOCK_ITEM)
                                .filter_map(|item| item.children().next())
                                .filter(|decl| {
                                    matches!(decl.kind(), VAR_DECL | EVENT_DECL | PARAM_DECL)
                                })
                                .collect()
                        };
                        locals.extend(
                            decls
                                .into_iter()
                                .chain(super::block_names(block))
                                .map(|decl| (block.text_range(), decl)),
                        );
                    }
                    let mut cx = Probe {
                        design: self,
                        scope,
                        blocks,
                        locals,
                        reference: super::loc(self.scopes[scope].file, at),
                        lowered: &lowered,
                        variable_types: RefCell::default(),
                        errors: Vec::new(),
                    };
                    let Some(format) = arguments.next().and_then(|argument| {
                        argument.string().map(|token| cx.format(token.text()))
                    }) else {
                        continue;
                    };
                    // A probe line is text, so a byte that is not UTF-8 is
                    // written as the replacement character.
                    let format = String::from_utf8_lossy(&format);
                    if !format.contains("%m") {
                        continue;
                    }
                    let line = expand(&mut cx, call.syntax(), &format, arguments);
                    if let Some(error) = cx.errors.into_iter().next() {
                        return Err(error);
                    }
                    if let Some(line) = line {
                        lines.push(line);
                    }
                }
            }
        }
        Ok(lines)
    }
}

/// Reads a format of `%m`, `%0d`, `%%` and text.
fn expand(
    cx: &mut Probe<'_>,
    call: &SyntaxNode,
    format: &str,
    mut arguments: impl Iterator<Item = iapyx_syntax::ast::Expr>,
) -> Option<String> {
    let mut out = String::new();
    let mut characters = format.chars();
    while let Some(character) = characters.next() {
        if character != '%' {
            out.push(character);
            continue;
        }
        match characters.next() {
            Some('m') => out.push_str(&cx.display_path()),
            Some('0') if characters.next() == Some('d') => match arguments.next() {
                Some(argument) => out.push_str(&cx.value(call, argument)?.format_decimal()),
                None => {
                    cx.errors
                        .push("a probe format with more `%0d` than arguments".to_owned());
                    return None;
                }
            },
            Some('%') => out.push('%'),
            Some(other) => {
                cx.errors.push(format!(
                    "a probe format with the unsupported specifier `%{other}`"
                ));
                return None;
            }
            None => {
                cx.errors.push("a probe format that ends in `%`".to_owned());
                return None;
            }
        }
    }
    Some(out)
}

struct Probe<'a> {
    design: &'a Plan,
    scope: ScopeId,
    /// The named blocks that enclose the call, outermost first.
    blocks: Vec<String>,
    /// Variables, events and block labels of the blocks and `for` headers
    /// that enclose the call, innermost first.
    locals: Vec<(TextRange, SyntaxNode)>,
    /// Source order applies in a procedural scope, as in expression lowering.
    reference: crate::design::Loc,
    lowered: &'a OnceCell<(Elaborated, ProceduralBlocks)>,
    /// A syntax-only variable's bounds can refer to earlier block variables.
    /// Resolve each declaration once during this probe.
    variable_types: RefCell<HashMap<TextRange, DataType>>,
    errors: Vec<String>,
}

enum Local {
    Block,
    Object {
        block: TextRange,
        decl: SyntaxNode,
        item: SyntaxNode,
    },
}

impl Probe<'_> {
    /// The declaration of `name` in the blocks around the call, when one
    /// declares it.
    fn local(&self, name: &str, at: usize) -> Option<Local> {
        let name = super::simple_name(name);
        self.locals.iter().find_map(|(block, decl)| {
            if block.start.as_usize() > at {
                return None;
            }
            if decl.kind() == NAME {
                return decl
                    .first_token_text()
                    .filter(|text| super::simple_name(text) == name)
                    .map(|_| Local::Block);
            }
            decl.child_nodes(DECL_ITEM)
                .chain(decl.child_nodes(PARAM_ASSIGN))
                .find(|item| {
                    item.text_range().end.as_usize() <= at
                        && item
                            .child_text(NAME)
                            .is_some_and(|declared| super::simple_name(declared) == name)
                })
                .map(|item| Local::Object {
                    block: *block,
                    decl: decl.clone(),
                    item,
                })
        })
    }

    /// The object lowered for a block declaration in this instance.
    fn lowered_object(&self, block: TextRange, name: &str) -> Option<(&Design, ObjectId)> {
        let (elaborated, blocks) = self
            .lowered
            .get_or_init(|| super::super::lower(self.design));
        // Lowering resolves block declarations before it reports unsupported
        // procedural expressions, such as casts, string method calls and
        // process calls.
        if elaborated.diagnostics.iter().any(|diagnostic| {
            diagnostic.severity == crate::elab::Severity::Error
                && !(diagnostic.code == crate::elab::Code::Unsupported
                    && matches!(
                        diagnostic.section,
                        Some(
                            crate::elab::Section::SvExpressions
                                | crate::elab::Section::TasksFunctions
                        )
                    ))
        }) {
            return None;
        }
        let scope = blocks.get(&(self.scope, block))?.scope?;
        let design = &elaborated.design;
        Some((design, design.lookup(scope, name)?))
    }

    /// Preserve the nearest block declaration for both value and type queries.
    fn local_declaration(&self, name: &str, at: usize) -> Option<Declaration> {
        let Local::Object { block, decl, item } = self.local(name, at)? else {
            return Some(Declaration::NoValue(format!(
                "`{name}` names a block and cannot be used as a value"
            )));
        };
        let unread = || {
            Declaration::NoValue(format!(
                "`{name}` does not name a parameter or a specparam of `{}`",
                self.design.path(self.scope)
            ))
        };
        if let Some((design, id)) = self.lowered_object(block, name) {
            let ty = super::data_type(design.r#type(design.object(id).ty));
            return Some(match crate::elab::decl::constant_of(design, id) {
                Some(constant) => Declaration::LoweredConstant {
                    ty,
                    value: constant.value,
                },
                None if decl.kind() == PARAM_DECL => unread(),
                None => Declaration::LoweredVariable(ty),
            });
        }
        // Restrict lookup to declarations in scope at the variable, even
        // when the display that reads it is in a nested block.
        if decl.kind() == VAR_DECL {
            let key = item.text_range();
            if let Some(ty) = self.variable_types.borrow().get(&key) {
                return Some(Declaration::LoweredVariable(ty.clone()));
            }
            let item = iapyx_syntax::ast::DeclItem::from_syntax(item);
            let ty = super::hierarchy::const_fn::probe_variable_type(
                self.design,
                self.scope,
                &decl,
                &item,
                &|name, at| self.local_declaration(name, at),
            );
            self.variable_types.borrow_mut().insert(key, ty.clone());
            return Some(Declaration::LoweredVariable(ty));
        }
        Some(match iapyx_syntax::ast::DeclItem::cast(item) {
            Some(declarator) => Declaration::Object {
                base: decl,
                declarator,
            },
            None => unread(),
        })
    }

    /// The width of a `$bits` operand that names a variable of a block
    /// around the call, from its declaration.
    fn local_bits(&mut self, node: &SyntaxNode) -> Option<Result<u32, iapyx_syntax::Diagnostic>> {
        let path = std::iter::once(node.clone())
            .chain(node.descendants())
            .find(|path| path.kind() == PATH_EXPR)?;
        let name = {
            let mut names = path.child_nodes(PATH_NAME);
            let name = names.next()?;
            names
                .next()
                .is_none()
                .then(|| name.first_token_text().map(str::to_owned))
                .flatten()?
        };
        let Local::Object { block, decl, item } =
            self.local(&name, self.reference.start as usize)?
        else {
            return Some(Err(iapyx_syntax::Diagnostic::error(
                path.text_range(),
                super::super::block_value_error(&name),
            )));
        };
        // A parameter of a block is a constant: the evaluator reads its
        // value and type, so a select of it has the width of the select
        // (IEEE 1800 §20.6.2).
        if decl.kind() == PARAM_DECL {
            return None;
        }
        let alone =
            node.kind() == PATH_EXPR && node.children().all(|child| child.kind() == PATH_NAME);
        if !alone {
            let message = format!(
                "`$bits` of the block variable `{name}`: only the bare name of a variable \
                 is read in a probe, not a select or an expression of it"
            );
            return Some(Err(iapyx_syntax::Diagnostic::error(
                node.text_range(),
                message,
            )));
        }
        if let Some(bits) = self.lowered_bits(block, item.child_text(NAME)?) {
            return Some(Ok(bits));
        }
        Some(self.declared_bits(node, &name, &decl, &item))
    }

    /// Read the type already elaborated at the declaration, including bounds
    /// that call constant functions. Partial designs use the syntax probe.
    fn lowered_bits(&self, block: TextRange, name: &str) -> Option<u32> {
        let (design, id) = self.lowered_object(block, name)?;
        let object = design.object(id);
        let ty = design.r#type(object.ty);
        u32::try_from(ty.width()?.checked_mul(ty.elements()?)?).ok()
    }

    /// The width of the variable `item` of the declaration `decl`, with the
    /// names in scope where it is declared.
    fn declared_bits(
        &mut self,
        node: &SyntaxNode,
        name: &str,
        decl: &SyntaxNode,
        item: &SyntaxNode,
    ) -> Result<u32, iapyx_syntax::Diagnostic> {
        let fail = |what: &str| {
            Err(iapyx_syntax::Diagnostic::error(
                node.text_range(),
                format!("`$bits` of the block variable `{name}`: {what}"),
            ))
        };
        let element = match decl.kind() {
            VAR_DECL => {
                let declaration = iapyx_syntax::ast::VarDecl::from_syntax(decl.clone());
                match declaration.type_keyword() {
                    Some("reg" | "logic" | "bit") => Some(1u64),
                    Some("integer" | "int") => Some(32),
                    Some("byte") => Some(8),
                    Some("shortint") => Some(16),
                    Some("longint" | "time" | "real" | "realtime") => Some(64),
                    _ => None,
                }
                .map(|bits| (bits, declaration.ranges().collect::<Vec<_>>()))
            }
            _ => None,
        };
        let Some((mut bits, packed)) = element else {
            return fail("the type is not read in a probe");
        };
        let unpacked: Vec<SyntaxNode> = item
            .children()
            .filter(|child| matches!(child.kind(), UNPACKED_DIMENSION | SELECT))
            .collect();
        for dimension in packed.iter().chain(unpacked.iter()) {
            let bounds: Vec<SyntaxNode> = iapyx_syntax::ast::exprs(dimension).collect();
            // Resolve each bound where it appears. An unpacked dimension can
            // name an earlier declarator of the same declaration.
            let at = super::loc(self.design.scopes[self.scope].file, dimension.text_range());
            let previous = std::mem::replace(&mut self.reference, at);
            let values: Vec<_> = bounds
                .iter()
                .map(|bound| eval::eval(self, bound).to_i128())
                .collect();
            self.reference = previous;
            let size = match values.as_slice() {
                [Some(left), Some(right)] => (left - right).unsigned_abs() + 1,
                [_, _] => return fail("a bound is not constant"),
                [Some(count)] if *count > 0 => count.unsigned_abs(),
                [_] => return fail("a size is not constant"),
                _ => return fail("a dimension is not read in a probe"),
            };
            bits = match u64::try_from(size)
                .ok()
                .and_then(|size| bits.checked_mul(size))
            {
                Some(bits) => bits,
                None => return fail("the width overflows"),
            };
        }
        u32::try_from(bits).map_err(|_| {
            iapyx_syntax::Diagnostic::error(node.text_range(), "`$bits` overflows".to_owned())
        })
    }

    fn display_path(&self) -> String {
        // The simulators omit the escape markers when printing %m.
        let path = render_path(
            self.design
                .scope_path(self.scope)
                .into_iter()
                .map(|segment| {
                    let name = segment
                        .identifier
                        .strip_prefix('\\')
                        .unwrap_or(&segment.identifier);
                    match segment.index {
                        Some(index) => format!("{name}[{index}]"),
                        None => name.to_owned(),
                    }
                }),
        );
        let mut path = path;
        for block in &self.blocks {
            path.push('.');
            path.push_str(block.trim_start_matches('\\'));
        }
        path
    }

    /// The bytes of a `$display` format, which is text and not a constant
    /// expression; an escape it does not define is an error of the probe.
    fn format(&mut self, literal: &str) -> Vec<u8> {
        let read = iapyx_syntax::string::unescape(literal);
        self.errors
            .extend(read.undefined.iter().map(|escape| escape.message()));
        read.bytes
    }

    /// A `%0d` argument has its own type, so a string literal supplies the
    /// packed value of its bytes (IEEE 1800-2017 §5.9).
    fn value(&mut self, call: &SyntaxNode, argument: iapyx_syntax::ast::Expr) -> Option<Value> {
        if let Some(token) = argument.string() {
            return self.evaluate_literal(call, Some(token), None);
        }
        let node = argument.node()?;
        let value = eval::eval(self, node);
        if matches!(value, Value::Error) {
            None
        } else {
            Some(value)
        }
    }
}

impl Plan {
    fn has_value_name(&self, scope: ScopeId, name: &str) -> bool {
        self.declaration(scope, name)
            .is_some_and(|(_, declaration)| declaration.is_value_name())
    }

    /// The value of the constant expression `node` as the scope `scope` of
    /// the plan reads it, which is as a range bound or a generate condition
    /// reads one (IEEE 1364-2005 §3.12, §12.2.2): a parameter or a loop index
    /// gives it, a specparam does not. `None` when the scope gives it none or
    /// the value is not an integer.
    pub(crate) fn constant(&self, scope: ScopeId, node: &SyntaxNode) -> Option<i128> {
        let mut cx = ScopeConstants {
            design: self,
            scope,
        };
        match eval::eval(&mut cx, node) {
            Value::Error => None,
            value => value.to_i128(),
        }
    }
}

/// A scope of a finished plan, asked for the constants written in it.
struct ScopeConstants<'a> {
    design: &'a Plan,
    scope: ScopeId,
}

impl ScopeConstants<'_> {
    /// Read an expression of the scope over the finished plan.
    fn typed<T>(&self, read: impl FnOnce(Site<'_>) -> T) -> T {
        read(Site {
            reference: None,
            in_specparam: false,
            declaration: &|_| None,
        })
    }
}

impl Constants for ScopeConstants<'_> {
    fn name(&mut self, path: &SyntaxNode, before: Option<&SyntaxNode>) -> Option<Constant> {
        const_fn::name_resolved(
            self.design,
            self.scope,
            path,
            before,
            None,
            &|_| None,
            false,
        )
        .constant()
    }

    /// The value a parameter or a loop index of this scope denotes, when the
    /// name is one; reports nothing.
    fn lookup(&mut self, name: &str) -> Option<Value> {
        const_fn::lookup_resolved(
            self.design,
            self.scope,
            name,
            None,
            &|_| None,
            false,
            |_| {},
        )
    }

    fn has_value_name(&self, name: &str) -> bool {
        self.design.has_value_name(self.scope, name)
    }

    fn conditional(&mut self, node: &SyntaxNode, read: eval::ConditionalRead) -> eval::Conditional {
        self.typed(|site| super::conditional_resolved(self.design, self.scope, node, read, site))
            .read
    }

    fn evaluate_literal(
        &mut self,
        node: &SyntaxNode,
        string: Option<&SyntaxToken>,
        target: Option<&DataType>,
    ) -> Option<Value> {
        let read = evaluate_literal_resolved(self.design, self.scope, node, string, target);
        (!matches!(read.value, Value::Error)).then_some(read.value)
    }

    fn string_index(&mut self, node: &SyntaxNode, want_value: bool) -> eval::Called {
        let result = super::string_index_resolved(
            self.design,
            self.scope,
            node,
            None,
            &|_| None,
            false,
            want_value,
        );
        eval::Called {
            value: result.value,
            two_state: result.two_state,
            dimensions: None,
        }
    }

    fn string_method(&mut self, node: &SyntaxNode, want_value: bool) -> Option<eval::Called> {
        let result = super::string_method_resolved(
            self.design,
            self.scope,
            node,
            want_value,
            None,
            &|_| None,
            false,
        );
        Some(eval::Called {
            value: result.value,
            two_state: result.two_state,
            dimensions: result.dimensions,
        })
    }

    fn typed_expression(
        &mut self,
        node: &SyntaxNode,
        target: Option<&DataType>,
        want_value: bool,
    ) -> Option<TypedExpression> {
        self.typed_expression_with_state(node, target, want_value)
            .map(|(read, _)| read)
    }

    fn typed_expression_with_state(
        &mut self,
        node: &SyntaxNode,
        target: Option<&DataType>,
        want_value: bool,
    ) -> Option<(TypedExpression, bool)> {
        // The plan's reports are dropped here, as its `report_range` drops
        // them: the caller asks only for a value, as a range bound does,
        // which reads no specparam either.
        let read = self.typed(|site| {
            expression_resolved(self.design, self.scope, node, target, want_value, site)
        })?;
        Some((
            TypedExpression {
                value: read.value,
                two_state: read.two_state,
            },
            read.operand_two_state,
        ))
    }

    fn selection(
        &mut self,
        node: &SyntaxNode,
        path: &SyntaxNode,
        want_value: bool,
    ) -> (Value, bool) {
        // The reader reports nothing, as it reports no name.
        let read = self.typed(|site| {
            selection_resolved(self.design, self.scope, node, path, want_value, site)
        });
        (read.value, read.two_state)
    }

    fn report_range(&mut self, _range: iapyx_syntax::TextRange, _message: String) {}
}

impl Probe<'_> {
    /// What the blocks and `for` headers around the call declare under a
    /// name, for the resolver (IEEE 1800 §6.20, §23.9). A block label names
    /// no value. A parameter of a block hides a parameter of the module and
    /// gives the value of the instance the process stands in; a variable or
    /// an event gives its declared type.
    fn site(&self, name: &str) -> Option<Declaration> {
        self.local_declaration(name, self.reference.start as usize)
    }
}

impl Probe<'_> {
    /// Reads an expression of the probe through the typing layer over the
    /// finished plan: a probe is a process expression, which reads the value
    /// of a specparam (IEEE 1364-2005 §17.1.1.2).
    fn typed<T>(&self, read: impl FnOnce(Site<'_>) -> T) -> T {
        read(Site {
            reference: Some(self.reference),
            in_specparam: true,
            declaration: &|name| self.site(name),
        })
    }
}

impl Constants for Probe<'_> {
    /// The value a parameter, a type parameter or a loop index denotes, when
    /// the name is one; reports nothing. A parameter of a block gives the
    /// value the instance the process stands in gave it.
    fn lookup(&mut self, name: &str) -> Option<Value> {
        const_fn::lookup_resolved(
            self.design,
            self.scope,
            name,
            Some(self.reference),
            &|name| self.site(name),
            true,
            |_| {},
        )
    }

    /// The constant a name denotes in the scope, or in the generate blocks
    /// that enclose it: a loop index at its iteration, a parameter, or a
    /// specparam, which a process expression may read.
    fn name(&mut self, path: &SyntaxNode, before: Option<&SyntaxNode>) -> Option<Constant> {
        let reference = super::loc(self.design.scopes[self.scope].file, path.text_range());
        let named = const_fn::name_resolved(
            self.design,
            self.scope,
            path,
            before,
            Some(reference),
            &|name| self.site(name),
            true,
        );
        let messages: Vec<_> = named
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.clone())
            .collect();
        self.errors.extend(messages);
        named.constant()
    }

    fn has_value_name(&self, name: &str) -> bool {
        match self.local(name, self.reference.start as usize) {
            Some(Local::Object { .. }) => true,
            Some(Local::Block) => false,
            None => self
                .design
                .declaration_at(self.scope, &super::simple_name(name), Some(self.reference))
                .is_some_and(|(_, declaration)| declaration.is_value_name()),
        }
    }

    fn operand_bits(&mut self, node: &SyntaxNode) -> Option<Result<u32, iapyx_syntax::Diagnostic>> {
        self.local_bits(node)
    }

    fn conditional(&mut self, node: &SyntaxNode, read: eval::ConditionalRead) -> eval::Conditional {
        let result = self
            .typed(|site| super::conditional_resolved(self.design, self.scope, node, read, site));
        self.errors.extend(
            result
                .diagnostics
                .into_iter()
                .map(|diagnostic| diagnostic.message),
        );
        result.read
    }

    fn evaluate_literal(
        &mut self,
        node: &SyntaxNode,
        string: Option<&SyntaxToken>,
        target: Option<&DataType>,
    ) -> Option<Value> {
        let read = evaluate_literal_resolved(self.design, self.scope, node, string, target);
        for diagnostic in read.diagnostics {
            self.errors.push(diagnostic.message);
        }
        (!matches!(read.value, Value::Error)).then_some(read.value)
    }

    fn string_index(&mut self, node: &SyntaxNode, want_value: bool) -> eval::Called {
        let result = super::string_index_resolved(
            self.design,
            self.scope,
            node,
            Some(self.reference),
            &|name| self.site(name),
            true,
            want_value,
        );
        self.errors.extend(
            result
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message.clone()),
        );
        eval::Called {
            value: result.value,
            two_state: result.two_state,
            dimensions: None,
        }
    }

    fn string_method(&mut self, node: &SyntaxNode, want_value: bool) -> Option<eval::Called> {
        let result = super::string_method_resolved(
            self.design,
            self.scope,
            node,
            want_value,
            Some(self.reference),
            // A block around the call may declare what an argument names.
            &|name| self.site(name),
            // A probe is a process expression: it reads the value of a specparam.
            true,
        );
        let messages = result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.clone());
        self.errors.extend(messages);
        Some(eval::Called {
            value: result.value,
            two_state: result.two_state,
            dimensions: result.dimensions,
        })
    }

    fn typed_expression(
        &mut self,
        node: &SyntaxNode,
        target: Option<&DataType>,
        want_value: bool,
    ) -> Option<TypedExpression> {
        self.typed_expression_with_state(node, target, want_value)
            .map(|(read, _)| read)
    }

    fn typed_expression_with_state(
        &mut self,
        node: &SyntaxNode,
        target: Option<&DataType>,
        want_value: bool,
    ) -> Option<(TypedExpression, bool)> {
        let read = self.typed(|site| {
            expression_resolved(self.design, self.scope, node, target, want_value, site)
        })?;
        for diagnostic in read.diagnostics {
            self.errors.push(diagnostic.message);
        }
        Some((
            TypedExpression {
                value: read.value,
                two_state: read.two_state,
            },
            read.operand_two_state,
        ))
    }

    fn selection(
        &mut self,
        node: &SyntaxNode,
        path: &SyntaxNode,
        want_value: bool,
    ) -> (Value, bool) {
        let read = self.typed(|site| {
            selection_resolved(self.design, self.scope, node, path, want_value, site)
        });
        for diagnostic in read.diagnostics {
            self.errors.push(diagnostic.message);
        }
        (read.value, read.two_state)
    }

    fn report_range(&mut self, _range: iapyx_syntax::TextRange, message: String) {
        self.errors.push(message);
    }
}
