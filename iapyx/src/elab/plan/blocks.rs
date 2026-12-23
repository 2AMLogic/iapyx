//! Procedural block names and the synthetic path segments shared by design lookup and display probes.

use std::collections::{HashMap, HashSet};

use iapyx_syntax::ast::{AstNode, GenerateKind, Item, Stmt};
use iapyx_syntax::SyntaxKind::{
    BLOCK_ITEM, DECL_ITEM, FOREACH_STMT, FOR_SPEC, FOR_STMT, NAME, PARAM_ASSIGN, VAR_DECL,
};
use iapyx_syntax::{SyntaxNode, TextRange};

use super::{simple_name, Plan, ScopeId};

/// The block labels declared directly inside this process, block or loop, in
/// source order. A control statement or a plain begin/end can wrap a label
/// without introducing a scope.
pub(in crate::elab) fn block_names(container: &SyntaxNode) -> Vec<SyntaxNode> {
    use iapyx_syntax::SyntaxKind::*;
    let mut names = Vec::new();
    let mut pending: Vec<_> = container.children().collect();
    while let Some(node) = pending.pop() {
        if matches!(node.kind(), SEQ_BLOCK | PAR_BLOCK | STMT) {
            if let Some(label) = node.child_node(NAME) {
                names.push(label);
                continue;
            }
            if node.child_node(BLOCK_ITEM).is_some() {
                continue;
            }
        }
        match node.kind() {
            FOREACH_STMT => continue,
            FOR_STMT
                if node
                    .child_node(FOR_SPEC)
                    .is_some_and(|spec| spec.child_node(VAR_DECL).is_some()) =>
            {
                continue
            }
            EXPR | LVALUE | ATTRIBUTE => continue,
            _ => pending.extend(node.children()),
        }
    }
    names.reverse();
    names
}

/// The blocks and loop headers that open scopes, in source order. The
/// statement carries a prefix label; the inner node identifies the scope.
/// A `foreach` opens one for its loop variables, whether or not it names
/// any (IEEE 1800 §12.7.3).
pub(super) fn scoped_blocks(
    process: &SyntaxNode,
) -> impl Iterator<Item = (SyntaxNode, Option<SyntaxNode>)> + '_ {
    process.descendants().filter_map(|node| {
        if node.kind() == FOR_STMT {
            node.child_node(FOR_SPEC)?.child_node(VAR_DECL)?;
            return Some((node, None));
        }
        if node.kind() == FOREACH_STMT {
            return Some((node, None));
        }
        let statement = Stmt::cast(node)?;
        let (block, label) = statement.block_scope()?;
        (label.is_some() || block.child_node(BLOCK_ITEM).is_some()).then(|| (block.clone(), label))
    })
}

impl super::Scope {
    /// A same-scope declaration that is not lowered to a design object.
    /// Explicit generate labels reserve names even in unselected branches.
    pub(in crate::elab) fn other_declaration(&self, name: &str) -> Option<SyntaxNode> {
        let key = simple_name(name);
        let named = |node: &SyntaxNode| {
            node.first_token_text()
                .is_some_and(|name| simple_name(name) == key)
        };
        for item in &self.items {
            if let Some(node) = super::hierarchy::generate_construct(item) {
                let mut found = None;
                super::hierarchy::visit_generate_names(node, &mut |name, block| {
                    if simple_name(name) == key && found.is_none() {
                        found = block.child_node(NAME);
                    }
                });
                if found.is_some() {
                    return found;
                }
            } else if let GenerateKind::Item(item) = item {
                let found = match item {
                    Item::Instantiation(inst) => inst
                        .instances()
                        .filter_map(|instance| instance.syntax().child_node(NAME))
                        .find(named),
                    Item::Genvar(node) => node
                        .child_nodes(DECL_ITEM)
                        .filter_map(|decl| decl.child_node(NAME))
                        .find(named),
                    Item::Process(_) => None,
                    _ => item.syntax().child_node(NAME).filter(named),
                };
                if found.is_some() {
                    return found;
                }
            }
        }
        None
    }
}

/// All blocks that would appear immediately under one named hierarchy path.
/// Anonymous ancestors are omitted until two names would otherwise coincide.
#[derive(Default)]
struct Namespace {
    occupied: HashSet<String>,
    anonymous: Vec<TextRange>,
    /// Named children lifted through an anonymous parent, in declaration order.
    indirect: Vec<(String, TextRange, TextRange)>,
}

impl Namespace {
    fn assign(mut self, segments: &mut HashMap<TextRange, usize>) {
        // Reserve the plain path for the first indirect child if no direct
        // declaration owns it. Save the others for qualification by their parent.
        let qualified: Vec<_> = self
            .indirect
            .into_iter()
            .filter_map(|(name, child, parent)| {
                (!self.occupied.insert(name)).then_some((child, parent))
            })
            .collect();
        let mut free = (1..).filter(|n| !self.occupied.contains(&format!("unnamedblk{n}")));
        for range in self.anonymous {
            segments.insert(range, free.next().expect("finite set of reserved names"));
        }
        for (child, parent) in qualified {
            segments.insert(child, segments[&parent]);
        }
    }
}

/// During a depth-first walk, each open block records the namespace its
/// children render in. Anonymous blocks share their parent's namespace.
struct OpenBlock {
    range: TextRange,
    namespace: usize,
    anonymous: bool,
}

impl Plan {
    /// Hierarchy declarations are visible before their children are lowered.
    /// Index by the identifier, including for arrays and generate loops.
    pub(in crate::elab) fn hierarchy_names(
        &self,
        id: ScopeId,
    ) -> HashMap<String, super::super::NonValueName> {
        use super::super::NonValueName;
        let scope = &self.scopes[id];
        let mut names: HashMap<_, _> = scope
            .genvars
            .iter()
            .map(|name| (simple_name(name), NonValueName::Genvar))
            .collect();
        for item in &scope.items {
            if let Some(node) = super::hierarchy::generate_construct(item) {
                super::hierarchy::visit_generate_names(node, &mut |name, _| {
                    names.insert(simple_name(name), NonValueName::GenerateBlock);
                });
            }
        }
        for &child in &scope.children {
            let child = &self.scopes[child];
            let kind = match child.kind {
                super::ScopeKind::Generate { .. } => NonValueName::GenerateBlock,
                super::ScopeKind::Instance { .. } | super::ScopeKind::Gate { .. } => {
                    NonValueName::Instance
                }
                super::ScopeKind::Top => continue,
            };
            names.insert(simple_name(child.identifier()), kind);
        }
        names
    }

    pub(in crate::elab) fn block_segments<'a>(
        &self,
        scope: ScopeId,
        objects: impl Iterator<Item = &'a str>,
    ) -> HashMap<TextRange, usize> {
        let scope = &self.scopes[scope];
        let mut spaces = vec![Namespace::default()];
        // The processes of the scope, and the bodies of its tasks and
        // functions, whose blocks without a name are told apart the same way.
        let bodies: Vec<&SyntaxNode> = scope
            .items
            .iter()
            .filter_map(|item| match item {
                GenerateKind::Item(Item::Function(decl)) => Some(decl.syntax()),
                GenerateKind::Item(Item::Task(decl)) => Some(decl.syntax()),
                _ => None,
            })
            .collect();
        for process in scope.processes.iter().chain(bodies) {
            let mut parents = Vec::<OpenBlock>::new();
            for (node, label) in scoped_blocks(process) {
                let range = node.text_range();
                while parents
                    .last()
                    .is_some_and(|outer| outer.range.end <= range.start)
                {
                    parents.pop();
                }
                let parent = parents.last();
                let space = parent.map_or(0, |block| block.namespace);
                if let Some(name) = label.as_ref().and_then(SyntaxNode::first_token_text) {
                    let name = simple_name(name);
                    if let Some(parent) = parent.filter(|block| block.anonymous) {
                        spaces[space].indirect.push((name, range, parent.range));
                    } else {
                        spaces[space].occupied.insert(name);
                    }
                    parents.push(OpenBlock {
                        range,
                        namespace: spaces.len(),
                        anonymous: false,
                    });
                    spaces.push(Namespace {
                        occupied: declared_names(&node),
                        ..Namespace::default()
                    });
                } else {
                    spaces[space].anonymous.push(range);
                    parents.push(OpenBlock {
                        range,
                        namespace: space,
                        anonymous: true,
                    });
                }
            }
        }
        let mut segments = HashMap::new();
        if spaces.iter().any(|space| !space.anonymous.is_empty()) {
            spaces[0]
                .occupied
                .extend(scope.declared_names.iter().map(|name| simple_name(name)));
            spaces[0].occupied.extend(objects.map(simple_name));
            spaces[0].occupied.extend(
                scope
                    .children
                    .iter()
                    .map(|&id| simple_name(self.scopes[id].identifier())),
            );
            for space in spaces {
                space.assign(&mut segments);
            }
        }
        segments
    }
}

fn declared_names(block: &SyntaxNode) -> HashSet<String> {
    block
        .child_nodes(BLOCK_ITEM)
        .filter_map(|item| item.child_after_attributes())
        .flat_map(|decl| {
            decl.child_nodes(DECL_ITEM)
                .chain(decl.child_nodes(PARAM_ASSIGN))
        })
        .filter_map(|item| item.child_text(NAME).map(simple_name))
        .collect()
}
