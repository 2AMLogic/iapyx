//! Where a component of a virtual interface may be used (IEEE 1800 §25.9):
//! in a procedural statement alone, not in a continuous assignment, the
//! implicit one of a port or gate terminal connection included, and not in a
//! sensitivity list.

use super::{Builder, ValueMembers, VirtualMember};
use crate::names::{path, ElementKind, FileId, SymbolKind};
use iapyx_syntax::syntax::SyntaxNode;
use iapyx_syntax::text::TextRange;
use iapyx_syntax::SyntaxKind::{
    ALWAYS, CONT_ASSIGN, DECL_ITEM, EQ, EVENT_CONTROL, INSTANTIATION, NET_DECL, PATH_EXPR,
    PORT_CONNECTION, VAR_DECL,
};

impl Builder {
    /// The report of the component `name` of the virtual interface `ty`,
    /// read at `node`, when it is read where the standard does not let a
    /// component of a virtual interface be used. `None` when the member is
    /// not reached through a virtual interface.
    pub(super) fn virtual_component_problem(
        &self,
        ty: &ValueMembers,
        name: &str,
        receiver_indices: usize,
        file: FileId,
        node: &SyntaxNode,
        text: &str,
    ) -> Option<String> {
        let virtual_interface = ty.virtual_interface.as_ref()?;
        // A method of an array of virtual interfaces is no component.
        if receiver_indices < ty.unpacked_rank
            || !matches!(
                self.virtual_member(virtual_interface, name),
                Some(VirtualMember::Found(_))
            )
        {
            return None;
        }
        let used_in = self.non_procedural_context(file, node.text_range())?;
        Some(format!(
            "`{name}` is reached through a virtual interface, whose components shall not be used in {used_in} (§25.9) ({text})"
        ))
    }

    /// Report [`Builder::virtual_component_problem`] once, however many
    /// instances read the name.
    pub(super) fn check_virtual_component(
        &mut self,
        ty: &ValueMembers,
        name: &str,
        receiver_indices: usize,
        file: FileId,
        node: &SyntaxNode,
        text: &str,
    ) {
        let Some(message) =
            self.virtual_component_problem(ty, name, receiver_indices, file, node, text)
        else {
            return;
        };
        let range = node.text_range();
        if !self
            .diagnostics
            .iter()
            .any(|seen| seen.file == file && seen.range == range && seen.message == message)
        {
            self.error(file, range, message);
        }
    }

    /// What a connection of `instantiation` is, when it is an implicit
    /// continuous assignment: a terminal of a gate, which names no
    /// definition, or a port connection of a module, an interface, a program
    /// or a primitive (§23.3.3). The actual of a checker instance is none
    /// (§17.3).
    fn connected_in(&self, instantiation: &SyntaxNode) -> Option<&'static str> {
        let Some(type_node) = instantiation.child_node(PATH_EXPR) else {
            return Some("a gate terminal connection");
        };
        let definition = self.instance_definition(&path::parse(&type_node))?;
        match self.symbols[definition].kind {
            SymbolKind::Element(element) => {
                let kind = self.elements[element].kind;
                (kind.is_instantiated() || kind == ElementKind::Primitive)
                    .then_some("a port connection")
            }
            _ => None,
        }
    }

    /// What the text at `range` is part of, when that is a continuous
    /// assignment, a net declaration assignment (§10.3) and a port or gate
    /// terminal connection included, or the sensitivity list of an `always` procedure: the event control written
    /// before its statement. An event control within a statement is a
    /// procedural one.
    fn non_procedural_context(&self, file: FileId, range: TextRange) -> Option<&'static str> {
        let holds = |node: &SyntaxNode| {
            let outer = node.text_range();
            outer.start <= range.start && range.end <= outer.end
        };
        let mut node = self.files[file].parse.syntax();
        // The innermost instantiation around the text.
        let mut instantiation = None;
        while let Some(child) = node.children().find(|child| holds(child)) {
            match (node.kind(), child.kind()) {
                (_, CONT_ASSIGN) => return Some("a continuous assignment"),
                (ALWAYS, EVENT_CONTROL) => return Some("a sensitivity list"),
                // The value of a net, not its dimensions before the `=`.
                (NET_DECL, DECL_ITEM) | (VAR_DECL, DECL_ITEM)
                    if node.kind() == NET_DECL
                        || self
                            .nettype_declarations
                            .contains(&(file, child.text_range().start)) =>
                {
                    let assigned = child.children_with_tokens().any(|element| {
                        element.kind() == EQ && element.text_range().end <= range.start
                    });
                    if assigned {
                        return Some("a continuous assignment");
                    }
                }
                (INSTANTIATION, _) => instantiation = Some(node.clone()),
                _ => {}
            }
            if child.kind() == PORT_CONNECTION {
                if let Some(used_in) = instantiation.as_ref().and_then(|i| self.connected_in(i)) {
                    return Some(used_in);
                }
            }
            node = child;
        }
        None
    }
}
