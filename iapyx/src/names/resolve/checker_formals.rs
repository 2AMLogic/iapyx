//! The rule on writing the formal arguments of a checker (IEEE 1800 §17.2).

use super::*;

/// The storage paths in a destination. Indices, streaming slice sizes and
/// expressions used to compute a value are reads, including inside a concat.
fn destination_paths(node: SyntaxNode) -> impl Iterator<Item = SyntaxNode> {
    let mut pending = vec![node];
    std::iter::from_fn(move || {
        while let Some(node) = pending.pop() {
            match node.kind() {
                PATH_EXPR => return Some(node),
                ARG | LVALUE | EXPR | PAREN_EXPR | CONCAT | STREAM_CONCAT => {
                    pending.extend(node.children());
                }
                SELECT_EXPR => pending.extend(node.children().next()),
                MEMBER_EXPR if node.child_node(ARG_LIST).is_none() => {
                    pending.extend(node.children().next());
                }
                _ => {}
            }
        }
        None
    })
}

/// Only a bare system identifier has a built-in signature. Argument slots
/// include any omissions, so later destinations keep their positions.
fn system_output_arguments(
    call: &SyntaxNode,
    arguments: &SyntaxNode,
) -> impl Iterator<Item = SyntaxNode> + use<> {
    let callee = ast::Call::cast(call.clone()).and_then(|call| call.callee());
    let bare_name = callee.and_then(|path| only_child(path.syntax()));
    let slots = bare_name
        .as_ref()
        .and_then(SyntaxNode::first_token_text)
        .and_then(|name| name.strip_prefix('$'))
        .map(crate::typing::system::written_argument_positions)
        .unwrap_or_default();
    arguments
        .child_nodes(ARG)
        .skip(slots.start)
        .take(slots.len())
}

impl Builder {
    /// An input checker formal is read-only. Resolve the root of a written
    /// path where the destination occurs, so a local declaration can hide
    /// the formal and an index or a package qualifier is never a destination.
    fn written_checker_input(
        &self,
        scope: ScopeId,
        file: FileId,
        path: &SyntaxNode,
    ) -> Option<(TextRange, SymbolId)> {
        let parsed = path::parse(path);
        if parsed.links.first() == Some(&Link::Scope) {
            return None;
        }
        let head = identifier_head(&parsed)?;
        self.checker_input_named(scope, file, &head.node, &head.text)
    }

    fn checker_input_named(
        &self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        name: &str,
    ) -> Option<(TextRange, SymbolId)> {
        let (symbol, _) = lookup(&self.tables(), scope, name, Some(Use::at(file, node))).ok()?;
        let formal = &self.symbols[symbol];
        let input = formal.kind
            == SymbolKind::Port {
                direction: Direction::Input,
            }
            && self.scopes[formal.scope].kind == ScopeKind::Checker;
        input.then_some((node.text_range(), symbol))
    }

    fn report_checker_write(&mut self, file: FileId, range: TextRange, symbol: SymbolId) {
        self.error(
            file,
            range,
            format!(
                "`{}` is an input formal argument of a checker, which the checker shall not modify (§17.2)",
                self.symbols[symbol].name
            ),
        );
    }

    /// The destinations a call writes: the actuals of its writable formals,
    /// the defaults that stand for those it omits (§13.5.3), and those of a
    /// system call.
    fn written_by_call(
        &self,
        file: FileId,
        call: &SyntaxNode,
        written: &mut HashSet<crate::design::Loc>,
    ) {
        const WRITABLE: &[&str] = &["output", "inout", "ref"];
        let arguments = call.child_node(ARG_LIST);
        // Without an argument list, a member expression may name no call.
        if arguments.is_none() && call.kind() == MEMBER_EXPR {
            return;
        }
        let mut record = |file, destination| {
            written.extend(destination_paths(destination).map(|path| source_loc(file, &path)));
        };
        for &(_, target) in self.call_targets(file, call) {
            let symbol = &self.symbols[target];
            if let Some(arguments) = &arguments {
                virtual_interface_context::arguments_with_directions(
                    &symbol.node,
                    arguments,
                    WRITABLE,
                )
                .for_each(|actual| record(file, actual));
            }
            virtual_interface_context::defaults_with_directions(
                &symbol.node,
                arguments.as_ref(),
                WRITABLE,
            )
            .for_each(|default| record(symbol.file, default));
        }
        if let Some(arguments) = &arguments {
            system_output_arguments(call, arguments).for_each(|actual| record(file, actual));
        }
    }

    /// Direct assignments and call arguments that require writable storage
    /// (§13.5.1, §13.5.2). A call can denote different methods in different
    /// instances.
    pub(super) fn check_checker_input_writes(&mut self) {
        let mut written = HashSet::new();
        for checker in self
            .elements
            .iter()
            .filter(|e| e.kind == ElementKind::Checker)
        {
            let file = checker.file;
            let mut pending = vec![checker.node.clone()];
            while let Some(node) = pending.pop() {
                match node.kind() {
                    LVALUE => written.extend(
                        destination_paths(node.clone()).map(|path| source_loc(file, &path)),
                    ),
                    CALL | MEMBER_EXPR | NEW_EXPR | TASK_ENABLE => {
                        self.written_by_call(file, &node, &mut written);
                    }
                    _ => {}
                }
                // Each nested checker is an element with its own declaration.
                pending.extend(node.children().filter(|child| child.kind() != CHECKER_DECL));
            }
        }
        if written.is_empty() {
            return;
        }
        let mut reports = HashSet::new();
        for reference in &self.references {
            let file = reference.file;
            if written.contains(&source_loc(file, &reference.node))
                && self.written_in_a_checker(reference.scope)
            {
                if let Some((range, symbol)) =
                    self.written_checker_input(reference.scope, file, &reference.node)
                {
                    reports.insert((file, range, symbol));
                }
            }
        }
        for (file, range, symbol) in reports {
            self.report_checker_write(file, range, symbol);
        }
    }

    /// A child checker's output drives its actual (§17.3). Use the selected
    /// connection for each port so an explicit connection, even an open one,
    /// overrides the wildcard (§23.3.2).
    pub(super) fn check_checker_output_connections(
        &mut self,
        scope: ScopeId,
        file: FileId,
        checker: ElementId,
        matches: &Matches,
    ) {
        for (position, &connection) in matches.by_port.iter().enumerate() {
            let (Some(index), Some(port)) =
                (connection, self.elements[checker].port_order[position])
            else {
                continue;
            };
            let formal = &self.symbols[port];
            if !matches!(
                formal.kind,
                SymbolKind::Port {
                    direction: Direction::Output
                }
            ) {
                continue;
            }
            let connection = &matches.connections[index].connection;
            let syntax = connection.syntax();
            if connection.is_named() && syntax.child_node(ARG_LIST).is_none() {
                let name = syntax.child_node(NAME);
                let at = name.as_ref().unwrap_or(syntax);
                if let Some((range, symbol)) =
                    self.checker_input_named(scope, file, at, &formal.name)
                {
                    self.report_checker_write(file, range, symbol);
                }
                continue;
            }
            let Some(actual) = connection.expr().and_then(|expr| expr.node().cloned()) else {
                continue;
            };
            for path in destination_paths(actual) {
                if let Some((range, symbol)) = self.written_checker_input(scope, file, &path) {
                    self.report_checker_write(file, range, symbol);
                }
            }
        }
    }
}
