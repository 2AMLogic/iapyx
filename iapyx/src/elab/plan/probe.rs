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

use iapyx_syntax::ast::AstNode;
use iapyx_syntax::SyntaxKind::{
    BLOCK_ITEM, CALL, DECL_ITEM, EVENT_DECL, FOR_SPEC, FOR_STMT, NAME, PAR_BLOCK, PATH_EXPR,
    PATH_NAME, SELECT, SEQ_BLOCK, UNPACKED_DIMENSION, VAR_DECL,
};
use iapyx_syntax::SyntaxNode;
use iapyx_syntax::TextRange;

use super::eval::{self, Constant, Constants, Dimensions};
use super::hierarchy::const_fn::Declaration;
use super::value::Value;
use super::{render_path, Parameter, Plan, ScopeId};

impl Plan {
    /// Every probe of the design, one line each, in the order of the scopes.
    /// `Err` names the first probe elaboration cannot print.
    pub fn probe_lines(&self) -> Result<Vec<String>, String> {
        let mut lines = Vec::new();
        for scope in self.scopes() {
            for process in &self.scopes[scope].processes {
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
                    // The named blocks the call stands in, outermost first:
                    // `%m` names each after the scope of the process (IEEE
                    // 1364-2005 §17.1.1.2, §9.8.1). A block without a name
                    // is no segment of the path.
                    let mut blocks: Vec<(TextRange, String)> = process
                        .descendants()
                        .filter(|node| matches!(node.kind(), SEQ_BLOCK | PAR_BLOCK))
                        .filter_map(|node| {
                            node.child_text(NAME)
                                .map(|name| (node.text_range(), name.to_owned()))
                        })
                        .filter(|(range, _)| range.cover(call.syntax().text_range()) == *range)
                        .collect();
                    blocks.sort_by_key(|(range, _)| range.start);
                    let blocks: Vec<String> = blocks.into_iter().map(|(_, name)| name).collect();
                    // What the blocks and the `for` headers around the call
                    // declare, innermost first: a name they declare hides
                    // the one of the module (IEEE 1800 §6.20, §23.9).
                    let at = call.syntax().text_range();
                    let mut around: Vec<SyntaxNode> = process
                        .descendants()
                        .filter(|node| matches!(node.kind(), SEQ_BLOCK | PAR_BLOCK | FOR_STMT))
                        .filter(|node| node.text_range().cover(at) == node.text_range())
                        .collect();
                    around.sort_by_key(|node| std::cmp::Reverse(node.text_range().start));
                    let locals: Vec<SyntaxNode> = around
                        .into_iter()
                        .flat_map(|node| match node.kind() {
                            FOR_STMT => node
                                .child_node(FOR_SPEC)
                                .map(|spec| spec.child_nodes(VAR_DECL).collect::<Vec<_>>())
                                .unwrap_or_default(),
                            _ => node
                                .child_nodes(BLOCK_ITEM)
                                .filter_map(|item| item.children().next())
                                .collect(),
                        })
                        .filter(|decl| matches!(decl.kind(), VAR_DECL | EVENT_DECL))
                        .collect();
                    let mut cx = Probe {
                        design: self,
                        scope,
                        blocks,
                        locals,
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
    /// The variable and event declarations of the blocks and `for` headers
    /// that enclose the call, innermost first.
    locals: Vec<SyntaxNode>,
    errors: Vec<String>,
}

impl Probe<'_> {
    /// The declaration of `name` in the blocks around the call, when one
    /// declares it.
    fn local(&self, name: &str) -> Option<(SyntaxNode, SyntaxNode)> {
        let name = super::simple_name(name);
        self.locals.iter().find_map(|decl| {
            decl.child_nodes(DECL_ITEM)
                .find(|item| {
                    item.child_text(NAME)
                        .is_some_and(|declared| super::simple_name(declared) == name)
                })
                .map(|item| (decl.clone(), item))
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
        let (decl, item) = self.local(&name)?;
        let fail = |what: &str| {
            Err(iapyx_syntax::Diagnostic::error(
                node.text_range(),
                format!("`$bits` of the block variable `{name}`: {what}"),
            ))
        };
        // A select or a concatenation of the name is an expression of its
        // own width, not the declaration's (IEEE 1800 §20.6.2): fail closed.
        let alone =
            node.kind() == PATH_EXPR && node.children().all(|child| child.kind() == PATH_NAME);
        if !alone {
            return Some(fail(
                "only the bare name of a variable is read in a probe, not a select or an expression of it",
            ));
        }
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
            return Some(fail("the type is not read in a probe"));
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
                        _ => return Some(fail("a bound is not constant")),
                    }
                }
                [count] => match eval::eval(self, count).to_i128() {
                    Some(count) if count > 0 => count.unsigned_abs(),
                    _ => return Some(fail("a size is not constant")),
                },
                _ => return Some(fail("a dimension is not read in a probe")),
            };
            bits = match u64::try_from(size)
                .ok()
                .and_then(|size| bits.checked_mul(size))
            {
                Some(bits) => bits,
                None => return Some(fail("the width overflows")),
            };
        }
        Some(u32::try_from(bits).map_err(|_| {
            iapyx_syntax::Diagnostic::error(node.text_range(), "`$bits` overflows".to_owned())
        }))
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

    fn report_range(&mut self, _range: iapyx_syntax::TextRange, _message: String) {}
}

impl Probe<'_> {
    /// The constant a name denotes in the scope, or in the generate blocks
    /// that enclose it: a loop index at its iteration, a parameter, or a
    /// specparam, which a process expression may read.
    fn find(&mut self, name: &str, at: Option<&SyntaxNode>) -> Option<Constant> {
        if self.local(name).is_some() {
            return None;
        }
        let name = super::simple_name(name);
        let (scope, declaration) = self.design.declaration(self.scope, &name)?;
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
        self.local(name).is_some() || self.design.has_value_name(self.scope, name)
    }

    fn operand_bits(&mut self, node: &SyntaxNode) -> Option<Result<u32, iapyx_syntax::Diagnostic>> {
        self.local_bits(node)
    }

    fn report_range(&mut self, _range: iapyx_syntax::TextRange, message: String) {
        self.errors.push(message);
    }
}
