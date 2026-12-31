//! The rule on writing the formal arguments of a checker (IEEE 1800 §17.2).

use super::*;

impl Builder {
    /// "An input checker formal argument shall not be modified by a
    /// checker" (IEEE 1800 §17.2). The target of every assignment written
    /// where the formal is visible, in the checker or in one nested in it,
    /// is one that modifies it, whether it assigns the whole argument, a
    /// select or a member. A declaration that hides the formal is assigned
    /// instead of it.
    pub(super) fn check_checker_input_writes(&mut self) {
        let mut targets: HashMap<FileId, HashSet<TextRange>> = HashMap::new();
        let mut reported = HashSet::new();
        let mut reports = Vec::new();
        for reference in &self.references {
            if !self.written_in_a_checker(reference.scope) {
                continue;
            }
            let file = reference.file;
            let written = targets
                .entry(file)
                .or_insert_with(|| assigned_names(&self.files[file].parse.syntax()));
            let parsed = path::parse(&reference.node);
            let assigned = parsed
                .segments
                .last()
                .is_some_and(|last| written.contains(&last.node.text_range()));
            let Some(head) = identifier_head(&parsed).filter(|_| assigned) else {
                continue;
            };
            // `pk::a` names what a package declares.
            if parsed.links.first() == Some(&Link::Scope) {
                continue;
            }
            let used = Some(Use::at(file, &head.node));
            let Ok((symbol, _)) = lookup(&self.tables(), reference.scope, &head.text, used) else {
                continue;
            };
            let formal = &self.symbols[symbol];
            let input = formal.kind
                == SymbolKind::Port {
                    direction: Direction::Input,
                }
                && self.scopes[formal.scope].kind == ScopeKind::Checker;
            let range = head.node.text_range();
            if input && reported.insert((file, range)) {
                reports.push((
                    file,
                    range,
                    format!(
                        "`{}` is an input formal argument of a checker, which the checker shall not modify (§17.2)",
                        formal.name
                    ),
                ));
            }
        }
        for (file, range, message) in reports {
            self.error(file, range, message);
        }
    }
}
