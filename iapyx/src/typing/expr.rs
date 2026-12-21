//! The walk over an expression: every operator, by the rules of the module
//! [`crate::typing::evaluator`].

use iapyx_syntax::ast::{self, AstNode, ExprKind};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
use iapyx_value::width::expression_sign;
use iapyx_value::{Bit, Sign, Vec4};

use crate::typing::data_type::{
    ArrayDimension, ArrayType, DataType, ElementType, PackedArrayType, Range, VectorType,
};
use crate::typing::diagnostics::Diagnostics;
use crate::typing::evaluator::{
    checked_width, Context, Evaluated, Evaluator, LookupSite, OperandState, SelectorRead,
    Unwrapped, SELF,
};
use crate::typing::literal;
use crate::typing::methods::{
    dotted_method_name, getc_index, string_byte, EnumMethod, Method, GETC_INDEX_WIDTH,
};
use crate::typing::scope::{identifier_key, Binding, ConstantName};
use crate::typing::time::TimeUnit;
use crate::typing::value::Value;

/// How an operator reads its operands and what it gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    /// `+ - * / %`: the operands take the context; a real operand makes a real.
    Arithmetic,
    /// `& | ^ ~^ ^~`: the operands take the context; a real is an error.
    Bitwise,
    /// `**`: the base takes the context, the exponent is self-determined.
    Power,
    /// `<< >> <<< >>>`: the value takes the context, the amount is self-determined.
    Shift,
    /// `< <= > >= == !=`: one bit; a real operand makes both real.
    Comparison,
    /// `=== !== ==? !=?`: one bit; the operands are integral.
    Equality,
    /// `&& || -> <->`: one bit; the operands are self-determined.
    Logical,
}

pub(crate) fn class_of(kind: SyntaxKind) -> Option<Class> {
    Some(match kind {
        SyntaxKind::PLUS
        | SyntaxKind::DASH
        | SyntaxKind::STAR
        | SyntaxKind::SLASH
        | SyntaxKind::PERCENT => Class::Arithmetic,
        SyntaxKind::AMP
        | SyntaxKind::PIPE
        | SyntaxKind::CARET
        | SyntaxKind::CARET_TILDE
        | SyntaxKind::TILDE_CARET => Class::Bitwise,
        SyntaxKind::POW => Class::Power,
        SyntaxKind::SHL | SyntaxKind::SHR | SyntaxKind::ASHL | SyntaxKind::ASHR => Class::Shift,
        SyntaxKind::LT
        | SyntaxKind::LE
        | SyntaxKind::GT
        | SyntaxKind::GE
        | SyntaxKind::EQ2
        | SyntaxKind::NE => Class::Comparison,
        SyntaxKind::EQ3 | SyntaxKind::NE3 | SyntaxKind::EQ_QUESTION | SyntaxKind::NE_QUESTION => {
            Class::Equality
        }
        SyntaxKind::AND2 | SyntaxKind::OR2 | SyntaxKind::ARROW | SyntaxKind::EQUIV => {
            Class::Logical
        }
        _ => return None,
    })
}

/// The signedness of an expression from its context-determined operands:
/// signed when every one is signed (IEEE 1364-2005 §5.5.1; IEEE 1800-2017
/// §11.6.3).
pub(crate) fn signs_together(first: Sign, second: Sign) -> Sign {
    expression_sign([first, second])
}

/// The bits of an operand: an integral value's, or a string's bytes.
pub(crate) fn integral_bits(value: &Value) -> Option<Vec4> {
    match value {
        Value::Int(bits, _) => Some(bits.clone()),
        Value::Str(bytes) => Some(Value::byte_string_bits(bytes)),
        Value::Real(_) | Value::Array(_) | Value::Struct(_) | Value::Assoc(_) => None,
    }
}

/// The real of an operand: a real's, or an integral value's by its sign.
pub(crate) fn real_of(value: &Value) -> Option<f64> {
    value.as_real()
}

/// The truth of an operand (§5.1.4): `None` when an unknown bit decides it.
pub(crate) fn truth_of(value: &Value) -> Option<bool> {
    value.truth()
}

/// Wildcard equality `a ==? b`: an `x`, `z` or `?` bit of `b` matches any bit
/// of `a`; otherwise the bits compare, and an `x` or `z` bit of `a` against a
/// known bit of `b` leaves the result unknown (IEEE 1800-2017 §11.4.6).
pub(crate) fn wildcard_eq(a: &Vec4, b: &Vec4) -> Bit {
    let mut differs = false;
    let mut ambiguous = false;
    debug_assert_eq!(a.width(), b.width());
    for i in 0..a.width() {
        let (left, right) = (a.bit(i), b.bit(i));
        if right.is_unknown() || left == right {
            continue;
        }
        if left.is_unknown() {
            ambiguous = true;
        } else {
            differs = true;
        }
    }
    if differs {
        Bit::Zero
    } else if ambiguous {
        Bit::X
    } else {
        Bit::One
    }
}

/// An index a select reads: known, unknown, or not a constant.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Index {
    Known { number: i128 },
    Unknown,
    Broken,
}

/// What a select of a value takes from it.
pub(crate) enum Selected {
    /// Bits of an integral type, where the selection places them.
    Bits(Selection, DataType),
    /// An element of an unpacked array, at its position in the declared
    /// range; `None` for an index outside the range or one that is not known.
    Element(Option<usize>),
    /// The last element a queue holds, the one its `$` names (IEEE 1800-2017
    /// §7.10.1); a queue that holds none has no element for it.
    Last,
    /// A member of an unpacked struct, at its index among the declared
    /// members.
    Member(usize, DataType),
    /// A byte of a string at its index, as `getc` reads it (IEEE 1800-2017
    /// §6.16, Table 6-9); `None` for an index outside the string or one that
    /// is not known.
    StringByte(Option<i128>),
    /// The elements a slice `q[lo:hi]` of a queue takes, from its low to
    /// its high bound (IEEE 1800-2017 §7.10.1).
    Slice(Bound, Bound),
    /// The entry of an associative array its key names (IEEE 1800-2017
    /// §7.8), the key read in the index type; `None` for a key that is not
    /// known, which names no entry.
    Key(Option<Value>),
}

pub(super) fn contains_call(node: &SyntaxNode) -> bool {
    node.descendants()
        .any(|child| child.kind() == SyntaxKind::CALL)
}

/// The binding and already evaluated selections of a path into a function frame.
pub(super) struct ReadPath<'a> {
    names: Vec<&'a str>,
    steps: Vec<(Selected, TextRange)>,
}

impl ReadPath<'_> {
    pub(super) fn read(&self, evaluator: &mut Evaluator<'_>) -> Evaluated {
        let Some(Binding::Value { ty, value }) = evaluator.scope.lookup(&self.names) else {
            return Evaluated::error();
        };
        let mut receiver = Evaluated::new(ty, value);
        for (step, range) in &self.steps {
            receiver = step.read(evaluator, &receiver.ty, receiver.value, true, *range);
            if receiver.ty == DataType::Error {
                break;
            }
        }
        receiver
    }
}

impl Selected {
    /// Apply the resolved selection to the receiver without evaluating an index again.
    fn read(
        &self,
        evaluator: &mut Evaluator<'_>,
        ty: &DataType,
        value: Option<Value>,
        want: bool,
        range: TextRange,
    ) -> Evaluated {
        match self {
            Self::Bits(selection, ty) => {
                let selected = value
                    .as_ref()
                    .and_then(Value::bits)
                    .map(|bits| selection.read(bits));
                Evaluated::new(ty.clone(), selected)
            }
            // A select that names no element of an array reads the element
            // type's default (§7.5.1, §7.8, §7.10.1, §11.5.1). This also
            // applies to the last element of an empty queue.
            Self::Element(_) | Self::Last | Self::Key(_) => {
                let element = ty.array().expect("an array").element_type();
                let entry = match (self, &value) {
                    (Self::Element(position), Some(Value::Array(elements))) => {
                        position.and_then(|position| elements.get(position))
                    }
                    (Self::Last, Some(Value::Array(elements))) => elements.last(),
                    (Self::Key(key), Some(Value::Assoc(entries))) => {
                        key.as_ref().and_then(|key| Value::entry(entries, key))
                    }
                    _ => return Evaluated::new(element, None),
                };
                if let Some(entry) = entry {
                    return Evaluated::new(element, Some(entry.clone()));
                }
                match Value::checked_initial(&element) {
                    Ok(default) => Evaluated::new(element, Some(default)),
                    Err(message) if want => evaluator.error(range, message),
                    Err(_) => Evaluated::new(element, None),
                }
            }
            // A member of an unpacked struct is a value of its own.
            Self::Member(index, ty) => Evaluated::new(
                ty.clone(),
                match value {
                    Some(Value::Struct(members)) => members.into_iter().nth(*index),
                    _ => None,
                },
            ),
            // An index of a string reads a byte, the ASCII code at the index,
            // as `getc` does (IEEE 1800-2017 §6.16, Table 6-9): an index
            // outside the string or one that is not known reads 0.
            Self::StringByte(index) => Evaluated::new(
                DataType::Vector(VectorType::scalar(ElementType::Byte)),
                match value {
                    Some(Value::Str(bytes)) if want => {
                        let (bits, sign) = string_byte(&bytes, *index);
                        Some(Value::Int(bits, sign))
                    }
                    _ => None,
                },
            ),
            // A slice of a queue is a queue of the same type with the
            // elements at the indices from its low to its high bound, `$`
            // the last one; a range that names no element the queue holds
            // gives a queue that holds none (IEEE 1800-2017 §7.10.1). The
            // slice is a value of its own and shares nothing with the
            // queue.
            Self::Slice(low, high) => {
                let selected = match value {
                    Some(Value::Array(elements)) => {
                        let (Some(low), Some(high)) =
                            (low.index(elements.len()), high.index(elements.len()))
                        else {
                            return Evaluated::new(ty.clone(), None);
                        };
                        let start = low.max(0);
                        let end = high.min(elements.len() as i128 - 1);
                        let range = match (usize::try_from(start), usize::try_from(end)) {
                            (Ok(start), Ok(end)) if start <= end => Some(start..=end),
                            _ => None,
                        };
                        Some(range.map_or_else(Vec::new, |range| elements[range].to_vec()))
                    }
                    _ => None,
                };
                Evaluated::new(ty.clone(), selected.map(Value::Array))
            }
        }
    }
}

/// A bound of a slice of a queue (IEEE 1800-2017 §7.10.1): a constant
/// index, the last element a queue holds, or one that is not known, which
/// arises where no value is read.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Bound {
    Known(i128),
    Last,
    Unknown,
}

impl Bound {
    /// The index the bound names in a queue of `len` elements; `None`
    /// where it is not known.
    pub(crate) fn index(self, len: usize) -> Option<i128> {
        match self {
            Bound::Known(number) => Some(number),
            Bound::Last => Some(len as i128 - 1),
            Bound::Unknown => None,
        }
    }
}

/// After resolving the leading names to a value, only dot members and
/// bracket selects can follow. The resolved prefix may itself contain `::`.
pub(super) fn value_selections(
    path: &SyntaxNode,
    bound_names: usize,
) -> impl Iterator<Item = Result<SyntaxNode, (TextRange, &'static str)>> {
    let mut suffix = path.children_with_tokens();
    for _ in 0..bound_names {
        suffix.find(|child| child.kind() == SyntaxKind::PATH_NAME);
    }
    suffix.filter_map(|child| match child.kind() {
        SyntaxKind::PATH_NAME | SyntaxKind::SELECT => child.into_node().map(Ok),
        SyntaxKind::COLON2 => Some(Err((
            child.text_range(),
            "a value cannot be used as the scope of `::`",
        ))),
        _ => None,
    })
}

/// The `$` of a select `[ $ ]`, when its expression is that token alone:
/// the index of the last element a queue holds (IEEE 1800-2017 §7.10.1).
fn last_index(expr: &SyntaxNode) -> Option<TextRange> {
    match Evaluator::unwrap(expr) {
        Unwrapped::Token(token) if token.kind() == SyntaxKind::DOLLAR => Some(token.text_range()),
        _ => None,
    }
}

/// Finds a `$` used as an operand in the current index, as in `q[$ - 1]`.
/// A nested select resolves its own `$` against the queue it reads.
fn dollar_operand(expr: &SyntaxNode) -> Option<TextRange> {
    let mut levels = vec![expr.children_with_tokens()];
    while let Some(children) = levels.last_mut() {
        match children.next() {
            Some(SyntaxElement::Node(node)) if node.kind() != SyntaxKind::SELECT => {
                levels.push(node.children_with_tokens());
            }
            Some(SyntaxElement::Token(token)) if token.kind() == SyntaxKind::DOLLAR => {
                return Some(token.text_range());
            }
            Some(_) => {}
            None => {
                levels.pop();
            }
        }
    }
    None
}

/// Where a packed selection reads or writes, and how to read its bits.
pub(crate) struct Selection {
    lsb: Option<i128>,
    width: u32,
    sign: Sign,
    two_state: bool,
}

impl Selection {
    /// The position of a result bit in its immediate base. The caller checks
    /// the base width, which may itself be the result of another selection.
    fn position(&self, bit: u32) -> Option<u32> {
        if bit >= self.width {
            return None;
        }
        u32::try_from(self.lsb?.checked_add(i128::from(bit))?).ok()
    }

    /// The bits of a member of a packed struct: the member's width at the
    /// member's offset from the least significant bit of the struct (IEEE
    /// 1800-2017 §7.2.1). A read outside the base yields `0` where the
    /// member is two-state, else `x`.
    fn member(offset: u32, ty: &DataType) -> Self {
        Self {
            lsb: Some(i128::from(offset)),
            width: ty.bit_width().unwrap_or(0),
            sign: ty.sign().unwrap_or_default(),
            two_state: ty.is_two_state(),
        }
    }

    pub(crate) fn read(&self, base: &Vec4) -> Value {
        let fill = if self.two_state { Bit::Zero } else { Bit::X };
        let mut selected = Vec4::filled(self.width, fill);
        for bit in 0..self.width {
            if let Some(index) = self.position(bit).filter(|&i| i < base.width()) {
                selected.set_bit(bit, base.bit(index));
            }
        }
        Value::Int(selected, self.sign)
    }

    /// Map a replacement bit back through every select to the original
    /// variable. A bit outside any intermediate dimension has no destination.
    pub(crate) fn store(path: &[Self], base: &mut Vec4, value: &Vec4) {
        // A select inside a two-state member still writes its two-state bits,
        // even when the enclosing packed struct also has four-state members.
        let two_state = path.iter().any(|selection| selection.two_state);
        for bit in 0..value.width() {
            let index = path
                .iter()
                .rev()
                .try_fold(bit, |i, select| select.position(i));
            if let Some(index) = index.filter(|&i| i < base.width()) {
                let result = value.bit(bit);
                base.set_bit(
                    index,
                    if two_state && result.is_unknown() {
                        Bit::Zero
                    } else {
                        result
                    },
                );
            }
        }
    }
}

pub(super) fn variable_read(name: &str) -> String {
    format!("`{name}` is a variable: a constant expression may only read parameters, localparams, specparams, genvars and the members of enums")
}

pub(crate) fn specparam_read(name: &str) -> String {
    format!("`{name}` is a specparam: its value is unavailable in this constant expression")
}

impl Evaluator<'_> {
    /// Types `node`, and evaluates it when `want` is set, in the `ctx` its
    /// context gives it. The depth is bounded: a deeper expression is
    /// reported, never allowed to overflow the stack.
    pub(crate) fn eval(&mut self, node: &SyntaxNode, ctx: Context, want: bool) -> Evaluated {
        let depth = self.spendings.depth.get();
        if depth >= self.options.max_depth {
            return self.depth_error(node.text_range());
        }
        self.spendings.depth.set(depth + 1);
        let result = match Evaluator::unwrap(node) {
            Unwrapped::Node(inner) => {
                if self.selector_reads.is_some() {
                    self.read_selector_node(&inner, ctx, want)
                } else {
                    self.eval_node(&inner, ctx, want)
                }
            }
            Unwrapped::Token(token) => self.token(&token, ctx),
            Unwrapped::Empty(range) => self.error(range, "the expression is empty"),
        };
        self.spendings.depth.set(depth);
        result
    }

    pub(super) fn depth_error(&mut self, range: TextRange) -> Evaluated {
        self.diags.evaluation_limited = true;
        if self.spendings.depth_reported.replace(true) {
            return Self::poison();
        }
        self.error(
            range,
            format!(
                "the expression nests deeper than {} levels",
                self.options.max_depth
            ),
        )
    }

    /// Reuse reads of self-determined operands of a mixed `inside` selector
    /// while context-determined arithmetic is evaluated at each required
    /// width and sign. In particular a function call has its declared
    /// return type in both contexts, so its body only runs once.
    fn read_selector_node(&mut self, node: &SyntaxNode, ctx: Context, want: bool) -> Evaluated {
        let context = match node.kind() {
            SyntaxKind::CALL
            | SyntaxKind::CAST_EXPR
            | SyntaxKind::INSIDE_EXPR
            | SyntaxKind::STREAM_CONCAT => SELF,
            _ => ctx,
        };
        let key = SelectorRead {
            range: node.text_range(),
            context,
            want,
            declaration_scope: std::ptr::eq(self.scope, self.constant_scope),
            probing_constant: self.probing_constant,
            in_type_reference: self.in_type_reference,
        };
        let reads = self.selector_reads.as_ref().unwrap().clone();
        if let Some(value) = reads.borrow().get(&key).and_then(|entries| {
            entries
                .iter()
                .find(|(syntax, _)| syntax == node)
                .map(|(_, value)| value.clone())
        }) {
            return value;
        }
        let errors = self.diags.error_count();
        let value = self.eval_node(node, context, want);
        if value.ty != DataType::Error
            && (!want || value.value.is_some())
            && self.diags.error_count() == errors
        {
            reads
                .borrow_mut()
                .entry(key)
                .or_default()
                .push((node.clone(), value.clone()));
        }
        value
    }

    fn eval_node(&mut self, node: &SyntaxNode, ctx: Context, want: bool) -> Evaluated {
        if let Some(value) = self
            .standalone_operands
            .and_then(|scope| scope.read_leaf(node, want))
        {
            return value;
        }
        if let Some(operand) = self.constant_operands.and_then(|operands| {
            operands.typed_expression(node, ctx, want, self.call_value_for_type)
        }) {
            return operand;
        }
        match ast::expr_kind(node.clone()) {
            Some(ExprKind::Number(number)) => self.number(&number, ctx, want),
            Some(ExprKind::Path(path)) if path.is_system() => {
                self.system_function(&path, None, want)
            }
            Some(ExprKind::Path(path)) => self.path(&path, ctx, want),
            Some(ExprKind::Unary(unary)) => self.unary(&unary, ctx, want),
            Some(ExprKind::Binary(binary)) => self.binary(&binary, ctx, want),
            Some(ExprKind::Conditional(conditional)) => self.conditional(&conditional, ctx, want),
            Some(ExprKind::Concat(concat)) => self.concat(concat.syntax(), ctx, want),
            Some(ExprKind::Replication(replication)) => self.replication(&replication, ctx, want),
            Some(ExprKind::Call(call)) => self.call(&call, want),
            Some(ExprKind::Paren(paren)) => match paren.inner() {
                Some(inner) => self.eval(&inner, ctx, want),
                None => self.error(paren.syntax().text_range(), "the parentheses are empty"),
            },
            Some(ExprKind::MinTypMax(min_typ_max)) => self.min_typ_max(&min_typ_max, ctx, want),
            Some(ExprKind::Cast(cast)) => self.cast(&cast, want),
            Some(ExprKind::Type(reference)) if self.in_type_reference => Evaluated {
                ty: self.type_reference(reference.syntax()),
                value: None,
                is_type: true,
                state: OperandState::Typed,
            },
            Some(ExprKind::Type(reference)) => self.error(
                reference.syntax().text_range(),
                "`type ( expression )` is a type, not a value: it is compared with another `type ( expression )` by `==` or `!=`",
            ),
            Some(ExprKind::Inside(inside)) => self.inside(&inside, want),
            Some(ExprKind::Streaming(streaming)) => self.streaming(&streaming, want),
            Some(ExprKind::Macro(macro_item)) => self.unsupported(
                macro_item.syntax().text_range(),
                "a text macro in an expression",
            ),
            Some(other) => self.unsupported(
                other.syntax().text_range(),
                match other {
                    ExprKind::Pattern(_) => "an assignment pattern",
                    ExprKind::Matches(_) => "a `matches` expression",
                    ExprKind::New(new) if new.size().is_some() => {
                        "a `new` expression that is not the whole of an initializer or of the \
                         right-hand side of an assignment"
                    }
                    ExprKind::New(_) => "`new`",
                    ExprKind::Tagged(_) => "a tagged union expression",
                    ExprKind::Postfix(_) => "an increment or a decrement in an expression",
                    ExprKind::Dist(_) => "a `dist` expression",
                    ExprKind::Cycle(_) | ExprKind::FirstMatch(_) | ExprKind::Sequence(_) => {
                        "a sequence expression"
                    }
                    ExprKind::Property(_) | ExprKind::PropertyConditional(_) => {
                        "a property expression"
                    }
                    ExprKind::Predicate(_) => "a conditional predicate with `&&&`",
                    _ => "this expression",
                },
            ),
            None => self.unsupported(node.text_range(), "this expression"),
        }
    }

    /// An evaluated expression that may only be a value: a type used as one
    /// is an error.
    pub(crate) fn only_value(&mut self, evaluated: Evaluated, range: TextRange) -> Evaluated {
        if evaluated.is_type {
            self.error(range, format!("`{}` is a type, not a value", evaluated.ty))
        } else {
            evaluated
        }
    }

    /// Reads a node as a value: a type used where a value is needed is an
    /// error.
    pub(crate) fn value_of_node(
        &mut self,
        node: &SyntaxNode,
        ctx: Context,
        want: bool,
    ) -> Evaluated {
        let evaluated = self.eval(node, ctx, want);
        self.only_value(evaluated, node.text_range())
    }

    /// Reads an operand: a node, or a string literal, which is a token.
    pub(crate) fn eval_element(
        &mut self,
        element: &SyntaxElement,
        ctx: Context,
        want: bool,
    ) -> Evaluated {
        match element {
            SyntaxElement::Node(node) => self.eval(node, ctx, want),
            SyntaxElement::Token(token) if token.kind() == SyntaxKind::STRING => {
                self.string_literal(token, ctx)
            }
            SyntaxElement::Token(token) => self.token(token, ctx),
        }
    }

    /// Reads an operand as a value: a type used where a value is needed is
    /// an error.
    pub(crate) fn value_of_element(
        &mut self,
        element: &SyntaxElement,
        ctx: Context,
        want: bool,
    ) -> Evaluated {
        let evaluated = self.eval_element(element, ctx, want);
        self.only_value(evaluated, element.text_range())
    }

    /// The self-determined type of an operand, or [`DataType::Error`] after
    /// its own diagnostic.
    pub(crate) fn element_type(&mut self, element: &SyntaxElement) -> DataType {
        self.value_of_element(element, SELF, false).ty
    }

    /// An error with no diagnostic: a child already reported.
    pub(crate) fn poison() -> Evaluated {
        Evaluated::error()
    }

    /// Reads a constant index expression on its own.
    pub(crate) fn index(&mut self, node: &SyntaxNode) -> Index {
        let probing_constant = std::mem::take(&mut self.probing_constant);
        let index = self.index_element(&SyntaxElement::Node(node.clone()));
        self.probing_constant = probing_constant;
        index
    }

    /// Reads a constant index expression on its own, from an operand.
    pub(crate) fn index_element(&mut self, node: &SyntaxElement) -> Index {
        self.index_element_for(node, true).unwrap_or_else(|_| {
            self.diags
                .error(node.text_range(), "the number is too large for an index");
            Index::Broken
        })
    }

    /// Reads an index that is only typed, not evaluated, when `want` is not
    /// set: a bit-select of a variable by a variable is typed without a value.
    pub(crate) fn index_for(&mut self, node: &SyntaxNode, want: bool) -> Index {
        // An index outside i128 is outside every representable declared range.
        self.index_element_for(&SyntaxElement::Node(node.clone()), want)
            .unwrap_or(Index::Unknown)
    }

    /// Whether `node` is an unbased literal reached through grouping
    /// parentheses and the context-determined unary `+`, `-` and `~` alone
    /// (Table 5-22), which pass their context to the operand. The width is
    /// decided by what the index is, not by how its first token is spelled.
    pub(crate) fn is_unbased_in_context(node: &SyntaxNode) -> bool {
        // Iterative over a finite tree, so no depth bound is needed here: the
        // evaluator reports its own configured limit when the nesting reaches it.
        let mut node = node.clone();
        loop {
            let Unwrapped::Node(inner) = Self::unwrap(&node) else {
                return false;
            };
            node = inner;
            match node.kind() {
                SyntaxKind::PAREN_EXPR => match ast::ParenExpr::from_syntax(node.clone()).inner() {
                    Some(inner) => node = inner,
                    None => return false,
                },
                SyntaxKind::UNARY_EXPR => {
                    let unary = ast::UnaryExpr::from_syntax(node.clone());
                    if !matches!(unary.op().unwrap_or_default(), "+" | "-" | "~") {
                        return false;
                    }
                    match operands(&node).as_slice() {
                        [SyntaxElement::Node(inner)] => node = inner.clone(),
                        _ => return false,
                    }
                }
                _ => {
                    return node
                        .first_token()
                        .is_some_and(|token| token.kind() == SyntaxKind::UNBASED)
                        && node.children_with_tokens().count() == 1;
                }
            }
        }
    }

    /// The size of a `new`, read in the context of the `longint` it is
    /// (IEEE 1800-2017 §7.5.1): its operands take 64 bits before any
    /// arithmetic, so a sum of narrow operands does not wrap.
    pub(crate) fn new_size_for(&mut self, node: &SyntaxNode, want: bool) -> Index {
        let ctx = Context {
            width: Some(64),
            ..SELF
        };
        let mut evaluated = self.value_of_node(node, ctx, want);
        // The size is converted to the signed 64 bits of the `longint`: the
        // bits above the 64th are dropped, so `65'h1_0000_0000_0000_0003` is 3.
        if evaluated.ty.is_integral() {
            if let Some(Value::Int(bits, sign)) = &evaluated.value {
                if bits.is_two_state() {
                    evaluated.value = Some(Value::Int(bits.resized(64, *sign), Sign::Signed));
                }
            }
        }
        self.index_of(evaluated, &SyntaxElement::Node(node.clone()), want)
            .unwrap_or(Index::Unknown)
    }

    /// Reads the index of a string through `getc_index`, the one reading of
    /// it: elaboration reads the whole of `S[i]` through this evaluator, as
    /// it reads a constant function, so no other evaluator reads the index.
    /// `Str[index]` is equivalent to `getc` (IEEE 1800-2017 §6.16,
    /// Table 6-9), whose argument is an `int` (§6.16.3): the index is cut
    /// to 32 signed bits before it is read, so the bits above the 32nd are
    /// dropped, known or not, and an unknown bit among the 32 kept makes
    /// the index unknown. An unbased literal (`'1`) takes the width of that
    /// `int`; any other index is self-determined, as the index of a
    /// bit-select is (§11.6.1).
    fn string_index_for(&mut self, node: &SyntaxNode, want: bool) -> Index {
        let unbased = Self::is_unbased_in_context(node);
        let ctx = if unbased {
            Context {
                width: Some(GETC_INDEX_WIDTH),
                ..SELF
            }
        } else {
            SELF
        };
        // A type is not a value: `S[Idx]` is diagnosed at the index, as `getc(Idx)` is.
        let mut evaluated = self.value_of_node(node, ctx, want);
        if evaluated.ty.is_integral() {
            if let Some(Value::Int(bits, sign)) = &evaluated.value {
                let Some(number) = getc_index(bits, *sign) else {
                    return Index::Unknown;
                };
                evaluated.value = Some(Value::int(number, GETC_INDEX_WIDTH, Sign::Signed));
            }
        }
        // An index of 32 bits is inside i128.
        self.index_of(evaluated, &SyntaxElement::Node(node.clone()), want)
            .unwrap_or(Index::Unknown)
    }

    /// The key of an entry of an assignment pattern (IEEE 1800-2017
    /// §10.9.1): a constant index, read as a constant whatever is asked of
    /// the pattern's values. A keyword, a type's name and a type's name
    /// followed by dimensions are resolved as type keys before a key comes
    /// here, so a type reached this way is one written in a form the
    /// pattern does not read.
    pub(crate) fn pattern_key(&mut self, node: &SyntaxNode) -> Index {
        let element = SyntaxElement::Node(node.clone());
        let evaluated = self.in_scope(self.constant_scope).eval(node, SELF, true);
        if evaluated.is_type {
            self.unsupported(
                node.text_range(),
                "a type as the key of an assignment pattern, in a form the pattern does not read",
            );
            return Index::Broken;
        }
        self.index_of(evaluated, &element, true)
            .unwrap_or_else(|_| {
                self.diags
                    .error(node.text_range(), "the number is too large for an index");
                Index::Broken
            })
    }

    /// Reads a constant index expression from an operand: an index to
    /// select with, or the nearest i128 endpoint on overflow.
    fn index_element_for(&mut self, node: &SyntaxElement, want: bool) -> Result<Index, i128> {
        let evaluated = self.value_of_element(node, SELF, want);
        self.index_of(evaluated, node, want)
    }

    /// The index a read expression names. An error carries the nearest
    /// i128 endpoint for a known number outside the representable range.
    /// A queue slice can clip that endpoint to its range, an element select
    /// can read its default, and a declaration can diagnose the overflow.
    fn index_of(
        &mut self,
        evaluated: Evaluated,
        node: &SyntaxElement,
        want: bool,
    ) -> Result<Index, i128> {
        if evaluated.ty == DataType::Error {
            return Ok(Index::Broken);
        }
        if !evaluated.ty.is_integral() {
            self.diags.error(
                node.text_range(),
                format!("`{}` is not an integer", evaluated.ty),
            );
            return Ok(Index::Broken);
        }
        let Some(value) = evaluated.value else {
            return Ok(if want { Index::Broken } else { Index::Unknown });
        };
        let Value::Int(bits, sign) = value else {
            return Ok(Index::Broken);
        };
        if !bits.is_two_state() {
            return Ok(Index::Unknown);
        }
        let width = bits.width();
        let extension = if sign.is_signed() && width > 0 {
            bits.bit(width - 1)
        } else {
            Bit::Zero
        };
        if (127..width).any(|bit| bits.bit(bit) != extension) {
            return Err(if extension == Bit::One {
                i128::MIN
            } else {
                i128::MAX
            });
        }
        Ok(match bits.resized(128, sign).to_u128() {
            Some(number) => Index::Known {
                number: number as i128,
            },
            None => Index::Unknown,
        })
    }

    // ---- leaves ---------------------------------------------------------------

    pub(crate) fn token(&mut self, token: &SyntaxToken, ctx: Context) -> Evaluated {
        if token.kind() == SyntaxKind::STRING {
            return self.string_literal(token, ctx);
        }
        self.unsupported(
            token.text_range(),
            match token.kind() {
                SyntaxKind::KW_null => "`null`",
                SyntaxKind::DOLLAR => "`$` as an expression",
                _ => "this expression",
            },
        )
    }

    /// An integral leaf of `own_width` bits and `own_sign` read in `ctx`:
    /// extended to the context's width by the context's sign, or by its own
    /// when the context names none (§5.4.1, §5.4.2).
    fn integral(&mut self, bits: Vec4, own_width: u32, own_sign: Sign, ctx: Context) -> Evaluated {
        Evaluated::new(
            DataType::Vector(VectorType::of_width(own_width, own_sign)),
            Some(integral_leaf(bits, own_width, own_sign, ctx)),
        )
    }

    fn number(&mut self, number: &ast::Number, ctx: Context, want: bool) -> Evaluated {
        let node = number.syntax();
        let unbased = node
            .first_token()
            .is_some_and(|token| token.kind() == SyntaxKind::UNBASED);
        if let Some(operands) = self.constant_operands {
            // A time literal an untaken operand holds is typed, not read.
            if number.is_time_literal()
                && !want
                && !(self.standalone_operands.is_some() && self.call_value_for_type)
            {
                return Evaluated::new(DataType::realtime(), None);
            }
            let width = ctx.width.filter(|_| unbased);
            let value = operands.literal(SyntaxElement::Node(node.clone()), width);
            return match value {
                Some(value @ Value::Int(_, _)) if unbased => Evaluated {
                    state: OperandState::Literal,
                    ..Evaluated::new(DataType::logic(), Some(value))
                },
                Some(Value::Int(bits, sign)) => {
                    let width = bits.width();
                    Evaluated {
                        state: OperandState::Literal,
                        ..self.integral(bits, width, sign, ctx)
                    }
                }
                Some(value @ Value::Real(_)) => {
                    let ty = if number.is_time_literal() {
                        DataType::realtime()
                    } else {
                        DataType::real()
                    };
                    Evaluated::new(ty, Some(value))
                }
                _ => Self::poison(),
            };
        }
        if unbased {
            return self.unbased(node, ctx);
        }
        if number.is_time_literal() {
            return self.time_literal(number);
        }
        if number.is_real() {
            let text = node.first_token_text().unwrap_or_default();
            return match literal::real(text) {
                Some(real) => Evaluated::new(DataType::real(), Some(Value::Real(real))),
                None => self.error(node.text_range(), format!("`{text}` is not a real number")),
            };
        }
        let read = if number.is_based() {
            let base = number.base().unwrap_or_default();
            let signed = base.to_ascii_lowercase().contains('s');
            // The base token spells `'<s?><d|b|o|h>`: the `s` marks a signed literal.
            let radix = match base
                .chars()
                .find(|c| c.is_ascii_alphabetic() && !matches!(c, 's' | 'S'))
                .map(|c| c.to_ascii_lowercase())
            {
                Some('b') => 2,
                Some('o') => 8,
                Some('d') => 10,
                Some('h') => 16,
                _ => {
                    return self.error(node.text_range(), format!("`{base}` is not a number base"));
                }
            };
            let size = match number.size() {
                Some(text) => match text.replace('_', "").parse::<u32>() {
                    Ok(size) => Some(size),
                    Err(_) => {
                        return self
                            .error(node.text_range(), format!("`{text}` is not a number size"));
                    }
                },
                None => None,
            };
            literal::based(size, radix, signed, number.digits().unwrap_or_default())
        } else {
            literal::decimal(node.first_token_text().unwrap_or_default())
        };
        match read {
            Ok(read) => Evaluated {
                state: OperandState::Literal,
                ..self.integral(read.value, read.width, read.sign, ctx)
            },
            Err(error) => self.error(node.text_range(), error.message()),
        }
    }

    /// An unbased unsized literal `'0`, `'1`, `'x` or `'z`: one bit by
    /// itself, and as wide as its context when it has one, every bit the
    /// literal's (IEEE 1800-2017 §5.7.1; Table 11-21).
    fn unbased(&mut self, node: &SyntaxNode, ctx: Context) -> Evaluated {
        let text = node.first_token_text().unwrap_or_default();
        let Some(bit) = text
            .chars()
            .next_back()
            .map(|c| c.to_ascii_lowercase())
            .and_then(iapyx_value::Bit::from_char)
        else {
            return self.error(
                node.text_range(),
                format!("`{text}` is not an unbased literal"),
            );
        };
        let width = ctx.width.unwrap_or(1).max(1);
        Evaluated {
            state: OperandState::Literal,
            ..Evaluated::new(
                DataType::logic(),
                Some(Value::Int(Vec4::filled(width, bit), Sign::Unsigned)),
            )
        }
    }

    /// A time literal `10ns`: a realtime, in the unit of the scope's scale of
    /// time and rounded to its precision (IEEE 1800-2017 §5.8).
    fn time_literal(&mut self, number: &ast::Number) -> Evaluated {
        let node = number.syntax();
        let Some(unit_text) = number.time_unit() else {
            return self.error(node.text_range(), "the time literal has no unit");
        };
        let Some(unit) = TimeUnit::from_name(unit_text) else {
            return self.error(
                node.text_range(),
                format!("`{unit_text}` is not a unit of time"),
            );
        };
        let text = node.first_token_text().unwrap_or_default();
        let Some(amount) = literal::real(text) else {
            return self.error(node.text_range(), format!("`{text}` is not a number"));
        };
        // A time literal is a realtime value in the unit of the scope, rounded
        // to its precision (IEEE 1800-2017 §5.8): `time` and integer targets
        // round it again when they take it.
        let value = self.time_scale().in_unit(amount, unit);
        Evaluated::new(DataType::realtime(), Some(Value::Real(value)))
    }

    /// A string literal: an unsigned constant of eight bits a character,
    /// and the one NUL character, eight bits of zero, for a literal of zero
    /// characters (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §5.9).
    pub(crate) fn string_literal(&mut self, token: &SyntaxToken, ctx: Context) -> Evaluated {
        if let Some(operands) = self.constant_operands {
            return match operands.literal(SyntaxElement::Token(token.clone()), None) {
                Some(Value::Int(bits, sign)) => {
                    let width = bits.width();
                    self.integral(bits, width, sign, ctx)
                }
                Some(value @ Value::Str(_)) => Evaluated::new(DataType::String, Some(value)),
                _ => Self::poison(),
            };
        }
        let read = iapyx_syntax::string::unescape(token.text());
        if let Some(report) = self.on_undefined_escape {
            for escape in read.undefined {
                report(token.text_range(), escape);
            }
        }
        let mut bytes = read.bytes;
        if bytes.is_empty() {
            bytes.push(0);
        }
        let max_bytes = (literal::MAX_WIDTH / 8) as usize;
        if bytes.len() > max_bytes {
            return self.error(token.text_range(), "a string literal is too long");
        }
        let width = 8 * bytes.len() as u32;
        let value = integral_leaf(Value::byte_string_bits(&bytes), width, Sign::Unsigned, ctx);
        Evaluated::new(
            DataType::Vector(VectorType::of_width(width, Sign::Unsigned)),
            Some(value),
        )
    }

    /// After separating member selections from a name, a dot in the
    /// remaining path denotes hierarchy. Only `::` can qualify a name
    /// inside the operand of a type reference (§6.23).
    pub(super) fn hierarchical_type_reference(&mut self, path: &SyntaxNode) -> Option<Evaluated> {
        (self.in_type_reference
            && path
                .children_with_tokens()
                .any(|child| child.kind() == SyntaxKind::DOT))
        .then(|| {
            self.error(
                path.text_range(),
                "a type reference shall not contain a hierarchical name",
            )
        })
    }

    /// Check a dotted value or callee before looking up a binding for the
    /// whole path. A type reference has its own diagnostic (§6.23).
    pub(super) fn hierarchical_constant_reference(
        &mut self,
        path: &SyntaxNode,
    ) -> Option<Evaluated> {
        let message = super::scope::hierarchical_name_error(path, |name| {
            self.scope.is_hierarchical_receiver(name)
        })?;
        Some(
            self.hierarchical_type_reference(path)
                .unwrap_or_else(|| self.error(path.text_range(), message)),
        )
    }

    /// A path: a name with its scope, its member selects and its bit, part
    /// and index selects.
    fn path(&mut self, path: &ast::PathExpr, ctx: Context, want: bool) -> Evaluated {
        if want {
            if let Some(result) =
                dotted_method_name(path).and_then(|name| self.enum_query(path, &name, None))
            {
                return self.leaf(result.ty, result.value, ctx);
            }
        }
        self.path_before(path, ctx, want, None)
    }

    /// An enum query can read the type of a receiver without evaluating it.
    pub(super) fn enum_query(
        &mut self,
        path: &ast::PathExpr,
        name: &SyntaxNode,
        call: Option<&ast::Call>,
    ) -> Option<Evaluated> {
        let method = EnumMethod::type_query(identifier_key(name.first_token_text()?))?;
        // A binding of the whole path takes precedence over a bare method.
        if call.is_none() && path.selects().next().is_none() {
            let segments: Vec<_> = path.segments().collect();
            let names: Vec<_> = segments.iter().map(String::as_str).collect();
            if self.scope.lookup_type(&names).is_some() {
                return None;
            }
        }
        let receiver = self.path_before(path, SELF, false, Some(name));
        if receiver.ty == DataType::Error {
            return Some(receiver);
        }
        if !matches!(receiver.ty, DataType::Enum(_)) || receiver.is_type {
            return None;
        }
        Some(self.method_call(receiver, Method::Enum(method), name, call, true, None))
    }

    /// The name a path starts with, read as a value on its own and without
    /// the selects from `before` on: a select of the path, or the name a
    /// method call writes after the receiver. Elaboration asks here for the
    /// constant a name on its own denotes (`crate::elab::plan::hierarchy::const_fn`).
    /// A system name is read whole.
    pub(crate) fn path_name(
        &mut self,
        path: &SyntaxNode,
        before: Option<&SyntaxNode>,
    ) -> Evaluated {
        match ast::PathExpr::cast(path.clone()) {
            Some(expr) if expr.is_system() => self.system_function(&expr, None, true),
            Some(expr) => self.path_before(&expr, SELF, true, before),
            None => self.error(path.text_range(), "this expression is not a name"),
        }
    }

    /// [`Self::path`] with its selects read only up to `before`: a name of
    /// the path that the method called on what precedes it writes, as the
    /// `len` of `s.len()` (IEEE 1800-2017 §6.16, §6.19.5).
    pub(super) fn path_before(
        &mut self,
        path: &ast::PathExpr,
        ctx: Context,
        want: bool,
        before: Option<&SyntaxNode>,
    ) -> Evaluated {
        self.resolve_path(path, ctx, want, before, None, false)
    }

    /// The declared type of an assignment target, checked without reading
    /// its value. A method result or a queue slice is not a writable path.
    pub(super) fn type_of_write_target(&mut self, path: &ast::PathExpr) -> DataType {
        self.resolve_path(path, SELF, false, None, None, true).ty
    }

    /// Only uninterrupted names can identify a binding. An index and
    /// everything after it select from that binding's value.
    pub(super) fn path_binding_names<'p>(&self, node: &'p SyntaxNode) -> Vec<&'p str> {
        node.children_with_tokens()
            .take_while(|child| {
                child.kind() != SyntaxKind::SELECT
                    && !(self.in_type_reference && child.kind() == SyntaxKind::DOT)
            })
            .filter_map(SyntaxElement::into_node)
            .filter(|child| child.kind() == SyntaxKind::PATH_NAME)
            .filter_map(|child| Some(node.text_at(child.first_token()?.text_range())))
            .collect()
    }

    /// Find the binding with the longest matching prefix of the names.
    pub(super) fn lookup_path_binding(
        &self,
        names: &[&str],
        want: bool,
    ) -> Option<(usize, Binding)> {
        for len in (1..=names.len()).rev() {
            let binding = if want {
                self.scope.lookup(&names[..len])
            } else {
                self.scope.lookup_type(&names[..len])
            };
            if let Some(binding) = binding {
                return Some((len, binding));
            }
        }
        None
    }

    /// Save the resolved path when a method argument can mutate its receiver.
    pub(super) fn resolve_path<'p>(
        &mut self,
        path: &'p ast::PathExpr,
        ctx: Context,
        want: bool,
        before: Option<&SyntaxNode>,
        saved: Option<&mut Option<ReadPath<'p>>>,
        write_target: bool,
    ) -> Evaluated {
        let node = path.syntax();
        let names = self.path_binding_names(node);
        if let Some(message) = names
            .first()
            .and_then(|name| self.scope.reference_error(name, node.text_range()))
        {
            return self.error(node.text_range(), message);
        }
        if let Some(error) = self.hierarchical_constant_reference(node) {
            return error;
        }
        let previous = self.lookup_site.and_then(|site| {
            site.replace(Some(LookupSite {
                path: node.clone(),
                diagnosed: false,
            }))
        });
        let found = self.lookup_path_binding(&names, want);
        if let Some(site) = self.lookup_site {
            let current = site.replace(previous);
            if found.is_none() && current.is_some_and(|lookup| lookup.diagnosed) {
                return Self::poison();
            }
        }
        let Some((len, binding)) = found else {
            // A name in another scope, `top.u1.p` or `pkg::T`, is for name
            // resolution to find; the flat scopes here do not read it.
            return if let Some(error) = self.hierarchical_type_reference(node) {
                error
            } else if self.scope.is_constant_function() {
                self.error(
                    node.text_range(),
                    "a constant function shall not read a hierarchical name",
                )
            } else if path.segments().count() > 1 {
                if !want
                    && self.initializer_calls.is_some()
                    && self.scope.declaring_scope().is_some()
                {
                    // A flat scope cannot resolve this name. Leave it for
                    // elaboration while checking the rest of the runtime body.
                    Self::poison()
                } else {
                    self.unsupported(node.text_range(), "a name in another scope")
                }
            } else {
                self.error(
                    node.text_range(),
                    format!(
                        "`{}` is not a name this scope knows",
                        names.first().copied().unwrap_or_default()
                    ),
                )
            };
        };
        if write_target
            && (!matches!(&binding, Binding::Value { value: None, .. })
                || (len == 1
                    && matches!(
                        self.scope.constant_name(names[0]),
                        ConstantName::ConstantOrType | ConstantName::Specparam
                    )))
        {
            return self.error(
                node.text_range(),
                "the assignment target shall be a variable",
            );
        }
        let is_type_binding = matches!(binding, Binding::Type(_));
        let (mut ty, mut value) = match binding {
            Binding::Type(ty) if len == names.len() => {
                let ty = if self.in_type_reference {
                    if node.child_nodes(SyntaxKind::PATH_NAME).count() > len {
                        return self.error(
                            node.text_range(),
                            "a member of a type must be qualified with `::`",
                        );
                    }
                    self.referenced_named_type(ty, path)
                } else {
                    ty
                };
                return Evaluated {
                    ty,
                    value: None,
                    is_type: true,
                    state: OperandState::Typed,
                };
            }
            Binding::Type(ty) => {
                let [member] = &names[len..] else {
                    return self.error(
                        node.text_range(),
                        format!("`{}` is a type and has no members", ty),
                    );
                };
                let DataType::Enum(enumeration) = &ty else {
                    return self.error(
                        node.text_range(),
                        format!("the type `{ty}` has no member `{member}`"),
                    );
                };
                let key = identifier_key(member);
                let Some(name) = enumeration
                    .names
                    .iter()
                    .find(|name| identifier_key(&name.name) == key)
                else {
                    return self.error(
                        node.text_range(),
                        format!("`{member}` is not a name of the enum `{ty}`"),
                    );
                };
                let value = Value::Int(name.value.clone(), enumeration.sign());
                (ty, Some(value))
            }
            Binding::Value { ty, value } => {
                if value.is_none() && want {
                    let name = names[..len].join(".");
                    if self.scope.constant_name(&name) == ConstantName::Specparam {
                        return self.error(node.text_range(), specparam_read(&name));
                    }
                    self.diags
                        .runtime_value_error(node.text_range(), variable_read(&name));
                    return Self::poison();
                }
                (ty, value)
            }
            Binding::Function(function) => {
                let name = function.name().unwrap_or_default().to_owned();
                return self.error(
                    node.text_range(),
                    format!("`{name}` names a function: call it with parentheses"),
                );
            }
        };
        // A type's member, as `state_t::A`, was read above; what follows
        // selects from it.
        let rest = if is_type_binding { len + 1 } else { len };
        // A bit select leaves one bit, which no select reads again (IEEE
        // 1364-2005 §5.2.1, Annex A.8.4; IEEE 1800-2017 §11.5.1): a second
        // select follows an element of an unpacked array, and a part select
        // leaves a vector.
        let mut bit = false;
        // A call in a selector or a subsequent method argument can change
        // the frame. Keep the resolved selectors to read its current value.
        let mut holder = (want
            && self.pops.is_some()
            && !is_type_binding
            && (saved.is_some() || path.selects().any(|select| contains_call(&select))))
        .then(|| ReadPath {
            names: names.into_iter().take(len).collect(),
            steps: Vec::new(),
        });
        for step in value_selections(node, rest) {
            let child = match step {
                Ok(child) => child,
                Err((range, message)) => return self.error(range, message),
            };
            if before == Some(&child) {
                break;
            }
            if bit && child.kind() == SyntaxKind::SELECT {
                return self.error(
                    child.text_range(),
                    "a bit select reads one bit, which no select reads again",
                );
            }
            let packed = ty.is_integral();
            let selected = self.select_of(
                &ty,
                value,
                &mut holder,
                &child,
                want,
                write_target.then_some(node.text_range()),
            );
            if selected.ty == DataType::Error {
                return selected;
            }
            bit = packed
                && child.kind() == SyntaxKind::SELECT
                && selected.ty.bit_width() == Some(1)
                && selected.ty.packed_dims().is_empty();
            ty = selected.ty;
            value = selected.value;
        }
        if let Some(saved) = saved {
            *saved = holder;
        }
        self.leaf(ty, value, ctx)
    }

    /// What a name after a value of type `ty` selects (IEEE 1800-2017 §6.7,
    /// §7.2.1): the bits of a member of a packed struct, at the member's
    /// offset, or a member of an unpacked struct, at its index. `Err`
    /// carries the error a select reports: the methods of a real are not
    /// read yet, a name after a string, an enum value or an array is a
    /// method of it, and a value of another type has no members. A type
    /// that is none stands for a read that reported already: the member
    /// is not reported again, and the placeholder is never named.
    pub(crate) fn member_selection(
        &mut self,
        ty: &DataType,
        node: &SyntaxNode,
    ) -> Result<Selected, Evaluated> {
        let segment = node.first_token_text().unwrap_or_default();
        let DataType::Struct(record) = ty else {
            return Err(match ty {
                DataType::Error => Self::poison(),
                DataType::String
                | DataType::Enum(_)
                | DataType::Real(_)
                | DataType::Array(_)
                | DataType::Chandle
                | DataType::Event => self.unsupported(
                    node.text_range(),
                    format!("a method of a value of type `{ty}`"),
                ),
                _ => self.error(
                    node.text_range(),
                    format!("`{ty}` has no member `{segment}`"),
                ),
            });
        };
        let Some(index) = record.member_index(segment) else {
            return Err(self.error(
                node.text_range(),
                format!("`{ty}` has no member `{segment}`"),
            ));
        };
        let member = &record.members[index];
        let member_type = member.ty.clone();
        if record.packed {
            let selection = Selection::member(member.offset, &member_type);
            Ok(Selected::Bits(selection, member_type))
        } else {
            Ok(Selected::Member(index, member_type))
        }
    }

    /// A leaf read in its context: an integral value is extended to the
    /// context's width by the context's sign, and a string becomes its bits
    /// when the context is integral.
    pub(crate) fn leaf(&mut self, ty: DataType, value: Option<Value>, ctx: Context) -> Evaluated {
        if ty == DataType::Error {
            return Self::poison();
        }
        let value = value.map(|value| match &value {
            Value::Int(bits, own) if ctx.width.is_some() => {
                let sign = ctx.sign.unwrap_or(*own);
                Value::Int(
                    bits.resized(ctx.width.unwrap_or(0).max(bits.width()), sign),
                    sign,
                )
            }
            Value::Str(bytes) if ctx.width.is_some() => integral_leaf(
                Value::byte_string_bits(bytes),
                bytes.len() as u32 * 8,
                Sign::Unsigned,
                ctx,
            ),
            Value::Real(_) | Value::Str(_) => value,
            Value::Array(_) | Value::Struct(_) | Value::Assoc(_) => value,
            Value::Int(_, _) => value,
        });
        Evaluated::new(ty, value)
    }

    /// One select of a path, of a concatenation or of a replication: `[i]`,
    /// `[msb:lsb]`, `[base+:width]` or `[base-:width]` (IEEE 1364-2005
    /// §5.2.1; IEEE 1800-2017 §11.5.1), the element of an unpacked array
    /// that `[i]` names and the last element a queue's `[$]` names (§7.10.1),
    /// the byte of a string that `[i]` names (§6.16), or the member a name
    /// after a value selects.
    pub(crate) fn select(
        &mut self,
        ty: &DataType,
        value: Option<Value>,
        select: &SyntaxNode,
        want: bool,
    ) -> Evaluated {
        self.select_of(ty, value, &mut None, select, want, None)
    }

    /// [`Self::select`] of the value a name holds. An index that pops the
    /// queue the name holds, as `q[q.pop_front()]`, is read before the
    /// element is chosen, so the element is chosen from what the queue holds
    /// after the pop, not from the value read before the index (IEEE
    /// 1800-2017 §7.10.2, §11.3.6). `holder` names the variable to read again.
    fn select_of(
        &mut self,
        ty: &DataType,
        value: Option<Value>,
        holder: &mut Option<ReadPath<'_>>,
        select: &SyntaxNode,
        want: bool,
        write_at: Option<TextRange>,
    ) -> Evaluated {
        // A name after a string, an enum value or an array is a method of
        // it, as `e.next` is (IEEE 1800-2017 §6.16, §6.19.5, §7.5.3, §7.10.2).
        if select.kind() == SyntaxKind::PATH_NAME
            && matches!(
                ty,
                DataType::String | DataType::Enum(_) | DataType::Array(_)
            )
        {
            if let Some(at) = write_at {
                return self.error(at, "the assignment target shall be a variable");
            }
            *holder = None;
            return self.named_method(ty, value, select, want);
        }
        let selected = if select.kind() == SyntaxKind::PATH_NAME {
            self.member_selection(ty, select)
        } else {
            self.selection(ty, select, want)
        };
        let selected = match selected {
            Ok(selected) => selected,
            Err(reported) => return reported,
        };
        if let Some(at) = write_at.filter(|_| matches!(selected, Selected::Slice(..))) {
            return self.error(at, "the assignment target shall be a variable");
        }
        let value = match holder {
            Some(path) if contains_call(select) => {
                let receiver = path.read(self);
                if receiver.ty == DataType::Error {
                    return receiver;
                }
                receiver.value
            }
            _ => value,
        };
        let result = selected.read(self, ty, value, want, select.text_range());
        if matches!(selected, Selected::Slice(..)) {
            // A slice produces an independent queue.
            *holder = None;
        } else if let Some(path) = holder {
            path.steps.push((selected, select.text_range()));
        }
        result
    }

    /// A bound of a slice of a queue (IEEE 1800-2017 §7.10.1): `$` is the
    /// index of the last element, and any other bound is a constant index
    /// read as the index of an element is. Where a value is read, a bound
    /// that is not known is an error at the bound.
    fn slice_bound(&mut self, expr: &SyntaxNode, want: bool) -> Result<Bound, Evaluated> {
        if last_index(expr).is_some() {
            return Ok(Bound::Last);
        }
        if let Some(dollar) = dollar_operand(expr) {
            return Err(self.unsupported(dollar, "`$` as an expression"));
        }
        match self.index_element_for(&SyntaxElement::Node(expr.clone()), want) {
            Ok(Index::Known { number }) | Err(number) => Ok(Bound::Known(number)),
            Ok(Index::Unknown) if !want => Ok(Bound::Unknown),
            Ok(Index::Unknown) => Err(self.error(
                expr.text_range(),
                "a bound of a slice of a queue shall be a known integer",
            )),
            Ok(Index::Broken) => Err(Self::poison()),
        }
    }

    /// What a select of a value of type `ty` takes. `Err` carries the error
    /// a select reports; a type that is none stands for a read that
    /// reported already.
    pub(crate) fn selection(
        &mut self,
        ty: &DataType,
        select: &SyntaxNode,
        want: bool,
    ) -> Result<Selected, Evaluated> {
        if *ty == DataType::Error {
            return Err(Self::poison());
        }
        let exprs: Vec<SyntaxNode> = ast::exprs(select).collect();
        let operator = select
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .find(|token| {
                matches!(
                    token.kind(),
                    SyntaxKind::PLUS_COLON | SyntaxKind::DASH_COLON
                )
            })
            .map(|token| token.kind());
        if let Some(array) = ty.array() {
            if self.in_type_reference
                && !matches!(array.dims.first(), Some(ArrayDimension::Fixed(_)))
            {
                return Err(self.error(
                    select.text_range(),
                    "a type reference shall not select an element of a dynamic object",
                ));
            }
            // `$` names the last element of a queue and of no other array
            // (IEEE 1800-2017 §7.10.1).
            let last = (exprs.len() == 1 && operator.is_none())
                .then(|| last_index(&exprs[0]))
                .flatten();
            if let Some(dollar) = last {
                if !matches!(array.dims.first(), Some(ArrayDimension::Queue { .. })) {
                    return Err(self.error(
                        dollar,
                        format!(
                            "`$` selects the last element of a queue, and `{ty}` is not a queue"
                        ),
                    ));
                }
                return Ok(Selected::Last);
            }
            if exprs.len() != 1 || operator.is_some() {
                // A queue also has a slice `q[lo:hi]` (§7.10.1), of no
                // other array.
                if let ([low, high], None) = (exprs.as_slice(), operator) {
                    if matches!(array.dims.first(), Some(ArrayDimension::Queue { .. })) {
                        let low = self.slice_bound(low, want)?;
                        let high = self.slice_bound(high, want)?;
                        return Ok(Selected::Slice(low, high));
                    }
                }
                return Err(self.error(
                    select.text_range(),
                    "an element of an array is selected by one index",
                ));
            }
            // The key of an associative array is read in the index type of
            // a declared one and on its own for the wildcard `*` (IEEE
            // 1800-2017 §7.8).
            if matches!(
                array.dims.first(),
                Some(ArrayDimension::Any | ArrayDimension::Associative(_))
            ) {
                return self
                    .assoc_key(&exprs[0], array, want, false)
                    .map(Selected::Key);
            }
            // The position is in the declared range, from its left bound; a
            // dynamic array or a queue is indexed from 0, and whether it
            // holds an element there is read from its value (IEEE 1800-2017
            // §7.5.1, §7.10.1).
            if let Some(dollar) = dollar_operand(&exprs[0]) {
                return Err(self.unsupported(dollar, "`$` as an expression"));
            }
            let position = match self.index_for(&exprs[0], want) {
                Index::Known { number } => match array.dims.first() {
                    Some(ArrayDimension::Fixed(range)) => range.position(number),
                    Some(ArrayDimension::Dynamic | ArrayDimension::Queue { .. }) => {
                        usize::try_from(number).ok()
                    }
                    _ => None,
                },
                Index::Unknown => None,
                Index::Broken => return Err(Self::poison()),
            };
            return Ok(Selected::Element(position));
        }
        if *ty == DataType::String {
            // `Str[index]` returns a byte, the ASCII code at the index, and 0
            // outside the string, as `getc` does (IEEE 1800-2017 §6.16,
            // Table 6-9). A string has no other select.
            if exprs.len() != 1 || operator.is_some() {
                return Err(self.error(select.text_range(), "`string` has no bits to select"));
            }
            let index = match self.string_index_for(&exprs[0], want) {
                Index::Known { number } => Some(number),
                Index::Unknown => None,
                Index::Broken => return Err(Self::poison()),
            };
            return Ok(Selected::StringByte(index));
        }
        if ty.bit_width().is_none() {
            return Err(self.error(select.text_range(), format!("`{ty}` has no bits to select")));
        }
        let layout = PackedLayout::of(ty);
        // A select of a packed array counts elements of its first dimension
        // (IEEE 1800-2017 §7.4.6), whatever its element type.
        let packed_array = !layout.bits;
        let (lsb, slice) = match (exprs.as_slice(), operator) {
            ([index], None) => match self.index_for(index, want) {
                Index::Known { number } => (Some(layout.offset(number)), None),
                Index::Unknown => (None, None),
                Index::Broken => return Err(Self::poison()),
            },
            ([msb, lsb], None) => match (self.index(msb), self.index(lsb)) {
                (Index::Known { number: msb, .. }, Index::Known { number: lsb, .. }) => {
                    // The bounds run in the direction the dimension was declared.
                    let wrong_way = if layout.range.is_ascending() {
                        msb > lsb
                    } else {
                        msb < lsb
                    };
                    if wrong_way {
                        return Err(self.error(
                            select.text_range(),
                            "the left bound of a part-select is on the wrong side of its right bound for the declared direction",
                        ));
                    }
                    (Some(layout.offset(lsb)), Some(Range::new(msb, lsb)))
                }
                (first, second) if first == Index::Broken || second == Index::Broken => {
                    return Err(Self::poison());
                }
                _ => {
                    return Err(self.error(
                        select.text_range(),
                        "the bounds of a part-select shall be constant",
                    ));
                }
            },
            ([base, len], Some(kind)) => {
                let width = match self.index(len) {
                    Index::Known { number } if number > 0 => number,
                    Index::Known { .. } => {
                        return Err(self.error(
                            select.text_range(),
                            "the width of an indexed part-select shall be positive",
                        ));
                    }
                    Index::Unknown => {
                        return Err(self.error(
                            select.text_range(),
                            "the width of an indexed part-select shall be constant",
                        ));
                    }
                    Index::Broken => return Err(Self::poison()),
                };
                let span = width - 1;
                let plus = kind == SyntaxKind::PLUS_COLON;
                // A constant base fixes the type bounds of a packed array's slice.
                // A variable base moves the selected bits within a fixed type.
                let fixed_base = if packed_array {
                    self.constant_slice_base(base)?
                } else {
                    None
                };
                let index = match fixed_base {
                    Some(number) => Index::Known { number },
                    None => self.index_for(base, want),
                };
                let lsb = match index {
                    Index::Known { number } => {
                        let offset = layout.offset(number);
                        Some(if plus == layout.range.is_ascending() {
                            offset.saturating_sub(
                                span.saturating_mul(i128::from(layout.element_width)),
                            )
                        } else {
                            offset
                        })
                    }
                    Index::Unknown => None,
                    Index::Broken => return Err(Self::poison()),
                };
                (lsb, Some(layout.indexed_range(fixed_base, span, plus)))
            }
            _ => {
                return Err(self.error(
                    select.text_range(),
                    "a select is `[index]`, `[msb:lsb]`, `[base+:width]` or `[base-:width]`",
                ));
            }
        };
        let elements = slice.map_or(1, |range| range.width());
        let width = elements.saturating_mul(layout.element_width);
        if checked_width(width, "the select").is_err() {
            return Err(self.error(select.text_range(), "the select is too wide"));
        }
        let selected_type = layout.selected(slice);
        // A bit outside the declared range, and every bit of an unknown
        // index, reads the default of the base's bits: `0` where the base is
        // two-state and `x` where it is four-state (IEEE 1800-2017 §11.5.1).
        let selection = Selection {
            lsb,
            width,
            sign: selected_type.sign().unwrap_or_default(),
            two_state: ty.is_two_state(),
        };
        Ok(Selected::Bits(selection, selected_type))
    }

    /// The key an index of the associative array `array` names, read where
    /// the select is (IEEE 1800-2017 §7.8): in the index type of a declared
    /// one, as an assignment converts it, and on its own for the wildcard
    /// `*`, where it shall be an integral value. A key of an assignment
    /// pattern is a constant, read in the declaration-time scope with its
    /// value whatever is asked of the pattern. `None` for a key that is
    /// not known, which names no entry. `Err` carries the diagnostic a
    /// select reports.
    pub(super) fn assoc_key(
        &mut self,
        expr: &SyntaxNode,
        array: &ArrayType,
        want: bool,
        constant: bool,
    ) -> Result<Option<Value>, Evaluated> {
        let range = expr.text_range();
        let errors = self.diags.error_count();
        let value = match array.dims.first() {
            Some(ArrayDimension::Associative(index)) => {
                let index = (**index).clone();
                let evaluated = self.key_value(expr, Context::of_target(&index), want, constant);
                if evaluated.ty == DataType::Error {
                    return Err(Self::poison());
                }
                if evaluated.incompatible_assignment(&index, want) {
                    self.cannot_take(range, expr.text(), &evaluated.ty, &index);
                    return Err(Self::poison());
                }
                evaluated.value.map(|value| value.convert_to(&index))
            }
            Some(ArrayDimension::Any) => {
                let evaluated = self.key_value(expr, SELF, want, constant);
                if evaluated.ty == DataType::Error {
                    return Err(Self::poison());
                }
                if !evaluated.ty.is_integral() {
                    return Err(self.error(
                        range,
                        format!(
                            "the index of an associative array with the index type `*` shall be \
                             an integral value, not a `{}`",
                            evaluated.ty
                        ),
                    ));
                }
                evaluated.value
            }
            _ => return Err(Self::poison()),
        };
        // A read that failed has no key value. Only a successfully read
        // X/Z key selects the element default or makes a write a no-op.
        if want && value.is_none() {
            return Err(self.missing_assoc_key(range, errors));
        }
        Ok(value.filter(|value| !value.is_unknown()))
    }

    /// The value of a key of an associative array: a constant of the scope,
    /// read for its value, when `constant` is set, as the key of an entry
    /// of an assignment pattern is (§10.9); else in the scope and with the
    /// value `want` asks for, as an index is.
    fn key_value(
        &mut self,
        expr: &SyntaxNode,
        ctx: Context,
        want: bool,
        constant: bool,
    ) -> Evaluated {
        if constant {
            self.in_scope(self.constant_scope)
                .value_of_node(expr, ctx, true)
        } else {
            self.value_of_node(expr, ctx, want)
        }
    }

    /// Preserve a key expression's diagnostic, or report the missing constant
    /// at the index when the expression supplied only a type.
    pub(super) fn missing_assoc_key(
        &mut self,
        range: TextRange,
        errors_before: usize,
    ) -> Evaluated {
        if self.diags.error_count() == errors_before {
            self.diags.error(
                range,
                "the index of an associative array has no constant value",
            );
        }
        Self::poison()
    }

    /// An indexed slice allows a variable base. Try its declaration-time value
    /// for the result type, even when only typing a query such as `$left`.
    /// The caller checks a nonconstant base in the normal expression scope.
    fn constant_slice_base(&mut self, base: &SyntaxNode) -> Result<Option<i128>, Evaluated> {
        let index = self.probe_constant(|probe| probe.index_for(base, true))?;
        Ok(match index {
            Some(Index::Known { number }) => Some(number),
            _ => None,
        })
    }

    /// Try a declaration-time value when the type of an expression depends
    /// on whether it is constant. Only a runtime read permits a fallback.
    pub(super) fn probe_constant<T>(
        &mut self,
        read: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> Result<Option<T>, Evaluated> {
        let mut diagnostics = Diagnostics::new();
        let mut probe = self.in_constant_scope();
        probe.probing_constant = true;
        probe.diags = &mut diagnostics;
        let result = read(&mut probe);
        if diagnostics.failed_constant_probe() {
            self.diags.extend(diagnostics);
            return Err(Self::poison());
        }
        Ok(diagnostics.is_empty().then_some(result))
    }
}

/// How the first packed dimension of an integral type is laid out in its
/// bits: the declared range, the element of one index, and what follows.
struct PackedLayout {
    range: Range,
    /// The type of one index of the first dimension: a vector's element,
    /// unsigned, or the element a packed array repeats.
    element: DataType,
    rest: Vec<Range>,
    /// The bits one index of the first dimension selects.
    element_width: u32,
    /// Whether the dimension repeats plain bits, whose part-selects take the
    /// zero-based bit range of a vector.
    bits: bool,
}

impl PackedLayout {
    fn of(ty: &DataType) -> Self {
        let (element, dims, bits) = match ty {
            DataType::Vector(vector) => (
                DataType::Vector(VectorType {
                    element: vector.element,
                    sign: Sign::Unsigned,
                    dims: Vec::new(),
                }),
                &vector.dims,
                true,
            ),
            // A packed array repeats its element over each of its
            // dimensions, before the element's own (IEEE 1800-2017 §7.4.1).
            DataType::PackedArray(array) => ((*array.element).clone(), &array.dims, false),
            // Other integral types keep their flat bit-select layout.
            _ => return Self::of_bits(ty),
        };
        let Some((range, rest)) = dims.split_first() else {
            return Self::of_bits(ty);
        };
        let inner = rest
            .iter()
            .fold(element.bit_width().unwrap_or(0), |bits, dim| {
                bits.saturating_mul(dim.width())
            });
        Self {
            range: *range,
            element,
            rest: rest.to_vec(),
            element_width: inner,
            bits,
        }
    }

    /// The layout of a type with no packed dimension of its own: one bit to
    /// an index, over `[width-1:0]`.
    fn of_bits(ty: &DataType) -> Self {
        Self {
            range: Range::new(i128::from(ty.bit_width().unwrap_or(1).max(1)) - 1, 0),
            element: if ty.is_two_state() {
                DataType::bit()
            } else {
                DataType::logic()
            },
            rest: Vec::new(),
            element_width: 1,
            bits: true,
        }
    }

    /// Bounds of a slice in the declared direction. A variable position
    /// keeps the right bound of the declared dimension (IEEE 1800-2017 §7.4.6).
    fn indexed_range(&self, base: Option<i128>, span: i128, plus: bool) -> Range {
        let ascending = self.range.is_ascending();
        let (bound, is_low) = match base {
            Some(base) => (base, plus),
            None => (self.range.right, !ascending),
        };
        // Keep the full width even when an out-of-range endpoint exceeds i128.
        let low = if is_low {
            bound.min(i128::MAX - span)
        } else {
            bound.saturating_sub(span)
        };
        let high = low + span;
        if ascending {
            Range::new(low, high)
        } else {
            Range::new(high, low)
        }
    }

    /// An index removes the first dimension. A slice of a packed array
    /// retains it, even for a single element (IEEE 1800-2017 §7.4.6).
    fn selected(self, slice: Option<Range>) -> DataType {
        let mut dims = self.rest;
        match self.element {
            DataType::Vector(mut vector) if self.bits => {
                // Vector part-selects use the existing zero-based bit range.
                if let Some(range) = slice.filter(|range| range.width() > 1) {
                    dims.insert(0, Range::new(i128::from(range.width()) - 1, 0));
                }
                vector.dims = dims;
                DataType::Vector(vector)
            }
            element => {
                if let Some(range) = slice {
                    dims.insert(0, range);
                }
                if dims.is_empty() {
                    element
                } else {
                    DataType::PackedArray(PackedArrayType {
                        element: Box::new(element),
                        sign: Sign::Unsigned,
                        dims,
                    })
                }
            }
        }
    }

    /// Storage position of the least significant bit of an element.
    fn offset(&self, index: i128) -> i128 {
        let position = if self.range.is_ascending() {
            self.range.right.saturating_sub(index)
        } else {
            index.saturating_sub(self.range.right)
        };
        position.saturating_mul(i128::from(self.element_width))
    }
}

/// An integral value read in a context.
fn integral_leaf(bits: Vec4, own_width: u32, own_sign: Sign, ctx: Context) -> Value {
    let width = ctx.width.unwrap_or(own_width).max(own_width);
    let sign = ctx.sign.unwrap_or(own_sign);
    Value::Int(bits.resized(width, sign), sign)
}

/// The operands of an expression node: every child that is a node or a
/// string literal. An operator's node holds its operands, its operator
/// token and its punctuation; these are the operands alone.
pub(crate) fn operands(node: &SyntaxNode) -> Vec<SyntaxElement> {
    node.children_with_tokens()
        .filter(|element| match element {
            SyntaxElement::Node(node) => node.kind() != SyntaxKind::ATTRIBUTE,
            SyntaxElement::Token(token) => token.kind() == SyntaxKind::STRING,
        })
        .collect()
}
