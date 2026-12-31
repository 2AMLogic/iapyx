//! Array and bit queries of a fixed-size type, whose result does not depend
//! on the value of the operand, so that they read none for the implicit list
//! of `@*` (IEEE 1800 §9.4.2.2, §20.6.2, §20.7).

use super::super::Builder;
use crate::names::build::{TypeName, TypeRef, UnpackedDimension};
use crate::names::{path, SymbolId};
use crate::typing::ArrayDimension;
use iapyx_syntax::ast::{AstNode, DataType};
use iapyx_syntax::syntax::SyntaxNode;
use iapyx_syntax::text::TextRange;
use iapyx_syntax::SyntaxKind::{
    KW_string, ARG, ARG_LIST, CALL, COLON, CONDITIONAL_EXPR, DASH_COLON, DATA_TYPE, NET_DECL,
    PATH_EXPR, PLUS_COLON, SELECT, VAR_DECL,
};

/// The operand of `call` when it queries the type of its first argument: the
/// later arguments of an array query are values.
pub(super) fn operand(call: &SyntaxNode, arguments: &SyntaxNode) -> Option<SyntaxNode> {
    if call.kind() != CALL {
        return None;
    }
    let callee = path::parse(&call.child_node(PATH_EXPR)?);
    let queries = matches!(
        callee.segments.first()?.text.as_str(),
        "$bits"
            | "$typename"
            | "$size"
            | "$left"
            | "$right"
            | "$low"
            | "$high"
            | "$increment"
            | "$dimensions"
            | "$unpacked_dimensions"
    );
    queries.then(|| arguments.child_node(ARG)).flatten()
}

impl Builder {
    /// Whether the query of `operand` needs only the type of the component
    /// `member` named at `component`, within `ancestors`. A component that
    /// selects or is passed on within the operand is taken to be read.
    pub(super) fn only_typed_by(
        &self,
        member: Option<SymbolId>,
        operand: &SyntaxNode,
        ancestors: &[SyntaxNode],
        component: TextRange,
    ) -> bool {
        let outer = operand.text_range();
        let within = |node: &SyntaxNode| {
            let inner = node.text_range();
            outer.start <= inner.start && inner.end <= outer.end
        };
        let valued = ancestors.iter().filter(|node| within(node)).any(|node| {
            matches!(node.kind(), SELECT | ARG_LIST)
                || (node.kind() == CONDITIONAL_EXPR
                    && node.children().next().is_some_and(|condition| {
                        let range = condition.text_range();
                        range.start <= component.start && component.end <= range.end
                    }))
        });
        // Each index after the name takes off a dimension; a slice does not.
        let selected = ancestors
            .iter()
            .rev()
            .find(|node| node.kind() == PATH_EXPR)
            .and_then(|read| {
                path::parse(read)
                    .segments
                    .into_iter()
                    .find(|segment| segment.node.text_range() == component)
            })
            .map_or(0, |segment| {
                segment
                    .selects
                    .iter()
                    .filter(|select| {
                        !select.children_with_tokens().any(|element| {
                            matches!(element.kind(), COLON | PLUS_COLON | DASH_COLON)
                        })
                    })
                    .count()
            });
        !valued && member.is_some_and(|member| self.has_fixed_size(member, selected, 0))
    }

    /// Whether the declaration of `symbol`, which names no type, writes a
    /// built-in type of a fixed size: in its own node, or in the one around
    /// it, as for `logic a, b;`.
    fn declares_fixed_built_in(&self, symbol: SymbolId) -> bool {
        let symbol = &self.symbols[symbol];
        let range = symbol.node.text_range();
        let holds = |node: &SyntaxNode| {
            let outer = node.text_range();
            outer.start <= range.start && range.end <= outer.end
        };
        let mut around = self.files[symbol.file].parse.syntax();
        while let Some(child) = around.children().find(|child| holds(child)) {
            if child.kind() == symbol.node.kind() && child.text_range() == range {
                break;
            }
            around = child;
        }
        let written = symbol.node.child_node(DATA_TYPE).or_else(|| {
            around
                .child_node(DATA_TYPE)
                .or_else(|| matches!(around.kind(), VAR_DECL | NET_DECL).then_some(around))
        });
        written
            .is_some_and(|written| written.child_node(PATH_EXPR).is_none() && !is_string(&written))
    }

    /// Whether what `symbol` declares, after `selected` indices, has a size
    /// its type alone gives. A type this does not follow has not.
    fn has_fixed_size(&self, symbol: SymbolId, selected: usize, depth: usize) -> bool {
        let declared = self.named_types.get(&symbol);
        let unnamed = TypeRef::unknown();
        let reference: TypeRef = self.substituted(declared.unwrap_or(&unnamed), &[], 0);
        let mut dimensions = reference.shape.unpacked;
        dimensions.extend(self.declared_dimensions(symbol, &[], 0));
        dimensions.truncate(dimensions.len().saturating_sub(selected));
        let fixed = dimensions.iter().all(|dimension| {
            matches!(
                dimension,
                UnpackedDimension::Evaluated(ArrayDimension::Fixed(_))
            )
        });
        if !fixed || depth > 32 {
            return false;
        }
        // A variable of a built-in type has no type of its own recorded; its
        // declaration writes it.
        if declared.is_none() {
            return self.declares_fixed_built_in(symbol);
        }
        match reference.name {
            TypeName::Symbol(named) => named != symbol && self.has_fixed_size(named, 0, depth + 1),
            TypeName::Inline { node, members, .. } => {
                let data_type = if node.kind() == DATA_TYPE {
                    DataType::cast(node)
                } else {
                    node.child_node(DATA_TYPE).and_then(DataType::cast)
                };
                // An implicit type is a vector.
                let Some(data_type) = data_type else {
                    return true;
                };
                if is_string(data_type.syntax()) {
                    return false;
                }
                let structure = data_type.struct_decl().map(|decl| decl.is_packed());
                let union = data_type.union_decl().map(|decl| decl.is_packed());
                match structure.or(union) {
                    Some(true) => true,
                    Some(false) => members.is_some_and(|members| {
                        self.scopes[members]
                            .symbols
                            .values()
                            .all(|&field| self.has_fixed_size(field, 0, depth + 1))
                    }),
                    None => true,
                }
            }
            TypeName::Resolved(resolved) => resolved.bit_width().is_some(),
            TypeName::Unknown => false,
        }
    }
}

fn is_string(written: &SyntaxNode) -> bool {
    written
        .children_with_tokens()
        .any(|element| element.kind() == KW_string)
}
