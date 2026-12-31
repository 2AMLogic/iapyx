//! Array, bit and type queries whose result does not depend on the value of
//! the operand, so that they read none for the implicit list of `@*` (IEEE
//! 1800 §9.4.2.2, §20.6, §20.7): the rank of any type, and the size or a bound
//! of a type of a fixed size.

use super::super::Builder;
use crate::names::build::{TypeName, TypeRef, UnpackedDimension};
use crate::names::{path, ScopeId, SymbolId};
use crate::typing::ArrayDimension;
use iapyx_syntax::ast::{AstNode, DataType};
use iapyx_syntax::syntax::SyntaxNode;
use iapyx_syntax::text::TextRange;
use iapyx_syntax::SyntaxKind::{
    KW_string, ARG, ARG_LIST, CALL, COLON, CONDITIONAL_EXPR, DASH_COLON, DATA_TYPE, MEMBER_EXPR,
    NET_DECL, PATH_EXPR, PATH_NAME, PLUS_COLON, SELECT, STRUCT_MEMBER, VAR_DECL, WITH_CLAUSE,
};

/// The first argument of a query, and what of its type the query needs.
pub(super) struct Operand {
    pub(super) node: SyntaxNode,
    /// Whether the type alone gives the result, however many elements a value
    /// of it holds: a number of dimensions or the name of the type.
    of_type_alone: bool,
}

/// The operand of `call` when it queries the type of its first argument: the
/// later arguments of an array query are values.
pub(super) fn operand(call: &SyntaxNode, arguments: &SyntaxNode) -> Option<Operand> {
    if call.kind() != CALL {
        return None;
    }
    let callee = path::parse(&call.child_node(PATH_EXPR)?);
    let of_type_alone = match callee.segments.first()?.text.as_str() {
        "$dimensions" | "$unpacked_dimensions" | "$typename" => true,
        "$bits" | "$size" | "$left" | "$right" | "$low" | "$high" | "$increment" => false,
        _ => return None,
    };
    Some(Operand {
        node: arguments.child_node(ARG)?,
        of_type_alone,
    })
}

impl Builder {
    /// Whether the query of `operand` needs only the type of what is read
    /// through the component `member` named at `component`, within
    /// `ancestors`. A component that selects, is passed on or has a method
    /// called within the operand is taken to be read.
    pub(super) fn only_typed_by(
        &self,
        member: Option<SymbolId>,
        operand: &Operand,
        ancestors: &[SyntaxNode],
        component: TextRange,
    ) -> bool {
        let outer = operand.node.text_range();
        let within = |node: &SyntaxNode| {
            let inner = node.text_range();
            outer.start <= inner.start && inner.end <= outer.end
        };
        // The result of a method, as that of `find`, may hold as many
        // elements as the value it is called on decides (§7.12).
        let valued = ancestors.iter().filter(|node| within(node)).any(|node| {
            matches!(node.kind(), SELECT | ARG_LIST | CALL | WITH_CLAUSE)
                || (node.kind() == MEMBER_EXPR
                    && node
                        .child_node(PATH_NAME)
                        .is_none_or(|name| name.text_range() != component))
                || (node.kind() == CONDITIONAL_EXPR
                    && node.children().next().is_some_and(|condition| {
                        let range = condition.text_range();
                        range.start <= component.start && component.end <= range.end
                    }))
        });
        if valued {
            return false;
        }
        operand.of_type_alone
            || member.is_some_and(|member| self.reads_fixed_size(member, ancestors, component))
    }

    /// Whether what the path naming `member` at `component` reads has a size
    /// its type alone gives. Only fields of a structure or union may follow
    /// the component: any other name is that of a method (§13.5.5).
    fn reads_fixed_size(
        &self,
        mut member: SymbolId,
        ancestors: &[SyntaxNode],
        component: TextRange,
    ) -> bool {
        let segments = ancestors
            .iter()
            .rev()
            .find(|node| node.kind() == PATH_EXPR)
            .map(|read| path::parse(read).segments)
            .unwrap_or_default();
        // A name written after parentheses is in no path, and nothing
        // follows it in the operand.
        let mut following = segments
            .iter()
            .skip_while(|segment| segment.node.text_range() != component);
        // Each index after a name takes off a dimension; a slice does not.
        let indices = |selects: &[SyntaxNode]| {
            selects
                .iter()
                .filter(|select| {
                    !select
                        .children_with_tokens()
                        .any(|element| matches!(element.kind(), COLON | PLUS_COLON | DASH_COLON))
                })
                .count()
        };
        let mut selected = following
            .next()
            .map_or(0, |segment| indices(&segment.selects));
        for segment in following {
            let Some(field) = self
                .fields_of(member, selected, 0)
                .and_then(|fields| self.scopes[fields].symbols.get(&segment.text))
            else {
                return false;
            };
            member = *field;
            selected = indices(&segment.selects);
        }
        self.has_fixed_size(member, selected, 0)
    }

    /// The type `symbol` is declared with and its unpacked dimensions.
    fn declared_shape(&self, symbol: SymbolId) -> (TypeRef, Vec<UnpackedDimension>) {
        let unnamed = TypeRef::unknown();
        let declared = self.named_types.get(&symbol).unwrap_or(&unnamed);
        let reference = self.substituted(declared, &[], 0);
        let mut dimensions = reference.shape.unpacked.clone();
        dimensions.extend(self.declared_dimensions(symbol, &[], 0));
        (reference, dimensions)
    }

    /// The fields of the structure or union `symbol` declares, after
    /// `selected` indices, when no unpacked dimension is left.
    fn fields_of(&self, symbol: SymbolId, selected: usize, depth: usize) -> Option<ScopeId> {
        let (reference, dimensions) = self.declared_shape(symbol);
        let selected = selected.checked_sub(dimensions.len())?;
        match reference.name {
            // A structure written in place with no packed dimension of its
            // own records its fields on the declaration alone.
            TypeName::Unknown => self.symbols[symbol].members,
            TypeName::Symbol(named) if named != symbol && depth <= 32 => {
                self.fields_of(named, selected, depth + 1)
            }
            TypeName::Inline { members, .. } => members,
            _ => None,
        }
    }

    /// Whether the declaration of `symbol`, which has no named type
    /// recorded, writes a type of a fixed size: in its own node, or in the
    /// one around it, as for `logic a, b;`.
    fn declares_fixed_type(&self, symbol: SymbolId, depth: usize) -> bool {
        let declaration = &self.symbols[symbol];
        let range = declaration.node.text_range();
        let holds = |node: &SyntaxNode| {
            let outer = node.text_range();
            outer.start <= range.start && range.end <= outer.end
        };
        let mut around = self.files[declaration.file].parse.syntax();
        while let Some(child) = around.children().find(|child| holds(child)) {
            if child.kind() == declaration.node.kind() && child.text_range() == range {
                break;
            }
            around = child;
        }
        let written = declaration.node.child_node(DATA_TYPE).or_else(|| {
            around
                .child_node(DATA_TYPE)
                // A type that is one keyword has no node of its own.
                .or_else(|| {
                    matches!(around.kind(), VAR_DECL | NET_DECL | STRUCT_MEMBER).then_some(around)
                })
        });
        written.is_some_and(|written| {
            written.child_node(PATH_EXPR).is_none()
                && !is_string(&written)
                && DataType::cast(written).is_none_or(|data_type| {
                    self.has_fixed_fields(&data_type, declaration.members, depth)
                })
        })
    }

    /// Whether the fields of `data_type`, declared in `members`, leave its
    /// size fixed. Those of a packed structure or union always do, as does a
    /// type that is neither.
    fn has_fixed_fields(
        &self,
        data_type: &DataType,
        members: Option<ScopeId>,
        depth: usize,
    ) -> bool {
        let structure = data_type.struct_decl().map(|decl| decl.is_packed());
        let union = data_type.union_decl().map(|decl| decl.is_packed());
        structure.or(union) != Some(false)
            || members.is_some_and(|members| {
                self.scopes[members]
                    .symbols
                    .values()
                    .all(|&field| self.has_fixed_size(field, 0, depth + 1))
            })
    }

    /// Whether what `symbol` declares, after `selected` indices, has a size
    /// its type alone gives. A type this does not follow has not.
    fn has_fixed_size(&self, symbol: SymbolId, selected: usize, depth: usize) -> bool {
        let declared = self.named_types.get(&symbol);
        let (reference, mut dimensions) = self.declared_shape(symbol);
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
            return self.declares_fixed_type(symbol, depth);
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
                !is_string(data_type.syntax()) && self.has_fixed_fields(&data_type, members, depth)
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
