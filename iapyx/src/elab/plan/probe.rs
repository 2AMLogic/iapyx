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
                    let blocks = block_names(self, scope, &call);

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

/// A block of a process that opens a scope: a block with a name, a block
/// without one that declares, or a `for` with a declaration in its header.
struct Opener {
    process: usize,
    node: SyntaxNode,
    name: Option<String>,
    /// The position in the processes of the scope, in the order of the
    /// source.
    order: usize,
}

impl Opener {
    fn of(process: usize, node: SyntaxNode, order: usize) -> Option<Opener> {
        let name = node.child_text(NAME).map(str::to_owned);
        let opens = match node.kind() {
            SEQ_BLOCK | PAR_BLOCK => {
                name.is_some() || node.child_nodes(BLOCK_ITEM).next().is_some()
            }
            FOR_STMT => node
                .child_node(FOR_SPEC)
                .is_some_and(|spec| spec.child_nodes(VAR_DECL).next().is_some()),
            _ => false,
        };
        let name = if node.kind() == FOR_STMT { None } else { name };
        opens.then_some(Opener {
            process,
            node,
            name,
            order,
        })
    }
}

/// The path the block names of a call take: the plain names of the named
/// blocks around it, outermost first, and `unnamedblk<n>` before a named
/// block that shares its path with another one, as `Design::scope_path`
/// writes them: the one directly in its named scope, or else the first, keeps
/// the plain path.
fn block_names(plan: &Plan, scope: ScopeId, call: &iapyx_syntax::ast::Call) -> Vec<String> {
    let plan_scope = &plan.scopes[scope];
    let processes = plan_scope.processes.as_slice();
    let mut all: Vec<Opener> = Vec::new();
    for (index, each) in processes.iter().enumerate() {
        for node in each.descendants() {
            if let Some(opener) = Opener::of(index, node, all.len()) {
                all.push(opener);
            }
        }
    }
    let at = call.syntax().text_range();
    let chain_of = |of: &Opener| -> Vec<usize> {
        let mut chain: Vec<usize> = (0..all.len())
            .filter(|&other| {
                let other = &all[other];
                other.process == of.process
                    && other.order != of.order
                    && other.node.text_range().cover(of.node.text_range())
                        == other.node.text_range()
            })
            .collect();
        chain.sort_by_key(|&other| all[other].node.text_range().start);
        chain
    };
    let named_ancestor = |chain: &[usize]| {
        chain
            .iter()
            .rev()
            .find(|&&other| all[other].name.is_some())
            .copied()
    };
    let direct = |chain: &[usize]| chain.last().is_none_or(|&last| all[last].name.is_some());
    // Whether the named scope around a block already holds something under
    // the block's name: a child instance, an item the module declares, or
    // a variable of the named block.
    let held = |named: Option<usize>, name: &str| -> bool {
        match named {
            None => {
                plan_scope.declared_names.contains(name)
                    || plan_scope
                        .children
                        .iter()
                        .any(|&child| plan.scopes[child].identifier() == name)
            }
            Some(index) => all[index].node.child_nodes(BLOCK_ITEM).any(|item| {
                item.children().next().is_some_and(|decl| {
                    matches!(decl.kind(), VAR_DECL | EVENT_DECL)
                        && decl.child_nodes(DECL_ITEM).any(|declared| {
                            declared
                                .child_text(NAME)
                                .is_some_and(|text| super::simple_name(text) == name)
                        })
                })
            }),
        }
    };
    let owns_plain = |of: &Opener| -> bool {
        let chain = chain_of(of);
        let (named, is_direct) = (named_ancestor(&chain), direct(&chain));
        if !is_direct && of.name.as_deref().is_some_and(|name| held(named, name)) {
            return false;
        }
        !all.iter().any(|other| {
            if other.order == of.order || other.name != of.name {
                return false;
            }
            let chain = chain_of(other);
            named_ancestor(&chain) == named
                && match (direct(&chain), is_direct) {
                    (true, false) => true,
                    (false, true) => false,
                    _ => other.order < of.order,
                }
        })
    };
    let ordinal = |of: usize| -> usize {
        let chain = chain_of(&all[of]);
        let named = named_ancestor(&chain);
        1 + all
            .iter()
            .filter(|other| {
                other.name.is_none()
                    && other.order < all[of].order
                    && named_ancestor(&chain_of(other)) == named
            })
            .count()
    };
    let mut around: Vec<usize> = (0..all.len())
        .filter(|&index| {
            all[index].node.text_range().cover(at) == all[index].node.text_range()
                && processes[all[index].process].text_range().cover(at)
                    == processes[all[index].process].text_range()
        })
        .collect();
    around.sort_by_key(|&index| all[index].node.text_range().start);
    let mut names = Vec::new();
    for (position, &index) in around.iter().enumerate() {
        let Some(name) = &all[index].name else {
            continue;
        };
        if !owns_plain(&all[index]) {
            if let Some(&parent) = position
                .checked_sub(1)
                .and_then(|before| around.get(before))
            {
                if all[parent].name.is_none() {
                    names.push(format!("unnamedblk{}", ordinal(parent)));
                }
            }
        }
        names.push(name.clone());
    }
    names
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
        // The bounds of a declaration are read where it is declared (IEEE
        // 1800 §6.20, §23.9): the names a block nested inside it declares,
        // which the call may stand in, do not hide the ones it was written
        // with.
        // Declarations come before the statements of their block, so those
        // of a block nested inside it start after the declaration.
        let start = decl.text_range().start;
        let all = self.locals.clone();
        self.locals
            .retain(|local| local.text_range().start <= start);
        let bits = self.declared_bits(node, &name, &decl, &item);
        self.locals = all;
        Some(bits)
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
        // A select or a concatenation of the name is an expression of its
        // own width, not the declaration's (IEEE 1800 §20.6.2): fail closed.
        let alone =
            node.kind() == PATH_EXPR && node.children().all(|child| child.kind() == PATH_NAME);
        if !alone {
            return fail(
                "only the bare name of a variable is read in a probe, not a select or an expression of it",
            );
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
