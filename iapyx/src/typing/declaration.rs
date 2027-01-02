//! Data types and bindings read from declarations: what a `data_type`, a
//! parameter, a variable, a port, a typedef or a cast writes (IEEE 1364-2005
//! §3.11, §3.12; IEEE 1800-2017 §6.18, §6.24, §7.2, §7.3, §6.19, §A.2.2.1).

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};
use iapyx_value::{Bit, Sign, Vec4};

use crate::design::TimeScale;
use crate::time_rules;
use crate::typing::constructs::flag;
use crate::typing::data_type::{
    ArrayDimension, ArrayType, DataType, ElementType, EnumName, EnumType, Member, PackedArrayType,
    Range, RealType, StructType, VectorType,
};
use crate::typing::diagnostics::Diagnostics;
use crate::typing::evaluator::{
    checked_repeat, checked_total, Context, Evaluated, Evaluator, Unwrapped, SELF,
};
use crate::typing::expr::{index_number, undetermined_parameter_read, Index};
use crate::typing::literal::{self, MAX_WIDTH};
use crate::typing::scope::{identifier_key, Binding, FunctionReturnTypes, MapScope, Resolver};
use crate::typing::value::Value;

/// The operators that compare two type references (IEEE 1800-2017 §6.23), as
/// a report names them.
const TYPE_COMPARISONS: &str = "`==`, `!=`, `===` or `!==`";

/// The report of a type reference that stands where a value is read.
pub(super) const TYPE_AS_VALUE: &str = "`type ( expression )` is a type, not a value: it is compared with another `type ( expression )` by `==`, `!=`, `===` or `!==`, or in a `case`";

/// The report of a packed dimension after a type reference, which the grammar
/// does not give it (IEEE 1800-2017 §6.23, Annex A.2.2.1). Elaboration and the
/// typing layer read the same declarations, so both say it in these words and
/// under one code, and it is reported once whichever reads it first.
pub(crate) const TYPE_OPERATOR_RANGE: &str = "the type operator takes no range";

/// The parts of a type as a declaration writes them, before the names.
#[derive(Default)]
struct TypeParts {
    /// The one keyword of the type: `logic`, `int`, `real`, `string`.
    element: Option<DataType>,
    signing: Option<Sign>,
    dims: Vec<Range>,
    unpacked: Vec<ArrayDimension>,
    void: bool,
    /// A struct, a union or an enum written in place, or the type of a
    /// `DATA_TYPE` node.
    record: Option<DataType>,
    /// The type is a `type ( ... )` reference, which takes no packed
    /// dimension.
    type_operator: bool,
    /// Keep the position of a type name for source-order checks.
    named: Option<SyntaxNode>,
}

impl TypeParts {
    /// An implicit base can still have explicit signing and packed dimensions.
    fn implicit_base(&self) -> bool {
        self.element.is_none() && self.record.is_none() && self.named.is_none() && !self.void
    }

    fn is_empty(&self) -> bool {
        self.implicit_base() && self.signing.is_none() && self.dims.is_empty()
    }
}

/// The keywords that open a declaration and are no part of its type.
fn is_declaration_keyword(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::KW_parameter
            | SyntaxKind::KW_localparam
            | SyntaxKind::KW_specparam
            | SyntaxKind::KW_input
            | SyntaxKind::KW_output
            | SyntaxKind::KW_inout
            | SyntaxKind::KW_ref
            | SyntaxKind::KW_function
            | SyntaxKind::KW_typedef
            | SyntaxKind::KW_type
            | SyntaxKind::KW_local
            | SyntaxKind::KW_const
            | SyntaxKind::KW_var
            | SyntaxKind::KW_automatic
            | SyntaxKind::KW_static
    )
}

/// The most names a range of an enum name declares (IEEE 1800-2017 §6.19).
/// The standard sets no limit; a tool does, and a wider range is reported
/// rather than declared.
const MAX_ENUM_RANGE: u128 = 1 << 16;

/// Expand one member in declaration order (IEEE 1800-2017 §6.19).
pub(crate) fn enum_member_names(
    identifier: &str,
    dimension: Option<SyntaxNode>,
) -> Result<impl ExactSizeIterator<Item = String> + '_, (TextRange, String)> {
    let sequence = dimension.map(enum_name_sequence).transpose()?;
    let count = sequence.map_or(1, |(_, _, count)| count);
    Ok((0..count).map(move |index| match sequence {
        None => identifier.to_owned(),
        Some((first, step, _)) => format!("{identifier}{}", first + step * index as i128),
    }))
}

/// First suffix, increment and number of members in a written range.
fn enum_name_sequence(dimension: SyntaxNode) -> Result<(i128, i128, usize), (TextRange, String)> {
    let bounds = ast::exprs(&dimension)
        .map(|bound| enum_name_number(&bound))
        .collect::<Result<Vec<_>, _>>()?;
    let at = dimension.text_range();
    let (first, last) = match bounds.as_slice() {
        [0] => return Err((at, "the range of an enum name names no name".to_owned())),
        [count] => (0, count - 1),
        [first, last] => (*first, *last),
        _ => {
            return Err((
                at,
                "the range of an enum name is `[n]` or `[n:m]`".to_owned(),
            ))
        }
    };
    // Both endpoints are nonnegative i128 values, so their inclusive count fits u128.
    let count = first.abs_diff(last) + 1;
    if count > MAX_ENUM_RANGE {
        let message = format!(
            "the range of an enum name declares at most {MAX_ENUM_RANGE} names, and this one {count}"
        );
        return Err((at, message));
    }
    Ok((first, if first > last { -1 } else { 1 }, count as usize))
}

/// Annex A.2.2.1 requires an integral_number, excluding unbased unsized
/// literals and expressions. Read its width and sign as for an expression.
fn enum_name_number(bound: &SyntaxNode) -> Result<i128, (TextRange, String)> {
    let at = bound.text_range();
    let Some(number) = ast::Number::cast(unwrap_number(bound)).filter(|number| {
        !number.is_time_literal()
            && number.syntax().first_token().is_some_and(|token| {
                matches!(token.kind(), SyntaxKind::INT_NUMBER | SyntaxKind::BASE)
            })
    }) else {
        let message = format!(
            "the range of an enum name shall be written with integral numbers, and this is `{}`",
            bound.text()
        );
        return Err((at, message));
    };
    let literal = literal::integral_number(&number).map_err(|error| (at, error.message()))?;
    match index_number(&literal.value, literal.sign) {
        Ok(Some(number)) if number >= 0 => Ok(number),
        Ok(Some(_)) | Err(i128::MIN) => Err((
            at,
            "a number of the range of an enum name shall be nonnegative".to_owned(),
        )),
        Ok(None) => Err((
            at,
            "a number of the range of an enum name shall be known".to_owned(),
        )),
        Err(_) => Err((at, "the number is too large for an index".to_owned())),
    }
}

/// The `NUMBER` inside the `EXPR` wrappers the parser puts around a number.
fn unwrap_number(node: &SyntaxNode) -> SyntaxNode {
    let mut number = node.clone();
    while number.kind() == SyntaxKind::EXPR {
        let Unwrapped::Node(inner) = Evaluator::unwrap(&number) else {
            break;
        };
        number = inner;
    }
    number
}

/// The segments of a path a type is named by.
fn path_of(path: &SyntaxNode) -> Vec<String> {
    path.child_nodes(SyntaxKind::PATH_NAME)
        .filter_map(|name| name.first_token_text().map(str::to_owned))
        .collect()
}

/// The name a `PARAM_ASSIGN` or a `DECL_ITEM` declares.
fn name_of(node: &SyntaxNode) -> Option<String> {
    node.child_text(SyntaxKind::NAME).map(str::to_owned)
}

/// The unpacked dimensions a parameter's name writes after it.
fn unpacked_dimensions(node: &SyntaxNode) -> Vec<SyntaxNode> {
    node.child_nodes(SyntaxKind::UNPACKED_DIMENSION).collect()
}

/// Whether a declaration writes a signing and nothing else of a type, as
/// `parameter signed P = 1` does: the parameter then has the type of its
/// value, signed.
pub(crate) fn signing_only(node: &SyntaxNode) -> Option<Sign> {
    let mut signing = None;
    for element in node.children_with_tokens() {
        if element.is_trivia()
            || element.kind() == SyntaxKind::ATTRIBUTE
            || is_declaration_keyword(element.kind())
        {
            continue;
        }
        match &element {
            SyntaxElement::Node(child) => match child.kind() {
                SyntaxKind::SIGNING => {
                    signing = Some(if child.first_token_text() == Some("signed") {
                        Sign::Signed
                    } else {
                        Sign::Unsigned
                    });
                }
                // The assignments and the type of another form end it.
                SyntaxKind::PARAM_ASSIGN | SyntaxKind::NAME => break,
                _ => return None,
            },
            SyntaxElement::Token(token) => match token.kind() {
                SyntaxKind::KW_signed => signing = Some(Sign::Signed),
                SyntaxKind::KW_unsigned => signing = Some(Sign::Unsigned),
                kind if is_declaration_keyword(kind) => {}
                SyntaxKind::NAME | SyntaxKind::EQ => break,
                _ => return None,
            },
        }
    }
    signing
}

/// Whether a declaration writes anything of a type before its names: a type
/// keyword, a type name, a range or a signing.
pub(crate) fn writes_type(node: &SyntaxNode) -> bool {
    node.children_with_tokens()
        .find(|element| {
            !element.is_trivia()
                && element.kind() != SyntaxKind::ATTRIBUTE
                && !is_declaration_keyword(element.kind())
        })
        .is_some_and(|element| {
            !matches!(
                element.kind(),
                SyntaxKind::PARAM_ASSIGN | SyntaxKind::NAME | SyntaxKind::SEMI
            )
        })
}

/// The type a parameter declaration writes before its names (IEEE
/// 1364-2005 §3.11): a signing alone, as `parameter signed P` writes, or
/// the type it writes, and `None` for the one it does not write.
fn parameter_type(
    evaluator: &mut Evaluator<'_>,
    node: &SyntaxNode,
) -> (Option<Sign>, Option<DataType>) {
    let signing = signing_only(node);
    let written = if signing.is_some() {
        None
    } else {
        evaluator.type_in(node)
    };
    (signing, written)
}

/// Why a value of type `operand` has no size cast (IEEE 1800-2017 §6.24.1).
pub(crate) fn size_cast_operand_error(operand: &DataType) -> Option<String> {
    let found = match operand {
        DataType::String => "a string".to_owned(),
        ty if ty.is_aggregate() => ty.to_string(),
        _ => return None,
    };
    Some(format!(
        "the operand of a size cast shall be an integral value, and this is {found}"
    ))
}

impl Evaluator<'_> {
    /// The type that `node` writes before its names: the elements of the
    /// node, up to the first one that is not part of a type, read as a
    /// `data_type` (§A.2.2.1). `None` when the declaration writes no type,
    /// as `parameter P = 1` and `input a` do; the caller decides what that
    /// means. The keyword that opens the declaration is skipped, and so is
    /// an attribute instance before it.
    pub(crate) fn type_in(&mut self, node: &SyntaxNode) -> Option<DataType> {
        if let Some(reference) = ast::VarDecl::cast(node.clone())
            .filter(|decl| !decl.is_var())
            .and_then(|decl| decl.data_type()?.type_expression())
        {
            return Some(
                self.error(
                    reference.syntax().text_range(),
                    "a variable declared with a type reference requires `var`",
                )
                .ty,
            );
        }
        let (parts, started) = self.scan_type(node.children_with_tokens(), SyntaxKind::APOSTROPHE);
        if !started {
            return None;
        }
        if parts.is_empty() {
            return None;
        }
        Some(self.type_of_parts(parts, node.text_range()))
    }

    /// The base type started by this formal and whether it leaves the data
    /// type implicit. A bare continuation inherits both from its predecessor.
    pub(super) fn port_base_type(&mut self, port: &ast::TfPort) -> Option<(DataType, bool)> {
        if port.inherits_type() {
            return None;
        }
        let node = port.syntax();
        let (parts, _) = self.scan_type(node.children_with_tokens(), SyntaxKind::APOSTROPHE);
        let kind_written = node.children_with_tokens().any(|element| {
            matches!(element.kind(), SyntaxKind::KW_var | SyntaxKind::NET_TYPE)
                || element.kind().is_net_type()
        });
        let implicit = !kind_written && parts.implicit_base();
        let ty = if parts.is_empty() {
            DataType::logic()
        } else {
            self.type_of_parts(parts, node.text_range())
        };
        Some((ty, implicit))
    }

    /// The elements that are part of a type, up to the first that
    /// is not, or to the element `end` names, as the apostrophe of a cast.
    /// The keyword that opens the declaration is skipped.
    fn scan_type(
        &mut self,
        elements: impl Iterator<Item = SyntaxElement>,
        end: SyntaxKind,
    ) -> (TypeParts, bool) {
        let mut parts = TypeParts::default();
        let mut started = false;
        for element in elements {
            if element.is_trivia() || element.kind() == SyntaxKind::ATTRIBUTE {
                continue;
            }
            if element.kind() == end {
                break;
            }
            if !started && is_declaration_keyword(element.kind()) {
                continue;
            }
            let more = match element {
                SyntaxElement::Node(child) => self.type_node(&child, &mut parts),
                SyntaxElement::Token(token) => self.type_token(&token, &mut parts),
            };
            match more {
                TypeStep::More => started = true,
                TypeStep::End => break,
            }
        }
        (parts, started)
    }

    /// The type a cast casts to: what stands before its apostrophe (IEEE
    /// 1800-2017 §6.24). A size, a constant expression (Annex A.8.5), gives
    /// a vector of that many bits with the signedness of the operand, signed
    /// for a real; a signing alone, a vector `[$bits(x)-1:0]` of the
    /// operand's bits with that signedness; `const'` is the operand's own type. `size` is the width
    /// of a size cast, which [`Self::cast_size_written`] and
    /// [`Self::cast_width`] read before the operand. The optional sign
    /// identifies a cast that changes only the signing. `operand` is the
    /// type of the expression cast and `written` where it stands, for a
    /// diagnostic on it. `Err` is what was reported.
    pub(crate) fn cast_type(
        &mut self,
        cast: &ast::CastExpr,
        operand: &DataType,
        written: &SyntaxNode,
        size: Option<u32>,
    ) -> Result<(DataType, Option<Sign>), Evaluated> {
        let node = cast.syntax();
        let const_cast = node
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .any(|token| token.kind() == SyntaxKind::KW_const);
        if const_cast {
            return Ok((operand.clone(), None));
        }
        if let Some(width) = size {
            // A size cast has the signedness of the expression it casts (IEEE
            // 1800-2017 §6.24.1). The clause casts an integral expression, so
            // it does not say what `N'(x)` is for a real `x`: Icarus Verilog
            // 13.0 refuses the cast, `Cast base expression must be a vector
            // type.`, and Verilator 5.054 rounds `x` to the nearest integer
            // and reads that integer signed. The cast is read as Verilator
            // reads it, so elaboration gives the same value for a parameter:
            // a real converted to an integer is rounded, away from zero at a
            // half, and is signed (IEEE 1364-2005 §4.8.2).
            let sign = match operand {
                DataType::Real(_) => Sign::Signed,
                operand => operand.sign().unwrap_or_default(),
            };
            // The expression a size cast casts is an integral expression
            // (IEEE 1800-2017 §6.24.1). A value of the string type is none,
            // where a string literal is the unsigned constant it stands for
            // (§5.9), and neither is an unpacked array or struct.
            if let Some(message) = size_cast_operand_error(operand) {
                return Err(self.error(written.text_range(), message));
            }
            return Ok((DataType::vector(width, sign), None));
        }
        let (parts, started) = self.scan_type(node.children_with_tokens(), SyntaxKind::APOSTROPHE);
        if !started {
            return Ok((operand.clone(), None));
        }
        let signing = parts
            .signing
            .filter(|_| parts.element.is_none() && parts.record.is_none() && parts.named.is_none());
        if let Some(sign) = signing {
            // A signing cast gives what a packed array of one dimension,
            // `[$bits(x)-1:0]`, would hold after being assigned the operand,
            // of `bit` elements for a two-state operand and of `logic`
            // otherwise (IEEE 1800-2017 §6.24.1): the dimensions, members
            // and enum names of the operand's type do not survive it.
            return match operand.bit_width() {
                Some(width) if operand.is_integral() => Ok((
                    DataType::packed_vector_of(width, sign, operand.is_two_state()),
                    Some(sign),
                )),
                _ => Err(self.error(
                    node.text_range(),
                    format!("`{operand}` has no bits to sign or to unsign"),
                )),
            };
        }
        Ok((self.type_of_parts(parts, node.text_range()), None))
    }

    /// The size of a size cast written as a constant expression (IEEE
    /// 1800-2017 §6.24.1, Annex A.8.5): the one expression before the
    /// apostrophe. A named type and a `type(...)` reference can also be
    /// parsed as expressions but designate the target type directly.
    pub(super) fn cast_size_written(&self, cast: &ast::CastExpr) -> Option<SyntaxElement> {
        let mut before = cast
            .syntax()
            .children_with_tokens()
            .filter(|element| !element.is_trivia())
            .take_while(|element| element.kind() != SyntaxKind::APOSTROPHE);
        let size = before.next()?;
        if before.next().is_some() {
            return None;
        }
        let is_size = match &size {
            SyntaxElement::Node(node) if node.kind() == SyntaxKind::TYPE_EXPR => false,
            SyntaxElement::Node(node) if node.kind() == SyntaxKind::PATH_EXPR => {
                // An invalid type reference is reported by named_type.
                // Do not evaluate a later typedef to classify the cast.
                !matches!(self.type_binding(node), Ok(Some(Binding::Type(_))) | Err(_))
            }
            SyntaxElement::Node(node) => ast::is_expr(node),
            SyntaxElement::Token(token) => matches!(
                token.kind(),
                SyntaxKind::STRING | SyntaxKind::KW_null | SyntaxKind::DOLLAR
            ),
        };
        is_size.then_some(size)
    }

    /// The bits a size cast casts to: its size read as a constant (IEEE
    /// 1800-2017 §6.24.1), a positive integer no wider than a value may be.
    /// Read it in the declaration-time constant scope, where a function input
    /// is a variable whatever the call supplied. `Err` is reported at the size.
    pub(super) fn cast_width(&mut self, size: &SyntaxElement) -> Result<u32, Evaluated> {
        const RULE: &str = "the size of a cast shall be a positive constant integer";
        // The width needs a value even when only the cast's type was
        // requested.
        let evaluated = self.in_constant_scope().value_of_element(size, SELF, true);
        if evaluated.ty == DataType::Error {
            return Err(Self::poison());
        }
        let invalid = |evaluator: &mut Self, what: String| {
            Err(evaluator.error(size.text_range(), format!("{RULE}, and this is {what}")))
        };
        let Some(Value::Int(bits, sign)) = evaluated.value.as_ref() else {
            return invalid(self, format!("a {}", evaluated.ty));
        };
        if !bits.is_two_state() {
            return invalid(self, "a number with an `x` or a `z` bit".to_owned());
        }
        if bits.gt(&Vec4::zero(1), *sign) != Bit::One {
            let number = Value::Int(bits.clone(), *sign)
                .to_i128()
                .map(|number| number.to_string())
                .unwrap_or_default();
            return invalid(self, number);
        }
        // A positive two-state integer has at least one word. Leading zero
        // words do not contribute to the width it requests.
        let words = bits.one_plane();
        if words[1..].iter().any(|&word| word != 0) {
            return Err(self.error(
                size.text_range(),
                format!(
                    "the size of a cast is too large: the widest a value may be is {MAX_WIDTH}"
                ),
            ));
        }
        let width = words[0];
        checked_total(u128::from(width), "the size of a cast")
            .map_err(|message| self.error(size.text_range(), message))?;
        Ok(width as u32)
    }

    /// A keyword type key is a simple_type (§10.9, §A.2.2.1). Also accept
    /// the bare string keyword used in the structure example in §10.9.2.
    pub(crate) fn type_key(&mut self, node: &SyntaxNode, range: TextRange) -> DataType {
        let mut tokens = node.descendant_tokens().filter(|token| !token.is_trivia());
        if let Some(token) = tokens.next() {
            let kind = token.kind();
            if (kind.is_integer_vector_type()
                || kind.is_integer_atom_type()
                || kind.is_non_integer_type()
                || kind == SyntaxKind::KW_string)
                && tokens
                    .next()
                    .is_some_and(|next| next.kind() == SyntaxKind::COLON)
            {
                let mut parts = TypeParts::default();
                self.type_token(&token, &mut parts);
                return self.type_of_parts(parts, range);
            }
        }
        self.error(range, "an assignment pattern type key must be a simple type (use a typedef for this data type)").ty
    }

    fn type_node(&mut self, child: &SyntaxNode, parts: &mut TypeParts) -> TypeStep {
        match child.kind() {
            SyntaxKind::NET_TYPE | SyntaxKind::VECTOR_KIND => match child.first_token() {
                Some(token) => self.type_token(&token, parts),
                None => TypeStep::More,
            },
            SyntaxKind::DRIVE_STRENGTH | SyntaxKind::CHARGE_STRENGTH => TypeStep::More,
            SyntaxKind::SIGNING => {
                parts.signing = Some(if child.first_token_text() == Some("signed") {
                    Sign::Signed
                } else {
                    Sign::Unsigned
                });
                TypeStep::More
            }
            // A `type_reference` is a whole `data_type`, with no packed
            // dimension after it (IEEE 1800-2017 §6.23, Annex A.2.2.1). The
            // first one is reported, and no bound is read.
            SyntaxKind::DIMENSION if parts.type_operator => {
                if parts.record != Some(DataType::Error) {
                    self.error(child.text_range(), TYPE_OPERATOR_RANGE);
                    parts.record = Some(DataType::Error);
                }
                TypeStep::More
            }
            SyntaxKind::DIMENSION => {
                if let Some(range) = self.range_of(child) {
                    parts.dims.push(range);
                } else {
                    parts.record = Some(DataType::Error);
                }
                TypeStep::More
            }
            SyntaxKind::UNPACKED_DIMENSION => {
                match self.array_dimension(child) {
                    Some(dimension) => parts.unpacked.push(dimension),
                    None => parts.record = Some(DataType::Error),
                }
                TypeStep::More
            }
            SyntaxKind::DATA_TYPE => {
                parts.record = self.type_in(child);
                parts.type_operator = child.child_node(SyntaxKind::TYPE_EXPR).is_some();
                TypeStep::More
            }
            SyntaxKind::STRUCT_DECL | SyntaxKind::UNION_DECL | SyntaxKind::ENUM_DECL => {
                parts.record = Some(self.nominal_type(child));
                TypeStep::More
            }
            SyntaxKind::PATH_EXPR => {
                parts.named = Some(child.clone());
                TypeStep::More
            }
            SyntaxKind::TYPE_EXPR => {
                parts.record = Some(self.type_reference(child));
                parts.type_operator = true;
                TypeStep::More
            }
            SyntaxKind::CLASS_TYPE => {
                self.unsupported(child.text_range(), "a class type");
                parts.record = Some(DataType::Error);
                TypeStep::More
            }
            _ => TypeStep::End,
        }
    }

    /// IEEE 1800-2017 §6.23. An expression contributes its self-determined
    /// type, including its declared ranges and any nominal type identity.
    pub(super) fn type_reference(&mut self, node: &SyntaxNode) -> DataType {
        let Some(operand) = node.children_with_tokens().find(|child| {
            !child.is_trivia()
                && !matches!(
                    child.kind(),
                    SyntaxKind::KW_type | SyntaxKind::LPAREN | SyntaxKind::RPAREN
                )
        }) else {
            return self
                .error(
                    node.text_range(),
                    "`type` requires an expression or a data type",
                )
                .ty;
        };
        if let SyntaxElement::Node(data_type) = &operand {
            if data_type.kind() == SyntaxKind::DATA_TYPE {
                return self.data_type(data_type);
            }
        }
        let previous = std::mem::replace(&mut self.in_type_reference, true);
        let ty = match &operand {
            SyntaxElement::Node(node) => self.type_query_operand(node).ty,
            SyntaxElement::Token(_) => self.eval_element(&operand, SELF, false).ty,
        };
        self.in_type_reference = previous;
        ty
    }

    /// A bracketed name inside `type(...)` can designate either a value
    /// selection or a named data type with additional packed dimensions.
    pub(super) fn referenced_named_type(&mut self, ty: DataType, path: &ast::PathExpr) -> DataType {
        let dims: Option<Vec<_>> = path
            .selects()
            .map(|select| self.range_of(&select))
            .collect();
        match dims {
            Some(dims) => self.resign(ty, None, &dims, path.syntax().text_range()),
            None => DataType::Error,
        }
    }

    /// The comparison of two type references, `type(a) == type(b)` and
    /// `type(a) != type(b)`, or `===` and `!==`, which compare them alike
    /// (IEEE 1800-2017 §6.23), at the binary operator `kind` over the
    /// operands `lhs` and `rhs` of `node`: one `bit`, `1` when the two types
    /// match as a type key of an assignment pattern matches a slot
    /// (§6.22.1) and `0` otherwise, the other way round for `!=` and `!==`.
    /// Each operand gives the type of its expression; no value is read.
    /// `None` when neither operand is a type reference, through its
    /// grouping parentheses. A type reference beside another operator is an
    /// error at the type references, and one beside an operand that is not
    /// a type reference an error at that operand.
    pub(super) fn type_comparison(
        &mut self,
        node: &SyntaxNode,
        kind: SyntaxKind,
        lhs: &SyntaxElement,
        rhs: &SyntaxElement,
        want: bool,
    ) -> Option<Evaluated> {
        let depth = self.spendings.depth.get()..self.options.max_depth;
        let (first, second) = match (
            type_reference_in(lhs, depth.clone()),
            type_reference_in(rhs, depth),
        ) {
            (Ok(first), Ok(second)) => (first, second),
            (Err(range), _) | (_, Err(range)) => return Some(self.depth_error(range)),
        };
        if first.is_none() && second.is_none() {
            return None;
        }
        // A type reference is an operand of the equality and the case
        // equality operators alone (footnote 40 of A.8.4).
        let equal = match kind {
            SyntaxKind::EQ2 | SyntaxKind::EQ3 => Some(true),
            SyntaxKind::NE | SyntaxKind::NE3 => Some(false),
            _ => None,
        };
        let Some(equal) = equal else {
            let range = first
                .iter()
                .chain(second.iter())
                .map(|(reference, _)| reference.text_range())
                .reduce(|range, next| range.cover(next))
                .expect("a type reference was found above");
            return Some(self.error(
                range,
                format!(
                    "a type reference is compared with another by {TYPE_COMPARISONS}, not with {}",
                    kind.name()
                ),
            ));
        };
        // There the other operand is a type reference too.
        let (first, second) = match (first, second) {
            (Some(first), Some(second)) => (first, second),
            (first, _) => {
                let range = if first.is_some() {
                    rhs.text_range()
                } else {
                    lhs.text_range()
                };
                return Some(self.error(
                    range,
                    format!(
                        "`{}` is not a type reference: `type ( expression )` is compared with another by {TYPE_COMPARISONS}",
                        node.text_at(range)
                    ),
                ));
            }
        };
        let first = self.compared_type(&first);
        let second = self.compared_type(&second);
        if first == DataType::Error || second == DataType::Error {
            return Some(Self::poison());
        }
        let same = first.matches_type(&second);
        Some(flag(want.then(|| Bit::from_bool(same == equal)), true))
    }

    /// The type a type reference [`type_reference_in`] found names, read at
    /// the depth its grouping parentheses put it at.
    fn compared_type(&mut self, (reference, depth): &(SyntaxNode, u32)) -> DataType {
        let previous = self.spendings.depth.replace(*depth);
        let ty = self.type_reference(reference);
        self.spendings.depth.set(previous);
        ty
    }

    /// The item a `case` over type references selects (IEEE 1800-2017
    /// §6.23), where `expressions` are the selector and then every item: the
    /// index of the first item whose type matches the selector's (§6.22.1),
    /// or none. A type has no bit, so `casez` and `casex` select as `case`
    /// does. The types after the match are read when `every_item` is set,
    /// as a constant function reads its items.
    ///
    /// `None` when no expression is a type reference: the `case` compares
    /// values. One beside an expression that is not a type reference is an
    /// error whichever item would match, at the first item that is unlike
    /// the selector. `Err` after a report.
    pub(crate) fn case_of_types(
        &mut self,
        expressions: &[&SyntaxNode],
        every_item: bool,
    ) -> Option<Result<Option<usize>, ()>> {
        let depth = self.spendings.depth.get()..self.options.max_depth;
        let found: Vec<_> = expressions
            .iter()
            .map(|node| type_reference_in(&SyntaxElement::Node((*node).clone()), depth.clone()))
            .collect();
        if !found.iter().any(|found| matches!(found, Ok(Some(_)))) {
            return None;
        }
        let over_types = matches!(found.first(), Some(Ok(Some(_))));
        let mut references = Vec::new();
        for (node, found) in expressions.iter().zip(found) {
            match found {
                Ok(Some(reference)) if over_types => references.push(reference),
                Ok(Some((reference, _))) => {
                    self.error(reference.text_range(), TYPE_AS_VALUE);
                    return Some(Err(()));
                }
                Ok(None) if over_types => {
                    self.error(
                        node.text_range(),
                        format!(
                            "`{}` is not a type reference: every item of a `case` over a `type ( expression )` is one",
                            node.text()
                        ),
                    );
                    return Some(Err(()));
                }
                Ok(None) => {}
                Err(range) => {
                    self.depth_error(range);
                    return Some(Err(()));
                }
            }
        }
        let (selector, items) = references
            .split_first()
            .expect("the selector is a type reference");
        let selector = self.compared_type(selector);
        if selector == DataType::Error {
            return Some(Err(()));
        }
        let mut selected = None;
        for (index, item) in items.iter().enumerate() {
            if selected.is_some() && !every_item {
                break;
            }
            let item = self.compared_type(item);
            if item == DataType::Error {
                return Some(Err(()));
            }
            if selected.is_none() && selector.matches_type(&item) {
                selected = Some(index);
            }
        }
        Some(Ok(selected))
    }

    fn type_token(&mut self, token: &iapyx_syntax::SyntaxToken, parts: &mut TypeParts) -> TypeStep {
        let keyword = token.kind();
        let text = token.text();
        if keyword.is_integer_vector_type() || keyword.is_integer_atom_type() {
            parts.element = ElementType::from_keyword(text)
                .map(|element| DataType::Vector(VectorType::scalar(element)));
            return TypeStep::More;
        }
        if keyword.is_non_integer_type() {
            parts.element = Some(DataType::Real(match keyword {
                SyntaxKind::KW_shortreal => RealType::Shortreal,
                SyntaxKind::KW_realtime => RealType::Realtime,
                _ => RealType::Real,
            }));
            return TypeStep::More;
        }
        match keyword {
            SyntaxKind::KW_string => parts.element = Some(DataType::String),
            SyntaxKind::KW_chandle => parts.element = Some(DataType::Chandle),
            SyntaxKind::KW_event => parts.element = Some(DataType::Event),
            SyntaxKind::KW_signed => parts.signing = Some(Sign::Signed),
            SyntaxKind::KW_unsigned => parts.signing = Some(Sign::Unsigned),
            SyntaxKind::KW_void => parts.void = true,
            SyntaxKind::KW_vectored | SyntaxKind::KW_scalared => {}
            _ if keyword.is_net_type() => {}
            _ => return TypeStep::End,
        }
        TypeStep::More
    }

    /// The type of the parts of a declaration.
    fn type_of_parts(&mut self, mut parts: TypeParts, range: TextRange) -> DataType {
        let mut ty = if let Some(record) = parts.record {
            self.resign(record, parts.signing, &parts.dims, range)
        } else if let Some(path) = &parts.named {
            let named = self.named_type(path, range);
            self.resign(named, parts.signing, &parts.dims, range)
        } else if parts.void {
            DataType::Void
        } else if let Some(element) = parts.element {
            match element {
                DataType::Vector(mut vector) => {
                    vector.sign = parts.signing.unwrap_or(vector.sign);
                    let mut dims = std::mem::take(&mut parts.dims);
                    dims.extend(vector.dims);
                    vector.dims = dims;
                    self.packed_vector(vector, range)
                }
                other => other,
            }
        } else {
            // A range or a signing with no type keyword: an implicit vector
            // of `logic` (IEEE 1364-2005 §3.2, §3.11).
            self.packed_vector(
                VectorType {
                    element: ElementType::Logic,
                    sign: parts.signing.unwrap_or_default(),
                    dims: parts.dims,
                },
                range,
            )
        };
        if ty != DataType::Error && !parts.unpacked.is_empty() {
            ty = DataType::Array(ArrayType {
                element: Box::new(ty),
                dims: parts.unpacked,
            });
        }
        ty
    }

    /// A vector of one element and the packed dimensions written around it:
    /// an error when its bits are more than a value may hold, as a type
    /// repeated by [`resign`](Self::resign) is.
    fn packed_vector(&mut self, vector: VectorType, range: TextRange) -> DataType {
        if checked_repeat(vector.element.width(), &vector.dims).is_some() {
            DataType::Vector(vector)
        } else {
            self.error(range, "the type is too wide").ty
        }
    }

    /// Apply the signing and packed dimensions written around a type. A
    /// typedef can supply the element type and any inner dimensions.
    pub(crate) fn resign(
        &mut self,
        ty: DataType,
        signing: Option<Sign>,
        dims: &[Range],
        range: TextRange,
    ) -> DataType {
        if ty == DataType::Error {
            return ty;
        }
        let Some(width) = ty.bit_width() else {
            if signing.is_some() || !dims.is_empty() {
                self.error(
                    range,
                    format!("`{ty}` has no bits to sign or to repeat in a dimension"),
                );
                return DataType::Error;
            }
            return ty;
        };
        if checked_repeat(width, dims).is_none() {
            return self.error(range, "the type is too wide").ty;
        }
        if dims.is_empty() {
            return match (signing, ty) {
                (Some(sign), DataType::PackedArray(array)) => {
                    DataType::PackedArray(PackedArrayType { sign, ..array })
                }
                (Some(sign), DataType::Vector(vector)) => {
                    DataType::Vector(VectorType { sign, ..vector })
                }
                (Some(sign), DataType::Struct(record)) => {
                    DataType::Struct(StructType { sign, ..record })
                }
                (_, other) => other,
            };
        }
        // A packed array is unsigned unless it is declared signed, whatever
        // the sign of its element (IEEE 1800-2017 §7.4.1). The new dimensions
        // join an element of the same sign; otherwise the element keeps its
        // own sign beneath the array, and the two are distinct types
        // (§6.22.1(f)).
        let sign = signing.unwrap_or_default();
        match ty {
            DataType::Vector(mut vector) if vector.sign == sign => {
                vector.dims.splice(..0, dims.iter().copied());
                DataType::Vector(vector)
            }
            DataType::PackedArray(mut array) if array.sign == sign => {
                array.dims.splice(..0, dims.iter().copied());
                DataType::PackedArray(array)
            }
            element => DataType::PackedArray(PackedArrayType {
                element: Box::new(element),
                dims: dims.to_vec(),
                sign,
            }),
        }
    }

    /// A possible type name, including a cast target or pattern key.
    /// Check source order before a lazy resolver evaluates the declaration.
    pub(super) fn type_binding(&self, node: &SyntaxNode) -> Result<Option<Binding>, String> {
        let path = path_of(node);
        let names: Vec<&str> = path.iter().map(String::as_str).collect();
        if let [name] = names.as_slice() {
            if let Some(message) = self.scope.reference_error(name, node.text_range()) {
                // An untyped parameter port is a value. Its expression
                // reader tracks all undetermined reads, including those
                // in the value paired with an assignment pattern index.
                if message == undetermined_parameter_read(name) {
                    return Ok(None);
                }
                return Err(message);
            }
        }
        Ok(self.scope.lookup_type(&names))
    }

    /// A named type resolved through the scope.
    fn named_type(&mut self, node: &SyntaxNode, range: TextRange) -> DataType {
        match self.type_binding(node) {
            Err(message) => self.error(node.text_range(), message).ty,
            Ok(Some(Binding::Type(ty))) => ty,
            Ok(Some(_)) => {
                self.error(
                    range,
                    format!("`{}` is not a type", path_of(node).join("::")),
                )
                .ty
            }
            Ok(None) if node.child_nodes(SyntaxKind::PATH_NAME).nth(1).is_some() => {
                self.unsupported(range, "a type in another scope").ty
            }
            Ok(None) => {
                self.error(
                    range,
                    format!("`{}` is not a type this scope knows", node.text()),
                )
                .ty
            }
        }
    }

    /// The range of a `[msb:lsb]` dimension, which shall be constant.
    pub(crate) fn range_of(&mut self, dimension: &SyntaxNode) -> Option<Range> {
        self.fixed_range(dimension, false)
    }

    /// Read a fixed dimension, including the `[size]` shorthand where allowed.
    pub(crate) fn fixed_range(
        &mut self,
        dimension: &SyntaxNode,
        allow_size: bool,
    ) -> Option<Range> {
        let exprs: Vec<SyntaxNode> = ast::exprs(dimension).collect();
        let has_colon = dimension
            .children_with_tokens()
            .any(|element| element.kind() == SyntaxKind::COLON);
        match exprs.as_slice() {
            [msb, lsb] if has_colon => match (self.range_bound(msb), self.range_bound(lsb)) {
                (Index::Known { number: msb, .. }, Index::Known { number: lsb, .. }) => {
                    Some(Range::new(msb, lsb))
                }
                (Index::Broken, _) | (_, Index::Broken) => None,
                _ => {
                    self.diags.error(
                        dimension.text_range(),
                        "the bounds of a range shall be constant",
                    );
                    None
                }
            },
            [size] if allow_size && !has_colon => match self.range_bound(size) {
                Index::Known { number, .. } if number > 0 => Some(Range::new(0, number - 1)),
                Index::Broken => None,
                _ => {
                    self.diags.error(
                        dimension.text_range(),
                        "the size of an array shall be a positive constant",
                    );
                    None
                }
            },
            _ => {
                self.diags
                    .error(dimension.text_range(), "a range is `[msb:lsb]`");
                None
            }
        }
    }

    /// One dimension after a declared name (§7.4.2, §7.5, §7.8, §7.10).
    pub(crate) fn array_dimension(&mut self, dimension: &SyntaxNode) -> Option<ArrayDimension> {
        // Read as Verilog-2005, the range of a memory after its name is a
        // `SELECT` node, and is fixed (IEEE 1364-2005 §3.10).
        if dimension.kind() == SyntaxKind::SELECT {
            return self.range_of(dimension).map(ArrayDimension::Fixed);
        }
        let dimension = ast::UnpackedDimension::cast(dimension.clone())?;
        if dimension.is_unbounded() {
            return Some(ArrayDimension::Dynamic);
        }
        if dimension.is_wildcard() {
            return Some(ArrayDimension::Any);
        }
        if dimension.is_queue() {
            let met = self.diags.undetermined_met();
            let bound = match dimension.queue_bound() {
                Some(bound) => match self.index(&bound) {
                    Index::Known { number, .. } => Some(number),
                    // A bound an instance is to give is not an omitted
                    // one: the type is as unknown as its bound.
                    _ if self.diags.undetermined_met() != met => return None,
                    _ => {
                        self.diags.error(
                            bound.text_range(),
                            "the bound of a queue shall be a constant",
                        );
                        None
                    }
                },
                None => None,
            };
            return Some(ArrayDimension::Queue { bound });
        }
        if dimension.is_associative() {
            let index = self.index_type(dimension.syntax());
            let index = self.assoc_index(index, dimension.syntax().text_range());
            return Some(ArrayDimension::Associative(Box::new(index)));
        }
        // A name of a type, or a type reference `type(int)` (§6.23), is the
        // index type of an associative array and not the size of a fixed one.
        if let Some(ty) = dimension.size().and_then(|size| match Self::unwrap(&size) {
            Unwrapped::Node(node) if node.kind() == SyntaxKind::TYPE_EXPR => {
                Some(self.type_reference(&node))
            }
            _ => self.type_named_by(&size),
        }) {
            let index = self.assoc_index(ty, dimension.syntax().text_range());
            return Some(ArrayDimension::Associative(Box::new(index)));
        }
        self.fixed_range(dimension.syntax(), true)
            .map(ArrayDimension::Fixed)
    }

    /// The index type of an associative array: the data type in brackets.
    fn index_type(&mut self, dimension: &SyntaxNode) -> DataType {
        let inside = dimension
            .children_with_tokens()
            .skip_while(|element| element.kind() != SyntaxKind::LBRACKET)
            .skip(1);
        let (parts, _) = self.scan_type(inside, SyntaxKind::RBRACKET);
        self.type_of_parts(parts, dimension.text_range())
    }

    /// The index type an associative array declares (IEEE 1800-2017 §7.8):
    /// an integral type or `string`. Another is an error at the dimension.
    fn assoc_index(&mut self, index: DataType, range: TextRange) -> DataType {
        if index.is_integral()
            || index == DataType::String
            || matches!(index, DataType::Named(_) | DataType::Error)
        {
            index
        } else {
            self.error(
                range,
                format!(
                    "the index type of an associative array shall be an integral type or \
                     `string`, not `{index}`"
                ),
            )
            .ty
        }
    }

    /// The type a single expression in brackets names, when it names a type.
    fn type_named_by(&mut self, expr: &SyntaxNode) -> Option<DataType> {
        let Unwrapped::Node(inner) = Self::unwrap(expr) else {
            return None;
        };
        let path = iapyx_syntax::ast::PathExpr::cast(inner)?;
        match self.type_binding(path.syntax()) {
            Ok(Some(Binding::Type(ty))) => Some(self.referenced_named_type(ty, &path)),
            // A bad reference will be diagnosed when read as a size.
            _ => None,
        }
    }

    /// Resolve the declaration in each pass so that reads of its bounds
    /// and initializers are checked in that scope. Share the member or name
    /// list with earlier reads of this very node, including those retained
    /// by pattern bindings, local parameters and inferred tagged targets.
    fn nominal_type(&mut self, node: &SyntaxNode) -> DataType {
        let errors = self.diags.error_count();
        let ty = if node.kind() == SyntaxKind::ENUM_DECL {
            self.enumeration(node)
        } else {
            self.record(node)
        };
        if ty == DataType::Error || self.diags.error_count() != errors {
            return ty;
        }
        let mut types = self.nominal_types.borrow_mut();
        if let Some((_, known)) = types.iter().find(|(decl, _)| decl == node) {
            return known.clone();
        }
        types.push((node.clone(), ty.clone()));
        ty
    }

    /// A `struct` or a `union`, packed or not (§7.2, §7.3).
    fn record(&mut self, node: &SyntaxNode) -> DataType {
        let union = node.kind() == SyntaxKind::UNION_DECL;
        let keywords: Vec<SyntaxKind> = node
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .map(|token| token.kind())
            .filter(|kind| !kind.is_trivia())
            .collect();
        let packed = keywords.contains(&SyntaxKind::KW_packed);
        // The signing of the record itself, not of a member (§7.2.1).
        let signed = node
            .child_nodes(SyntaxKind::SIGNING)
            .any(|child| child.first_token_text() == Some("signed"))
            || keywords.contains(&SyntaxKind::KW_signed);
        let sign = if signed { Sign::Signed } else { Sign::Unsigned };
        let tagged = keywords.contains(&SyntaxKind::KW_tagged);
        if tagged && !union {
            return self
                .unsupported(node.text_range(), "a tagged union declared as a struct")
                .ty;
        }
        let mut members = Vec::new();
        let mut union_width = None;
        let mut offset = 0u32;
        for member in node.child_nodes(SyntaxKind::STRUCT_MEMBER) {
            let member_type = match self.type_in(&member) {
                None => {
                    return self
                        .error(
                            member.text_range(),
                            "a member of a struct or a union shall have a type",
                        )
                        .ty;
                }
                Some(ty) => ty,
            };
            if member_type == DataType::Error {
                return DataType::Error;
            }
            for name in member.child_nodes(SyntaxKind::DECL_ITEM) {
                let Some(text) = name_of(&name) else { continue };
                let Some(item) = ast::DeclItem::cast(name.clone()) else {
                    continue;
                };
                if item.value().is_some() {
                    // The default of a member (§7.2.2) is not kept in the type
                    // yet; reading the member as its type's default would be wrong.
                    return self
                        .unsupported(name.text_range(), "a default value of a struct member")
                        .ty;
                }
                let item_type = self.with_dimensions(&member_type, &item);
                let width = item_type.bit_width().unwrap_or(0);
                let void = item_type == DataType::Void;
                if void && !tagged {
                    return self
                        .error(
                            name.text_range(),
                            format!("only a tagged union has a `void` member, and `{text}` is one"),
                        )
                        .ty;
                }
                if packed && !void && !item_type.is_integral() {
                    return self.error(name.text_range(), format!(
                        "a member of a packed struct or union shall be integral, and `{text}` is a {item_type}"
                    )).ty;
                }
                if packed && union && !tagged {
                    let expected = *union_width.get_or_insert(width);
                    if width != expected {
                        let message = format!(
                            "packed union member `{text}` has {width} bits, expected {expected} bits"
                        );
                        return self.error(name.text_range(), message).ty;
                    }
                }
                // The first member is the most significant: its offset is the
                // width of every member after it (§7.2.1).
                members.push(Member {
                    name: text,
                    ty: item_type,
                    offset: if packed && !union { offset } else { 0 },
                });
                offset = offset.saturating_add(width);
            }
        }
        if packed && !union {
            let bits = members.iter().try_fold(0u128, |bits, member| {
                bits.checked_add(u128::from(member.ty.bit_width()?))
            });
            if !bits.is_some_and(|bits| checked_total(bits, "the type").is_ok()) {
                return self.error(node.text_range(), "the type is too wide").ty;
            }
            // Offsets were counted from the first member; they count from
            // bit 0, which the last member holds.
            let total = offset;
            let mut after = total;
            for member in &mut members {
                after -= member.ty.bit_width().unwrap_or(0);
                member.offset = after;
            }
        }
        let record = StructType {
            packed,
            union,
            tagged,
            sign,
            members: members.into(),
        };
        // The tag of a tagged union widens its widest member.
        if packed && tagged && checked_total(u128::from(record.width()), "the type").is_err() {
            return self.error(node.text_range(), "the type is too wide").ty;
        }
        DataType::Struct(record)
    }

    /// An `enum`: its base type, `int` when none is written, and its names
    /// in order, the first 0 and each one more than the one before (§6.19).
    fn enumeration(&mut self, node: &SyntaxNode) -> DataType {
        let Some(enumeration) = ast::EnumDecl::cast(node.clone()) else {
            return DataType::Error;
        };
        let base = match enumeration.base_type() {
            Some(base) => match self.type_in(base.syntax()) {
                Some(ty) if ty == DataType::Error => return ty,
                Some(ty) if ty.is_integral() => ty,
                Some(ty) => {
                    return self
                        .error(
                            node.text_range(),
                            format!(
                                "the base type of an enum shall be integral, and this is a {ty}"
                            ),
                        )
                        .ty;
                }
                None => DataType::int(),
            },
            None => DataType::int(),
        };
        let Some(width) = base.bit_width().filter(|&width| width > 0) else {
            return self
                .error(
                    node.text_range(),
                    "an enum base type shall have a bit width",
                )
                .ty;
        };
        let sign = base.sign().unwrap_or_default();
        let mut names: Vec<EnumName> = Vec::new();
        let mut encodings = HashSet::new();
        let mut scope = EnumScope {
            outer: self.scope,
            members: MapScope::new(),
        };
        for name in enumeration.names() {
            let Some(identifier) = name.name() else {
                continue;
            };
            let range = name.syntax().text_range();
            let members = match enum_member_names(identifier, name.range()) {
                Ok(members) => members,
                Err((at, message)) => return self.error(at, message).ty,
            };
            let mut initializer = name.value();
            for text in members {
                // A written value is that of the first name of a sequence.
                let bits = if let Some(value) = initializer.take() {
                    let evaluated = self.in_scope(&scope).value_of_node(
                        &value,
                        Context::of_target(&base),
                        true,
                    );
                    if evaluated.ty == DataType::Error {
                        return DataType::Error;
                    }
                    let Some(Value::Int(bits, value_sign)) = evaluated.value else {
                        return self
                            .error(
                                value.text_range(),
                                "the value of an enum name shall be an integral constant",
                            )
                            .ty;
                    };
                    if base.is_two_state() && !bits.is_two_state() {
                        return self
                            .error(
                                value.text_range(),
                                "an enum with a two-state base cannot contain x or z",
                            )
                            .ty;
                    }
                    let encoding = bits.resized(width, value_sign);
                    if bits.width() > width {
                        let source_negative =
                            value_sign.is_signed() && bits.bit(bits.width() - 1) == Bit::One;
                        let encoding_negative =
                            sign.is_signed() && encoding.bit(width - 1) == Bit::One;
                        if source_negative != encoding_negative
                            || encoding.resized(bits.width(), sign) != bits
                        {
                            return self
                                .error(
                                    value.text_range(),
                                    "the enum value is outside the range of its base type",
                                )
                                .ty;
                        }
                    }
                    encoding
                } else if let Some(previous) = names.last() {
                    if !previous.value.is_two_state() {
                        return self
                            .error(
                                range,
                                "cannot infer an enum value after a value with unknown bits",
                            )
                            .ty;
                    }
                    let high = if sign.is_signed() {
                        Bit::Zero
                    } else {
                        Bit::One
                    };
                    if previous.value.bit(width - 1) == high
                        && (0..width - 1).all(|i| previous.value.bit(i) == Bit::One)
                    {
                        return self
                            .error(range, "the inferred enum value overflows its base type")
                            .ty;
                    }
                    previous.value.add(&Vec4::from_u128(width, 1), width, sign)
                } else {
                    Vec4::zero(width)
                };
                if scope.members.get(&text).is_some() {
                    return self
                        .error(range, format!("enum name `{text}` is declared twice"))
                        .ty;
                }
                if !encodings.insert(bits.clone()) {
                    return self
                        .error(range, format!("enum name `{text}` has a duplicate value"))
                        .ty;
                }
                scope.members.insert(
                    &text,
                    Binding::constant(base.clone(), Value::Int(bits.clone(), sign)),
                );
                names.push(EnumName {
                    name: text,
                    value: bits,
                });
            }
        }
        DataType::Enum(EnumType {
            base: Box::new(base),
            names: names.into(),
        })
    }

    /// A type with the unpacked dimensions a declared name adds, the first
    /// written the outermost.
    pub(crate) fn with_dimensions(&mut self, ty: &DataType, item: &ast::DeclItem) -> DataType {
        self.with_unpackaged(ty.clone(), item.unpacked_dimensions())
    }

    fn with_unpackaged(
        &mut self,
        ty: DataType,
        dimensions: impl Iterator<Item = SyntaxNode>,
    ) -> DataType {
        if ty == DataType::Error {
            return ty;
        }
        let mut dims = Vec::new();
        for dimension in dimensions {
            match self.array_dimension(&dimension) {
                Some(dimension) => dims.push(dimension),
                None => return DataType::Error,
            }
        }
        if dims.is_empty() {
            return ty;
        }
        DataType::Array(ArrayType {
            element: Box::new(ty),
            dims,
        })
    }

    /// The type a `DATA_TYPE` node writes.
    pub fn data_type(&mut self, node: &SyntaxNode) -> DataType {
        self.type_in(node).unwrap_or(DataType::logic())
    }

    /// The type a declaration declares for its names: a variable, a net, a
    /// port or a parameter. The unpacked dimensions a name adds are not in
    /// it.
    pub fn type_of_declaration(&mut self, item: &ast::Item) -> DataType {
        let node = match item {
            ast::Item::Var(decl) => decl.syntax(),
            ast::Item::Net(decl) => decl.syntax(),
            ast::Item::Port(decl) => decl.syntax(),
            ast::Item::Param(decl) => decl.syntax(),
            _ => return DataType::Error,
        };
        self.type_in(node).unwrap_or(DataType::logic())
    }

    /// What one assignment of a parameter declaration declares: the name,
    /// and the parameter's type and value (IEEE 1364-2005 §3.11). A parameter
    /// with neither a written type nor dimensions has the type of its value;
    /// a type parameter binds a type, and takes no unpacked dimensions (IEEE
    /// 1800-2017 §A.2.4). `None` when the value is not a constant.
    pub fn parameter(
        &mut self,
        assign: &ast::ParamAssign,
        written: Option<&DataType>,
        signing: Option<Sign>,
        is_type: bool,
    ) -> Option<(String, Binding)> {
        let name = name_of(assign.syntax())?;
        let dimensions = unpacked_dimensions(assign.syntax());
        let binding = match is_type {
            true => self.type_parameter(assign, written, &dimensions),
            false => self.value_parameter(assign, written, signing, &dimensions),
        }?;
        Some((name, binding))
    }

    /// The type parameter one assignment of a parameter declaration
    /// declares: a `type_assignment`, a name and an optional data type (IEEE
    /// 1800-2017 §A.2.4, §6.20.3). Only a value parameter writes unpacked
    /// dimensions after its name; a type parameter that writes some has its
    /// name bound to the error type, so that a read of it reports nothing
    /// more. A parameter of a header's list may have no default (§A.1.3.1,
    /// §6.20.1): an instance gives it its value, so here it has the type its
    /// declaration writes and no value.
    fn type_parameter(
        &mut self,
        assign: &ast::ParamAssign,
        written: Option<&DataType>,
        dimensions: &[SyntaxNode],
    ) -> Option<Binding> {
        if let Some(dimension) = dimensions.first() {
            self.diags.error(
                dimension.text_range(),
                "a type parameter cannot have unpacked dimensions",
            );
            return Some(Binding::Type(DataType::Error));
        }
        let Some(value) = assign.value() else {
            let ty = self.with_unpackaged(
                written.cloned().unwrap_or(DataType::Error),
                dimensions.iter().cloned(),
            );
            return Some(Binding::variable(ty));
        };
        if value.kind() != SyntaxKind::DATA_TYPE {
            self.diags
                .error(value.text_range(), "a type parameter requires a data type");
            return None;
        }
        let met = self.diags.undetermined_met();
        let ty = self.type_in(&value).unwrap_or(DataType::Error);
        // As a value default does, one that reads a parameter port with
        // neither a type nor a default value, itself or in a function it
        // calls, leaves its name unbound.
        if self.diags.undetermined_met() > met {
            return None;
        }
        Some(Binding::Type(ty))
    }

    /// The value parameter one assignment of a parameter declaration
    /// declares, in the type its declaration writes or, when it writes none,
    /// in the type of its value (IEEE 1364-2005 §3.11; IEEE 1800-2017
    /// §6.20.2). A parameter of a header's list may have no default
    /// (§A.1.3.1, §6.20.1): an instance gives it its value, so it then has
    /// the type its declaration writes and no value; where it writes no type
    /// either, the error type stands for a type an instance is to give it,
    /// and [`MapScope::declare_with`] has each read of the name reported.
    /// Dimensions after the name give even an implicit array a logic element
    /// type (§6.20.2, §7.4.2, §10.9), with or without a default. `None` when
    /// the value is not a constant.
    fn value_parameter(
        &mut self,
        assign: &ast::ParamAssign,
        written: Option<&DataType>,
        signing: Option<Sign>,
        dimensions: &[SyntaxNode],
    ) -> Option<Binding> {
        let declared_element = match written {
            Some(ty) => Some(ty.clone()),
            None if dimensions.is_empty() => None,
            None => Some(DataType::logic().with_sign(signing.unwrap_or_default())),
        };
        let Some(value) = assign.value() else {
            let ty = self.with_unpackaged(
                declared_element.unwrap_or(DataType::Error),
                dimensions.iter().cloned(),
            );
            return Some(Binding::variable(ty));
        };
        if value.kind() == SyntaxKind::DATA_TYPE {
            self.diags.error(
                value.text_range(),
                "a value parameter requires a constant expression",
            );
            return None;
        }
        self.initialized_parameter(&value, declared_element, signing, dimensions)
    }

    /// A value parameter's default, in the type of its declaration or, when
    /// it writes none, in the type of the value, with the signedness the
    /// declaration writes when it writes one (IEEE 1364-2005 §3.11:
    /// `parameter signed P`). `None` when the value is not a constant.
    fn initialized_parameter(
        &mut self,
        value: &SyntaxNode,
        declared_element: Option<DataType>,
        signing: Option<Sign>,
        dimensions: &[SyntaxNode],
    ) -> Option<Binding> {
        let met = self.diags.undetermined_met();
        let inferred = declared_element.is_none();
        let signed = |ty: DataType| match signing {
            Some(sign) => ty.with_sign(sign),
            None => ty,
        };
        let element = match declared_element {
            Some(ty) => ty,
            None => {
                if let Some(read) = self.untyped_stream(value) {
                    let ty = signed(read.ty);
                    let value = read.value?.convert_to(&ty);
                    return Some(Binding::constant(ty, value));
                }
                signed(self.eval(value, SELF, false).ty)
            }
        };
        let ty = self.with_unpackaged(element, dimensions.iter().cloned());
        if self.diags.undetermined_met() != met || ty == DataType::Error {
            // No value pass follows, so the reads it would meet are checked
            // here, whether inference or the written type failed.
            let target = Some(&ty).filter(|ty| **ty != DataType::Error);
            self.check_parameter_reads(value, target, true);
            return None;
        }
        let (ty, value) = if inferred {
            self.value_of_inferred_type(value, ty)?
        } else {
            let read = self.evaluate(value, Some(&ty))?;
            (ty, read)
        };
        Some(Binding::constant(ty, value))
    }

    /// The value of an initializer in the type an untyped parameter or
    /// specparam takes from it (IEEE 1364-2005 §3.11, §3.12; IEEE 1800-2017
    /// §6.20.2), with that type. A value of a two-state type, a `bit`
    /// vector, `int` or another integer atom type, stays two-state only when
    /// it holds no unknown bit: a two-state type would read the `x` of a
    /// division by zero or of `$clog2` of an unknown as `0` (IEEE 1800-2017
    /// §11.4.3, §6.11.2). The parameter then takes the four-state type of
    /// the same bits, as elaboration reads it.
    fn value_of_inferred_type(
        &mut self,
        value: &SyntaxNode,
        ty: DataType,
    ) -> Option<(DataType, Value)> {
        let Some(four_state) = ty.four_state_vector() else {
            let read = self.evaluate(value, Some(&ty))?;
            return Some((ty, read));
        };
        // The value is read in the four-state type, where an unknown bit is
        // still there to be seen.
        let read = self.evaluate(value, Some(&four_state))?;
        Some(if read.is_unknown() {
            (four_state, read)
        } else {
            let read = read.convert_to(&ty);
            (ty, read)
        })
    }

    /// Reads one specparam assignment using its initializer's type (IEEE
    /// 1364-2005 §3.12). [`MapScope::add_item`] also accounts for a range
    /// on the enclosing declaration.
    pub fn specparam(&mut self, assign: &ast::SpecparamAssign) -> Option<(String, Binding)> {
        self.specparam_with_type(assign, None)
    }

    fn specparam_with_type(
        &mut self,
        assign: &ast::SpecparamAssign,
        written: Option<&DataType>,
    ) -> Option<(String, Binding)> {
        let node = assign.syntax();
        let name = name_of(node)?;
        if assign.pulse_control().is_some() {
            self.unsupported(node.text_range(), "a `PATHPULSE$` specparam");
            return Some((name, Binding::variable(DataType::Error)));
        }
        let value = assign.value()?;
        let (ty, value) = if let Some(ty) = written {
            (ty.clone(), self.evaluate(&value, Some(ty))?)
        } else if let Some(read) = self.untyped_stream(&value) {
            (read.ty, read.value?)
        } else {
            let ty = self.type_of(&value);
            self.value_of_inferred_type(&value, ty)?
        };
        Some((name, Binding::constant(ty, value)))
    }

    /// A function's return type: what `function` writes before the name, or
    /// one bit of `logic` (IEEE 1364-2005 §10.2.1; IEEE 1800-2017 §13.4). A
    /// constant function gives a string, an unpacked struct or an array of
    /// any kind as it gives an integral or a real value, through the
    /// variable of its name (IEEE 1800-2017 §13.4.1; §6.16, §6.8, §7.4 to
    /// §7.10).
    pub fn function_return_type(&mut self, function: &ast::FunctionDecl) -> DataType {
        match self.type_in(function.syntax()) {
            None => DataType::logic(),
            Some(ty) if ty == DataType::Error => ty,
            Some(ty) if declares_anonymous_return_type(function) => {
                self.function_returns.bind(function, ty)
            }
            Some(ty)
                if ty.is_integral()
                    || ty.is_real()
                    || ty.is_aggregate()
                    || matches!(ty, DataType::String | DataType::Void) =>
            {
                ty
            }
            Some(ty) => {
                self.error(
                    function.syntax().text_range(),
                    format!("a function returns no value of type `{ty}`"),
                )
                .ty
            }
        }
    }
}

/// A named return type already shares its declaration's members. An inline
/// declaration creates members while resolving the function's signature.
fn declares_anonymous_return_type(function: &ast::FunctionDecl) -> bool {
    let Some(ty) = function.syntax().child_node(SyntaxKind::DATA_TYPE) else {
        return false;
    };
    ty.descendants().any(|node| {
        matches!(
            node.kind(),
            SyntaxKind::STRUCT_DECL | SyntaxKind::UNION_DECL | SyntaxKind::ENUM_DECL
        )
    })
}

/// Whether an element of a declaration is part of its type.
enum TypeStep {
    More,
    End,
}

/// Header expressions can call a function declared later in the module. Keep
/// these declarations available for lookup while ports are bound in order.
/// The body pass still declares each function, and diagnoses duplicates there.
struct HeaderFunctions<'a> {
    module: &'a ast::ModuleDecl,
    functions: BTreeMap<String, ast::FunctionDecl>,
    resolved_header: MapScope,
}

struct PortScope<'a> {
    declared: &'a MapScope,
    header: &'a HeaderFunctions<'a>,
    lexical: RefCell<BTreeMap<String, Rc<MapScope>>>,
}

/// What one parameter declaration gives its names: the type it writes
/// before them, a signing alone where it writes one alone, and whether it
/// is a declaration of type parameters or localparams.
#[derive(Default)]
struct ParameterDeclaration {
    written: Option<DataType>,
    signing: Option<Sign>,
    is_type: bool,
    is_local: bool,
}

impl HeaderFunctions<'_> {
    fn scope<'a>(&'a self, declared: &'a MapScope) -> PortScope<'a> {
        PortScope {
            declared,
            header: self,
            lexical: RefCell::default(),
        }
    }
}

impl Resolver for PortScope<'_> {
    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        let [name] = path else { return None };
        self.declared.get(name).cloned().or_else(|| {
            self.header
                .functions
                .get(identifier_key(name))
                .cloned()
                .map(Binding::Function)
        })
    }

    fn reference_error(&self, name: &str, at: TextRange) -> Option<String> {
        self.declared.reference_error(name, at)
    }

    fn bindings_at_function(&self, function: &ast::FunctionDecl) -> Option<Rc<MapScope>> {
        let name = identifier_key(function.name()?);
        if self.header.functions.get(name) != Some(function) {
            return None;
        }
        if let Some(bindings) = self.lexical.borrow().get(name) {
            return Some(Rc::clone(bindings));
        }
        let mut bindings = self.declared.clone();
        bindings.include_resolved(&self.header.resolved_header);
        // Replay the ordinary declaration reader up to this function. The
        // module body pass owns diagnostics for these declarations.
        let mut diags = Diagnostics::new();
        for item in self.header.module.items() {
            if matches!(&item, ast::Item::Function(decl) if decl == function) {
                break;
            }
            bindings.add_item(&item, &mut diags);
        }
        let bindings = Rc::new(bindings);
        self.lexical
            .borrow_mut()
            .insert(name.to_owned(), Rc::clone(&bindings));
        Some(bindings)
    }

    fn function_return_types(&self) -> Option<&FunctionReturnTypes> {
        self.declared.function_return_types()
    }

    fn is_net(&self, name: &str) -> bool {
        self.declared.is_net(name)
    }

    fn is_const_variable(&self, name: &str) -> bool {
        self.declared.is_const_variable(name)
    }

    fn time_scale(&self) -> TimeScale {
        self.declared.time_scale()
    }
}

impl MapScope {
    /// Binds what an item of a module body declares in this scope: the
    /// parameters with their values, a typedef and the names of its enum, a
    /// function, the genvars, the events, and the variables and nets with
    /// their types. The items of a scope are added in order, as a parameter
    /// may use the ones before it. A name the scope declares already is
    /// reported at the second declaration of it, and the first stands.
    pub fn add_item(&mut self, item: &ast::Item, diags: &mut Diagnostics) {
        if let ast::Item::Timeunit(declaration) = item {
            // Elaboration reports a declaration the rule refuses.
            if let Ok(scale) = time_rules::declare(self.declared_time_scale(), declaration) {
                self.set_time_scale(scale);
            }
            return;
        }
        match item {
            ast::Item::Param(decl) => self.add_parameters(decl, None, diags),
            ast::Item::Specparam(decl) => {
                let written = Evaluator::new(self, diags).type_in(decl.syntax());
                if written == Some(DataType::Error) {
                    return;
                }
                for assign in decl.assignments() {
                    if let Some((name, binding)) =
                        Evaluator::new(self, diags).specparam_with_type(&assign, written.as_ref())
                    {
                        self.declare(&name, binding, name_range(assign.syntax()), diags);
                    }
                }
            }
            ast::Item::Typedef(decl) if !decl.is_forward() => {
                if let Some((name, ty)) = Evaluator::new(self, diags).typedef(decl) {
                    bind_typedef(decl, &name, ty, |name, binding, at| {
                        self.declare(name, binding, at, diags);
                    });
                }
            }
            ast::Item::Function(function) => {
                // The names of an enum written as the return type are the
                // scope's, where the function is declared (§6.19).
                if declares_enum(function.syntax()).is_some() {
                    let ty = Evaluator::new(self, diags).function_return_type(function);
                    self.bind_enum(function.syntax(), &ty, diags);
                }
                if let Some(name) = function.name() {
                    self.declare(
                        name,
                        Binding::Function(function.clone()),
                        name_range(function.syntax()),
                        diags,
                    );
                }
            }
            ast::Item::Class(class) => {
                // Bind the class type so its use does not also report an unknown name.
                diags.unsupported(class.syntax().text_range(), "a class declaration");
                if let Some(name) = class.name() {
                    self.declare(
                        name,
                        Binding::Type(DataType::Named(vec![name.to_owned()])),
                        name_range(class.syntax()),
                        diags,
                    );
                }
            }
            ast::Item::Genvar(node) | ast::Item::Event(node) => {
                let ty = if matches!(item, ast::Item::Genvar(_)) {
                    DataType::integer()
                } else {
                    DataType::Event
                };
                for name in node.child_nodes(SyntaxKind::DECL_ITEM) {
                    if let Some(text) = name_of(&name) {
                        self.declare(
                            &text,
                            Binding::variable(ty.clone()),
                            name_range(&name),
                            diags,
                        );
                    }
                }
            }
            ast::Item::Var(decl) => self.add_variables(
                decl.names(),
                decl.syntax(),
                if decl.is_const() {
                    Kind::Const
                } else {
                    Kind::Variable
                },
                diags,
            ),
            ast::Item::Net(decl) => {
                self.add_variables(decl.names(), decl.syntax(), Kind::Net, diags)
            }
            _ => {}
        }
    }

    /// Declares what a module's header lists, in the order of the header:
    /// the parameters of its `#( ... )` list, then its ports (IEEE
    /// 1364-2005 §12.2.1, §3.11, §12.3.3; IEEE 1800-2017 §A.1.3.1,
    /// §6.20.2, §6.20.3, §23.2.2.2–4). Each parameter is declared as a
    /// `parameter` or a `localparam` of the body is ([`Self::add_parameters`]):
    /// by its name, with the type it writes and its default value, a type
    /// parameter as a type. A default reads the parameters before it.
    ///
    /// Each port of an ANSI declaration is declared by its name, with the
    /// type it declares and its dimensions, as a net or as a variable. A
    /// port is a variable when its kind is explicitly `var`, its direction
    /// is `ref`, or it is an output with an explicit data type and no net
    /// kind. In SystemVerilog `reg` is a data type, so `input reg a` has the
    /// default input net kind. A bare name inherits the preceding direction,
    /// type and kind. A port that writes a kind or data type can inherit the
    /// direction alone.
    /// Enum names are bound before an initializer reads them (§6.19).
    /// Input defaults must be constant and are checked against the port type.
    /// Output variable initializers must be constant in Verilog-2005
    /// (A.2.1.2). SystemVerilog allows them to read signals.
    /// Inout and ref ports cannot have a default. A default of a parameter
    /// and the expressions of a port can call functions declared in the
    /// module body.
    /// A header of names declares no port here and a `.name` port binds
    /// nothing. An interface port is reported as unsupported and binds its
    /// names and bare continuations to the error type. A name the header
    /// declares twice is reported at the later declaration and the first
    /// binding stands.
    pub fn add_ports(&mut self, module: &ast::ModuleDecl, diags: &mut Diagnostics) {
        let Some(module_header) = module.header() else {
            return;
        };
        let params: Vec<ast::ParamDecl> = module_header
            .params()
            .into_iter()
            .flat_map(|list| list.declarations())
            .collect();
        let ports = module_header.ports();
        if params.is_empty() && ports.is_none() {
            return;
        }
        // The module's time scale applies to the header as well as the
        // body (IEEE 1800-2017 §3.14.2, §5.8). Read it before saving the
        // initial scope used for header retries.
        for unit in module.timeunits() {
            self.add_item(&ast::Item::Timeunit(unit), diags);
        }
        let mut functions = BTreeMap::new();
        for item in module.items() {
            if let ast::Item::Function(function) = item {
                if let Some(name) = function.name() {
                    functions
                        .entry(identifier_key(name).to_owned())
                        .or_insert(function);
                }
            }
        }
        let mut header = HeaderFunctions {
            module,
            functions,
            resolved_header: MapScope::new(),
        };
        if header.functions.is_empty() {
            self.read_parameters(&params, &header, diags);
            if let Some(ports) = &ports {
                self.read_ports(ports, &header, diags);
            }
            return;
        }

        // A function can query the type of a later port or type parameter.
        // Retry an unresolved header only while another port type, type
        // parameter or enum member becomes known.
        // Only callees see these forward bindings. The header itself and
        // duplicate diagnostics still use declaration order.
        let initial = self.clone();
        loop {
            let mut pass = Diagnostics::new();
            self.read_parameters(&params, &header, &mut pass);
            if let Some(ports) = &ports {
                self.read_ports(ports, &header, &mut pass);
            }
            if !pass.has_errors() || !header.resolved_header.include_resolved(self) {
                diags.extend(pass);
                break;
            }
            self.clone_from(&initial);
        }
    }

    /// Declares, in the order of the list, the parameters a module's
    /// `#( ... )` list declares (IEEE 1364-2005 §12.2.1; IEEE 1800-2017
    /// §A.1.3.1), each as the body reads a parameter declaration. An
    /// element that writes a keyword or data type starts a new type
    /// declaration; a name alone inherits the preceding type. The active
    /// parameter keyword persists until the next explicit keyword. Read as
    /// Verilog-2005, the first element of the list requires `parameter`.
    /// The module's functions are in scope for a default value.
    fn read_parameters(
        &mut self,
        params: &[ast::ParamDecl],
        header: &HeaderFunctions<'_>,
        diags: &mut Diagnostics,
    ) {
        let mut declaration = ParameterDeclaration::default();
        for (index, decl) in params.iter().enumerate() {
            let keyword = decl.keyword();
            // A Verilog-2005 list is one of `parameter_declaration`s (IEEE
            // 1364-2005 §12.2.1, §A.1.3), so its first element writes the
            // keyword and a name alone can only continue a declaration. A
            // list that starts with a name is IEEE 1800's
            // `list_of_param_assignments` (§A.1.3).
            if index == 0 && keyword.is_none() && !decl.syntax().language().is_systemverilog() {
                let at = decl.assignments().next().map_or_else(
                    || decl.syntax().text_range(),
                    |assign| name_range(assign.syntax()),
                );
                diags.error(
                    at,
                    "a parameter port list that omits its first `parameter` requires SystemVerilog",
                );
            }
            if let Some(keyword) = keyword {
                declaration.is_local = keyword == "localparam";
            } else if let Some(implicit) = decl
                .syntax()
                .children_with_tokens()
                .find(|element| !element.is_trivia() && element.kind() != SyntaxKind::ATTRIBUTE)
                .filter(|element| {
                    matches!(element.kind(), SyntaxKind::SIGNING | SyntaxKind::DIMENSION)
                })
            {
                diags.error(
                    implicit.text_range(),
                    "an implicit parameter data type requires a parameter or localparam keyword",
                );
            }
            let (signing, written) = self.in_header(Some(header), diags, |evaluator| {
                parameter_type(evaluator, decl.syntax())
            });
            let is_type = decl.is_type();
            if is_type || keyword.is_some() || written.is_some() || signing.is_some() {
                declaration.written = written;
                declaration.signing = signing;
                declaration.is_type = is_type;
            }
            self.bind_parameters(decl, &declaration, Some(header), diags);
        }
    }

    /// Binds what a parameter declaration of a body declares (IEEE
    /// 1364-2005 §3.11; IEEE 1800-2017 §6.20.2, §6.20.3), through
    /// [`Self::bind_parameters`].
    fn add_parameters(
        &mut self,
        decl: &ast::ParamDecl,
        functions: Option<&HeaderFunctions<'_>>,
        diags: &mut Diagnostics,
    ) {
        let (signing, written) = self.in_header(functions, diags, |evaluator| {
            parameter_type(evaluator, decl.syntax())
        });
        let declaration = ParameterDeclaration {
            written,
            signing,
            is_type: decl.is_type(),
            is_local: decl.keyword() == Some("localparam"),
        };
        self.bind_parameters(decl, &declaration, functions, diags);
    }

    /// Binds the assignments of a parameter declaration of the type
    /// `declaration` writes: each parameter by its name, with its type and
    /// its default value, and a type parameter as a type. The names of an
    /// enum written as the type of the parameters are the scope's before a
    /// value reads them (§6.19). A value reads what the scope has bound
    /// already. `functions` names the module's functions while its header
    /// is read, so that a default value can call one declared in the body;
    /// `None` in the body itself.
    fn bind_parameters(
        &mut self,
        decl: &ast::ParamDecl,
        declaration: &ParameterDeclaration,
        functions: Option<&HeaderFunctions<'_>>,
        diags: &mut Diagnostics,
    ) {
        let ParameterDeclaration {
            written,
            signing,
            is_type,
            is_local,
        } = declaration;
        if let Some(ty) = written {
            self.bind_enum(decl.syntax(), ty, diags);
        }
        for assign in decl.assignments() {
            if assign.value().is_none() && *is_local {
                diags.error(
                    name_range(assign.syntax()),
                    "a localparam must have a default",
                );
            }
            // An overridable value parameter that writes no data type and no
            // unpacked dimensions, a signing alone included, and has no
            // default, has neither a type nor a value until an instance
            // overrides it (§A.1.3.1, §6.20.1). Its name is the scope's, and
            // each read of it is reported at the name.
            let undetermined = assign.value().is_none()
                && !*is_type
                && !*is_local
                && written.is_none()
                && assign
                    .syntax()
                    .child_node(SyntaxKind::UNPACKED_DIMENSION)
                    .is_none();
            let binding = self.in_header(functions, diags, |evaluator| {
                evaluator.parameter(&assign, written.as_ref(), *signing, *is_type)
            });
            if let Some((name, binding)) = binding {
                // An enum written in a type parameter's default introduces
                // its names in this scope just as a written type does.
                if let Binding::Type(ty) = &binding {
                    self.bind_enum(assign.syntax(), ty, diags);
                }
                self.declare_with(
                    &name,
                    binding,
                    name_range(assign.syntax()),
                    diags,
                    undetermined,
                );
            } else if let Some(name) = assign.syntax().child_node(SyntaxKind::NAME) {
                // A second declaration whose default is not a constant is
                // still a second declaration of the name.
                self.declared_twice(name.text(), name_range(assign.syntax()), diags);
            }
        }
    }

    /// What `body` reads with an evaluator over this scope: as the header
    /// reads it where `functions` names the module's functions, else as the
    /// body does. The evaluator is gone when this returns, so the caller
    /// may then bind what was read.
    fn in_header<T>(
        &self,
        functions: Option<&HeaderFunctions<'_>>,
        diags: &mut Diagnostics,
        body: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T {
        let Some(functions) = functions else {
            return body(&mut Evaluator::new(self, diags));
        };
        let scope = functions.scope(self);
        body(&mut Evaluator::new(&scope, diags))
    }

    /// Adds the values and the types `other` resolved that this scope does
    /// not bind yet, and whether there was one.
    fn include_resolved(&mut self, other: &MapScope) -> bool {
        let mut added = false;
        for (name, binding) in other.bindings() {
            let (Binding::Value { ty, .. } | Binding::Type(ty)) = binding else {
                continue;
            };
            // The error type of a parameter port that writes neither a type
            // nor a default value is its declaration, not a failed read: a
            // function declared after it reads it as such.
            let undetermined = other.is_undetermined(name);
            if (*ty == DataType::Error && !undetermined) || self.get(name).is_some() {
                continue;
            }
            if undetermined {
                self.insert_undetermined(name, binding.clone());
            } else if other.is_net(name) {
                self.insert_net(name, ty.clone());
            } else {
                self.insert(name, binding.clone());
            }
            added = true;
        }
        added
    }

    fn read_ports(
        &mut self,
        ports: &ast::PortList,
        header: &HeaderFunctions<'_>,
        diags: &mut Diagnostics,
    ) {
        // What the declaration before a name alone declared.
        let mut inherited: Option<(PortDirection, DataType, Kind)> = None;
        for node in ports.ports() {
            let Some(decl) = ast::PortDecl::cast(node.clone()) else {
                continue;
            };
            let written_direction = decl.direction().map(PortDirection::of);
            let direction = written_direction
                .or_else(|| inherited.as_ref().map(|port| port.0))
                .unwrap_or(PortDirection::Inout);
            let net_type = decl.net_type();
            let (ty, kind) = if self.port_is_interface(&decl) {
                diags.unsupported(node.text_range(), "an interface port");
                (DataType::Error, Kind::Variable)
            } else {
                let written = (!decl.is_explicit_port())
                    .then(|| {
                        let scope = header.scope(self);
                        Evaluator::new(&scope, diags).type_in(&node)
                    })
                    .flatten();
                match inherited {
                    Some((_, ty, kind)) if decl.inherits_type() => (ty, kind),
                    _ => {
                        let variable = decl.is_var()
                            || direction == PortDirection::Ref
                            || (direction == PortDirection::Output
                                && (net_type == Some("reg")
                                    || (net_type.is_none() && writes_a_data_type(&node))));
                        (
                            written.unwrap_or_else(DataType::logic),
                            if variable { Kind::Variable } else { Kind::Net },
                        )
                    }
                }
            };
            inherited = Some((direction, ty.clone(), kind));
            // The names of an enum written as the type of the ports are the
            // scope's before a default value reads them (§6.19).
            self.bind_enum(&node, &ty, diags);
            for item in decl.names() {
                let scope = header.scope(self);
                let mut evaluator = Evaluator::new(&scope, diags);
                let item_type = evaluator.with_dimensions(&ty, &item);
                if let Some(value) = item.value().filter(|_| item_type != DataType::Error) {
                    match direction {
                        PortDirection::Output if node.language().is_systemverilog() => {
                            evaluator.check_variable_initializer(&value, &item_type)
                        }
                        PortDirection::Input | PortDirection::Output => {
                            let evaluated = evaluator.with_elaboration_constant(|evaluator| {
                                evaluator.evaluate(&value, Some(&item_type))
                            });
                            if evaluated.is_some() {
                                evaluator.check_constant_expression(&value);
                            }
                        }
                        PortDirection::Inout => diags.error(
                            value.text_range(),
                            "an inout port cannot have a default value",
                        ),
                        PortDirection::Ref => diags
                            .error(value.text_range(), "a ref port cannot have a default value"),
                    }
                }
                if let Some(name) = item.name() {
                    let at = name_range(item.syntax());
                    if self.declared_twice(name, at, diags) {
                        continue;
                    }
                    match kind {
                        Kind::Net => self.insert_net(name, item_type),
                        Kind::Variable | Kind::Const => {
                            self.insert(name, Binding::variable(item_type));
                        }
                    }
                }
            }
        }
    }

    /// An unqualified name can designate an interface or a visible typedef.
    /// A written direction or kind, a scoped name, or packed dimensions
    /// leave only the data type interpretation (Annex A.1.3).
    fn port_is_interface(&self, decl: &ast::PortDecl) -> bool {
        if decl.is_interface_port() {
            return true;
        }
        if decl.direction().is_some() || decl.net_type().is_some() || decl.is_var() {
            return false;
        }
        let Some(path) = decl
            .data_type()
            .and_then(|ty| ty.child(SyntaxKind::PATH_EXPR))
        else {
            return false;
        };
        matches!(path_of(&path).as_slice(), [name]
            if decl.ranges().next().is_none() && !matches!(self.get(name), Some(Binding::Type(_))))
    }

    fn add_variables(
        &mut self,
        names: impl IntoIterator<Item = ast::DeclItem>,
        node: &SyntaxNode,
        kind: Kind,
        diags: &mut Diagnostics,
    ) {
        let ty = Evaluator::new(self, diags)
            .type_in(node)
            .unwrap_or_else(DataType::logic);
        if ty == DataType::Error {
            return;
        }
        // The names of an enum written as the type of the variables are the
        // scope's before an initializer reads them (§6.19).
        self.bind_enum(node, &ty, diags);
        for item in names {
            let mut evaluator = Evaluator::new(self, diags);
            let item_type = evaluator.with_dimensions(&ty, &item);
            if let Some(value) = item.value() {
                evaluator.check_variable_initializer(&value, &item_type);
            }
            if let Some(text) = name_of(item.syntax()) {
                let at = name_range(item.syntax());
                if self.declared_twice(&text, at, diags) {
                    continue;
                }
                match kind {
                    Kind::Const => self.insert_const_variable(&text, item_type),
                    Kind::Net => self.insert_net(&text, item_type),
                    Kind::Variable => {
                        self.insert(&text, Binding::variable(item_type));
                    }
                }
            }
        }
    }

    /// Binds the names of the enum that `ty` is, as a typedef binds them.
    fn bind_enum(&mut self, node: &SyntaxNode, ty: &DataType, diags: &mut Diagnostics) {
        bind_declared_enum_names(node, ty, |name, binding, at| {
            self.declare(name, binding, at, diags)
        });
    }
}

/// The range of the name a `PARAM_ASSIGN` or a `DECL_ITEM` declares, or of
/// the node when it names none.
pub(super) fn name_range(node: &SyntaxNode) -> TextRange {
    node.child_node(SyntaxKind::NAME)
        .map_or_else(|| node.text_range(), |name| name.text_range())
}

/// Enum member initializers can read members declared before them.
struct EnumScope<'a> {
    outer: &'a dyn Resolver,
    members: MapScope,
}

impl Resolver for EnumScope<'_> {
    fn enclosing(&self) -> Option<&dyn Resolver> {
        Some(self.outer)
    }

    fn reference_error(&self, name: &str, at: TextRange) -> Option<String> {
        if self.members.get(name).is_some() {
            None
        } else {
            self.outer.reference_error(name, at)
        }
    }

    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        self.members
            .lookup(path)
            .or_else(|| self.outer.lookup(path))
    }

    fn function(&self, path: &[&str]) -> Option<ast::FunctionDecl> {
        self.outer.function(path)
    }
}

impl Evaluator<'_> {
    /// A typedef: the name it gives its type (IEEE 1800-2017 §6.18). The
    /// dimensions after the name are the type's unpacked dimensions.
    pub(crate) fn typedef(&mut self, decl: &ast::TypedefDecl) -> Option<(String, DataType)> {
        let node = decl.syntax();
        let name = name_of(node)?;
        let ty = self.type_in(node).unwrap_or(DataType::Error);
        let dimensions = decl
            .dimensions()
            .map(|dimension| dimension.syntax().clone());
        Some((name, self.with_unpackaged(ty, dimensions)))
    }
}

/// The enum a declaration writes as its type, when its `data_type` is an
/// enum declaration and not a type named by a path or a struct with an
/// enum among its members: a typedef, a variable, a net, a parameter or a
/// function's return type, or a type parameter's default (IEEE 1800-2017
/// §6.19).
pub(super) fn declares_enum(node: &SyntaxNode) -> Option<ast::EnumDecl> {
    let mut data_type = node.child_node(SyntaxKind::DATA_TYPE)?;
    // A type parameter's default has an extra DATA_TYPE wrapper.
    while let Some(inner) = data_type.child_node(SyntaxKind::DATA_TYPE) {
        data_type = inner;
    }
    ast::DataType::cast(data_type).and_then(|data_type| data_type.enum_decl())
}

/// Bind the names of the enum that `ty` is, through the arrays its type
/// writes, as constants of the enum's type (IEEE 1800-2017 §6.19). A type
/// that is no enum binds nothing.
pub(super) fn bind_enum_names(ty: &DataType, mut insert: impl FnMut(&str, Binding)) {
    let mut element = ty;
    loop {
        match element {
            DataType::Array(array) => element = &array.element,
            DataType::PackedArray(array) => element = &array.element,
            DataType::Enum(enumeration) => {
                for member in enumeration.names.iter() {
                    let value = Value::Int(member.value.clone(), enumeration.sign());
                    insert(&member.name, Binding::constant(element.clone(), value));
                }
                break;
            }
            _ => break,
        }
    }
}

/// Pair the evaluated members with the identifier that introduced each one.
/// A ranged identifier contributes one location for every expanded name.
fn bind_declared_enum_names(
    node: &SyntaxNode,
    ty: &DataType,
    mut insert: impl FnMut(&str, Binding, TextRange),
) {
    let Some(declaration) = declares_enum(node) else {
        return;
    };
    let mut locations = declaration
        .names()
        .filter_map(|member| {
            let written = member.syntax().child_node(SyntaxKind::NAME)?;
            let count = enum_member_names(written.text(), member.range())
                .ok()?
                .len();
            Some(std::iter::repeat_n(written.text_range(), count))
        })
        .flatten();
    bind_enum_names(ty, |name, binding| {
        let at = locations
            .next()
            .expect("a resolved enum has a source for every member");
        insert(name, binding, at);
    });
}

/// Bind the alias and any enum literals introduced by this declaration (§6.19).
pub(super) fn bind_typedef(
    decl: &ast::TypedefDecl,
    name: &str,
    ty: DataType,
    mut insert: impl FnMut(&str, Binding, TextRange),
) {
    bind_declared_enum_names(decl.syntax(), &ty, &mut insert);
    insert(name, Binding::Type(ty), name_range(decl.syntax()));
}

/// The type reference `type ( expression )` that stands as the operand
/// `element` of a binary operator, or as an expression of a `case`, through
/// its grouping parentheses, when it is one (IEEE 1800-2017 §6.23).
fn type_reference_in(
    element: &SyntaxElement,
    depths: std::ops::Range<u32>,
) -> Result<Option<(SyntaxNode, u32)>, TextRange> {
    let SyntaxElement::Node(node) = element else {
        return Ok(None);
    };
    let mut node = node.clone();
    for depth in depths {
        let Unwrapped::Node(inner) = Evaluator::unwrap(&node) else {
            return Ok(None);
        };
        if inner.kind() != SyntaxKind::PAREN_EXPR {
            return Ok((inner.kind() == SyntaxKind::TYPE_EXPR).then_some((inner, depth + 1)));
        }
        let Some(expr) = ast::ParenExpr::from_syntax(inner).inner() else {
            return Ok(None);
        };
        node = expr;
    }
    Err(node.text_range())
}

/// What a declaration of names declares them to be.
#[derive(Clone, Copy)]
enum Kind {
    Variable,
    Const,
    Net,
}

/// The direction a port declares.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PortDirection {
    Input,
    Output,
    Inout,
    Ref,
}

impl PortDirection {
    fn of(keyword: &str) -> Self {
        match keyword {
            "output" => Self::Output,
            "inout" => Self::Inout,
            "ref" => Self::Ref,
            _ => Self::Input,
        }
    }
}

/// Whether a port declaration writes a data type before its names, as
/// `output logic q` and `input my_t p` do and `output [7:0] q` does not:
/// a keyword of a data type or a type written in place or named by a path
/// (IEEE 1800-2017 §23.2.2.3).
fn writes_a_data_type(node: &SyntaxNode) -> bool {
    node.children_with_tokens()
        .take_while(|element| element.kind() != SyntaxKind::DECL_ITEM)
        .any(|element| match element {
            SyntaxElement::Node(child) => child.kind() == SyntaxKind::DATA_TYPE,
            SyntaxElement::Token(token) => {
                token.kind().is_data_type_keyword() || token.kind() == SyntaxKind::KW_event
            }
        })
}
