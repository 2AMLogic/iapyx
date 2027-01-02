//! Procedural block names and the synthetic path segments shared by design lookup and display probes.

use std::collections::{HashMap, HashSet};

use iapyx_syntax::ast::{self, opened_scope, AstNode, GenerateKind, Item};
use iapyx_syntax::SyntaxKind::{BLOCK_ITEM, DECL_ITEM, NAME, PARAM_ASSIGN};
use iapyx_syntax::{SyntaxNode, TextRange};

use super::{nested_label, simple_name, Plan, ScopeId};
use crate::typing::scope::identifier_key;

/// The names of the blocks the scope of `container` declares, in source
/// order ([`ast::block_names`]). A control statement or a plain begin/end
/// can wrap a label without introducing a scope.
pub(in crate::elab) fn block_names(container: &SyntaxNode) -> Vec<SyntaxNode> {
    ast::block_names(container)
        .into_iter()
        .map(|(_, label)| label)
        .collect()
}

/// The blocks and loop headers that open scopes, in source order, each with
/// the label of its block.
pub(super) fn scoped_blocks(
    process: &SyntaxNode,
) -> impl Iterator<Item = (SyntaxNode, Option<SyntaxNode>)> + '_ {
    process.descendants().filter_map(|node| opened_scope(&node))
}

/// The declaration reached through a named block, with any unnamed
/// scopes around it. As in `block_segments`, a direct declaration wins
/// over one lifted through an anonymous parent, then source order wins.
pub(super) fn named_block(bodies: &[SyntaxNode], key: &str) -> Option<Vec<SyntaxNode>> {
    let mut indirect = None;
    for body in bodies {
        let mut parents = Vec::<SyntaxNode>::new();
        let mut nested = None::<TextRange>;
        for (block, label) in scoped_blocks(body) {
            let range = block.text_range();
            if range == body.text_range() || nested.is_some_and(|outer| outer.contains_range(range))
            {
                continue;
            }
            while parents
                .last()
                .is_some_and(|parent| parent.text_range().end <= range.start)
            {
                parents.pop();
            }
            let Some(label) = label else {
                parents.push(block);
                continue;
            };
            // Another named block must appear as a segment of its own.
            nested = Some(range);
            if label.first_token_text().map(identifier_key) == Some(key) {
                if parents.is_empty() {
                    return Some(vec![block]);
                }
                indirect.get_or_insert_with(|| parents.iter().cloned().chain([block]).collect());
            }
        }
    }
    indirect
}

impl super::Scope {
    /// An explicit instance reserves its name before its array bounds
    /// can be read. A path through it cannot fall through to an outer scope.
    pub(in crate::elab) fn declares_instance(&self, key: &str) -> bool {
        self.items.iter().any(|item| match item {
            GenerateKind::Item(Item::Instantiation(inst)) => inst
                .instances()
                .any(|instance| instance.name().map(identifier_key) == Some(key)),
            _ => false,
        })
    }

    /// The declaration of the task or the function `key` names here, which
    /// opens a scope of its own (IEEE 1800 §23.6).
    pub(super) fn subroutine(&self, key: &str) -> Option<&SyntaxNode> {
        self.items.iter().find_map(|item| {
            let (name, node) = match item {
                GenerateKind::Item(Item::Function(decl)) => (decl.name(), decl.syntax()),
                GenerateKind::Item(Item::Task(decl)) => (decl.name(), decl.syntax()),
                _ => return None,
            };
            (name.map(identifier_key) == Some(key)).then_some(node)
        })
    }

    /// A same-scope declaration that is not lowered to a design object.
    /// Explicit generate labels reserve names even in unselected branches.
    pub(in crate::elab) fn other_declaration(&self, name: &str) -> Option<SyntaxNode> {
        self.other_declaration_than(name, None)
    }

    /// [`Self::other_declaration`], passing over the declaration whose name
    /// is written at `own`: the other declaration of a name two items of
    /// the scope share, whichever of the two is written first.
    pub(in crate::elab) fn other_declaration_than(
        &self,
        name: &str,
        own: Option<iapyx_syntax::TextRange>,
    ) -> Option<SyntaxNode> {
        let key = identifier_key(name);
        let named = |node: &SyntaxNode| {
            Some(node.text_range()) != own
                && node
                    .first_token_text()
                    .is_some_and(|name| identifier_key(name) == key)
        };
        for item in &self.items {
            if let Some(node) = super::hierarchy::generate_construct(item) {
                let mut found = None;
                super::hierarchy::visit_generate_names(node, &mut |name, block| {
                    if identifier_key(name) == key && found.is_none() {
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
                    Item::Module(_) | Item::Interface(_) | Item::Program(_) => {
                        nested_label(item).filter(named)
                    }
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

    /// Each local definition and generate label of this scope in source
    /// order, by identifier key and name node. Alternatives of one
    /// construct can share a label. Count it once, even if no branch
    /// is selected (IEEE 1800-2017 §27.5).
    pub(in crate::elab) fn hierarchy_labels(&self) -> Vec<(String, SyntaxNode)> {
        let mut labels = Vec::new();
        let mut named = HashSet::new();
        for item in &self.items {
            if let Some(node) = super::hierarchy::generate_construct(item) {
                super::hierarchy::visit_generate_names(node, &mut |name, block| {
                    let key = simple_name(name);
                    if named.insert(key.clone()) {
                        labels.push((key, block.child_node(NAME).unwrap_or_else(|| block.clone())));
                    }
                });
            } else if let GenerateKind::Item(item) = item {
                if let Some(label) = nested_label(item) {
                    labels.push((simple_name(label.text()), label));
                }
            }
        }
        labels
    }

    /// Each genvar the scope declares: the key of its name and the node of
    /// the name in its declaration.
    pub(in crate::elab) fn genvar_declarations(
        &self,
    ) -> impl Iterator<Item = (String, SyntaxNode)> + '_ {
        self.items
            .iter()
            .filter_map(|item| match item {
                GenerateKind::Item(Item::Genvar(node)) => Some(node),
                _ => None,
            })
            .flat_map(|node| node.child_nodes(DECL_ITEM))
            .filter_map(|decl| decl.child_node(NAME))
            .filter_map(|name| {
                name.first_token_text()
                    .map(|text| (simple_name(text), name.clone()))
            })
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
        let at = |node: &SyntaxNode| super::loc(scope.file, node.text_range());
        let mut names = HashMap::new();
        for item in &scope.items {
            if let Some(node) = super::hierarchy::generate_construct(item) {
                super::hierarchy::visit_generate_names(node, &mut |name, block| {
                    names
                        .entry(simple_name(name))
                        .or_insert_with(|| NonValueName::GenerateBlock(at(block)));
                });
            } else if let GenerateKind::Item(Item::Genvar(decl)) = item {
                for decl in decl.child_nodes(DECL_ITEM) {
                    if let Some(name) = decl.first_token_text() {
                        names.insert(simple_name(name), NonValueName::Genvar(at(&decl)));
                    }
                }
            }
        }
        for &child in &scope.children {
            let child = &self.scopes[child];
            let Some(node) = &child.node else { continue };
            let kind = match child.kind {
                super::ScopeKind::Generate { .. } => NonValueName::GenerateBlock(at(node)),
                super::ScopeKind::Instance { .. } | super::ScopeKind::Gate { .. } => {
                    NonValueName::Instance(at(node))
                }
                super::ScopeKind::Top => continue,
            };
            names.entry(simple_name(child.identifier())).or_insert(kind);
        }
        // Without an implicit instance a local definition still hides
        // an outer name, but a path cannot descend through it.
        for item in &scope.items {
            if let GenerateKind::Item(item) = item {
                if let Some(label) = nested_label(item) {
                    names
                        .entry(simple_name(label.text()))
                        .or_insert(NonValueName::LocalDefinition(at(&label)));
                }
            }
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
                .extend(scope.declared_names.iter().cloned());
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
