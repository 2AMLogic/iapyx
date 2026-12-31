//! Array, bit and type queries whose result does not depend on the value of
//! the operand, so that they read none for the implicit list of `@*` (IEEE
//! 1800 §9.4.2.2, §20.6, §20.7): the rank of any type, the size or a bound of
//! a dimension of a fixed size, and the left or low bound and the direction of
//! a dynamic array or a queue.

use super::super::Builder;
use crate::names::build::{TypeName, TypeRef, UnpackedDimension};
use crate::names::{path, InstanceId, ScopeId, SymbolId, Target};
use crate::typing::ArrayDimension;
use iapyx_syntax::ast::{AstNode, DataType};
use iapyx_syntax::syntax::{SyntaxElement, SyntaxNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::SyntaxKind::{
    KW_const, KW_signed, KW_string, KW_unsigned, APOSTROPHE, ARG, ARG_LIST, BINARY_EXPR, CALL,
    CAST_EXPR, COLON, CONCAT, CONDITIONAL_EXPR, DASH_COLON, DATA_TYPE, EXPR, INSIDE_EXPR,
    MEMBER_EXPR, NET_DECL, NUMBER, PAREN_EXPR, PATH_EXPR, PATH_NAME, PLUS_COLON, REPLICATION,
    SELECT, STRUCT_MEMBER, UNARY_EXPR, VAR_DECL, WITH_CLAUSE,
};

/// What gives the size of a cast (§6.24).
enum CastSize {
    /// The cast operand, as for `signed'` and `const'`.
    Operand(SyntaxNode),
    /// The casting type or size.
    Target,
    /// The characters of the value, for a cast to `string` (§6.16).
    Value,
}

/// The first argument of a query, and what of its type the query needs.
pub(super) struct Operand {
    pub(super) node: SyntaxNode,
    /// Whether the type alone gives the result, however many elements a value
    /// of it holds: a number of dimensions or the name of the type.
    of_type_alone: bool,
    /// The dimension an array query asks for, counted from 1, and whether a
    /// dynamic array or a queue gives the same result for it at every size.
    /// `None` for `$bits` and for a dimension not written as a literal.
    dimension: Option<(usize, bool)>,
}

/// The operand of `call` when it queries the type of its first argument: the
/// later arguments of an array query are values.
pub(super) fn operand(call: &SyntaxNode, arguments: &SyntaxNode) -> Option<Operand> {
    if call.kind() != CALL {
        return None;
    }
    let callee = path::parse(&call.child_node(PATH_EXPR)?);
    let name = callee.segments.first()?.text.as_str();
    // Elements are indexed from 0 upward at every size (§7.5.1, §7.10.1),
    // and the direction is then -1 (§20.7).
    let (of_type_alone, at_every_size) = match name {
        "$dimensions" | "$unpacked_dimensions" | "$typename" => (true, None),
        "$left" | "$low" | "$increment" => (false, Some(true)),
        "$size" | "$right" | "$high" => (false, Some(false)),
        "$bits" => (false, None),
        _ => return None,
    };
    let dimension = match arguments.child_nodes(ARG).nth(1) {
        None => Some(1),
        Some(argument) => argument.text().to_string().trim().parse().ok(),
    };
    Some(Operand {
        node: arguments.child_node(ARG)?,
        of_type_alone,
        dimension: dimension.zip(at_every_size),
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
        readers: &[InstanceId],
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
        });
        if valued {
            return false;
        }
        if operand.of_type_alone {
            return true;
        }
        match self.dimension_of_type_alone(member, operand, ancestors, component) {
            Some(of_type_alone) => of_type_alone,
            None => !self.sizes(member, &operand.node, ancestors, component, readers),
        }
    }

    /// Whether the dimension an array query asks for gives its result by the
    /// type alone, when the operand is the name read through `member` and
    /// that dimension is an unpacked one, or one of an element of a fixed
    /// size. `None` leaves it to the size of the operand.
    fn dimension_of_type_alone(
        &self,
        member: Option<SymbolId>,
        operand: &Operand,
        ancestors: &[SyntaxNode],
        component: TextRange,
    ) -> Option<bool> {
        let (queried, at_every_size) = operand.dimension?;
        let mut node = operand.node.clone();
        while matches!(node.kind(), ARG | EXPR | PAREN_EXPR) {
            node = node.children().next()?;
        }
        if !matches!(node.kind(), PATH_EXPR | MEMBER_EXPR) || !holds(&node, component) {
            return None;
        }
        let (symbol, selected) = self.member_read(member?, ancestors, component)?;
        let (_, mut dimensions) = self.declared_shape(symbol);
        dimensions.truncate(dimensions.len().saturating_sub(selected));
        // The outermost dimension, the first a query counts, is last.
        let Some(index) = dimensions.len().checked_sub(queried) else {
            return self
                .has_fixed_size(symbol, selected + dimensions.len(), 0)
                .then_some(true);
        };
        match dimensions.get(index)? {
            UnpackedDimension::Evaluated(ArrayDimension::Fixed(_)) => Some(true),
            UnpackedDimension::Evaluated(
                ArrayDimension::Dynamic | ArrayDimension::Queue { .. },
            ) => Some(at_every_size),
            _ => None,
        }
    }

    /// Whether the value read at `component` can change the number of bits
    /// or elements of what the expression `node` gives (§11.6, §20.6.2). An
    /// expression this does not follow takes the size of the component.
    fn sizes(
        &self,
        member: Option<SymbolId>,
        node: &SyntaxNode,
        ancestors: &[SyntaxNode],
        component: TextRange,
        readers: &[InstanceId],
    ) -> bool {
        if !holds(node, component) {
            return false;
        }
        let any = |skipped: usize| {
            node.children()
                .skip(skipped)
                .any(|child| self.sizes(member, &child, ancestors, component, readers))
        };
        match node.kind() {
            INSIDE_EXPR => false,
            UNARY_EXPR | BINARY_EXPR if gives_one_bit(node) => false,
            ARG | EXPR | PAREN_EXPR | UNARY_EXPR | BINARY_EXPR | CONCAT => any(0),
            // A count that is no constant repeats a string (§11.4.12.2).
            REPLICATION => {
                node.children()
                    .next()
                    .is_some_and(|count| holds(&count, component))
                    || any(1)
            }
            // The condition picks between the sizes of the branches.
            CONDITIONAL_EXPR => {
                if node
                    .children()
                    .next()
                    .is_some_and(|condition| holds(&condition, component))
                {
                    !node
                        .children()
                        .skip(1)
                        .all(|branch| self.is_sized(member, &branch, ancestors, component, readers))
                } else {
                    any(1)
                }
            }
            CAST_EXPR => match self.cast_size(node, readers) {
                CastSize::Operand(operand) => {
                    self.sizes(member, &operand, ancestors, component, readers)
                }
                CastSize::Target => false,
                CastSize::Value => true,
            },
            _ => !member.is_some_and(|member| self.reads_fixed_size(member, ancestors, component)),
        }
    }

    /// Whether the size of what `node` gives is known from the types in it.
    fn is_sized(
        &self,
        member: Option<SymbolId>,
        node: &SyntaxNode,
        ancestors: &[SyntaxNode],
        component: TextRange,
        readers: &[InstanceId],
    ) -> bool {
        let all = |skipped: usize| {
            node.children()
                .skip(skipped)
                .all(|child| self.is_sized(member, &child, ancestors, component, readers))
        };
        match node.kind() {
            NUMBER | INSIDE_EXPR => true,
            UNARY_EXPR | BINARY_EXPR if gives_one_bit(node) => true,
            EXPR | PAREN_EXPR | UNARY_EXPR | BINARY_EXPR | CONCAT => all(0),
            REPLICATION | CONDITIONAL_EXPR => all(1),
            CAST_EXPR => match self.cast_size(node, readers) {
                CastSize::Operand(operand) => {
                    self.is_sized(member, &operand, ancestors, component, readers)
                }
                CastSize::Target => true,
                CastSize::Value => false,
            },
            _ if holds(node, component) => {
                member.is_some_and(|member| self.reads_fixed_size(member, ancestors, component))
            }
            PATH_EXPR => self.names_fixed_size(node, readers),
            _ => false,
        }
    }

    /// Whether the name `read` denotes something of a fixed size in each of
    /// the instances `readers` it is read for, or in all of them when that is
    /// empty: it can denote a different declaration in each.
    fn names_fixed_size(&self, read: &SyntaxNode, readers: &[InstanceId]) -> bool {
        let selected = path::parse(read)
            .segments
            .last()
            .map_or(0, |segment| indices(&segment.selects));
        let fixed = |target: Option<Target>| match target {
            Some(Target::Symbol(symbol) | Target::Member(symbol)) => {
                self.has_fixed_size(symbol, selected, 0)
            }
            _ => false,
        };
        let Some(reference) = self
            .references
            .iter()
            .rev()
            .find(|reference| reference.node == *read)
        else {
            return false;
        };
        if reference.sites.is_empty() {
            return fixed(reference.target);
        }
        reference
            .sites
            .iter()
            .filter(|site| readers.is_empty() || readers.contains(&site.instance))
            .all(|site| fixed(site.target))
    }

    fn cast_size(&self, cast: &SyntaxNode, readers: &[InstanceId]) -> CastSize {
        let target = cast
            .children_with_tokens()
            .take_while(|element| element.kind() != APOSTROPHE)
            .find(|element| !element.is_trivia());
        let keyword = target.as_ref().and_then(|target| match target {
            SyntaxElement::Token(token) => Some(token.kind()),
            SyntaxElement::Node(node) => node.first_token().map(|token| token.kind()),
        });
        match (keyword, target) {
            (Some(KW_const | KW_signed | KW_unsigned), _) => cast
                .children()
                .last()
                .map_or(CastSize::Value, CastSize::Operand),
            (Some(KW_string), _) => CastSize::Value,
            (_, Some(SyntaxElement::Node(name)))
                if name.kind() == PATH_EXPR && !self.names_fixed_size(&name, readers) =>
            {
                CastSize::Value
            }
            _ => CastSize::Target,
        }
    }

    /// Whether what the path naming `member` at `component` reads has a size
    /// its type alone gives.
    fn reads_fixed_size(
        &self,
        member: SymbolId,
        ancestors: &[SyntaxNode],
        component: TextRange,
    ) -> bool {
        self.member_read(member, ancestors, component)
            .is_some_and(|(member, selected)| self.has_fixed_size(member, selected, 0))
    }

    /// What the path naming `member` at `component` reads, and how many
    /// indices select within it. Only fields of a structure or union may
    /// follow the component: any other name is that of a method (§13.5.5).
    fn member_read(
        &self,
        mut member: SymbolId,
        ancestors: &[SyntaxNode],
        component: TextRange,
    ) -> Option<(SymbolId, usize)> {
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
        let mut selected = following
            .next()
            .map_or(0, |segment| indices(&segment.selects));
        for segment in following {
            let field = self
                .fields_of(member, selected, 0)
                .and_then(|fields| self.scopes[fields].symbols.get(&segment.text))?;
            member = *field;
            selected = indices(&segment.selects);
        }
        Some((member, selected))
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
                    DataType::cast(node.clone())
                } else {
                    node.child_node(DATA_TYPE).and_then(DataType::cast)
                };
                // A type that is one keyword has no node of its own. Any
                // other implicit type is a vector.
                let Some(data_type) = data_type else {
                    return !is_string(&node);
                };
                !is_string(data_type.syntax()) && self.has_fixed_fields(&data_type, members, depth)
            }
            TypeName::Resolved(resolved) => resolved.bit_width().is_some(),
            TypeName::Unknown => false,
        }
    }
}

/// How many dimensions `selects` take off: each index does, a slice not.
fn indices(selects: &[SyntaxNode]) -> usize {
    selects
        .iter()
        .filter(|select| {
            !select
                .children_with_tokens()
                .any(|element| matches!(element.kind(), COLON | PLUS_COLON | DASH_COLON))
        })
        .count()
}

fn holds(node: &SyntaxNode, range: TextRange) -> bool {
    let outer = node.text_range();
    outer.start <= range.start && range.end <= outer.end
}

/// Whether the operator of `node` gives one bit whatever its operands are:
/// a comparison, a logical operator or a reduction (§11.4).
fn gives_one_bit(node: &SyntaxNode) -> bool {
    let unary = node.kind() == UNARY_EXPR;
    node.children_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .filter(|token| !token.is_trivia())
        .any(|token| match token.text() {
            "!" => true,
            "&" | "|" | "^" | "~&" | "~|" | "~^" | "^~" => unary,
            "==" | "!=" | "===" | "!==" | "==?" | "!=?" | "<" | "<=" | ">" | ">=" | "&&" | "||"
            | "->" | "<->" => !unary,
            _ => false,
        })
}

fn is_string(written: &SyntaxNode) -> bool {
    written
        .children_with_tokens()
        .any(|element| element.kind() == KW_string)
}
