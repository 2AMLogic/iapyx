//! Constant expressions evaluated at elaboration: the value of a parameter,
//! of a range bound and of a generate condition (IEEE 1364-2005 §12.2.2,
//! §12.4; IEEE 1800 §6.20.2, §27.3, §27.4).
//!
//! A unary and a binary operator (IEEE 1364-2005 §5.1; IEEE 1800-2017 §11.4.2
//! to §11.4.10) is not read here: the scope has the typing layer's evaluator
//! read the whole operator over the elaboration scope
//! ([`Constants::operated`]), with each operand in it, in the width the
//! context gives it (§11.8.2, Table 11-21). That layer gives the operands
//! their widths and signedness, and the operator its value and the state
//! type of its result.
//!
//! What a name means is the typing layer's reading of it, in the scope the
//! expression is written in ([`Constants::name`]): a parameter, a loop
//! index or a type parameter gives its value, and a variable, a function or
//! a name the scope does not know is rejected where it stands. The scope
//! runs a call of a constant function with the arguments read here and the
//! names of the body read where the function was declared (IEEE 1364-2005
//! §10.3.5). A hierarchical name is an error where it stands: no constant
//! expression reads one (IEEE 1800-2017 §6.20.2, §11.2.1). Anything else the
//! tree may hold, a construct of a later stage, is reported where it stands
//! as not elaborated yet, and each gives [`Value::Error`].
//!
//! A concatenation, a replication and the select after them (IEEE 1800-2017
//! §11.4.12, Annex A.8.1) are not read here: the scope reads them through the
//! typing layer's evaluator ([`Constants::concatenated`]), which gives their
//! value and the state type of their expression, so a select after them
//! reads `0` outside the vector when every operand is two-state, where a
//! four-state vector reads `x` (§11.5.1, §6.11.2).
//!
//! The state of the type of an expression, two-state or four-state, is the
//! typing layer's reading of it (§6.11.2, §11.3.4, §5.7): an operator over
//! two-state operands is two-state, and so is a number literal inside it
//! when its value holds no unknown bit. A conditional is read by the typing
//! layer through [`Constants::conditional`], which evaluates only the
//! selected branch when the condition is known (§11.4.11). The state is read
//! for the type a parameter with no written type takes from its value
//! (§6.20.2).
//!
//! A constant system function is read by the typing layer's `Evaluator`
//! through [`Constants::typed_expression`], in the scope of the call:
//! `$bits`, `$clog2`, the array query functions (IEEE 1800-2017 §20.6, §20.7,
//! §20.8), the bit-vector queries and `$countbits` (§20.9), and the
//! mathematical functions and the integer/real conversions (§20.8, §20.4).
//! A scope that supplies no typing evaluator has the call read by the
//! `Evaluator` over a resolver of the scope's own constants
//! ([`ConstantResolver`]). An integral value becomes a real by its known
//! bits, with an `x` or a `z` bit reading 0.
//!
//! A number, string or unbased literal is read by the typing layer's
//! `Evaluator` over the scope the expression is written in (IEEE 1364-2005
//! §2.5, §2.6; IEEE 1800-2017 §5.7, §5.8, §5.9), which the scope answers
//! for through [`Constants::evaluate_literal`]: elaboration reads no literal itself.
//! An unbased literal takes the width of the context it is evaluated in,
//! and is read there, at that width (§5.7.1).
//!
//! The index of a string, `S[i]`, is not read here: the scope has the
//! typing layer's `Evaluator` read it whole ([`Constants::string_index`]),
//! as it has a constant function run, so both layers give one value (IEEE
//! 1800-2017 §6.16, Table 6-9).
//!
//! Every other select of a named constant, a bit, a part, an indexed part
//! select and an element of an unpacked array, is read by the typing
//! layer's evaluator over the elaboration scope ([`Constants::selection`]):
//! the evaluator resolves the name and applies each select of it (IEEE
//! 1364-2005 §5.2; IEEE 1800-2017 §11.5.1).
//!
//! A method of a string value, `len`, `getc`, `tolower`, `toupper`,
//! `compare`, `icompare` and `substr` (IEEE 1800-2017 §6.16.1, §6.16.3 to
//! §6.16.8), written with or without its argument list, is read by the
//! typing layer over the scope ([`Constants::string_method`]), as a call of
//! a constant function is.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use iapyx_syntax::ast::{Arg, AstNode, Expr};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::{Language, SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken, TextRange};
use iapyx_value::{Bit, Sign, Vec4};

use super::param;
use super::value::Value;
use crate::typing::data_type::{ArrayDimension, ArrayType, DataType, Range};
use crate::typing::system::{is_integer_real_conversion, is_size_query, math_arguments, BitQuery};
use crate::typing::{
    Binding, ConstantOperands, Diagnostics, Evaluated, EvaluationContext, Evaluator, Resolver,
    Value as Typed, SELF,
};

/// The constant a name denotes in a scope, with what is read of its
/// declared type.
#[derive(Clone, Debug)]
pub struct Constant {
    pub value: Value,
    /// Whether the type is two-state, which an array says of its element:
    /// a select of it reads `0` where a four-state type reads `x` (IEEE
    /// 1800-2017 §11.5.1).
    pub two_state: bool,
    /// The declared type of the constant as the typing layer reads it, with
    /// the bounds and the shape it declares. The standalone evaluator hands
    /// it to the typing layer as the type of the name's binding, so a
    /// select of the constant and a query of its type read the declaration
    /// (IEEE 1364-2005 §5.2; IEEE 1800-2017 §11.5.1, §20.6, §20.7). `None`
    /// for a scope that reads no declared type: the type is then read from
    /// the value.
    pub ty: Option<DataType>,
}

impl Constant {
    /// A constant of the type the typing layer gives it: a select reads the
    /// packed range the type declares and whether its element is two-state
    /// (IEEE 1800-2017 §11.5.1), and a query of its type its dimensions
    /// (§20.6, §20.7).
    pub(super) fn of_type(ty: &DataType, value: Value) -> Self {
        Self {
            value,
            two_state: two_state(ty),
            ty: Some(ty.clone()),
        }
    }

    /// The type of the constant as the typing layer reads it: the declared
    /// one, and one read from the value where the scope reads none. `None`
    /// for an error or a type parameter, which is no value.
    fn typed(&self) -> Option<DataType> {
        self.ty
            .clone()
            .or_else(|| type_of_value(&self.value, self.two_state))
    }
}

/// The type a value reads as where no declared type is read with it: an
/// integral value a vector of its width and state, an array its bounds
/// around the type of its first element. `None` for an error or a data
/// type, which is no value.
fn type_of_value(value: &Value, two_state: bool) -> Option<DataType> {
    Some(match value {
        Value::Int(bits, sign) => DataType::vector_of(bits.width(), *sign, two_state),
        Value::Real(_) => DataType::real(),
        Value::Str(_) => DataType::String,
        Value::Array {
            left,
            right,
            elements,
        } => DataType::Array(ArrayType {
            element: Box::new(type_of_value(elements.first()?, two_state)?),
            dims: vec![ArrayDimension::Fixed(Range::new(*left, *right))],
        }),
        Value::Error | Value::Type(_) => return None,
    })
}

/// Whether the element of a type is two-state, through the unpacked
/// dimensions of an array: a select of it reads `0` where a four-state type
/// reads `x` (IEEE 1800-2017 §11.5.1).
fn two_state(ty: &DataType) -> bool {
    match ty {
        DataType::Array(array) => two_state(&array.element_type()),
        ty => ty.is_integral() && ty.is_two_state(),
    }
}

/// A construct the scope has the typing layer's evaluator read: a call of a
/// constant function, a string method or a string index. It holds the value
/// and whether the type of the result is two-state when the read gave it.
/// A read that reported something, or whose type the scope does not read,
/// gives `None` there, and counts as four-state where it stands as an operand.
#[derive(Clone, Debug, PartialEq)]
pub struct Called {
    pub value: Value,
    pub two_state: Option<bool>,
    /// The declared return type of a call, with its bounds and dimensions,
    /// when the scope reads it; the standalone evaluator reads the array
    /// queries of the result from it (IEEE 1800-2017 §20.7). `None` reads
    /// the type of the value alone.
    pub ty: Option<DataType>,
}

impl Called {
    fn error() -> Self {
        Self {
            value: Value::Error,
            two_state: None,
            ty: None,
        }
    }
}

/// A conditional expression, `c ? a : b`, as the scope reads it through the
/// typing layer's evaluator.
#[derive(Clone, Debug)]
pub struct Conditional {
    /// The type the typing layer gives the conditional (IEEE 1800-2017
    /// §11.4.11): an integral type of the wider branch, a real, a string or
    /// an aggregate; `DataType::Error` once it is reported.
    pub ty: crate::typing::DataType,
    /// Its value in the context asked for; `None` when only the type was
    /// asked for, and after a report.
    pub value: Option<Value>,
    /// Whether the conditional gives a two-state type to the expression it
    /// stands in (IEEE 1800-2017 §6.11.2, §11.3.4).
    pub operand_two_state: bool,
}

/// What a scope reads of a conditional expression for the evaluator.
#[derive(Clone, Copy, Debug)]
pub enum ConditionalRead {
    /// Its type and its state as an operand. Check referenced function
    /// bodies here if no value pass will follow.
    Type { check_calls: bool },
    /// Its value in a context of `width` bits and the signedness `sign`,
    /// each `None` for the conditional's own.
    Value {
        width: Option<u32>,
        sign: Option<Sign>,
    },
}

impl ConditionalRead {
    pub(super) fn evaluate(self, evaluator: &mut Evaluator<'_>, node: &SyntaxNode) -> Evaluated {
        match self {
            Self::Type { check_calls: true } => {
                evaluator.with_elaboration_constant(|evaluator| evaluator.type_of_untaken(node))
            }
            Self::Type { check_calls: false } => {
                evaluator.with_elaboration_constant(|evaluator| evaluator.eval(node, SELF, false))
            }
            Self::Value { width, sign } => evaluator.with_elaboration_constant(|evaluator| {
                evaluator.eval(
                    node,
                    EvaluationContext {
                        width,
                        sign,
                        ..SELF
                    },
                    true,
                )
            }),
        }
    }
}

/// What a scope reads of a unary or a binary operator for the evaluator.
#[derive(Clone, Copy, Debug)]
pub enum OperatorRead {
    /// Its type and its state as an operand, with no operand evaluated: the
    /// operator stands in a branch a known condition leaves (IEEE 1800-2017
    /// §11.4.11). The bodies of the functions it references are checked here.
    Type,
    /// Its value in a context of `width` bits, `None` for the width of its
    /// own operands (§11.8.2, Table 11-21); the operator keeps its own
    /// signedness (§11.6.3).
    Value { width: Option<u32> },
}

impl OperatorRead {
    pub(super) fn evaluate(self, evaluator: &mut Evaluator<'_>, node: &SyntaxNode) -> Evaluated {
        match self {
            Self::Type => {
                evaluator.with_elaboration_constant(|evaluator| evaluator.type_of_untaken(node))
            }
            Self::Value { width } => evaluator.with_elaboration_constant(|evaluator| {
                // The value pass reaches each operand of the operator.
                evaluator.reaching_each_operand(|evaluator| {
                    evaluator.eval(
                        node,
                        EvaluationContext {
                            width,
                            sign: None,
                            ..SELF
                        },
                        true,
                    )
                })
            }),
        }
    }
}

/// A read through the typing layer's evaluator over a scope that supplies
/// its names and its constant functions through [`Constants`].
#[derive(Clone, Copy, Debug)]
enum TypedRead {
    Conditional(ConditionalRead),
    Operator(OperatorRead),
}

impl TypedRead {
    /// Only the type pass of a conditional reports a written escape.
    fn reports_escapes(self) -> bool {
        matches!(self, Self::Conditional(ConditionalRead::Type { .. }))
    }

    /// A read that runs nothing and may be repeated with values: a scope
    /// with no type hook gives a call's type only by running it.
    fn repeats_with_values(self) -> bool {
        matches!(
            self,
            Self::Conditional(ConditionalRead::Type { check_calls: false })
        )
    }

    fn evaluate(self, evaluator: &mut Evaluator<'_>, node: &SyntaxNode) -> Evaluated {
        match self {
            Self::Conditional(read) => read.evaluate(evaluator, node),
            Self::Operator(read) => read.evaluate(evaluator, node),
        }
    }
}

/// A delegated constant expression's value and the state type of its result.
#[derive(Clone, Debug, PartialEq)]
pub struct TypedExpression {
    pub value: Value,
    pub two_state: bool,
}

/// The result of a concatenation, replication or select (IEEE 1800 §11.4.12).
pub use TypedExpression as Concatenated;

/// What an expression may ask of the scope it is written in.
pub trait Constants {
    /// The constant a name denotes, read by the typing layer's evaluator in
    /// the scope the expression stands in: `path` is the name's path
    /// expression, and the read stops before `before`, a select of the path
    /// or the name a method call writes after its receiver. A name that
    /// names no value gives `None`; the scope reports it, unless the
    /// declaration it names carries its own diagnostic.
    fn name(&mut self, path: &SyntaxNode, before: Option<&SyntaxNode>) -> Option<Constant> {
        let mut names = path.child_nodes(PATH_NAME).take_while(|name| {
            before.is_none_or(|before| name.text_range().start < before.text_range().start)
        });
        let name = names.next()?;
        if names.next().is_some() {
            self.report(
                path,
                "a hierarchical name is not a constant expression".to_owned(),
            );
            return None;
        }
        self.constant(name.first_token_text()?, path)
    }

    /// The constant a simple name denotes. Retained for callers that supply
    /// constants directly, without implementing the typing-layer name reader.
    fn constant(&mut self, _name: &str, _at: &SyntaxNode) -> Option<Constant> {
        None
    }

    /// Reads the conditional expression `node`, `c ? a : b`, through the
    /// typing layer's evaluator (IEEE 1364-2005 §5.1.9; IEEE 1800-2017
    /// §11.4.11) with the names of this scope: the arm a known condition
    /// selects is evaluated and the other is typed, not run. The default
    /// adapts a caller-provided constant scope to the typing resolver.
    fn conditional(&mut self, node: &SyntaxNode, read: ConditionalRead) -> Conditional {
        let (evaluated, reported) = read_typed(self, node, TypedRead::Conditional(read));
        let operand_two_state = evaluated.operand_two_state();
        let ty = evaluated.ty;
        let value = (!reported)
            .then_some(evaluated.value)
            .flatten()
            .map(|value| {
                super::hierarchy::const_fn::value_of(&ty, value).unwrap_or_else(|what| {
                    self.unsupported(node, what);
                    Value::Error
                })
            });
        Conditional {
            ty,
            value,
            operand_two_state,
        }
    }

    /// Reads the unary or the binary operator `node` through the typing
    /// layer's evaluator (IEEE 1364-2005 §5.1; IEEE 1800-2017 §11.4.2 to
    /// §11.4.10) with the names of this scope: each operand of it, and the
    /// width, the signedness, the value and the state type of its result.
    /// The default adapts a caller-provided constant scope to the typing
    /// resolver.
    fn operated(&mut self, node: &SyntaxNode, read: OperatorRead) -> TypedExpression {
        let (evaluated, reported) = read_typed(self, node, TypedRead::Operator(read));
        let ty = evaluated.ty;
        let read_value = match read {
            OperatorRead::Type => Typed::initial(&ty),
            OperatorRead::Value { .. } => evaluated.value,
        };
        let value = (!reported && ty != DataType::Error)
            .then_some(read_value)
            .flatten()
            .map(|value| {
                super::hierarchy::const_fn::value_of(&ty, value).unwrap_or_else(|what| {
                    self.unsupported(node, what);
                    Value::Error
                })
            });
        TypedExpression {
            value: value.unwrap_or(Value::Error),
            two_state: ty.is_integral() && ty.is_two_state(),
        }
    }

    /// The value a parameter or a loop index of this scope denotes, when the
    /// name is one. Reports nothing, so a name that is not one may still be
    /// read another way: as the data type a type parameter names (IEEE 1800
    /// §6.20.3), or as the size of a size cast (§6.24.1).
    fn lookup(&mut self, name: &str) -> Option<Value> {
        let _ = name;
        None
    }

    /// Whether a bare name can be a value expression. A named type parameter
    /// is handled first. A width's constancy is checked at the use site.
    fn has_value_name(&self, name: &str) -> bool;

    /// A number literal's node or a string literal's token, read by the
    /// typing layer's `Evaluator` in this scope, as `Evaluator::evaluate`
    /// reads an expression: in its own type, or converted to `target` as an
    /// assignment converts a value. `None` when the literal cannot be read;
    /// the scope reports it where it stands. A standalone scope uses the
    /// default time scale. For a string, `node` contains the literal token.
    fn evaluate_literal(
        &mut self,
        node: &SyntaxNode,
        string: Option<&SyntaxToken>,
        target: Option<&DataType>,
    ) -> Option<Value> {
        let resolver = crate::typing::MapScope::new();
        let mut diagnostics = Diagnostics::new();
        let scope = RefCell::new(&mut *self);
        let report = |range: TextRange, escape: iapyx_syntax::string::Undefined| {
            let backslash = TextRange::new(range.start + escape.offset.into(), range.end);
            scope
                .borrow_mut()
                .undefined_escape(node, backslash, escape.message());
        };
        let mut evaluator = Evaluator::new(&resolver, &mut diagnostics);
        evaluator.on_undefined_escape = Some(&report);
        let value = super::hierarchy::const_fn::literal_value(&mut evaluator, node, string, target);
        for diagnostic in diagnostics.all() {
            self.report_range(diagnostic.range, diagnostic.message.clone());
        }
        value
    }

    /// Read a constant expression through the typing evaluator in this scope.
    /// Concatenations, replications, their selects, `$bits`, `$clog2`, the
    /// array query functions, the bit-vector queries, math functions and
    /// numeric conversions share this entry point. An untaken operand is
    /// checked without running it. A scope without a typing evaluator
    /// returns `None`.
    fn typed_expression(
        &mut self,
        _node: &SyntaxNode,
        _target: Option<&crate::typing::DataType>,
        _want_value: bool,
    ) -> Option<TypedExpression> {
        None
    }

    /// A call of the function `name` in a constant expression, run on
    /// arguments read in this scope (IEEE 1364-2005 §10.3.5; IEEE 1800
    /// §13.4). `node` is the call. A scope that runs no constant functions
    /// reports the call and gives an error value of no read type.
    fn constant_function(
        &mut self,
        node: &SyntaxNode,
        _call: &iapyx_syntax::ast::Call,
        name: &str,
    ) -> Called {
        self.unsupported(
            node,
            &format!("a call to the function `{name}` in a constant expression"),
        );
        Called::error()
    }

    /// Checks the call in an untaken arm. The value supplies only the
    /// shape of the return type (width, sign and kind).
    fn constant_function_type(
        &mut self,
        node: &SyntaxNode,
        _call: &iapyx_syntax::ast::Call,
        name: &str,
    ) -> Called {
        // The standalone conditional adapter can obtain the type of a
        // reached call from its value. Other type-only reads need a diagnostic.
        let scope = std::ptr::from_ref(self).cast();
        let probing = TYPE_HOOK_MISSING.with(|probe| {
            if probe.get().is_some_and(|(target, _)| target == scope) {
                probe.set(Some((scope, true)));
                true
            } else {
                false
            }
        });
        if !probing {
            self.unsupported(node, &format!("the return type of the function `{name}`"));
        }
        Called::error()
    }

    /// A call of a constant system function the typing layer evaluates
    /// alone: a mathematical function, or `$itor`, `$rtoi`, `$bitstoreal`
    /// and `$realtobits` (IEEE 1364-2005 §17.11, §17.4; IEEE 1800-2017
    /// §20.8, §20.4), read in this scope. `node` is the call, and
    /// `want_value` is false in an untaken arm, where only the type is
    /// read. The default supplies arguments through this scope's ordinary
    /// expression reader. A scope with a typing resolver can evaluate the
    /// whole call directly.
    fn system_function(
        &mut self,
        node: &SyntaxNode,
        call: &iapyx_syntax::ast::Call,
        name: &str,
        want_value: bool,
    ) -> Called
    where
        Self: Sized,
    {
        let Some(callee) = call.callee() else {
            self.report(node, "the call names nothing".into());
            return Called::error();
        };
        let bare = name.strip_prefix('$').unwrap_or(name);
        let mut cx = Preparation {
            scope: self,
            want_value,
        };
        let args = Evaluator::arguments(call);
        let result = Evaluator::number_function(&callee, Some(call), bare, &args, |arg| {
            cx.number_argument(arg)
        });
        let evaluated = match result {
            Ok(evaluated) => evaluated,
            Err(diagnostic) => {
                self.report_range(diagnostic.range, diagnostic.message);
                return Called::error();
            }
        };
        let value = if want_value {
            evaluated.value
        } else {
            Typed::initial(&evaluated.ty)
        };
        let value = match value {
            Some(Typed::Int(bits, sign)) => Value::Int(bits, sign),
            Some(Typed::Real(real)) => Value::Real(real),
            _ => return Called::error(),
        };
        Called {
            two_state: Some(evaluated.ty.is_integral() && evaluated.ty.is_two_state()),
            ty: None,
            value,
        }
    }

    /// The value of an index of a string, `S[i]`, where `node` is the whole
    /// path (IEEE 1800-2017 §6.16, Table 6-9): read by the typing layer's
    /// evaluator over the scope, as a constant function is, so that layer
    /// alone reads the index. `want_value` is clear where no value can be
    /// reached, as in the arm of a conditional that a known condition
    /// leaves: the value is then the initial value of the byte's type. A
    /// scope that reads none reports the index and gives an error value of
    /// no read type.
    fn string_index(&mut self, node: &SyntaxNode, _want_value: bool) -> Called {
        self.unsupported(node, "an index of a string");
        Called::error()
    }

    /// A method of a string value of the scope in a constant expression
    /// (IEEE 1800-2017 §6.16), read by the typing layer over the scope.
    /// `node` is the call, or the path the method ends when its argument
    /// list is omitted, and the value it is called on is a string. No value
    /// is read unless `want_value` is set, as in an arm a conditional does
    /// not take. `None` when the scope reads no method of a string, which
    /// leaves the method where it stands.
    fn string_method(&mut self, node: &SyntaxNode, want_value: bool) -> Option<Called> {
        let _ = (node, want_value);
        None
    }

    /// A concatenation, a replication or the select after one (IEEE 1800-2017
    /// §11.4.12, Annex A.8.1), read by the typing layer's evaluator over
    /// this scope. With a `target`, the type of the parameter the expression
    /// initializes, the value is converted to it as an assignment converts
    /// it (§6.20.2), and one the type cannot take is an error at the
    /// expression. Where the expression stands in a branch a known
    /// condition leaves, `want_value` is clear: the expression is typed and
    /// not evaluated, and gives the initial value of its type (§11.4.11). A
    /// scope that reads no typing layer reports the construct and gives an
    /// error value.
    fn concatenated(
        &mut self,
        node: &SyntaxNode,
        target: Option<&crate::typing::DataType>,
        want_value: bool,
    ) -> Concatenated {
        self.typed_expression(node, target, want_value)
            .unwrap_or_else(|| {
                self.unsupported(node, "a concatenation or a replication");
                Concatenated {
                    value: Value::Error,
                    two_state: false,
                }
            })
    }

    /// A select of a named constant (IEEE 1364-2005 §5.2; IEEE 1800-2017
    /// §11.5.1), `node`, of the name `path` with each select of it, read by
    /// the typing layer's evaluator over this scope: the value, and whether
    /// a two-state type gives it (§6.11.2). An untaken select needs only
    /// the shape of its value. A scope that reads no typing
    /// layer reports the select and gives an error value.
    fn selection(
        &mut self,
        node: &SyntaxNode,
        _path: &SyntaxNode,
        _want_value: bool,
    ) -> (Value, bool) {
        self.unsupported(node, "a select of a constant");
        (Value::Error, false)
    }

    /// Reports an error at `node`.
    fn report(&mut self, node: &SyntaxNode, message: String) {
        self.report_range(node.text_range(), message);
    }

    fn report_range(&mut self, range: TextRange, message: String);

    /// Reports an escape sequence a string literal writes that neither
    /// standard defines (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §5.9.2):
    /// `literal` is the expression that holds it and `backslash` the range
    /// of its `\`.
    fn undefined_escape(&mut self, literal: &SyntaxNode, _backslash: TextRange, message: String) {
        self.report(literal, message);
    }

    fn unsupported_type(&mut self, node: &SyntaxNode, what: &str) {
        self.unsupported(node, what);
    }

    fn unsupported(&mut self, node: &SyntaxNode, what: &str) {
        self.report(
            node,
            format!("not supported yet in a constant expression: {what}"),
        );
    }
}

/// A read of `node` through the typing layer's evaluator over the scope's
/// standalone adapter ([`ConstantResolver`]), as the default of
/// [`Constants::conditional`] and of [`Constants::operated`] reads one. An
/// escape a string literal writes that neither standard defines is reported
/// by the scope when it reads the literal. A call whose return type the scope
/// has no hook to read is reported at the call, unless the read types only
/// and may be repeated with values. Gives the read and whether it reported
/// an error.
fn read_typed<C: Constants + ?Sized>(
    scope: &mut C,
    node: &SyntaxNode,
    read: TypedRead,
) -> (Evaluated, bool) {
    let mut diagnostics = Diagnostics::new();
    // Both arms are typed before the value pass. Report each written
    // escape there once, including when a call requires a second read.
    let escapes = RefCell::new(Escapes::new());
    let report = |range: TextRange, escape: iapyx_syntax::string::Undefined| {
        let start = range.start + escape.offset.into();
        escapes.borrow_mut().insert(start, (range.end, escape));
    };
    let on_escape = read.reports_escapes().then_some(&report as &dyn Fn(_, _));
    let pending;
    let evaluated = {
        let resolver = ConstantResolver::new(&mut *scope, node, OperandMemo::default());
        let mut evaluator = Evaluator::new(&resolver, &mut diagnostics);
        evaluator.on_undefined_escape = on_escape;
        evaluator.constant_operands = Some(&resolver);
        let mut evaluated = read.evaluate(&mut evaluator, node);
        if !resolver.pending.borrow().is_empty() {
            if read.repeats_with_values() {
                // A scope with no type hook gives a call's type only by
                // running it: read again with values, so the call the
                // selected arm reads runs once (the value pass finds its
                // result) and a skipped call is typed, not run.
                resolver.pending.borrow_mut().clear();
                let mut again = Diagnostics::new();
                let mut second = Evaluator::new(&resolver, &mut again);
                second.on_undefined_escape = on_escape;
                second.constant_operands = Some(&resolver);
                evaluated =
                    second.with_elaboration_constant(|second| second.eval(node, SELF, true));
                drop(second);
                diagnostics = again;
            } else {
                evaluated = Evaluated::error();
            }
        }
        pending = resolver.pending.take();
        evaluated
    };
    report_escapes(scope, node, escapes.into_inner());
    report_pending(scope, pending);
    for diagnostic in diagnostics
        .errors()
        .iter()
        .chain(diagnostics.unsupported_constructs())
    {
        scope.report_range(diagnostic.range, diagnostic.message.clone());
    }
    let reported = diagnostics.has_errors();
    (evaluated, reported)
}

/// Value operands inherit the demand of their enclosing expression. A width,
/// range or replication count still needs a value to determine the type.
struct Preparation<'a, C> {
    scope: &'a mut C,
    want_value: bool,
}

impl<'a, C: Constants> Preparation<'a, C> {
    fn value(scope: &'a mut C) -> Self {
        Self {
            scope,
            want_value: true,
        }
    }

    /// Read a self-determined number-function argument through the caller's
    /// scope. A literal supplies packed bytes, while a string parameter keeps
    /// its string type (IEEE 1800-2017 §5.9, §6.16).
    fn number_argument(&mut self, arg: &Arg) -> Result<Evaluated, &'static str> {
        let value = match arg.expr() {
            Some(Expr::Str(token)) => read_literal(self.scope, arg.syntax(), Some(&token)),
            Some(Expr::Node(expr)) => self.operand(expr.syntax()),
            _ => unsupported(
                self.scope,
                arg.syntax(),
                "a number-function argument without an expression",
            ),
        };
        match value {
            Value::Int(bits, sign) => Ok(Evaluated::new(
                DataType::vector(bits.width(), sign),
                Some(Typed::Int(bits, sign)),
            )),
            Value::Real(real) => Ok(Evaluated::new(DataType::real(), Some(Typed::Real(real)))),
            Value::Error => Ok(Evaluated::error()),
            other => Err(kind(&other)),
        }
    }

    /// The value of `node` read on its own.
    fn operand(&mut self, node: &SyntaxNode) -> Value {
        prepare(self, node).0
    }
}

/// Evaluates `node` as a constant expression.
pub fn eval(cx: &mut impl Constants, node: &SyntaxNode) -> Value {
    eval_with_width(cx, node, None)
}

/// A condition may have unknown bits. An invalid operand is an error at
/// the condition, so it cannot be mistaken for an X/Z result.
pub(super) fn eval_condition(
    cx: &mut impl Constants,
    node: &SyntaxNode,
) -> Result<Option<bool>, TextRange> {
    let value = prepare(&mut Preparation::value(cx), node).0;
    match value {
        Value::Type(_) => cx.report(
            node,
            "a type parameter cannot be used as a condition".to_owned(),
        ),
        Value::Array { .. } => cx.report(
            node,
            "an unpacked array cannot be used as a condition".to_owned(),
        ),
        Value::Error => {}
        value => return Ok(value.truth()),
    }
    Err(node.text_range())
}

/// The value of a constant expression in the width of the type written for
/// the parameter it initializes, or of the element of a pattern it gives.
/// An integral value is at least that wide, and an operand the width is
/// context for, an unbased literal, an operator or a conditional, is read
/// in it (IEEE 1800-2017 §5.7.1, §11.8.2). A concatenation is then read in
/// the type of that width, as the typing layer converts an assignment to it
/// (§6.20.2), so a string it cannot take is an error; any other expression
/// is read on its own and widened.
pub(super) fn eval_with_width(
    cx: &mut impl Constants,
    node: &SyntaxNode,
    width: Option<u32>,
) -> Value {
    let inner = unwrapped(node);
    if matches!(inner.kind(), CONCAT | REPLICATION) {
        let target = width.map(|width| crate::typing::DataType::vector(width, Sign::Unsigned));
        return cx.concatenated(&inner, target.as_ref(), true).value;
    }
    let value = prepare_in(&mut Preparation::value(cx), node, width).0;
    in_width(value, width)
}

/// An integral value in at least `width` bits, extended by its own sign
/// (IEEE 1800-2017 §11.6.2); any other value as it is.
fn in_width(value: Value, width: Option<u32>) -> Value {
    match (value, width) {
        (Value::Int(bits, sign), Some(width)) if bits.width() < width => {
            Value::Int(bits.resized(width, sign), sign)
        }
        (value, _) => value,
    }
}

/// The value of a constant expression read on its own, and whether a
/// two-state type gives the expression (IEEE 1800-2017 §6.11.2): what a
/// parameter with no written type reads of its value (IEEE 1364-2005 §3.11;
/// IEEE 1800-2017 §6.20.2).
pub(super) fn eval_with_state(cx: &mut impl Constants, node: &SyntaxNode) -> (Value, bool) {
    prepare(&mut Preparation::value(cx), node)
}

/// The value of a literal, or an error once its scope reports the diagnostic.
fn read_literal(cx: &mut impl Constants, node: &SyntaxNode, string: Option<&SyntaxToken>) -> Value {
    cx.evaluate_literal(node, string, None)
        .unwrap_or(Value::Error)
}

/// The token of the string literal `node` is, alone or in its
/// parentheses; `None` for any other expression.
fn literal_token(node: &SyntaxNode) -> Option<SyntaxToken> {
    match node.kind() {
        PAREN_EXPR => literal_token(&node.children().next()?),
        EXPR => match node
            .children_with_tokens()
            .find(|element| !element.is_trivia() && element.kind() != ATTRIBUTE)
        {
            Some(SyntaxElement::Token(token)) if token.kind() == STRING => Some(token),
            Some(SyntaxElement::Node(inner)) => literal_token(&inner),
            _ => None,
        },
        _ => None,
    }
}

/// The token of the string literal an argument is, alone or in its
/// parentheses; `None` for any other argument, a parameter of the string
/// type among them.
fn string_literal(argument: &Expr) -> Option<SyntaxToken> {
    match argument {
        Expr::Str(token) => Some(token.clone()),
        Expr::Node(kind) => literal_token(kind.syntax()),
        Expr::Token(_) => None,
    }
}

/// A string literal's value, already read once, as the string it writes, for
/// a context whose type is `string` (IEEE 1800-2017 §6.16, §6.24.2). The
/// token is not read again, so an undefined escape is reported once.
fn string_value(cx: &mut impl Constants, node: &SyntaxNode, value: Value) -> Value {
    param::to_string(cx, value, node, "a string literal")
}

/// The node an expression stands for: through the `EXPR` a parser may wrap
/// it in and through its parentheses.
pub(super) fn unwrapped(node: &SyntaxNode) -> SyntaxNode {
    let mut node = node.clone();
    while matches!(node.kind(), EXPR | PAREN_EXPR) {
        let Some(inner) = node.children().find(|child| child.kind() != ATTRIBUTE) else {
            break;
        };
        node = inner;
    }
    node
}

/// Reads `node` on its own: its value, and whether a two-state type gives
/// the expression (IEEE 1800-2017 §6.11.2).
fn prepare(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, bool) {
    prepare_in(cx, node, None)
}

/// Reads `node` in a context of `width` bits where it has one: an unbased
/// literal takes that width (IEEE 1800-2017 §5.7.1), as do the operands of
/// an operator and the arms of a conditional (§11.8.2), each read by the
/// typing layer's evaluator in it. Parentheses and min:typ:max preserve the
/// context of the expression they hold.
fn prepare_in(
    cx: &mut Preparation<'_, impl Constants>,
    node: &SyntaxNode,
    width: Option<u32>,
) -> (Value, bool) {
    match node.kind() {
        EXPR => match node
            .children_with_tokens()
            .find(|element| !element.is_trivia() && element.kind() != ATTRIBUTE)
        {
            Some(SyntaxElement::Node(inner)) => prepare_in(cx, &inner, width),
            // A string literal is an unsigned constant of eight bits a
            // character, of a four-state type (IEEE 1364-2005 §2.6.1; IEEE
            // 1800-2017 §5.9).
            Some(SyntaxElement::Token(token)) if token.kind() == STRING => {
                (read_literal(cx.scope, node, Some(&token)), false)
            }
            Some(_) => (
                unsupported(cx.scope, node, "a lone token in a constant expression"),
                false,
            ),
            None => (Value::Error, false),
        },
        PAREN_EXPR | MIN_TYP_MAX => {
            match node.children().nth(usize::from(node.kind() == MIN_TYP_MAX)) {
                Some(inner) => prepare_in(cx, &inner, width),
                None => (Value::Error, false),
            }
        }
        NUMBER
            if node
                .first_token()
                .is_some_and(|token| token.kind() == UNBASED) =>
        {
            // One bit by itself, and as wide as its context when it has one
            // (IEEE 1800-2017 §5.7.1).
            let target = width.map(|width| DataType::vector(width, Sign::Unsigned));
            (
                cx.scope
                    .evaluate_literal(node, None, target.as_ref())
                    .unwrap_or(Value::Error),
                false,
            )
        }
        NUMBER => (read_literal(cx.scope, node, None), false),
        UNARY_EXPR | BINARY_EXPR => read_operator(cx, node, width),
        CONDITIONAL_EXPR => conditional(cx, node, width),
        _ => eval_leaf(cx, node),
    }
}

/// A leaf of an expression. A name is read here; a concatenation, a
/// replication and the select after them by the typing layer through the
/// scope (IEEE 1800-2017 §11.4.12), with the state of the type that layer
/// gives them.
fn eval_leaf(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, bool) {
    match node.kind() {
        PATH_EXPR => name(cx, node),
        CONCAT | REPLICATION => {
            let Concatenated { value, two_state } =
                cx.scope.concatenated(node, None, cx.want_value);
            (value, two_state)
        }
        _ => unread_leaf(cx, node),
    }
}

/// A leaf the evaluator reads by its value: a call and a cast come with the
/// state of the type they give, and a construct of a later stage or an error
/// is of no two-state type.
fn unread_leaf(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, bool) {
    match node.kind() {
        CALL => call(cx, node),
        INSIDE_EXPR => unread(cx.scope, node, "an `inside` expression"),
        MATCHES_EXPR => unread(cx.scope, node, "a `matches` expression"),
        ASSIGN_PATTERN => unread(cx.scope, node, "an assignment pattern"),
        STREAM_CONCAT => unread(cx.scope, node, "a streaming concatenation"),
        CAST_EXPR => cast(cx, node),
        TYPE_EXPR => unread(cx.scope, node, "a `type(...)` expression"),
        NEW_EXPR => unread(cx.scope, node, "`new`"),
        TAGGED_EXPR => unread(cx.scope, node, "a tagged union expression"),
        POSTFIX_EXPR => unread(cx.scope, node, "an increment or a decrement"),
        DIST_EXPR | SEQUENCE_EXPR | PROPERTY_EXPR | PROPERTY_IF | PROPERTY_CASE | CYCLE_DELAY
        | FIRST_MATCH_EXPR | COND_PREDICATE => {
            unread(cx.scope, node, "an assertion or a constraint expression")
        }
        MACRO_ITEM => unread(cx.scope, node, "a text macro"),
        ERROR => (Value::Error, false),
        _ => unread(cx.scope, node, "this expression"),
    }
}

/// A construct elaboration reports where it stands, of no two-state type.
fn unread(cx: &mut impl Constants, node: &SyntaxNode, what: &str) -> (Value, bool) {
    (unsupported(cx, node, what), false)
}

fn unsupported(cx: &mut impl Constants, node: &SyntaxNode, what: &str) -> Value {
    cx.unsupported(node, what);
    Value::Error
}

/// The methods of a string a constant expression reads through the typing
/// layer (IEEE 1800-2017 §6.16.1, §6.16.3 to §6.16.8).
const STRING_METHODS: [&str; 7] = [
    "len", "getc", "tolower", "toupper", "compare", "icompare", "substr",
];

/// A path with more than one name. No
/// constant expression reads a hierarchical name: a value parameter takes
/// none (IEEE 1800-2017 §6.20.2), the operands of a constant expression are
/// the ones §11.2.1 lists, and elaboration computes parameter values before
/// it resolves hierarchical names (§23.10.4). So a hierarchical name is an
/// error at the name, in the words the typing evaluator gives it too
/// ([`crate::typing::scope::hierarchical_name_error`]). The first name tells
/// a path from a member select (§23.7): a first name that is a value of the
/// scope makes the path a member select of that value or a method call on
/// it. A method of a string among [`STRING_METHODS`], called on a value
/// that is a string, is read by the typing layer over the scope; any other
/// stays where it stands.
fn joined_name(
    cx: &mut Preparation<'_, impl Constants>,
    node: &SyntaxNode,
    names: &[SyntaxNode],
    call: Option<&iapyx_syntax::ast::Call>,
) -> (Value, bool) {
    if let Some(message) =
        crate::typing::scope::hierarchical_name_error(node, |name| !cx.scope.has_value_name(name))
    {
        return (invalid(cx.scope, node, &message), false);
    }
    if let [_, name] = names {
        let method = name
            .first_token_text()
            .map(crate::typing::scope::identifier_key)
            .filter(|method| STRING_METHODS.contains(method));
        // Only a simple receiver and a dot introduce the method. Selects
        // and scope qualification have their own semantics.
        if let Some(method) = method.filter(|_| {
            node.language().is_systemverilog()
                && node
                    .children_with_tokens()
                    .filter(|e| !e.is_trivia())
                    .map(|e| e.kind())
                    .eq([PATH_NAME, DOT, PATH_NAME])
        }) {
            // A method of a string is called on a string (IEEE 1800-2017
            // §6.16).
            match cx
                .scope
                .name(node, Some(name))
                .map(|constant| constant.value)
            {
                Some(Value::Str(_)) => {}
                None | Some(Value::Error) => return (Value::Error, false),
                Some(_) => {
                    return (
                        invalid(cx.scope, node, &format!("`{method}` requires a string")),
                        false,
                    );
                }
            }
            let read = call.map_or(node, |call| call.syntax());
            // An arm a conditional does not take is typed and not run, so
            // the typing layer does not look at its arguments for names
            // or calls that no constant expression may hold (IEEE 1800-2017
            // §11.2.1, §11.4.11). The elaborator reads each as it reads an
            // operand of the arm: its names are checked and a constant
            // function it calls is read for its type, as the call stands.
            if !cx.want_value {
                for expr in call
                    .and_then(|call| call.args())
                    .into_iter()
                    .flat_map(|list| list.args())
                    .filter_map(|argument| argument.expr())
                {
                    // A literal holds no name or call to check.
                    if let Some(operand) = expr.node() {
                        cx.operand(operand);
                    }
                }
            }
            if let Some(Called {
                value, two_state, ..
            }) = cx.scope.string_method(read, cx.want_value)
            {
                return (value, two_state.unwrap_or(false));
            }
        }
    }

    let text: String = node.text().split_whitespace().collect();
    let value = if names
        .first()
        .and_then(SyntaxNode::first_token_text)
        .is_some_and(|name| cx.scope.has_value_name(&super::simple_name(name)))
    {
        let member = if call.is_some() {
            "a method call"
        } else {
            "a member select of a constant"
        };
        unsupported(cx.scope, node, &format!("{member} (`{text}`)"))
    } else {
        unsupported(
            cx.scope,
            node,
            &format!("a name qualified with a scope (`{text}`)"),
        )
    };
    (value, false)
}

/// A name, with the selects after it: a simple identifier in the scope the
/// expression stands in ([`Constants::name`]). A string index reads one
/// character (IEEE 1800 §6.16); every other select is read by the typing
/// layer's evaluator ([`Constants::selection`]). A system name is the
/// typing layer's to reject; a path of several names follows
/// [`joined_name`].
fn name(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, bool) {
    if node
        .first_token()
        .is_some_and(|token| token.kind() == SYSTEM_IDENT)
    {
        // A system task or a system function no constant expression reads.
        cx.scope.name(node, None);
        return (Value::Error, false);
    }
    let names: Vec<SyntaxNode> = node.child_nodes(PATH_NAME).collect();
    if names.len() != 1 {
        return joined_name(cx, node, &names, None);
    }
    let before = node.child_node(SELECT);
    let Some(Constant {
        value, two_state, ..
    }) = cx.scope.name(node, before.as_ref())
    else {
        return (Value::Error, false);
    };
    let mut selects = node.child_nodes(SELECT);
    let Some(select) = selects.next() else {
        return (value, two_state);
    };
    match &value {
        Value::Error => (Value::Error, false),
        // A character of a string is a two-state byte.
        Value::Str(_) if selects.next().is_none() => {
            let Called {
                value, two_state, ..
            } = cx.scope.string_index(node, cx.want_value);
            (value, two_state.unwrap_or(false))
        }
        _ => read_select(cx, &select, node),
    }
}

/// A select of a named constant, read by the typing layer's evaluator
/// over the elaboration scope: the value, with the state of the type it
/// reads. `at` is the select and `path` the name with each select of it.
fn read_select(
    cx: &mut Preparation<'_, impl Constants>,
    at: &SyntaxNode,
    path: &SyntaxNode,
) -> (Value, bool) {
    let (value, two_state) = cx.scope.selection(at, path, cx.want_value);
    if matches!(value, Value::Error) {
        return (Value::Error, false);
    }
    (value, two_state)
}

/// Reports an error of the design at `node`.
fn invalid(cx: &mut impl Constants, node: &SyntaxNode, message: &str) -> Value {
    cx.report(node, message.to_owned());
    Value::Error
}

/// A unary or a binary operator (IEEE 1364-2005 §5.1; IEEE 1800-2017 §11.4.2
/// to §11.4.10), read whole by the typing layer's evaluator over the scope:
/// each operand of it, the width and the signedness of the result, and its
/// value in the width the context gives it (§11.8.2, Table 11-21), as a
/// reduction, a comparison, a logical operator and an implication give one
/// bit. The operator is two-state when a two-state type gives it (§6.11.2,
/// §11.3.4).
fn read_operator(
    cx: &mut Preparation<'_, impl Constants>,
    node: &SyntaxNode,
    width: Option<u32>,
) -> (Value, bool) {
    let read = if cx.want_value {
        OperatorRead::Value { width }
    } else {
        OperatorRead::Type
    };
    let TypedExpression { value, two_state } = cx.scope.operated(node, read);
    (value, two_state)
}

/// `c ? a : b` (IEEE 1364-2005 §5.1.9; IEEE 1800-2017 §11.4.11) is read by
/// the typing layer's evaluator, as a call of a constant function is: the
/// arm a known condition selects is evaluated and the other is typed and
/// not run, so an unknown bit only the evaluation of the other would produce
/// is not seen (§11.4.11). Its integral arms are read in the width the
/// context gives the conditional, with the signedness of both (§11.8.2,
/// Table 11-21); a real, a string or an aggregate is read when the value is
/// asked for.
fn conditional(
    cx: &mut Preparation<'_, impl Constants>,
    node: &SyntaxNode,
    width: Option<u32>,
) -> (Value, bool) {
    let read = if cx.want_value {
        ConditionalRead::Value { width, sign: None }
    } else {
        // An arm a conditional does not take is typed and not run, so the
        // typing layer does not look at the calls it holds (§11.4.11).
        ConditionalRead::Type { check_calls: true }
    };
    let Conditional { ty, value, .. } = cx.scope.conditional(node, read);
    if ty == DataType::Error {
        return (Value::Error, false);
    }
    let value = match value {
        Some(value) => value,
        // The initial value supplies only the shape of an untaken arm.
        // A failed value read must leave the expression unread.
        None if cx.want_value => Value::Error,
        None => crate::typing::Value::initial(&ty)
            .and_then(|value| super::hierarchy::const_fn::value_of(&ty, value).ok())
            .unwrap_or(Value::Error),
    };
    (value, ty.is_integral() && ty.is_two_state())
}

/// A cast (IEEE 1800-2017 §6.24.1), with the state of the type it casts to:
/// two-state for `bit`, `byte`, `shortint`, `int` and `longint` and for a
/// type parameter of a two-state type, four-state for the other integer
/// types. A cast to `signed` or `unsigned` keeps the type its operand would
/// give a concatenation, so a bare number literal is four-state whatever its
/// digits (§5.7).
fn cast(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, bool) {
    let cast = iapyx_syntax::ast::CastExpr::from_syntax(node.clone());
    let mut elements = cast
        .syntax()
        .children_with_tokens()
        .filter(|element| !element.is_trivia());
    let type_text = elements
        .by_ref()
        .take_while(|element| element.kind() != APOSTROPHE)
        .map(|element| match element {
            SyntaxElement::Token(token) => token.text().to_owned(),
            SyntaxElement::Node(inner) => inner.text().to_owned(),
        })
        .collect::<Vec<_>>()
        .join(" ");
    // The operand is the parenthesized expression after the apostrophe,
    // which is not the first one when the size is parenthesized, `(W+1)'(x)`.
    let Some(inner) = elements.find_map(|element| match element {
        SyntaxElement::Node(paren) if paren.kind() == PAREN_EXPR => paren.children().next(),
        _ => None,
    }) else {
        return (Value::Error, false);
    };
    let type_name = type_text.trim();
    // A type parameter's name casts to its type (IEEE 1800 §6.24.1).
    let named = match cx.scope.lookup(type_name) {
        Some(Value::Type(ty)) => Some(ty),
        _ => None,
    };
    // An integer type keyword casts to the type of the element it names; a
    // cast is an IEEE 1800 construct, so the keyword is read with the
    // SystemVerilog keywords. A real or a string keyword casts its own way
    // below.
    let integer = SyntaxKind::from_keyword_in(type_name, Language::SystemVerilog)
        .and_then(crate::elab::element_of)
        .and_then(|element| param::ResolvedType::of_integer(element, None));
    let width = named
        .as_ref()
        .and_then(|ty| ty.width())
        .map(|bits| u32::try_from(bits).unwrap_or(u32::MAX))
        .or_else(|| integer.as_ref().and_then(param::ResolvedType::width));
    // A size cast, `N'(x)`, is neither a named type nor a keyword. Its size
    // is read first: one that is not a positive constant integer is an
    // error at the size, and the operand is not read.
    let size = if named.is_none() && integer.is_none() {
        cast_size(cx.scope, node)
    } else {
        None
    };
    let size = match size {
        Some(size) => match cast_width(cx.scope, &size) {
            Some(width) => Some(width),
            None => return (Value::Error, false),
        },
        None => None,
    };
    // The operand is read in the width of the type it is cast to, where the
    // type has one: a named type, an integer type keyword or the size of a
    // size cast.
    let width = width.or(size);
    let (value, operand_of_type) = prepare_in(cx, &inner, width);
    let value = in_width(value, width);
    if let Some(ty) = named {
        // Convert a literal to the named type just as in a parameter assignment.
        let resolved = param::ResolvedType::cast_type(cx.scope, node, &ty);
        let value = param::convert(cx.scope, value, &resolved, node);
        return (value, resolved.two_state());
    }
    // A size cast has the signedness of its operand and, as the typing
    // layer reads it, a four-state type.
    if let Some(width) = size {
        let value = size_cast(cx.scope, &inner, value, width);
        return (value, false);
    }
    // A signing cast keeps the type of its operand. A string literal stands
    // as the string it writes to a type cast (IEEE 1800 §6.24.2).
    let value = if literal_token(&inner).is_some() {
        string_value(cx.scope, &inner, value)
    } else {
        value
    };
    match (type_name, value, integer) {
        (_, Value::Error, _) => (Value::Error, false),
        ("signed", Value::Int(bits, _), _) => (Value::Int(bits, Sign::Signed), operand_of_type),
        ("unsigned", Value::Int(bits, _), _) => (Value::Int(bits, Sign::Unsigned), operand_of_type),
        // An integer type keyword coerces a number: resized, and rounded
        // when it is real (IEEE 1364-2005 §4.8.2, §5.4.1).
        (_, value @ (Value::Int(_, _) | Value::Real(_)), Some(integer)) => {
            let value = param::convert(cx.scope, value, &integer, node);
            (value, integer.two_state())
        }
        // A cast to `real` reads its operand as a real parameter does: an
        // integral value by its known bits, a real as it is, and a string
        // as the unsigned constant it stands for (IEEE 1364-2005 §2.6.1,
        // §4.8.2; IEEE 1800 §6.24.1). An operand of another kind is an
        // error at the operand.
        ("real", value, _) => (
            real_of(&value).map_or_else(
                || {
                    invalid(
                        cx.scope,
                        &inner,
                        &format!(
                            "the operand of a cast to `real` shall be an integral value, a real or a \
                             string (IEEE 1800 §6.24.1), and this is {}",
                            kind(&value)
                        ),
                    )
                },
                Value::Real,
            ),
            false,
        ),
        ("string", value, _) => (
            param::to_string(cx.scope, value, node, "a string cast"),
            false,
        ),
        _ => (unsupported(cx.scope, node, "this cast"), false),
    }
}

/// The size a cast writes before its apostrophe, `N'(x)` (IEEE 1800
/// §6.24.1): the one expression that stands there when it names a value
/// and not a type.
fn cast_size(cx: &impl Constants, node: &SyntaxNode) -> Option<SyntaxNode> {
    let before: Vec<SyntaxElement> = node
        .children_with_tokens()
        .take_while(|element| element.kind() != APOSTROPHE)
        .filter(|element| !element.is_trivia())
        .collect();
    let [SyntaxElement::Node(size)] = before.as_slice() else {
        return None;
    };
    if !iapyx_syntax::ast::is_expr(size) {
        return None;
    }
    // Leave a name without a value declaration to the type-cast path.
    if param::single_name(size).is_some_and(|name| !cx.has_value_name(&name)) {
        return None;
    }
    Some(size.clone())
}

const CAST_SIZE: &str =
    "the size of a size cast shall be a positive constant integer (IEEE 1800 §6.24.1)";

/// The bits a size cast gives: a positive constant integer, as wide as the
/// widest concatenation the evaluator reads. `None` once an error is
/// reported at the size.
fn cast_width(cx: &mut impl Constants, size: &SyntaxNode) -> Option<u32> {
    let value = eval(cx, size);
    match &value {
        Value::Error => return None,
        Value::Int(bits, sign) if bits.gt(&Vec4::zero(1), *sign) == Bit::One => {}
        _ => {
            invalid(cx, size, CAST_SIZE);
            return None;
        }
    }
    // A wide size fits when its upper bits are all zero or sign extension.
    let width = match &value {
        Value::Int(bits, sign) if bits.width() > 128 => {
            let narrow = bits.resized(128, *sign);
            (narrow.resized(bits.width(), *sign) == *bits)
                .then(|| Value::Int(narrow, *sign).to_i128())
                .flatten()
        }
        _ => value.to_i128(),
    };
    match width.filter(|&width| width <= 1 << 22) {
        Some(width) => Some(width as u32),
        None => {
            unsupported(cx, size, "a size cast wider than 2^22 bits");
            None
        }
    }
}

/// `N'(x)`: the `N` bits of `x`, with the signedness of `x` (IEEE 1800
/// §6.24.1). `x` is read in the width `N` gives it, as the right side of an
/// assignment to `N` bits is read (IEEE 1364-2005 §5.5.2): at least `N` bits
/// wide, and never narrower than its own width. The result takes its low
/// `N` bits. A real is rounded to the nearest integer, away from zero at a
/// half, and is signed (IEEE 1364-2005 §4.8.2). A string literal is its
/// bytes as an unsigned value (IEEE 1364-2005 §2.6.1; IEEE 1800 §5.9).
fn size_cast(cx: &mut impl Constants, inner: &SyntaxNode, operand: Value, width: u32) -> Value {
    match operand {
        Value::Real(real) => Value::Int(Vec4::from_real(width, real, false), Sign::Signed),
        value @ (Value::Str(_) | Value::Type(_) | Value::Array { .. }) => invalid(
            cx,
            inner,
            &format!(
                "the operand of a size cast shall be an integral value (IEEE 1800 §6.24.1), and this is {}",
                kind(&value)
            ),
        ),
        Value::Int(bits, sign) => Value::Int(bits.resized(width, sign), sign),
        Value::Error => Value::Error,
    }
}

/// What a value of a kind a construct cannot read is, for its diagnostic.
fn kind(value: &Value) -> &'static str {
    match value {
        Value::Real(_) => "a real",
        Value::Str(_) => "a string",
        Value::Type(_) => "a type",
        Value::Array { .. } => "an unpacked array",
        Value::Int(..) | Value::Error => "an integer",
    }
}

/// `$signed(x)` and `$unsigned(x)`: the bits of `x`, read at the width of
/// `x` and with that signedness (IEEE 1364-2005 §5.5.2; IEEE 1800-2017
/// §11.7). A string literal is the unsigned constant it stands for (IEEE
/// 1364-2005 §2.6.1).
///
/// The result has the type of `x` with that signedness (IEEE 1800-2017
/// §11.7), so it is two-state when `x` has a two-state type and holds no `x`
/// or `z`.
fn sign_function(
    cx: &mut Preparation<'_, impl Constants>,
    callee: &iapyx_syntax::ast::PathExpr,
    call: &iapyx_syntax::ast::Call,
    name: &str,
) -> (Value, bool) {
    let mut argument_type_is_two_state = false;
    let value = sign_value(cx, callee, call, name, &mut argument_type_is_two_state);
    (value, argument_type_is_two_state)
}

fn sign_value(
    cx: &mut Preparation<'_, impl Constants>,
    callee: &iapyx_syntax::ast::PathExpr,
    call: &iapyx_syntax::ast::Call,
    name: &str,
    argument_type_is_two_state: &mut bool,
) -> Value {
    // A system function is called by a bare identifier and takes no `with`
    // clause.
    let written = callee.syntax();
    if written
        .descendant_tokens()
        .filter(|token| !token.is_trivia())
        .nth(1)
        .is_some()
    {
        return invalid(
            cx.scope,
            written,
            &format!("`{name}` requires a bare system function identifier"),
        );
    }
    if let Some(clause) = call.syntax().child_node(WITH_CLAUSE) {
        return invalid(
            cx.scope,
            &clause,
            &format!("`{name}` does not accept a `with` clause"),
        );
    }
    let sign = if name == "$signed" {
        Sign::Signed
    } else {
        Sign::Unsigned
    };
    let argument = call.args().and_then(|list| {
        let trailing = list.has_trailing_comma();
        let mut arguments = list.args();
        match (arguments.next(), arguments.next(), trailing) {
            (Some(argument), None, false) if !argument.is_empty() => Some(argument),
            _ => None,
        }
    });
    let Some(argument) = argument else {
        return invalid(
            cx.scope,
            call.syntax(),
            &format!("`{name}` takes one argument"),
        );
    };
    if argument.name().is_some() {
        return invalid(
            cx.scope,
            argument.syntax(),
            &format!("`{name}` takes no named argument"),
        );
    }
    let Some(expression) = argument.expr() else {
        return invalid(
            cx.scope,
            argument.syntax(),
            &format!("`{name}` requires an integral argument"),
        );
    };
    let (at, value) = match expression.node() {
        Some(node) => {
            let (value, of_type) = prepare_in(cx, node, None);
            *argument_type_is_two_state = of_type;
            (node.clone(), value)
        }
        None => match string_literal(&expression) {
            Some(token) => (
                call.syntax().clone(),
                read_literal(cx.scope, call.syntax(), Some(&token)),
            ),
            None => {
                return unsupported(
                    cx.scope,
                    call.syntax(),
                    "a lone token in a constant expression",
                )
            }
        },
    };
    // A string literal, bare or in its parentheses, is the unsigned
    // constant it stands for (IEEE 1364-2005 §2.6.1).
    match value {
        Value::Int(bits, _) => Value::Int(bits, sign),
        Value::Error => Value::Error,
        // A string parameter, a real, a type parameter or an unpacked array.
        value => invalid(
            cx.scope,
            &at,
            &format!(
                "`{name}` requires an integral argument, and this is {}",
                kind(&value)
            ),
        ),
    }
}

/// A call, with the state of the type its result has where the evaluator
/// reads it: a system function has the type the typing layer gives it, and
/// a call of a constant function the state of the function's return type
/// when the scope read it. A result that holds an unknown bit counts as
/// four-state, as any operand does.
fn call(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, bool) {
    let call = iapyx_syntax::ast::Call::from_syntax(node.clone());
    let Some(callee) = call.callee() else {
        return (Value::Error, false);
    };
    let Some(name) = callee.name() else {
        return (Value::Error, false);
    };
    if !callee.is_system() {
        let names: Vec<_> = callee.syntax().child_nodes(PATH_NAME).collect();
        if names.len() != 1 {
            return joined_name(cx, callee.syntax(), &names, Some(&call));
        }
        let Called {
            value, two_state, ..
        } = if cx.want_value {
            cx.scope.constant_function(node, &call, name)
        } else {
            read_call_type(cx.scope, node, &call, name)
        };
        return (value.clone(), two_state.unwrap_or(false));
    }
    if matches!(name, "$signed" | "$unsigned") {
        return sign_function(cx, &callee, &call, name);
    }
    // The mathematical functions and the conversions between an integer
    // and a real are read by the typing layer, in the scope of the call.
    let bare = &name[1..];
    if is_numeric_call(bare) {
        if let Some(read) = cx.scope.typed_expression(node, None, cx.want_value) {
            return (read.value, read.two_state);
        }
        let Called {
            value, two_state, ..
        } = cx.scope.system_function(node, &call, name, cx.want_value);
        return (value.clone(), two_state.unwrap_or(false));
    }
    let value = system_call(cx, node, name);
    let two_state = name
        .strip_prefix('$')
        .and_then(crate::typing::system::constant_result_type)
        .is_some_and(|ty| ty.is_two_state());
    (value.clone(), two_state)
}

fn is_numeric_call(name: &str) -> bool {
    math_arguments(name).is_some() || is_integer_real_conversion(name)
}

fn is_query_call(name: &str) -> bool {
    is_size_query(name) || BitQuery::from_name(name).is_some() || name == "countbits"
}

/// The values a standalone scope supplied for one expression, shared by its
/// type and value passes.
#[derive(Default)]
struct OperandValues {
    calls: HashMap<(TextRange, String), Called>,
}

type OperandMemo = Rc<RefCell<OperandValues>>;

thread_local! {
    static TYPE_HOOK_MISSING: Cell<Option<(*const (), bool)>> = const { Cell::new(None) };
}

/// Probe the return type without reporting a missing type hook. Preserve the
/// probe state if a caller reenters the evaluator from its own hook.
fn probe_call_type(
    scope: &mut (impl Constants + ?Sized),
    node: &SyntaxNode,
    call: &iapyx_syntax::ast::Call,
    name: &str,
) -> Option<Called> {
    struct Restore(Option<(*const (), bool)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            TYPE_HOOK_MISSING.with(|missing| missing.set(self.0));
        }
    }
    let target = std::ptr::from_ref(scope).cast();
    let _restore = Restore(TYPE_HOOK_MISSING.with(|probe| probe.replace(Some((target, false)))));
    let called = scope.constant_function_type(node, call, name);
    (!TYPE_HOOK_MISSING.with(|probe| probe.get().is_some_and(|(_, missing)| missing)))
        .then_some(called)
}

/// A type-only read outside the conditional adapter cannot run the function.
fn read_call_type(
    scope: &mut (impl Constants + ?Sized),
    node: &SyntaxNode,
    call: &iapyx_syntax::ast::Call,
    name: &str,
) -> Called {
    probe_call_type(scope, node, call, name).unwrap_or_else(|| {
        scope.unsupported(node, &format!("the return type of the function `{name}`"));
        Called::error()
    })
}

type LiteralReads = HashMap<(TextRange, Option<u32>), Option<Typed>>;

/// Adapt the public constant evaluator's standalone scopes to the typing
/// evaluator. Full elaboration scopes supply `typed_expression` directly.
struct ConstantResolver<'a, C: ?Sized> {
    scope: RefCell<&'a mut C>,
    expression: &'a SyntaxNode,
    memo: OperandMemo,
    /// The type and value passes share a literal's read for each width.
    literals: RefCell<LiteralReads>,
    /// Callback sites already checked while evaluating this expression.
    checked_calls: RefCell<HashSet<TextRange>>,
    /// Calls whose return type the scope has no hook to read, in a read
    /// that runs nothing.
    pending: RefCell<Vec<(SyntaxNode, String)>>,
}

impl<'a, C: ?Sized> ConstantResolver<'a, C> {
    fn new(scope: &'a mut C, expression: &'a SyntaxNode, memo: OperandMemo) -> Self {
        Self {
            scope: RefCell::new(scope),
            expression,
            memo,
            literals: RefCell::default(),
            checked_calls: RefCell::default(),
            pending: RefCell::new(Vec::new()),
        }
    }
}

/// An undefined escape of a string literal, by where it starts: where it
/// ends, and what it is.
type Escapes = std::collections::BTreeMap<
    iapyx_syntax::TextSize,
    (iapyx_syntax::TextSize, iapyx_syntax::string::Undefined),
>;

/// Report each written escape once, at the literal inside `node` that holds it.
fn report_escapes(scope: &mut (impl Constants + ?Sized), node: &SyntaxNode, escapes: Escapes) {
    for (start, (end, escape)) in escapes {
        let mut literal = node.clone();
        while let Some(inner) = literal
            .children()
            .find(|child| child.text_range().contains(start))
        {
            literal = inner;
        }
        scope.undefined_escape(&literal, TextRange::new(start, end), escape.message());
    }
}

/// Report each call whose return type no hook reads.
fn report_pending(scope: &mut (impl Constants + ?Sized), mut pending: Vec<(SyntaxNode, String)>) {
    pending.sort_by_key(|(node, _)| node.text_range().start);
    pending.dedup();
    for (node, name) in pending {
        scope.unsupported(&node, &format!("the return type of the function `{name}`"));
    }
}

impl<C: Constants + ?Sized> ConstantOperands for ConstantResolver<'_, C> {
    fn literal(&self, literal: SyntaxElement, width: Option<u32>) -> Option<Typed> {
        let range = literal.text_range();
        self.literals
            .borrow_mut()
            .entry((range, width))
            .or_insert_with(|| {
                let (node, string) = match literal {
                    SyntaxElement::Node(node) => (node, None),
                    SyntaxElement::Token(token) => {
                        let mut node = self.expression.clone();
                        while let Some(child) = node
                            .children()
                            .find(|child| child.text_range().contains(range.start))
                        {
                            node = child;
                        }
                        (node, Some(token))
                    }
                };
                let target = width.map(|width| DataType::vector(width, Sign::Unsigned));
                let value = self.scope.borrow_mut().evaluate_literal(
                    &node,
                    string.as_ref(),
                    target.as_ref(),
                )?;
                super::hierarchy::const_fn::typed_value(&value)
            })
            .clone()
    }

    fn call(
        &self,
        call: &iapyx_syntax::ast::Call,
        name: &str,
        want: bool,
        selected: bool,
    ) -> Evaluated {
        let mut scope = self.scope.borrow_mut();
        let run = |scope: &mut C| {
            let key = (call.syntax().text_range(), name.to_string());
            let cached = self.memo.borrow().calls.get(&key).cloned();
            match cached {
                Some(called) => called,
                None => {
                    let called = scope.constant_function(call.syntax(), call, name);
                    self.memo.borrow_mut().calls.insert(key, called.clone());
                    called
                }
            }
        };
        let called = if want {
            run(&mut scope)
        } else if let Some(called) = probe_call_type(&mut **scope, call.syntax(), call, name) {
            called
        } else if selected {
            // No hook gives the return type: the reached call runs once,
            // and its value pass finds the result.
            run(&mut scope)
        } else {
            self.pending
                .borrow_mut()
                .push((call.syntax().clone(), name.to_string()));
            return Evaluated::error();
        };
        // A value read is an error once it is; a type read has none.
        if want && called.value == Value::Error {
            return Evaluated::error();
        }
        let Some(ty) = called
            .ty
            .clone()
            .or_else(|| type_of_value(&called.value, called.two_state.unwrap_or(false)))
        else {
            return Evaluated::error();
        };
        let value = if want {
            super::hierarchy::const_fn::typed_value(&called.value)
        } else {
            None
        };
        self.checked_calls
            .borrow_mut()
            .insert(call.syntax().text_range());
        Evaluated::new(ty, value)
    }

    fn typed_expression(&self, node: &SyntaxNode, want: bool) -> Option<Evaluated> {
        match node.kind() {
            CONCAT | REPLICATION => (),
            CALL => {
                let callee = iapyx_syntax::ast::Call::from_syntax(node.clone()).callee()?;
                let bare = callee.name()?.strip_prefix('$')?;
                if !callee.is_system() || !(is_numeric_call(bare) || is_query_call(bare)) {
                    return None;
                }
            }
            _ => return None,
        }
        let read = self.scope.borrow_mut().typed_expression(node, None, want)?;
        let Some(ty) = type_of_value(&read.value, read.two_state) else {
            return Some(Evaluated::error());
        };
        let value = if want {
            super::hierarchy::const_fn::typed_value(&read.value)
        } else {
            None
        };
        Some(Evaluated::new(ty, value))
    }

    fn check_call(&self, call: &iapyx_syntax::ast::Call, name: &str) -> bool {
        if self
            .checked_calls
            .borrow()
            .contains(&call.syntax().text_range())
        {
            return true;
        }
        self.call(call, name, false, false).ty != DataType::Error
    }

    fn pending_calls(&self) -> usize {
        self.pending.borrow().len()
    }

    fn discard_pending_calls(&self, from: usize) {
        self.pending.borrow_mut().truncate(from);
    }
}

impl<C: Constants + ?Sized> Resolver for ConstantResolver<'_, C> {
    fn is_hierarchical_receiver(&self, name: &str) -> bool {
        !self.scope.borrow().has_value_name(name)
    }

    fn function(&self, _path: &[&str]) -> Option<iapyx_syntax::ast::FunctionDecl> {
        None
    }

    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        let [name] = path else { return None };
        let node = self.expression.descendants().find(|node| {
            node.kind() == PATH_EXPR
                && node
                    .child_nodes(PATH_NAME)
                    .next()
                    .is_some_and(|part| part.first_token_text() == Some(*name))
        })?;
        let before = node
            .child_node(SELECT)
            .or_else(|| node.child_nodes(PATH_NAME).nth(1));
        let mut scope = self.scope.borrow_mut();
        if let Some(Value::Type(ty)) = scope.lookup(name) {
            return Some(Binding::Type(super::data_type(&ty)));
        }
        let constant = scope.name(&node, before.as_ref())?;
        if let Value::Type(ty) = &constant.value {
            return Some(Binding::Type(super::data_type(ty)));
        }
        Some(Binding::constant(
            constant.typed()?,
            super::hierarchy::const_fn::typed_value(&constant.value)?,
        ))
    }
}

/// A system function a constant expression reads, read by the typing
/// layer's `Evaluator` over a standalone scope's own constants: the scope
/// supplies no typing evaluator of its own ([`Constants::typed_expression`]).
/// With `want` clear, as in an arm a known condition leaves, the call is
/// typed and gives the initial value of its type (IEEE 1800-2017 §11.4.11).
/// What the read reports is reported by the scope where it stands.
fn read_system_call(scope: &mut impl Constants, node: &SyntaxNode, want: bool) -> Value {
    let mut diagnostics = Diagnostics::new();
    // The evaluator may read an operand more than once; each written escape
    // is reported once, as the literal reader does.
    let escapes = RefCell::new(Escapes::new());
    let report = |range: TextRange, escape: iapyx_syntax::string::Undefined| {
        let start = range.start + escape.offset.into();
        escapes.borrow_mut().insert(start, (range.end, escape));
    };
    let value = {
        let resolver = ConstantResolver::new(scope, node, OperandMemo::default());
        let mut evaluator = Evaluator::new(&resolver, &mut diagnostics);
        evaluator.on_undefined_escape = Some(&report);
        evaluator.constant_operands = Some(&resolver);
        evaluator.call_value_for_type = want;
        let value = if want {
            let value = evaluator.evaluate(node, None);
            value.filter(|_| evaluator.check_constant_expression(node))
        } else {
            crate::typing::Value::initial(&evaluator.type_of_untaken(node).ty)
        };
        let pending = resolver.pending.take();
        drop(evaluator);
        report_pending(&mut **resolver.scope.borrow_mut(), pending);
        value
    };
    report_escapes(scope, node, escapes.into_inner());
    for diagnostic in diagnostics
        .errors()
        .iter()
        .chain(diagnostics.unsupported_constructs())
    {
        scope.report_range(diagnostic.range, diagnostic.message.clone());
    }
    match value {
        Some(crate::typing::Value::Int(bits, sign)) => Value::Int(bits, sign),
        _ => Value::Error,
    }
}

/// A system function in a constant expression that no other reader has
/// read: `$bits`, `$clog2`, the array query functions, a bit-vector query
/// or `$countbits` (IEEE 1800-2017 §20.6 to §20.9), read by the typing
/// layer's evaluator, which checks the call too (Annex A.8.2). Any other is
/// reported where it stands.
fn system_call(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode, name: &str) -> Value {
    let bare = &name[1..];
    if is_query_call(bare) {
        return cx
            .scope
            .typed_expression(node, None, cx.want_value)
            .map(|read| read.value)
            .unwrap_or_else(|| read_system_call(cx.scope, node, cx.want_value));
    }
    unsupported(cx.scope, node, &format!("the system function `{name}`"))
}

/// The real a value reads as where a constant expression makes it one: an
/// integral value by its known bits, as the typing layer converts it, with
/// an `x` or a `z` reading 0 (IEEE 1364-2005 §4.8.2), as Icarus Verilog 13.0
/// and Verilator 5.054 read `8'hx1 + 0.5` as 1.5; a real as it is; and a
/// string by its bytes, the unsigned constant it stands for (IEEE 1364-2005
/// §2.6.1). A real parameter and a cast to `real` use this conversion, and
/// a real generate-case comparison. `None` for a value that is no number.
pub(super) fn real_of(value: &Value) -> Option<f64> {
    match value {
        Value::Int(bits, sign) => Typed::Int(bits.clone(), *sign).as_real(),
        Value::Real(real) => Some(*real),
        Value::Str(bytes) => Some(crate::typing::value::real_of_string(bytes)),
        Value::Type(_) | Value::Array { .. } | Value::Error => None,
    }
}
