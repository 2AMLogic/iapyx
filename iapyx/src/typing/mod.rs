//! The type system, the typing of expressions and the evaluation of constant
//! expressions: the first part of the elaboration stage, and the part the
//! rest of it stands on.
//!
//! What is here, by module:
//!
//! * [`data_type`]: the data types of IEEE 1364-2005 clause 3 and IEEE 1800
//!   clause 6 and 7, with their bit widths and signedness.
//! * [`Evaluator`]: one walk over an expression that gives its type (IEEE
//!   1364-2005 §5.4.1, §5.5.1; IEEE 1800-2017 §11.6) and, when it is
//!   constant, its value. The methods it reads declarations with are in
//!   `declaration`; `const_fn` runs a constant function, `case` compares the
//!   expressions of a `case` and `system` the constant system functions.
//! * [`scope`]: what typing needs from name resolution: a [`Resolver`] the
//!   scope tree of a design answers and a [`MapScope`] a flat table answers.
//!
//! Names are resolved by a [`Resolver`], never here: the scope tree, the
//! hierarchy and the packages are name resolution's work, and they answer
//! through it. What iapyx does not read yet is reported as unsupported, with
//! its source range, and listed in `docs/typing-coverage.md`. The design is
//! in `docs/typing.md`.
//!
//! ```
//! use iapyx_syntax::{parse, SyntaxKind};
//! use iapyx::typing::{DataType, Diagnostics, Evaluator, MapScope, Value};
//! use iapyx_value::Sign;
//!
//! // The expression `8'hFF + 8'd1`, read from a module.
//! let tree = parse("module m; wire [8:0] w = 8'hFF + 8'd1; endmodule");
//! let expression = tree
//!     .syntax()
//!     .descendants()
//!     .find(|node| node.kind() == SyntaxKind::BINARY_EXPR)
//!     .unwrap();
//! let scope = MapScope::new();
//! let mut diagnostics = Diagnostics::new();
//! let mut evaluator = Evaluator::new(&scope, &mut diagnostics);
//! // Eight bits by itself: the wider operand is eight bits (Table 5-22).
//! assert_eq!(
//!     evaluator.type_of(&expression),
//!     DataType::vector(8, Sign::Unsigned)
//! );
//! // Evaluated in the nine bits of its target, and taken as nine bits.
//! let wide = DataType::vector(9, Sign::Unsigned);
//! assert_eq!(
//!     evaluator.evaluate(&expression, Some(&wide)),
//!     Some(Value::int(256, 9, Sign::Unsigned))
//! );
//! ```

mod case;
pub(crate) use case::{CaseComparison, DontCares};
pub(crate) mod const_fn;
mod constructs;
pub(crate) use constructs::{WrittenCast, UNREAD_AGGREGATE_CAST};
pub mod data_type;
mod declaration;
pub(crate) use declaration::{enum_member_names, signing_only, writes_type};
pub mod diagnostics;
mod evaluator;
mod expr;
pub(crate) mod literal;
pub(crate) mod methods;
mod operators;
pub(crate) use operators::{
    is_unsized_literal, replication_count_error, zero_count_select, EMPTY_BRACES,
    NO_POSITIVE_OPERAND,
};
pub(crate) mod pattern_target;
pub(crate) mod reductions;
pub mod scope;
pub(crate) mod system;
mod time;
pub mod value;

pub use data_type::{
    ArrayDimension, ArrayType, DataType, ElementType, EnumName, EnumType, Member, PackedArrayType,
    Range, RealType, StructType, VectorType,
};
pub(crate) use declaration::TYPE_OPERATOR_RANGE;
pub use diagnostics::Diagnostics;
pub(crate) use evaluator::{Context as EvaluationContext, LookupSite, OperandUse, SELF};
pub use evaluator::{Evaluator, Options};
pub(crate) use expr::{
    index_number, indexed_width_error, operands, packed_select_type, reversed_part_select, Index,
};
pub use iapyx_value::Sign;
pub(crate) use operators::compound_step;
pub use scope::{Binding, IteratorElement, IteratorIndex, MapScope, Resolver};
pub use value::Value;
