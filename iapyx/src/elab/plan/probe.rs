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
    BLOCK_ITEM, CALL, DECL_ITEM, EVENT_DECL, FOREACH_STMT, FOR_SPEC, FOR_STMT, NAME, PARAM_ASSIGN,
    PARAM_DECL, VAR_DECL,
};
use iapyx_syntax::{SyntaxNode, TextRange};
use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};

use super::hierarchy::const_fn::{Declaration, ExpressionResult};
use super::value::Value;
use super::{expression_resolved, render_path, token_resolved, Plan, ScopeId, Site};
use crate::typing::data_type::DataType;
use crate::typing::scope::identifier_key;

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
                                lowered.get_or_init(|| super::super::lower(self, None));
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
                    let mut loop_variables = HashSet::new();
                    for (block, _) in around.into_iter().rev() {
                        let decls = if block.kind() == FOR_STMT {
                            block
                                .child_node(FOR_SPEC)
                                .into_iter()
                                .flat_map(|spec| spec.child_nodes(VAR_DECL))
                                .collect::<Vec<_>>()
                        } else if block.kind() == FOREACH_STMT {
                            // The loop variables of a `foreach` are names of
                            // the loop (IEEE 1800 §12.7.3).
                            let names: Vec<_> = block.child_nodes(NAME).collect();
                            loop_variables.extend(names.iter().map(SyntaxNode::text_range));
                            names
                        } else {
                            block
                                .child_nodes(BLOCK_ITEM)
                                .filter_map(|item| item.child_after_attributes())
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
                        loop_variables,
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
                    let line = expand(&mut cx, &format, arguments);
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
                Some(argument) => out.push_str(&cx.value(argument)?.format_decimal()),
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
    /// The names among `locals` that are loop variables of a `foreach`,
    /// where every other name is a block label.
    loop_variables: HashSet<TextRange>,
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
    /// A loop variable of a `foreach`: an `int` of the loop.
    LoopVariable,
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
        let name = identifier_key(name);
        self.locals.iter().find_map(|(block, decl)| {
            if block.start.as_usize() > at {
                return None;
            }
            if decl.kind() == NAME {
                return decl
                    .first_token_text()
                    .filter(|text| identifier_key(text) == name)
                    .map(|_| {
                        if self.loop_variables.contains(&decl.text_range()) {
                            Local::LoopVariable
                        } else {
                            Local::Block
                        }
                    });
            }
            decl.child_nodes(DECL_ITEM)
                .chain(decl.child_nodes(PARAM_ASSIGN))
                .find(|item| {
                    item.text_range().end.as_usize() <= at
                        && item
                            .child_text(NAME)
                            .is_some_and(|declared| identifier_key(declared) == name)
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
            .get_or_init(|| super::super::lower(self.design, None));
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
        let (block, decl, item) = match self.local(name, at)? {
            Local::Object { block, decl, item } => (block, decl, item),
            Local::LoopVariable => return Some(Declaration::LoweredVariable(DataType::int())),
            Local::Block => {
                return Some(Declaration::NoValue(format!(
                    "`{name}` names a block and cannot be used as a value"
                )))
            }
        };
        let unread = || {
            Declaration::NoValue(format!(
                "`{name}` does not name a parameter or a specparam of `{}`",
                self.design.path(self.scope)
            ))
        };
        if let Some((design, id)) = self.lowered_object(block, name) {
            let object = design.object(id);
            let declared = design.r#type(object.ty);
            let value = crate::elab::decl::constant_of(design, object, declared);
            let ty = super::data_type(declared);
            return Some(match value {
                Some(value) => Declaration::LoweredConstant { ty, value },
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
                    let mut name = name.to_owned();
                    for index in &segment.indices {
                        name.push_str(&format!("[{index}]"));
                    }
                    name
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
    fn value(&mut self, argument: iapyx_syntax::ast::Expr) -> Option<Value> {
        let read = match (argument.string(), argument.node()) {
            (Some(token), _) => probe_expression(self, |site| {
                token_resolved(self.design, self.scope, token, site)
            }),
            (None, Some(node)) => probe_expression(self, |site| {
                expression_resolved(self.design, self.scope, node, None, site)
            }),
            (None, None) => return None,
        };
        for diagnostic in &read.diagnostics {
            self.errors.push(diagnostic.message.clone());
        }
        (!matches!(read.value, Value::Error)).then_some(read.value)
    }
}

/// Where a `%0d` argument of a probe stands: source order applies in a
/// procedural scope, the blocks around the call declare what it names, and
/// a specparam gives its value, as a process expression reads one (IEEE
/// 1364-2005 §17.1.1.2; IEEE 1800 §6.20.5). The read goes through the typing
/// layer over the finished plan.
fn probe_expression(
    probe: &Probe<'_>,
    read: impl FnOnce(Site<'_>) -> ExpressionResult,
) -> ExpressionResult {
    read(Site {
        reference: Some(probe.reference),
        in_specparam: true,
        declaration: &|name| probe.site_declaration(name),
    })
}

impl Plan {
    /// The value of the constant expression `node` as the scope `scope` of
    /// the plan reads it, which is as a range bound or a generate condition
    /// reads one (IEEE 1364-2005 §3.12, §12.2.2): a parameter or a loop index
    /// gives it, a specparam does not. The read's reports are dropped, as the
    /// caller asks only for a value. `None` when the scope gives it none or
    /// the value is not an integer.
    pub(crate) fn constant(&self, scope: ScopeId, node: &SyntaxNode) -> Option<i128> {
        match expression_resolved(
            self,
            scope,
            node,
            None,
            Site {
                reference: None,
                in_specparam: false,
                declaration: &|_| None,
            },
        )
        .value
        {
            Value::Error => None,
            value => value.to_i128(),
        }
    }
}

impl Probe<'_> {
    /// What the blocks and `for` headers around the call declare under a
    /// name, for the resolver (IEEE 1800 §6.20, §23.9). A block label names
    /// no value. A parameter of a block hides a parameter of the module and
    /// gives the value of the instance the process stands in; a variable or
    /// an event gives its declared type.
    fn site_declaration(&self, name: &str) -> Option<Declaration> {
        self.local_declaration(name, self.reference.start as usize)
    }
}
