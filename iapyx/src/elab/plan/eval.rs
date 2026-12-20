//! Constant expressions evaluated at elaboration: the value of a parameter,
//! of a range bound and of a generate condition (IEEE 1364-2005 §12.2.2,
//! §12.4; IEEE 1800 §6.20.2, §27.3, §27.4).
//!
//! Context-determined integral operands use the enclosing expression's width
//! and signedness (IEEE 1800 §11.8.2). Self-determined operands, including
//! concatenation elements and shift counts, keep their own type.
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
//! An operator over two-state operands is two-state, and so is a number
//! literal inside it when its value holds no unknown bit (§5.7). An unknown
//! bit produced by an evaluation makes the expression four-state; a
//! conditional is read by the typing layer through [`Constants::conditional`],
//! which evaluates only the selected branch when the condition is known
//! (§11.4.11). The state of the
//! type of an expression is read for the type a parameter with no written
//! type takes from its value (§6.20.2).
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
//! and is read there again, at that width (§5.7.1).
//!
//! The index of a string, `S[i]`, is not read here: the scope has the
//! typing layer's `Evaluator` read it whole ([`Constants::string_index`]),
//! as it has a constant function run, so both layers give one value (IEEE
//! 1800-2017 §6.16, Table 6-9).
//!
//! A cast (IEEE 1800-2017 §6.24) and `$signed` and `$unsigned` (IEEE
//! 1364-2005 §5.5.2; IEEE 1800-2017 §11.7) are read by the typing layer's
//! `Evaluator` over the scope, as a constant function is: [`Constants`]
//! answers [`Constants::cast_expression`] with the value and the state of
//! the type, so a parameter and a constant function give a cast one value.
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

use iapyx_syntax::ast::{self, Arg, AstNode, BinaryExpr, Expr, UnaryExpr};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken, TextRange};
use iapyx_value::{width, width::expression_sign, Bit, Sign, Vec4};

use super::value::Value;
use crate::typing::data_type::{ArrayDimension, ArrayType, DataType, Range};
use crate::typing::system::{is_integer_real_conversion, is_size_query, math_arguments, BitQuery};
use crate::typing::{
    Binding, ConstantOperands, Diagnostics, Evaluated, EvaluationContext, Evaluator,
    PreparedOperand, Resolver, StandaloneOperands, Value as Typed, SELF,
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

/// A delegated constant expression's value and the state type of its result.
#[derive(Clone, Debug, PartialEq)]
pub struct TypedExpression {
    pub value: Value,
    pub two_state: bool,
}

impl From<Concatenated> for Called {
    /// A delegated expression that supplied only a value and state has
    /// no declared dimensions. A refused value has no read type.
    fn from(Concatenated { value, two_state }: Concatenated) -> Self {
        Self {
            two_state: (!matches!(value, Value::Error)).then_some(two_state),
            value,
            ty: None,
        }
    }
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
        let mut diagnostics = Diagnostics::new();
        // Both arms are typed before the value pass. Report each written
        // escape there once, including when a call requires a second read.
        let escapes = RefCell::new(std::collections::BTreeMap::new());
        let report = |range: TextRange, escape: iapyx_syntax::string::Undefined| {
            let start = range.start + escape.offset.into();
            escapes.borrow_mut().insert(start, (range.end, escape));
        };
        let on_escape =
            matches!(read, ConditionalRead::Type { .. }).then_some(&report as &dyn Fn(_, _));
        let pending;
        let evaluated = {
            let calls = conditional_memo(self, node);
            let resolver = ConstantResolver::with_calls(&mut *self, node, calls);
            let mut evaluator = Evaluator::new(&resolver, &mut diagnostics);
            evaluator.on_undefined_escape = on_escape;
            evaluator.constant_operands = Some(&resolver);
            let mut evaluated = read.evaluate(&mut evaluator, node);
            if !resolver.pending.borrow().is_empty() {
                if matches!(read, ConditionalRead::Type { check_calls: false }) {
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
        report_escapes(self, node, escapes.into_inner());
        report_pending(self, pending);
        for diagnostic in diagnostics
            .errors()
            .iter()
            .chain(diagnostics.unsupported_constructs())
        {
            self.report_range(diagnostic.range, diagnostic.message.clone());
        }
        let operand_two_state = evaluated.operand_two_state();
        let value = if diagnostics.has_errors() {
            None
        } else {
            evaluated.value.map(|value| {
                super::hierarchy::const_fn::value_of(&evaluated.ty, value).unwrap_or_else(|what| {
                    self.unsupported(node, what);
                    Value::Error
                })
            })
        };
        Conditional {
            ty: evaluated.ty,
            value,
            operand_two_state,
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

    /// Read a delegated expression with the state it contributes to an
    /// enclosing operator as well as the state of its self-determined type.
    /// Standalone scopes implementing the original hook supply both with the
    /// same state unless they have a more precise reading.
    fn typed_expression_with_state(
        &mut self,
        node: &SyntaxNode,
        target: Option<&DataType>,
        want_value: bool,
    ) -> Option<(TypedExpression, bool)> {
        self.typed_expression(node, target, want_value).map(|read| {
            let operand_two_state = read.two_state;
            (read, operand_two_state)
        })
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
    /// leaves: the value is then the initial value of the byte's type.
    fn string_index(&mut self, node: &SyntaxNode, want_value: bool) -> Called {
        ConstantResolver::new(self, node)
            .read(None, want_value, None)
            .0
            .into()
    }

    /// A method of a string value of the scope in a constant expression
    /// (IEEE 1800-2017 §6.16), read by the typing layer over the scope.
    /// `node` is the call, or the path the method ends when its argument
    /// list is omitted, and the value it is called on is a string. No value
    /// is read unless `want_value` is set, as in an arm a conditional does
    /// not take. `None` when the scope reads no method of a string, which
    /// leaves the method where it stands.
    fn string_method(&mut self, node: &SyntaxNode, want_value: bool) -> Option<Called> {
        Some(
            ConstantResolver::new(self, node)
                .read(None, want_value, None)
                .0
                .into(),
        )
    }

    /// A concatenation, a replication or the select after one (IEEE 1800-2017
    /// §11.4.12, Annex A.8.1), read by the typing layer's evaluator over
    /// this scope. With a `target`, the type of the parameter the expression
    /// initializes, the value is converted to it as an assignment converts
    /// it (§6.20.2), and one the type cannot take is an error at the
    /// expression. Where the expression stands in a branch a known
    /// condition leaves, `want_value` is clear: the expression is typed and
    /// not evaluated, and gives the initial value of its type (§11.4.11).
    /// The default reads through the typing evaluator with the scope's bindings.
    fn concatenated(
        &mut self,
        node: &SyntaxNode,
        target: Option<&crate::typing::DataType>,
        want_value: bool,
    ) -> Concatenated {
        self.typed_expression(node, target, want_value)
            .unwrap_or_else(|| {
                ConstantResolver::new(self, node)
                    .read(target, want_value, None)
                    .0
            })
    }

    /// A cast (IEEE 1800-2017 §6.24) and `$signed` and `$unsigned` (IEEE
    /// 1364-2005 §5.5.2; IEEE 1800-2017 §11.7), read by the typing layer's
    /// evaluator over this scope. `node` is the whole expression. Where it
    /// stands in a branch a known condition leaves, `want_value` is clear:
    /// the expression is typed and not evaluated, and gives the initial
    /// value of its type (§11.4.11). Standalone scopes provide their
    /// bindings and prepare operands that use their callbacks. The second
    /// result is the state the cast contributes to an enclosing operator.
    fn cast_expression(&mut self, node: &SyntaxNode, want_value: bool) -> (TypedExpression, bool)
    where
        Self: Sized,
    {
        self.typed_expression_with_state(node, None, want_value)
            .unwrap_or_else(|| read_standalone_expression(self, node, want_value))
    }

    /// A select of a named constant (IEEE 1364-2005 §5.2; IEEE 1800-2017
    /// §11.5.1), `node`, of the name `path` with each select of it, read by
    /// the typing layer's evaluator over this scope: the value, and whether
    /// a two-state type gives it (§6.11.2). An untaken select needs only
    /// the shape of its value. The default resolves the path through the
    /// typing evaluator with the scope's bindings.
    fn selection(
        &mut self,
        _node: &SyntaxNode,
        path: &SyntaxNode,
        want_value: bool,
    ) -> (Value, bool) {
        let (read, _) = ConstantResolver::new(self, path).read(None, want_value, None);
        (read.value, read.two_state)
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

    /// The value of `node` read on its own, in a context of `width` bits
    /// where it is given one: an unbased literal takes that width (IEEE
    /// 1800-2017 §5.7.1).
    fn operand_in(&mut self, node: &SyntaxNode, width: Option<u32>) -> Value {
        let (prepared, _) = prepare(self, node);
        prepared.evaluate(width, self.scope)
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

    fn operand(&mut self, node: &SyntaxNode) -> Value {
        self.operand_in(node, None)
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
    eval_condition_typed(&mut Preparation::value(cx), node).map(|(truth, _)| truth)
}

/// [`eval_condition`], with the state of the condition's expression.
fn eval_condition_typed(
    cx: &mut Preparation<'_, impl Constants>,
    node: &SyntaxNode,
) -> Result<(Option<bool>, State), TextRange> {
    let prepared = prepare(cx, node);
    let (value, state) = eval_typed(cx.scope, prepared);
    match value {
        Value::Type(_) => cx.scope.report(
            node,
            "a type parameter cannot be used as a condition".to_owned(),
        ),
        Value::Array { .. } => cx.scope.report(
            node,
            "an unpacked array cannot be used as a condition".to_owned(),
        ),
        Value::Error => {}
        value => return Ok((value.truth(), state)),
    }
    Err(node.text_range())
}

/// The value of a constant expression in the width of the type written for
/// the parameter it initializes, or of the element of a pattern it gives. A
/// concatenation is then read in the type of that width, as the typing
/// layer converts an assignment to it (IEEE 1800-2017 §6.20.2), so a string
/// it cannot take is an error; any other expression is read on its own and
/// resized.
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
    prepare(&mut Preparation::value(cx), node)
        .0
        .evaluate(width, cx)
}

/// The value of a constant expression, with the state of its expression
/// once it is evaluated: an unknown bit the evaluation produces, even one a
/// later operator masks, is seen in `known`.
fn eval_typed(cx: &mut impl Constants, (prepared, state): (Prepared, State)) -> (Value, State) {
    let mut known = state.known;
    let value = prepared.evaluate_with_state(None, &mut known, cx);
    (value, State { known, ..state })
}

/// The value of a constant expression read on its own, with the state of
/// its expression: what a parameter with no written type reads of its
/// value (IEEE 1364-2005 §3.11; IEEE 1800-2017 §6.20.2).
pub(super) fn eval_with_state(cx: &mut impl Constants, node: &SyntaxNode) -> (Value, State) {
    let prepared = prepare(&mut Preparation::value(cx), node);
    eval_typed(cx, prepared)
}

/// The value of a literal, or an error once its scope reports the diagnostic.
fn read_literal(cx: &mut impl Constants, node: &SyntaxNode, string: Option<&SyntaxToken>) -> Value {
    cx.evaluate_literal(node, string, None)
        .unwrap_or(Value::Error)
}

/// Whether an integral value holds no `x` or `z`.
fn known(value: &Value) -> bool {
    matches!(value, Value::Int(bits, _) if bits.is_two_state())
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

/// What is read of the state type of an expression, as the typing layer
/// reads it (IEEE 1800-2017 §6.11.2, §11.3.4, §5.7). An expression is
/// two-state where it stands as an operand of an operator when `operand`
/// and `known` both hold, and the type of it is two-state when `of_type`
/// and `known` both hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct State {
    /// A two-state type gives the expression's type: a name, a select of a
    /// constant, a concatenation, a cast to a data type or a call has the
    /// type it declares, an operator over operands of two-state types has a
    /// two-state type, and a number literal is of a four-state type
    /// whatever its digits (§5.7).
    of_type: bool,
    /// The expression gives a two-state type to the operator it stands in:
    /// as `of_type`, and a number literal inside an operator also when its
    /// value holds no unknown bit, where one read as an operand of a
    /// concatenation is four-state.
    operand: bool,
    /// Evaluation has produced no unknown bit in the expression, even one
    /// a later operator masks. The branch of a conditional that a known
    /// condition leaves is not evaluated (§11.4.11) and produces none.
    known: bool,
}

impl State {
    /// Nothing two-state is read of the expression: an error, a construct
    /// elaboration does not read, a real or a string.
    const FOUR_STATE: Self = Self {
        of_type: false,
        operand: false,
        known: false,
    };

    /// The state of a name, of a select of one, of a concatenation, of a
    /// cast to a data type or of a call: the state of its type, with the
    /// unknown bits of its value seen.
    fn of_type(two_state: bool, value: &Value) -> Self {
        Self {
            of_type: two_state,
            operand: two_state,
            known: known(value),
        }
    }

    /// The state of a number literal, whose type is four-state whatever its
    /// digits (§5.7): inside an operator it is two-state when its value
    /// holds no unknown bit, and read as an operand of a concatenation never.
    fn literal(known: bool, concat_operand: bool) -> Self {
        Self {
            of_type: false,
            operand: !concat_operand && known,
            known,
        }
    }

    /// The state of an expression whose type has a two-state element when
    /// each operand is two-state as an operand, whether or not a number
    /// literal is among the operands' own operands: a flag, a comparison, a
    /// logical operator or a reduction.
    fn of_operands(self) -> Self {
        Self {
            of_type: self.operand,
            ..self
        }
    }

    /// The state of an expression over two operands, each of its three
    /// readings held by both operands.
    fn both(self, other: Self) -> Self {
        Self {
            of_type: self.of_type && other.of_type,
            operand: self.operand && other.operand,
            known: self.known && other.known,
        }
    }

    /// Whether a two-state type gives the expression's type.
    pub(super) fn of_two_state_type(self) -> bool {
        self.of_type
    }
}

/// The operands of an integral expression are prepared once so the result type
/// can flow back down through them before any width-dependent operation runs.
enum Prepared {
    Value(Value),
    Integral(Integral),
}

struct Integral {
    width: u32,
    sign: Sign,
    kind: IntegralKind,
}

enum IntegralKind {
    Bits(Vec4),
    /// An unbased literal, read at the width it is evaluated in (IEEE
    /// 1800-2017 §5.7.1).
    Unbased(SyntaxNode),
    Unary(SyntaxKind, Box<Integral>),
    Binary(SyntaxKind, Box<(Integral, Integral)>),
    ShiftOrPower(SyntaxKind, Box<Integral>, Box<Integral>),
    /// A conditional expression, which the scope reads through the typing
    /// layer's evaluator when the expression is evaluated.
    Conditional(SyntaxNode, OperandMemo),
}

impl Prepared {
    fn evaluate(self, width: Option<u32>, cx: &mut impl Constants) -> Value {
        self.evaluate_with_state(width, &mut false, cx)
    }

    fn evaluate_with_state(
        self,
        width: Option<u32>,
        two_state: &mut bool,
        cx: &mut impl Constants,
    ) -> Value {
        match self.into_integral() {
            Ok(value) => {
                let width = value.width.max(width.unwrap_or(0));
                let sign = value.sign;
                match value.bits(width, sign, two_state, cx) {
                    Some(bits) => Value::Int(bits, sign),
                    None => {
                        *two_state = false;
                        Value::Error
                    }
                }
            }
            Err(value) => {
                *two_state = false;
                value
            }
        }
    }

    fn into_integral(self) -> Result<Integral, Value> {
        let (bits, sign) = match self {
            Self::Integral(integral) => return Ok(integral),
            Self::Value(Value::Int(bits, sign)) => (bits, sign),
            Self::Value(other) => return Err(other),
        };
        Ok(Integral {
            width: bits.width(),
            sign,
            kind: IntegralKind::Bits(bits),
        })
    }
}

impl Integral {
    /// Track unknowns at the width each subexpression is evaluated at,
    /// including those masked before the final result. `None` when a
    /// conditional under it failed and was reported: no operator over a
    /// failed read gives a value, as no four-state data stands for one.
    fn bits(
        self,
        width: u32,
        sign: Sign,
        two_state: &mut bool,
        cx: &mut impl Constants,
    ) -> Option<Vec4> {
        let bits = match self.kind {
            IntegralKind::Bits(bits) => bits.resized(width, sign),
            IntegralKind::Unbased(node) => {
                match cx.evaluate_literal(
                    &node,
                    None,
                    Some(&DataType::vector(width, Sign::Unsigned)),
                ) {
                    Some(Value::Int(bits, _)) => bits,
                    // The literal was read where it was prepared, so only a
                    // width typing refuses stands here.
                    _ => Vec4::unknown(width),
                }
            }
            IntegralKind::Unary(op, operand) => {
                let bits = operand.bits(width, sign, two_state, cx)?;
                match op {
                    PLUS => bits,
                    DASH => bits.neg(width, sign),
                    TILDE => bits.not(width, sign),
                    _ => unreachable!("context-determined unary operator"),
                }
            }
            IntegralKind::Binary(op, operands) => {
                let (lhs, rhs) = *operands;
                integral_binary(
                    op,
                    &lhs.bits(width, sign, two_state, cx)?,
                    &rhs.bits(width, sign, two_state, cx)?,
                    width,
                    sign,
                    sign,
                )
                .expect("context-determined integral binary operator")
                .0
            }
            IntegralKind::ShiftOrPower(op, lhs, rhs) => {
                let rhs_sign = rhs.sign;
                let rhs_width = rhs.width;
                integral_binary(
                    op,
                    &lhs.bits(width, sign, two_state, cx)?,
                    &rhs.bits(rhs_width, rhs_sign, two_state, cx)?,
                    width,
                    sign,
                    rhs_sign,
                )
                .expect("shift or power")
                .0
            }
            // The arms are read in the width and the signedness of the
            // expression the conditional stands in, its context-determined
            // operands (IEEE 1800-2017 §11.8.2, Table 11-21), and only the
            // arm a known condition selects is evaluated (§11.4.11).
            IntegralKind::Conditional(node, memo) => {
                let Conditional {
                    value: Some(Value::Int(bits, _)),
                    operand_two_state,
                    ..
                } = read_conditional(
                    cx,
                    &node,
                    ConditionalRead::Value {
                        width: Some(width),
                        sign: Some(sign),
                    },
                    &memo,
                )
                else {
                    *two_state = false;
                    return None;
                };
                // An unknown bit produced under the arms stays seen under
                // the expression even when an operator in them masks it.
                *two_state = *two_state && operand_two_state;
                bits
            }
        };
        *two_state = *two_state && bits.is_two_state();
        Some(bits)
    }
}

/// Prepares the operands of `node`, with the state of its expression.
fn prepare(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Prepared, State) {
    prepare_expr(cx, node, false)
}

/// Parentheses and min:typ:max preserve the context of the selected
/// expression. Operators prepare their own operands in expression context.
/// `concat_operand` reads a number literal as an operand of a
/// concatenation, of a four-state type (§5.7, §11.4.12): a signing cast
/// reads the state its operand would give one.
fn prepare_expr(
    cx: &mut Preparation<'_, impl Constants>,
    node: &SyntaxNode,
    concat_operand: bool,
) -> (Prepared, State) {
    let (value, state) = match node.kind() {
        EXPR => match node
            .children_with_tokens()
            .find(|element| !element.is_trivia() && element.kind() != ATTRIBUTE)
        {
            Some(SyntaxElement::Node(inner)) => return prepare_expr(cx, &inner, concat_operand),
            // A string literal is an unsigned constant of eight bits a
            // character, a four-state operand (§2.6.1; §5.9).
            Some(SyntaxElement::Token(token)) if token.kind() == STRING => {
                return (
                    Prepared::Value(read_literal(cx.scope, node, Some(&token))),
                    State::FOUR_STATE,
                );
            }
            Some(_) => (
                unsupported(cx.scope, node, "a lone token in a constant expression"),
                State::FOUR_STATE,
            ),
            None => (Value::Error, State::FOUR_STATE),
        },
        PAREN_EXPR | MIN_TYP_MAX => {
            match node.children().nth(usize::from(node.kind() == MIN_TYP_MAX)) {
                Some(inner) => return prepare_expr(cx, &inner, concat_operand),
                None => (Value::Error, State::FOUR_STATE),
            }
        }
        NUMBER
            if node
                .first_token()
                .is_some_and(|token| token.kind() == UNBASED) =>
        {
            // One bit by itself, and as wide as its context when it has
            // one (IEEE 1800-2017 §5.7.1): read here for the state of its
            // value, and at the width of its context where it is evaluated.
            let read = read_literal(cx.scope, node, None);
            if matches!(read, Value::Error) {
                return (Prepared::Value(Value::Error), State::FOUR_STATE);
            }
            return (
                Prepared::Integral(Integral {
                    width: 1,
                    sign: Sign::Unsigned,
                    kind: IntegralKind::Unbased(node.clone()),
                }),
                State::literal(known(&read), concat_operand),
            );
        }
        NUMBER => {
            let value = read_literal(cx.scope, node, None);
            let known = known(&value);
            (value, State::literal(known, concat_operand))
        }
        UNARY_EXPR => return unary(cx, node),
        BINARY_EXPR => return binary_expr(cx, node),
        CONDITIONAL_EXPR => return conditional(cx, node),
        _ => eval_leaf(cx, node),
    };
    (Prepared::Value(value), state)
}

/// A leaf of an expression. A name is read here; a concatenation, a
/// replication and the select after them by the typing layer through the
/// scope (IEEE 1800-2017 §11.4.12), with the state of the type that layer
/// gives them.
fn eval_leaf(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, State) {
    match node.kind() {
        PATH_EXPR => name(cx, node),
        CONCAT | REPLICATION => {
            let Concatenated { value, two_state } =
                cx.scope.concatenated(node, None, cx.want_value);
            let state = State::of_type(two_state, &value);
            (value, state)
        }
        _ => unread_leaf(cx, node),
    }
}

/// A leaf the evaluator reads by its value: a call and a cast come with the
/// state of the type they give, and a construct of a later stage or an error
/// counts as four-state.
fn unread_leaf(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, State) {
    match node.kind() {
        CALL => call(cx, node),
        INSIDE_EXPR => unread(cx.scope, node, "an `inside` expression"),
        MATCHES_EXPR => unread(cx.scope, node, "a `matches` expression"),
        ASSIGN_PATTERN => unread(cx.scope, node, "an assignment pattern"),
        STREAM_CONCAT => unread(cx.scope, node, "a streaming concatenation"),
        CAST_EXPR => typed(cx, node),
        TYPE_EXPR => unread(cx.scope, node, "a `type(...)` expression"),
        NEW_EXPR => unread(cx.scope, node, "`new`"),
        TAGGED_EXPR => unread(cx.scope, node, "a tagged union expression"),
        POSTFIX_EXPR => unread(cx.scope, node, "an increment or a decrement"),
        DIST_EXPR | SEQUENCE_EXPR | PROPERTY_EXPR | PROPERTY_IF | PROPERTY_CASE | CYCLE_DELAY
        | FIRST_MATCH_EXPR | COND_PREDICATE => {
            unread(cx.scope, node, "an assertion or a constraint expression")
        }
        MACRO_ITEM => unread(cx.scope, node, "a text macro"),
        ERROR => (Value::Error, State::FOUR_STATE),
        _ => unread(cx.scope, node, "this expression"),
    }
}

/// A cast (IEEE 1800-2017 §6.24) and `$signed` and `$unsigned` (IEEE
/// 1364-2005 §5.5.2; IEEE 1800-2017 §11.7), read by the typing layer's
/// `Evaluator` over the scope, with the state of the type they give: a cast
/// to a two-state type is two-state, and a signing cast keeps the state its
/// operand gives a concatenation.
fn typed(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, State) {
    let (TypedExpression { value, two_state }, operand) =
        cx.scope.cast_expression(node, cx.want_value);
    let state = State {
        operand,
        ..State::of_type(two_state, &value)
    };
    (value, state)
}

/// A construct elaboration reports where it stands, of no state read.
fn unread(cx: &mut impl Constants, node: &SyntaxNode, what: &str) -> (Value, State) {
    (unsupported(cx, node, what), State::FOUR_STATE)
}

fn unsupported(cx: &mut impl Constants, node: &SyntaxNode, what: &str) -> Value {
    cx.unsupported(node, what);
    Value::Error
}

fn bit(bit: Bit) -> Value {
    Value::Int(Vec4::from_bits(&[bit]), Sign::Unsigned)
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
) -> (Value, State) {
    if let Some(message) =
        crate::typing::scope::hierarchical_name_error(node, |name| !cx.scope.has_value_name(name))
    {
        return (invalid(cx.scope, node, &message), State::FOUR_STATE);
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
                None | Some(Value::Error) => return (Value::Error, State::FOUR_STATE),
                Some(_) => {
                    return (
                        invalid(cx.scope, node, &format!("`{method}` requires a string")),
                        State::FOUR_STATE,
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
                let state = State::of_type(two_state.unwrap_or(false), &value);
                return (value, state);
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
    (value, State::FOUR_STATE)
}

/// A name, with the selects after it: a simple identifier in the scope the
/// expression stands in ([`Constants::name`]). A string index reads one
/// character (IEEE 1800 §6.16); every other select is read by the typing
/// layer's evaluator ([`Constants::selection`]). A system name is the
/// typing layer's to reject; a path of several names follows
/// [`joined_name`].
fn name(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, State) {
    if node
        .first_token()
        .is_some_and(|token| token.kind() == SYSTEM_IDENT)
    {
        // A system task or a system function no constant expression reads.
        cx.scope.name(node, None);
        return (Value::Error, State::FOUR_STATE);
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
        return (Value::Error, State::FOUR_STATE);
    };
    let mut selects = node.child_nodes(SELECT);
    let Some(select) = selects.next() else {
        let state = State::of_type(two_state, &value);
        return (value, state);
    };
    match &value {
        Value::Error => (Value::Error, State::FOUR_STATE),
        // A character of a string is a two-state byte.
        Value::Str(_) if selects.next().is_none() => {
            let Called {
                value, two_state, ..
            } = cx.scope.string_index(node, cx.want_value);
            let state = State::of_type(two_state.unwrap_or(false), &value);
            (value, state)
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
) -> (Value, State) {
    let (value, two_state) = cx.scope.selection(at, path, cx.want_value);
    if matches!(value, Value::Error) {
        return (Value::Error, State::FOUR_STATE);
    }
    let state = State::of_type(two_state, &value);
    (value, state)
}

/// Reports an error of the design at `node`.
fn invalid(cx: &mut impl Constants, node: &SyntaxNode, message: &str) -> Value {
    cx.report(node, message.to_owned());
    Value::Error
}

/// A unary operator gives its operand's type to the result, so the result is
/// two-state when the operand is. A reduction or a logical negation is a
/// flag, of a two-state type when the operand is two-state and no unknown
/// bit was produced in it.
fn unary(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Prepared, State) {
    let unary = UnaryExpr::from_syntax(node.clone());
    if let (Some(op), Some(operand)) = (operator(node), unary.operand()) {
        let (operand, state) = prepare(cx, &operand);
        if matches!(op, PLUS | DASH | TILDE) {
            match operand.into_integral() {
                Ok(operand) => {
                    return (
                        Prepared::Integral(Integral {
                            width: operand.width,
                            sign: operand.sign,
                            kind: IntegralKind::Unary(op, Box::new(operand)),
                        }),
                        state,
                    );
                }
                Err(value) => {
                    return (
                        Prepared::Value(unary_value(cx.scope, node, op, value)),
                        State::FOUR_STATE,
                    )
                }
            }
        }
        let mut known = state.known;
        let operand = operand.evaluate_with_state(None, &mut known, cx.scope);
        return (
            Prepared::Value(unary_value(cx.scope, node, op, operand)),
            State {
                known,
                ..state.of_operands()
            },
        );
    }
    (Prepared::Value(Value::Error), State::FOUR_STATE)
}

fn unary_value(
    cx: &mut impl Constants,
    node: &SyntaxNode,
    op: SyntaxKind,
    operand: Value,
) -> Value {
    match operand {
        Value::Error => Value::Error,
        Value::Real(real) => match op {
            PLUS => Value::Real(real),
            DASH => Value::Real(-real),
            _ => unsupported(cx, node, "this operator on a real operand"),
        },
        Value::Str(_) => unsupported(cx, node, "this operator on a string"),
        Value::Int(bits, _) => match op {
            BANG => bit(bits.logical_not()),
            AMP => bit(bits.reduce_and()),
            TILDE_AMP => bit(bits.reduce_nand()),
            PIPE => bit(bits.reduce_or()),
            TILDE_PIPE => bit(bits.reduce_nor()),
            CARET => bit(bits.reduce_xor()),
            TILDE_CARET | CARET_TILDE => bit(bits.reduce_xnor()),
            _ => unsupported(cx, node, "this unary operator"),
        },
        // An array or a type parameter.
        Value::Type(_) | Value::Array { .. } => {
            unsupported(cx, node, "this operator on an array or a type parameter")
        }
    }
}

fn operator(node: &SyntaxNode) -> Option<SyntaxKind> {
    node.children_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .find(|token| !token.is_trivia())
        .map(|token| token.kind())
}

/// `a -> b` and `a <-> b`, one bit (IEEE 1800 §11.4.7).
fn implication(a: &Vec4, b: &Vec4, equivalent: bool) -> Bit {
    let one_bit = |bit: Bit| Vec4::from_bits(&[bit]);
    if !equivalent {
        return one_bit(a.logical_not()).logical_or(b);
    }
    let both = one_bit(a.logical_and(b));
    let neither = one_bit(one_bit(a.logical_or(b)).logical_not());
    both.logical_or(&neither)
}

/// A binary operator gives a two-state type to its result when each operand
/// has one; a comparison, a logical operator and an implication are flags,
/// of a two-state type when each operand is two-state as an operand.
fn binary_expr(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Prepared, State) {
    let binary = BinaryExpr::from_syntax(node.clone());
    let (Some(op), Some(lhs), Some(rhs)) = (operator(node), binary.lhs(), binary.rhs()) else {
        return (
            Prepared::Value(unsupported(
                cx.scope,
                node,
                "an incomplete binary expression",
            )),
            State::FOUR_STATE,
        );
    };
    let (lhs, lhs_state) = prepare(cx, &lhs);
    let (rhs, rhs_state) = prepare(cx, &rhs);
    let mut state = lhs_state.both(rhs_state);
    let prepared = binary_operands(cx.scope, node, op, lhs, rhs, &mut state);
    (prepared, state)
}

fn binary_operands(
    cx: &mut impl Constants,
    node: &SyntaxNode,
    op: SyntaxKind,
    lhs: Prepared,
    rhs: Prepared,
    state: &mut State,
) -> Prepared {
    let ordinary = matches!(
        op,
        PLUS | DASH | STAR | SLASH | PERCENT | AMP | PIPE | CARET | TILDE_CARET | CARET_TILDE
    );
    let lhs_determined = matches!(op, POW | SHL | ASHL | SHR | ASHR);
    let comparison = matches!(op, EQ2 | NE | EQ3 | NE3 | LT | LE | GT | GE);
    if ordinary || lhs_determined || comparison {
        match (lhs.into_integral(), rhs.into_integral()) {
            (Ok(lhs), Ok(rhs)) if lhs_determined => Prepared::Integral(Integral {
                width: lhs.width,
                sign: lhs.sign,
                kind: IntegralKind::ShiftOrPower(op, Box::new(lhs), Box::new(rhs)),
            }),
            (Ok(lhs), Ok(rhs)) => {
                let width = width::binary(lhs.width, rhs.width);
                let sign = expression_sign([lhs.sign, rhs.sign]);
                if comparison {
                    let lhs = lhs.bits(width, sign, &mut state.known, cx);
                    let rhs = rhs.bits(width, sign, &mut state.known, cx);
                    let (Some(lhs), Some(rhs)) = (lhs, rhs) else {
                        *state = State::FOUR_STATE;
                        return Prepared::Value(Value::Error);
                    };
                    let (lhs, rhs) = (Value::Int(lhs, sign), Value::Int(rhs, sign));
                    *state = state.of_operands();
                    return Prepared::Value(binary_value(cx, node, op, lhs, rhs));
                }
                Prepared::Integral(Integral {
                    width,
                    sign,
                    kind: IntegralKind::Binary(op, Box::new((lhs, rhs))),
                })
            }
            (lhs, rhs) => {
                // At least one operand is non-integral.
                *state = State::FOUR_STATE;
                let lhs = to_value(lhs, cx);
                let rhs = to_value(rhs, cx);
                Prepared::Value(binary_value(cx, node, op, lhs, rhs))
            }
        }
    } else {
        let lhs = lhs.evaluate_with_state(None, &mut state.known, cx);
        let rhs = rhs.evaluate_with_state(None, &mut state.known, cx);
        let value = binary_value(cx, node, op, lhs, rhs);
        *state = state.of_operands();
        Prepared::Value(value)
    }
}

/// An operand a binary operator does not read as integral: its value,
/// evaluated on its own.
fn to_value(operand: Result<Integral, Value>, cx: &mut impl Constants) -> Value {
    match operand {
        Ok(integral) => Prepared::Integral(integral).evaluate(None, cx),
        Err(value) => value,
    }
}

pub(super) fn compound_assignment(
    cx: &mut impl Constants,
    node: &SyntaxNode,
    op: SyntaxKind,
    lhs: Value,
    rhs: Value,
) -> Value {
    let Some(op) = op.compound_assignment_operator() else {
        return unsupported(cx, node, "this loop generate step");
    };
    binary_value(cx, node, op, lhs, rhs)
}

fn binary_value(
    cx: &mut impl Constants,
    node: &SyntaxNode,
    op: SyntaxKind,
    lhs: Value,
    rhs: Value,
) -> Value {
    if matches!(lhs, Value::Error) || matches!(rhs, Value::Error) {
        return Value::Error;
    }
    if lhs.is_aggregate() || rhs.is_aggregate() {
        return unsupported(
            cx,
            node,
            "an array or a type parameter as an operand of this operator",
        );
    }
    if matches!(lhs, Value::Str(_)) || matches!(rhs, Value::Str(_)) {
        return unsupported(cx, node, "a string operand of this operator");
    }
    if matches!(lhs, Value::Real(_)) || matches!(rhs, Value::Real(_)) {
        let a = real_of(&lhs).unwrap_or(0.0);
        let b = real_of(&rhs).unwrap_or(0.0);
        return match op {
            PLUS => Value::Real(a + b),
            DASH => Value::Real(a - b),
            STAR => Value::Real(a * b),
            SLASH => Value::Real(a / b),
            PERCENT => Value::Real(a % b),
            POW => Value::Real(a.powf(b)),
            EQ2 => real_comparison(a == b),
            NE => real_comparison(a != b),
            LT => real_comparison(a < b),
            LE => real_comparison(a <= b),
            GT => real_comparison(a > b),
            GE => real_comparison(a >= b),
            AND2 => real_comparison(a != 0.0 && b != 0.0),
            OR2 => real_comparison(a != 0.0 || b != 0.0),
            ARROW => real_comparison(a == 0.0 || b != 0.0),
            EQUIV => real_comparison((a == 0.0) == (b == 0.0)),
            _ => unsupported(cx, node, "this operator on real operands"),
        };
    }
    let (Value::Int(a, a_sign), Value::Int(b, b_sign)) = (&lhs, &rhs) else {
        return Value::Error;
    };
    let sign = expression_sign([*a_sign, *b_sign]);
    let w = width::binary(a.width(), b.width());
    match op {
        EQ2 => bit(a.eq(b, sign)),
        NE => bit(a.ne(b, sign)),
        EQ3 => bit(a.case_eq(b, sign)),
        NE3 => bit(a.case_ne(b, sign)),
        LT => bit(a.lt(b, sign)),
        LE => bit(a.le(b, sign)),
        GT => bit(a.gt(b, sign)),
        GE => bit(a.ge(b, sign)),
        AND2 => bit(a.logical_and(b)),
        OR2 => bit(a.logical_or(b)),
        ARROW => bit(implication(a, b, false)),
        EQUIV => bit(implication(a, b, true)),
        POW | SHL | ASHL | SHR | ASHR => integral_binary(op, a, b, a.width(), *a_sign, *b_sign)
            .map_or(Value::Error, |(bits, sign)| Value::Int(bits, sign)),
        _ => integral_binary(op, a, b, w, sign, sign).map_or_else(
            || unsupported(cx, node, "this binary operator"),
            |(bits, sign)| Value::Int(bits, sign),
        ),
    }
}

fn integral_binary(
    op: SyntaxKind,
    a: &Vec4,
    b: &Vec4,
    width: u32,
    sign: Sign,
    rhs_sign: Sign,
) -> Option<(Vec4, Sign)> {
    let bits = match op {
        PLUS => a.add(b, width, sign),
        DASH => a.sub(b, width, sign),
        STAR => a.mul(b, width, sign),
        SLASH => a.div(b, width, sign),
        PERCENT => a.rem(b, width, sign),
        POW => a.pow(b, width, sign, rhs_sign),
        AMP => a.and(b, width, sign),
        PIPE => a.or(b, width, sign),
        CARET => a.xor(b, width, sign),
        TILDE_CARET | CARET_TILDE => a.xnor(b, width, sign),
        SHL | ASHL => a.shl(b, width, sign),
        SHR => a.shr(b, width, sign),
        ASHR => a.shr_arithmetic(b, width, sign),
        _ => return None,
    };
    Some((bits, sign))
}

fn real_comparison(truth: bool) -> Value {
    bit(if truth { Bit::One } else { Bit::Zero })
}

/// `c ? a : b` (IEEE 1364-2005 §5.1.9; IEEE 1800-2017 §11.4.11) is read by
/// the typing layer's evaluator, as a call of a constant function is: the
/// arm a known condition selects is evaluated and the other is typed and
/// not run, so an unknown bit only the evaluation of the other would produce
/// is not seen (§11.4.11). An integral conditional stands as an operand of
/// the expression around it like a name does: its arms are evaluated when
/// that expression is, in its width and its signedness, the
/// context-determined operands of the conditional (§11.8.2, Table 11-21).
/// A real, a string or an aggregate is read when the value is asked for.
fn conditional(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Prepared, State) {
    let memo = OperandMemo::default();
    let Conditional {
        ty,
        operand_two_state,
        ..
    } = read_conditional(
        cx.scope,
        node,
        ConditionalRead::Type {
            check_calls: !cx.want_value,
        },
        &memo,
    );
    let state = State {
        of_type: ty.is_integral() && ty.is_two_state(),
        operand: operand_two_state,
        known: true,
    };
    if ty == DataType::Error {
        return (Prepared::Value(Value::Error), state);
    }
    if !cx.want_value {
        // Shape-only operands, including those nested in an array query,
        // need the type's dimensions without running either branch.
        let value = crate::typing::Value::initial(&ty)
            .and_then(|value| super::hierarchy::const_fn::value_of(&ty, value).ok())
            .unwrap_or(Value::Error);
        return (Prepared::Value(value), state);
    }
    let (Some(width), Some(sign)) = (ty.bit_width(), ty.sign()) else {
        let value = read_conditional(
            cx.scope,
            node,
            ConditionalRead::Value {
                width: None,
                sign: None,
            },
            &memo,
        )
        .value
        .unwrap_or(Value::Error);
        return (Prepared::Value(value), state);
    };
    (
        Prepared::Integral(Integral {
            width,
            sign,
            kind: IntegralKind::Conditional(node.clone(), memo),
        }),
        state,
    )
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

/// The bits of a string value where a number is read of it: its bytes,
/// eight bits a character, and the one NUL character for a string of no
/// bytes (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §6.16.3), through the
/// conversion the typing layer reads a string operand with.
fn string_bits(bytes: &[u8]) -> Vec4 {
    crate::typing::value::convert_string_bits(bytes, 8 * bytes.len().max(1) as u32)
}

/// A call, with the state of the type its result has where the evaluator
/// reads it: a system function has the type the typing layer gives it, and
/// a call of a constant function the state of the function's return type
/// when the scope read it. `$signed` and `$unsigned` are read by the typing
/// layer, as a cast is ([`typed`]). A result that holds an unknown bit
/// counts as four-state, as any operand does.
fn call(cx: &mut Preparation<'_, impl Constants>, node: &SyntaxNode) -> (Value, State) {
    let call = iapyx_syntax::ast::Call::from_syntax(node.clone());
    let Some(callee) = call.callee() else {
        return (Value::Error, State::FOUR_STATE);
    };
    let Some(name) = callee.name() else {
        return (Value::Error, State::FOUR_STATE);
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
        return (
            value.clone(),
            State::of_type(two_state.unwrap_or(false), &value),
        );
    }
    if matches!(name, "$signed" | "$unsigned") {
        return typed(cx, node);
    }
    // The mathematical functions and the conversions between an integer
    // and a real are read by the typing layer, in the scope of the call.
    let bare = &name[1..];
    if math_arguments(bare).is_some() || is_integer_real_conversion(bare) {
        if let Some(read) = cx.scope.typed_expression(node, None, cx.want_value) {
            let state = State::of_type(read.two_state, &read.value);
            return (read.value, state);
        }
        let Called {
            value, two_state, ..
        } = cx.scope.system_function(node, &call, name, cx.want_value);
        return (
            value.clone(),
            State::of_type(two_state.unwrap_or(false), &value),
        );
    }
    let value = system_call(cx, node, name);
    let two_state = name
        .strip_prefix('$')
        .and_then(crate::typing::system::constant_result_type)
        .is_some_and(|ty| ty.is_two_state());
    (value.clone(), State::of_type(two_state, &value))
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum CallRead {
    Value,
    Type,
}

/// The values a standalone scope supplied for one expression. A conditional
/// shares them across its type and value passes.
#[derive(Default)]
struct OperandValues {
    calls: HashMap<(TextRange, CallRead), Called>,
    time_literals: HashMap<TextRange, Option<f64>>,
}

type OperandMemo = Rc<RefCell<OperandValues>>;

/// Carry a memo across the two trait calls for one prepared conditional.
/// The default implementation takes the memo before invoking any scope hooks,
/// so a reentrant evaluation has its own memo. A direct trait call also owns
/// its own memo, and a scope overriding the trait method need not use it.
struct ConditionalMemo {
    scope: *const (),
    node: SyntaxNode,
    memo: OperandMemo,
}

thread_local! {
    static NEXT_OPERAND_MEMO: RefCell<Option<ConditionalMemo>> = const { RefCell::new(None) };
    static TYPE_HOOK_MISSING: Cell<Option<(*const (), bool)>> = const { Cell::new(None) };
}

fn read_conditional(
    scope: &mut impl Constants,
    node: &SyntaxNode,
    read: ConditionalRead,
    memo: &OperandMemo,
) -> Conditional {
    struct Restore(Option<ConditionalMemo>);
    impl Drop for Restore {
        fn drop(&mut self) {
            NEXT_OPERAND_MEMO.with(|slot| slot.replace(self.0.take()));
        }
    }
    let memo = ConditionalMemo {
        scope: std::ptr::from_ref(scope).cast(),
        node: node.clone(),
        memo: Rc::clone(memo),
    };
    let _restore = Restore(NEXT_OPERAND_MEMO.with(|slot| slot.replace(Some(memo))));
    scope.conditional(node, read)
}

fn conditional_memo(scope: &(impl Constants + ?Sized), node: &SyntaxNode) -> OperandMemo {
    NEXT_OPERAND_MEMO.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.as_ref().is_some_and(|memo| {
            memo.scope == std::ptr::from_ref(scope).cast() && memo.node == *node
        }) {
            slot.take().unwrap().memo
        } else {
            OperandMemo::default()
        }
    })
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

/// Adapt the public constant evaluator's standalone scopes to the typing
/// evaluator. Full elaboration scopes supply `typed_expression` directly.
struct ConstantResolver<'a, C: ?Sized> {
    scope: RefCell<&'a mut C>,
    expression: &'a SyntaxNode,
    memo: OperandMemo,
    /// Callback sites already checked while evaluating this expression.
    checked_calls: RefCell<HashSet<TextRange>>,
    checked_operands: RefCell<HashSet<TextRange>>,
    /// Calls whose return type the scope has no hook to read, in a read
    /// that runs nothing.
    pending: RefCell<Vec<(SyntaxNode, String)>>,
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
    fn call(
        &self,
        call: &iapyx_syntax::ast::Call,
        name: &str,
        want: bool,
        selected: bool,
    ) -> Evaluated {
        let mut scope = self.scope.borrow_mut();
        let run = |scope: &mut C| {
            let key = (call.syntax().text_range(), CallRead::Value);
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
        } else if let Some(called) = {
            // A type read of the same call by another pass of the same
            // conditional is answered from the first.
            let key = (call.syntax().text_range(), CallRead::Type);
            let cached = self.memo.borrow().calls.get(&key).cloned();
            cached.or_else(|| {
                let probed = probe_call_type(&mut **scope, call.syntax(), call, name)?;
                self.memo.borrow_mut().calls.insert(key, probed.clone());
                Some(probed)
            })
        } {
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

    fn checked_operand(&self, range: TextRange) -> bool {
        self.checked_operands.borrow().contains(&range)
    }

    fn time_literal(&self, node: &SyntaxNode) -> Option<f64> {
        let range = node.text_range();
        if let Some(cached) = self.memo.borrow().time_literals.get(&range) {
            return *cached;
        }
        let value = match self.scope.borrow_mut().evaluate_literal(node, None, None) {
            Some(Value::Real(value)) => Some(value),
            _ => None,
        };
        self.memo.borrow_mut().time_literals.insert(range, value);
        value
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
        let node = std::iter::once(self.expression.clone())
            .chain(self.expression.descendants())
            .find(|node| {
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

/// A standalone callback leaf. When preparing an operand as a whole,
/// elaboration can also dispatch the ordinary calls, casts and queries.
/// Inside a typing walk those constructs stay in its resolver so they
/// retain the current arm's reachability and previously read call results.
fn has_operand_callback(node: &SyntaxNode, preparing: bool) -> bool {
    match node.kind() {
        CALL => ast::Call::from_syntax(node.clone())
            .callee()
            .is_some_and(|callee| {
                if !callee.is_system() {
                    return preparing || callee.segments().count() > 1;
                }
                callee
                    .name()
                    .and_then(|name| name.strip_prefix('$'))
                    .is_some_and(|name| {
                        (preparing
                            && (is_size_query(name)
                                || matches!(name, "signed" | "unsigned" | "countbits")
                                || BitQuery::from_name(name).is_some()))
                            || math_arguments(name).is_some()
                            || is_integer_real_conversion(name)
                    })
            }),
        CAST_EXPR => preparing,
        CONCAT | REPLICATION => true,
        PATH_EXPR => {
            node.child_node(SELECT).is_some() || node.child_nodes(PATH_NAME).nth(1).is_some()
        }
        _ => false,
    }
}

/// A simple function name whose value a standalone caller supplies.
fn callback_name(call: &ast::Call) -> Option<String> {
    let callee = call.callee()?;
    if callee.is_system() || callee.segments().count() != 1 {
        return None;
    }
    callee.name().map(str::to_owned)
}

/// Prepare an operator tree together when its leaves use caller callbacks so
/// a cast can obtain the type and apply its width with a single callback read.
/// The scope can read a complete conditional for a cast, including arms
/// whose syntax only typing understands.
fn can_prepare_operand(node: &SyntaxNode, cast: bool) -> bool {
    let mut pending = vec![node.clone()];
    let mut uses_callback = false;
    while let Some(node) = pending.pop() {
        let conditional_call = cast
            && node.kind() == CONDITIONAL_EXPR
            && node
                .descendants()
                .filter_map(ast::Call::cast)
                .any(|call| callback_name(&call).is_some());
        if conditional_call || has_operand_callback(&node, true) {
            uses_callback = true;
            continue;
        }
        match node.kind() {
            NUMBER | PATH_EXPR => {}
            BINARY_EXPR if matches!(operator(&node), Some(EQ_QUESTION | NE_QUESTION)) => {
                return false
            }
            // Typing reads all three types of min:typ:max and uses the
            // widest for the typical value. Preparation reads only the
            // middle expression, skipping both the width and name checks.
            MIN_TYP_MAX => return false,
            EXPR | PAREN_EXPR | UNARY_EXPR | BINARY_EXPR | CONDITIONAL_EXPR => {
                // The elaboration operators take node operands. Typing also
                // reads operands written as lone tokens, such as strings.
                for expression in ast::all_exprs(node) {
                    let Expr::Node(expression) = expression else {
                        return false;
                    };
                    pending.push(expression.syntax().clone());
                }
            }
            _ => return false,
        }
    }
    uses_callback
}

impl<C: Constants> ConstantResolver<'_, C> {
    fn prepare_operand(&self, node: &SyntaxNode, want_value: bool) -> PreparedOperand<'_> {
        if let Some(call) = ast::Call::cast(unwrapped(node)) {
            if let Some(name) = callback_name(&call) {
                let evaluated = self.call(&call, &name, want_value, false);
                return PreparedOperand {
                    ty: evaluated.ty.clone(),
                    read: Box::new(move |_| evaluated),
                };
            }
        }

        let mut scope = self.scope.borrow_mut();
        let mut cx = Preparation {
            scope: &mut **scope,
            want_value,
        };
        let (operand, state) = prepare_expr(&mut cx, node, true);
        let (ty, operand) = match operand.into_integral() {
            Ok(integral) => (
                DataType::vector_of(integral.width, integral.sign, state.of_type),
                Prepared::Integral(integral),
            ),
            Err(value) => (
                type_of_value(&value, state.of_type).unwrap_or(DataType::Error),
                Prepared::Value(value),
            ),
        };
        self.checked_operands.borrow_mut().insert(node.text_range());
        PreparedOperand {
            ty: ty.clone(),
            read: Box::new(move |width| {
                let mut scope = self.scope.borrow_mut();
                if !want_value {
                    return Evaluated::new(ty, None).computed(state.operand);
                }
                let mut known = state.known;
                let value = operand.evaluate_with_state(width, &mut known, &mut **scope);
                Evaluated::new(ty, super::hierarchy::const_fn::typed_value(&value))
                    .computed(state.operand && known)
            }),
        }
    }
}

impl<C: Constants> StandaloneOperands for ConstantResolver<'_, C> {
    fn prepare(&self, node: &SyntaxNode, want: bool) -> Option<PreparedOperand<'_>> {
        if !want {
            return None;
        }
        // Prepare a direct operand of the delegated expression once. If
        // typing takes over a subtree, its nested reads must stay in this
        // resolver so they share the selected calls and cast widths.
        let operand = unwrapped(node);
        let call = ast::Call::cast(self.expression.clone());
        let cast = self.expression.kind() == CAST_EXPR
            || call
                .as_ref()
                .and_then(ast::Call::callee)
                .is_some_and(|callee| matches!(callee.name(), Some("$signed" | "$unsigned")));
        let direct = match call {
            Some(call) => Evaluator::arguments(&call).iter().any(|arg| {
                arg.expr()
                    .and_then(|expr| expr.node().map(unwrapped))
                    .as_ref()
                    == Some(&operand)
            }),
            None => self
                .expression
                .children()
                .any(|child| unwrapped(&child) == operand),
        };
        (direct && can_prepare_operand(node, cast)).then(|| self.prepare_operand(node, want))
    }

    fn read_leaf(&self, node: &SyntaxNode, want: bool) -> Option<Evaluated> {
        // The caller delegated the root to typing. Only its nested operands
        // may call back into the standalone evaluator.
        (node != self.expression && has_operand_callback(node, false))
            .then(|| (self.prepare_operand(node, want).read)(None))
    }
}

/// Read a delegated expression for callers of the standalone evaluator.
fn read_standalone_expression(
    scope: &mut impl Constants,
    node: &SyntaxNode,
    want_value: bool,
) -> (TypedExpression, bool) {
    let resolver = ConstantResolver::new(scope, node);
    resolver.read(None, want_value, Some(&resolver))
}

impl<'a, C: Constants + ?Sized> ConstantResolver<'a, C> {
    fn new(scope: &'a mut C, expression: &'a SyntaxNode) -> Self {
        Self::with_calls(scope, expression, OperandMemo::default())
    }

    fn with_calls(scope: &'a mut C, expression: &'a SyntaxNode, memo: OperandMemo) -> Self {
        Self {
            scope: RefCell::new(scope),
            expression,
            checked_operands: RefCell::default(),
            checked_calls: RefCell::default(),
            memo,
            pending: RefCell::new(Vec::new()),
        }
    }

    /// Default callbacks resolve their own construct from bindings. A cast or
    /// bit query can also ask the caller to prepare its operands.
    fn read(
        &self,
        target: Option<&DataType>,
        want_value: bool,
        operands: Option<&dyn StandaloneOperands>,
    ) -> (TypedExpression, bool) {
        let node = self.expression;
        let mut diagnostics = Diagnostics::new();
        let (ty, value, operand_two_state) = {
            // Typing may visit a literal for both its type and its value.
            // Only unbased literals need a separate read at the context width.
            let literals = RefCell::new(HashMap::new());
            let read_literal = |literal: &SyntaxElement, target: Option<&DataType>| {
                let range = literal.text_range();
                let key = (range, target.and_then(DataType::bit_width));
                let mut literals = literals.borrow_mut();
                literals
                    .entry(key)
                    .or_insert_with(|| {
                        let (node, string) = match literal {
                            SyntaxElement::Node(number) => (number.clone(), None),
                            SyntaxElement::Token(token) => {
                                let mut container = node.clone();
                                while let Some(child) = container
                                    .children()
                                    .find(|child| child.text_range().contains(range.start))
                                {
                                    container = child;
                                }
                                (container, Some(token))
                            }
                        };
                        let value = self
                            .scope
                            .borrow_mut()
                            .evaluate_literal(&node, string, target)?;
                        super::hierarchy::const_fn::typed_value(&value)
                    })
                    .clone()
            };
            let mut evaluator = Evaluator::new(self, &mut diagnostics);
            evaluator.literal_reader = Some(&read_literal);
            evaluator.standalone_operands = operands;
            evaluator.call_value_for_type = want_value;
            evaluator.constant_operands = Some(self);
            let evaluated = match target {
                Some(ty) if want_value => {
                    Evaluated::new(ty.clone(), evaluator.evaluate(node, Some(ty)))
                }
                _ => evaluator.evaluate_with_type(node, want_value),
            };
            let operand_two_state = evaluated.operand_two_state();
            let value = if want_value {
                evaluated
                    .value
                    .filter(|_| evaluator.check_constant_expression(node))
            } else {
                Typed::initial(&evaluated.ty)
            };
            (evaluated.ty, value, operand_two_state)
        };
        report_pending(&mut **self.scope.borrow_mut(), self.pending.take());
        for diagnostic in diagnostics
            .errors()
            .iter()
            .chain(diagnostics.unsupported_constructs())
        {
            self.scope
                .borrow_mut()
                .report_range(diagnostic.range, diagnostic.message.clone());
        }
        let value = value
            .and_then(|value| super::hierarchy::const_fn::value_of(&ty, value).ok())
            .unwrap_or(Value::Error);
        (
            TypedExpression {
                value,
                two_state: ty.is_integral() && ty.is_two_state(),
            },
            operand_two_state,
        )
    }
}

/// A size query in a constant expression, read by the typing
/// layer's `Evaluator` over a standalone scope's own constants: the scope
/// supplies no typing evaluator of its own ([`Constants::typed_expression`]).
/// With `want` clear, as in an arm a known condition leaves, the call is
/// typed and gives the initial value of its type (IEEE 1800-2017 §11.4.11).
/// What the read reports is reported by the scope where it stands.
fn read_size_query(scope: &mut impl Constants, node: &SyntaxNode, want: bool) -> Value {
    let mut diagnostics = Diagnostics::new();
    // The evaluator may read an operand more than once; each written escape
    // is reported once, as the literal reader does.
    let escapes = RefCell::new(Escapes::new());
    let report = |range: TextRange, escape: iapyx_syntax::string::Undefined| {
        let start = range.start + escape.offset.into();
        escapes.borrow_mut().insert(start, (range.end, escape));
    };
    let value = {
        let resolver = ConstantResolver::new(scope, node);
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
    if is_size_query(bare) || BitQuery::from_name(bare).is_some() || name == "$countbits" {
        return cx
            .scope
            .typed_expression(node, None, cx.want_value)
            .map(|read| read.value)
            .unwrap_or_else(|| {
                if is_size_query(bare) {
                    read_size_query(cx.scope, node, cx.want_value)
                } else {
                    read_standalone_expression(cx.scope, node, cx.want_value)
                        .0
                        .value
                }
            });
    }
    unsupported(cx.scope, node, &format!("the system function `{name}`"))
}

/// The real an integral value reads as where a constant expression makes
/// it one: by its sign, an `x` or a `z` bit of it reading 0, as Icarus
/// Verilog 13.0 and Verilator 5.054 read it (`8'hx1 + 0.5` is 1.5). A real
/// parameter and a cast to `real` read an integral value the same way.
fn real_of_bits(bits: &Vec4, sign: Sign) -> f64 {
    if bits.is_two_state() {
        crate::typing::value::real_of_bits(bits, sign)
    } else {
        crate::typing::value::real_of_bits(&crate::typing::value::collapse_unknown(bits), sign)
    }
}

/// The real a value reads as where a constant expression makes it one: an
/// integral value as [`real_of_bits`] reads it, as a real operator and a
/// real conditional do; a real as it is; and a string by its bytes, the
/// unsigned constant it stands for (IEEE 1364-2005 §2.6.1), rounded once
/// from the whole magnitude. A real parameter and a cast to `real` use
/// this same conversion. `None` for a value that is no number.
pub(super) fn real_of(value: &Value) -> Option<f64> {
    match value {
        Value::Int(bits, sign) => Some(real_of_bits(bits, *sign)),
        Value::Real(real) => Some(*real),
        Value::Str(bytes) => Some(real_of_bits(&string_bits(bytes), Sign::Unsigned)),
        Value::Type(_) | Value::Array { .. } | Value::Error => None,
    }
}
