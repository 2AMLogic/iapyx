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
use iapyx_syntax::SyntaxKind::CALL;
use iapyx_syntax::SyntaxNode;

use super::eval::{self, unescape, Constant, Constants};
use super::value::Value;
use super::{render_path, Parameter, Plan, ScopeId, ScopeKind, Specparam};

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
                    let Some(format) = arguments
                        .next()
                        .and_then(|argument| argument.string().map(|token| unescape(token.text())))
                    else {
                        continue;
                    };
                    let format = String::from_utf8_lossy(&format);
                    if !format.contains("%m") {
                        continue;
                    }
                    let mut cx = Probe {
                        design: self,
                        scope,
                        errors: Vec::new(),
                    };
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
    errors: Vec<String>,
}

impl Probe<'_> {
    fn display_path(&self) -> String {
        // The simulators omit the escape markers when printing %m.
        render_path(
            self.design
                .scope_path(self.scope)
                .into_iter()
                .rev()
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
        )
    }

    fn value(&mut self, argument: iapyx_syntax::ast::Expr) -> Option<Value> {
        if let Some(token) = argument.string() {
            return Some(Value::Str(unescape(token.text())));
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

/// What a name denotes in a scope of the hierarchy, or in the generate
/// blocks that enclose it up to its module instance: a loop index at its
/// iteration (IEEE 1364-2005 §12.4.1; IEEE 1800 §27.4), a parameter, or a
/// specparam (IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5).
enum Named<'a> {
    Index(i128),
    Parameter(&'a Parameter),
    Specparam {
        specparam: &'a Specparam,
        /// The file of the scope that declares it.
        file: usize,
    },
}

fn named<'a>(design: &'a Plan, scope: ScopeId, name: &str) -> Option<Named<'a>> {
    let mut current = Some(scope);
    while let Some(id) = current {
        let scope = &design.scopes[id];
        if let Some(value) = scope.loop_index(name) {
            return Some(Named::Index(value));
        }
        if let Some(parameter) = scope.params.iter().find(|p| p.name == name) {
            return Some(Named::Parameter(parameter));
        }
        if let Some(specparam) = scope.specparams.iter().find(|s| s.name == name) {
            return Some(Named::Specparam {
                specparam,
                file: scope.file,
            });
        }
        if !matches!(scope.kind, ScopeKind::Generate { .. }) {
            break;
        }
        current = scope.parent;
    }
    None
}

impl Plan {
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
    }
}

impl Constants for Reader<'_> {
    fn constant(&mut self, name: &str, _at: &SyntaxNode) -> Option<Constant> {
        match named(self.design, self.scope, &super::simple_name(name)) {
            Some(Named::Index(value)) => Some(Constant::index(value)),
            Some(Named::Parameter(found)) => Some(parameter(found)),
            _ => None,
        }
    }

    fn lookup(&mut self, name: &str) -> Option<Value> {
        match named(self.design, self.scope, &super::simple_name(name)) {
            Some(Named::Index(value)) => Some(Value::integer(value)),
            Some(Named::Parameter(found)) => Some(found.value.clone()),
            _ => None,
        }
    }

    fn has_constant(&self, name: &str) -> bool {
        named(self.design, self.scope, name).is_some()
    }

    fn report_range(&mut self, _range: iapyx_syntax::TextRange, _message: String) {}
}

impl Probe<'_> {
    /// The constant a name denotes in the scope, or in the generate blocks
    /// that enclose it: a loop index at its iteration, a parameter, or a
    /// specparam, which a process expression may read.
    fn find(&mut self, name: &str, at: Option<&SyntaxNode>) -> Option<Constant> {
        match named(self.design, self.scope, &super::simple_name(name)) {
            Some(Named::Index(value)) => Some(Constant::index(value)),
            Some(Named::Parameter(found)) => Some(parameter(found)),
            Some(Named::Specparam { specparam, file }) => {
                let scope = &self.design.scopes[self.scope];
                if let Some(at) = at {
                    if let Some(error) = super::specparam_order_error(
                        &super::simple_name(name),
                        super::loc(file, specparam.declared.decl.text_range()),
                        super::loc(scope.file, at.text_range()),
                    ) {
                        self.errors.push(error);
                        return Some(Constant {
                            value: Value::Error,
                            range: None,
                            two_state: false,
                        });
                    }
                }
                Some(Constant {
                    value: specparam.value.clone(),
                    range: specparam.ty.range(),
                    two_state: specparam.ty.two_state(),
                })
            }
            None => None,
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

    fn has_constant(&self, name: &str) -> bool {
        named(self.design, self.scope, name).is_some()
    }

    fn report_range(&mut self, _range: iapyx_syntax::TextRange, message: String) {
        self.errors.push(message);
    }
}
