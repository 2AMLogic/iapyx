//! The evaluator: the typing of an expression and the evaluation of a
//! constant one, in one walk over the syntax tree.
//!
//! An expression has a type by the rules of IEEE 1364-2005 §5.4.1 (Table
//! 5-22) and §5.5.1, and of IEEE 1800-2017 §11.6.1 (Table 11-21), §11.6.2
//! and §11.6.3: an integral type of a bit length and a signedness, or a
//! real, or a string. An operator's operands are of two kinds:
//!
//! * *context-determined* operands take the width of the expression they are
//!   in, which comes from the other operands and, at the top of an
//!   assignment, from the target: in `c = a + b` with a 16-bit `c`, `a` and
//!   `b` are extended to 16 bits before the operator runs;
//! * *self-determined* operands keep their own width: a shift's amount, a
//!   power's exponent, a conditional's condition, a comparison's operands and
//!   every operand of a concatenation.
//!
//! The signedness of an expression is the signedness of its context
//! determined operands together: signed when every one is signed, unsigned
//! when any one is unsigned (§5.5.1, §11.6.3). It is determined inside the
//! expression, by its own operands; an assignment's target takes no part in
//! it. The target gives its width, and the value is extended to that width
//! by the sign of the expression alone, then truncated (§5.4.1, §11.6.2):
//! measured on the pinned pair, a signed 8-bit `-1` assigned to a 16-bit
//! unsigned target is `16'hffff`.
//!
//! [`Evaluator::type_of`] gives the self-determined type of any expression;
//! [`Evaluator::evaluate`] gives the value of a constant one, converted to
//! its target's type. Names come from a [`Resolver`]; a construct iapyx does
//! not read yet is reported as unsupported with its source range.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::string::Undefined;
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
use iapyx_value::Sign;

use crate::typing::const_fn::CheckedBodyDeclarations;
use crate::typing::data_type::{DataType, Range};
use crate::typing::diagnostics::Diagnostics;
use crate::typing::expr::ReadPath;
use crate::typing::literal::MAX_WIDTH;
use crate::typing::methods::ArrayMethod;
use crate::typing::scope::{FunctionReturnTypes, Resolver};
use crate::typing::time::TimeScale;
use crate::typing::value::Value;

/// What an evaluation may spend before it stops and reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// How deeply an expression may nest. Each level is a recursive step
    /// with a frame of its own, so a deeper expression is reported rather
    /// than allowed to overflow the stack. The default is the parser's own
    /// limit of nested expressions, 200; a long chain of operators builds a
    /// tree as deep as it is long, past what that limit sees, and a driver
    /// on a thread with a larger stack may raise this.
    pub max_depth: u32,
    /// The scale of time of a scope that declares none; a [`Resolver`] that
    /// names one is obeyed instead.
    pub time_scale: TimeScale,
    /// How many statements the bodies of constant functions may run in all.
    /// Checking their `foreach` headers has a separate allowance of the same size,
    /// shared by all declarations checked in the evaluation.
    pub max_steps: u64,
    /// How deep constant functions may call constant functions.
    pub max_call_depth: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            max_depth: 200,
            time_scale: TimeScale::DEFAULT,
            max_steps: 1_000_000,
            max_call_depth: 64,
        }
    }
}

/// What one evaluation has spent, shared by the evaluators nested in it.
#[derive(Debug, Default)]
pub(crate) struct Spendings {
    pub(crate) depth: Cell<u32>,
    /// Whether this evaluation reported the depth limit already.
    pub(crate) depth_reported: Cell<bool>,
    pub(crate) steps: Cell<u64>,
    pub(super) declaration_steps: Cell<u64>,
    pub(crate) calls: Cell<u32>,
}

/// The width and the signedness an expression takes from its context.
/// `None` is a self-determined operand: it keeps what it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Context {
    pub width: Option<u32>,
    pub sign: Option<Sign>,
    /// Whether a replication with a count of zero is allowed: inside a
    /// concatenation with another operand (IEEE 1800-2017 §11.4.12).
    pub zero_replication: bool,
}

/// The context of a self-determined operand.
pub(crate) const SELF: Context = Context {
    width: None,
    sign: None,
    zero_replication: false,
};

impl Context {
    /// The context an assignment to a target of `ty` gives its right-hand
    /// side: the target's width when the target is integral, and nothing
    /// otherwise, since a real, a string or an aggregate has no width.
    pub(crate) fn of_target(ty: &DataType) -> Context {
        Context {
            width: ty.bit_width(),
            sign: None,
            zero_replication: false,
        }
    }
}

/// How the state of an expression's type reads where the expression stands
/// as an operand of another expression (IEEE 1800-2017 §6.11.2, §11.3.4,
/// §11.4.12). It decides whether an operator gives its result a two-state
/// type and whether a concatenation of such operands reads `0` or `x`
/// where a select leaves its vector (§11.5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OperandState {
    /// The element of the type: two-state for `bit`, `byte`, `shortint`,
    /// `int` and `longint`, four-state for the other integral types, and
    /// none for a real or a string.
    Typed,
    /// A number literal, which is of a four-state type whatever its digits
    /// (§5.7): two-state inside an operator when its value holds no unknown
    /// bit, and four-state standing as an operand of a concatenation.
    Literal,
    /// The state carried forward from operands by an operator or a signing
    /// cast.
    Computed(bool),
    /// A replication with a count of zero inside a concatenation: it has no
    /// bits, so the concatenation ignores it, its state as well as its
    /// width (IEEE 1800-2017 §11.4.12.1).
    Ignored,
}

/// What an expression is: its self-determined type, and its value when it
/// is constant and a value was asked for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Evaluated {
    pub ty: DataType,
    pub value: Option<Value>,
    /// Whether the expression is a type used where the standard takes one,
    /// as the argument of `$bits`.
    pub is_type: bool,
    /// How the state of the type reads where the expression stands as an
    /// operand.
    pub state: OperandState,
}

impl Evaluated {
    pub(crate) fn new(ty: DataType, value: Option<Value>) -> Self {
        Self {
            ty,
            value,
            is_type: false,
            state: OperandState::Typed,
        }
    }

    /// Records the state carried forward from the operands.
    pub(crate) fn computed(mut self, two_state: bool) -> Self {
        self.state = OperandState::Computed(two_state);
        self
    }

    /// Records that a concatenation ignores the expression: a replication
    /// with a count of zero, which leaves the state type of the vector to
    /// the operands that remain.
    pub(crate) fn ignored(mut self) -> Self {
        self.state = OperandState::Ignored;
        self
    }

    /// Whether the expression gives a two-state type to the result of the
    /// operator it stands in: by its state and its type, and by its value,
    /// since an unknown bit produced under an operator stays seen under the
    /// ones above it even when one of them masks it.
    pub(crate) fn operand_two_state(&self) -> bool {
        let known = self.value.as_ref().is_none_or(|value| !value.is_unknown());
        match self.state {
            OperandState::Typed => self.ty.is_integral() && self.ty.is_two_state() && known,
            OperandState::Literal => known,
            OperandState::Computed(two_state) => two_state && known,
            OperandState::Ignored => true,
        }
    }

    /// [`Self::operand_two_state`] where the expression stands as an operand
    /// of a concatenation or of a replication: a number literal is there of
    /// a four-state type whatever its digits (§5.7, §11.4.12).
    pub(crate) fn concatenated_two_state(&self) -> bool {
        self.state != OperandState::Literal && self.operand_two_state()
    }

    /// Check assignment compatibility before conversion erases the source
    /// type (IEEE 1800-2017 §6.16, §6.19.3, §6.22). An aggregate value from
    /// the resolver must also fit the destination when evaluating.
    pub(crate) fn incompatible_assignment(&self, target: &DataType, want: bool) -> bool {
        if self.ty == DataType::Error {
            return false;
        }
        if (matches!(target, DataType::Enum(_)) && !target.matches_type(&self.ty))
            || (*target == DataType::String && self.ty.is_real())
            || (self.ty == DataType::String && (target.is_integral() || target.is_real()))
        {
            return true;
        }
        // A chandle, an event or a void takes only its own type, with or
        // without a value (IEEE 1800-2017 §6.14), and a value of type
        // `void`, the call of a function declared `void` or a cast to
        // `void`, gives no other type a value (§13.4).
        if (matches!(target, DataType::Chandle | DataType::Event | DataType::Void)
            || self.ty == DataType::Void)
            && !matches!(self.ty, DataType::Named(_))
            && self.ty != *target
        {
            return true;
        }
        if (target.is_aggregate() || self.ty.is_aggregate())
            && !target.accepts_aggregate_assignment(&self.ty)
        {
            return true;
        }
        want && self.value.as_ref().is_some_and(|value| {
            (target.is_aggregate() || value.is_aggregate()) && !value.fits(target)
        })
    }

    pub(crate) fn error() -> Self {
        Self::new(DataType::Error, None)
    }
}

/// A read of a syntax node within the two contexts of one mixed `inside`
/// selector. Keep the context and the kind of scope/read in the key.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct SelectorRead {
    pub range: TextRange,
    pub context: Context,
    pub want: bool,
    pub declaration_scope: bool,
    pub probing_constant: bool,
    pub in_type_reference: bool,
}

pub(super) type SelectorReads = Rc<RefCell<HashMap<SelectorRead, Vec<(SyntaxNode, Evaluated)>>>>;

/// A path lookup shared with a lazy elaboration resolver for the duration
/// of the lookup. The resolver can report a cycle at the name and signal
/// that an unavailable binding already has a diagnostic.
pub(crate) struct LookupSite {
    pub path: SyntaxNode,
    pub diagnosed: bool,
}

/// The pop of a queue a variable of a constant function holds, written as
/// an operand of a larger expression (IEEE 1800-2017 §7.10.2): the element
/// the method removes, in its type. `Ok(None)` when the call is no such
/// pop; `Err` after its diagnostic.
pub(super) type QueuePop<'a> =
    &'a dyn Fn(&mut Evaluator<'_>, &ast::Call) -> Result<Option<Evaluated>, ()>;

/// A method that finds a key of an associative array a constant function's
/// frame holds and writes it into the variable that is its argument (IEEE
/// 1800-2017 §7.8): the arguments are the method, the call, the name of the
/// method, the value the method is called on, its resolved receiver path
/// when an argument may change that value, and whether a value is read.
pub(super) type ArrayIterate<'a> = &'a dyn Fn(
    &mut Evaluator<'_>,
    ArrayMethod,
    &ast::Call,
    &SyntaxNode,
    &Evaluated,
    Option<&ReadPath<'_>>,
    bool,
) -> Evaluated;

/// Self-determined operands supplied by a standalone caller inside a cast or query.
pub(crate) trait StandaloneOperands {
    fn prepare(&self, node: &SyntaxNode, want: bool) -> Option<Evaluated>;

    /// A self-determined leaf encountered inside a construct that typing evaluates.
    fn read_leaf(&self, node: &SyntaxNode, want: bool) -> Option<Evaluated>;
}

/// Operations a standalone elaboration scope provides without a function declaration.
pub(crate) trait ConstantOperands {
    /// Read a literal in the caller's scope. Only an unbased literal needs
    /// a width from the surrounding expression.
    fn literal(&self, literal: SyntaxElement, width: Option<u32>) -> Option<Value>;
    /// `selected` allows a reached call's value to supply its return type,
    /// including in the predicate or either arm of an ambiguous conditional.
    fn call(&self, call: &ast::Call, name: &str, want: bool, selected: bool) -> Evaluated;
    /// Read an operand handled by the caller's typing hook in its own scope.
    /// A context-determined operand takes its width and sign from `ctx`.
    /// `selected` permits a reached operand's value to supply its type.
    /// `None` leaves the expression to the evaluator.
    fn typed_expression(
        &self,
        node: &SyntaxNode,
        ctx: Context,
        want: bool,
        selected: bool,
    ) -> Option<Evaluated>;
    /// The caller checked this operand and its children in their original scope.
    fn checked_operand(&self, range: TextRange) -> bool;
    /// Validate a callback at the expression site without executing its body.
    fn check_call(&self, call: &ast::Call, name: &str) -> bool;
    /// Missing return types collected during a speculative type read.
    fn pending_calls(&self) -> usize;
    fn discard_pending_calls(&self, from: usize);
}

/// Value-dependent operands discovered while typing a skipped expression.
#[derive(Default)]
pub(super) struct SkippedReads {
    sites: Vec<(Vec<SyntaxNode>, SkippedSite)>,
    unbound: SkippedSite,
    pub path: Vec<SyntaxNode>,
    pub functions: Vec<ast::FunctionDecl>,
    visited_query_args: RefCell<Vec<(Vec<SyntaxNode>, SyntaxNode)>>,
    required_query_args: Vec<(Vec<SyntaxNode>, SyntaxNode)>,
    pending_call_site_selectors: RefCell<Vec<(Vec<SyntaxNode>, SyntaxNode)>>,
    call_site_selectors: Vec<(Vec<SyntaxNode>, SyntaxNode)>,
    /// A failed read may need a branch predicate's result. Try validating
    /// both arms before spending any calls to distinguish them.
    pub has_deferred_predicate: bool,
    pub fold_predicates: bool,
}

#[derive(Default)]
pub(super) struct SkippedSite {
    pub value_query_args: Vec<SyntaxNode>,
    /// Queries whose selector decides whether the first argument needs a value.
    pub deferred_query_args: Vec<SyntaxNode>,
    /// Queries whose selector can be checked in the enclosing expression's scope.
    pub call_site_query_args: Vec<SyntaxNode>,
    /// Dimension expressions needing a call's actual argument or local values.
    pub deferred_dimensions: Vec<SyntaxNode>,
    pub untaken_arms: Vec<SyntaxNode>,
    /// The call completed in a private frame without an invalid value read.
    pub checked_body_reads: bool,
    /// Invalid value reads found by running this call in a private frame.
    pub probe_diagnostics: Option<Diagnostics>,
}

impl SkippedReads {
    pub fn site(&mut self) -> &mut SkippedSite {
        let index = self
            .sites
            .iter()
            .position(|(path, _)| path == &self.path)
            .unwrap_or_else(|| {
                self.sites.push((self.path.clone(), SkippedSite::default()));
                self.sites.len() - 1
            });
        &mut self.sites[index].1
    }

    fn at(&self, path: &[SyntaxNode]) -> Option<&SkippedSite> {
        self.sites
            .iter()
            .find(|(at, _)| at == path)
            .map(|(_, site)| site)
    }

    pub fn has_site(&self, path: &[SyntaxNode]) -> bool {
        self.at(path).is_some()
    }

    pub fn has_body_queries(&self) -> bool {
        self.sites.iter().any(|(path, site)| {
            path.starts_with(&self.path)
                && !site.checked_body_reads
                && (!site.value_query_args.is_empty()
                    || !site.deferred_query_args.is_empty()
                    || !site.deferred_dimensions.is_empty())
        })
    }

    pub fn dimension_is_deferred(&self, dimension: &SyntaxNode) -> bool {
        self.fold_predicates && self.unbound.deferred_dimensions.contains(dimension)
    }

    /// Bind function-local dimensions and fold selectors of queries that the
    /// enclosing expression reads. Resolve conditional reachability first.
    pub fn fold_deferred_dimensions(&mut self) -> bool {
        if !self.fold_predicates
            && (self
                .at(&[])
                .is_some_and(|site| !site.deferred_dimensions.is_empty())
                || (self.has_deferred_predicate
                    && !self.pending_call_site_selectors.borrow().is_empty()))
        {
            self.begin_predicate_fold();
            return true;
        }
        self.fold_call_site_selectors()
    }

    fn fold_call_site_selectors(&mut self) -> bool {
        let selectors = self.pending_call_site_selectors.get_mut();
        if selectors.is_empty() {
            return false;
        }
        self.call_site_selectors.append(selectors);
        self.clear_visits();
        true
    }

    fn begin_predicate_fold(&mut self) {
        self.fold_predicates = true;
        if let Some(index) = self.sites.iter().position(|(path, _)| path.is_empty()) {
            self.unbound = self.sites.swap_remove(index).1;
        }
        self.clear_visits();
    }

    fn clear_visits(&mut self) {
        self.visited_query_args.get_mut().clear();
        self.pending_call_site_selectors.get_mut().clear();
        self.sites.clear();
    }

    pub fn is_untaken(&self, path: &[SyntaxNode], arm: &SyntaxNode) -> bool {
        self.at(path)
            .is_some_and(|site| site.untaken_arms.contains(arm))
    }

    pub fn requires_query_selector(&self, arg: &SyntaxNode) -> bool {
        self.required_query_args
            .iter()
            .any(|(path, node)| path == &self.path && node == arg)
    }

    pub fn folds_call_site_selector(&self, arg: &SyntaxNode) -> bool {
        self.call_site_selectors
            .iter()
            .any(|(path, node)| path == &self.path && node == arg)
    }

    /// A private frame ran the call that encloses `path` to its end, so the
    /// reads of its body, recursive references included, were checked.
    pub fn probe_checked(&self, path: &[SyntaxNode]) -> bool {
        self.sites
            .iter()
            .any(|(caller, site)| site.checked_body_reads && path.starts_with(caller))
    }

    pub fn probe_diagnostics(&self, path: &[SyntaxNode]) -> Option<&Diagnostics> {
        if self.probe_checked(path) {
            return None;
        }
        self.at(path)?.probe_diagnostics.as_ref()
    }

    pub fn needs_query_value(
        &self,
        path: Option<&[SyntaxNode]>,
        arg: &SyntaxNode,
        reads_value: bool,
    ) -> bool {
        if let Some(path) = path {
            if self.probe_checked(path) {
                return false;
            }
            let Some(site) = self.at(path) else {
                return false;
            };
            if reads_value && site.deferred_query_args.contains(arg) {
                self.visited_query_args
                    .borrow_mut()
                    .push((path.to_vec(), arg.clone()));
            }
            if reads_value && site.call_site_query_args.contains(arg) {
                let selector = (path.to_vec(), arg.clone());
                let mut pending = self.pending_call_site_selectors.borrow_mut();
                if !self.call_site_selectors.contains(&selector) && !pending.contains(&selector) {
                    pending.push(selector);
                }
            }
            site.value_query_args.contains(arg)
        } else {
            self.unbound.value_query_args.contains(arg)
        }
    }

    /// Resolve conditional reachability before evaluating any deferred
    /// query selector: the entire query may be in an untaken arm.
    pub fn retry(&mut self, range: TextRange) -> bool {
        if self.has_deferred_predicate && !self.fold_predicates {
            self.begin_predicate_fold();
            return true;
        }
        if self.fold_call_site_selectors() {
            return true;
        }
        let visited = self.visited_query_args.get_mut();
        if let Some(arg) = visited
            .iter()
            .rev()
            .find(|(_, arg)| arg.text_range().contains(range.start))
            // An omitted default may put the diagnostic outside the argument.
            .or_else(|| visited.last())
        {
            if self.required_query_args.contains(arg) {
                return false;
            }
            self.required_query_args.push(arg.clone());
        } else {
            return false;
        }
        self.clear_visits();
        true
    }
}

/// Types and evaluates expressions in a scope.
pub struct Evaluator<'a> {
    pub(crate) constant_operands: Option<&'a dyn ConstantOperands>,
    pub(crate) scope: &'a dyn Resolver,
    /// The same lexical scope with only declaration-time values visible.
    pub(crate) constant_scope: &'a dyn Resolver,
    /// An optional constant fold may encounter a runtime system call.
    /// Expressions that require constants are checked with this flag clear.
    pub(super) probing_constant: bool,
    /// A constant expression delegated by elaboration records functions
    /// used only in type queries.
    pub(super) in_elaboration_constant: bool,
    /// Share the type pass's findings with the constant-read walk, including
    /// in the declaration scopes of default arguments and function bodies.
    pub(super) skipped_reads: Option<Rc<RefCell<SkippedReads>>>,
    /// Private control-flow probe for a skipped call that may need a query's value.
    pub(super) skipped_call_probe: Option<&'a super::const_fn::SkippedCallProbe>,
    /// A reached operand may use a value-only callback to obtain its return type.
    pub(crate) call_value_for_type: bool,
    /// Inside the operand of a type reference (§6.23), hierarchical names
    /// and selections from dynamic objects are illegal even in a type query.
    pub(super) in_type_reference: bool,
    /// Functions called by a variable initializer or by one of its callees.
    pub(super) initializer_calls: Option<&'a RefCell<Vec<ast::FunctionDecl>>>,
    pub(crate) diags: &'a mut Diagnostics,
    /// The name currently being resolved, for diagnostics from lazy elaboration.
    pub(crate) lookup_site: Option<&'a RefCell<Option<LookupSite>>>,
    /// Elaboration reports these escapes and still uses the literal's value.
    pub(crate) on_undefined_escape: Option<&'a dyn Fn(TextRange, Undefined)>,
    pub(crate) standalone_operands: Option<&'a dyn StandaloneOperands>,
    /// Set only while the body of a constant function is read: it removes
    /// and gives the element of a `pop_front` or `pop_back` of a queue a
    /// variable of the function holds, written as an operand of a larger
    /// expression (IEEE 1800-2017 §7.10.2). `Ok(None)` when the call is no
    /// such pop; `Err` after its diagnostic.
    pub(super) pops: Option<QueuePop<'a>>,
    /// Set only while the body of a constant function is read: it is what
    /// `first`, `last`, `next` and `prev` of an associative array write
    /// their key through, into the variable that is the argument of the
    /// call (IEEE 1800-2017 §7.8). `None` outside one, where the method is
    /// reported as unsupported.
    pub(super) iterator: Option<ArrayIterate<'a>>,
    pub(crate) spendings: Rc<Spendings>,
    pub(super) checked_body_declarations: Rc<RefCell<CheckedBodyDeclarations>>,
    pub(super) checking_body_declarations: bool,
    /// Shared only while reading a mixed `inside` selector. A new function
    /// frame has its own values and must never reuse these reads.
    pub(super) selector_reads: Option<SelectorReads>,
    pub(super) function_returns: Cow<'a, FunctionReturnTypes>,
    pub(crate) options: Options,
}

impl<'a> Evaluator<'a> {
    /// An evaluator over `scope` with the default [`Options`].
    pub fn new(scope: &'a dyn Resolver, diags: &'a mut Diagnostics) -> Self {
        Self::with_options(scope, diags, Options::default())
    }

    /// An evaluator over `scope` with `options`.
    pub fn with_options(
        scope: &'a dyn Resolver,
        diags: &'a mut Diagnostics,
        options: Options,
    ) -> Self {
        Self {
            constant_operands: None,
            scope,
            constant_scope: scope,
            probing_constant: false,
            in_elaboration_constant: false,
            skipped_reads: None,
            skipped_call_probe: None,
            call_value_for_type: false,
            in_type_reference: false,
            initializer_calls: None,
            diags,
            lookup_site: None,
            on_undefined_escape: None,
            standalone_operands: None,
            pops: None,
            iterator: None,
            spendings: Rc::new(Spendings::default()),
            checked_body_declarations: Rc::default(),
            checking_body_declarations: false,
            selector_reads: None,
            function_returns: scope
                .declaring_scope()
                .unwrap_or(scope)
                .function_return_types()
                .map(Cow::Borrowed)
                .unwrap_or_default(),
            options,
        }
    }

    /// The self-determined type of `expr`: its bit length and signedness,
    /// or `real`, or `string` (IEEE 1364-2005 §5.4.1, Table 5-22; IEEE
    /// 1800-2017 §11.6.1, Table 11-21). The expression need not be constant.
    /// [`DataType::Error`] when it reports a diagnostic.
    pub fn type_of(&mut self, expr: &SyntaxNode) -> DataType {
        self.eval(expr, SELF, false).ty
    }

    /// The value of the constant expression `expr`. With a `target`, the
    /// expression is evaluated in the width of the target and its value is
    /// converted to the target's type, as an assignment does (§5.4.1); with
    /// none, on its own. An assignment pattern at the top of `expr` takes
    /// `target` for its type (IEEE 1800-2017 §10.9), and so does a `new`
    /// with a size at its top (§7.5.1). `None` when the expression is not
    /// constant, reports a diagnostic or is a value that cannot be assigned
    /// to the target.
    pub fn evaluate(&mut self, expr: &SyntaxNode, target: Option<&DataType>) -> Option<Value> {
        if let Some(evaluated) = self.assignment_pattern(expr, target, true) {
            return evaluated.value;
        }
        if let Some(evaluated) = self.new_array(expr, target, true) {
            return evaluated.value;
        }
        let context = target.map_or(SELF, Context::of_target);
        let result = self.eval(expr, context, true);
        let Some(target) = target else {
            return result.value;
        };
        if result.incompatible_assignment(target, true) {
            self.cannot_take(expr.text_range(), expr.text(), &result.ty, target);
            return None;
        }
        result.value.map(|value| value.convert_to(target))
    }

    /// [`Self::evaluate`] of a string literal, which stands as a token in
    /// the expression that holds it: an unsigned constant of eight bits a
    /// character (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §5.9), converted to
    /// `target` as an assignment converts it.
    pub(crate) fn evaluate_token(
        &mut self,
        token: &SyntaxToken,
        target: Option<&DataType>,
    ) -> Option<Value> {
        let context = target.map_or(SELF, Context::of_target);
        let result = self.token(token, context);
        let Some(target) = target else {
            return result.value;
        };
        if result.incompatible_assignment(target, true) {
            self.cannot_take(token.text_range(), token.text(), &result.ty, target);
            return None;
        }
        result.value.map(|value| value.convert_to(target))
    }

    /// The type and value of `expr` with no assignment target (IEEE
    /// 1800-2017 §11.6.1):
    /// what elaboration asks for a construct family it reads through this
    /// evaluator, since it keeps the state type of each value it holds.
    /// Check types and referenced function bodies in
    /// untaken conditional arms without evaluating them (§11.4.11, §13.4.3).
    pub(crate) fn evaluate_with_type(&mut self, expr: &SyntaxNode, want: bool) -> Evaluated {
        self.with_elaboration_constant(|evaluator| {
            if want {
                evaluator
                    .assignment_pattern(expr, None, true)
                    .or_else(|| evaluator.new_array(expr, None, true))
                    .unwrap_or_else(|| evaluator.eval(expr, SELF, true))
            } else {
                evaluator.type_of_untaken(expr)
            }
        })
    }

    /// Keep elaboration's constant-read and function checks active while reading an operand.
    pub(crate) fn with_elaboration_constant(
        &mut self,
        read: impl FnOnce(&mut Self) -> Evaluated,
    ) -> Evaluated {
        let saved = std::mem::replace(&mut self.in_elaboration_constant, true);
        let evaluated = read(self);
        self.in_elaboration_constant = saved;
        evaluated
    }

    /// Reads with a value pass that reaches each operand of what it reads,
    /// as an operator's does: a standalone elaboration scope may then supply
    /// the type of a call the read reaches by running it, as it does for a
    /// conditional's selected arm (IEEE 1800-2017 §11.4.11).
    pub(crate) fn reaching_each_operand(
        &mut self,
        read: impl FnOnce(&mut Self) -> Evaluated,
    ) -> Evaluated {
        let saved = std::mem::replace(&mut self.call_value_for_type, true);
        let evaluated = read(self);
        self.call_value_for_type = saved;
        evaluated
    }

    /// Types `expr` as the right-hand side of an assignment to `target`
    /// without asking for a value: an initializer of a variable or a net is
    /// not a constant expression, so only its type is checked. An assignment
    /// pattern at its top has its elements typed one by one, in the types
    /// the target declares for them, and a `new` with a size at its top
    /// has its size and its value in parentheses typed.
    pub fn check_assignment(&mut self, expr: &SyntaxNode, target: &DataType) {
        if self.assignment_pattern(expr, Some(target), false).is_some() {
            return;
        }
        if self.new_array(expr, Some(target), false).is_some() {
            return;
        }
        let result = self.eval(expr, Context::of_target(target), false);
        if result.incompatible_assignment(target, false) {
            self.cannot_take(expr.text_range(), expr.text(), &result.ty, target);
        }
    }

    /// Report an incompatible assignment at its right-hand side.
    pub(crate) fn cannot_take(
        &mut self,
        range: TextRange,
        text: &str,
        from: &DataType,
        target: &DataType,
    ) {
        self.diags.error(
            range,
            format!("`{text}` is a value of type `{from}`, and the target has type `{target}`"),
        );
    }

    /// An assignment pattern at the top of `expr`, through any grouping
    /// parentheses, typed by `target` (IEEE 1800-2017 §10.9): at the top
    /// of an initializer, or as the value of an entry of another pattern.
    /// `None` when `expr` is no pattern.
    pub(crate) fn assignment_pattern(
        &mut self,
        expr: &SyntaxNode,
        target: Option<&DataType>,
        want: bool,
    ) -> Option<Evaluated> {
        let mut expr = expr.clone();
        let start_depth = self.spendings.depth.get();
        for depth in start_depth..self.options.max_depth {
            let Unwrapped::Node(node) = Self::unwrap(&expr) else {
                return None;
            };
            if node.kind() == SyntaxKind::PAREN_EXPR {
                expr = ast::ParenExpr::from_syntax(node).inner()?;
                continue;
            }
            let pattern = ast::AssignPattern::cast(node)?;
            self.spendings.depth.set(depth + 1);
            let evaluated = self.assign_pattern(&pattern, target, want);
            self.spendings.depth.set(start_depth);
            return Some(evaluated);
        }
        // Let ordinary evaluation report the depth limit.
        None
    }

    /// The scale of time of the scope.
    pub(crate) fn time_scale(&self) -> TimeScale {
        let declared = self.scope.time_scale();
        if declared == TimeScale::DEFAULT {
            self.options.time_scale
        } else {
            declared
        }
    }

    /// An evaluator over another scope for the rest of this one: the locals
    /// of a constant function, above the scope the function was called in.
    pub(crate) fn in_scope<'b>(&'b mut self, scope: &'b dyn Resolver) -> Evaluator<'b> {
        Evaluator {
            constant_operands: self.constant_operands,
            scope,
            constant_scope: scope,
            probing_constant: false,
            in_elaboration_constant: false,
            skipped_reads: self.skipped_reads.clone(),
            skipped_call_probe: self.skipped_call_probe,
            call_value_for_type: false,
            in_type_reference: false,
            initializer_calls: self.initializer_calls,
            diags: self.diags,
            lookup_site: self.lookup_site,
            on_undefined_escape: self.on_undefined_escape,
            standalone_operands: None,
            // A new function has its own frame: no queue of it is popped.
            pops: None,
            iterator: None,
            spendings: Rc::clone(&self.spendings),
            checked_body_declarations: Rc::clone(&self.checked_body_declarations),
            checking_body_declarations: self.checking_body_declarations,
            selector_reads: None,
            function_returns: Cow::Borrowed(
                scope
                    .declaring_scope()
                    .unwrap_or(scope)
                    .function_return_types()
                    .unwrap_or(&self.function_returns),
            ),
            options: self.options,
        }
    }

    /// Read a declaration-time constant in the current type-reference context.
    pub(super) fn in_constant_scope(&mut self) -> Evaluator<'_> {
        let in_elaboration_constant = self.in_elaboration_constant;
        let in_type_reference = self.in_type_reference;
        let selector_reads = self.selector_reads.clone();
        let standalone_operands = self.standalone_operands;
        let mut inner = self.in_scope(self.constant_scope);
        inner.standalone_operands = standalone_operands;
        inner.in_elaboration_constant = in_elaboration_constant;
        inner.selector_reads = selector_reads;
        inner.in_type_reference = in_type_reference;
        inner
    }

    pub(super) fn prepared_operand(&self, node: &SyntaxNode, want: bool) -> Option<Evaluated> {
        self.standalone_operands?.prepare(node, want)
    }

    pub(crate) fn error(&mut self, range: TextRange, message: impl Into<String>) -> Evaluated {
        self.diags.error(range, message);
        Evaluated::error()
    }

    /// Reports a construct of `range` that iapyx does not read yet.
    pub(crate) fn unsupported(
        &mut self,
        range: TextRange,
        construct: impl Into<String>,
    ) -> Evaluated {
        self.diags.unsupported(range, construct);
        Evaluated::error()
    }

    /// The `EXPR` wrapper of an expression opened: the node or the token it
    /// holds. A lone token is a string literal or a keyword literal.
    pub(crate) fn unwrap(node: &SyntaxNode) -> Unwrapped {
        if node.kind() != SyntaxKind::EXPR {
            return match node.first_token() {
                Some(_) => Unwrapped::Node(node.clone()),
                None => Unwrapped::Empty(node.text_range()),
            };
        }
        match node
            .children_with_tokens()
            .find(|element| !element.is_trivia())
        {
            Some(SyntaxElement::Node(inner)) => Unwrapped::Node(inner),
            Some(SyntaxElement::Token(token)) => Unwrapped::Token(token),
            None => Unwrapped::Empty(node.text_range()),
        }
    }
}

/// What an expression node holds at its top.
pub(crate) enum Unwrapped {
    Node(SyntaxNode),
    Token(SyntaxToken),
    Empty(TextRange),
}

/// A width the standards let an expression have, or an error saying why not.
pub(crate) fn checked_width(width: u32, what: &str) -> Result<u32, String> {
    if width > MAX_WIDTH {
        Err(format!(
            "{what} would be {width} bits wide: the widest a value may be is {MAX_WIDTH}"
        ))
    } else {
        Ok(width)
    }
}

/// [`checked_total`] for the bits of a type of `bits` repeated by the
/// packed dimensions `dims`, counted exactly before any of it is narrowed:
/// the total, or `None` when no value may hold it.
pub(crate) fn checked_repeat(bits: u32, dims: &[Range]) -> Option<u32> {
    let total = dims.iter().try_fold(u128::from(bits), |bits, dim| {
        bits.checked_mul(dim.checked_len()?)
    })?;
    checked_total(total, "the type").ok()?;
    u32::try_from(total).ok()
}

/// [`checked_width`] for the bits of an aggregate, which may not fit in 32.
pub(crate) fn checked_total(bits: u128, what: &str) -> Result<(), String> {
    if bits > u128::from(MAX_WIDTH) {
        Err(format!(
            "{what} would be {bits} bits wide: the widest a value may be is {MAX_WIDTH}"
        ))
    } else {
        Ok(())
    }
}
