//! Constant parameters of elaboration: what a declaration says about a
//! parameter, and the value a parameter takes in one instance (IEEE 1364-2005
//! §12.2.1, §12.2.2; IEEE 1800 §6.20.2, §6.20.4).

use iapyx_syntax::ast::AstNode;
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::SyntaxNode;
use iapyx_value::{Bit, Sign, Vec4};

use super::eval::{self, Constants};
use super::hierarchy::is_expression;
use super::value::Value;

/// The type a parameter declaration gives its values.
#[derive(Clone, Debug)]
pub enum ParamType {
    /// The type of the expression that gives the value (IEEE 1364-2005
    /// §12.2.2).
    Inferred,
    /// A range, `[msb:lsb]`, with its signing.
    Range {
        msb: SyntaxNode,
        lsb: SyntaxNode,
        signed: bool,
        /// The range follows a two-state keyword, `bit [3:0]`: an `x` or `z`
        /// bit of the value becomes 0 (IEEE 1800 §6.11.2).
        two_state: bool,
    },
    /// An integer type keyword: `integer`, `time`, `int`, `logic` and the
    /// rest of IEEE 1800 §6.3, with the `signed` or `unsigned` that follows
    /// it, which overrides the keyword's own signing.
    Integer {
        keyword: &'static str,
        sign: Option<Sign>,
    },
    /// Only `signed` or `unsigned`: the value keeps its width and takes this
    /// signing (IEEE 1364-2005 §12.2.2).
    Signing(Sign),
    Real,
    /// A type this stage does not elaborate yet; the text names it.
    Unsupported(&'static str),
}

/// One parameter as its declaration says (A.2.1 `param_assignment`).
#[derive(Clone, Debug)]
pub struct Declared {
    pub name: String,
    /// A `localparam`, which no override may change (IEEE 1364-2005 §12.2.2).
    pub local: bool,
    /// Declared in the module header's `#( ... )`, where an instantiation
    /// may override it by position.
    pub header: bool,
    pub ty: ParamType,
    /// The `PARAM_ASSIGN` node: the name and the default.
    pub decl: SyntaxNode,
    /// The default expression, when there is one.
    pub default: Option<SyntaxNode>,
}

/// Every parameter of one `parameter` or `localparam` declaration.
pub fn collect(decl: &iapyx_syntax::ast::ParamDecl, header: bool) -> Vec<Declared> {
    let mut declared = Vec::new();
    let node = decl.syntax();
    let lists = if header {
        node.child_nodes(PARAM_DECL).collect::<Vec<_>>()
    } else {
        vec![node.clone()]
    };
    let mut local = false;
    let mut ty = ParamType::Inferred;
    for list in lists {
        // The parser gives each header entry its own PARAM_DECL. An entry
        // with only an assignment continues the preceding declaration.
        let starts_declaration = list.children_with_tokens().any(|element| {
            !element.is_trivia()
                && !matches!(element.kind(), ATTRIBUTE | ATTRIBUTE_LIST | PARAM_ASSIGN)
        });
        if !header || starts_declaration {
            local = list
                .children_with_tokens()
                .any(|element| element.kind() == KW_localparam);
            ty = declared_type(&list);
        }
        for assign in list.child_nodes(PARAM_ASSIGN) {
            declared.push(from_assign(assign, local, header, &ty));
        }
    }
    declared
}

fn from_assign(
    assign: SyntaxNode,
    local: bool,
    header: bool,
    declared_type: &ParamType,
) -> Declared {
    let parsed = iapyx_syntax::ast::ParamAssign::from_syntax(assign.clone());
    let name = super::simple_name(parsed.name().unwrap_or_default());
    let value = parsed.value();
    let is_type = value.as_ref().is_some_and(|node| node.kind() == DATA_TYPE);
    let ty = if is_type {
        ParamType::Unsupported("a type parameter")
    } else if assign.child_nodes(UNPACKED_DIMENSION).next().is_some() {
        ParamType::Unsupported("an array parameter")
    } else {
        declared_type.clone()
    };
    Declared {
        name,
        local,
        header,
        ty,
        decl: assign,
        default: value,
    }
}

/// The type the declaration before the assignments names.
fn declared_type(list: &SyntaxNode) -> ParamType {
    let decl = iapyx_syntax::ast::ParamDecl::from_syntax(list.clone());
    if decl.is_type() {
        return ParamType::Unsupported("a type parameter");
    }
    // A `signed` or `unsigned` written in the declaration, before the names.
    let explicit = list
        .descendant_tokens()
        .take_while(|token| token.kind() != EQ)
        .find_map(|token| match token.kind() {
            KW_signed => Some(Sign::Signed),
            KW_unsigned => Some(Sign::Unsigned),
            _ => None,
        });
    let keyword = list
        .children_with_tokens()
        .take_while(|element| element.kind() != PARAM_ASSIGN)
        .filter_map(iapyx_syntax::SyntaxElement::into_token)
        .find(|token| {
            token.kind().is_integer_vector_type()
                || token.kind().is_integer_atom_type()
                || token.kind().is_non_integer_type()
                || token.kind() == KW_string
        });
    let typed = list.child_node(DATA_TYPE);
    // A typedef or class-scoped name is not an inferred type: its width and
    // sign come from the declaration it names, which is not resolved yet.
    if typed
        .as_ref()
        .is_some_and(|node| node.child_node(PATH_EXPR).is_some())
    {
        return ParamType::Unsupported("a parameter of a named type");
    }
    // An inline packed `struct`, `union` or `enum` fixes the width of the
    // value just as a named type does, and the declaration it sits in is not
    // resolved yet either.
    if typed.as_ref().is_some_and(|node| {
        [STRUCT_DECL, UNION_DECL, ENUM_DECL]
            .into_iter()
            .any(|kind| node.child_node(kind).is_some())
    }) {
        return ParamType::Unsupported("a parameter of an inline struct, union or enum type");
    }
    let mut ranges = list
        .child_nodes(DIMENSION)
        .chain(typed.iter().flat_map(|node| node.child_nodes(DIMENSION)));
    if ranges.nth(1).is_some() {
        return ParamType::Unsupported("a multidimensional packed parameter");
    }
    if let Some(range) = decl.range() {
        let mut bounds = range.children().filter(is_expression);
        if let (Some(msb), Some(lsb)) = (bounds.next(), bounds.next()) {
            return ParamType::Range {
                msb,
                lsb,
                signed: explicit == Some(Sign::Signed) || decl.is_signed(),
                two_state: keyword
                    .as_ref()
                    .is_some_and(|token| is_two_state(token.kind().name())),
            };
        }
    }
    match keyword {
        Some(token) if token.kind().is_non_integer_type() => ParamType::Real,
        Some(token)
            if token.kind().is_integer_vector_type() || token.kind().is_integer_atom_type() =>
        {
            ParamType::Integer {
                keyword: token.kind().name(),
                sign: explicit,
            }
        }
        Some(token) if token.kind() == KW_string => ParamType::Unsupported("a string parameter"),
        _ => match explicit {
            Some(sign) => ParamType::Signing(sign),
            None => ParamType::Inferred,
        },
    }
}

/// An integer type whose bits are 0 or 1 only (IEEE 1800 §6.11.2).
pub(super) fn is_two_state(keyword: &str) -> bool {
    matches!(keyword, "bit" | "byte" | "shortint" | "int" | "longint")
}

#[derive(Clone, Copy)]
pub(super) enum ResolvedType {
    Inferred,
    Signing(Sign),
    Real,
    Integral {
        width: u32,
        sign: Sign,
        range: Option<(i128, i128)>,
        two_state: bool,
    },
    Error,
}

impl ResolvedType {
    pub(super) fn width(self) -> Option<u32> {
        match self {
            Self::Integral { width, .. } => Some(width),
            _ => None,
        }
    }

    pub(super) fn range(self) -> Option<(i128, i128)> {
        match self {
            Self::Integral { range, .. } => range,
            _ => None,
        }
    }
}

/// Resolve packed bounds in the declaring scope before evaluating the value.
pub(super) fn resolve_type(
    cx: &mut impl Constants,
    ty: &ParamType,
    node: &SyntaxNode,
) -> ResolvedType {
    match ty {
        ParamType::Inferred => ResolvedType::Inferred,
        ParamType::Unsupported(what) => {
            cx.report(node, format!("not supported yet: {what}"));
            ResolvedType::Error
        }
        ParamType::Real => ResolvedType::Real,
        ParamType::Signing(sign) => ResolvedType::Signing(*sign),
        ParamType::Integer { keyword, sign } => {
            let (width, default) = eval::integer_type(keyword).unwrap_or((32, Sign::Signed));
            ResolvedType::Integral {
                width,
                sign: sign.unwrap_or(default),
                range: None,
                two_state: is_two_state(keyword),
            }
        }
        ParamType::Range {
            msb,
            lsb,
            signed,
            two_state,
        } => {
            let msb = eval::eval(cx, msb);
            let lsb = eval::eval(cx, lsb);
            let (Some(left), Some(right)) = (msb.to_i128(), lsb.to_i128()) else {
                if !matches!(msb, Value::Error) && !matches!(lsb, Value::Error) {
                    cx.report(
                        node,
                        "a parameter range whose bounds are not constant integers".to_owned(),
                    );
                }
                return ResolvedType::Error;
            };
            let span = left.abs_diff(right);
            if span >= 1 << 22 {
                cx.report(node, "a parameter range wider than 2^22 bits".to_owned());
                return ResolvedType::Error;
            }
            ResolvedType::Integral {
                width: span as u32 + 1,
                sign: if *signed {
                    Sign::Signed
                } else {
                    Sign::Unsigned
                },
                range: Some((left, right)),
                two_state: *two_state,
            }
        }
    }
}

/// Convert an evaluated expression to the parameter's declared type.
pub(super) fn convert(
    cx: &mut impl Constants,
    value: Value,
    ty: ResolvedType,
    node: &SyntaxNode,
) -> Value {
    match ty {
        ResolvedType::Inferred => value,
        ResolvedType::Error => Value::Error,
        ResolvedType::Signing(sign) => match value {
            Value::Int(bits, _) => Value::Int(bits, sign),
            other => other,
        },
        ResolvedType::Integral {
            width,
            sign,
            two_state,
            ..
        } => to_integer(cx, value, width, sign, two_state, node),
        ResolvedType::Real => match value {
            Value::Real(_) => value,
            Value::Int(_, _) => match value.to_f64() {
                Some(real) => Value::Real(real),
                None => {
                    cx.report(
                        node,
                        "a real parameter given a value with x or z bits".to_owned(),
                    );
                    Value::Error
                }
            },
            Value::Str(_) => {
                cx.report(node, "a real parameter given a string".to_owned());
                Value::Error
            }
            Value::Error => Value::Error,
        },
    }
}

pub(super) fn to_integer(
    cx: &mut impl Constants,
    value: Value,
    width: u32,
    sign: Sign,
    two_state: bool,
    node: &SyntaxNode,
) -> Value {
    match value {
        // The value is extended as its own signedness says, then read with
        // the type's (IEEE 1364-2005 §5.4, §5.5.1). A two-state type has no x
        // or z: they become 0.
        Value::Int(bits, value_sign) => {
            let mut bits = bits.resized(width, value_sign);
            if two_state && !bits.is_two_state() {
                bits = Vec4::from_bits(
                    &bits
                        .to_bits()
                        .into_iter()
                        .map(|bit| match bit {
                            Bit::One => Bit::One,
                            _ => Bit::Zero,
                        })
                        .collect::<Vec<_>>(),
                );
            }
            Value::Int(bits, sign)
        }
        Value::Real(real) => {
            Value::Int(Vec4::from_u128(width, eval::round_real(real) as u128), sign)
        }
        Value::Str(_) => {
            cx.report(node, "an integer parameter given a string".to_owned());
            Value::Error
        }
        Value::Error => Value::Error,
    }
}
