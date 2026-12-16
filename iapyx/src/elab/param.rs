//! Constant parameters of elaboration: what a declaration says about a
//! parameter, and the value a parameter takes in one instance (IEEE 1364-2005
//! §12.2.1, §12.2.2; IEEE 1800 §6.20.2, §6.20.4).

use iapyx_syntax::ast::AstNode;
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::SyntaxNode;
use iapyx_value::{Sign, Vec4};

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
    },
    /// An integer type keyword: `integer`, `time`, `int`, `logic` and the
    /// rest of IEEE 1800 §6.3.
    Integer {
        keyword: &'static str,
    },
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
    let lists: Vec<SyntaxNode> = std::iter::once(node.clone())
        .chain(node.descendants())
        .filter(|inner| inner.kind() == PARAM_DECL)
        .collect();
    for list in lists {
        let local = list
            .first_token()
            .is_some_and(|token| token.kind() == KW_localparam);
        for assign in list.child_nodes(PARAM_ASSIGN) {
            declared.push(from_assign(assign, local, header, &list));
        }
    }
    declared
}

fn from_assign(assign: SyntaxNode, local: bool, header: bool, list: &SyntaxNode) -> Declared {
    let parsed = iapyx_syntax::ast::ParamAssign::from_syntax(assign.clone());
    let name = parsed.name().unwrap_or_default().to_owned();
    let value = parsed.value();
    let is_type = value.as_ref().is_some_and(|node| node.kind() == DATA_TYPE);
    let ty = if is_type {
        ParamType::Unsupported("a type parameter")
    } else if assign.child_nodes(UNPACKED_DIMENSION).next().is_some() {
        ParamType::Unsupported("an array parameter")
    } else {
        declared_type(list)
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
    match decl.param_type() {
        Some("integer") => return ParamType::Integer { keyword: "integer" },
        Some("time") => return ParamType::Integer { keyword: "time" },
        Some("real") | Some("realtime") => return ParamType::Real,
        _ => {}
    }
    if let Some(range) = decl.range() {
        let mut bounds = range.children().filter(is_expression);
        if let (Some(msb), Some(lsb)) = (bounds.next(), bounds.next()) {
            return ParamType::Range {
                msb,
                lsb,
                signed: decl.is_signed(),
            };
        }
    }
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
    match keyword {
        Some(token) if token.kind().is_non_integer_type() => ParamType::Real,
        Some(token)
            if token.kind().is_integer_vector_type() || token.kind().is_integer_atom_type() =>
        {
            ParamType::Integer {
                keyword: token.kind().name(),
            }
        }
        Some(token) if token.kind() == KW_string => ParamType::Unsupported("a string parameter"),
        _ => ParamType::Inferred,
    }
}

#[derive(Clone, Copy)]
pub(super) enum ResolvedType {
    Inferred,
    Real,
    Integral {
        width: u32,
        sign: Sign,
        range: Option<(i128, i128)>,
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
        ParamType::Integer { keyword } => {
            let (width, sign) = eval::integer_type(keyword).unwrap_or((32, Sign::Signed));
            ResolvedType::Integral {
                width,
                sign,
                range: None,
            }
        }
        ParamType::Range { msb, lsb, signed } => {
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
        ResolvedType::Integral { width, sign, .. } => to_integer(cx, value, width, sign, node),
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

fn to_integer(
    cx: &mut impl Constants,
    value: Value,
    width: u32,
    sign: Sign,
    node: &SyntaxNode,
) -> Value {
    match value {
        // The value is extended as its own signedness says, then read with
        // the type's (IEEE 1364-2005 §5.4, §5.5.1).
        Value::Int(bits, value_sign) => Value::Int(bits.resized(width, value_sign), sign),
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
