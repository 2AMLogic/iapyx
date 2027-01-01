//! The reduction methods of an unpacked array, `sum`, `product`, `and`,
//! `or` and `xor`, and the iterator of their `with` clause (IEEE 1800-2017
//! §7.12, §7.12.3, §7.12.4).
//!
//! A reduction combines the elements of a fixed-size array, a dynamic
//! array, a queue or an associative array into one value: the elements
//! themselves, in the type of the element, or what the expression of a
//! `with` clause gives for each, in the type of that expression. The
//! expression is self-determined, so `a.sum with (int'(item))` keeps the
//! carries `a.sum` drops. An associative array gives the entries it stores,
//! in the order of their keys, and never the value of its `default`.
//!
//! The iterator, `item` where the call names none, stands for an element
//! inside the `with` clause alone, and `index` of it for the index of that
//! element. It is a name above the scope of the call ([`LocalNames`]), so a
//! clause inside a clause hides or reads the iterator around it.
//!
//! The iterator holds a copy of its element ([`IteratorElement`](crate::typing::IteratorElement)). A pop of
//! a queue or a key iterator of an associative array written in the clause
//! writes the copy: what the clause reads after it sees the write, the next
//! element starts from its own value, and the array is as it was. §7.12
//! says that such a side effect may give unpredictable results and names
//! none, and the copy is what the pinned Verilator gives.

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, TextRange};
use iapyx_value::Sign;

use crate::typing::data_type::{ArrayDimension, ArrayType, DataType};
use crate::typing::evaluator::{Evaluated, Evaluator, SELF};
use crate::typing::expr::{value_selections, whole_expression};
use crate::typing::methods::{
    compare_assoc_keys, dotted_method_name, optional_predicate_method, predicate_locator, Method,
    MethodCall,
};
use crate::typing::operators::Operand;
use crate::typing::scope::{identifier_key, Binding, IteratorIndex, LocalNames};
use crate::typing::value::Value;

/// A reduction method of an unpacked array (IEEE 1800-2017 §7.12.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reduction {
    Sum,
    Product,
    And,
    Or,
    Xor,
}

impl Reduction {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "sum" => Self::Sum,
            "product" => Self::Product,
            "and" => Self::And,
            "or" => Self::Or,
            "xor" => Self::Xor,
            _ => return None,
        })
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Sum => "sum",
            Self::Product => "product",
            Self::And => "and",
            Self::Or => "or",
            Self::Xor => "xor",
        }
    }

    /// The binary operator the method puts between the values it combines.
    fn operator(self) -> SyntaxKind {
        match self {
            Self::Sum => SyntaxKind::PLUS,
            Self::Product => SyntaxKind::STAR,
            Self::And => SyntaxKind::AMP,
            Self::Or => SyntaxKind::PIPE,
            Self::Xor => SyntaxKind::CARET,
        }
    }

    /// What the method combines: the operation shall be defined for the type
    /// (§7.12.3), and a bitwise one is for integral operands alone (§11.4.8).
    fn operands(self) -> &'static str {
        match self {
            Self::Sum | Self::Product => "integral or real values",
            Self::And | Self::Or | Self::Xor => "integral values",
        }
    }

    fn combines(self, ty: &DataType) -> bool {
        ty.is_integral() || (ty.is_real() && matches!(self, Self::Sum | Self::Product))
    }
}

/// The `with (expression)` of an array method, and the iterator it reads
/// (IEEE 1800-2017 §7.12): the one identifier among the arguments of the
/// call, or `item` where the call has none.
pub(crate) struct IteratorClause {
    /// The name as names are compared.
    pub(crate) name: String,
    /// Where the argument declares it, `None` for `item`.
    pub(crate) declared: Option<TextRange>,
    pub(crate) expression: SyntaxNode,
}

/// A conditional at the top level of a projection has its own expression
/// kind. A constraint block has no expression among its direct children.
fn clause_expression(clause: &SyntaxNode) -> Option<SyntaxNode> {
    ast::exprs(clause).next()
}

impl IteratorClause {
    /// The default iterator or the one identifier supplied by the call.
    pub(super) fn of(expression: SyntaxNode, arguments: Option<&ast::ArgList>) -> Option<Self> {
        let written: Vec<_> = arguments.iter().flat_map(|list| list.args()).collect();
        let (name, declared) = match written.as_slice() {
            _ if arguments.is_some_and(ast::ArgList::has_trailing_comma) => return None,
            [] => ("item".to_owned(), None),
            [argument] => {
                let name = identifier(argument)?;
                let text = identifier_key(name.first_token_text()?).to_owned();
                (text, Some(name.text_range()))
            }
            _ => return None,
        };
        Some(Self {
            name,
            declared,
            expression,
        })
    }

    /// The clause of `call`, a [`SyntaxKind::CALL`] or a
    /// [`SyntaxKind::MEMBER_EXPR`].
    pub(crate) fn of_call(call: &SyntaxNode) -> Option<Self> {
        let expression = iterator_expression(call)?;
        let arguments = call
            .child_node(SyntaxKind::ARG_LIST)
            .and_then(ast::ArgList::cast);
        Self::of(expression, arguments.as_ref())
    }

    /// The element and its index, with just their types when checking a clause.
    fn bindings(&self, array: &ArrayType, at: Option<(Value, Value)>) -> LocalNames {
        let (key, element) = at.unzip();
        let key_type = match array.dims.first() {
            Some(ArrayDimension::Any) => None,
            Some(ArrayDimension::Associative(index)) => Some((**index).clone()),
            _ => Some(DataType::int()),
        };
        let index = IteratorIndex {
            binding: key_type.map(|ty| Binding::Value { ty, value: key }),
            dimensions: array.dimension_count(),
        };
        let element = Binding::Value {
            ty: array.element_type(),
            value: element,
        };
        LocalNames::iterator(&self.name, element, index)
    }
}

/// Only a dotted array manipulation method binds an iterator (§7.12).
/// Recognize the method before checking its arguments so that a malformed
/// declaration still gets the method's own diagnostic.
pub(super) fn iterator_expression(call: &SyntaxNode) -> Option<SyntaxNode> {
    let clause = call.child_node(SyntaxKind::WITH_CLAUSE)?;
    let name = match call.kind() {
        SyntaxKind::CALL => {
            let callee = ast::Call::from_syntax(call.clone()).callee()?;
            dotted_method_name(&callee)?
        }
        SyntaxKind::MEMBER_EXPR => call.child_node(SyntaxKind::PATH_NAME)?,
        _ => return None,
    };
    let method = identifier_key(name.first_token_text()?);
    if !optional_predicate_method(method) && !predicate_locator(method) {
        return None;
    }
    clause_expression(&clause)
}

/// The children of `node` that read names of the scope it is written in. The
/// argument that declares the iterator of an array method and the `with`
/// clause that reads it are left out: the call is read whole, with the
/// iterator in scope.
pub(crate) fn children_in_scope(node: &SyntaxNode) -> impl Iterator<Item = SyntaxNode> {
    let iterates = iterator_expression(node).is_some();
    node.children().filter(move |child| {
        !(iterates && matches!(child.kind(), SyntaxKind::ARG_LIST | SyntaxKind::WITH_CLAUSE))
    })
}

/// The identifier `argument` is, when it is one and nothing more.
fn identifier(argument: &ast::Arg) -> Option<SyntaxNode> {
    if argument.name().is_some() {
        return None;
    }
    let ast::Expr::Node(ast::ExprKind::Path(path)) = argument.expr()? else {
        return None;
    };
    let mut parts = path
        .syntax()
        .children_with_tokens()
        .filter(|part| !part.is_trivia());
    let (only, None) = (parts.next()?.into_node()?, parts.next()) else {
        return None;
    };
    matches!(
        only.first_token()?.kind(),
        SyntaxKind::IDENT | SyntaxKind::ESCAPED_IDENT
    )
    .then_some(only)
}

/// The elements `value` of type `array` holds, in the order of their
/// indices, each with its index in the first dimension (§7.12.4): an `int`,
/// or the key of an entry of an associative array.
fn elements(array: &ArrayType, value: Value) -> Vec<(Value, Value)> {
    match value {
        Value::Array(elements) => elements
            .into_iter()
            .enumerate()
            .map(|(position, element)| {
                let index = match array.dims.first() {
                    Some(ArrayDimension::Fixed(range)) => range.index_at(position),
                    _ => None,
                };
                let index = index.unwrap_or(position as i128);
                (Value::int(index, 32, Sign::Signed), element)
            })
            .collect(),
        Value::Assoc(mut entries, _) => {
            let sign = array.key_sign();
            entries.sort_by(|(first, _), (second, _)| compare_assoc_keys(first, second, sign));
            entries
        }
        _ => Vec::new(),
    }
}

/// What a reduction of no element gives: zero, in its type. IEEE 1800-2017
/// §7.12.3 names no value, and this is the pinned Verilator's for every
/// method, `product` and `and` included.
fn empty(ty: &DataType) -> Value {
    match ty.bit_width() {
        Some(width) => Value::int(0, width, ty.sign().unwrap_or_default()),
        None => Value::Real(0.0),
    }
}

impl Evaluator<'_> {
    /// The value of `method` called on `receiver` at `name` (IEEE 1800-2017
    /// §7.12.3): its elements, or what the `with` clause of `call` gives for
    /// each, combined from the first on. The call is checked whether or not
    /// a value is read.
    pub(super) fn reduce(
        &mut self,
        receiver: Evaluated,
        method: Reduction,
        name: &SyntaxNode,
        call: &MethodCall<'_>,
        want: bool,
    ) -> Evaluated {
        let clause = match self.reduction_clause(method, &receiver.ty, call) {
            Ok(clause) => clause,
            Err(reported) => return reported,
        };
        let Some(array) = receiver.ty.array() else {
            return Self::poison();
        };
        let (ty, at) = match &clause {
            None => (array.element_type(), name.text_range()),
            Some(clause) => (
                self.projected(array, clause, None).ty,
                clause.expression.text_range(),
            ),
        };
        if ty == DataType::Error {
            return Self::poison();
        }
        if !method.combines(&ty) {
            return self.error(
                at,
                format!(
                    "the `{}` method combines {}, and a value of type `{ty}` is not one",
                    method.name(),
                    method.operands()
                ),
            );
        }
        let Some(value) = receiver.value.filter(|_| want) else {
            return Evaluated::new(ty, None);
        };
        let mut result: Option<Value> = None;
        for (index, element) in elements(array, value) {
            let operand = match &clause {
                None => element,
                Some(clause) => {
                    let what = format!("the `with` clause of `{}`", method.name());
                    if !self.spend_step(at, &what) {
                        return Self::poison();
                    }
                    let read = self.projected(array, clause, Some((index, element)));
                    if read.ty == DataType::Error {
                        return read;
                    }
                    let Some(value) = read.value else {
                        return Evaluated::new(ty, None);
                    };
                    value.convert_to(&ty)
                }
            };
            let Some(left) = result else {
                result = Some(operand);
                continue;
            };
            let combined = self.arithmetic(
                method.operator(),
                Operand::Value(&ty, Some(&left), at),
                Operand::Value(&ty, Some(&operand), at),
                SELF,
                true,
            );
            let Some(value) = combined.value else {
                return Self::poison();
            };
            result = Some(value.convert_to(&ty));
        }
        // With no elements the projection was typed but never evaluated.
        // Check its callees as in an untaken conditional arm (§13.4.3).
        if let (None, Some(clause)) = (&result, &clause) {
            let names = clause.bindings(array, None);
            let expression = SyntaxElement::Node(clause.expression.clone());
            if !self.with_local_names(&names, |inner| inner.check_untaken_expression(&expression)) {
                return Self::poison();
            }
        }
        let value = result.unwrap_or_else(|| empty(&ty));
        Evaluated::new(ty, Some(value))
    }

    /// The `with` clause of a call of `method`, with its iterator (IEEE
    /// 1800-2017 §7.12, Annex A.8.2). `Err` after the diagnostic of an
    /// argument that declares no iterator: there is at most one, an
    /// identifier, and none without a clause.
    fn reduction_clause(
        &mut self,
        method: Reduction,
        receiver: &DataType,
        call: &MethodCall<'_>,
    ) -> Result<Option<IteratorClause>, Evaluated> {
        let name = method.name();
        let arguments = call.arguments();
        let trailing = call
            .args
            .as_ref()
            .is_some_and(ast::ArgList::has_trailing_comma);
        let only = match arguments.as_slice() {
            [argument] if !trailing && !argument.is_empty() => Some(argument.syntax()),
            _ => None,
        };
        let Some(clause) = call.with_clause() else {
            if let Some(argument) = only {
                return Err(self.error(
                    argument.text_range(),
                    format!(
                        "the argument of `{name}` names the iterator of a `with` clause, and \
                         this call has none"
                    ),
                ));
            }
            self.method_argument_count(Method::Reduction(method), receiver, call)?;
            return Ok(None);
        };
        let Some(expression) = clause_expression(&clause) else {
            return Err(self.error(
                clause.text_range(),
                format!("the `with` clause of `{name}` holds an expression in parentheses"),
            ));
        };
        if let Some(found) = IteratorClause::of(expression, call.args.as_ref()) {
            return Ok(Some(found));
        }
        if let Some(argument) = only {
            return Err(self.error(
                argument.text_range(),
                format!(
                    "the argument of `{name}` names the iterator of its `with` clause, and \
                     shall be an identifier"
                ),
            ));
        }
        let count = arguments.len() + usize::from(trailing);
        Err(self.error(
            call.node.text_range(),
            format!("the `{name}` method takes one iterator argument at most, not {count}"),
        ))
    }

    /// The expression of `clause` read for one element of `array`, `at` with
    /// its index, or for its type alone where that is `None`.
    fn projected(
        &mut self,
        array: &ArrayType,
        clause: &IteratorClause,
        at: Option<(Value, Value)>,
    ) -> Evaluated {
        let want = at.is_some();
        let names = clause.bindings(array, at);
        self.with_local_names(&names, |inner| {
            // What a mixed `inside` selector keeps of a read holds for one
            // element, and the next one reads the same expression.
            inner.selector_reads = None;
            inner.value_of_node(&clause.expression, SELF, want)
        })
    }

    /// Whether `target` starts with the `index` of an iterator, `v.index`,
    /// which is a value and no variable for a method to write (IEEE
    /// 1800-2017 §7.12.4). The iterator itself is one: it holds a copy of
    /// its element ([`IteratorElement`](crate::typing::IteratorElement)).
    pub(super) fn names_iterator_index(&self, target: &ast::PathExpr) -> bool {
        let iterates = target
            .name()
            .is_some_and(|name| self.scope.iterator_index(name).is_some());
        let first = value_selections(target.syntax(), 1).next();
        iterates
            && first.and_then(Result::ok).is_some_and(|member| {
                member.kind() == SyntaxKind::PATH_NAME
                    && member.first_token_text().map(identifier_key) == Some("index")
            })
    }

    fn no_iterator_index(&mut self, at: TextRange) -> Evaluated {
        self.error(
            at,
            "the iterator of an associative array with the wildcard index type `*` has no \
             `index`: its keys have no one type",
        )
    }

    /// `v.index()` and `v.index(1)` of an iterator `v`, `None` for any other
    /// callee (IEEE 1800-2017 §7.12.4). A bare `v.index` is read as the
    /// first member selection in `resolve_path`.
    pub(super) fn iterator_index_call(
        &mut self,
        call: &ast::Call,
        callee: &ast::PathExpr,
        want: bool,
    ) -> Option<Evaluated> {
        let name = callee.name()?;
        self.scope.iterator_index(name)?;
        // Like a bare index, a call selects a member of a value. Keep the
        // separator so `::` is diagnosed at the qualifier.
        let mut steps = value_selections(callee.syntax(), 1);
        let member = match steps.next()? {
            Ok(member) => member,
            Err((at, message)) => return Some(self.error(at, message)),
        };
        if member.kind() != SyntaxKind::PATH_NAME || steps.next().is_some() {
            return None;
        }
        self.index_of_iterator(name, &member, &MethodCall::from(call), want)
    }

    /// `index` after a parenthesized iterator, `(v).index`.
    pub(super) fn iterator_index_member(
        &mut self,
        receiver: &ast::Expr,
        member: &SyntaxNode,
        call: &MethodCall<'_>,
        want: bool,
    ) -> Option<Evaluated> {
        let path = whole_expression::<ast::PathExpr>(receiver.node()?)?;
        let [name] = path
            .syntax()
            .children()
            .collect::<Vec<_>>()
            .try_into()
            .ok()?;
        self.index_of_iterator(name.first_token_text()?, member, call, want)
    }

    /// The index of the element the iterator `name` stands for, in the
    /// dimension the argument of `call` gives, 1 where it gives none (IEEE
    /// 1800-2017 §7.12.4). The iterator stands for an element of the first
    /// dimension, as the nested `m.sum with (item.sum with (item))` of
    /// §7.12.3 reads it, so a later one has no index to give.
    pub(super) fn index_of_iterator(
        &mut self,
        name: &str,
        member: &SyntaxNode,
        call: &MethodCall<'_>,
        want: bool,
    ) -> Option<Evaluated> {
        if identifier_key(member.first_token_text()?) != "index" {
            return None;
        }
        let IteratorIndex {
            binding,
            dimensions,
        } = self.scope.iterator_index(name)?.clone();
        let Some(Binding::Value { ty, value }) = binding else {
            return Some(self.no_iterator_index(member.text_range()));
        };
        if let Some(clause) = call.with_clause() {
            return Some(self.error(
                clause.text_range(),
                "`index` does not accept a `with` clause",
            ));
        }
        let arguments = call.arguments();
        let count = arguments.len()
            + usize::from(
                call.args
                    .as_ref()
                    .is_some_and(ast::ArgList::has_trailing_comma),
            );
        if count > 1 {
            return Some(self.error(
                call.node.text_range(),
                format!("the `index` of an iterator takes one dimension at most, not {count}"),
            ));
        }
        if let Some(argument) = arguments.first() {
            if let Err(reported) = self.iterator_dimension(argument, dimensions) {
                return Some(reported);
            }
        }
        Some(Evaluated::new(ty, value.filter(|_| want)))
    }

    /// Checks that the argument of `index` is the first of the `dimensions`
    /// of the array.
    fn iterator_dimension(
        &mut self,
        argument: &ast::Arg,
        dimensions: usize,
    ) -> Result<(), Evaluated> {
        let at = argument.syntax().text_range();
        if argument.name().is_some() {
            return Err(self.error(at, "the `index` of an iterator takes no named argument"));
        }
        let int = DataType::int();
        let Some(read) = self.probe_constant(|probe| {
            let read = probe.argument_typed(argument, &int, true);
            probe.only_value(read, at)
        })?
        else {
            return Err(self.unsupported(
                at,
                "a dimension of the `index` of an iterator that is no constant",
            ));
        };
        if read.ty == DataType::Error {
            return Err(Self::poison());
        }
        if read.incompatible_assignment(&int, true) {
            return Err(self.error(
                at,
                format!(
                    "the dimension of `index` is an `int`, and this is a value of type `{}`",
                    read.ty
                ),
            ));
        }
        let dimension = read
            .value
            .and_then(|value| value.convert_to(&int).to_i128());
        match dimension {
            Some(1) => Ok(()),
            // The clause steps through the first dimension alone, so the
            // element has no index in a later one: the iterator of a clause
            // on the element gives it, as in the example of §7.12.3.
            Some(later) if later > 1 && later <= dimensions as i128 => Err(self.error(
                at,
                format!(
                    "the `index` of an iterator gives the index of its element in the first \
                     dimension, the one the iterator steps through, and not in dimension \
                     {later}: the iterator of a `with` clause on the element gives that one \
                     (IEEE 1800-2017 §7.12.4)"
                ),
            )),
            _ => Err(self.error(
                at,
                format!(
                    "the array has {dimensions} unpacked dimension{}, and `index` takes one of \
                     them, counted from 1",
                    if dimensions == 1 { "" } else { "s" }
                ),
            )),
        }
    }
}
