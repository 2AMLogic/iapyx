//! The expressions of an elaborated design: trees of operators, literals
//! and references to objects, by index into the design.

use iapyx_value::{Bit, Vec4};

use super::source::Loc;
use super::types::TimeUnit;
use crate::design::{ExprId, ObjectId};

/// A unary operator (IEEE 1364-2005 §5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnaryOp {
    Plus,
    Minus,
    LogicalNot,
    BitNot,
    ReduceAnd,
    ReduceNand,
    ReduceOr,
    ReduceNor,
    ReduceXor,
    ReduceXnor,
}

impl UnaryOp {
    pub fn symbol(self) -> &'static str {
        match self {
            UnaryOp::Plus => "+",
            UnaryOp::Minus => "-",
            UnaryOp::LogicalNot => "!",
            UnaryOp::BitNot => "~",
            UnaryOp::ReduceAnd => "&",
            UnaryOp::ReduceNand => "~&",
            UnaryOp::ReduceOr => "|",
            UnaryOp::ReduceNor => "~|",
            UnaryOp::ReduceXor => "^",
            UnaryOp::ReduceXnor => "~^",
        }
    }
}

/// A binary operator: those of IEEE 1364-2005 §5.1, with the logical
/// implication, the equivalence and the wildcard equality of IEEE 1800
/// (§11.4.6, §11.4.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    LogicalAnd,
    LogicalOr,
    Less,
    LessEq,
    Greater,
    GreaterEq,
    Eq,
    Ne,
    CaseEq,
    CaseNe,
    WildcardEq,
    WildcardNe,
    BitAnd,
    BitOr,
    BitXor,
    BitXnor,
    ShiftLeft,
    ShiftRight,
    ArithShiftLeft,
    ArithShiftRight,
    Implies,
    Equiv,
}

impl BinaryOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Mul => "*",
            BinaryOp::Div => "/",
            BinaryOp::Rem => "%",
            BinaryOp::Pow => "**",
            BinaryOp::LogicalAnd => "&&",
            BinaryOp::LogicalOr => "||",
            BinaryOp::Less => "<",
            BinaryOp::LessEq => "<=",
            BinaryOp::Greater => ">",
            BinaryOp::GreaterEq => ">=",
            BinaryOp::Eq => "==",
            BinaryOp::Ne => "!=",
            BinaryOp::CaseEq => "===",
            BinaryOp::CaseNe => "!==",
            BinaryOp::WildcardEq => "==?",
            BinaryOp::WildcardNe => "!=?",
            BinaryOp::BitAnd => "&",
            BinaryOp::BitOr => "|",
            BinaryOp::BitXor => "^",
            BinaryOp::BitXnor => "^~",
            BinaryOp::ShiftLeft => "<<",
            BinaryOp::ShiftRight => ">>",
            BinaryOp::ArithShiftLeft => "<<<",
            BinaryOp::ArithShiftRight => ">>>",
            BinaryOp::Implies => "->",
            BinaryOp::Equiv => "<->",
        }
    }
}

/// A literal's value, as the standard fixes it from what is written.
#[derive(Clone, Debug, PartialEq)]
pub enum Const {
    /// An integer literal: its bits, and whether it is signed (IEEE
    /// 1364-2005 §2.5). The vector's width is the literal's size, 32 for
    /// an unsized one.
    Int { value: Vec4, signed: bool },
    /// An unbased, unsized literal: the bit fills its context width (IEEE 1800 §5.7.1).
    Fill(Bit),
    /// A real literal's value.
    Real(f64),
    /// A string literal's characters, its escape sequences decoded (IEEE
    /// 1364-2005 §2.6.1).
    Str(Vec<u8>),
    /// A time literal, `1ns`, as written (IEEE 1800 §5.8).
    Time { value: f64, unit: TimeUnit },
    /// A data type: the value of a type parameter (IEEE 1800 §6.20.3). The
    /// object's own type is this type.
    Type(super::TypeId),
    /// The elements of an unpacked array parameter, the one at the left
    /// bound of its first dimension first; an array of arrays holds arrays.
    /// The bounds are those of the object's type.
    Array(Vec<Const>),
}

impl Const {
    /// An integer of `width` bits from a value that fits in 64 bits.
    pub fn int(value: u64, width: u32, signed: bool) -> Const {
        Const::Int {
            value: Vec4::from_u64(width, value),
            signed,
        }
    }

    /// The integer a known literal represents, respecting its signedness.
    pub(crate) fn to_i128(&self) -> Option<i128> {
        let Self::Int { value, signed } = self else {
            return None;
        };
        let bits = value.to_u128()?;
        if *signed {
            let spare = 128u32.saturating_sub(value.width()).min(127);
            Some(((bits << spare) as i128) >> spare)
        } else {
            i128::try_from(bits).ok()
        }
    }

    /// An integer's bits, or `None` for any other constant.
    pub fn bits(&self) -> Option<&Vec4> {
        match self {
            Const::Int { value, .. } => Some(value),
            Const::Fill(_)
            | Const::Real(_)
            | Const::Str(_)
            | Const::Time { .. }
            | Const::Type(_)
            | Const::Array(_) => None,
        }
    }

    /// What kind of constant it is, for a diagnostic.
    pub fn kind(&self) -> &'static str {
        match self {
            Const::Int { .. } | Const::Fill(_) => "an integer",
            Const::Real(_) => "a real",
            Const::Str(_) => "a string",
            Const::Time { .. } => "a time",
            Const::Type(_) => "a data type",
            Const::Array(_) => "an unpacked array",
        }
    }
}

/// What a select after a name selects (IEEE 1364-2005 §5.2.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Select {
    /// `a[i]`: one bit.
    Bit(ExprId),
    /// `a[m:l]`: a constant part select.
    Part { left: ExprId, right: ExprId },
    /// `a[i+:w]`: `w` bits counting up from `i`.
    Up { base: ExprId, width: ExprId },
    /// `a[i-:w]`: `w` bits counting down from `i`.
    Down { base: ExprId, width: ExprId },
}

/// One target of an assignment pattern, and the element it takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatternElement {
    /// The index of the element in the first unpacked dimension of the type
    /// the pattern takes apart, within its declared bounds.
    pub index: i64,
    /// What the element is written to.
    pub target: ExprId,
}

/// What a call names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Callee {
    /// A system task or function, by the name after the `$`.
    System(String),
    /// The system task or function `$cast` (IEEE 1800 §6.24.2).
    Cast(CastForm),
    /// A task or a function of the design (IEEE 1364-2005 clause 10; IEEE
    /// 1800 clause 13).
    Function(super::SubroutineId),
}

/// The invocation form determines what a failed dynamic cast does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastForm {
    /// Return zero on failure, whether or not the result is used.
    Function,
    /// Report a run-time error on failure.
    Task,
}

/// What a static cast converts its operand to (IEEE 1800 §6.24.1), as the
/// cast writes it. The operand is converted as an assignment to a value of
/// the resulting type converts it, so it is evaluated at least as wide as
/// that type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastTarget {
    /// A written type, `int'(x)`, `logic'(x)`, `real'(x)`.
    Type(super::TypeId),
    /// A size, `8'(x)`: a vector of that many bits with the signedness of
    /// the operand.
    Size(u32),
    /// `signed'(x)` or `unsigned'(x)`: the bits of the operand, at its
    /// width, with the signedness written.
    Signing { signed: bool },
    /// `const'(x)`: the operand's own value and type.
    Const,
}

/// What an expression does.
#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Const(Const),
    /// A name that resolves to an object of the design. A hierarchical name
    /// can resolve to an object of another instance.
    Ref(ObjectId),
    /// A name of a scope of the design, as a whole argument of a system task
    /// takes one, `$dumpvars(0, top.u)`: an instance, or the scope of a
    /// block, a generate block, a task or a function (IEEE 1364-2005
    /// §17.1.1.2, §12.5; IEEE 1800 §21.7.1.2, §23.6). A scope is no value.
    Scope(super::Found),
    /// A clockvar named through its block, `cb.q` (IEEE 1800 §14.2.2,
    /// §14.16): the value the block samples, in an expression, or the
    /// signal the block drives, on the left of a nonblocking assignment,
    /// `cb.q <= 3;`. The signal is the one the block declares, sampled or
    /// driven with the skews it takes there.
    Clockvar(super::ClockingVar),
    /// A clocking block named as an item of an event control, `@(cb)` and
    /// `@(u.cb)`: the control waits for the clocking event of the block
    /// (IEEE 1800 clause 14). A clocking block is no value.
    ClockingEvent(super::ClockingId),
    Unary {
        op: UnaryOp,
        operand: ExprId,
    },
    Binary {
        op: BinaryOp,
        lhs: ExprId,
        rhs: ExprId,
    },
    /// `cond ? then : otherwise`.
    Conditional {
        cond: ExprId,
        then: ExprId,
        otherwise: ExprId,
    },
    /// `{a, b, ...}`.
    Concat(Box<[ExprId]>),
    /// `{n{a, b, ...}}`.
    Replicate {
        count: ExprId,
        parts: Box<[ExprId]>,
    },
    /// A select of a name: the reference, and what follows it. The base is
    /// also a select, a share of an indexed part select of an instance
    /// array, or an operator expression, a share of an actual of one that
    /// elaboration splits by bit: then the indices count from the least
    /// significant bit of the base's value.
    Select {
        base: ExprId,
        select: Select,
    },
    Call {
        callee: Callee,
        args: Box<[ExprId]>,
    },
    /// An assignment pattern as the whole left-hand side of an assignment,
    /// `'{a, b} = c;` or `T'{a, b} = c;`, or as a target of another one
    /// (IEEE 1800-2017 §10.9, A.8.5). It is no value.
    ///
    /// The right-hand side is evaluated once, whole, as a value of `ty`,
    /// before any target is written: a blocking assignment writes the
    /// elements of that value (§10.4.1), and a nonblocking one keeps the
    /// value it had when the statement ran (§10.4.2). Each target then takes
    /// its element, in the order written. A whole array is assigned by
    /// position, the left bound first (§7.6), so the bounds of the value may
    /// differ from those of `ty`.
    PatternTarget {
        /// The unpacked array type taken apart: the one written before the
        /// pattern, or else that of the value.
        ty: super::TypeId,
        /// One entry for each element of the first dimension of `ty`, from
        /// its left bound to its right.
        elements: Box<[PatternElement]>,
    },
    /// An argument of a system task left out, `$display(a,,b)` and the one
    /// after the comma that ends a list, `$display(a,)` (IEEE 1364-2005
    /// §17.1.1; IEEE 1800 §21.2.1, A.8.2). It has no value, and it holds
    /// its place among the arguments.
    Omitted,
    /// A static cast, `type'(operand)`. It is no lvalue.
    Cast {
        target: CastTarget,
        operand: ExprId,
    },
    /// `min:typ:max`.
    MinTypMax {
        min: ExprId,
        typ: ExprId,
        max: ExprId,
    },
    /// An expression elaboration could not read. It is reported where it
    /// stands, and a design that holds one is not run.
    Unsupported,
}

/// One expression: what it does and where it was written.
#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub loc: Loc,
}

impl Expr {
    /// Every expression this one takes as an operand, in order.
    pub fn operands(&self) -> Vec<ExprId> {
        match &self.kind {
            ExprKind::Const(_)
            | ExprKind::Ref(_)
            | ExprKind::Scope(_)
            | ExprKind::Clockvar(_)
            | ExprKind::ClockingEvent(_)
            | ExprKind::Omitted
            | ExprKind::Unsupported => Vec::new(),
            ExprKind::Unary { operand, .. } | ExprKind::Cast { operand, .. } => vec![*operand],
            ExprKind::Binary { lhs, rhs, .. } => vec![*lhs, *rhs],
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
            } => vec![*cond, *then, *otherwise],
            ExprKind::Concat(parts) => parts.to_vec(),
            ExprKind::PatternTarget { elements, .. } => {
                elements.iter().map(|element| element.target).collect()
            }
            ExprKind::Replicate { count, parts } => {
                let mut operands = vec![*count];
                operands.extend_from_slice(parts);
                operands
            }
            ExprKind::Select { base, select } => {
                let mut operands = vec![*base];
                operands.extend(match select {
                    Select::Bit(index) => vec![*index],
                    Select::Part { left, right } => vec![*left, *right],
                    Select::Up { base, width } | Select::Down { base, width } => {
                        vec![*base, *width]
                    }
                });
                operands
            }
            ExprKind::Call { args, .. } => args.to_vec(),
            ExprKind::MinTypMax { min, typ, max } => vec![*min, *typ, *max],
        }
    }
}
