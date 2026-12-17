//! The `$display` probes of a design's processes, as the reference simulators
//! print them: what the differential test compares the hierarchy against.
//!
//! A probe is a `$display` whose format holds `%m` (IEEE 1364-2005 §17.1.1.2),
//! text, and `%0d` for the arguments that follow. Elaboration evaluates each
//! argument in the scope the process stands in, so a probe prints the path of
//! its scope and the parameters and the specparams it names, `top.u0 P=7`.

use iapyx_syntax::ast::AstNode;
use iapyx_syntax::SyntaxKind::CALL;
use iapyx_syntax::SyntaxNode;

use super::eval::{self, unescape, Constants};
use super::value::Value;
use super::{render_path, Plan, ScopeId, ScopeKind};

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

impl Probe<'_> {
    /// The constant a name denotes in the scope, or in the generate blocks
    /// that enclose it: a loop index at its iteration, a parameter, or a
    /// specparam, which a process expression may read.
    fn find(
        &mut self,
        name: &str,
        at: Option<&SyntaxNode>,
    ) -> Option<(Value, Option<(i128, i128)>)> {
        let name = super::simple_name(name);
        let mut current = Some(self.scope);
        while let Some(id) = current {
            let scope = &self.design.scopes[id];
            if let Some(value) = scope.loop_index(&name) {
                return Some((Value::integer(value), None));
            }
            if let Some(parameter) = scope.params.iter().find(|p| p.name == name) {
                return Some((parameter.value.clone(), parameter.packed_range));
            }
            if let Some(specparam) = scope.specparams.iter().find(|s| s.name == name) {
                if let Some(at) = at {
                    if let Some(error) = super::specparam_order_error(
                        &name,
                        super::loc(scope.file, specparam.declared.decl.text_range()),
                        super::loc(self.design.scopes[self.scope].file, at.text_range()),
                    ) {
                        self.errors.push(error);
                        return Some((Value::Error, None));
                    }
                }
                return Some((specparam.value.clone(), specparam.ty.range()));
            }
            if !matches!(scope.kind, ScopeKind::Generate { .. }) {
                break;
            }
            current = scope.parent;
        }
        None
    }
}

impl Constants for Probe<'_> {
    fn constant(&mut self, name: &str, at: &SyntaxNode) -> Option<(Value, Option<(i128, i128)>)> {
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
        self.find(name, None).map(|(value, _)| value)
    }

    fn report_range(&mut self, _range: iapyx_syntax::TextRange, message: String) {
        self.errors.push(message);
    }
}
