//! Where a component of a virtual interface may be used (IEEE 1800 §25.9):
//! in a procedural statement alone, not in a continuous assignment, the
//! implicit one of a port or gate terminal connection and the procedural one
//! of §10.6 included, and not in a sensitivity list, the implicit one of
//! an `@*` statement and the inferred one of `always_comb` and `always_latch`
//! included.

mod query;
mod written;

pub(super) use written::{arguments_with_directions, defaults_with_directions};
pub(in crate::names) use written::{Callees as SubprogramCalls, SensitivityLists};

/// A component reached through a virtual interface, and where it is named.
pub(in crate::names) struct VirtualComponent {
    /// The lexical scope of the use, where its enclosing instantiation
    /// selects a local module or interface before a global definition.
    scope: ScopeId,
    file: FileId,
    node: SyntaxNode,
    /// Whether it is a net or a variable.
    signal: bool,
    /// The declaration of the component in its interface.
    member: Option<SymbolId>,
    /// The instances this read of the name was resolved for; empty when it
    /// was read once for all of them.
    readers: Vec<InstanceId>,
    name: String,
    text: String,
}

use super::{Builder, Cursor, ValueMembers, VirtualMember};
use crate::names::{path, ElementKind, FileId, InstanceId, ScopeId, SymbolId, SymbolKind};
use iapyx_syntax::ast::{is_expr, AstNode, EventControl};
use iapyx_syntax::syntax::SyntaxNode;
use iapyx_syntax::text::TextRange;
use iapyx_syntax::SyntaxKind;
use iapyx_syntax::SyntaxKind::{
    KW_always_comb, KW_always_latch, KW_assign, KW_automatic, KW_force, KW_static, ALWAYS,
    ARG_LIST, BLOCKING_ASSIGN, CALL, CLASS_DECL, CONT_ASSIGN, DECL_ITEM, EQ, EVENT_CONTROL,
    FOR_SPEC, INITIAL, INSTANTIATION, LVALUE, MEMBER_EXPR, MODULE_HEADER, NET_DECL, NEW_EXPR,
    NONBLOCKING_ASSIGN, PATH_EXPR, PORT_CONNECTION, PROCD_ASSIGN, SELECT, STMT, VAR_DECL,
    WAIT_STMT,
};

impl Builder {
    /// Notes the component `name` of the virtual interface `ty`, read or
    /// written at `node`, for [`Builder::report_virtual_components`]. A member
    /// not reached through a virtual interface is none.
    pub(super) fn check_virtual_component(
        &self,
        ty: &ValueMembers,
        name: &str,
        receiver_indices: usize,
        (scope, file): (ScopeId, FileId),
        node: &SyntaxNode,
        text: &str,
    ) {
        let Some(virtual_interface) = ty.virtual_interface.as_ref() else {
            return;
        };
        // A method of an array of virtual interfaces is no component.
        if receiver_indices < ty.unpacked_rank {
            return;
        }
        let Some(VirtualMember::Found(member)) = self.virtual_member(virtual_interface, name)
        else {
            return;
        };
        self.virtual_components.borrow_mut().push(VirtualComponent {
            scope,
            file,
            node: node.clone(),
            signal: self.is_signal(&member),
            member: match member {
                Cursor::Symbol(symbol) | Cursor::Member(symbol) => Some(symbol),
                _ => None,
            },
            readers: Vec::new(),
            name: name.to_owned(),
            text: text.to_owned(),
        });
    }

    /// Notes that the components recorded since there were `first` of them
    /// were read for the instances `readers`, unless a narrower read said so.
    pub(super) fn read_components_in(&self, first: usize, readers: &[InstanceId]) {
        for component in self.virtual_components.borrow_mut().iter_mut().skip(first) {
            if component.readers.is_empty() {
                component.readers = readers.to_vec();
            }
        }
    }

    /// Reports each component of a virtual interface used where the standard
    /// does not let one be, once, however many instances read the name. It
    /// follows the resolution of every scope: what a sensitivity list holds
    /// depends on what a procedure calls, wherever that is declared.
    pub(super) fn report_virtual_components(&mut self) {
        for component in self.virtual_components.take() {
            let Some(used_in) = self.non_procedural_context(&component) else {
                continue;
            };
            let VirtualComponent {
                file,
                node,
                name,
                text,
                ..
            } = component;
            let range = node.text_range();
            let message = format!(
                "`{name}` is reached through a virtual interface, whose components shall not be used in {used_in} (§25.9) ({text})"
            );
            if !self
                .diagnostics
                .iter()
                .any(|seen| seen.file == file && seen.range == range && seen.message == message)
            {
                self.error(file, range, message);
            }
        }
    }

    /// What a connection of `instantiation` is, when it is an implicit
    /// continuous assignment: a terminal of a gate, which names no
    /// definition, or a port connection of a module, an interface, a program
    /// or a primitive (§23.3.3). The actual of a checker instance is none
    /// (§17.3).
    fn connected_in(
        &self,
        component: &VirtualComponent,
        instantiation: &SyntaxNode,
    ) -> Option<&'static str> {
        if self
            .procedural_instantiations
            .contains_key(&(component.file, instantiation.text_range().start))
        {
            return None;
        }
        let Some(type_node) = instantiation.child_node(PATH_EXPR) else {
            return Some("a gate terminal connection");
        };
        let definition = self.instance_definition(component.scope, &path::parse(&type_node))?;
        match self.symbols[definition].kind {
            SymbolKind::Element(element) => {
                let kind = self.elements[element].kind;
                (kind.is_instantiated() || kind == ElementKind::Primitive)
                    .then_some("a port connection")
            }
            _ => None,
        }
    }

    /// Whether a member is a net or a variable, which alone an implicit
    /// sensitivity list takes (§9.4.2.2).
    fn is_signal(&self, member: &Cursor) -> bool {
        let (&Cursor::Symbol(symbol) | &Cursor::Member(symbol)) = member else {
            return false;
        };
        matches!(
            self.symbols[symbol].kind,
            SymbolKind::Net
                | SymbolKind::Var
                | SymbolKind::Port { .. }
                | SymbolKind::PortAlias
                | SymbolKind::ModportAlias
                | SymbolKind::ClockingSignal
        )
    }

    /// What the name of `component` is part of, when that is a continuous
    /// assignment, a net declaration assignment (§10.3) and a port or gate
    /// terminal connection included, a procedural continuous assignment
    /// (§10.6), or a sensitivity list. An explicit event control is checked
    /// here when it introduces an `always` procedure.
    ///
    /// The list of `@*` includes nets and variables the statement reads. It
    /// excludes a query that needs only a type (§20.6, §20.7), reads confined to a `wait`
    /// condition or an event control. A destination, including an output
    /// argument (§13.5.1), contributes the reads in its indices (§9.4.2.2).
    ///
    /// The list of `always_comb` and `always_latch` is moreover without what
    /// the procedure writes, anywhere in it or in a function it calls, and
    /// holds what such a function reads (§9.2.2.2.1, §9.2.2.3).
    fn non_procedural_context(&self, component: &VirtualComponent) -> Option<&'static str> {
        let (file, signal) = (component.file, component.signal);
        let range = component.node.text_range();
        let readers = &component.readers;
        let holds = |node: &SyntaxNode| node.text_range().contains_range(range);
        let mut node = self.files[file].parse.syntax();
        // The innermost instantiation around the text.
        let mut instantiation = None;
        // Whether an implicit list includes reads here, and whether this
        // occurrence only designates a destination.
        let mut implicit = false;
        let mut target = false;
        // The operand of the innermost array or bit query around the text.
        let mut queried = None;
        // The `always_comb` or `always_latch` around the text, and the nodes
        // the text is part of.
        let mut inferred = None;
        let mut ancestors = Vec::new();
        while let Some(child) = node.children().find(|child| holds(child)) {
            match (node.kind(), child.kind()) {
                (_, CONT_ASSIGN) => return Some("a continuous assignment"),
                (ALWAYS, EVENT_CONTROL) => return Some("a sensitivity list"),
                (ALWAYS, STMT)
                    if has_token(&node, KW_always_comb) || has_token(&node, KW_always_latch) =>
                {
                    inferred = Some(node.clone());
                    implicit = signal;
                }
                // A leading control is a child of the process. A nested
                // timing statement holds the control beside its body.
                (ALWAYS | INITIAL | STMT, STMT) if has_implicit_list(&node) => implicit = signal,
                (_, EVENT_CONTROL) => implicit = false,
                (WAIT_STMT, _) if is_expr(&child) => implicit = false,
                (_, PROCD_ASSIGN) if is_continuous(&child) => {
                    return Some("a procedural continuous assignment");
                }
                // A compound assignment and `++` read their target; their
                // operators are tokens other than a plain `=`.
                (BLOCKING_ASSIGN, LVALUE) => target = has_token(&node, EQ),
                // The remaining procedural assignment forms release or
                // deassign their destination without reading it (§10.6).
                (NONBLOCKING_ASSIGN | PROCD_ASSIGN, LVALUE) => target = true,
                (CALL | MEMBER_EXPR | NEW_EXPR, ARG_LIST) if signal => {
                    target = self.output_actual(file, &node, &child, range, readers);
                    let operand = query::operand(&node, &child);
                    queried = operand.filter(|operand| holds(&operand.node)).or(queried);
                }
                (_, SELECT) => target = false,
                // The value of a net, not its dimensions before the `=`.
                (NET_DECL, DECL_ITEM) | (VAR_DECL, DECL_ITEM)
                    if node.kind() == NET_DECL
                        || self
                            .nettype_declarations
                            .contains(&(file, child.text_range().start)) =>
                {
                    if follows_equals(&child, range) {
                        return Some("a continuous assignment");
                    }
                }
                // A static variable is initialized once, before the
                // processes start, not when the statement runs (§6.21). The
                // header of a `for` loop initializes its variable each time
                // the loop is entered (§12.7.1).
                (VAR_DECL, DECL_ITEM)
                    if follows_equals(&child, range)
                        && ancestors
                            .last()
                            .is_none_or(|parent: &SyntaxNode| parent.kind() != FOR_SPEC)
                        && is_static_local(&ancestors, &node) =>
                {
                    implicit = false;
                }
                (INSTANTIATION, _) => instantiation = Some(node.clone()),
                _ => {}
            }
            ancestors.push(node.clone());
            if child.kind() == PORT_CONNECTION {
                if let Some(used_in) = instantiation
                    .as_ref()
                    .and_then(|i| self.connected_in(component, i))
                {
                    return Some(used_in);
                }
            }
            node = child;
        }
        ancestors.push(node);
        let read = written::read_expression(&ancestors);
        if queried.is_some_and(|operand| {
            self.only_typed_by(component.member, &operand, &ancestors, range, readers)
        }) {
            return None;
        }
        let listed = implicit
            && !target
            && !inferred.zip(read).is_some_and(|(procedure, read)| {
                self.procedure_writes((file, &procedure), (file, read), range)
            });
        let called = signal
            && !target
            && read.is_some_and(|read| self.read_by_called_function(file, read, range));
        (listed || called).then_some("a sensitivity list")
    }
}

/// Whether `range` is in the value `item` assigns, after its `=`.
fn follows_equals(item: &SyntaxNode, range: TextRange) -> bool {
    item.children_with_tokens()
        .any(|element| element.kind() == EQ && element.text_range().end <= range.start)
}

/// Whether the variables `declaration` declares within `ancestors`, inside a
/// procedure or a subroutine, are static: as it says, and otherwise unless
/// what encloses it is `automatic` or a class (§6.21, §8.6).
fn is_static_local(ancestors: &[SyntaxNode], declaration: &SyntaxNode) -> bool {
    std::iter::once(declaration)
        .chain(ancestors.iter().rev())
        .find_map(|node| {
            if has_token(node, KW_static) && node == declaration {
                Some(true)
            } else if has_token(node, KW_automatic)
                || node
                    .child_node(MODULE_HEADER)
                    .is_some_and(|header| has_token(&header, KW_automatic))
                || node.kind() == CLASS_DECL
            {
                Some(false)
            } else {
                None
            }
        })
        .unwrap_or(true)
}

/// Whether `node` has a token of `kind` as a child of its own.
fn has_token(node: &SyntaxNode, kind: SyntaxKind) -> bool {
    node.children_with_tokens()
        .any(|element| element.kind() == kind)
}

/// Whether `@*` or `@(*)` controls the statement directly inside `node`.
fn has_implicit_list(node: &SyntaxNode) -> bool {
    node.child_node(EVENT_CONTROL)
        .is_some_and(|control| EventControl::from_syntax(control).is_implicit())
}

/// Whether a procedural assignment is `assign` or `force`, which drive their
/// target continuously (§10.6); `deassign` and `release` assign nothing.
fn is_continuous(node: &SyntaxNode) -> bool {
    has_token(node, KW_assign) || has_token(node, KW_force)
}
