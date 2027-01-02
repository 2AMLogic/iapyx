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
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::string::Undefined;
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
use iapyx_value::{Sign, Vec4};

use crate::design::TimeScale;
use crate::typing::const_fn::{CheckedBodyDeclarations, ResolvedFormals};
use crate::typing::data_type::{DataType, Range};
use crate::typing::diagnostics::Diagnostics;
use crate::typing::expr::ReadPath;
use crate::typing::literal::MAX_WIDTH;
use crate::typing::methods::{ArrayMethod, MethodCall};
use crate::typing::scope::{FunctionReturnTypes, LocalNames, LocalScope, Resolver};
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
    pub(super) checking_default: bool,
}

impl Spendings {
    /// Typing an unused default can need values, e.g. a replication count.
    /// Give this check its own statement allowance, shared by its nested
    /// checks, while retaining the actual expression and call stack depth.
    pub(super) fn for_default_check(self: &Rc<Self>) -> Rc<Self> {
        if self.checking_default {
            return Rc::clone(self);
        }
        Rc::new(Self {
            depth: self.depth.clone(),
            calls: self.calls.clone(),
            checking_default: true,
            ..Self::default()
        })
    }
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

/// The streaming concatenation `expr` is, in any grouping parentheses.
pub(super) fn stream_at(expr: &SyntaxNode) -> Option<SyntaxNode> {
    let mut expr = expr.clone();
    loop {
        let Unwrapped::Node(node) = Evaluator::unwrap(&expr) else {
            return None;
        };
        match node.kind() {
            SyntaxKind::STREAM_CONCAT => return Some(node),
            SyntaxKind::PAREN_EXPR => {
                expr = ast::ParenExpr::from_syntax(node).inner()?;
            }
            _ => return None,
        }
    }
}

/// How the state of an expression's type reads where the expression stands
/// as an operand of another expression (IEEE 1800-2017 §6.11.2, §11.3.4,
/// §11.4.12). It decides whether an operator gives its result a two-state
/// type and whether a concatenation of such operands reads `0` or `x`
/// where a select leaves its vector (§11.5.1).
#[derive(Clone, Debug, PartialEq, Eq)]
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
    /// width (IEEE 1800-2017 §11.4.12.1). Also a streaming concatenation
    /// whose operands hold no bit, which a stream around it ignores alike
    /// (§11.4.14.1).
    Ignored,
    /// A streaming concatenation with an operand whose size no type gives
    /// and whose value was not read (§11.4.14), or that operand under a
    /// `with` range (§11.4.14.4). The vector type of the stream lacks it, so
    /// a cast or an enclosing stream takes what is known of the width here.
    /// Also a conditional of unpacked values that was not read, where an arm
    /// can hold more than the type of the conditional says (§11.4.11).
    OpenStream(Box<StreamWidth>),
}

/// A stream before its operands are read (§11.4.14). Each part is an element
/// and the most there can be of it, from none up. An element has a width of
/// its own kind, so what a struct holds in a string or a queue adds to the
/// stream only together with the fixed members of that struct.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StreamWidth {
    pub least: u128,
    /// An unbounded count is represented by `u128::MAX`, enough to fill any
    /// representable width.
    pub parts: Vec<(StreamWidth, u128)>,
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
    /// Whether the value was obtained by a final packed bit select.
    pub bit_selected: bool,
    /// Whether a path names a method, as `q.size` does, or a part of what
    /// one gives, or a member or a select follows the value of an
    /// expression, as in `s.toupper().len[0]`: a value that no variable
    /// holds, so nothing writes it.
    pub method_result: bool,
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
            bit_selected: false,
            method_result: false,
            state: OperandState::Typed,
        }
    }

    /// A named type or a type reference used as an operand.
    pub(super) fn from_type(ty: DataType) -> Self {
        Self {
            is_type: true,
            ..Self::new(ty, None)
        }
    }

    /// Records the state carried forward from the operands.
    pub(crate) fn computed(mut self, two_state: bool) -> Self {
        self.state = OperandState::Computed(two_state);
        self
    }

    /// Records that a concatenation ignores the expression: a replication
    /// with a count of zero, which leaves the state type of the vector to
    /// the operands that remain, or an empty stream inside another.
    pub(crate) fn ignored(mut self) -> Self {
        self.state = OperandState::Ignored;
        self
    }

    /// Records the width an unread value gives a stream, where the type does
    /// not say it.
    pub(super) fn streamed_as(mut self, width: Option<StreamWidth>) -> Self {
        if let (None, Some(width)) = (&self.value, width) {
            self.state = OperandState::OpenStream(Box::new(width));
        }
        self
    }

    /// Whether the expression gives a two-state type to the result of the
    /// operator it stands in: by its state and its type, and by its value,
    /// since an unknown bit produced under an operator stays seen under the
    /// ones above it even when one of them masks it.
    pub(crate) fn operand_two_state(&self) -> bool {
        let known = self.value.as_ref().is_none_or(|value| !value.is_unknown());
        match self.state {
            OperandState::Typed | OperandState::OpenStream(_) => {
                self.ty.is_integral() && self.ty.is_two_state() && known
            }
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
        if target.incompatible_assignment_from(&self.ty) {
            return true;
        }
        want && self
            .value
            .as_ref()
            .is_some_and(|value| value.misfits_aggregate(target))
    }

    pub(crate) fn error() -> Self {
        Self::new(DataType::Error, None)
    }
}

/// Why the evaluator is trying a value that the surrounding expression may
/// not need. Only reachability in a skipped operand uses run-time defaults.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum ValueProbe {
    DeclarationConstant,
    SkippedOperand,
}

/// A read shared across contexts of one mixed `inside` selector or one
/// pattern entry. Keep the integral context and kind of scope in the key.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct SharedRead {
    pub range: TextRange,
    pub context: Context,
    pub want: bool,
    pub declaration_scope: bool,
    pub value_probe: Option<ValueProbe>,
    pub in_type_reference: bool,
}

pub(super) type SharedReads = Rc<RefCell<HashMap<SharedRead, Vec<(SyntaxNode, Evaluated)>>>>;

/// A path lookup shared with a lazy elaboration resolver for the duration
/// of the lookup. The resolver can report a cycle at the name and signal
/// that an unavailable binding already has a diagnostic.
pub(crate) struct LookupSite {
    pub path: SyntaxNode,
    /// The type operator asks for this path's type. A skipped operand
    /// of a constant expression can also be typed without reading a value.
    pub type_reference: bool,
    pub diagnosed: bool,
}

/// The pop of a queue a variable of a constant function holds, written as
/// an operand of a larger expression (IEEE 1800-2017 §7.10.2): the element
/// the method removes, in its type. The arguments are the path that names
/// the method, its call when the method is written with parentheses, and
/// whether a value is read: where none is, a pop written without
/// parentheses is checked for the queue it writes and nothing is removed.
/// `Ok(None)` when the path is no such pop; `Err` after its diagnostic.
pub(super) type QueuePop<'a> = &'a dyn Fn(
    &mut Evaluator<'_>,
    &ast::PathExpr,
    Option<&ast::Call>,
    bool,
) -> Result<Option<Evaluated>, ()>;

/// A method that finds a key of an associative array a constant function's
/// frame holds and writes it into the variable that is its argument (IEEE
/// 1800-2017 §7.8): the arguments are the method, the call, the name of the
/// method, the value the method is called on, its resolved receiver path
/// when an argument may change that value, and whether a value is read.
pub(super) type ArrayIterate<'a> = &'a dyn Fn(
    &mut Evaluator<'_>,
    ArrayMethod,
    &MethodCall<'_>,
    &SyntaxNode,
    &Evaluated,
    Option<&ReadPath<'_>>,
    bool,
) -> Evaluated;

/// What a constant expression makes of one of its operands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OperandUse {
    /// Its value is read.
    Evaluated,
    /// It need not run, and its reads shall be constant all the same: the
    /// right-hand side of a logical operator (IEEE 1800-2017 §11.4.7), and an
    /// arm of a `?:` whose condition does not decide which one is read.
    Skipped,
    /// The arm a known condition leaves. It is typed, and the functions it
    /// calls are checked (§11.4.11).
    Untaken,
}

/// Value-dependent operands discovered while typing a skipped expression.
#[derive(Default)]
pub(super) struct SkippedReads {
    sites: Vec<(Vec<SyntaxNode>, SkippedSite)>,
    unbound: SkippedSite,
    pub path: Vec<SyntaxNode>,
    pub functions: Vec<ast::FunctionDecl>,
    /// The argument types resolved at each path. Resolving them records what
    /// it finds at the path of the call, so another path resolves them again.
    resolved_formals: Vec<(Vec<SyntaxNode>, Rc<RefCell<ResolvedFormals>>)>,
    visited_query_args: RefCell<Vec<(Vec<SyntaxNode>, SyntaxNode)>>,
    required_query_args: Vec<(Vec<SyntaxNode>, SyntaxNode)>,
    pending_call_site_selectors: RefCell<Vec<(Vec<SyntaxNode>, SyntaxNode)>>,
    call_site_selectors: Vec<(Vec<SyntaxNode>, SyntaxNode)>,
    /// A failed read may need a branch predicate's result. Try validating
    /// both arms before spending any calls to distinguish them.
    pub has_deferred_predicate: bool,
    /// A read failed in a default of a call whose enclosing body was not
    /// typed yet. A predicate of the default may leave the read out.
    pub untyped_default: Cell<bool>,
    pub fold_predicates: bool,
    /// A default of a call in a body is no constant expression, so whether
    /// the body reaches the call decides whether the operand is legal.
    probe_bodies: bool,
}

#[derive(Default)]
pub(super) struct SkippedSite {
    /// The declared types preceding the last omitted argument, by port
    /// position. Reuse them when checking reads so a function in a port
    /// dimension runs only when resolving the signature.
    default_formals: Vec<(SyntaxNode, Vec<Option<DataType>>)>,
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

    /// The argument types resolved at the current path since the sites were
    /// last cleared.
    pub fn resolved_formals(&mut self) -> Rc<RefCell<ResolvedFormals>> {
        let known = self
            .resolved_formals
            .iter()
            .find(|(path, _)| path == &self.path);
        if let Some((_, formals)) = known {
            return Rc::clone(formals);
        }
        let formals = Rc::default();
        self.resolved_formals
            .push((self.path.clone(), Rc::clone(&formals)));
        formals
    }

    fn at(&self, path: &[SyntaxNode]) -> Option<&SkippedSite> {
        self.sites
            .iter()
            .find(|(at, _)| at == path)
            .map(|(_, site)| site)
    }

    /// The path of one use of a default: `call`, made at `path`, leaves an
    /// argument out and reads `default` for it. Two calls of one function
    /// share the syntax of its defaults and may bind the arguments before a
    /// default to different values, so what typing finds in a default (an
    /// arm its condition leaves, a query that needs a value) is found for
    /// one call and recorded here, apart from the site of the caller and
    /// from the body of the call.
    pub fn default_use(
        path: &[SyntaxNode],
        default: &SyntaxNode,
        call: &SyntaxNode,
    ) -> Vec<SyntaxNode> {
        let mut frame = path.to_vec();
        frame.extend([default.clone(), call.clone()]);
        frame
    }

    /// Record what follows for `call`'s use of `default`. Returns the path
    /// to restore when the default has been read.
    pub fn enter_default(&mut self, default: &SyntaxNode, call: &SyntaxNode) -> Vec<SyntaxNode> {
        let frame = Self::default_use(&self.path, default, call);
        std::mem::replace(&mut self.path, frame)
    }

    pub fn record_default_formals(&mut self, call: &SyntaxNode, types: &[Option<DataType>]) {
        let formals = &mut self.site().default_formals;
        if !formals.iter().any(|(node, _)| node == call) {
            formals.push((call.clone(), types.to_vec()));
        }
    }

    pub fn default_formals(
        &self,
        path: &[SyntaxNode],
        call: &SyntaxNode,
    ) -> Option<&[Option<DataType>]> {
        self.at(path)?
            .default_formals
            .iter()
            .find(|(node, _)| node == call)
            .map(|(_, types)| types.as_slice())
    }

    pub fn has_site(&self, path: &[SyntaxNode]) -> bool {
        self.at(path).is_some()
    }

    /// Ask for the control flow of the bodies: a default was refused at a
    /// call that a return, a loop or a branch before it may leave unreached.
    pub fn probe_reachability(&mut self) {
        self.has_deferred_predicate = true;
        self.probe_bodies = true;
    }

    /// Whether the checks so far depend on the values bound to the calls or
    /// to the variables of the enclosing body.
    pub fn used_values(&self) -> bool {
        self.fold_predicates
            || !self.required_query_args.is_empty()
            || !self.call_site_selectors.is_empty()
            || self.sites.iter().any(|(_, site)| {
                !site.untaken_arms.is_empty()
                    || !site.value_query_args.is_empty()
                    || !site.deferred_query_args.is_empty()
                    || !site.call_site_query_args.is_empty()
                    || !site.deferred_dimensions.is_empty()
            })
    }

    /// Whether the body of a call has to run for its control flow.
    pub fn needs_reachability(&self) -> bool {
        self.probe_bodies || self.has_body_queries()
    }

    fn has_body_queries(&self) -> bool {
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
        // Before the fold every site is typed with no call bound: the
        // skipped expression's own and the uses of defaults.
        if !self.fold_predicates
            && (self.has_deferred_dimensions()
                || (self.has_deferred_predicate
                    && !self.pending_call_site_selectors.borrow().is_empty()))
        {
            self.begin_predicate_fold();
            return true;
        }
        self.fold_call_site_selectors()
    }

    fn has_deferred_dimensions(&self) -> bool {
        self.sites
            .iter()
            .any(|(_, site)| !site.deferred_dimensions.is_empty())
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
        // What typing found with no call bound, in the skipped expression
        // and in each use of a default, is what a read with no frame has.
        for (_, site) in self.sites.drain(..) {
            self.unbound.value_query_args.extend(site.value_query_args);
            self.unbound
                .deferred_dimensions
                .extend(site.deferred_dimensions);
        }
        self.clear_visits();
    }

    fn clear_visits(&mut self) {
        self.visited_query_args.get_mut().clear();
        self.pending_call_site_selectors.get_mut().clear();
        self.sites.clear();
        self.resolved_formals.clear();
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
        if !self.fold_predicates
            && (self.has_deferred_predicate
                || self.untyped_default.get()
                || self.has_deferred_dimensions())
        {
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

/// Only a parameter declaration and patterns directly initializing its parts
/// inherit elaboration's element conversions and bounds on unpacked elements.
#[derive(Clone, Copy)]
pub(super) enum PatternOrigin {
    Expression,
    Parameter,
    /// The source of a vector whose width is not read, where the statement
    /// may not run. The target is the type of one bit, and how many bits
    /// the pattern shall give is not checked. It is at least `at_least`.
    UnreadWidth {
        at_least: u32,
    },
}

impl PatternOrigin {
    pub(super) fn declared_bits(self, target: &DataType) -> Option<u128> {
        if let (Self::Parameter, DataType::Array(array)) = (self, target) {
            let element = array.base_element();
            if element.is_integral() || matches!(element, DataType::Real(_)) {
                // Elaboration bounded the table's shape. Check the width
                // of each word, which is the same for every element.
                return element.value_bits();
            }
        }
        target.value_bits()
    }
}

/// The assignment context that reaches braces through an expression
/// (§10.8, §10.10). Each item still has its own self-determined width.
#[derive(Clone, Copy)]
pub(super) enum ArrayTarget<'a> {
    Known {
        ty: &'a DataType,
        origin: PatternOrigin,
    },
    /// A hierarchical target can still resolve to a vector or an array.
    Pending,
    /// The target type already failed. Neither set of rules can be assumed.
    Failed,
}

/// An assignment pattern or allocation that takes its type from the target.
enum Top {
    Pattern(ast::AssignPattern),
    New(ast::NewExpr, SyntaxNode),
    Tagged(ast::TaggedExpr),
}

/// Types and evaluates expressions in a scope.
pub struct Evaluator<'a> {
    pub(crate) scope: &'a dyn Resolver,
    /// Fixed-size slice types supplied by the elaboration of this expression.
    pub(crate) fixed_slices: &'a [(SyntaxNode, DataType)],
    /// Result types of resolved hierarchical paths and the corresponding
    /// formal types of supplied inputs. Read for a type alone, never a value.
    pub(crate) hierarchical: &'a [(SyntaxNode, DataType)],
    /// A query that keeps types alongside diagnostics can still use the
    /// element type when a runtime index could not be typed (§7.4.6).
    pub(crate) recover_index_types: bool,
    /// The types of the arguments of the functions this expression calls,
    /// where elaboration already holds them, by the key of each name.
    pub(crate) lowered_formals: &'a [(SyntaxNode, BTreeMap<String, DataType>)],
    /// The same lexical scope with only declaration-time values visible.
    pub(crate) constant_scope: &'a dyn Resolver,
    /// An optional constant fold may encounter a runtime system call.
    /// Expressions that require constants are checked without a probe.
    pub(super) value_probe: Option<ValueProbe>,
    /// The value of a predicate is being folded to find the arm it takes,
    /// here and in the functions it calls. The checks of what a constant
    /// function skips are made where the function runs.
    pub(super) folding_value: bool,
    /// Skipped operands in the bodies of constant functions that passed
    /// their checks whatever the values of the variables they name.
    pub(super) checked_operands: Rc<RefCell<Vec<SyntaxNode>>>,
    /// The type each tagged union expression takes from its cast, operator,
    /// assignment or case selector (IEEE 1800-2017 §11.9), the latest last.
    /// The declaration and value passes of one query share these types by
    /// expression node, and [`Self::query`] drops them with it.
    pub(super) tagged_targets: Rc<RefCell<Vec<(SyntaxNode, DataType)>>>,
    /// The type each assignment pattern takes from the assignment-like
    /// context that reaches it through a conditional or a `min:typ:max`
    /// (IEEE 1800-2017 §10.8, §10.9), with the conversion rules of that
    /// context, the latest last. [`Self::query`] drops them as it drops
    /// the types of the tagged union expressions.
    pub(super) pattern_targets: Rc<RefCell<Vec<(SyntaxNode, DataType, PatternOrigin)>>>,
    /// A record or enum declaration has one identity across the scopes
    /// used to check and execute a function (§6.22.1).
    pub(super) nominal_types: Rc<RefCell<Vec<(SyntaxNode, DataType)>>>,
    /// Defaults validated for a supplied argument in this evaluator's instance.
    /// An optional constant fold can skip checks required by a constant expression.
    pub(super) checked_unused_defaults: Rc<RefCell<Vec<(SyntaxNode, bool)>>>,
    /// A constant expression delegated by elaboration records functions
    /// used only in type queries.
    pub(super) in_elaboration_constant: bool,
    pub(super) pattern_origin: PatternOrigin,
    /// Share the type pass's findings with the constant-read walk, including
    /// in the declaration scopes of default arguments and function bodies.
    pub(super) skipped_reads: Option<Rc<RefCell<SkippedReads>>>,
    /// The streaming concatenation whose width may come from its value;
    /// see [`Self::with_stream_source`].
    /// A range names a node only within one tree: an evaluator that reads
    /// another tree, as for a function body, starts without one.
    pub(super) stream_source: Option<TextRange>,
    /// Private control-flow probe for a skipped call that may need a query's value.
    pub(super) skipped_call_probe: Option<&'a super::const_fn::SkippedCallProbe>,
    /// Inside the operand of a type reference (§6.23), hierarchical names
    /// and selections from dynamic objects are illegal even in a type query.
    pub(super) in_type_reference: bool,
    /// The statement of the innermost branch of a procedural `if` that a
    /// constant condition of the instance leaves, where the expression
    /// being read stands; `None` where the statement can run. Elaboration
    /// gives it: it lowers that branch knowing it cannot run, so what the
    /// branch selects is never read.
    pub(crate) untaken: Option<TextRange>,
    /// The expression is read as the design runs, by a process, a
    /// continuous assignment or a connection: a value its type does not
    /// depend on need not be constant. Elaboration sets it for the
    /// expression itself. A constant expression inside it, and the body or
    /// a default of a function it calls, is read without it.
    pub(crate) at_run_time: bool,
    /// Set while the target of an assignment that may not run is typed: a
    /// condition can guard the bounds of its part selects, and the sizes
    /// and counts written in its indices, so one that is not written in
    /// numbers alone is typed and not read.
    pub(super) unread_bounds: bool,
    /// Set only while an index or a slice bound of a queue is read: what
    /// `$` stands for there, the index of the last element the queue holds,
    /// -1 for an empty one (IEEE 1800-2017 §7.10.1), and `None` inside
    /// where the queue's value is not known.
    pub(super) queue_last: Option<Option<i128>>,
    /// Whether the queue `queue_last` counts from is a constant, so that a
    /// constant expression written in the index reads its `$` too.
    pub(super) queue_constant: bool,
    /// Functions called by a variable initializer or by one of its callees.
    pub(super) initializer_calls: Option<&'a RefCell<Vec<ast::FunctionDecl>>>,
    /// Type-checking the independent reads of an initializer that already
    /// failed on a parameter port. The result of this pass is discarded.
    pub(super) checking_parameter_reads: bool,
    pub(crate) diags: &'a mut Diagnostics,
    /// The name currently being resolved, for diagnostics from lazy elaboration.
    pub(crate) lookup_site: Option<&'a RefCell<Option<LookupSite>>>,
    /// Elaboration reports these escapes and still uses the literal's value.
    pub(crate) on_undefined_escape: Option<&'a dyn Fn(TextRange, Undefined)>,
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
    /// The argument types of the functions called so far. An evaluation
    /// reads one scope and those around it, where a declaration has one
    /// meaning, so the declaration alone is the key. A static function of a
    /// parameterized class would need the specialization in it too, as
    /// `C#(4)::g` and `C#(8)::g` share a declaration (IEEE 1800-2017 §8.25);
    /// no scope resolves a function of a class yet.
    pub(super) resolved_formals: Rc<RefCell<ResolvedFormals>>,
    pub(super) checking_body_declarations: bool,
    /// Shared only within one selector or pattern entry. A new function
    /// frame has its own values and must never reuse these reads.
    pub(super) shared_reads: Option<SharedReads>,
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
            scope,
            fixed_slices: &[],
            hierarchical: &[],
            recover_index_types: false,
            lowered_formals: &[],
            constant_scope: scope,
            value_probe: None,
            folding_value: false,
            checked_operands: Rc::default(),
            tagged_targets: Rc::default(),
            pattern_targets: Rc::default(),
            nominal_types: Rc::default(),
            checked_unused_defaults: Rc::default(),
            in_elaboration_constant: false,
            pattern_origin: PatternOrigin::Expression,
            stream_source: None,
            skipped_reads: None,
            skipped_call_probe: None,
            in_type_reference: false,
            untaken: None,
            at_run_time: false,
            unread_bounds: false,
            queue_last: None,
            queue_constant: false,
            initializer_calls: None,
            checking_parameter_reads: false,
            diags,
            lookup_site: None,
            on_undefined_escape: None,
            pops: None,
            iterator: None,
            spendings: Rc::new(Spendings::default()),
            checked_body_declarations: Rc::default(),
            resolved_formals: Rc::default(),
            checking_body_declarations: false,
            shared_reads: None,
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
    /// [`DataType::Error`] when it reports a diagnostic, but for a legal cast
    /// whose value iapyx does not give: the cast writes its type.
    pub fn type_of(&mut self, expr: &SyntaxNode) -> DataType {
        self.type_with_array_target(expr, None).ty
    }

    /// A hierarchical target has yet to resolve. Check the operands now
    /// and leave its empty braces to the assignment check after resolution.
    pub(crate) fn type_before_target(&mut self, expr: &SyntaxNode) -> DataType {
        self.type_with_array_target(expr, Some(ArrayTarget::Pending))
            .ty
    }

    /// [`Self::type_of`] of `expr` read as the source of an assignment to a
    /// target of `target` (IEEE 1800-2017 §10.8, §10.10): an unpacked array
    /// target makes braces an unpacked array concatenation, and a target
    /// whose type failed gives no sizing rule. `None` reads it on its own.
    pub(crate) fn type_in_target(
        &mut self,
        expr: &SyntaxNode,
        target: Option<&DataType>,
    ) -> DataType {
        let array = match target {
            Some(ty @ DataType::Array(_)) => Some(ArrayTarget::Known {
                ty,
                origin: PatternOrigin::Expression,
            }),
            Some(DataType::Error) => Some(ArrayTarget::Failed),
            _ => None,
        };
        self.type_with_array_target(expr, array).ty
    }

    /// Reads `expr` as a bound of a part-select, or as the width of an
    /// indexed one, which is a constant expression wherever the select is
    /// written (IEEE 1800-2017 §11.5.1), and reports what is wrong with it
    /// as the select of a value does.
    pub(crate) fn check_constant_bound(&mut self, expr: &SyntaxNode) {
        let met = self.diags.undetermined_met();
        self.query(|this| this.range_bound(expr));
        if self.diags.undetermined_met() != met {
            self.check_parameter_reads(expr, None, true);
        }
    }

    /// Reads `operand`, one of the operands of a constant expression that
    /// nests past the depth limit, as `used` says, and gives its type.
    pub(crate) fn check_constant_operand(
        &mut self,
        operand: &SyntaxNode,
        used: OperandUse,
    ) -> DataType {
        let met = self.diags.undetermined_met();
        let element = SyntaxElement::Node(operand.clone());
        let read = self.query(|this| match used {
            OperandUse::Evaluated => this.eval(operand, SELF, true),
            OperandUse::Skipped => this.skipped_logical_operand(&element),
            OperandUse::Untaken => {
                let typed = this.eval(operand, SELF, false);
                if typed.ty != DataType::Error && !this.check_untaken_expression(&element) {
                    return Self::poison();
                }
                typed
            }
        });
        if self.diags.undetermined_met() != met {
            self.check_parameter_reads(operand, None, true);
            return DataType::Error;
        }
        read.ty
    }

    /// Keep the expression's other properties for checks on assignment targets.
    pub(super) fn type_with_array_target(
        &mut self,
        expr: &SyntaxNode,
        array: Option<ArrayTarget<'_>>,
    ) -> Evaluated {
        let met = self.diags.undetermined_met();
        let typed = self.query(|this| this.eval_in(expr, SELF, false, array));
        if self.diags.undetermined_met() != met {
            self.check_parameter_reads(expr, None, false);
            return Self::poison();
        }
        typed
    }

    /// Whether a walk of this evaluator stopped at the depth limit.
    pub(crate) fn depth_limited(&self) -> bool {
        self.spendings.depth_reported.get()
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
        let met = self.diags.undetermined_met();
        let value = self.evaluate_assignment(expr, target, PatternOrigin::Expression);
        if self.diags.undetermined_met() != met {
            self.check_parameter_reads(expr, target, true);
            return None;
        }
        value
    }

    /// The type and the value of the constant expression `expr`, read once
    /// on its own: what [`Self::evaluate`] reads with no target, keeping the
    /// type. A reader that asks for both reports no error twice.
    pub(crate) fn evaluate_whole(&mut self, expr: &SyntaxNode) -> Evaluated {
        self.query(|this| {
            this.pattern_or_new(expr, None, true)
                .unwrap_or_else(|| this.eval(expr, SELF, true))
        })
    }

    /// The type and the value of a streaming concatenation that initializes
    /// a parameter written without a type, which takes the type of its value
    /// (IEEE 1800-2017 §6.20.2). The value alone gives the width where an
    /// operand is dynamically sized (§11.4.14), so the two are read together,
    /// and the initializer is run once. `None` when `expr` is no stream: its
    /// type is then read by [`Self::type_of`]. The type is
    /// [`DataType::Error`] when a diagnostic was reported.
    pub(crate) fn untyped_stream(&mut self, expr: &SyntaxNode) -> Option<Evaluated> {
        stream_at(expr)?;
        let met = self.diags.undetermined_met();
        let read =
            self.query(|this| this.with_stream_source(expr, |this| this.eval(expr, SELF, true)));
        if self.diags.undetermined_met() != met {
            self.check_parameter_reads(expr, None, true);
            return Some(Self::poison());
        }
        Some(read)
    }

    /// Read a parameter initializer against its resolved declaration. The
    /// target shape has already passed elaboration's parameter size checks.
    pub(crate) fn evaluate_parameter(
        &mut self,
        expr: &SyntaxNode,
        target: &DataType,
    ) -> Option<Value> {
        self.with_elaboration_constant(|this| {
            this.evaluate_assignment(expr, Some(target), PatternOrigin::Parameter)
        })
    }

    fn evaluate_assignment(
        &mut self,
        expr: &SyntaxNode,
        target: Option<&DataType>,
        origin: PatternOrigin,
    ) -> Option<Value> {
        self.query(|this| this.assigned_value(expr, target, origin))
    }

    fn assigned_value(
        &mut self,
        expr: &SyntaxNode,
        target: Option<&DataType>,
        origin: PatternOrigin,
    ) -> Option<Value> {
        if let Some(evaluated) = self.recognized(expr, target, true, origin, true) {
            return evaluated.value;
        }
        let Some(target) = target else {
            return self.eval(expr, SELF, true).value;
        };
        let result = self.assignment_source(expr, Some(target), true, origin);
        if result.incompatible_assignment(target, true) {
            self.cannot_take(expr.text_range(), expr.text(), &result.ty, target);
            return None;
        }
        result.value.map(|value| value.convert_to(target))
    }

    /// Read the source of an assignment or of an assignment-like context
    /// (IEEE 1800-2017 §10.8). An array target makes braces an unpacked
    /// array concatenation (§10.10). A streaming
    /// concatenation at the top of `expr`, through any parentheses, does not
    /// extend as an integral value does: in a wider target it is
    /// left-justified and filled with zeros on the right (§11.4.14). Any
    /// other expression is read by [`Self::eval`].
    pub(super) fn assignment_source(
        &mut self,
        expr: &SyntaxNode,
        target: Option<&DataType>,
        want: bool,
        origin: PatternOrigin,
    ) -> Evaluated {
        let ctx = target.map_or(SELF, Context::of_target);
        let array = match target {
            Some(ty @ DataType::Array(_)) => Some(ArrayTarget::Known { ty, origin }),
            Some(DataType::Error) => Some(ArrayTarget::Failed),
            _ => None,
        };
        let mut evaluated =
            self.with_stream_source(expr, |this| this.eval_in(expr, ctx, want, array));
        let Some(target) = ctx.width else {
            return evaluated;
        };
        let Some(stream) = evaluated
            .ty
            .bit_width()
            .filter(|_| stream_at(expr).is_some())
        else {
            return evaluated;
        };
        if stream < target {
            evaluated.ty = DataType::vector(target, Sign::Unsigned);
            evaluated.value = evaluated.value.map(|value| match value {
                Value::Int(bits, sign) => {
                    Value::Int(Vec4::concat(&[&bits, &Vec4::zero(target - stream)]), sign)
                }
                other => other,
            });
        }
        evaluated
    }

    /// Run `read` with the streaming concatenation `expr` is, if it is one,
    /// marked as standing where its width is taken from its value: as the
    /// source of an assignment, the operand of a cast that writes a type or
    /// a size, or an operand of another such stream (IEEE 1800-2017
    /// §11.4.14). Only such a stream reads a dynamically sized operand,
    /// whose width no type gives. What encloses the stream fixes the type of
    /// the result, so a read for the type alone does not run the operand;
    /// an initializer of a parameter without a type, where nothing does, is
    /// read by [`Self::untyped_stream`].
    pub(crate) fn with_stream_source<T>(
        &mut self,
        expr: &SyntaxNode,
        read: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let saved = self.stream_source;
        self.stream_source = stream_at(expr).map(|stream| stream.text_range()).or(saved);
        let result = read(self);
        self.stream_source = saved;
        result
    }

    /// An assignment pattern or a `new` with a size at the top of `expr`,
    /// which takes `target` for its type (only patterns may be grouped)
    /// (IEEE 1800-2017 §10.9, §7.5.1): typed, and evaluated when `want` is
    /// set. `None` for any other expression.
    pub(crate) fn pattern_or_new(
        &mut self,
        expr: &SyntaxNode,
        target: Option<&DataType>,
        want: bool,
    ) -> Option<Evaluated> {
        self.recognized(expr, target, want, PatternOrigin::Expression, true)
    }

    /// Keep elaboration's constant-read and function checks active while reading an operand.
    pub(crate) fn with_elaboration_constant<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
        let saved = std::mem::replace(&mut self.in_elaboration_constant, true);
        let evaluated = read(self);
        self.in_elaboration_constant = saved;
        evaluated
    }

    /// Types `expr` as the right-hand side of an assignment to `target`
    /// without asking for a value: an initializer of a variable or a net is
    /// not a constant expression, so only its type is checked. An assignment
    /// pattern at its top has its elements typed one by one, in the types
    /// the target declares for them, and a `new` with a size at its top
    /// has its size and its value in parentheses typed.
    pub fn check_assignment(&mut self, expr: &SyntaxNode, target: &DataType) {
        self.checked_assignment_source(expr, target, false);
    }

    /// Read the source in its assignment context, before the final conversion.
    /// A pattern target needs the complete value to check its size (§10.9),
    /// even when a queue bound or a stream width is known only at the write.
    pub(super) fn checked_assignment_source(
        &mut self,
        expr: &SyntaxNode,
        target: &DataType,
        want: bool,
    ) -> Evaluated {
        let met = self.diags.undetermined_met();
        let source = self.query(|this| {
            if let Some(result) = this.pattern_or_new(expr, Some(target), want) {
                return result;
            }
            let result =
                this.assignment_source(expr, Some(target), want, PatternOrigin::Expression);
            if result.incompatible_assignment(target, want) {
                this.cannot_take(expr.text_range(), expr.text(), &result.ty, target);
                return Self::poison();
            }
            result
        });
        if want && self.diags.undetermined_met() != met {
            self.check_parameter_reads(expr, Some(target), true);
            return Self::poison();
        }
        source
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
        self.assignment_pattern_in(expr, target, want, PatternOrigin::Expression)
    }

    /// [`Self::assignment_pattern`] under the conversion rules of `origin`.
    pub(super) fn assignment_pattern_in(
        &mut self,
        expr: &SyntaxNode,
        target: Option<&DataType>,
        want: bool,
        origin: PatternOrigin,
    ) -> Option<Evaluated> {
        self.recognized(expr, target, want, origin, false)
    }

    /// The parser has already diagnosed this expression. Its target and
    /// value cannot supply further information about the invalid syntax.
    pub(super) fn recovered_expression(&mut self, node: &SyntaxNode) -> Option<Evaluated> {
        node.contains_error_node().then(|| {
            self.diags.encountered_syntax_error = true;
            Self::poison()
        })
    }

    /// Read a target-typed pattern or allocation. Only a pattern can be
    /// enclosed in parentheses. Each pair of parentheses and the construct
    /// itself consume one level of the depth budget. Ordinary evaluation
    /// reports any depth error if this walk reaches the limit.
    fn recognized(
        &mut self,
        expr: &SyntaxNode,
        target: Option<&DataType>,
        want: bool,
        origin: PatternOrigin,
        with_new: bool,
    ) -> Option<Evaluated> {
        if let Some(error) = self.recovered_expression(expr) {
            return Some(error);
        }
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
            let top = match node.kind() {
                SyntaxKind::ASSIGN_PATTERN => ast::AssignPattern::cast(node).map(Top::Pattern),
                // Without a target the expression is reported where it is
                // evaluated on its own.
                SyntaxKind::TAGGED_EXPR if target.is_some() => {
                    ast::TaggedExpr::cast(node).map(Top::Tagged)
                }
                // The branches of a conditional, or the corners of a
                // `min:typ:max`, that are tagged union expressions or
                // assignment patterns take the target (IEEE 1800-2017
                // §10.8). It is read as any other conditional or
                // `min:typ:max` is.
                SyntaxKind::CONDITIONAL_EXPR | SyntaxKind::MIN_TYP_MAX => {
                    if let Some(target) = target {
                        self.give_context_type(&node, target);
                        self.give_pattern_type(&node, target, origin);
                    }
                    None
                }
                SyntaxKind::NEW_EXPR if with_new && depth == start_depth => {
                    ast::NewExpr::cast(node)
                        .and_then(|new| new.size().map(|size| Top::New(new, size)))
                }
                _ => None,
            }?;
            self.spendings.depth.set(depth + 1);
            let evaluated = match top {
                Top::Pattern(pattern) => self.evaluate_pattern(&pattern, target, want, origin),
                Top::New(new, size) => self.new_elements(&new, &size, target, want),
                Top::Tagged(tagged) => self.tagged_value(&tagged, target, want, origin),
            };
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
            scope,
            fixed_slices: &[],
            hierarchical: &[],
            recover_index_types: false,
            lowered_formals: &[],
            constant_scope: scope,
            value_probe: None,
            folding_value: self.folding_value,
            checked_operands: Rc::clone(&self.checked_operands),
            tagged_targets: Rc::clone(&self.tagged_targets),
            pattern_targets: Rc::clone(&self.pattern_targets),
            nominal_types: Rc::clone(&self.nominal_types),
            checked_unused_defaults: Rc::clone(&self.checked_unused_defaults),
            in_elaboration_constant: false,
            pattern_origin: PatternOrigin::Expression,
            stream_source: None,
            skipped_reads: self.skipped_reads.clone(),
            skipped_call_probe: self.skipped_call_probe,
            in_type_reference: false,
            // A body is read as it stands, wherever a call of it is written.
            untaken: None,
            at_run_time: false,
            unread_bounds: false,
            queue_last: None,
            queue_constant: false,
            initializer_calls: self.initializer_calls,
            checking_parameter_reads: self.checking_parameter_reads,
            diags: self.diags,
            lookup_site: self.lookup_site,
            on_undefined_escape: self.on_undefined_escape,
            // A new function has its own frame: no queue of it is popped.
            pops: None,
            iterator: None,
            spendings: Rc::clone(&self.spendings),
            checked_body_declarations: Rc::clone(&self.checked_body_declarations),
            resolved_formals: Rc::clone(&self.resolved_formals),
            checking_body_declarations: self.checking_body_declarations,
            shared_reads: None,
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

    /// Reads in `scope`, a layer of names above the scope this evaluator
    /// reads in, keeping the context the expression stands in.
    fn over_scope<T>(
        &mut self,
        scope: &dyn Resolver,
        constant_scope: &dyn Resolver,
        body: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T {
        let shared_reads = self.shared_reads.clone();
        let (queue_last, queue_constant) = (self.queue_last, self.queue_constant);
        let (value_probe, untaken) = (self.value_probe, self.untaken);
        let at_run_time = self.at_run_time;
        let (pops, iterator) = (self.pops, self.iterator);
        let (hierarchical, fixed_slices) = (self.hierarchical, self.fixed_slices);
        let (lowered_formals, recover_index_types) =
            (self.lowered_formals, self.recover_index_types);
        let in_elaboration_constant = self.in_elaboration_constant;
        let in_type_reference = self.in_type_reference;
        let pattern_origin = self.pattern_origin;
        let unread_bounds = self.unread_bounds;
        let mut inner = self.in_scope(scope);
        inner.constant_scope = constant_scope;
        inner.shared_reads = shared_reads;
        inner.queue_last = queue_last;
        inner.queue_constant = queue_constant;
        inner.value_probe = value_probe;
        inner.untaken = untaken;
        inner.at_run_time = at_run_time;
        inner.pops = pops;
        inner.iterator = iterator;
        inner.hierarchical = hierarchical;
        inner.fixed_slices = fixed_slices;
        inner.lowered_formals = lowered_formals;
        inner.recover_index_types = recover_index_types;
        inner.in_elaboration_constant = in_elaboration_constant;
        inner.in_type_reference = in_type_reference;
        inner.pattern_origin = pattern_origin;
        inner.unread_bounds = unread_bounds;
        body(&mut inner)
    }

    /// Reads with `names` in scope, above the scope this evaluator reads in.
    pub(super) fn with_local_names<T>(
        &mut self,
        names: &LocalNames,
        body: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T {
        if names.is_empty() {
            return body(self);
        }
        let (parent, constant_parent) = (self.scope, self.constant_scope);
        let scope = LocalScope {
            parent,
            names,
            values: true,
        };
        let constants = LocalScope {
            parent: constant_parent,
            names,
            values: false,
        };
        self.over_scope(&scope, &constants, body)
    }

    /// Read a declaration-time constant in the current type-reference context.
    pub(super) fn in_constant_scope(&mut self) -> Evaluator<'_> {
        let in_elaboration_constant = self.in_elaboration_constant;
        let in_type_reference = self.in_type_reference;
        let shared_reads = self.shared_reads.clone();
        // The types elaboration resolved hold in a constant expression too,
        // as in the `$bits(u.bus)` of a replication count (§20.6.2).
        let (hierarchical, fixed_slices) = (self.hierarchical, self.fixed_slices);
        let queue_last = self.queue_last.filter(|_| self.queue_constant);
        let queue_constant = self.queue_constant;
        let mut inner = self.in_scope(self.constant_scope);
        inner.hierarchical = hierarchical;
        inner.fixed_slices = fixed_slices;
        inner.in_elaboration_constant = in_elaboration_constant;
        inner.shared_reads = shared_reads;
        inner.in_type_reference = in_type_reference;
        inner.queue_last = queue_last;
        inner.queue_constant = queue_constant;
        inner
    }

    /// Spends one step of the budget of the evaluation on `what`: a statement
    /// of a constant function, or the `with` clause of an array method read
    /// for one element. `false` after reporting that the budget is spent.
    pub(super) fn spend_step(&mut self, range: TextRange, what: &str) -> bool {
        let spent = if self.checking_body_declarations {
            &self.spendings.declaration_steps
        } else {
            &self.spendings.steps
        };
        let steps = spent.get() + 1;
        spent.set(steps);
        if steps <= self.options.max_steps {
            return true;
        }
        self.diags.evaluation_limited = true;
        self.diags.error(
            range,
            format!(
                "{what} did not finish within {} statements",
                self.options.max_steps
            ),
        );
        false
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
    /// holds. A lone token is a string literal or a keyword literal. An
    /// attribute instance the parser attached to the wrapper stands before
    /// the operand, which it reports; the operand is what remains.
    pub(crate) fn unwrap(node: &SyntaxNode) -> Unwrapped {
        if node.kind() != SyntaxKind::EXPR {
            return match node.first_token() {
                Some(_) => Unwrapped::Node(node.clone()),
                None => Unwrapped::Empty(node.text_range()),
            };
        }
        match node
            .children_with_tokens()
            .find(|element| !element.is_trivia() && element.kind() != SyntaxKind::ATTRIBUTE)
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
