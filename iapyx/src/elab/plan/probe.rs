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

use crate::elab::{Elaborated, ProceduralBlocks};
use iapyx_syntax::ast::AstNode;
use iapyx_syntax::SyntaxKind::{
    BLOCK_ITEM, CALL, DECL_ITEM, EVENT_DECL, FOR_SPEC, FOR_STMT, NAME, PARAM_ASSIGN, PARAM_DECL,
    PATH_EXPR, PATH_NAME, SELECT, UNPACKED_DIMENSION, VAR_DECL,
};
use iapyx_syntax::{SyntaxNode, TextRange};
use std::cell::OnceCell;

use super::eval::{self, Concatenated, Constant, Constants, Dimensions};
use super::hierarchy::const_fn::Declaration;
use super::value::Value;
use super::{expression_resolved, render_path, Parameter, Plan, ScopeId};
use crate::typing::DataType;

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
                        errors: Vec::new(),
                    };
                    let Some(format) = arguments.next().and_then(|argument| {
                        argument.string().map(|token| cx.string(token.text()))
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
    /// Source order applies in a procedural scope, as in expression lowering.
    reference: crate::design::Loc,
    lowered: &'a OnceCell<(Elaborated, ProceduralBlocks)>,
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
    fn local(&self, name: &str) -> Option<Local> {
        let name = super::simple_name(name);
        self.locals.iter().find_map(|(block, decl)| {
            if decl.kind() == NAME {
                return decl
                    .first_token_text()
                    .filter(|text| super::simple_name(text) == name)
                    .map(|_| Local::Block);
            }
            decl.child_nodes(DECL_ITEM)
                .chain(decl.child_nodes(PARAM_ASSIGN))
                .find(|item| {
                    item.child_text(NAME)
                        .is_some_and(|declared| super::simple_name(declared) == name)
                })
                .map(|item| Local::Object {
                    block: *block,
                    decl: decl.clone(),
                    item,
                })
        })
    }

    /// The value of a parameter a block around the call declares, from the
    /// elaborated design that lowered the block once per instance (IEEE
    /// 1364-2005 §9.8.1). A design with an error reads none here.
    fn lowered_constant(&self, block: TextRange, name: &str) -> Option<Constant> {
        self.lowered_parameter(block, name)
            .map(|(_, constant)| constant)
    }

    /// [`Self::lowered_constant`] with the type the parameter took in the
    /// instance, as the typing layer reads it.
    fn lowered_parameter(&self, block: TextRange, name: &str) -> Option<(DataType, Constant)> {
        let (elaborated, blocks) = self
            .lowered
            .get_or_init(|| super::super::lower(self.design));
        // A call of a function in a process is not lowered yet, and says so
        // in an error of the design. That error leaves the value of a
        // parameter of a block as it was read, so it does not hide it: a
        // method of a string in the probe is such a call. Any other error
        // does.
        let unlowered_call = |diagnostic: &crate::elab::Diagnostic| {
            diagnostic.code == crate::elab::Code::Unsupported
                && diagnostic.section == Some(crate::elab::Section::TasksFunctions)
        };
        if elaborated.diagnostics.iter().any(|diagnostic| {
            diagnostic.severity == crate::elab::Severity::Error && !unlowered_call(diagnostic)
        }) {
            return None;
        }
        let scope = blocks.get(&(self.scope, block))?.scope?;
        let design = &elaborated.design;
        let id = design.lookup(scope, name)?;
        let ty = super::data_type(design.r#type(design.object(id).ty));
        Some((ty, crate::elab::decl::constant_of(design, id)?))
    }

    /// What a name the blocks around the call declare stands for, where the
    /// typing layer reads a concatenation of it: a parameter of a block
    /// with the value of the instance, which hides a parameter of the
    /// module; a variable of a block, which hides the name and gives no
    /// constant.
    fn site_declaration(&self, name: &str) -> Option<Declaration> {
        let Local::Object { block, decl, .. } = self.local(name)? else {
            return None;
        };
        if decl.kind() != PARAM_DECL {
            return Some(Declaration::Other);
        }
        Some(
            self.lowered_parameter(block, &super::simple_name(name))
                .map_or(Declaration::Other, |(ty, constant)| {
                    Declaration::LoweredConstant {
                        ty,
                        value: constant.value,
                    }
                }),
        )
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
        let Local::Object { block, decl, item } = self.local(&name)? else {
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
        // A hierarchy-only probe can still read a declaration in a statement
        // the full design cannot lower.
        // The bounds of a declaration are read where it is declared (IEEE
        // 1800 §6.20, §23.9): the names a block nested inside it declares,
        // which the call may stand in, do not hide the ones it was written
        // with.
        // Declarations come before the statements of their block, so those
        // of a block nested inside it start after the declaration.
        let start = decl.text_range().start;
        let all = self.locals.clone();
        self.locals.retain(|(scope, local)| {
            scope.start <= start && (local.kind() == NAME || local.text_range().start <= start)
        });
        let bits = self.declared_bits(node, &name, &decl, &item);
        self.locals = all;
        Some(bits)
    }

    /// Read the type already elaborated at the declaration, including bounds
    /// that call constant functions. Partial designs use the syntax probe.
    fn lowered_bits(&self, block: TextRange, name: &str) -> Option<u32> {
        let (elaborated, blocks) = self
            .lowered
            .get_or_init(|| super::super::lower(self.design));
        if elaborated.has_errors() {
            return None;
        }
        let scope = blocks.get(&(self.scope, block))?.scope?;
        let design = &elaborated.design;
        let object = design.object(design.lookup(scope, name)?);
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
            let size = match bounds.as_slice() {
                [left, right] => {
                    match (
                        eval::eval(self, left).to_i128(),
                        eval::eval(self, right).to_i128(),
                    ) {
                        (Some(left), Some(right)) => (left - right).unsigned_abs() + 1,
                        _ => return fail("a bound is not constant"),
                    }
                }
                [count] => match eval::eval(self, count).to_i128() {
                    Some(count) if count > 0 => count.unsigned_abs(),
                    _ => return fail("a size is not constant"),
                },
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

    fn string(&mut self, literal: &str) -> Vec<u8> {
        let read = iapyx_syntax::string::unescape(literal);
        self.errors
            .extend(read.undefined.iter().map(|escape| escape.message()));
        read.bytes
    }

    fn value(&mut self, argument: iapyx_syntax::ast::Expr) -> Option<Value> {
        if let Some(token) = argument.string() {
            return Some(Value::Str(self.string(token.text())));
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
        let mut cx = Reader {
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
struct Reader<'a> {
    design: &'a Plan,
    scope: ScopeId,
}

/// A parameter of a finished plan, as a constant expression reads it.
fn parameter(parameter: &Parameter) -> Constant {
    Constant {
        value: parameter.value.clone(),
        range: parameter.packed_range,
        two_state: parameter.ty.two_state(),
        dimensions: parameter.ty.dimensions(&parameter.value),
    }
}

impl Reader<'_> {
    fn find(&self, name: &str) -> Option<Constant> {
        let (scope, declared) = self
            .design
            .declaration(self.scope, &super::simple_name(name))?;
        match declared {
            Declaration::Index(value) => Some(Constant::index(value)),
            Declaration::Parameter(index) => {
                Some(parameter(&self.design.scopes[scope].params[index]))
            }
            _ => None,
        }
    }
}

impl Constants for Reader<'_> {
    fn constant(&mut self, name: &str, _at: &SyntaxNode) -> Option<Constant> {
        self.find(name)
    }

    fn lookup(&mut self, name: &str) -> Option<Value> {
        self.find(name).map(|constant| constant.value)
    }

    fn has_value_name(&self, name: &str) -> bool {
        self.design.has_value_name(self.scope, name)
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

    fn concatenated(
        &mut self,
        node: &SyntaxNode,
        target: Option<&DataType>,
        want_value: bool,
    ) -> Concatenated {
        // The plan's reports are dropped here, as its `report_range` drops
        // them: the caller asks only for a value, as a range bound does,
        // which reads no specparam either.
        let read = expression_resolved(
            self.design,
            self.scope,
            node,
            target,
            want_value,
            None,
            &|_| None,
            false,
        );
        Concatenated {
            value: read.value,
            two_state: read.two_state,
        }
    }

    fn report_range(&mut self, _range: iapyx_syntax::TextRange, _message: String) {}
}

impl Probe<'_> {
    /// The constant a name denotes in the scope, or in the generate blocks
    /// that enclose it: a loop index at its iteration, a parameter, or a
    /// specparam, which a process expression may read.
    fn find(&mut self, name: &str, at: Option<&SyntaxNode>) -> Option<Constant> {
        match self.local(name) {
            Some(Local::Block) => return None,
            // A parameter of a block hides a parameter of the module, and
            // its value is the one of the instance the process stands in.
            Some(Local::Object { block, decl, .. }) => {
                return if decl.kind() == PARAM_DECL {
                    self.lowered_constant(block, &super::simple_name(name))
                } else {
                    None
                };
            }
            None => {}
        }
        let name = super::simple_name(name);
        let reference = at.map_or(self.reference, |node| {
            super::loc(self.design.scopes[self.scope].file, node.text_range())
        });
        let (scope, declaration) =
            self.design
                .declaration_at(self.scope, &name, Some(reference))?;
        let scope = &self.design.scopes[scope];
        match declaration {
            Declaration::Index(value) => Some(Constant::index(value)),
            Declaration::Parameter(index) => Some(parameter(&scope.params[index])),
            Declaration::Specparam { index, declared } => {
                let specparam = &scope.specparams[index];
                if let Some(at) = at {
                    let file = self.design.scopes[self.scope].file;
                    if let Some(error) = super::specparam_order_error(
                        &name,
                        declared,
                        super::loc(file, at.text_range()),
                    ) {
                        self.errors.push(error);
                        return Some(Constant {
                            value: Value::Error,
                            range: None,
                            two_state: false,
                            dimensions: Dimensions::default(),
                        });
                    }
                }
                Some(Constant {
                    value: specparam.value.clone(),
                    range: specparam.ty.range(),
                    two_state: specparam.ty.two_state(),
                    dimensions: specparam.ty.dimensions(&specparam.value),
                })
            }
            _ => None,
        }
    }
}

impl Constants for Probe<'_> {
    fn constant(&mut self, name: &str, at: &SyntaxNode) -> Option<Constant> {
        let found = self.find(name, Some(at));
        if found.is_none() {
            self.report(
                at,
                format!(
                    "`{name}` does not name a parameter or a specparam of `{}`",
                    self.design.path(self.scope)
                ),
            );
        }
        found
    }

    fn lookup(&mut self, name: &str) -> Option<Value> {
        self.find(name, None).map(|constant| constant.value)
    }

    fn has_value_name(&self, name: &str) -> bool {
        match self.local(name) {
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

    fn string_method(&mut self, node: &SyntaxNode, want_value: bool) -> Option<eval::Called> {
        // A parameter a block around the call declares hides the module's
        // and gives its value through the lowered design, which the call of
        // a method in the probe leaves short of whole but for a parameter:
        // the receiver is a parameter of the plan, which the typing layer
        // finds by the plan's declarations.
        let result = super::string_method_resolved(
            self.design,
            self.scope,
            node,
            want_value,
            Some(self.reference),
            // A block around the call may declare what an argument names.
            &|name| self.site_declaration(name),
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

    fn concatenated(
        &mut self,
        node: &SyntaxNode,
        target: Option<&DataType>,
        want_value: bool,
    ) -> Concatenated {
        let read = expression_resolved(
            self.design,
            self.scope,
            node,
            target,
            want_value,
            Some(self.reference),
            &|name| self.site_declaration(name),
            // A probe is a process expression: it reads the value of a specparam.
            true,
        );
        for diagnostic in read.diagnostics {
            self.errors.push(diagnostic.message);
        }
        Concatenated {
            value: read.value,
            two_state: read.two_state,
        }
    }

    fn report_range(&mut self, _range: iapyx_syntax::TextRange, message: String) {
        self.errors.push(message);
    }
}
