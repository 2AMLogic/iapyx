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

    /// Direct assignments and the actuals of copy-out subroutine arguments
    /// (§13.5.1). A call can denote different methods in different instances.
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
                        if let Some(arguments) = node.child_node(ARG_LIST) {
                            for &(_, target) in self.call_targets(file, &node) {
                                let outputs = virtual_interface_context::copy_out_arguments(
                                    &self.symbols[target].node,
                                    &arguments,
                                );
                                written.extend(
                                    outputs
                                        .flat_map(destination_paths)
                                        .map(|path| source_loc(file, &path)),
                                );
                            }
                        }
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
