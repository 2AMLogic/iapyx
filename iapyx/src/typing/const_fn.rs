//! Constant functions: a function called where a constant is needed, run on
//! constant arguments while the design is elaborated (IEEE 1364-2005
//! §10.3.5; IEEE 1800-2017 §13.4).
//!
//! The body runs as a small straight-line program. Its variables are the
//! arguments, what the body declares and the function's own name, which
//! holds the result; nothing outside them is assigned, and a hierarchical
//! name is not read. Every statement and every pass of a loop costs a step
//! of a budget, so a loop that never ends is reported, not waited for.

mod case_matches;
mod concat_target;
mod formals;
mod validate;

pub(crate) use formals::ArgumentType;

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::{TextRange, TextSize};
use iapyx_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};
use iapyx_value::{Bit, Sign};

use crate::body_rules::{self, Rule};
use crate::typing::case::{CaseComparison, DontCares};
use crate::typing::const_fn::concat_target::TargetType;
use crate::typing::data_type::{ArrayDimension, DataType, ElementType, Range, VectorType};
use crate::typing::declaration::{bind_enum_names, bind_typedef, declares_enum, signing_only};
use crate::typing::diagnostics::Diagnostics;
use crate::typing::evaluator::{
    Evaluated, Evaluator, Options, PatternOrigin, Spendings, ValueProbe, SELF,
};
use crate::typing::expr::{
    contains_call_or, counts_from_last, part_select_operator, position_counts_from_last,
    value_selections, variable_read, whole_expression, Bound, ReadPath, Selected, Selection,
    COUNT_CHANGED,
};
use crate::typing::literal::MAX_WIDTH;
use crate::typing::methods::{
    array_receiver, array_written, bare_method_name, bare_write_name, deferred_array_method,
    dotted_method_name, gives_no_value, has_no_methods, iterated_key, method_of, no_such_method,
    putc, sorted_keys, string_byte, string_written, wildcard_index, writing_method, ArrayMethod,
    EnumMethod, Method, MethodCall,
};
use crate::typing::operators::Operand;
use crate::typing::pattern_target::{self, PatternTarget};
use crate::typing::reductions::{children_in_scope, Reduction};
use crate::typing::scope::{identifier_key, Binding, ConstantName, FunctionScope, Resolver};
use crate::typing::system::{constant_function, queries_type};
use crate::typing::value::{AggregateSize, Value};

/// A call of a method that writes a dynamic array or a queue in a constant
/// function (IEEE 1800-2017 §7.5, §7.10.2): the variable of the frame, the
/// type of the array and the selects that reach it, the method, and its
/// arguments read in the types of its formal arguments.
struct ArrayCall {
    name: String,
    ty: DataType,
    path: Target,
    method: ArrayMethod,
    args: Vec<Option<Value>>,
}

/// A call that finds a key of an associative array, as the evaluator reads
/// it (IEEE 1800-2017 §7.8): the method, the call, where its name is
/// written, the value it is called on, and its resolved receiver path
/// when the argument may change that value.
struct KeyCall<'a> {
    method: ArrayMethod,
    call: &'a MethodCall<'a>,
    name: &'a SyntaxNode,
    receiver: &'a Evaluated,
    receiver_path: Option<&'a ReadPath<'a>>,
}

/// What a statement leaves the function in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flow {
    Next,
    Returned,
    Broken,
    Continued,
    Disabled(TextRange),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FrameMode {
    Signature,
    Execute,
    CheckConstant,
    CheckSkipped,
    CheckRuntime,
    // Check foreach headers and call arguments in their lexical scopes before execution.
    CheckDeclarations,
}

#[derive(Clone, Default)]
pub(super) struct BodyDeclarations {
    parameters: HashMap<TextRange, Vec<(String, Binding)>>,
    case_patterns: HashMap<TextRange, case_matches::Resolved>,
    /// The patterns of the `matches` terms of conditional statements.
    predicate_patterns: HashMap<TextRange, case_matches::PredicatePattern>,
    /// The comparison of each pattern-matching case with a constant pattern.
    case_comparisons: HashMap<TextRange, CaseComparison>,
}

type ResolvedDeclarations = Rc<BodyDeclarations>;
/// Separate syntax trees can contain function declarations at the same range.
pub(super) type CheckedBodyDeclarations =
    HashMap<TextRange, Vec<(ast::FunctionDecl, ResolvedDeclarations)>>;

/// The argument types of each function, by the range of its declaration, as
/// [`CheckedBodyDeclarations`] holds the parameters of its body.
#[derive(Default)]
pub(super) struct ResolvedFormals(HashMap<TextRange, Vec<(ast::FunctionDecl, ResolvedSignature)>>);

/// The type of each argument, by position, and the calls that finding the
/// types made.
#[derive(Clone)]
struct ResolvedSignature {
    types: Vec<Option<DataType>>,
    /// The functions this added to those an initializer has to check. `None`
    /// when no initializer collected them.
    calls: Option<Vec<ast::FunctionDecl>>,
}

impl ResolvedFormals {
    /// The types resolved for `function` with its calls collected or not, as
    /// `collected` says.
    fn get(&self, function: &ast::FunctionDecl, collected: bool) -> Option<&ResolvedSignature> {
        self.0
            .get(&function.syntax().text_range())?
            .iter()
            .find(|(decl, formals)| decl == function && formals.calls.is_some() == collected)
            .map(|(_, formals)| formals)
    }

    fn insert(&mut self, function: &ast::FunctionDecl, formals: ResolvedSignature) {
        self.0
            .entry(function.syntax().text_range())
            .or_default()
            .push((function.clone(), formals));
    }
}

/// The arguments of one call by the ports they supply, before any is read.
struct MatchedArguments {
    ports: Vec<ast::TfPort>,
    /// The argument written for each port, `None` where its default applies.
    actuals: Vec<Option<ast::Arg>>,
    port_types: Vec<Option<DataType>>,
}

/// What is left to do after `statement` ran. A `disable` ends the statement
/// that opens the block it names, whatever its kind, and the one after it
/// runs next (IEEE 1800-2017 §9.3.5, §9.6.2).
fn after_disable(statement: &ast::Stmt, ran: Ran) -> Ran {
    match ran {
        Ok(Flow::Disabled(target))
            if statement
                .block_scope()
                .is_some_and(|(block, _)| block.text_range() == target) =>
        {
            Ok(Flow::Next)
        }
        ran => ran,
    }
}

/// The bindings of a function body.
struct Frame<'a> {
    declaring_scope: FunctionScope<'a>,
    /// The function's name, which holds its result.
    name: String,
    /// Shared with the evaluators that read the body, so that a pop of a
    /// queue written as an operand of a larger expression writes the queue
    /// while that expression is read.
    bindings: RefCell<BTreeMap<String, Local>>,
    shadowed: Vec<Vec<(String, Option<Local>)>>,
    /// Local parameters and constant case patterns resolved before execution.
    declarations: ResolvedDeclarations,
    disable_targets: validate::DisableTargets,
    mode: FrameMode,
    /// Names whose initial values could change before a predicate. Populated
    /// when a skipped call needs to fold its predicates.
    modified_locals: Option<HashSet<String>>,
    /// Whether the two logs below are kept, as the argument types of a
    /// constant call are resolved ([`super::formals`]).
    recording: Cell<bool>,
    /// The names read through the frame whose binding is unread, since the
    /// last read began.
    unread: RefCell<Vec<String>>,
    /// Each name bound since the last read began, with what it held before.
    bound: RefCell<Vec<(String, Option<Local>)>>,
}

#[derive(Clone)]
enum Local {
    FunctionResult(Binding, Option<AggregateSize>),
    Variable(Binding, Option<AggregateSize>),
    /// A `const` variable of the function: read as a variable, never written,
    /// not even by a pop an expression reads (IEEE 1800-2017 §6.20.6).
    ReadOnly(Binding),
    /// A parameter, typedef or enum literal, available in later declarations.
    ConstantOrType(Binding),
}

impl Local {
    fn binding(&self) -> &Binding {
        match self {
            Self::FunctionResult(binding, _)
            | Self::Variable(binding, _)
            | Self::ReadOnly(binding)
            | Self::ConstantOrType(binding) => binding,
        }
    }
}

/// The scope of a call: the frame's bindings, above the scope where the
/// function was declared. Locals shadow bindings in that scope. A runtime
/// function can also look up hierarchical names in the declaring scope.
struct Locals<'a> {
    parent: &'a dyn Resolver,
    /// The function's name, the last part of the scope `%m` writes.
    name: &'a str,
    bindings: &'a RefCell<BTreeMap<String, Local>>,
    read_values: bool,
    constant_function: bool,
    recording: &'a Cell<bool>,
    unread: &'a RefCell<Vec<String>>,
}

/// A binding the frame holds only to hide the name around the function
/// until what it declares can be read. The error type is the whole test,
/// so a name that has it for another reason, as `reg w [zz-1:0];` gives
/// `w`, reads as unread too, and a declaration that names it waits with
/// the diagnostics of its reading dropped. That loses no report: the error
/// that gave the name its type is reported where the name is bound, and a
/// declaration that waits is read again, once what it named is complete or
/// by the walk of the body the call makes once every argument has its
/// type. An argument completed from such a name never has one; the walk of
/// the body ends with that error alone, and names an argument completed
/// from a circle only where it reported none ([`formals`]).
fn unread(local: &Local) -> bool {
    match local.binding() {
        Binding::Type(ty) => *ty == DataType::Error,
        binding => binding.ty() == Some(&DataType::Error),
    }
}

impl Resolver for Locals<'_> {
    fn enclosing(&self) -> Option<&dyn Resolver> {
        Some(self.parent)
    }

    /// A function is a scope of its own (IEEE 1800-2017 §23.9).
    fn scope_name(&self) -> Option<String> {
        let outer = self.parent.scope_name()?;
        Some(format!("{outer}.{}", self.name))
    }

    fn reference_error(&self, name: &str, at: TextRange) -> Option<String> {
        if self.bindings.borrow().contains_key(identifier_key(name)) {
            None
        } else {
            self.parent.reference_error(name, at)
        }
    }

    fn non_value_error(&self, name: &str) -> Option<String> {
        if self.bindings.borrow().contains_key(identifier_key(name)) {
            None
        } else {
            self.parent.non_value_error(name)
        }
    }

    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        let (name, rest) = path.split_first()?;
        let bindings = self.bindings.borrow();
        let found = bindings.get(identifier_key(name));
        if self.recording.get() && found.is_some_and(unread) {
            self.unread
                .borrow_mut()
                .push(identifier_key(name).to_owned());
        }
        match found {
            Some(_) if !rest.is_empty() => None,
            Some(
                Local::Variable(binding, _)
                | Local::FunctionResult(binding, _)
                | Local::ReadOnly(binding),
            ) if !self.read_values => binding.ty().cloned().map(Binding::variable),
            Some(local) => Some(local.binding().clone()),
            None if rest.is_empty() || !self.constant_function => self.parent.lookup(path),
            None => None,
        }
    }

    fn is_constant_function(&self) -> bool {
        self.constant_function
    }

    fn permits_function_local_reads(&self) -> bool {
        self.constant_function && self.read_values
    }

    fn is_const_variable(&self, name: &str) -> bool {
        matches!(
            self.bindings.borrow().get(identifier_key(name)),
            Some(Local::ReadOnly(_))
        )
    }

    fn is_unvalued_local(&self, name: &str) -> bool {
        match self.bindings.borrow().get(identifier_key(name)) {
            Some(
                Local::Variable(binding, _)
                | Local::FunctionResult(binding, _)
                | Local::ReadOnly(binding),
            ) => !self.read_values || matches!(binding, Binding::Value { value: None, .. }),
            Some(Local::ConstantOrType(_)) | None => false,
        }
    }

    /// The function's own name is a variable of the frame; a call of it is
    /// still a call of the function.
    fn function(&self, path: &[&str]) -> Option<ast::FunctionDecl> {
        let (name, rest) = path.split_first()?;
        if self.constant_function && !rest.is_empty() {
            return None;
        }
        let is_result = matches!(
            self.bindings.borrow().get(identifier_key(name)),
            None | Some(Local::FunctionResult(..))
        );
        if is_result {
            self.parent.function(path)
        } else {
            None
        }
    }
}

/// Values that determine which reads a call in a skipped operand would make.
/// Each call caches folds of its own actuals. A default's type lookups never
/// need to populate this cache.
#[derive(Clone, Copy)]
struct ArgumentValues<'a> {
    caller: &'a dyn Resolver,
    options: Options,
    spendings: &'a Spendings,
    before: usize,
    ports: &'a [ast::TfPort],
    actuals: &'a [Option<ast::Arg>],
    by_name: &'a HashMap<&'a str, (usize, OnceCell<Option<Value>>)>,
}

impl ArgumentValues<'_> {
    fn value(&self, name: &str, ty: &DataType, scope: &SignatureScope<'_>) -> Option<Value> {
        let (index, value) = self.by_name.get(name)?;
        value
            .get_or_init(|| {
                // Each speculative fold gets its own statement allowance.
                // Keep the enclosing depth when one argument needs another.
                let spendings = Rc::new(Spendings {
                    depth: self.spendings.depth.clone(),
                    calls: self.spendings.calls.clone(),
                    ..Spendings::default()
                });
                // A supplied expression belongs to the caller. An earlier
                // omitted default can see only the formals preceding it.
                let earlier = SignatureScope {
                    values: Some(ArgumentValues {
                        before: *index,
                        spendings: &spendings,
                        ..*self
                    }),
                    default: Some((self.ports, *index)),
                    ..*scope
                };
                let supplied = self.actuals[*index].as_ref();
                let scope = if supplied.is_some() {
                    self.caller
                } else {
                    &earlier
                };
                let mut diagnostics = Diagnostics::new();
                let mut probe = Evaluator::with_options(scope, &mut diagnostics, self.options);
                probe.spendings = Rc::clone(&spendings);
                probe.value_probe = Some(ValueProbe::SkippedOperand);
                probe.folding_value = true;
                let value = match supplied {
                    Some(arg) => probe.argument_typed(arg, ty, true).value,
                    None => probe.evaluate(&self.ports[*index].default_value()?, Some(ty)),
                };
                if diagnostics.is_empty() {
                    value.map(|v| v.convert_to(ty))
                } else {
                    None
                }
            })
            .clone()
    }
}

/// The scope of a default value: the arguments a call has bound so far, and
/// outside them the scope where the function was declared. A default is
/// written in the function, so a name in it is the argument declared before
/// it when there is one, whatever the declaring scope declares by that name:
/// the local item is the one used (IEEE 1800-2017 §23.9). Every other name
/// is read where the function was declared and never where it is called
/// (§13.5.3). Lowering reads a default the same way, in the scope of the
/// subroutine.
///
/// An argument is a variable of the function, whatever the call bound to
/// it. The default of a constant function shall be a constant expression
/// (§13.4.3), and a variable is no operand of one (§11.2.1), so a call read
/// for its value gives the default the type of an argument and not its
/// value (`constant_call`): `$bits(a)` is read, and `a + 1` is refused at
/// the name. A call read for its type alone binds no values, so a dimension
/// an argument selects stays unknown. A call in a skipped operand reads the
/// default with the values it would bind.
///
/// ANSI port types use the same lookup with only the earlier argument
/// types. A non-ANSI port sees the parameters and variable types declared
/// before it in the body. In both cases free names in a port range are
/// resolved in the declaring scope (§6.9.1, §11.2.1).
struct SignatureScope<'a> {
    parent: &'a dyn Resolver,
    names: SignatureNames<'a>,
    values: Option<ArgumentValues<'a>>,
    /// The call is read for its value, as a constant function call.
    constant_call: bool,
    /// The ports of the function and the position of the one whose default
    /// is read in this scope. An argument declared after it is not declared
    /// yet where the default stands (IEEE 1800-2017 §6.5). `None` where the
    /// scope reads no default, as for the type of a port.
    default: Option<(&'a [ast::TfPort], usize)>,
}

/// The scope of a task or a function before its arguments are declared. The
/// name of a block of the body stands for the whole of it (IEEE 1800-2017
/// §3.13 f), §23.9), so it hides an enclosing object from the signature.
struct LabeledScope<'a> {
    outer: &'a dyn Resolver,
    subroutine: &'a ast::FunctionDecl,
    labels: HashSet<String>,
}

impl<'a> LabeledScope<'a> {
    fn new(outer: &'a dyn Resolver, subroutine: &'a ast::FunctionDecl) -> Self {
        let labels = ast::block_names(subroutine.syntax())
            .into_iter()
            .filter_map(|(_, label)| Some(identifier_key(label.first_token_text()?).to_owned()))
            .collect();
        Self {
            outer,
            subroutine,
            labels,
        }
    }

    fn hides(&self, name: &str) -> bool {
        self.labels.contains(identifier_key(name))
    }
}

impl Resolver for LabeledScope<'_> {
    fn enclosing(&self) -> Option<&dyn Resolver> {
        Some(self.outer)
    }

    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        match path {
            [name] if self.hides(name) => Some(Binding::variable(DataType::Error)),
            [name, ..] if self.hides(name) => None,
            _ => self.outer.lookup(path),
        }
    }

    fn lookup_type(&self, path: &[&str]) -> Option<Binding> {
        match path {
            [name, ..] if self.hides(name) => self.lookup(path),
            _ => self.outer.lookup_type(path),
        }
    }

    fn reference_error(&self, name: &str, at: TextRange) -> Option<String> {
        if self.hides(name) {
            return self.non_value_error(name);
        }
        self.outer.reference_error(name, at)
    }

    fn non_value_error(&self, name: &str) -> Option<String> {
        if self.hides(name) {
            return Some(validate::block_read(name));
        }
        self.outer.non_value_error(name)
    }

    /// The signature reads its free names here, and those of every other
    /// function where that one is declared.
    fn declaring_scope_of(&self, function: &ast::FunctionDecl) -> Option<&dyn Resolver> {
        (function != self.subroutine).then(|| {
            self.outer
                .declaring_scope_of(function)
                .unwrap_or(self.outer)
        })
    }
}

/// The declarations of the function a signature reads by name.
#[derive(Clone, Copy)]
enum SignatureNames<'a> {
    /// The arguments bound so far, for a default value or an ANSI port.
    Arguments(&'a BTreeMap<String, Binding>),
    /// What the body declares, for a port the body declares.
    Body {
        locals: &'a BTreeMap<String, Local>,
        /// Where the body declares each name, and the port being read: a
        /// name declared below the port is not one it reads.
        above: Option<(&'a BTreeMap<String, TextSize>, TextSize)>,
        /// Where to note a name read while its declaration waits ([`unread`]).
        unread: Option<&'a RefCell<Vec<String>>>,
    },
}

impl SignatureScope<'_> {
    /// What the function declares as `name` before the default or the port
    /// being read, when it declares the name there.
    fn local(&self, name: &str) -> Option<&Binding> {
        let key = identifier_key(name);
        let binding = match self.names {
            SignatureNames::Arguments(bound) => bound.get(key)?,
            SignatureNames::Body {
                above: Some((declared, port)),
                ..
            } if declared.get(key).is_none_or(|at| *at >= port) => return None,
            SignatureNames::Body {
                locals,
                unread: log,
                ..
            } => {
                let local = locals.get(key)?;
                if let Some(log) = log.filter(|_| unread(local)) {
                    log.borrow_mut().push(key.to_owned());
                }
                local.binding()
            }
        };
        if let Some(values) = self.values {
            let (index, _) = values.by_name.get(key)?;
            return (*index < values.before).then_some(binding);
        }
        Some(binding)
    }

    /// The error of the default of the port at `position` when it names an
    /// argument declared after it. The argument is not declared yet where the
    /// default stands (IEEE 1800-2017 §6.5), so a name the declaring scope
    /// declares is read there, as the search of §23.9 continues, and one
    /// nothing declares names nothing yet.
    fn declared_after_default(
        &self,
        ports: &[ast::TfPort],
        position: usize,
        name: &str,
    ) -> Option<String> {
        let later = ports[position + 1..].iter().any(|port| {
            port.name()
                .is_some_and(|declared| identifier_key(declared) == identifier_key(name))
        });
        (later && !self.parent.declares(name))
            .then(|| used_before_declaration(name, ports[position].name()))
    }
}

impl Resolver for SignatureScope<'_> {
    fn enclosing(&self) -> Option<&dyn Resolver> {
        Some(self.parent)
    }

    fn reference_error(&self, name: &str, at: TextRange) -> Option<String> {
        if self.local(name).is_some() {
            return None;
        }
        if let Some(error) = self.parent.reference_error(name, at) {
            return Some(error);
        }
        // A default is that of a constant function whatever the call (§13.4.3).
        let (ports, position) = self.default?;
        self.declared_after_default(ports, position, name)
            .or_else(|| self.parent.non_value_error(name))
    }

    fn non_value_error(&self, name: &str) -> Option<String> {
        self.local(name)
            .is_none()
            .then(|| self.parent.non_value_error(name))
            .flatten()
    }

    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        let (name, rest) = path.split_first()?;
        match self.local(name) {
            Some(_) if !rest.is_empty() => None,
            Some(binding) if self.constant_call => binding.ty().cloned().map(Binding::variable),
            Some(Binding::Value { ty, value: None }) => Some(Binding::Value {
                ty: ty.clone(),
                value: self
                    .values
                    .and_then(|values| values.value(identifier_key(name), ty, self)),
            }),
            Some(binding) => Some(binding.clone()),
            None => self.parent.lookup(path),
        }
    }

    fn lookup_type(&self, path: &[&str]) -> Option<Binding> {
        let (name, rest) = path.split_first()?;
        match self.local(name) {
            Some(_) if !rest.is_empty() => None,
            Some(binding) if self.constant_call => binding.ty().cloned().map(Binding::variable),
            Some(binding) => Some(binding.clone()),
            None => self.parent.lookup_type(path),
        }
    }

    fn constant_name(&self, name: &str) -> ConstantName {
        match self.local(name) {
            Some(Binding::Value { .. }) if self.constant_call => ConstantName::Variable,
            Some(Binding::Value { value: None, .. }) => ConstantName::Variable,
            Some(Binding::Value { .. } | Binding::Type(_)) => ConstantName::ConstantOrType,
            Some(Binding::Function(_)) => ConstantName::Other,
            None => self.parent.constant_name(name),
        }
    }

    fn constant_name_at(&self, name: &str, at: TextRange) -> ConstantName {
        match self.local(name) {
            Some(_) => self.constant_name(name),
            None => self.parent.constant_name_at(name, at),
        }
    }

    fn is_hierarchical_receiver(&self, name: &str) -> bool {
        self.local(name).is_none() && self.parent.is_hierarchical_receiver(name)
    }

    /// An argument hides a function of its name, so a call of the name in a
    /// default calls nothing.
    fn function(&self, path: &[&str]) -> Option<ast::FunctionDecl> {
        match path.first().and_then(|name| self.local(name)) {
            Some(_) => None,
            None => self.parent.function(path),
        }
    }

    fn is_const_variable(&self, name: &str) -> bool {
        self.local(name).is_none() && self.parent.is_const_variable(name)
    }

    fn is_unvalued_local(&self, name: &str) -> bool {
        self.local(name).is_some()
            && matches!(
                self.lookup(&[name]),
                Some(Binding::Value { value: None, .. })
            )
    }

    fn is_net(&self, name: &str) -> bool {
        self.local(name).is_none() && self.parent.is_net(name)
    }
}

/// The error of a default that names an argument of its function declared
/// after it: the argument is not declared yet where the default stands
/// (IEEE 1800-2017 §6.5).
fn used_before_declaration(name: &str, argument: Option<&str>) -> String {
    let default = argument.map_or_else(
        || "the default of an argument".to_owned(),
        |argument| format!("the default of argument `{argument}`"),
    );
    format!(
        "`{name}` is used before its declaration: {default} reads an argument declared after it \
         (IEEE 1800-2017 §6.5)"
    )
}

/// What running a statement ended in: the flow, or `Err` when a diagnostic
/// was reported.
type Ran = Result<Flow, ()>;

/// Reachability in the outermost frame of a speculative call. Nested calls
/// may supply values, within the usual limits and without following recursion.
#[derive(Default)]
pub(super) struct SkippedCallProbe {
    /// The invocations in progress. A repeat of a declaration with the same
    /// argument values cannot end; one with other values may.
    functions: RefCell<Vec<(ast::FunctionDecl, Vec<Binding>)>>,
    statements: RefCell<HashSet<TextRange>>,
    returned: Cell<bool>,
    /// The calls that this probe, the probes it runs inside and those they
    /// ran have followed, with what each found.
    probed: Rc<RefCell<Vec<ProbedCall>>>,
    /// How many probes this one runs inside.
    depth: usize,
    /// A reached array query rejected its dimension during the probe.
    pub(super) invalid_dimension: Cell<bool>,
}

/// A call a probe followed: the function and the values of its arguments.
struct ProbedCall {
    function: ast::FunctionDecl,
    arguments: Vec<Binding>,
    found: Probed,
}

/// What a probe of a skipped call found.
#[derive(Clone)]
enum Probed {
    /// The call ran to its end, and each read it reached is legal. A call
    /// met again while it is still followed has this too: what it reaches
    /// is what the probe in progress checks.
    Checked,
    /// The call reached an invalid read of a value.
    Invalid(Diagnostics),
    /// The call returned a value the probe could not read, and never
    /// reached these statements.
    Returned(Vec<SyntaxNode>),
    /// The probe stopped at a limit or at another error. Every statement
    /// is held to the static checks.
    Unknown,
}

/// How deep a skipped operand of a call that a probe follows may lead to
/// another. It ends a recursion that never does. A level takes more stack
/// than a call that runs, so this is less than
/// [`Options::max_call_depth`](crate::typing::Options::max_call_depth).
const MAX_PROBE_DEPTH: usize = 32;

/// How many calls the probes inside one skipped call may follow. It ends a
/// recursion that calls itself more than once at each level, with other
/// arguments each time.
const MAX_PROBED_CALLS: usize = 1024;

/// Whether a value may be read as a condition.
fn readable_as_truth(ty: &DataType) -> bool {
    ty.is_integral() || ty.is_real() || *ty == DataType::String
}

impl<'a> Evaluator<'a> {
    /// Check constant reads after evaluation, permitting type-query operands
    /// to name variables. The evaluator itself checks conditional operands in
    /// their selected or unevaluated contexts.
    pub(crate) fn check_constant_expression(&mut self, node: &SyntaxNode) -> bool {
        self.check_constant_reads(node, true)
    }

    /// Type a skipped logical operand, then check the reads its value would
    /// require. A string expression under `$bits` needs a value even though
    /// the query and any referenced functions are never run. An operand in
    /// the body of a constant function that runs is held to the same rule:
    /// the functions it calls are constant functions too (§13.4.3).
    pub(super) fn skipped_logical_operand(&mut self, operand: &SyntaxElement) -> Evaluated {
        let SyntaxElement::Node(node) = operand else {
            return self.eval_element(operand, SELF, false);
        };
        let in_body = self.scope.permits_function_local_reads();
        if self.value_probe.is_some()
            || in_body
                && (self.folding_value
                    || self.checked_operands.borrow().contains(node)
                    || !std::iter::once(node.clone())
                        .chain(node.descendants())
                        .any(|node| node.kind() == SyntaxKind::CALL))
        {
            return self.eval_element(operand, SELF, false);
        }
        self.skipped_expression(node, None, &mut Vec::new())
    }

    fn skipped_expression(
        &mut self,
        node: &SyntaxNode,
        target: Option<&DataType>,
        active_defaults: &mut Vec<ast::FunctionDecl>,
    ) -> Evaluated {
        let reads = std::rc::Rc::default();
        let outer_reads = self.skipped_reads.replace(std::rc::Rc::clone(&reads));
        let result = loop {
            let typed = match target {
                Some(target) => self.port_default(node, target, false),
                None => self.eval(node, SELF, false),
            };
            if typed.ty == DataType::Error {
                break Self::poison();
            }
            // A void call cannot supply a port default, regardless of its body.
            if target.is_some() && typed.ty == DataType::Void {
                break typed;
            }
            match self.check_skipped_reads(node, &reads, active_defaults) {
                Ok(true) => {
                    if !reads.borrow_mut().fold_deferred_dimensions() {
                        // A loop reads an operand of a body many times. One
                        // that passed on types alone passes on any values.
                        if self.scope.permits_function_local_reads()
                            && !reads.borrow().used_values()
                        {
                            self.checked_operands.borrow_mut().push(node.clone());
                        }
                        break typed;
                    }
                }
                Ok(false) => break Self::poison(),
                Err(error) => {
                    if !reads.borrow_mut().retry(error.range()) {
                        break self.invalid_function_body(error);
                    }
                }
            }
        };
        self.skipped_reads = outer_reads;
        result
    }

    fn check_skipped_reads(
        &mut self,
        node: &SyntaxNode,
        reads: &RefCell<super::evaluator::SkippedReads>,
        active_defaults: &mut Vec<ast::FunctionDecl>,
    ) -> Result<bool, validate::BodyError> {
        let fold_predicates = reads.borrow().fold_predicates;
        if !fold_predicates {
            // Type the bodies first. A nested call can be in an untaken arm,
            // and typing records the predicates needed to decide which
            // defaults need constant values. Skipped recursion stays unevaluated.
            let bodies = validate::skipped_operand(node, self.scope, &reads.borrow(), None)?;
            if !self.check_call_bodies(Ok(bodies)) {
                return Ok(false);
            }
        }
        // This walk adds the defaults of the calls and the indexes the
        // bodies compute. Both matter only where a body reaches them.
        let bodies = validate::skipped_operand(
            node,
            self.scope,
            &reads.borrow(),
            Some(&mut |function, scope| {
                self.check_skipped_defaults(function, scope, active_defaults)
            }),
        );
        if bodies.is_err() {
            reads.borrow_mut().probe_reachability();
        }
        let bodies = bodies?;
        if !fold_predicates {
            return Ok(true);
        }
        // Recursive references and type-only calls can have no call-specific
        // frame. Their declaration checks must also defer unbound dimensions.
        let saved = self.skipped_reads.replace(Rc::default());
        let valid = self.check_call_bodies(Ok(bodies));
        self.skipped_reads = saved;
        Ok(valid)
    }

    /// Check defaults as skipped constant expressions in their declared port
    /// types (§13.4.3). A recursive call can refer back to a declaration that
    /// is already being checked. Its defaults do not depend on the actuals.
    fn check_skipped_defaults(
        &mut self,
        function: &ast::FunctionDecl,
        scope: &dyn Resolver,
        active: &mut Vec<ast::FunctionDecl>,
    ) -> Result<(), validate::BodyError> {
        if active.contains(function) || !function.ports().any(|port| port.default_value().is_some())
        {
            return Ok(());
        }
        if active.len() >= self.options.max_call_depth as usize {
            return Err(validate::BodyError::Invalid(
                function.syntax().text_range(),
                format!(
                    "constant functions call one another deeper than {} levels",
                    self.options.max_call_depth
                ),
            ));
        }
        // A surrounding conditional can still discard this read on a retry.
        let mut diagnostics = Diagnostics::new();
        let lowered_formals = self.lowered_formals;
        let mut inner = self.in_scope(scope);
        inner.lowered_formals = lowered_formals;
        inner.diags = &mut diagnostics;
        inner.spendings = inner.spendings.for_default_check();
        inner.skipped_reads = None;
        let ports: Vec<_> = function.ports().collect();
        active.push(function.clone());
        let range = function.syntax().text_range();
        if let Some(types) = inner.port_types(function, &ports, scope, range) {
            let mut arguments = BTreeMap::new();
            for (position, (port, ty)) in ports.iter().zip(types).enumerate() {
                let (Some(name), Some(ty)) = (port.name(), ty) else {
                    continue;
                };
                if let Some(default) = port.default_value() {
                    let bound = SignatureScope {
                        parent: scope,
                        names: SignatureNames::Arguments(&arguments),
                        values: None,
                        constant_call: true,
                        default: Some((&ports, position)),
                    };
                    let typed =
                        inner
                            .in_scope(&bound)
                            .skipped_expression(&default, Some(&ty), active);
                    if typed.ty == DataType::Void {
                        inner.nonconstant_default(
                            default.text_range(),
                            function.name().unwrap_or_default(),
                            name,
                        );
                    }
                    if inner.diags.has_errors() {
                        break;
                    }
                }
                arguments.insert(identifier_key(name).to_owned(), Binding::variable(ty));
            }
        }
        active.pop();
        if diagnostics.has_errors() {
            return Err(validate::BodyError::Reported(Box::new(diagnostics)));
        }
        Ok(())
    }

    /// Fold a value needed to decide which reads a skipped call requires.
    /// Speculative failures leave the value unknown.
    pub(super) fn skipped_value(
        &self,
        read: impl FnOnce(&mut Evaluator<'_>) -> Option<Value>,
    ) -> Option<Value> {
        let mut diagnostics = Diagnostics::new();
        let mut probe = Evaluator::with_options(self.scope, &mut diagnostics, self.options);
        probe.value_probe = Some(ValueProbe::SkippedOperand);
        probe.folding_value = true;
        let value = read(&mut probe);
        if diagnostics.is_empty() {
            value
        } else {
            None
        }
    }

    fn check_constant_reads(&mut self, node: &SyntaxNode, evaluated: bool) -> bool {
        match validate::constant_expression(node, self.scope, evaluated) {
            Ok(()) => true,
            Err(error) => {
                self.invalid_function_body(error);
                false
            }
        }
    }

    /// Check the functions referenced by an already typed, unselected arm
    /// of a conditional or min:typ:max without evaluating the arm.
    pub(super) fn check_untaken_expression(&mut self, operand: &SyntaxElement) -> bool {
        let SyntaxElement::Node(node) = operand else {
            return true;
        };
        self.check_call_bodies(validate::typed_call_tree(node, self.scope, None, false))
    }

    /// Read a query operand for its type. Elaboration also needs to know
    /// which function declarations this use checks, including nested callees.
    pub(super) fn type_query_operand(&mut self, node: &SyntaxNode) -> Evaluated {
        // Calls in a query supply their declared types to the initializer.
        let initializer_calls = self.initializer_calls.take();
        // The operand is not evaluated, so a method written there without
        // parentheses writes no array, and is not checked for the one it
        // would write.
        let pops = self.pops.take();
        let operand = self.eval(node, SELF, false);
        self.pops = pops;
        self.initializer_calls = initializer_calls;
        // A type reference (§6.23) needs only the call's signature, even
        // when elaboration reads it alongside constant bounds. The type
        // pass above checks the arguments and evaluates required values
        // such as replication counts through the ordinary constant call.
        if self.in_elaboration_constant
            && !self.in_type_reference
            && operand.ty != DataType::Error
            && !self.check_call_bodies(validate::typed_call_tree(node, self.scope, None, true))
        {
            return Self::poison();
        }
        operand
    }

    /// Check a variable initializer and the bodies it calls without running
    /// them. Typing each body can discover more callees, including itself.
    pub(super) fn check_variable_initializer(&mut self, value: &SyntaxNode, target: &DataType) {
        let met = self.diags.undetermined_met();
        self.check_initializer_bodies(value, Some(target));
        if self.diags.undetermined_met() != met {
            self.check_parameter_reads(value, Some(target), true);
        }
    }

    /// A failed operand can prevent the evaluator from entering a sibling
    /// call or reading later pattern entries. Resolve those reads with the
    /// normal target types and lexical scopes, without executing the calls.
    pub(super) fn check_parameter_reads(
        &mut self,
        value: &SyntaxNode,
        target: Option<&DataType>,
        needs_value: bool,
    ) {
        if self.checking_parameter_reads {
            return;
        }
        let mut diagnostics = Diagnostics::new();
        let mut inner = self.in_scope(self.scope);
        inner.checking_parameter_reads = true;
        inner.diags = &mut diagnostics;
        if needs_value {
            inner.check_initializer_bodies(value, target);
        } else {
            inner.check_initializer_type(value, target);
            inner.check_written_reads(value);
        }
        self.diags.extend_undetermined(diagnostics);
    }

    /// Reads every name and call written in `value`, each on its own. An
    /// operator that fails at one operand need not type the others (a
    /// replication count, the members of `inside`), so the operands are
    /// found in the syntax and left to the ordinary resolution of each.
    fn check_written_reads(&mut self, value: &SyntaxNode) {
        // Each node with whether its value is wanted, so that a call in it
        // has its body checked. The operand of a type query is not.
        let mut pending = vec![(value.clone(), true)];
        while let Some((node, follows_calls)) = pending.pop() {
            use SyntaxKind::*;
            let mut follows = follows_calls;
            let mut callee = None;
            match node.kind() {
                // A key may name a member, and a `with` clause its own
                // iterator: neither is a name of this scope.
                WITH_CLAUSE => continue,
                PATTERN_ITEM => {
                    let item = ast::PatternItem::cast(node.clone());
                    if let Some(value) = item.and_then(|item| item.value()) {
                        if let Some(value) = value.node() {
                            pending.push((value.clone(), follows_calls));
                        }
                    }
                    continue;
                }
                // The name after `tagged` is a member, not one of this scope.
                TAGGED_EXPR => {
                    pending.extend(node.children().skip(1).map(|value| (value, follows_calls)));
                    continue;
                }
                PATH_EXPR => {
                    self.eval(&node, SELF, false);
                }
                CALL => {
                    let call = ast::Call::from_syntax(node.clone());
                    callee = call.callee().map(|callee| callee.syntax().text_range());
                    match call.callee() {
                        Some(name) if name.is_system() => {
                            self.eval(&node, SELF, false);
                            let name = name.name().unwrap_or_default();
                            let name = name.trim_start_matches('$');
                            // A query reads types alone, except that the
                            // size of a string or a dynamically sized value
                            // is that of its value (§20.6.2, §20.7).
                            if queries_type(name) {
                                follows = false;
                                let args = call
                                    .args()
                                    .into_iter()
                                    .flat_map(|list| list.syntax().child_nodes(ARG))
                                    .flat_map(|arg| ast::exprs(&arg).collect::<Vec<_>>());
                                if follows_calls && name != "typename" {
                                    for arg in args {
                                        let ty = self.type_query_operand(&arg).ty;
                                        let sized_by_value = match &ty {
                                            DataType::Array(array) => {
                                                array.dims.iter().any(|dim| {
                                                    !matches!(dim, ArrayDimension::Fixed(_))
                                                })
                                            }
                                            ty => *ty == DataType::String,
                                        };
                                        if sized_by_value {
                                            pending.push((arg, true));
                                        }
                                    }
                                }
                            }
                        }
                        _ if follows_calls => {
                            self.eval(&node, SELF, false);
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
            let children: Vec<_> = children_in_scope(&node).collect();
            for child in children.into_iter().rev() {
                if Some(child.text_range()) != callee {
                    pending.push((child, follows));
                }
            }
        }
    }

    fn check_initializer_bodies(&mut self, value: &SyntaxNode, target: Option<&DataType>) {
        let calls = RefCell::new(Vec::new());
        let mut inner = self.in_scope(self.scope);
        inner.initializer_calls = Some(&calls);
        inner.check_initializer_type(value, target);
        if inner.checking_parameter_reads {
            inner.check_written_reads(value);
        }
        for index in 0.. {
            let function = calls.borrow().get(index).cloned();
            let Some(function) = function else { break };
            let _ = inner.check_body_types(&function, FrameMode::CheckRuntime);
        }
    }

    fn check_initializer_type(&mut self, value: &SyntaxNode, target: Option<&DataType>) {
        match target {
            Some(target) => self.check_assignment(value, target),
            None => {
                self.eval(value, SELF, false);
            }
        }
    }

    pub(super) fn check_writable(&mut self, path: &ast::PathExpr) -> bool {
        if let Some(name) = path.segments().next() {
            if self.scope.is_const_variable(&name) {
                self.diags.error(
                    path.syntax().text_range(),
                    format!("cannot assign to const variable `{name}`"),
                );
                return false;
            }
            if self.scope.is_net(&name) {
                self.diags.error(
                    path.syntax().text_range(),
                    format!("cannot assign to net `{name}`, the target shall be a variable"),
                );
                return false;
            }
        }
        true
    }

    /// Stops at a write to the result of a call, which the parser has
    /// reported.
    fn refuse_call_result(&mut self, lvalue: &ast::Lvalue) -> Result<(), ()> {
        if lvalue.writes_call_result() {
            self.diags.encountered_syntax_error = true;
            return Err(());
        }
        Ok(())
    }

    /// A bare method call such as `q.size` or `s.toupper().len`, and any
    /// select or member of a call result, have a type but no storage (IEEE
    /// 1800-2017 Annex A.8.2, A.8.5).
    fn update_target_type(&mut self, target: &SyntaxNode) -> DataType {
        let typed = self.type_with_array_target(target, None);
        if typed.ty != DataType::Error && typed.method_result {
            self.diags.error(
                target.text_range(),
                format!("`{}` is not a variable", target.text()),
            );
            return DataType::Error;
        }
        typed.ty
    }

    /// The type of a concatenation that is assigned, in a statement that is
    /// typed and not run: each operand names a variable the function may
    /// assign, of an integral type, and the whole is one unsigned vector of
    /// their widths. `Err` when an operand was reported. A stream or a
    /// pattern among the operands is not read yet and leaves the width
    /// unknown.
    ///
    /// A condition can guard the indices and the bounds of a `guarded`
    /// statement, so the declared types alone give the widths there.
    fn concat_target(&mut self, concat: &ast::Concat, guarded: bool) -> Result<TargetType, ()> {
        let operands = match concat_target::concat_target_operands(concat) {
            Ok(operands) => operands,
            Err(range) => {
                self.diags.error(range, concat_target::NO_VARIABLE);
                return Err(());
            }
        };
        let mut sized = true;
        let mut total = 0u64;
        let mut two_state = true;
        for operand in &operands.variables {
            if !self.check_writable(operand) {
                return Err(());
            }
            // The rules of a statement that may not run hold here too, so
            // the right-hand side does not decide which of them reports.
            let declared = match operand.name().and_then(|name| self.scope.lookup(&[name])) {
                Some(Binding::Value { ty, .. }) => Some(self.check_concat_operand(operand, ty)?),
                _ => None,
            };
            let ty = if guarded {
                let (ty, known) = declared.ok_or(())?;
                if !known {
                    // The operands after this one are still checked.
                    sized = false;
                    total += 1;
                    two_state &= ty.is_two_state();
                    continue;
                }
                ty
            } else {
                self.type_of_write_target(operand)
            };
            if ty == DataType::Error {
                return Err(());
            }
            let Some(width) = ty.bit_width().filter(|_| ty.is_integral()) else {
                self.diags.error(
                    operand.syntax().text_range(),
                    concat_target::not_integral(operand.syntax().text(), &ty),
                );
                return Err(());
            };
            total += u64::from(width);
            two_state &= ty.is_two_state();
        }
        // A stream or a pattern among the operands is reported where the
        // statement runs, as a stream that is the whole target is. Its width
        // is not known, and the concatenation is integral all the same.
        if !sized || !operands.unread.is_empty() {
            return Ok(TargetType::Unsized {
                bit: concat_target::concat_target_type(1, two_state),
                at_least: u32::try_from(total).unwrap_or(u32::MAX),
            });
        }
        match u32::try_from(total) {
            Ok(total) if total <= MAX_WIDTH => Ok(TargetType::Sized(
                concat_target::concat_target_type(total, two_state),
            )),
            _ => {
                self.diags
                    .error(concat.syntax().text_range(), concat_target::too_wide(total));
                Err(())
            }
        }
    }

    /// Check a write and its operator in a function body without running it.
    /// Gives the expressions whose calls are still to be checked: those of a
    /// write to a concatenation that were not typed, because an operand is
    /// not read yet or because a `guarded` statement may not run (see
    /// [`Self::concat_target`]).
    fn check_update(&mut self, node: &SyntaxNode, guarded: bool) -> Vec<SyntaxNode> {
        use SyntaxKind::*;
        let Some(target) = node
            .child_node(LVALUE)
            .and_then(|lvalue| ast::Lvalue::from_syntax(lvalue).expr())
        else {
            return Vec::new();
        };
        if ast::PathExpr::cast(target.clone()).is_some_and(|path| !self.check_writable(&path)) {
            return Vec::new();
        }
        let operator = node
            .children_with_tokens()
            .find_map(|child| match child.kind() {
                PLUS2 => Some(PLUS),
                DASH2 => Some(DASH),
                kind => kind.compound_assignment_operator(),
            });
        let value = ast::BlockingAssign::cast(node.clone()).and_then(|assign| assign.value());
        // A pattern deconstructs the value (§10.9), and has no type for an
        // operator to read.
        if let Some(pattern) = PatternTarget::cast(&target) {
            if operator.is_some() {
                self.diags
                    .error(pattern.range(), pattern_target::OPERATOR_ON_PATTERN);
            } else {
                self.check_pattern_target(&pattern, value.as_ref());
            }
            return Vec::new();
        }
        let mut untyped = Vec::new();
        // A concatenation is one unsigned vector of the variables it names
        // (IEEE 1364-2005 §9.2; IEEE 1800-2017 §10.4.1, §11.4.12).
        let ty = match ast::Concat::cast(target.clone()) {
            Some(concat) => {
                let Ok(ty) = self.concat_target(&concat, guarded) else {
                    return untyped;
                };
                if guarded {
                    let indices = concat_target::index_expressions(&target);
                    self.check_patterned_indices(&indices.patterned);
                    untyped = indices.plain;
                    // A pattern in an index is no reason to type a source
                    // that needs no target, whose bounds can be guarded too.
                    if value
                        .as_ref()
                        .is_some_and(|value| !has_pattern_or_tagged(value))
                    {
                        untyped.extend(value);
                        return untyped;
                    }
                } else if let Ok(operands) = concat_target::concat_target_operands(&concat) {
                    // The other operands were typed with their indices.
                    for (operand, _) in &operands.unread {
                        let indices = concat_target::index_expressions(operand);
                        untyped.extend(indices.patterned);
                        untyped.extend(indices.plain);
                    }
                }
                match (ty, operator, &value) {
                    (TargetType::Sized(ty), ..) => ty,
                    (TargetType::Unsized { bit, .. }, Some(operator), Some(value)) => {
                        self.check_unsized_operator(operator, &target, value, &bit);
                        return untyped;
                    }
                    (TargetType::Unsized { bit, at_least }, None, Some(value)) => {
                        self.check_unsized_assignment(value, &bit, at_least);
                        return untyped;
                    }
                    (TargetType::Unsized { .. }, _, None) => return untyped,
                }
            }
            None => self.update_target_type(&target),
        };
        if ty == DataType::Error {
            return untyped;
        }
        match (operator, value) {
            (Some(operator), Some(value)) => {
                let rhs = SyntaxElement::Node(value);
                let lhs = Operand::Value(&ty, None, target.text_range());
                let _ =
                    self.assignment_operator(operator, lhs, Operand::Expression(&rhs), &ty, false);
            }
            (Some(operator), None) => {
                let operand = Operand::Value(&ty, None, node.text_range());
                let _ = self.assignment_operator(operator, operand, operand, &ty, false);
            }
            (None, Some(value)) => self.check_assignment(&value, &ty),
            (None, None) => {}
        }
        untyped
    }

    /// Check each referenced body once, including calls reached through
    /// another function or a default argument.
    fn check_call_bodies(
        &mut self,
        bodies: Result<Vec<ast::FunctionDecl>, validate::BodyError>,
    ) -> bool {
        match bodies {
            Ok(functions) => functions.iter().all(|function| {
                self.check_body_types(function, FrameMode::CheckConstant)
                    .is_ok()
            }),
            Err(error) => {
                self.invalid_function_body(error);
                false
            }
        }
    }

    /// Type the declarations and expressions in their lexical scopes without
    /// executing any statements of the referenced function (§13.4.3).
    fn check_body_types(
        &mut self,
        function: &ast::FunctionDecl,
        mode: FrameMode,
    ) -> Result<ResolvedDeclarations, ()> {
        let errors = self.diags.error_count();
        let parameters = if let Some(mut frame) = self.typing_frame(function, mode) {
            frame.check_statement_types(self, function, mode)?;
            frame.declarations
        } else {
            ResolvedDeclarations::default()
        };
        (self.diags.error_count() == errors)
            .then_some(parameters)
            .ok_or(())
    }

    fn typing_frame(&mut self, function: &ast::FunctionDecl, mode: FrameMode) -> Option<Frame<'a>> {
        function.name()?;
        let lexical = FunctionScope::new(self.scope, function);
        let declaring_scope = lexical.resolver();
        let ports: Vec<ast::TfPort> = function.ports().collect();
        let port_types = self.port_types(
            function,
            &ports,
            declaring_scope,
            function.syntax().text_range(),
        )?;
        let variables = ports
            .iter()
            .zip(port_types)
            .filter_map(|(port, ty)| {
                Some((
                    identifier_key(port.name()?).to_owned(),
                    Binding::Value {
                        ty: ty?,
                        value: None,
                    },
                ))
            })
            .collect();
        let return_type = self.function_return_type_in(declaring_scope, function);
        if return_type == DataType::Error {
            return None;
        }
        self.frame(
            function,
            variables,
            &return_type,
            validate::DisableTargets::new(),
            mode,
            ResolvedDeclarations::default(),
        )
    }

    fn invalid_function_body(&mut self, error: validate::BodyError) -> Evaluated {
        error.report(self.diags);
        Self::poison()
    }

    /// A call of a function the scope knows: its return type, and its value
    /// when the function runs to an end on constant arguments.
    pub(crate) fn call_function(
        &mut self,
        call: &ast::Call,
        function: &ast::FunctionDecl,
        want: bool,
    ) -> Evaluated {
        self.call_at(call.syntax(), function, call.args().as_ref(), want)
    }

    /// [`Self::call_function`] of a call written at `node`: the call itself,
    /// or the name of a function called as a statement by its name alone.
    /// `args` is the list of arguments as the call writes it, `None` for a
    /// call that writes none.
    pub(crate) fn call_at(
        &mut self,
        node: &SyntaxNode,
        function: &ast::FunctionDecl,
        args: Option<&ast::ArgList>,
        want: bool,
    ) -> Evaluated {
        let range = node.text_range();
        let lexical = FunctionScope::new(self.scope, function);
        let return_type = self.function_return_type_in(lexical.resolver(), function);
        if return_type == DataType::Error {
            return Self::poison();
        }
        let Some(name) = function.name() else {
            return self.error(range, "the function has no name");
        };
        let Some(variables) = self.bind_arguments(function, name, args, node, want) else {
            return Self::poison();
        };
        if !want {
            self.collect_initializer_calls(std::slice::from_ref(function));
            if self.folding_skipped_predicates()
                && !self.check_skipped_body(node, function, variables, &return_type)
            {
                return Self::poison();
            }
            return Evaluated::new(return_type, None);
        }
        self.call_constant_body(range, function, variables, return_type)
    }

    /// Add what an initializer calls to the functions it has to check.
    fn collect_initializer_calls(&self, functions: &[ast::FunctionDecl]) {
        if let Some(calls) = self.initializer_calls {
            let mut calls = calls.borrow_mut();
            for function in functions {
                if !calls.contains(function) {
                    calls.push(function.clone());
                }
            }
        }
    }

    /// [`Self::function_return_type`] of `function`, read where the function
    /// declares its names rather than where it is called.
    fn function_return_type_in(
        &mut self,
        declaring_scope: &dyn Resolver,
        function: &ast::FunctionDecl,
    ) -> DataType {
        self.in_scope(declaring_scope)
            .function_return_type(function)
    }

    /// A constant function called one level deeper than the limit allows.
    fn call_too_deep(&mut self, range: TextRange) -> Evaluated {
        self.diags.evaluation_limited = true;
        self.error(
            range,
            format!(
                "constant functions call one another deeper than {} levels",
                self.options.max_call_depth
            ),
        )
    }

    fn call_constant_body(
        &mut self,
        range: TextRange,
        function: &ast::FunctionDecl,
        variables: BTreeMap<String, Binding>,
        return_type: DataType,
    ) -> Evaluated {
        let probe = self.skipped_call_probe;
        if probe.is_some_and(|probe| {
            probe
                .functions
                .borrow()
                .iter()
                .any(|(active, bound)| active == function && bound.iter().eq(variables.values()))
        }) {
            return self.error(range, "the skipped call's value depends on recursion");
        }
        if self.spendings.calls.get() >= self.options.max_call_depth {
            return self.call_too_deep(range);
        }
        if let Err(message) = self.scope.enter_constant_function(function) {
            return self.error(range, message);
        }
        if let Err(error) = validate::ports(function) {
            return self.invalid_function_body(error);
        }
        let lexical = FunctionScope::new(self.scope, function);
        let declaring_scope = lexical.resolver();
        let disable_targets = match validate::body(function, declaring_scope) {
            Ok(targets) => targets,
            Err(error) => return self.invalid_function_body(error),
        };
        // Declarations can call another constant function too, including
        // while checking headers or argument types.
        self.spendings.calls.set(self.spendings.calls.get() + 1);
        if let Some(probe) = probe {
            probe
                .functions
                .borrow_mut()
                .push((function.clone(), variables.values().cloned().collect()));
        }
        let result = match self.check_body_declarations(function) {
            Ok(declarations) => {
                let value = self
                    .frame(
                        function,
                        variables,
                        &return_type,
                        disable_targets,
                        FrameMode::Execute,
                        declarations,
                    )
                    .and_then(|mut frame| frame.run(self, function));
                Evaluated::new(return_type, value)
            }
            Err(()) => Self::poison(),
        };
        if let Some(probe) = probe {
            probe.functions.borrow_mut().pop();
        }
        self.spendings.calls.set(self.spendings.calls.get() - 1);
        result
    }

    fn check_skipped_body(
        &mut self,
        call: &SyntaxNode,
        function: &ast::FunctionDecl,
        variables: BTreeMap<String, Binding>,
        return_type: &DataType,
    ) -> bool {
        let reads = Rc::clone(self.skipped_reads.as_ref().unwrap());
        {
            let mut reads = reads.borrow_mut();
            if reads.functions.contains(function)
                || reads.functions.len() >= self.options.max_call_depth as usize
            {
                return true;
            }
            reads.functions.push(function.clone());
            reads.path.push(call.clone());
            reads.site();
        }
        let mode = FrameMode::CheckSkipped;
        let errors = self.diags.error_count();
        let valid = self
            .frame(
                function,
                variables.clone(),
                return_type,
                validate::DisableTargets::new(),
                mode,
                ResolvedDeclarations::default(),
            )
            .is_some_and(|mut frame| frame.check_statement_types(self, function, mode).is_ok());
        let valid = valid && self.diags.error_count() == errors;
        if valid && reads.borrow().needs_reachability() {
            self.check_body_reachability(call, function, variables, return_type, &reads);
        }
        let mut reads = reads.borrow_mut();
        reads.path.pop();
        reads.functions.pop();
        valid
    }

    /// Use the ordinary statement interpreter in a private frame when typing
    /// found a value-dependent query, or when a call the body may not reach
    /// has a default that is no constant expression. Keep the static checks
    /// for every arm.
    fn check_body_reachability(
        &self,
        call: &SyntaxNode,
        function: &ast::FunctionDecl,
        variables: BTreeMap<String, Binding>,
        return_type: &DataType,
        reads: &RefCell<super::evaluator::SkippedReads>,
    ) {
        if variables
            .values()
            .any(|binding| matches!(binding, Binding::Value { value: None, .. }))
        {
            return;
        }
        let (probed, depth) = self
            .skipped_call_probe
            .map(|outer| (Rc::clone(&outer.probed), outer.depth + 1))
            .unwrap_or_default();
        let known = probed
            .borrow()
            .iter()
            .find(|call| call.function == *function && call.arguments.iter().eq(variables.values()))
            .map(|call| call.found.clone());
        let found = known.unwrap_or_else(|| {
            let index = probed.borrow().len();
            if index >= MAX_PROBED_CALLS || depth >= MAX_PROBE_DEPTH {
                return Probed::Unknown;
            }
            probed.borrow_mut().push(ProbedCall {
                function: function.clone(),
                arguments: variables.values().cloned().collect(),
                found: Probed::Checked,
            });
            let probe = SkippedCallProbe {
                probed: Rc::clone(&probed),
                depth,
                ..SkippedCallProbe::default()
            };
            let found = self.probe_call(&probe, call, function, variables, return_type);
            probed.borrow_mut()[index].found = found.clone();
            found
        });
        let mut reads = reads.borrow_mut();
        let site = reads.site();
        match found {
            Probed::Checked => site.checked_body_reads = true,
            Probed::Invalid(diagnostics) => site.probe_diagnostics = Some(diagnostics),
            Probed::Returned(unreached) => site.untaken_arms.extend(unreached),
            Probed::Unknown => {}
        }
    }

    /// Run a skipped call in a private frame. A probe inside another shares
    /// its allowance of statements and of nested calls.
    fn probe_call(
        &self,
        probe: &SkippedCallProbe,
        call: &SyntaxNode,
        function: &ast::FunctionDecl,
        variables: BTreeMap<String, Binding>,
        return_type: &DataType,
    ) -> Probed {
        let mut diagnostics = Diagnostics::new();
        let mut evaluator = Evaluator::with_options(self.scope, &mut diagnostics, self.options);
        evaluator.skipped_call_probe = Some(probe);
        if self.skipped_call_probe.is_some() {
            evaluator.spendings = Rc::clone(&self.spendings);
        }
        let result = evaluator.call_constant_body(
            call.text_range(),
            function,
            variables,
            return_type.clone(),
        );
        // Keep value-read errors from the bound call, including those from
        // recursive helpers without their own declaration-walk frame. The
        // caller's reachability check decides whether this call is taken.
        // Other failures, including endless recursion, need only the usual
        // static body checks.
        if diagnostics.has_errors()
            && (!diagnostics.failed_constant_probe() || probe.invalid_dimension.get())
        {
            Probed::Invalid(diagnostics)
        } else if result.value.is_some() && diagnostics.is_empty() {
            Probed::Checked
        } else if probe.returned.get() {
            // Even when a reached return's value cannot be read, control
            // reaches no subsequent statement in this invocation.
            let statements = probe.statements.borrow();
            let unreached = function.syntax().descendants().filter(|node| {
                node.kind() == SyntaxKind::STMT && !statements.contains(&node.text_range())
            });
            Probed::Returned(unreached.collect())
        } else {
            Probed::Unknown
        }
    }

    /// Loop headers, case patterns and call arguments depend on declarations
    /// in the function's scope. Each invocation still binds fresh values.
    fn check_body_declarations(
        &mut self,
        function: &ast::FunctionDecl,
    ) -> Result<ResolvedDeclarations, ()> {
        let range = function.syntax().text_range();
        if let Some((_, declarations)) = self
            .checked_body_declarations
            .borrow()
            .get(&range)
            .and_then(|entries| entries.iter().find(|(decl, _)| decl == function))
        {
            return Ok(Rc::clone(declarations));
        }

        let declarations = if function.syntax().descendants().any(|node| {
            matches!(
                node.kind(),
                SyntaxKind::FOREACH_STMT
                    | SyntaxKind::TASK_ENABLE
                    | SyntaxKind::EXPR_STMT
                    | SyntaxKind::ASSIGN_PATTERN
                    | SyntaxKind::TAGGED_EXPR
                    | SyntaxKind::MEMBER_EXPR
            ) || Self::array_braces(&node)
                || assigns_concatenation(&node)
                || dotted_method(&node).is_some()
                || predicate_of(&node).is_some()
                || ast::CaseStmt::cast(node).is_some_and(|case| case.is_matches())
        }) {
            // Nested calls made while checking declarations share the same
            // allowance, including calls that check headers of their own.
            let checking = std::mem::replace(&mut self.checking_body_declarations, true);
            let result = self.check_body_types(function, FrameMode::CheckDeclarations);
            self.checking_body_declarations = checking;
            result?
        } else {
            ResolvedDeclarations::default()
        };
        self.checked_body_declarations
            .borrow_mut()
            .entry(range)
            .or_default()
            .push((function.clone(), Rc::clone(&declarations)));
        Ok(declarations)
    }

    /// Match positional and named actuals to their ports before reading any
    /// values. Omitted arguments use their declaration-scope defaults (§13.5).
    /// A comma that ends the list `args` is an argument the call leaves out.
    /// A call read for its value checks a default the call does not use as
    /// well (§13.4.3).
    fn bind_arguments(
        &mut self,
        function: &ast::FunctionDecl,
        name: &str,
        args: Option<&ast::ArgList>,
        node: &SyntaxNode,
        want: bool,
    ) -> Option<BTreeMap<String, Binding>> {
        let matched = self.match_arguments(function, name, args, node.text_range())?;
        self.bind_matched(function, name, matched, node, want)
    }

    /// Match the actuals of a call to the ports, with the type of each port.
    /// Reading the types can call the function again, so this stands apart
    /// from [`Self::bind_matched`], whose large frame would otherwise stay on
    /// the stack at each level of that recursion.
    fn match_arguments(
        &mut self,
        function: &ast::FunctionDecl,
        name: &str,
        args: Option<&ast::ArgList>,
        range: TextRange,
    ) -> Option<MatchedArguments> {
        let ports: Vec<ast::TfPort> = function.ports().collect();
        let actuals = self.matched_actuals(name, &ports, args, range)?;
        let lexical = FunctionScope::new(self.scope, function);
        let port_types = self.port_types(function, &ports, lexical.resolver(), range)?;
        Some(MatchedArguments {
            ports,
            actuals,
            port_types,
        })
    }

    /// The argument written for each port, `None` where its default applies,
    /// or `None` altogether after the diagnostic of a call that does not
    /// match its ports.
    fn matched_actuals(
        &mut self,
        name: &str,
        ports: &[ast::TfPort],
        args: Option<&ast::ArgList>,
        range: TextRange,
    ) -> Option<Vec<Option<ast::Arg>>> {
        validate::match_arguments(name, ports, args, range)
            .map_err(|(range, message)| self.diags.error(range, message))
            .ok()
    }

    /// Read the arguments [`Self::match_arguments`] placed, in the order of
    /// the ports.
    fn bind_matched(
        &mut self,
        function: &ast::FunctionDecl,
        name: &str,
        matched: MatchedArguments,
        node: &SyntaxNode,
        want: bool,
    ) -> Option<BTreeMap<String, Binding>> {
        let MatchedArguments {
            ports,
            actuals,
            port_types,
        } = matched;
        let range = node.text_range();
        let lexical = FunctionScope::new(self.scope, function);
        let declaring_scope = lexical.resolver();
        if let Some(reads) = &self.skipped_reads {
            if let Some(last_default) = actuals.iter().rposition(Option::is_none) {
                reads
                    .borrow_mut()
                    .record_default_formals(node, &port_types[..last_default]);
            }
        }
        let fold = !want && self.folding_skipped_predicates();
        let by_name = fold.then(|| {
            ports
                .iter()
                .enumerate()
                .filter_map(|(index, port)| {
                    Some((identifier_key(port.name()?), (index, OnceCell::new())))
                })
                .collect()
        });
        let spendings = Rc::clone(&self.spendings);
        let mut variables = BTreeMap::new();
        for (position, ((port, supplied), port_type)) in
            ports.iter().zip(&actuals).zip(port_types).enumerate()
        {
            let (Some(port_name), Some(port_type)) = (port.name(), port_type) else {
                continue;
            };
            let key = identifier_key(port_name);
            let supplied = supplied.as_ref();
            let supplied_range = supplied.map_or(range, |argument| argument.syntax().text_range());
            // The default of a port is read among the arguments bound before
            // it, and outside them where the function was declared, a
            // pattern at its top in the type of the port (§10.9).
            let default_scope = SignatureScope {
                parent: declaring_scope,
                names: SignatureNames::Arguments(&variables),
                values: by_name.as_ref().map(|by_name| ArgumentValues {
                    caller: self.scope,
                    options: self.options,
                    spendings: &spendings,
                    before: position,
                    ports: &ports,
                    actuals: &actuals,
                    by_name,
                }),
                // A skipped operand may need the run-time result to determine
                // which arm it would read. That fold supplies no value of a
                // constant expression. The private frame of a skipped call
                // refuses what the call itself would.
                constant_call: want && self.value_probe != Some(ValueProbe::SkippedOperand),
                default: Some((&ports, position)),
            };
            let value_probe = self.value_probe;
            let evaluated = match supplied {
                Some(argument) => self.argument_typed(argument, &port_type, want),
                None => {
                    let default = port.default_value()?;
                    // This call's arguments decide what the default reads,
                    // so what typing finds in it is recorded for this call
                    // alone: another call of the function reads the same
                    // syntax with its own arguments.
                    let outer = self
                        .skipped_reads
                        .as_ref()
                        .map(|reads| reads.borrow_mut().enter_default(&default, node));
                    let mut default_in = self.in_scope(&default_scope);
                    default_in.value_probe = value_probe;
                    let evaluated = default_in.port_default(&default, &port_type, want);
                    if let (Some(reads), Some(outer)) = (&self.skipped_reads, outer) {
                        reads.borrow_mut().path = outer;
                    }
                    evaluated
                }
            };
            if evaluated.ty == DataType::Error {
                if self.checking_parameter_reads && !want {
                    // The formal still shadows the enclosing scope in later defaults.
                    variables.insert(key.to_owned(), Binding::variable(port_type));
                    continue;
                }
                return None;
            }
            if want && evaluated.value.is_none() {
                self.diags.error(
                    range,
                    format!("the argument `{port_name}` of `{name}` is not a constant"),
                );
                return None;
            }
            if evaluated.incompatible_assignment(&port_type, want) {
                self.diags.error(
                    supplied_range,
                    format!(
                        "the argument `{port_name}` of `{name}` is a value of type `{}`, and the port has type `{port_type}`",
                        evaluated.ty
                    ),
                );
                return None;
            }
            // A default the call does not use is a default of the constant
            // function still (§13.4.3). The skipped-expression walk checks
            // those defaults itself. Its private predicate folds only need
            // the supplied value, including in a default that calls itself.
            // No call reads this default, so an argument in it is a variable
            // whatever the call is probed for.
            if want && supplied.is_some() && !self.folding_value {
                if let Some(default) = port.default_value() {
                    let unused_scope = SignatureScope {
                        values: None,
                        constant_call: true,
                        ..default_scope
                    };
                    let mut inner = self.in_scope(&unused_scope);
                    inner.value_probe = value_probe;
                    inner.check_unused_default(name, port_name, default, &port_type)?;
                }
            }
            let value = if fold {
                default_scope
                    .values
                    .and_then(|values| values.value(key, &port_type, &default_scope))
            } else {
                // A call read for its type binds no values, whether or not
                // typing an actual happened to find one.
                evaluated
                    .value
                    .filter(|_| want)
                    .map(|value| value.convert_to(&port_type))
            };
            variables.insert(
                key.to_owned(),
                Binding::Value {
                    ty: port_type,
                    value,
                },
            );
        }
        Some(variables)
    }

    /// A default the call does not use shall be a constant expression as
    /// well: a constant function may have default argument values, but any
    /// of them shall be one (IEEE 1800-2017 §13.4.3), and the argument the
    /// call supplies decides the value passed and nothing more. The default
    /// is checked as a skipped expression in the declaration scope. The
    /// caller needs its constant reads checked, but never needs its value.
    fn check_unused_default(
        &mut self,
        name: &str,
        port_name: &str,
        default: SyntaxNode,
        port_type: &DataType,
    ) -> Option<()> {
        let key = (default, self.value_probe.is_some());
        if self.checked_unused_defaults.borrow().contains(&key) {
            return Some(());
        }
        let errors = self.diags.error_count();
        self.spendings = self.spendings.for_default_check();
        let evaluated = self.skipped_expression(&key.0, Some(port_type), &mut Vec::new());
        if evaluated.ty == DataType::Error {
            return None;
        }
        if evaluated.ty == DataType::Void {
            self.nonconstant_default(key.0.text_range(), name, port_name);
            return None;
        }
        if self.diags.error_count() == errors {
            self.checked_unused_defaults.borrow_mut().push(key);
        }
        Some(())
    }

    fn nonconstant_default(&mut self, at: TextRange, name: &str, port_name: &str) {
        self.diags.error(
            at,
            format!(
                "the default value of the argument `{port_name}` of `{name}` is not a constant"
            ),
        );
    }

    fn port_default(&mut self, node: &SyntaxNode, ty: &DataType, want: bool) -> Evaluated {
        let evaluated = self
            .assignment_pattern(node, Some(ty), want)
            .unwrap_or_else(|| {
                let evaluated =
                    self.assignment_source(node, Some(ty), want, PatternOrigin::Expression);
                self.only_value(evaluated, node.text_range())
            });
        // A pattern can produce a value without reading every entry (§10.9).
        // Its unused entries must still satisfy the constant-expression rules
        // for a port default (§13.4.3), just as they do in a skipped call.
        // A speculative fold inside that check only supplies operand values.
        if want
            && evaluated.value.is_some()
            && self.value_probe.is_none()
            && needs_target(node, ty)
            && self.skipped_expression(node, Some(ty), &mut Vec::new()).ty == DataType::Error
        {
            return Self::poison();
        }
        evaluated
    }

    fn folding_skipped_predicates(&self) -> bool {
        self.skipped_reads
            .as_ref()
            .is_some_and(|reads| reads.borrow().fold_predicates)
    }

    /// The type of each port, by position: `None` for a port with no name.
    /// The type of a port can name an argument declared before it, as a
    /// default value can: the formals are declared in the scope of the
    /// function (IEEE 1800-2017 §13.4). `$bits(a)` reads the type of the
    /// argument (§20.6.2); its value is no operand of the constant
    /// expression a range bound is (§6.9.1, §11.2.1), so none is bound. A
    /// port the body completes takes the type of that declaration, read
    /// where the body declares it. `range` is where a call of the function
    /// stands, or the function.
    ///
    /// The types depend on the declaration and not on the call, so they are
    /// resolved once. A body parameter that completes a port can call another
    /// function whose ports are completed the same way, and resolving each
    /// again for every call multiplies the work at each step of the chain.
    fn port_types(
        &mut self,
        function: &ast::FunctionDecl,
        ports: &[ast::TfPort],
        declaring_scope: &dyn Resolver,
        range: TextRange,
    ) -> Option<Vec<Option<DataType>>> {
        // Elaboration already read the arguments of a function it lowered,
        // each with the declaration of the body that completes it.
        let lowered = self
            .lowered_formals
            .iter()
            .find(|(declaration, _)| declaration == function.syntax());
        if let Some((_, lowered)) = lowered {
            let types: Option<Vec<_>> = ports
                .iter()
                .map(|port| match port.name() {
                    Some(name) => lowered.get(identifier_key(name)).cloned().map(Some),
                    None => Some(None),
                })
                .collect();
            if types.is_some() {
                return types;
            }
        }
        let resolved = match &self.skipped_reads {
            Some(reads) => reads.borrow_mut().resolved_formals(),
            None => Rc::clone(&self.resolved_formals),
        };
        if let Some(types) = self.recall_port_types(&resolved, function) {
            return Some(types);
        }
        // Collect the calls made here apart from those already known, to add
        // them again when a later initializer takes the types from memory.
        let errors = self.diags.error_count();
        let earlier = self.initializer_calls.map(RefCell::take);
        let asker = formals::Asker::ConstantCall;
        let (types, complete) =
            formals::resolve(self, function, ports, declaring_scope, range, asker);
        let types = complete.then(|| types.into_iter().map(|argument| argument.ty).collect());
        self.remember_port_types(&resolved, function, types, earlier, errors)
    }

    /// The types of the arguments of the task or function `declaration`, by
    /// the position of its port, as elaboration declares them. The scope of
    /// this evaluator is the one that declares it. An argument whose type was
    /// not read has none, and the diagnostics say why.
    pub(crate) fn argument_types(&mut self, declaration: &SyntaxNode) -> Vec<ArgumentType> {
        // A task declares its ports and its body as a function does.
        let function = ast::FunctionDecl::from_syntax(declaration.clone());
        let ports: Vec<_> = function.ports().collect();
        let asker = if declaration.kind() == SyntaxKind::TASK_DECL {
            formals::Asker::Task
        } else {
            formals::Asker::Function
        };
        let scope = LabeledScope::new(self.scope, &function);
        let range = declaration.text_range();
        let mut evaluator = self.in_scope(&scope);
        formals::resolve(&mut evaluator, &function, &ports, &scope, range, asker).0
    }

    /// The argument types of `function` if `resolved` has them, with the
    /// calls that finding them made collected again.
    fn recall_port_types(
        &self,
        resolved: &RefCell<ResolvedFormals>,
        function: &ast::FunctionDecl,
    ) -> Option<Vec<Option<DataType>>> {
        let formals = resolved
            .borrow()
            .get(function, self.initializer_calls.is_some())
            .cloned()?;
        self.collect_initializer_calls(formals.calls.as_deref().unwrap_or_default());
        Some(formals.types)
    }

    /// Keep the argument types just resolved for `function`, and return them.
    /// `earlier` holds the calls collected before they were resolved, and
    /// `errors` is the number of errors reported by then.
    fn remember_port_types(
        &self,
        resolved: &RefCell<ResolvedFormals>,
        function: &ast::FunctionDecl,
        types: Option<Vec<Option<DataType>>>,
        earlier: Option<Vec<ast::FunctionDecl>>,
        errors: usize,
    ) -> Option<Vec<Option<DataType>>> {
        let calls = self
            .initializer_calls
            .zip(earlier)
            .map(|(calls, earlier)| calls.replace(earlier));
        self.collect_initializer_calls(calls.as_deref().unwrap_or_default());
        let types = types?;
        // A declaration that is no port can be in error above the one that
        // completes a port. Resolve again to report it for the next call.
        if self.diags.error_count() == errors {
            let formals = ResolvedSignature {
                types: types.clone(),
                calls,
            };
            resolved.borrow_mut().insert(function, formals);
        }
        Some(types)
    }

    /// Read a declaration of a body no call has entered yet. A range or a
    /// parameter initializer in it may call a constant function, the one
    /// that declares it included, so the reading is one call deep.
    fn one_call_deep<T>(
        &mut self,
        range: TextRange,
        read: impl FnOnce(&mut Self) -> Option<T>,
    ) -> Option<T> {
        let depth = self.spendings.calls.get();
        if depth >= self.options.max_call_depth {
            let _ = self.call_too_deep(range);
            return None;
        }
        self.spendings.calls.set(depth + 1);
        let read = read(self);
        self.spendings.calls.set(depth);
        read
    }

    /// Initialize the locals and the implicit result after the arguments bind.
    fn frame(
        &mut self,
        function: &ast::FunctionDecl,
        variables: BTreeMap<String, Binding>,
        return_type: &DataType,
        disable_targets: validate::DisableTargets,
        mode: FrameMode,
        declarations: ResolvedDeclarations,
    ) -> Option<Frame<'a>> {
        let name = function.name()?;
        let modified_locals = (mode == FrameMode::CheckSkipped
            && self.folding_skipped_predicates())
        .then(|| modified_locals(function));
        let mut variables = variables;
        if mode == FrameMode::CheckSkipped {
            for (name, binding) in &mut variables {
                if modified_locals
                    .as_ref()
                    .is_none_or(|written| written.contains(name))
                {
                    if let Binding::Value { value, .. } = binding {
                        *value = None;
                    }
                }
            }
        }
        let mut frame = Frame::declarations(self.scope, function, mode);
        frame.bindings = RefCell::new(
            variables
                .into_iter()
                .map(|(name, binding)| (name, Local::Variable(binding, None)))
                .collect(),
        );
        frame.declarations = declarations;
        frame.disable_targets = disable_targets;
        frame.modified_locals = modified_locals;
        frame.bind(
            name,
            Local::FunctionResult(
                Binding::Value {
                    ty: return_type.clone(),
                    value: (mode != FrameMode::CheckSkipped || frame.knows_initial_value(name))
                        .then(|| Value::initial(return_type))
                        .flatten(),
                },
                None,
            ),
        );
        for item in function.items() {
            let decl = match ast::Item::from_node(item) {
                ast::Item::Var(decl) => decl,
                ast::Item::Param(decl) => {
                    frame.declare_parameters(self, &decl, mode).ok()?;
                    continue;
                }
                ast::Item::Typedef(decl) => {
                    frame.declare_typedef(self, &decl).ok()?;
                    continue;
                }
                _ => continue,
            };
            let ty = frame.variable_type(self, &decl)?;
            for declared in decl.names() {
                let Some(declared_name) = declared.name() else {
                    continue;
                };
                let item_type = frame.declarator_type(self, declared_name, &ty, &declared);
                // A port declared again in the body, as `input n;
                // integer n;`, keeps the value of its argument.
                let start = match frame.value(declared_name) {
                    Some(value) => Some(value.convert_to(&item_type)),
                    None if mode == FrameMode::CheckSkipped
                        && (!frame.knows_initial_value(declared_name)
                            || frame.declared(declared_name).is_some()) =>
                    {
                        None
                    }
                    None => Value::initial(&item_type),
                };
                let binding = Binding::Value {
                    ty: item_type.clone(),
                    value: start,
                };
                // The initializer is stored as a write; a `const` variable
                // is sealed after it.
                frame.bind(declared_name, Local::Variable(binding, None));
                if let Some(init) = declared.value() {
                    if mode != FrameMode::Execute {
                        if mode == FrameMode::CheckDeclarations && !needs_target(&init, &item_type)
                        {
                            frame.check_bare_writes(self, &init);
                        } else {
                            frame.read_for_check(self, mode, |inner| {
                                inner.check_assignment(&init, &item_type);
                            });
                        }
                        if frame.knows_initial_value(declared_name) {
                            let value = frame.initializer_value(self, &init, &item_type);
                            let mut bindings = frame.bindings.borrow_mut();
                            if let Some(Local::Variable(Binding::Value { value: slot, .. }, _)) =
                                bindings.get_mut(identifier_key(declared_name))
                            {
                                *slot = value;
                            }
                        }
                        if decl.is_const() {
                            frame.seal(declared_name);
                        }
                        continue;
                    }
                    // A later declaration can shadow a name used in this initializer.
                    let value = frame.value_of(self, &init, Some(&item_type)).ok()?;
                    frame
                        .store(
                            self,
                            declared_name,
                            &Target::default(),
                            value,
                            declared.syntax().text_range(),
                        )
                        .ok()?;
                }
                if decl.is_const() {
                    frame.seal(declared_name);
                }
            }
        }
        Some(frame)
    }
}

fn modified_locals(function: &ast::FunctionDecl) -> HashSet<String> {
    // Visit every possible target, including a key passed to a writing
    // method and loop updates. Shadowed names can conservatively share a key.
    function
        .syntax()
        .descendants()
        .filter(|node| {
            matches!(
                node.kind(),
                SyntaxKind::LVALUE | SyntaxKind::INC_DEC_STMT | SyntaxKind::FOR_STMT
            ) || ast::Call::cast(node.clone())
                .and_then(|call| call.callee())
                .and_then(|callee| dotted_method_name(&callee))
                .is_some_and(|method| {
                    writing_method(&method).is_some()
                        || method
                            .first_token_text()
                            .is_some_and(|name| ArrayMethod::writes_name(identifier_key(name)))
                })
        })
        .flat_map(|node| node.descendants())
        .filter_map(ast::PathExpr::cast)
        .filter_map(|path| {
            path.segments()
                .next()
                .map(|name| identifier_key(&name).to_owned())
        })
        .collect()
}

impl<'a> Frame<'a> {
    /// A frame of `function` that holds declarations only: no call has bound
    /// an argument, and the result has no type. A name the body has not
    /// declared yet is read where the function was declared, as a scope
    /// outside the body reads it.
    fn declarations(site: &'a dyn Resolver, function: &ast::FunctionDecl, mode: FrameMode) -> Self {
        Self {
            declaring_scope: FunctionScope::new(site, function),
            name: function.name().unwrap_or_default().to_owned(),
            bindings: RefCell::new(BTreeMap::new()),
            shadowed: Vec::new(),
            declarations: ResolvedDeclarations::default(),
            disable_targets: validate::DisableTargets::new(),
            mode,
            modified_locals: None,
            recording: Cell::new(false),
            unread: RefCell::new(Vec::new()),
            bound: RefCell::new(Vec::new()),
        }
    }

    /// [`Self::declarations`] of a signature, on the heap: a call the body
    /// makes while its argument types are read resolves its own, and each
    /// level of that recursion holds one.
    fn signature(site: &'a dyn Resolver, function: &ast::FunctionDecl) -> Box<Self> {
        Box::new(Self::declarations(site, function, FrameMode::Signature))
    }
}

impl Frame<'_> {
    /// The type a variable declaration of the body writes before its names,
    /// read among the declarations before it. `None` when it is not read.
    /// The names of an enum written as the type of the variables are the
    /// function's before an initializer reads them (§6.19).
    fn variable_type(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        decl: &ast::VarDecl,
    ) -> Option<DataType> {
        let ty = self
            .read_declarations(evaluator, |inner| inner.type_in(decl.syntax()))
            .unwrap_or_else(DataType::logic);
        if ty == DataType::Error {
            return None;
        }
        if declares_enum(decl.syntax()).is_some() {
            self.bind_enum(&ty);
        }
        Some(ty)
    }

    /// The type one declarator of a variable declaration gives its name. A
    /// completed port already has its combined type, including signing
    /// supplied by either declaration; any other name takes the type of the
    /// declaration with the dimensions of its declarator.
    fn declarator_type(
        &self,
        evaluator: &mut Evaluator<'_>,
        name: &str,
        ty: &DataType,
        item: &ast::DeclItem,
    ) -> DataType {
        let port = match self.bindings.borrow().get(identifier_key(name)) {
            Some(Local::Variable(binding, _)) => binding.ty().cloned(),
            _ => None,
        };
        port.unwrap_or_else(|| {
            self.read_declarations(evaluator, |inner| inner.with_dimensions(ty, item))
        })
    }

    fn knows_initial_value(&self, name: &str) -> bool {
        self.modified_locals
            .as_ref()
            .is_some_and(|written| !written.contains(identifier_key(name)))
    }

    fn read_for_check<T>(
        &self,
        evaluator: &mut Evaluator<'_>,
        mode: FrameMode,
        read: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T {
        if mode == FrameMode::CheckSkipped {
            self.read(evaluator, read)
        } else {
            self.read_declarations(evaluator, read)
        }
    }

    fn initializer_value(
        &self,
        evaluator: &mut Evaluator<'_>,
        init: &SyntaxNode,
        ty: &DataType,
    ) -> Option<Value> {
        self.read(evaluator, |inner| {
            inner.skipped_value(|probe| probe.evaluate(init, Some(ty)))
        })
    }

    /// The type the frame's name `name` is declared with.
    fn declared(&self, name: &str) -> Option<DataType> {
        self.bindings
            .borrow()
            .get(identifier_key(name))?
            .binding()
            .ty()
            .cloned()
    }

    /// The declared return type, which an explicit `return` converts to even
    /// where a declaration of a block or pattern arm takes the function's
    /// name (IEEE 1800-2017 §13.4.1).
    fn result_type(&self) -> Option<DataType> {
        let key = identifier_key(&self.name);
        // The first declaration of the name in an open scope holds what it
        // shadows, which is the result.
        let shadowed = self.shadowed.iter().flatten().find(|(name, _)| name == key);
        match shadowed {
            Some((_, Some(result))) => result.binding().ty().cloned(),
            _ => self.declared(&self.name),
        }
    }

    /// Makes the function's name mean its result again, for a `return` that
    /// leaves every scope that declares the name.
    fn uncover_result(&mut self) {
        let key = identifier_key(&self.name);
        let mut result = None;
        for block in &mut self.shadowed {
            block.retain(|(name, previous)| {
                let shadows = name == key;
                if shadows && result.is_none() {
                    result = previous.clone();
                }
                !shadows
            });
        }
        if let Some(result) = result {
            self.bindings.get_mut().insert(key.to_owned(), result);
        }
    }

    /// The value the frame's name `name` holds.
    fn value(&self, name: &str) -> Option<Value> {
        self.bindings
            .borrow()
            .get(identifier_key(name))?
            .binding()
            .value()
            .cloned()
    }

    /// Makes the variable `name` a `const` one: it is read and no longer
    /// written, not even by a pop an expression reads.
    fn seal(&mut self, name: &str) {
        let mut bindings = self.bindings.borrow_mut();
        let key = identifier_key(name);
        if let Some(Local::Variable(binding, _)) = bindings.remove(key) {
            bindings.insert(key.to_owned(), Local::ReadOnly(binding));
        }
    }

    fn bind(&mut self, name: &str, local: Local) {
        let name = identifier_key(name).to_owned();
        let previous = self.bindings.borrow_mut().insert(name.clone(), local);
        if self.recording.get() {
            self.bound
                .borrow_mut()
                .push((name.clone(), previous.clone()));
        }
        if let Some(block) = self.shadowed.last_mut() {
            block.push((name, previous));
        }
    }

    /// Binds the names of the enum that `ty` is, as a typedef of the
    /// function binds them (IEEE 1800-2017 §6.19).
    fn bind_enum(&mut self, ty: &DataType) {
        bind_enum_names(ty, |name, binding| {
            self.bind(name, Local::ConstantOrType(binding));
        });
    }

    /// Parameters are constants in both views of the frame. Read their
    /// declarations in order, with the arguments and variables only typed.
    fn declare_parameters(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        decl: &ast::ParamDecl,
        mode: FrameMode,
    ) -> Result<(), ()> {
        let range = decl.syntax().text_range();
        if let Some(parameters) = self.declarations.parameters.get(&range).cloned() {
            self.rebind_parameters(&parameters);
            return Ok(());
        }
        let (signing, written) = self.read_declarations(evaluator, |inner| {
            let signing = signing_only(decl.syntax());
            let written = if signing.is_none() {
                inner.type_in(decl.syntax())
            } else {
                None
            };
            (signing, written)
        });
        let mut parameters = Vec::new();
        // The names of an enum written as the type of the parameters are the
        // function's before a value reads them (§6.19).
        if let Some(ty) = written
            .as_ref()
            .filter(|_| declares_enum(decl.syntax()).is_some())
        {
            self.declare_parameter_enum(ty, &mut parameters);
        }
        for assign in decl.assignments() {
            self.declare_parameter(
                evaluator,
                &assign,
                written.as_ref(),
                signing,
                decl.is_type(),
                (mode == FrameMode::CheckDeclarations).then_some(&mut parameters),
            )?;
        }
        if mode == FrameMode::CheckDeclarations {
            Rc::make_mut(&mut self.declarations)
                .parameters
                .insert(range, parameters);
        }
        Ok(())
    }

    /// Binds again, in the scopes of the execution, the parameters resolved
    /// for a declaration when its declarations were checked.
    fn rebind_parameters(&mut self, parameters: &[(String, Binding)]) {
        for (name, binding) in parameters {
            self.bind(name, Local::ConstantOrType(binding.clone()));
        }
    }

    /// Binds the names of an enum written as the type of a parameter
    /// declaration: the function's before a value reads them (IEEE 1800-2017
    /// §6.19).
    fn declare_parameter_enum(&mut self, ty: &DataType, parameters: &mut Vec<(String, Binding)>) {
        bind_enum_names(ty, |name, binding| {
            self.bind(name, Local::ConstantOrType(binding.clone()));
            parameters.push((name.to_owned(), binding));
        });
    }

    /// One assignment of a parameter declaration of the body, read among the
    /// declarations before it. It is recorded in `parameters` when the
    /// declarations are checked.
    fn declare_parameter(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        assign: &ast::ParamAssign,
        written: Option<&DataType>,
        signing: Option<Sign>,
        is_type: bool,
        mut parameters: Option<&mut Vec<(String, Binding)>>,
    ) -> Result<(), ()> {
        let Some(parameter) = self.read_declarations(evaluator, |inner| {
            inner.parameter(assign, written, signing, is_type)
        }) else {
            return Err(());
        };
        let (name, binding) = parameter;
        if let Some(parameters) = &mut parameters {
            parameters.push((name.clone(), binding.clone()));
        }
        self.bind(&name, Local::ConstantOrType(binding));
        Ok(())
    }

    fn declare_typedef(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        decl: &ast::TypedefDecl,
    ) -> Result<(), ()> {
        if decl.is_forward() {
            evaluator.diags.unsupported(
                decl.syntax().text_range(),
                "a forward typedef in a constant function",
            );
            return Err(());
        }
        let (name, ty) = self
            .read_declarations(evaluator, |inner| inner.typedef(decl))
            .ok_or(())?;
        if ty == DataType::Error {
            return Err(());
        }
        bind_typedef(decl, &name, ty, |name, binding, _| {
            self.bind(name, Local::ConstantOrType(binding));
        });
        Ok(())
    }

    /// Reads something with an evaluator over this frame.
    fn read<T>(
        &self,
        evaluator: &mut Evaluator<'_>,
        body: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T {
        // The body reads its free names where the function was declared, not
        // among the locals of the function that called it.
        let locals = Locals {
            parent: self.declaring_scope.resolver(),
            name: &self.name,
            bindings: &self.bindings,
            read_values: true,
            constant_function: self.mode != FrameMode::CheckRuntime,
            recording: &self.recording,
            unread: &self.unread,
        };
        // A pattern key may use a local's type, but its current value is
        // available only to expressions executed by this call (§10.9.1).
        let declarations = Locals {
            read_values: false,
            ..locals
        };
        let value_probe = evaluator.value_probe;
        let mut inner = evaluator.in_scope(&locals);
        inner.constant_scope = &declarations;
        inner.value_probe = value_probe;
        // A pop written as an operand of a larger expression writes the
        // queue while the expression is read (`pop_operand`), and `first`,
        // `last`, `next` and `prev` of an associative array write the key
        // they find into their argument (`iterator_operand`).
        let pops = |evaluator: &mut Evaluator<'_>,
                    callee: &ast::PathExpr,
                    call: Option<&ast::Call>,
                    want: bool| self.pop_operand(evaluator, callee, call, want);
        inner.pops = Some(&pops);
        let iterator = |evaluator: &mut Evaluator<'_>,
                        method: ArrayMethod,
                        call: &MethodCall<'_>,
                        name: &SyntaxNode,
                        receiver: &Evaluated,
                        receiver_path: Option<&ReadPath<'_>>,
                        want: bool| {
            self.iterator_operand(
                evaluator,
                &KeyCall {
                    method,
                    call,
                    name,
                    receiver,
                    receiver_path,
                },
                want,
            )
        };
        inner.iterator = Some(&iterator);
        body(&mut inner)
    }

    fn read_declarations<T>(
        &self,
        evaluator: &mut Evaluator<'_>,
        body: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T {
        if self.mode == FrameMode::Signature {
            let bindings = self.bindings.borrow();
            let scope = SignatureScope {
                parent: self.declaring_scope.resolver(),
                names: SignatureNames::Body {
                    locals: &bindings,
                    above: None,
                    unread: self.recording.get().then_some(&self.unread),
                },
                values: None,
                constant_call: false,
                default: None,
            };
            return body(&mut evaluator.in_scope(&scope));
        }
        self.read(evaluator, |inner| {
            // The inner scope keeps the two writes of the frame: a pop and
            // a key written into its argument are checked where no value
            // is read too.
            let (pops, iterator) = (inner.pops, inner.iterator);
            let mut declarations = inner.in_scope(inner.constant_scope);
            declarations.pops = pops;
            declarations.iterator = iterator;
            body(&mut declarations)
        })
    }

    /// The value of an expression of the body, read in the frame's scope,
    /// or `Err` when it is not a constant. An expression that is a pop of
    /// a queue, and nothing more, removes the element first (IEEE 1800-2017
    /// §7.10.2).
    fn value_of(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        expression: &SyntaxNode,
        target: Option<&DataType>,
    ) -> Result<Value, ()> {
        if let Some(call) = whole_expression::<ast::Call>(expression) {
            if let Some((value, ty)) = self.pop_call(evaluator, &call)? {
                let Some(target) = target else {
                    return Ok(value);
                };
                if Evaluated::new(ty.clone(), Some(value.clone()))
                    .incompatible_assignment(target, true)
                {
                    let text = expression.text();
                    let range = expression.text_range();
                    evaluator.cannot_take(range, text, &ty, target);
                    return Err(());
                }
                return Ok(value.convert_to(target));
            }
        }
        self.read(evaluator, |inner| inner.evaluate(expression, target))
            .ok_or(())
    }

    /// The truth of a condition of the body: `None` when an unknown bit
    /// leaves it undecided, `Err` when it is not a constant.
    fn truth_of(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        expression: &SyntaxNode,
    ) -> Result<Option<bool>, ()> {
        if let Some(call) = whole_expression::<ast::Call>(expression) {
            if let Some((value, ty)) = self.pop_call(evaluator, &call)? {
                if !readable_as_truth(&ty) {
                    return report(
                        evaluator,
                        expression.text_range(),
                        format!(
                            "a condition shall be integral, real or a string, and this is a {ty}"
                        ),
                    );
                }
                return Ok(value.truth());
            }
        }
        // The type and the value are read together. Read one after the
        // other, a condition reported each error in it twice, as where a
        // member is missing.
        let read = self.read(evaluator, |inner| inner.evaluate_whole(expression));
        if read.ty == DataType::Error {
            return Err(());
        }
        if !readable_as_truth(&read.ty) {
            return report(
                evaluator,
                expression.text_range(),
                format!(
                    "a condition shall be integral, real or a string, and this is a {}",
                    read.ty
                ),
            );
        }
        Ok(read.value.and_then(|value| value.truth()))
    }

    /// Check the functions called by an untaken branch or a loop body
    /// that never runs, without executing the calls.
    fn check_skipped_statement(
        &self,
        evaluator: &mut Evaluator<'_>,
        skipped: Option<ast::Stmt>,
    ) -> Result<(), ()> {
        let Some(skipped) = skipped else {
            return Ok(());
        };
        self.check_skipped_calls(evaluator, skipped.syntax())
    }

    fn check_skipped_calls(
        &self,
        evaluator: &mut Evaluator<'_>,
        node: &SyntaxNode,
    ) -> Result<(), ()> {
        let bodies = self.read_declarations(evaluator, |inner| {
            validate::typed_call_tree(node, inner.scope, Some(&self.name), false)
        });
        if evaluator.check_call_bodies(bodies) {
            Ok(())
        } else {
            Err(())
        }
    }

    fn result(&self) -> Option<Value> {
        self.value(&self.name)
    }

    /// Spends one step of the budget of the call.
    fn step(&self, evaluator: &mut Evaluator<'_>, range: TextRange) -> Ran {
        if evaluator.spend_step(range, "the constant function") {
            Ok(Flow::Next)
        } else {
            Err(())
        }
    }

    fn run(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        function: &ast::FunctionDecl,
    ) -> Option<Value> {
        for statement in function.statements() {
            if self.execute(evaluator, &statement).ok()? != Flow::Next {
                break;
            }
        }
        self.result()
    }

    /// Ends the lifetime of block or loop declarations on every exit path.
    fn scoped<T>(&mut self, body: impl FnOnce(&mut Self) -> T) -> T {
        self.shadowed.push(Vec::new());
        let result = body(self);
        self.leave_scope();
        result
    }

    fn leave_scope(&mut self) {
        for (name, previous) in self
            .shadowed
            .pop()
            .expect("an active scope")
            .into_iter()
            .rev()
        {
            let mut bindings = self.bindings.borrow_mut();
            match previous {
                Some(binding) => {
                    bindings.insert(name, binding);
                }
                None => {
                    bindings.remove(&name);
                }
            }
        }
    }

    /// Visit each statement once, including both arms of a branch and the
    /// body of a loop. Blocks and loop headers introduce lexical bindings.
    /// Before execution, check foreach headers, calls used as statements, and
    /// expressions that take their type from the target.
    fn check_statement_types(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        function: &ast::FunctionDecl,
        mode: FrameMode,
    ) -> Result<(), ()> {
        use SyntaxKind::*;
        enum Visit {
            Node(SyntaxNode),
            MemberStatement(SyntaxNode),
            MatchArm(ast::CaseItem, DataType),
            PredicateTerm(case_matches::Term),
            LeaveScope,
        }
        let mut pending: Vec<_> = function
            .statements()
            .map(|s| Visit::Node(s.syntax().clone()))
            .collect();
        pending.reverse();
        while let Some(visit) = pending.pop() {
            let node = match visit {
                Visit::Node(node) => node,
                Visit::MemberStatement(member) => {
                    self.check_expression_type(evaluator, mode, &member, true);
                    continue;
                }
                Visit::MatchArm(item, selector_type) => {
                    self.shadowed.push(Vec::new());
                    self.check_match_arm(evaluator, mode, &item, &selector_type)?;
                    pending.push(Visit::LeaveScope);
                    if let Some(body) = item.statement() {
                        pending.push(Visit::Node(body.syntax().clone()));
                    }
                    continue;
                }
                Visit::PredicateTerm(term) => {
                    self.check_predicate_term(evaluator, mode, &term)?;
                    continue;
                }
                Visit::LeaveScope => {
                    self.leave_scope();
                    continue;
                }
            };
            if matches!(
                node.kind(),
                CASE_STMT
                    | FOR_STMT
                    | FOREACH_STMT
                    | WHILE_STMT
                    | DO_WHILE_STMT
                    | REPEAT_STMT
                    | FOREVER_STMT
                    | RETURN_STMT
            ) {
                if let Some(reads) = &evaluator.skipped_reads {
                    reads.borrow_mut().has_deferred_predicate = true;
                }
            }
            match node.kind() {
                IF_STMT if let Some(terms) = predicate_of(&node) => {
                    if let Some(reads) = &evaluator.skipped_reads {
                        reads.borrow_mut().has_deferred_predicate = true;
                    }
                    let statement = ast::IfStmt::from_syntax(node.clone());
                    // The scope of the pattern variables holds the terms and
                    // the first branch, and ends before the `else` branch.
                    // Visits run from the end of the list.
                    let branch = |arm: ast::Stmt| Visit::Node(arm.syntax().clone());
                    pending.extend(statement.else_branch().map(branch));
                    pending.push(Visit::LeaveScope);
                    pending.extend(statement.then_branch().map(branch));
                    pending.extend(terms.into_iter().rev().map(Visit::PredicateTerm));
                    self.shadowed.push(Vec::new());
                    continue;
                }
                CASE_STMT if ast::CaseStmt::from_syntax(node.clone()).is_matches() => {
                    let case = ast::CaseStmt::from_syntax(node);
                    let selector = case.selector().ok_or(())?;
                    let ty = self.read_for_check(evaluator, mode, |inner| {
                        inner.value_of_node(&selector, SELF, false).ty
                    });
                    if ty == DataType::Error {
                        return Err(());
                    }
                    if ty == DataType::Void {
                        return report(
                            evaluator,
                            selector.text_range(),
                            "a pattern-matching case needs a selector with a value",
                        );
                    }
                    self.check_case_patterns(evaluator, mode, &case, &ty)?;
                    let start = pending.len();
                    for arm in case.arms() {
                        if let Some(item) = ast::CaseItem::cast(arm.clone()) {
                            pending.push(Visit::MatchArm(item, ty.clone()));
                        } else {
                            pending.push(Visit::Node(arm));
                        }
                    }
                    pending[start..].reverse();
                    continue;
                }
                CASE_STMT => {
                    // Bind items before visiting their expressions, even in
                    // a branch that never runs (§11.9, §12.5). The value pass
                    // binds them again: a later query may run a body checked
                    // in this one.
                    let case = ast::CaseStmt::from_syntax(node.clone());
                    let mut tagged = Vec::new();
                    for item in case.arms().filter_map(ast::CaseItem::cast) {
                        let bounds = item
                            .syntax()
                            .child_nodes(VALUE_RANGE)
                            .flat_map(|range| ast::exprs(&range));
                        for expr in item.patterns().chain(bounds) {
                            tagged.extend(evaluator.untyped_tagged(&SyntaxElement::Node(expr)));
                        }
                    }
                    if !tagged.is_empty() {
                        let selector = case.selector().ok_or(())?;
                        let ty = self.read_for_check(evaluator, mode, |inner| {
                            inner.value_of_node(&selector, SELF, false).ty
                        });
                        if ty == DataType::Error {
                            return Err(());
                        }
                        evaluator.give_tagged_type(&tagged, &ty);
                    }
                }
                SEQ_BLOCK | FOR_STMT | FOREACH_STMT => {
                    self.shadowed.push(Vec::new());
                    pending.push(Visit::LeaveScope);
                    if let Some(foreach) = ast::ForeachStmt::cast(node.clone()) {
                        let Some(array) = foreach.array() else {
                            return report(
                                evaluator,
                                node.text_range(),
                                "`foreach` names no array",
                            );
                        };
                        let names = foreach.loop_variable_slots();
                        self.foreach_header(evaluator, &array, &names, mode)?;
                        if let Some(body) = foreach.body() {
                            pending.push(Visit::Node(body.syntax().clone()));
                        }
                        continue;
                    }
                }
                BLOCK_ITEM | VAR_DECL => {
                    self.declare(evaluator, &node, mode)?;
                    continue;
                }
                FOR_SPEC if mode == FrameMode::CheckDeclarations => {
                    // The condition is wrapped in EXPR. A direct member
                    // child of the header is a standalone step.
                    let start = pending.len();
                    pending.extend(node.children().map(|child| {
                        if child.kind() == MEMBER_EXPR {
                            Visit::MemberStatement(child)
                        } else {
                            Visit::Node(child)
                        }
                    }));
                    pending[start..].reverse();
                    continue;
                }
                TASK_ENABLE => {
                    if mode == FrameMode::CheckDeclarations {
                        if let Some(member) = node.child_node(MEMBER_EXPR) {
                            self.check_expression_type(evaluator, mode, &member, true);
                            continue;
                        }
                    }
                    // A call of a function as a statement is checked as a
                    // call read for a value is, each argument in the type of
                    // its port; any other call has its arguments typed one by
                    // one, as its children.
                    let call = ast::TaskEnable::from_syntax(node.clone()).call();
                    let callee = call
                        .as_ref()
                        .and_then(|call| call.callee())
                        .or_else(|| node.child_node(PATH_EXPR).and_then(ast::PathExpr::cast));
                    let args = call.as_ref().and_then(ast::Call::args);
                    // A system function is checked whole, its count of
                    // arguments too.
                    if let Some(call) = call.as_ref().filter(|call| is_constant_system_call(call)) {
                        if mode == FrameMode::CheckDeclarations {
                            self.read_declarations(evaluator, |inner| inner.call(call, false));
                            continue;
                        }
                    }
                    if self.check_call_statement(
                        evaluator,
                        mode,
                        &node,
                        callee.clone(),
                        args.as_ref(),
                    )? {
                        continue;
                    }
                    // A standalone path must call a subroutine even when
                    // only checking a body that will not run (Annex A.6.10).
                    if let Some(callee) = callee.filter(|_| call.is_none()) {
                        self.check_bare_method_receiver(evaluator, &callee)?;
                        if self.name_alone(evaluator, &callee) {
                            continue;
                        }
                        if mode == FrameMode::CheckDeclarations {
                            self.check_expression_type(evaluator, mode, callee.syntax(), true);
                            continue;
                        }
                    }
                }
                EXPR_STMT => {
                    let statement = ast::ExprStmt::from_syntax(node.clone());
                    let Ok(operand) = checked_void_operand(evaluator, &statement) else {
                        continue;
                    };
                    match operand {
                        Some(ast::ExprKind::Path(callee)) => {
                            self.check_bare_method_receiver(evaluator, &callee)?;
                            // `void'(x);` names no function, and `void'(f);`
                            // calls one, as `x;` and `f;` do.
                            if self.check_call_statement(
                                evaluator,
                                mode,
                                callee.syntax(),
                                Some(callee.clone()),
                                None,
                            )? || self.name_alone(evaluator, &callee)
                            {
                                continue;
                            }
                            // Any other path under `void'` stands as a
                            // statement does, and names a method as `x.len;`
                            // does (Annex A.6.10).
                            if mode == FrameMode::CheckDeclarations {
                                self.check_expression_type(evaluator, mode, callee.syntax(), true);
                                continue;
                            }
                        }
                        Some(ast::ExprKind::Call(call)) if mode == FrameMode::CheckDeclarations => {
                            self.read_declarations(evaluator, |inner| inner.call(&call, false));
                            continue;
                        }
                        Some(ast::ExprKind::Member(member))
                            if mode == FrameMode::CheckDeclarations =>
                        {
                            self.check_expression_type(evaluator, mode, member.syntax(), true);
                            continue;
                        }
                        _ => {}
                    }
                }
                // A disable target names a block and is not a value expression.
                DISABLE_STMT | TF_PORT | ATTRIBUTE | TYPE_EXPR | TYPEDEF_DECL => continue,
                _ if ast::is_expr(&node) => {
                    self.check_expression_type(evaluator, mode, &node, false);
                    continue;
                }
                BLOCKING_ASSIGN | INC_DEC_STMT
                    if node.child_node(LVALUE).is_some_and(|lvalue| {
                        ast::Lvalue::from_syntax(lvalue).writes_call_result()
                    }) =>
                {
                    self.check_rejected_write(evaluator, &node);
                    continue;
                }
                // Check a pattern or an unpacked concatenation in its
                // assignment context. Other sources still have their calls
                // checked below, each in its own context.
                BLOCKING_ASSIGN | INC_DEC_STMT
                    if mode == FrameMode::CheckDeclarations
                        && !has_pattern_or_tagged(&node)
                        && !self.assigns_array_concatenation(&node) => {}
                // A void member or a method result has no storage. Check
                // the target without reading a tag or running the method.
                LVALUE if mode == FrameMode::CheckDeclarations => {
                    if let Some(target) = ast::Lvalue::from_syntax(node.clone()).expr() {
                        if matches!(target.kind(), MEMBER_EXPR | SELECT_EXPR)
                            || dotted_method(&target).is_some()
                        {
                            self.read_declarations(evaluator, |inner| {
                                inner.update_target_type(&target)
                            });
                            continue;
                        }
                        if let Some(concat) = ast::Concat::cast(target.clone()) {
                            if self.check_concat_types(evaluator, &concat).is_ok() {
                                // A statement with a pattern does not come here.
                                let indices = concat_target::index_expressions(&target).plain;
                                pending.extend(indices.into_iter().rev().map(Visit::Node));
                            }
                            continue;
                        }
                    }
                }
                BLOCKING_ASSIGN | INC_DEC_STMT => {
                    let guarded = mode == FrameMode::CheckDeclarations;
                    let untyped = self
                        .read_declarations(evaluator, |inner| inner.check_update(&node, guarded));
                    pending.extend(untyped.into_iter().rev().map(Visit::Node));
                    continue;
                }
                IF_STMT if evaluator.skipped_reads.is_some() => {
                    let statement = ast::IfStmt::from_syntax(node.clone());
                    if let Some(condition) = statement.condition() {
                        if evaluator.folding_skipped_predicates() {
                            let truth = self
                                .read(evaluator, |inner| {
                                    inner.skipped_value(|probe| probe.evaluate(&condition, None))
                                })
                                .and_then(|value| value.truth());
                            let skipped = match truth {
                                Some(true) => statement.else_branch(),
                                Some(false) => statement.then_branch(),
                                None => None,
                            };
                            if let Some(skipped) = skipped {
                                if let Some(reads) = &evaluator.skipped_reads {
                                    reads
                                        .borrow_mut()
                                        .site()
                                        .untaken_arms
                                        .push(skipped.syntax().clone());
                                }
                            }
                        } else if let Some(reads) = &evaluator.skipped_reads {
                            reads.borrow_mut().has_deferred_predicate = true;
                        }
                    }
                }
                RETURN_STMT => {
                    if let Some(value) = ast::ReturnStmt::from_syntax(node.clone()).value() {
                        let target = self.result_type().unwrap_or(DataType::Error);
                        if mode == FrameMode::CheckDeclarations && !needs_target(&value, &target) {
                            self.check_expression_type(evaluator, mode, &value, false);
                        } else if target != DataType::Error {
                            self.read_for_check(evaluator, mode, |inner| {
                                inner.check_assignment(&value, &target);
                            });
                        }
                        continue;
                    }
                }
                _ => {}
            }
            let start = pending.len();
            pending.extend(node.children().map(Visit::Node));
            pending[start..].reverse();
        }
        Ok(())
    }

    /// Checks the method calls in a write whose target the parser rejected.
    /// The target gives no type, so a `$` in an index and braces on the
    /// right-hand side have no context to be typed in, and no expression is
    /// typed whole. One with a pattern is left alone, as its methods can
    /// read a member of the pattern. The names in the write and the bodies
    /// of the functions it calls are checked apart from this.
    fn check_rejected_write(&self, evaluator: &mut Evaluator<'_>, write: &SyntaxNode) {
        let target = write
            .child_node(SyntaxKind::LVALUE)
            .and_then(|lvalue| ast::Lvalue::from_syntax(lvalue).expr());
        let value = ast::BlockingAssign::cast(write.clone()).and_then(|assign| assign.value());
        let indices = target.map(|target| concat_target::index_expressions(&target).plain);
        for expression in indices.into_iter().flatten().chain(value) {
            if !has_pattern_or_tagged(&expression)
                && self.check_method_arguments(evaluator, &expression, false)
            {
                self.check_bare_writes(evaluator, &expression);
            }
        }
    }

    /// A width guard can leave a reversed vector select on either side
    /// of the write (#1071). Follow declared member and element types
    /// without reading indices. A slice keeps its dimension, and the
    /// ordinary update check resolves its bounds if this is an array.
    fn assigns_array_concatenation(&self, node: &SyntaxNode) -> bool {
        let Some(assign) = ast::BlockingAssign::cast(node.clone()) else {
            return false;
        };
        assign.value().as_ref().is_some_and(array_source)
            && assign
                .lvalue()
                .and_then(|lhs| self.declared_target(&lhs))
                .is_some_and(|ty| ty.array().is_some())
    }

    fn declared_target(&self, lhs: &ast::Lvalue) -> Option<DataType> {
        let path = ast::PathExpr::cast(lhs.expr()?)?;
        let mut ty = self.declared(path.name()?)?;
        for step in value_selections(path.syntax(), 1) {
            let step = step.ok()?;
            ty = match step.kind() {
                SyntaxKind::PATH_NAME => ty.member(step.first_token_text()?)?.ty.clone(),
                SyntaxKind::SELECT if ast::exprs(&step).count() == 1 => ty.array()?.element_type(),
                SyntaxKind::SELECT => continue,
                _ => return None,
            };
        }
        Some(ty)
    }

    /// A call supplies its own formal types. Check its patterns and unpacked
    /// concatenations even when the enclosing expression needs no type check.
    fn check_expression_type(
        &self,
        evaluator: &mut Evaluator<'_>,
        mode: FrameMode,
        expression: &SyntaxNode,
        statement: bool,
    ) {
        use SyntaxKind::*;
        // Check the whole expression so operators supply the context of
        // tagged values. Case items already have their selector's type.
        // A type reference is compared by case_of_types, never as a value.
        if (expression.descendant(TYPED_ASSIGN_PATTERN).is_some()
            || expression.descendant(TAGGED_EXPR).is_some())
            && whole_expression::<ast::TypeExpr>(expression).is_none()
        {
            self.read_for_check(evaluator, mode, |inner| inner.type_of(expression));
            return;
        }
        // The other modes type the expression, and each call with it. A
        // miscounted call is reported once, so nothing types it again.
        if mode == FrameMode::CheckDeclarations
            && !self.check_method_arguments(evaluator, expression, statement)
        {
            return;
        }
        let mut check_calls_only = mode == FrameMode::CheckDeclarations;
        let array_arguments = check_calls_only
            && expression.language().is_systemverilog()
            && expression.descendant(CONCAT).is_some();
        let mut calls = Vec::new();
        let mut pending = vec![expression.clone()];
        while let Some(node) = pending.pop() {
            if let Some(call) = ast::Call::cast(node.clone()) {
                if has_pattern_or_tagged(&node) {
                    calls.push(call);
                    continue;
                }
                if !array_arguments || self.check_array_arguments(evaluator, &call, &mut pending) {
                    continue;
                }
            }
            check_calls_only |= matches!(
                node.kind(),
                ASSIGN_PATTERN | TYPE_EXPR | PATTERN_ITEM | NEW_EXPR
            );
            pending.extend(children_in_scope(&node));
        }
        if check_calls_only {
            for call in calls.into_iter().rev() {
                self.read_for_check(evaluator, mode, |inner| inner.call(&call, false));
            }
            self.check_bare_writes(evaluator, expression);
        } else {
            self.read_for_check(evaluator, mode, |inner| inner.type_of(expression));
        }
    }

    /// Each actual has its own assignment context (§10.8). Check only
    /// braces passed to array ports. Keep the other arguments on the walk
    /// for nested calls. Return false to walk the children as usual.
    fn check_array_arguments(
        &self,
        evaluator: &mut Evaluator<'_>,
        call: &ast::Call,
        pending: &mut Vec<SyntaxNode>,
    ) -> bool {
        let Some(args) = call.args().filter(has_braced_argument) else {
            return false;
        };
        let Some(function) = self.called_function(evaluator, call.callee()) else {
            return false;
        };
        self.read_declarations(evaluator, |inner| {
            let Some(matched) = inner.match_arguments(
                &function,
                function.name().unwrap_or_default(),
                Some(&args),
                call.syntax().text_range(),
            ) else {
                return;
            };
            for (actual, ty) in matched.actuals.into_iter().zip(matched.port_types) {
                let Some(ast::Expr::Node(expr)) = actual.and_then(|arg| arg.expr()) else {
                    continue;
                };
                let source = expr.syntax();
                if let Some(ty) = ty
                    .filter(|ty| ty.array().is_some() && Evaluator::has_array_concatenation(source))
                {
                    inner.check_assignment(source, &ty);
                } else {
                    pending.push(source.clone());
                }
            }
        });
        true
    }

    /// Validate method names, argument counts and unpacked concatenations,
    /// including standalone paths and statements that never run
    /// (IEEE 1800-2017 §6.16, §6.19.5, §7.5, §7.9, §7.10.2).
    /// Name resolution has already checked the body. A
    /// reduction of an array is typed whole, as its `with` clause gives the
    /// type it combines (§7.12.3).
    /// For an expression receiver, use [`Self::check_expression_method`].
    /// `statement` means the expression stands on its own as a subroutine
    /// call. Returns `false` after reporting an error.
    fn check_method_arguments(
        &self,
        evaluator: &mut Evaluator<'_>,
        expression: &SyntaxNode,
        statement: bool,
    ) -> bool {
        let mut valid = true;
        let mut pending = vec![expression.clone()];
        // The paths that name what a call calls: read with the call.
        let mut callees = Vec::new();
        // The receivers that reported. What is written in one was typed
        // with it, so nothing in one is reported again.
        let mut reported: Vec<TextRange> = Vec::new();
        while let Some(node) = pending.pop() {
            // A type query's operand is not evaluated. A receiver
            // already typed by the path check has already reported.
            let at = node.text_range();
            if node.kind() == SyntaxKind::TYPE_EXPR
                || reported.iter().any(|receiver| receiver.contains_range(at))
            {
                continue;
            }
            if let Some(member) = ast::MemberExpr::cast(node.clone()) {
                // Checking the receiver also checks its descendants. Walk
                // only the arguments, under the usual type-query exclusions.
                let args = children_in_scope(&node).filter_map(ast::ArgList::cast);
                let start = pending.len();
                pending.extend(args.flat_map(|list| {
                    let args = list.args().map(|arg| arg.syntax().clone());
                    args.collect::<Vec<_>>()
                }));
                pending[start..].reverse();
                valid &= self.check_expression_method(
                    evaluator,
                    &member,
                    statement && node == *expression,
                );
                continue;
            }
            let query = ast::Call::cast(node.clone()).filter(queries_a_type);
            let start = pending.len();
            match &query {
                Some(query) => pending.extend(
                    Evaluator::arguments(query)
                        .iter()
                        .skip(1)
                        .map(|argument| argument.syntax().clone()),
                ),
                None => pending.extend(children_in_scope(&node)),
            }
            pending[start..].reverse();
            if callees.contains(&node) {
                continue;
            }
            let Some((callee, name, call)) = dotted_method(&node) else {
                continue;
            };
            if call.is_some() {
                callees.push(callee.syntax().clone());
            }
            let at = callee.syntax().text_range();
            let text = identifier_key(name.first_token_text().unwrap_or_default());
            // The `with` clause of any other method is reported where the
            // call is typed.
            if node.child_node(SyntaxKind::WITH_CLAUSE).is_some()
                && Reduction::from_name(text).is_none()
            {
                continue;
            }
            if !self.method_receiver_named(&callee) {
                continue;
            }
            let errors = evaluator.diags.error_count();
            let receiver = self.read_declarations(evaluator, |inner| {
                inner.path_before(&callee, false, Some(&name))
            });
            if evaluator.diags.error_count() != errors {
                reported.push(TextRange::new(at.start, name.text_range().start));
                valid = false;
            }
            if receiver.is_type {
                continue;
            }
            match receiver.ty {
                DataType::String | DataType::Enum(_) | DataType::Array(_) => {}
                // A call, and a standalone path, which is one (A.6.10),
                // name a method of a type that has none.
                ref ty
                    if has_no_methods(ty)
                        && (call.is_some() || (statement && node == *expression)) => {}
                _ => continue,
            }
            let Some(method) = method_of(&receiver.ty, text) else {
                // A method this crate does not read yet is reported where
                // its statement is typed, as every construct is.
                if deferred_array_method(&receiver.ty, text).is_some() {
                    continue;
                }
                evaluator
                    .diags
                    .error(name.text_range(), no_such_method(text, &receiver.ty));
                valid = false;
                continue;
            };
            // The receiver's rule comes before any check of the arguments,
            // as where the call is typed (§7.8.1).
            if method.array_iterates().is_some() && wildcard_index(&receiver.ty) {
                continue;
            }
            let counted = self.read_declarations(evaluator, |inner| match &call {
                _ if matches!(method, Method::Reduction(_)) => {
                    let call = call
                        .as_ref()
                        .map_or_else(|| MethodCall::bare(&name), MethodCall::from);
                    let reduced = inner.method_call(receiver, method, &name, call, false, None);
                    reduced.ty != DataType::Error
                }
                Some(call) => inner
                    .check_method_actuals(method, &receiver.ty, &MethodCall::from(call))
                    .is_ok(),
                None => inner.no_arguments(method, &receiver.ty, &name).is_ok(),
            });
            valid &= counted;
        }
        valid
    }

    /// Check a postfix receiver and the suffix that follows it without
    /// reading values (IEEE 1800-2017 Annex A.8.1). The walk checks the
    /// arguments separately.
    fn check_expression_method(
        &self,
        evaluator: &mut Evaluator<'_>,
        member: &ast::MemberExpr,
        require_method: bool,
    ) -> bool {
        let (Some(receiver), Some(name)) = (
            member.receiver(),
            member.syntax().child_node(SyntaxKind::PATH_NAME),
        ) else {
            return true;
        };
        self.read_declarations(evaluator, |inner| {
            let errors = inner.diags.error_count();
            let ty = inner.value_of_expr(&receiver, false).ty;
            if inner.diags.error_count() != errors || ty == DataType::Error {
                return false;
            }
            let call = MethodCall::from(member);
            if !require_method && !call.calls_method(&ty) {
                return inner.member_selection(&ty, &name).is_ok();
            }
            let text = identifier_key(name.first_token_text().unwrap_or_default());
            let Some(method) = method_of(&ty, text) else {
                // Unsupported methods are reported if the expression runs.
                if deferred_array_method(&ty, text).is_some() {
                    return true;
                }
                inner
                    .diags
                    .error(name.text_range(), no_such_method(text, &ty));
                return false;
            };
            if matches!(method, Method::Reduction(_)) {
                let receiver = Evaluated::new(ty, None);
                let reduced = inner.method_call(receiver, method, &name, call, false, None);
                return reduced.ty != DataType::Error;
            }
            if inner.check_method_clause(method, &call).is_err() {
                return false;
            }
            // The receiver's rule comes first, as in evaluation (§7.8.1).
            if method.array_iterates().is_some() && wildcard_index(&ty) {
                return true;
            }
            if call.args.is_some() {
                inner.check_method_actuals(method, &ty, &call).is_ok()
            } else {
                inner.no_arguments(method, &ty, &name).is_ok()
            }
        })
    }

    /// Whether the declaration walk should check methods on this path.
    /// Its first name must denote a function variable or a constant in scope.
    fn method_receiver_named(&self, callee: &ast::PathExpr) -> bool {
        callee.segments().next().is_some_and(|base| {
            let base = identifier_key(&base);
            if let Some(local) = self.bindings.borrow().get(base) {
                return !matches!(local.binding(), Binding::Type(_));
            }
            let scope = self.declaring_scope.resolver();
            scope.constant_name(base) == ConstantName::ConstantOrType
                && !matches!(scope.lookup_type(&[base]), Some(Binding::Type(_)))
        })
    }

    /// A method written in `expression` without its parentheses is checked
    /// for the array it writes whether or not its statement runs, as the
    /// names of the body tell of a call with parentheses (`validate.rs`). A
    /// variable of the function is one it writes, and what precedes the
    /// name is typed for no other.
    fn check_bare_writes(&self, evaluator: &mut Evaluator<'_>, expression: &SyntaxNode) {
        for path in bare_writes(expression) {
            if path.name().is_some_and(|base| !self.writable(base)) {
                let _ =
                    self.read_declarations(evaluator, |inner| self.bare_write_target(inner, &path));
            }
        }
    }

    /// Bind a block or loop declaration. An untaken call checks the
    /// initializer against the declared type without reading its value.
    fn declare(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        item: &SyntaxNode,
        mode: FrameMode,
    ) -> Ran {
        let declaration = match ast::Item::from_node(item.clone()) {
            ast::Item::Var(decl) => Some(decl),
            ast::Item::Param(decl) => {
                self.declare_parameters(evaluator, &decl, mode)?;
                return Ok(Flow::Next);
            }
            ast::Item::Typedef(decl) => {
                self.declare_typedef(evaluator, &decl)?;
                return Ok(Flow::Next);
            }
            _ => ast::VarDecl::cast(item.clone()),
        };
        let Some(decl) = declaration else {
            return report(
                evaluator,
                item.text_range(),
                "this block item is not a declaration of a variable",
            );
        };
        let ty = self
            .read(evaluator, |inner| inner.type_in(decl.syntax()))
            .unwrap_or_else(DataType::logic);
        if ty == DataType::Error {
            return Err(());
        }
        // The names of an enum written as the type of the variables are the
        // block's before an initializer reads them, and leave with it (§6.19).
        if declares_enum(decl.syntax()).is_some() {
            self.bind_enum(&ty);
        }
        for declared in decl.names() {
            let Some(name) = declared.name() else {
                continue;
            };
            let item_type = self.read(evaluator, |inner| inner.with_dimensions(&ty, &declared));
            let value = match declared.value() {
                Some(init)
                    if mode == FrameMode::CheckDeclarations && !needs_target(&init, &item_type) =>
                {
                    self.check_expression_type(evaluator, mode, &init, false);
                    None
                }
                Some(init) if mode != FrameMode::Execute => {
                    self.read_for_check(evaluator, mode, |inner| {
                        inner.check_assignment(&init, &item_type)
                    });
                    if self.knows_initial_value(name) {
                        self.initializer_value(evaluator, &init, &item_type)
                    } else {
                        None
                    }
                }
                None if self.knows_initial_value(name) => Value::initial(&item_type),
                None if mode != FrameMode::Execute => None,
                Some(init) => Some(self.value_of(evaluator, &init, Some(&item_type))?),
                None => Value::initial(&item_type),
            };
            let binding = Binding::Value {
                ty: item_type,
                value,
            };
            self.bind(
                name,
                if decl.is_const() {
                    Local::ReadOnly(binding)
                } else {
                    Local::Variable(binding, None)
                },
            );
        }
        Ok(Flow::Next)
    }

    fn execute(&mut self, evaluator: &mut Evaluator<'_>, statement: &ast::Stmt) -> Ran {
        let range = statement.syntax().text_range();
        self.step(evaluator, range)?;
        if let Some(probe) = evaluator.skipped_call_probe {
            if probe.functions.borrow().len() == 1 {
                probe.statements.borrow_mut().insert(range);
                if matches!(statement.kind(), ast::StmtKind::Return(_)) {
                    probe.returned.set(true);
                }
            }
        }
        // A `disable` a statement inside this one ran is the value of its arm,
        // not returned from it: this may be the statement it ends.
        let ran = match statement.kind() {
            ast::StmtKind::Null => Ok(Flow::Next),
            ast::StmtKind::Unclassified => {
                evaluator
                    .diags
                    .unsupported(range, "an unrecognized statement in a constant function");
                Err(())
            }
            ast::StmtKind::Seq(block) => self.scoped(|frame| {
                for item in block.items() {
                    frame.declare(evaluator, &item, FrameMode::Execute)?;
                }
                for inner in block.statements() {
                    match frame.execute(evaluator, &inner)? {
                        Flow::Next => {}
                        other => return Ok(other),
                    }
                }
                Ok(Flow::Next)
            }),
            ast::StmtKind::If(statement) => {
                let Some(condition) = statement.condition() else {
                    return report(evaluator, range, "`if` has no condition");
                };
                if let Some(terms) = case_matches::predicate_terms(&condition) {
                    // The variables of the patterns live in the condition
                    // and the first branch.
                    let ran = self.scoped(|frame| {
                        if !frame.predicate_holds(evaluator, &terms)? {
                            frame.check_skipped_statement(evaluator, statement.then_branch())?;
                            return Ok(None);
                        }
                        frame.body(evaluator, statement.then_branch()).map(Some)
                    })?;
                    if let Some(flow) = ran {
                        self.check_skipped_statement(evaluator, statement.else_branch())?;
                        Ok(flow)
                    } else {
                        self.body(evaluator, statement.else_branch())
                    }
                } else {
                    // A condition that is `false` or has an unknown bit is not
                    // true: the else branch runs (IEEE 1800-2017 §12.4).
                    let truth = self.truth_of(evaluator, &condition)?;
                    let (taken, skipped) = if truth == Some(true) {
                        (statement.then_branch(), statement.else_branch())
                    } else {
                        (statement.else_branch(), statement.then_branch())
                    };
                    self.check_skipped_statement(evaluator, skipped)?;
                    taken.map_or(Ok(Flow::Next), |branch| self.execute(evaluator, &branch))
                }
            }
            ast::StmtKind::Case(statement) => self.case(evaluator, statement, range),
            ast::StmtKind::For(statement) => {
                self.scoped(|frame| frame.for_loop(evaluator, statement, range))
            }
            ast::StmtKind::While(statement) => {
                let Some(condition) = statement.condition() else {
                    return report(evaluator, range, "`while` has no condition");
                };
                self.conditional_loop(evaluator, range, Some(condition), statement.body(), &[])
            }
            ast::StmtKind::DoWhile(statement) => loop {
                self.step(evaluator, range)?;
                match self.body(evaluator, statement.body())? {
                    Flow::Broken => break Ok(Flow::Next),
                    exit @ (Flow::Returned | Flow::Disabled(_)) => break Ok(exit),
                    Flow::Next | Flow::Continued => {}
                }
                let Some(condition) = statement.condition() else {
                    return report(evaluator, range, "`do` has no condition");
                };
                match self.truth_of(evaluator, &condition)? {
                    Some(true) => {}
                    _ => break Ok(Flow::Next),
                }
            },
            ast::StmtKind::Repeat(statement) => {
                let Some(count) = statement.count() else {
                    return report(evaluator, range, "`repeat` has no count");
                };
                let count = self.value_of(evaluator, &count, None)?;
                let Some(count) = count.to_i128() else {
                    return report(
                        evaluator,
                        range,
                        "the count of `repeat` shall be a known integer",
                    );
                };
                if count <= 0 {
                    self.check_skipped_statement(evaluator, statement.body())?;
                }
                let mut flow = Flow::Next;
                for _ in 0..count.max(0).min(i32::MAX as i128) {
                    self.step(evaluator, range)?;
                    match self.body(evaluator, statement.body())? {
                        Flow::Broken => break,
                        exit @ (Flow::Returned | Flow::Disabled(_)) => {
                            flow = exit;
                            break;
                        }
                        Flow::Next | Flow::Continued => {}
                    }
                }
                Ok(flow)
            }
            ast::StmtKind::Forever(statement) => loop {
                self.step(evaluator, range)?;
                match self.body(evaluator, statement.body())? {
                    Flow::Broken => break Ok(Flow::Next),
                    exit @ (Flow::Returned | Flow::Disabled(_)) => break Ok(exit),
                    Flow::Next | Flow::Continued => {}
                }
            },
            ast::StmtKind::Blocking(assignment) => self.assign(evaluator, assignment, range),
            ast::StmtKind::IncDec(statement) => self.inc_dec(evaluator, statement),
            ast::StmtKind::Return(statement) => {
                if let Some(value) = statement.value() {
                    let ty = self.result_type().unwrap_or(DataType::Error);
                    let value = self.value_of(evaluator, &value, Some(&ty))?;
                    self.uncover_result();
                    let name = self.name.clone();
                    self.store(evaluator, &name, &Target::default(), value, range)?;
                }
                Ok(Flow::Returned)
            }
            ast::StmtKind::Break => Ok(Flow::Broken),
            ast::StmtKind::Continue => Ok(Flow::Continued),
            ast::StmtKind::Par(_) => {
                report(evaluator, range, "a parallel block in a constant function")
            }
            ast::StmtKind::Nonblocking(_) => report(
                evaluator,
                range,
                "a nonblocking assignment in a constant function",
            ),
            ast::StmtKind::Delay(_, _)
            | ast::StmtKind::Event(_, _)
            | ast::StmtKind::Cycle(_, _) => {
                report(evaluator, range, "a timing control in a constant function")
            }
            ast::StmtKind::Wait(_) | ast::StmtKind::WaitOrder(_) => {
                report(evaluator, range, "a wait in a constant function")
            }
            ast::StmtKind::Disable(statement) => {
                let target = self.disable_targets[&statement.syntax().text_range()];
                Ok(Flow::Disabled(target))
            }
            ast::StmtKind::Trigger(_) => {
                report(evaluator, range, "an event trigger in a constant function")
            }
            ast::StmtKind::ProcdAssign(_) => report(
                evaluator,
                range,
                "a procedural continuous assignment in a constant function",
            ),
            ast::StmtKind::Task(task) => {
                if let Some(member) = task
                    .syntax()
                    .child_node(SyntaxKind::MEMBER_EXPR)
                    .and_then(ast::MemberExpr::cast)
                {
                    return self.member_statement(evaluator, &member);
                }
                if let Some(call) = task.call() {
                    if let Some(flow) = self.discarded_call(evaluator, &call)? {
                        return Ok(flow);
                    }
                } else if let Some(callee) = task
                    .syntax()
                    .child_node(SyntaxKind::PATH_EXPR)
                    .and_then(ast::PathExpr::cast)
                {
                    // A method that writes an array takes its arguments in
                    // parentheses, and none without them (Annex A.8.2).
                    if let Some(flow) = self.bare_array_write(evaluator, &callee)? {
                        return Ok(flow);
                    }
                    // A method that gives a value, written without its
                    // parentheses, is read as a statement and its value is
                    // done without (Annex A.8.2, §13.4).
                    if let Some(flow) = self.value_method_statement(evaluator, &callee, None)? {
                        return Ok(flow);
                    }
                    if self.array_method(evaluator, &callee)? {
                        return Err(());
                    }
                    // A function called by its name alone writes no list of
                    // arguments.
                    if self.call_statement(
                        evaluator,
                        callee.syntax(),
                        Some(callee.clone()),
                        None,
                    )? {
                        return Ok(Flow::Next);
                    }
                    // A name alone that is no task or function is refused
                    // at the name, as where the statement does not run.
                    if self.name_alone(evaluator, &callee) {
                        return Err(());
                    }
                }
                let name = task
                    .syntax()
                    .first_token_text()
                    .unwrap_or("a task")
                    .to_owned();
                report(
                    evaluator,
                    range,
                    format!("a call of `{name}` in a constant function"),
                )
            }
            ast::StmtKind::Macro(_) => {
                evaluator
                    .diags
                    .unsupported(range, "a text macro in a constant function");
                Err(())
            }
            ast::StmtKind::Expr(statement) => {
                // `void'(s.itoa(5));` and `void'(f(x));` call the method or
                // the function as a statement does (IEEE 1800-2017 §6.24,
                // §13.4): the call runs and the value the cast does without
                // is not read (A.6.10).
                match checked_void_operand(evaluator, statement)? {
                    Some(ast::ExprKind::Call(call)) => {
                        if let Some(flow) = self.discarded_call(evaluator, &call)? {
                            return Ok(flow);
                        }
                    }
                    Some(ast::ExprKind::Path(callee)) => {
                        if let Some(flow) = self.bare_array_write(evaluator, &callee)? {
                            return Ok(flow);
                        }
                        if let Some(flow) = self.value_method_statement(evaluator, &callee, None)? {
                            return Ok(flow);
                        }
                        if self.call_statement(
                            evaluator,
                            callee.syntax(),
                            Some(callee.clone()),
                            None,
                        )? {
                            return Ok(Flow::Next);
                        }
                        if self.name_alone(evaluator, &callee) {
                            return Err(());
                        }
                    }
                    Some(ast::ExprKind::Member(member)) => {
                        return self.member_statement(evaluator, &member);
                    }
                    _ => {}
                }
                evaluator
                    .diags
                    .unsupported(range, "an expression as a statement of a constant function");
                Err(())
            }
            ast::StmtKind::Foreach(statement) => {
                self.scoped(|frame| frame.foreach_loop(evaluator, statement, range))
            }
            ast::StmtKind::Assertion(_)
            | ast::StmtKind::Immediate(_)
            | ast::StmtKind::Randcase(_)
            | ast::StmtKind::Randsequence(_)
            | ast::StmtKind::ClockingBlock(_)
            | ast::StmtKind::CheckerInstantiation(_) => report(
                evaluator,
                range,
                "a verification statement in a constant function",
            ),
        };
        after_disable(statement, ran)
    }

    /// Runs the body of a loop.
    fn body(&mut self, evaluator: &mut Evaluator<'_>, body: Option<ast::Stmt>) -> Ran {
        match body {
            Some(body) => self.execute(evaluator, &body),
            None => Ok(Flow::Next),
        }
    }

    fn for_loop(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        statement: &ast::ForStmt,
        range: TextRange,
    ) -> Ran {
        let Some(spec) = statement.spec() else {
            return report(evaluator, range, "`for` has no header");
        };
        let mut condition = None;
        let mut steps: Vec<SyntaxNode> = Vec::new();
        let mut clause = 0;
        for element in spec.children_with_tokens() {
            if element.kind() == SyntaxKind::SEMI {
                clause += 1;
            } else if let Some(child) = element.into_node() {
                match clause {
                    // The parser diagnosed this initializer at its operator.
                    0 if child.kind() == SyntaxKind::ERROR => return Err(()),
                    0 => {
                        self.step_of(evaluator, &child)?;
                    }
                    1 => condition = Some(child),
                    _ => steps.push(child),
                }
            }
        }
        self.conditional_loop(evaluator, range, condition, statement.body(), &steps)
    }

    /// A `while` or a `for` after its initializer. A failed first test
    /// skips the body and the steps. An exit from the first pass of the
    /// body can also leave the steps unchecked by execution.
    fn conditional_loop(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        range: TextRange,
        condition: Option<SyntaxNode>,
        body: Option<ast::Stmt>,
        steps: &[SyntaxNode],
    ) -> Ran {
        let mut completed_pass = false;
        let flow = loop {
            if let Some(condition) = &condition {
                if self.truth_of(evaluator, condition)? != Some(true) {
                    if !completed_pass {
                        self.check_skipped_statement(evaluator, body)?;
                    }
                    break Flow::Next;
                }
            }
            self.step(evaluator, range)?;
            if let Some(body) = &body {
                match self.execute(evaluator, body)? {
                    Flow::Broken => break Flow::Next,
                    exit @ (Flow::Returned | Flow::Disabled(_)) => break exit,
                    Flow::Next | Flow::Continued => {}
                }
            }
            for step in steps {
                self.step_of(evaluator, step)?;
            }
            completed_pass = true;
        };
        if !completed_pass {
            for step in steps {
                self.check_skipped_calls(evaluator, step)?;
            }
        }
        Ok(flow)
    }

    /// Execute a postfix method call in a statement and discard its result.
    fn member_statement(&mut self, evaluator: &mut Evaluator<'_>, member: &ast::MemberExpr) -> Ran {
        let result = self.read(evaluator, |inner| {
            inner.member_of_value(member, SELF, true, true)
        });
        result.value.map(|_| Flow::Next).ok_or(())
    }

    /// A clause of a `for` header. In the step, a function can be called
    /// for its side effects (IEEE 1800-2017 A.6.8).
    fn step_of(&mut self, evaluator: &mut Evaluator<'_>, clause: &SyntaxNode) -> Ran {
        match clause.kind() {
            SyntaxKind::BLOCKING_ASSIGN => {
                // A clause `i++` of a `for` header is read as an assignment
                // without a value and an increment as its operator.
                let assignment = ast::BlockingAssign::from_syntax(clause.clone());
                let increment = clause
                    .children_with_tokens()
                    .filter_map(|element| element.into_token())
                    .find(|token| matches!(token.kind(), SyntaxKind::PLUS2 | SyntaxKind::DASH2));
                match (assignment.value().is_none(), increment, assignment.lvalue()) {
                    (true, Some(token), Some(lvalue)) => {
                        let kind = if token.kind() == SyntaxKind::PLUS2 {
                            SyntaxKind::PLUS
                        } else {
                            SyntaxKind::DASH
                        };
                        self.increment(evaluator, &lvalue, kind, clause.text_range())
                    }
                    _ => self.assign(evaluator, &assignment, clause.text_range()),
                }
            }
            SyntaxKind::VAR_DECL => self.declare(evaluator, clause, FrameMode::Execute),
            SyntaxKind::MEMBER_EXPR => {
                self.member_statement(evaluator, &ast::MemberExpr::from_syntax(clause.clone()))
            }
            SyntaxKind::CALL => {
                if let Some(call) = ast::Call::cast(clause.clone()) {
                    if let Some(flow) = self.method_statement(evaluator, &call)? {
                        return Ok(flow);
                    }
                }
                self.value_of(evaluator, clause, None)?;
                Ok(Flow::Next)
            }
            SyntaxKind::INC_DEC_STMT => {
                self.inc_dec(evaluator, &ast::IncDecStmt::from_syntax(clause.clone()))
            }
            _ => report(
                evaluator,
                clause.text_range(),
                "unrecognized clause of a `for` header",
            ),
        }
    }

    /// The declared array shape, before checking index expressions in the
    /// receiver. A select may itself name one of the loop variables, whose
    /// type depends on the dimensions that remain after the select. An
    /// unpacked array's element type (or a queue slice's array type) needs
    /// no index value or type to determine it. A member likewise has a
    /// declared type. Packed receivers have only integer loop variables.
    fn foreach_receiver_type(
        &self,
        evaluator: &mut Evaluator<'_>,
        array: &ast::PathExpr,
    ) -> Option<DataType> {
        self.read_declarations(evaluator, |inner| {
            let names = inner.path_binding_names(array.syntax(), None);
            let (len, binding) = inner.lookup_path_binding(&names, false)?;
            let mut ty = binding.ty()?.clone();
            for selection in value_selections(array.syntax(), len) {
                let selection = selection.ok()?;
                ty = match (&ty, selection.kind()) {
                    (DataType::Array(array), SyntaxKind::SELECT) => {
                        if ast::exprs(&selection).count() == 1 {
                            array.element_type()
                        } else if matches!(array.dims.first(), Some(ArrayDimension::Queue { .. })) {
                            ty
                        } else {
                            return None;
                        }
                    }
                    (DataType::Struct(record), SyntaxKind::PATH_NAME) => {
                        let index = record.member_index(selection.first_token_text()?)?;
                        record.members[index].ty.clone()
                    }
                    _ => return None,
                };
            }
            Some(ty)
        })
    }

    /// Bind the implicit loop variables and return the checked dimensions.
    /// Subscripts that name a loop variable are checked in that scope.
    /// The header is checked even when the loop or call is untaken.
    fn foreach_header(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        array: &ast::PathExpr,
        names: &[Option<SyntaxNode>],
        mode: FrameMode,
    ) -> Result<Vec<ArrayDimension>, ()> {
        // A loop variable with the name of its array (IEEE 1800 §12.7.3) is
        // one of the rules of the body that need neither a type nor a
        // scope, decided once for this reader and for elaboration; the
        // header reports it before the receiver is read.
        for (variable, rule) in body_rules::loop_variables(Some(array), names) {
            if rule == Rule::LoopVariableOfArray {
                return report(
                    evaluator,
                    variable.text_range(),
                    format!(
                        "`{}` is a loop variable that hides the array name in this `foreach`",
                        variable.text()
                    ),
                );
            }
        }
        // Only a receiver subscript that references an implicit variable
        // needs the shape-only pass. Otherwise the full receiver type is
        // already available, even for a packed select.
        let loop_index = array.selects().any(|selection| {
            selection
                .descendants()
                .filter_map(ast::PathExpr::cast)
                .any(|path| {
                    names.iter().flatten().any(|name| {
                        path.name().map(identifier_key) == Some(identifier_key(name.text()))
                    })
                })
        });
        let read_dimensions = |inner: &mut Evaluator<'_>| match inner.type_of(array.syntax()) {
            DataType::Error => Err(()),
            ty => Ok(foreach_dimensions(ty)),
        };
        let mut dimensions = if loop_index {
            self.foreach_receiver_type(evaluator, array)
                .map(foreach_dimensions)
                .unwrap_or_default()
        } else {
            self.read_declarations(evaluator, read_dimensions)?
        };
        for (index, name) in names.iter().enumerate() {
            let Some(name) = name else {
                continue;
            };
            let ty = loop_variable_type(dimensions.get(index));
            let value = if mode == FrameMode::Execute {
                Value::initial(&ty)
            } else {
                None
            };
            self.bind(
                name.text(),
                Local::Variable(Binding::Value { ty, value }, None),
            );
        }
        if loop_index {
            dimensions = self.read_declarations(evaluator, read_dimensions)?;
        }
        let array = array.syntax();
        let mut unindexed = false;
        for (index, name) in names.iter().enumerate() {
            let Some(variable) = name else {
                unindexed = true;
                continue;
            };
            let Some(dimension) = dimensions.get(index) else {
                let at = if index == 0 { array } else { variable };
                let named = names.iter().flatten().count();
                return report(
                    evaluator,
                    at.text_range(),
                    format!(
                        "a `foreach` names no more loop variables than its array has dimensions: \
                         `{}` has {}, and this one names {named} loop variables",
                        array.text(),
                        dimensions.len()
                    ),
                );
            };
            // An associative array with the wildcard index type shall not
            // be used in a `foreach` (IEEE 1800-2017 §7.8.1): its keys have
            // no one type for the loop variable. A rule of the language,
            // whether or not the loop is one a constant evaluates.
            let kind = match dimension {
                ArrayDimension::Any => {
                    return report(
                        evaluator,
                        variable.text_range(),
                        "a `foreach` shall not iterate an associative array with the wildcard \
                         index type `*`",
                    );
                }
                ArrayDimension::Fixed(_) => continue,
                ArrayDimension::Dynamic => "dynamic array",
                ArrayDimension::Queue { .. } => "queue",
                ArrayDimension::Associative(_) => "associative array",
            };
            // Only constant evaluation needs an index to select the nested array.
            if unindexed && self.mode != FrameMode::CheckRuntime {
                evaluator.diags.unsupported(
                    variable.text_range(),
                    format!(
                        "`foreach` over a {kind}, nested after an empty loop variable, in \
                         a constant function"
                    ),
                );
                return Err(());
            }
        }
        Ok(dimensions)
    }

    /// `foreach ( a [ i, j ] ) body`: each loop variable takes, in nested
    /// loops, the indices of one dimension of `a`, from the left bound of
    /// its range to its right bound, and the body runs once for each
    /// (IEEE 1800-2017 §12.7.3). A loop variable has the index type of an
    /// associative array or `int` for any other dimension. An empty slot
    /// skips its dimension. Without a loop variable the body never runs.
    fn foreach_loop(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        statement: &ast::ForeachStmt,
        range: TextRange,
    ) -> Ran {
        let Some(path) = statement.array() else {
            return report(evaluator, range, "`foreach` names no array");
        };
        let names = statement.loop_variable_slots();
        let mut dimensions = self
            .foreach_header(evaluator, &path, &names, FrameMode::Execute)?
            .into_iter();
        let mut slots = Vec::with_capacity(names.len());
        let mut holds_none = false;
        for (index, name) in names.into_iter().enumerate() {
            // An empty slot consumes a dimension without reading its value.
            let dimension = dimensions.next();
            let Some(variable) = name else {
                slots.push(Slot::Skipped);
                continue;
            };
            match dimension {
                Some(ArrayDimension::Fixed(bound)) => slots.push(Slot::Variable(variable, bound)),
                Some(ArrayDimension::Associative(index_type)) => {
                    // The keys of an associative array are read from its
                    // value when the loop over its dimension starts, in the
                    // order of its index type, and the loop variable has
                    // that type (IEEE 1800-2017 §12.7.3, §7.8). The header
                    // has already refused the wildcard index type (§7.8.1).
                    slots.push(Slot::Key(variable, *index_type));
                }
                // The elements a dynamic array or a queue holds are read
                // from its value when the loop starts (IEEE 1800-2017
                // §12.7.3, §7.5.1, §7.10.1). In the first dimension the loop
                // variables name, they are read once, here; in a later one,
                // the loop over it starts at each pass of the loop before,
                // and reads the elements the loop variables of those select
                // then (`foreach_elements`).
                Some(ArrayDimension::Dynamic | ArrayDimension::Queue { .. }) => {
                    if index != 0 {
                        slots.push(Slot::Elements(variable));
                        continue;
                    }
                    let value = self.value_of(evaluator, path.syntax(), None).ok();
                    let Some(Value::Array(elements)) = value else {
                        evaluator.diags.unsupported(
                            variable.text_range(),
                            "`foreach` over a dynamic array or a queue that holds no constant value \
                             in a constant function",
                        );
                        return Err(());
                    };
                    // An empty one runs no pass, but its header is still
                    // checked whole.
                    if elements.is_empty() {
                        holds_none = true;
                        slots.push(Slot::Skipped);
                        continue;
                    }
                    slots.push(Slot::Variable(
                        variable,
                        Range::new(0, elements.len() as i128 - 1),
                    ));
                }
                Some(ArrayDimension::Any) | None => return Err(()),
            }
        }
        let loops = Loops {
            statement,
            array: path.syntax().clone(),
            slots,
            range,
            entered: Cell::new(false),
        };
        let flow = if holds_none || loops.slots.iter().all(|slot| matches!(slot, Slot::Skipped)) {
            Flow::Next
        } else {
            self.foreach_level(evaluator, &loops, 0)?
        };
        if !loops.entered.get() {
            self.check_skipped_statement(evaluator, statement.body())?;
        }
        match flow {
            Flow::Broken => Ok(Flow::Next),
            other => Ok(other),
        }
    }

    /// One slot of a `foreach`: the body once every loop variable is bound,
    /// else a pass over the dimension of this slot for each value of the
    /// variables in the slots after it.
    fn foreach_level(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        loops: &Loops<'_>,
        level: usize,
    ) -> Ran {
        let slot = match loops.slots.get(level) {
            None => {
                self.step(evaluator, loops.range)?;
                loops.entered.set(true);
                return self.body(evaluator, loops.statement.body());
            }
            Some(Slot::Skipped) => return self.foreach_level(evaluator, loops, level + 1),
            Some(slot) => slot,
        };
        let (variable, bound) = match slot {
            Slot::Key(..) => return self.foreach_keys(evaluator, loops, level),
            // The elements of a dynamic array or a queue in a later
            // dimension are counted each time the loop over it starts.
            Slot::Elements(variable) => {
                let Some(bound) = self.foreach_elements(evaluator, loops, level)? else {
                    return Ok(Flow::Next);
                };
                (variable, bound)
            }
            Slot::Variable(variable, bound) => (variable, *bound),
            Slot::Skipped => return Err(()),
        };
        let name = variable.text();
        let step = if bound.is_ascending() { 1 } else { -1 };
        let mut index = bound.left;
        loop {
            self.bind(name, loop_variable(index));
            match self.foreach_level(evaluator, loops, level + 1)? {
                Flow::Next | Flow::Continued => {}
                exit => break Ok(exit),
            }
            // The next index follows the value the loop variable has at the
            // end of the pass, which the body may have assigned.
            let Some(next) = self
                .value(name)
                .and_then(|current| current.to_i128())
                .and_then(|current| current.checked_add(step))
            else {
                return Err(());
            };
            if bound.position(next).is_none() {
                break Ok(Flow::Next);
            }
            index = next;
        }
    }

    /// The elements of a dynamic array or a queue in a later dimension
    /// (IEEE 1800-2017 §12.7.3, §7.5.1, §7.10.1): as many as the array
    /// holds at the element the loop variables of the slots before `level`
    /// select when the loop over it starts, read from 0, the bound kept for
    /// the loop as the one of the first dimension is. `Ok(None)` when it
    /// holds none, or when a loop variable before it selects no element, so
    /// that the body runs not at all.
    fn foreach_elements(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        loops: &Loops<'_>,
        level: usize,
    ) -> Result<Option<Range>, ()> {
        self.foreach_selected(evaluator, loops, level, |value| match value {
            Value::Array(elements) if !elements.is_empty() => {
                Some(Range::new(0, elements.len() as i128 - 1))
            }
            _ => None,
        })
    }

    /// The value, in the array of the `foreach`, at the element the loop
    /// variables of the slots before `level` select: the array itself for
    /// the first slot, and below it one select for each slot. `Ok(None)`
    /// when one of them selects no element, as a dimension whose array
    /// holds none is not gone into.
    fn foreach_selected<T>(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        loops: &Loops<'_>,
        level: usize,
        read: impl FnOnce(&Value) -> Option<T>,
    ) -> Result<Option<T>, ()> {
        let select = |frame: &Self, mut value: &Value| {
            for slot in &loops.slots[..level] {
                value = match slot {
                    Slot::Variable(variable, _) | Slot::Elements(variable) => frame
                        .value(variable.text())
                        .and_then(|index| index.to_i128())
                        .and_then(|index| match slot {
                            Slot::Variable(_, bound) => bound.position(index),
                            _ => usize::try_from(index).ok(),
                        })
                        .and_then(|position| match value {
                            Value::Array(elements) => elements.get(position),
                            _ => None,
                        }),
                    Slot::Key(variable, ..) => {
                        frame.value(variable.text()).and_then(|key| match value {
                            Value::Assoc(entries, _) => Value::entry(entries, &key),
                            _ => None,
                        })
                    }
                    // A dimension whose array holds none is not gone into.
                    Slot::Skipped => None,
                }?;
            }
            read(value)
        };
        // For a whole local array, borrow its current value and walk to the
        // selected row before reading its keys or length. No other row (or
        // even the selected row's elements) needs to be copied.
        if loops.array.children().count() == 1 {
            if let Some(name) = loops.array.child_text(SyntaxKind::PATH_NAME) {
                let bindings = self.bindings.borrow();
                if let Some(value) = bindings
                    .get(identifier_key(name))
                    .and_then(|local| local.binding().value())
                {
                    return Ok(select(self, value));
                }
            }
        }
        let value = self.value_of(evaluator, &loops.array, None)?;
        Ok(select(self, &value))
    }

    /// One slot of a `foreach` whose loop variable takes the keys of an
    /// associative array, in the order of its index type, each read when
    /// the loop over that dimension starts, at the element the loop
    /// variables of the slots before it select (IEEE 1800-2017 §12.7.3,
    /// §7.8): the body runs once for each key in that order, whatever the
    /// body assigns the loop variable, as Verilator reads it, and an entry
    /// the body deletes is still visited. An array that holds no entry,
    /// and one a loop variable before it selects no element of, run no pass.
    fn foreach_keys(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        loops: &Loops<'_>,
        level: usize,
    ) -> Ran {
        let Some(Slot::Key(variable, ty)) = loops.slots.get(level) else {
            return Err(());
        };
        let name = variable.text();
        let Some(keys) = self.foreach_selected(evaluator, loops, level, |value| match value {
            Value::Assoc(entries, _) => Some(sorted_keys(entries)),
            _ => None,
        })?
        else {
            return Ok(Flow::Next);
        };
        for key in keys {
            self.bind(
                name,
                Local::Variable(
                    Binding::Value {
                        ty: ty.clone(),
                        value: Some(key.clone()),
                    },
                    None,
                ),
            );
            match self.foreach_level(evaluator, loops, level + 1)? {
                Flow::Next | Flow::Continued => {}
                exit => return Ok(exit),
            }
        }
        Ok(Flow::Next)
    }

    /// A `case ... inside` (IEEE 1800-2017 §12.5.2, §11.4.13): each value of
    /// an arm and each range `[low:high]` of one is a member of a set the
    /// selector is compared with as `inside` compares it, by the wildcard
    /// equality or by its two bounds, and the first arm it is inside runs;
    /// an arm whose comparison is unknown is not one it is inside. The arms
    /// are typed before the selector is read, and those after the arm that
    /// runs are not read. With no arm that matches, the `default` runs, else
    /// the statement after the `case`.
    fn case_inside(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        statement: &ast::CaseStmt,
        selector: &SyntaxNode,
        selector_type: &DataType,
        range: TextRange,
    ) -> Ran {
        if !selector_type.is_integral() && *selector_type != DataType::String {
            return report(
                evaluator,
                selector.text_range(),
                format!(
                    "the selector of `case ... inside` shall be integral or a string, and this is a {selector_type}"
                ),
            );
        }
        let mut members: Vec<SyntaxElement> = Vec::new();
        let mut arms: Vec<ast::CaseItem> = Vec::new();
        let mut default = None;
        for arm in statement.arms() {
            if arm.kind() == SyntaxKind::CASE_DEFAULT {
                default = Some(arm);
            } else if let Some(item) = ast::CaseItem::cast(arm) {
                for member in item
                    .syntax()
                    .children()
                    .filter(|child| child.kind() == SyntaxKind::VALUE_RANGE || ast::is_expr(child))
                {
                    members.push(SyntaxElement::Node(member));
                    arms.push(item.clone());
                }
            }
        }
        let results = self.read(evaluator, |inner| {
            inner
                .inside_members(
                    &SyntaxElement::Node(selector.clone()),
                    &members,
                    range,
                    true,
                    true,
                )
                .ok()
        });
        let Some(results) = results else {
            return Err(());
        };
        for (result, item) in results.into_iter().zip(arms) {
            if result == Bit::One {
                return self.body(evaluator, item.statement());
            }
        }
        match default
            .and_then(ast::CaseDefault::cast)
            .and_then(|default| default.statement())
        {
            Some(statement) => self.execute(evaluator, &statement),
            None => Ok(Flow::Next),
        }
    }

    /// A `case`, a `casez` or a `casex` (IEEE 1364-2005 §9.5; IEEE 1800-2017
    /// §12.5): the first item that matches the selector as [`CaseComparison`]
    /// compares them runs, else the `default`, else the statement after the
    /// `case`. Every item is typed before the selector is read, and those
    /// after the one that runs are not read. Over type references the first
    /// item whose type matches runs ([`Evaluator::case_of_types`]).
    fn case(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        statement: &ast::CaseStmt,
        range: TextRange,
    ) -> Ran {
        let Some(selector) = statement.selector() else {
            return report(evaluator, range, "the `case` has no selector");
        };
        if statement.is_matches() {
            return self.case_matches(evaluator, statement, &selector);
        }
        let mut default = None;
        let mut items = Vec::new();
        for arm in statement.arms() {
            if arm.kind() == SyntaxKind::CASE_DEFAULT {
                default = ast::CaseDefault::cast(arm).and_then(|default| default.statement());
            } else if let Some(item) = ast::CaseItem::cast(arm) {
                items.extend(item.patterns().map(|pattern| (pattern, item.clone())));
            }
        }
        if !statement.is_inside() {
            let expressions: Vec<_> = std::iter::once(&selector)
                .chain(items.iter().map(|(pattern, _)| pattern))
                .collect();
            let of_types = self.read(evaluator, |inner| inner.case_of_types(&expressions, true));
            if let Some(selected) = of_types {
                return match (selected?, default) {
                    (Some(index), _) => self.body(evaluator, items[index].1.statement()),
                    (None, Some(statement)) => self.execute(evaluator, &statement),
                    (None, None) => Ok(Flow::Next),
                };
            }
        }
        let selector_type = self.read(evaluator, |inner| {
            inner.value_of_node(&selector, SELF, false).ty
        });
        if selector_type == DataType::Error {
            return Err(());
        }
        if statement.is_inside() {
            return self.case_inside(evaluator, statement, &selector, &selector_type, range);
        }
        for (pattern, _) in &items {
            let tagged = evaluator.untyped_tagged(&SyntaxElement::Node(pattern.clone()));
            evaluator.give_tagged_type(&tagged, &selector_type);
        }
        let mut types = vec![selector_type];
        for (pattern, _) in &items {
            let ty = self.read(evaluator, |inner| {
                inner.value_of_node(pattern, SELF, false).ty
            });
            if ty == DataType::Error {
                return Err(());
            }
            types.push(ty);
        }
        let comparison = match CaseComparison::of(&types) {
            Ok(comparison) => comparison,
            Err(index) => {
                let at = index
                    .checked_sub(1)
                    .map_or(&selector, |item| &items[item].0);
                return report(
                    evaluator,
                    at.text_range(),
                    CaseComparison::refused(&types, index),
                );
            }
        };
        let dont_cares = DontCares::of_keyword(statement.keyword().unwrap_or_default());
        let value = |evaluator: &mut Evaluator<'_>, node: &SyntaxNode| {
            self.read(evaluator, |inner| {
                inner.eval(node, comparison.context(), true)
            })
            .value
        };
        let errors = evaluator.diags.error_count();
        let Some(selected) = value(evaluator, &selector) else {
            // What kept the selector from having a value is the one report.
            if evaluator.diags.error_count() != errors {
                return Err(());
            }
            return report(
                evaluator,
                selector.text_range(),
                "the selector of a `case` is not a constant",
            );
        };
        for (pattern, item) in items {
            let candidate = value(evaluator, &pattern).ok_or(())?;
            if comparison
                .matches(&selected, &candidate, dont_cares)
                .ok_or(())?
            {
                return self.body(evaluator, item.statement());
            }
        }
        match default {
            Some(statement) => self.execute(evaluator, &statement),
            None => Ok(Flow::Next),
        }
    }

    /// The variable an assignment assigns, and the selects and member names
    /// it names in it, in source order.
    fn target(
        &self,
        evaluator: &mut Evaluator<'_>,
        lvalue: &ast::Lvalue,
    ) -> Result<(String, Vec<SyntaxNode>), ()> {
        let Some(expression) = lvalue.expr() else {
            return report(
                evaluator,
                lvalue.syntax().text_range(),
                "the assignment has no left-hand side",
            );
        };
        if let Some(pattern) = PatternTarget::cast(&expression) {
            // An assignment writes a pattern member by member, in
            // `assign_to_pattern`; only an operator asks for one variable.
            return report(
                evaluator,
                pattern.range(),
                pattern_target::OPERATOR_ON_PATTERN,
            );
        }
        let Some(path) = ast::PathExpr::cast(expression.clone()) else {
            // A concatenation is assigned by `assign_concat`, which the
            // callers reach before this. A stream takes the right-hand side
            // apart by its own rules (IEEE 1800-2017 §11.4.14.3).
            if expression.kind() == SyntaxKind::STREAM_CONCAT {
                evaluator
                    .diags
                    .unsupported(expression.text_range(), concat_target::STREAM_TARGET);
                return Err(());
            }
            // A replication repeats values and names no variable (Annex
            // A.8.5).
            if expression.kind() == SyntaxKind::REPLICATION {
                return report(
                    evaluator,
                    expression.text_range(),
                    concat_target::NO_VARIABLE,
                );
            }
            // What is left is a member or a select of the value of an
            // expression, which the step of a `for` can write.
            evaluator.diags.unsupported(
                expression.text_range(),
                "an assignment to a member or a select of the value of an expression in a \
                 constant function",
            );
            return Err(());
        };
        self.variable_of(evaluator, &path)
    }

    /// An assignment to an assignment pattern (IEEE 1800-2017 §10.9): the
    /// right-hand side is read once, in the context of any written type,
    /// before any member is written, so `T'{b, a} = '{a, b};` swaps the
    /// two. Each member then takes the element at its position, in order,
    /// its own selects read where it is written.
    fn assign_to_pattern(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        pattern: &PatternTarget,
        value: &SyntaxNode,
    ) -> Ran {
        let write = self
            .read(evaluator, |inner| {
                inner.check_pattern_target(pattern, Some(value))
            })
            .ok_or(())?;
        let new = if write.explicit {
            let source = self
                .read(evaluator, |inner| {
                    inner
                        .checked_assignment_source(value, &write.source, true)
                        .value
                })
                .ok_or(())?;
            pattern_target::as_many_bits(&write.source, &source, "the value")
                .or_else(|message| report(evaluator, value.text_range(), message))?
        } else {
            self.value_of(evaluator, value, None)?
        };
        self.store_elements(evaluator, &write, &new)
    }

    /// Writes each element of `value` to the pattern member at its position.
    fn store_elements(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        write: &pattern_target::PatternWrite,
        value: &Value,
    ) -> Ran {
        let source = &write.source;
        let count = write.members.len();
        let Some(elements) = pattern_target::pattern_elements(source, value, count) else {
            return report(
                evaluator,
                write.at,
                format!(
                    "the assignment pattern names {count} target{}, and the value of type \
                     `{source}` assigned to it holds another number of elements",
                    if count == 1 { "" } else { "s" },
                ),
            );
        };
        for (member, element) in write.members.iter().zip(elements) {
            match member {
                pattern_target::Member::Pattern(inner) => {
                    let element = if inner.explicit {
                        pattern_target::element_for(&inner.source, &element)
                            .or_else(|message| report(evaluator, inner.at, message))?
                    } else {
                        element
                    };
                    self.store_elements(evaluator, inner, &element)?;
                }
                pattern_target::Member::Variable(path) => {
                    let (name, steps) = self.variable_of(evaluator, path)?;
                    let (ty, mut target) = self.read(evaluator, |inner| {
                        self.selection_path(inner, &name, &steps, true)
                    })?;
                    // The value is already known. Resolve any deferred `$`
                    // index error before skipping an out-of-range member.
                    self.read(evaluator, |inner| {
                        self.refit(inner, &name, &steps, &mut target)
                    })?;
                    let range = path.syntax().text_range();
                    let element = pattern_target::element_for(&ty, &element)
                        .or_else(|message| report(evaluator, range, message))?;
                    if target.reaches() {
                        self.store(evaluator, &name, &target, element, range)?;
                    }
                }
            }
        }
        Ok(Flow::Next)
    }

    /// Whether the frame's name `name` is a variable the function assigns:
    /// an argument, a local, the function's own name or a loop variable.
    fn writable(&self, name: &str) -> bool {
        matches!(
            self.bindings.borrow().get(identifier_key(name)),
            Some(Local::Variable(..) | Local::FunctionResult(..))
        )
    }

    /// The variable of the frame a path names, and the selects and member
    /// names after the variable's own name, in source order. Only a
    /// variable of the function, its name or a member or an element of one
    /// can be written; a hierarchical name is not read, and a constant of
    /// the scope is not the function's to assign.
    fn variable_of(
        &self,
        evaluator: &mut Evaluator<'_>,
        path: &ast::PathExpr,
    ) -> Result<(String, Vec<SyntaxNode>), ()> {
        let at = path.syntax().text_range();
        let segments: Vec<String> = path.segments().collect();
        let name = match segments.as_slice() {
            [name] => name,
            // A member of a local, as `s.x`, or of an element of one, as
            // `a[0].x`, is assigned through the local.
            [base, _, ..] if self.writable(base) => base,
            _ => {
                return report(
                    evaluator,
                    at,
                    "a constant function shall not assign a hierarchical name",
                );
            }
        };
        if !self.writable(name) {
            return report(evaluator, at, invalid_target(name));
        }
        // The selects and member names after the variable's own name.
        let steps = value_selections(path.syntax(), 1)
            .collect::<Result<_, _>>()
            .map_err(|(range, message)| evaluator.diags.error(range, message))?;
        Ok((name.clone(), steps))
    }

    fn assign(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        assignment: &ast::BlockingAssign,
        range: TextRange,
    ) -> Ran {
        let Some(lvalue) = assignment.lvalue() else {
            return report(evaluator, range, "the assignment has no left-hand side");
        };
        let Some(value) = assignment.value() else {
            return report(evaluator, range, "the assignment has no value");
        };
        if assignment.control().is_some() {
            return report(
                evaluator,
                range,
                "a timing control on an assignment in a constant function",
            );
        }
        evaluator.refuse_call_result(&lvalue)?;
        let operator = assignment
            .syntax()
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .find_map(|token| token.kind().compound_assignment_operator());
        // A concatenation gives the value out among its operands (IEEE
        // 1364-2005 §9.2; IEEE 1800-2017 §10.4.1, §11.4.12).
        if let Some(concat) = lvalue.expr().and_then(ast::Concat::cast) {
            let update = match operator {
                Some(operator) => concat_target::Update::Operator(operator, &value),
                None => concat_target::Update::Plain(&value),
            };
            return self.assign_concat(evaluator, &concat, update);
        }
        if operator.is_none() {
            if let Some(pattern) = PatternTarget::of_lvalue(lvalue.syntax()) {
                return self.assign_to_pattern(evaluator, &pattern, &value);
            }
        }
        let (name, steps) = self.target(evaluator, &lvalue)?;
        let (ty, mut path) = self.read(evaluator, |inner| {
            self.selection_path(inner, &name, &steps, operator.is_none())
        })?;
        let new = if let Some(operator) = operator {
            // The left-hand side is read before a pop that is the whole
            // right-hand side removes its element (§7.10.2), as the two
            // references read it: `q[1] += q.pop_back()` adds the element
            // the pop removes to the one it leaves at the index.
            let reaches = path.reaches();
            let current = if reaches {
                self.selected_value(evaluator, &name, &path, range)?
            } else if let Some(default) = Value::initial(&ty) {
                // An invalid array index reads the element type's default.
                default
            } else {
                return report(
                    evaluator,
                    lvalue.syntax().text_range(),
                    "the left-hand side of the assignment is not a value",
                );
            };
            let popped = match whole_expression::<ast::Call>(&value) {
                Some(call) => self.pop_call(evaluator, &call)?,
                None => None,
            };
            let left = Operand::Value(&ty, Some(&current), lvalue.syntax().text_range());
            if let Some((popped, popped_type)) = popped {
                let right = Operand::Value(&popped_type, Some(&popped), value.text_range());
                self.read(evaluator, |inner| {
                    inner.assignment_operator(operator, left, right, &ty, true)
                })?
                .ok_or(())?
            } else {
                let rhs = SyntaxElement::Node(value);
                self.read(evaluator, |inner| {
                    inner.assignment_operator(operator, left, Operand::Expression(&rhs), &ty, true)
                })?
                .ok_or(())?
            }
        } else {
            self.value_of(evaluator, &value, Some(&ty))?
        };
        // A pop anywhere on the right can change which element receives
        // the result, even when the operator read the old element above.
        self.read(evaluator, |inner| {
            self.refit(inner, &name, &steps, &mut path)
        })?;
        // Evaluate the right-hand side even when no element takes the result.
        if path.reaches() {
            self.store(evaluator, &name, &path, new, lvalue.syntax().text_range())
        } else {
            Ok(Flow::Next)
        }
    }

    /// A statement that calls a method of a string that writes the string
    /// it is called on: `putc`, `itoa`, `hextoa`, `octtoa`, `bintoa` or
    /// `realtoa` (IEEE 1800-2017 §6.16.2, §6.16.11 to §6.16.15). The string
    /// is the variable the call names, or an element of one of its arrays
    /// or a member of one of its structs, and it takes the text the method
    /// writes. The arguments are read as those of any method are. A
    /// receiver that is no variable of the function is reported as the
    /// left-hand side of an assignment is, and an index that names no
    /// element gives nothing a value, after the arguments are read.
    /// `Ok(None)` when the call is not one.
    fn string_method(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        call: &ast::Call,
    ) -> Result<Option<Flow>, ()> {
        let Some(callee) = call.callee() else {
            return Ok(None);
        };
        let Some(method) = dotted_method_name(&callee) else {
            return Ok(None);
        };
        let Some(writing) = writing_method(&method) else {
            return Ok(None);
        };
        // What stands before the method's own name names the string.
        let (name, mut steps) = self.variable_of(evaluator, &callee)?;
        steps.pop();
        let (ty, path) = self.read(evaluator, |inner| {
            self.selection_path(inner, &name, &steps, false)
        })?;
        if ty != DataType::String {
            return report(
                evaluator,
                method.text_range(),
                no_such_method(method.text(), &ty),
            );
        }
        let at = callee.syntax().text_range();
        let args = self
            .read(evaluator, |inner| {
                inner.method_arguments(
                    Method::String(writing),
                    &DataType::String,
                    &MethodCall::from(call),
                    true,
                )
            })
            .map_err(|_| ())?;
        if !path.reaches() {
            return Ok(Some(Flow::Next));
        }
        let current = self.selected_value(evaluator, &name, &path, at)?;
        let Value::Str(bytes) = &current else {
            return Err(());
        };
        let written = Value::Str(string_written(writing, bytes, &args));
        self.store(evaluator, &name, &path, written, at)
            .map(|_| Some(Flow::Next))
    }

    /// A call a statement of a constant function makes and does without the
    /// value of (IEEE 1800-2017 §13.4, A.6.10), written `f(x);` or
    /// `void'(f(x));`. A method that updates the frame is tried first, then
    /// a function the scope knows, then a method that gives a value, and a
    /// method of a local array that is none of these is reported where it
    /// stands. `Ok(None)` when the call is no such call: the statement reports
    /// it in its own words.
    fn discarded_call(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        call: &ast::Call,
    ) -> Result<Option<Flow>, ()> {
        // A method of a string that writes it is called as a statement
        // (IEEE 1800-2017 §6.16.2, §6.16.11 to §6.16.15).
        if let Some(flow) = self.method_statement(evaluator, call)? {
            return Ok(Some(flow));
        }
        // A call of a function the scope knows is a statement too: the
        // function runs and its value is done without (IEEE 1800-2017
        // §13.4, A.6.10).
        let callee = call.callee();
        if self.call_statement(
            evaluator,
            call.syntax(),
            callee.clone(),
            call.args().as_ref(),
        )? {
            return Ok(Some(Flow::Next));
        }
        // A constant system function is called as a statement too, and its
        // value is done without (§13.4.1, A.8.2).
        if is_constant_system_call(call) {
            self.value_of(evaluator, call.syntax(), None)?;
            return Ok(Some(Flow::Next));
        }
        let Some(callee) = callee else {
            return Ok(None);
        };
        // The value of a method is done without in the same way.
        if let Some(flow) = self.value_method_statement(evaluator, &callee, Some(call))? {
            return Ok(Some(flow));
        }
        if self.array_method(evaluator, &callee)? {
            return Err(());
        }
        Ok(None)
    }

    /// A call of a function the scope knows, written as a statement (IEEE
    /// 1800-2017 §13.4, A.6.10): `f(x);`, `void'(f(x));` or `f;`. The
    /// function runs as a call read for a value runs, and the value it
    /// gives is done without; a function declared `void` is called this way
    /// alone. `Ok(false)` when the callee names no function of the scope:
    /// a task, a system call and a method keep their own diagnostics.
    fn call_statement(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        at: &SyntaxNode,
        callee: Option<ast::PathExpr>,
        args: Option<&ast::ArgList>,
    ) -> Result<bool, ()> {
        if !at.language().is_systemverilog() {
            return Ok(false);
        }
        let Some(function) = self.called_function(evaluator, callee) else {
            return Ok(false);
        };
        // A callee that reports an error where it runs ends where it stands,
        // and its own caller gives no value: both end this function too.
        let errors = evaluator.diags.error_count();
        let evaluated = self.read(evaluator, |inner| inner.call_at(at, &function, args, true));
        if evaluated.ty == DataType::Error || evaluator.diags.error_count() != errors {
            return Err(());
        }
        Ok(true)
    }

    /// [`Self::call_statement`] where no value is read: the call is checked
    /// with each argument in the type of its port, as a call read for a
    /// value is. `Ok(false)` when the callee names no function.
    fn check_call_statement(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        mode: FrameMode,
        at: &SyntaxNode,
        callee: Option<ast::PathExpr>,
        args: Option<&ast::ArgList>,
    ) -> Result<bool, ()> {
        let Some(function) = self.called_function(evaluator, callee) else {
            return Ok(false);
        };
        if !at.language().is_systemverilog() {
            let name = function.name().unwrap_or_default();
            return report(
                evaluator,
                at.text_range(),
                format!("a call of `{name}` in a constant function"),
            );
        }
        let evaluated = self.read_for_check(evaluator, mode, |inner| {
            inner.call_at(at, &function, args, false)
        });
        if evaluated.ty == DataType::Error {
            return Err(());
        }
        Ok(true)
    }

    /// The function the callee of a statement names, `None` for a system
    /// call, a task, a method or a name the scope does not know.
    fn called_function(
        &self,
        evaluator: &mut Evaluator<'_>,
        callee: Option<ast::PathExpr>,
    ) -> Option<ast::FunctionDecl> {
        let callee = callee?;
        if callee.is_system() {
            return None;
        }
        let segments: Vec<String> = callee.segments().collect();
        let names: Vec<&str> = segments.iter().map(String::as_str).collect();
        self.read(evaluator, |inner| inner.scope.function(&names))
    }

    /// Methods that update the frame when the result of the call is discarded.
    fn method_statement(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        call: &ast::Call,
    ) -> Result<Option<Flow>, ()> {
        if let Some(flow) = self.string_method(evaluator, call)? {
            return Ok(Some(flow));
        }
        if let Some(flow) = self.array_write(evaluator, call)? {
            return Ok(Some(flow));
        }
        self.iterator_statement(evaluator, call)
    }

    /// Reports a deferred or invalid method in a statement on a local
    /// array. Supported methods fall through to the ordinary call handling.
    fn array_method(
        &self,
        evaluator: &mut Evaluator<'_>,
        callee: &ast::PathExpr,
    ) -> Result<bool, ()> {
        let Some(method) = dotted_method_name(callee) else {
            return Ok(false);
        };
        let segments: Vec<String> = callee.segments().collect();
        let [base, _, ..] = segments.as_slice() else {
            return Ok(false);
        };
        if !self.writable(base) {
            return Ok(false);
        }
        let steps = value_selections(callee.syntax(), 1)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|(range, message)| evaluator.diags.error(range, message))?;
        let (ty, _) = self.read(evaluator, |inner| {
            self.selection_path(inner, base, &steps[..steps.len() - 1], false)
        })?;
        let text = identifier_key(method.first_token_text().unwrap_or_default());
        if ty.array().is_none() {
            return Ok(false);
        }
        // A method that writes the array is read before this, with its
        // parentheses and without them (`array_write`, `bare_array_write`).
        if ArrayMethod::iterates_name(text) {
            evaluator.diags.error(
                method.text_range(),
                format!(
                    "`{text}` is a method of {}: call it with parentheses and its required \
                     arguments",
                    array_receiver(&ty)
                ),
            );
            return Ok(true);
        }
        if method_of(&ty, text).is_some() {
            return Ok(false);
        }
        if let Some(construct) = deferred_array_method(&ty, text) {
            evaluator.diags.unsupported(method.text_range(), construct);
        } else {
            evaluator
                .diags
                .error(method.text_range(), no_such_method(text, &ty));
        }
        Ok(true)
    }

    /// A statement that calls a method that writes a dynamic array or a
    /// queue of the function (IEEE 1800-2017 §7.5, §7.10.2, §7.10.3):
    /// `q.push_back(v)`, `q.push_front(v)`, `q.insert(i, v)`,
    /// `q.delete()`, `q.delete(i)`, `d.delete()`, and a pop whose element
    /// is done without. The array is a local, an argument, a member of a
    /// struct or an element of an array of the function, and it takes the
    /// elements the method makes it hold. The arguments are read as those
    /// of any method are, before the array is written. `Ok(None)` when the
    /// call is not one.
    fn array_write(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        call: &ast::Call,
    ) -> Result<Option<Flow>, ()> {
        let Some(callee) = call.callee() else {
            return Ok(None);
        };
        let Some(writing) = self.read(evaluator, |inner| {
            self.array_call(inner, &callee, Some(call))
        })?
        else {
            return Ok(None);
        };
        self.write_array(evaluator, &writing, call.syntax().text_range())?;
        Ok(Some(Flow::Next))
    }

    /// [`Self::array_write`] for a method written without its parentheses,
    /// which takes no argument (IEEE 1800-2017 Annex A.8.2): `q.delete;`,
    /// `d.delete;` and `a.delete;` remove every element (§7.5.3, §7.9.2,
    /// §7.10.2), and `q.pop_front;` and `q.pop_back;` the element they give,
    /// which is done without. `Ok(None)` when the path names no such method.
    fn bare_array_write(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        callee: &ast::PathExpr,
    ) -> Result<Option<Flow>, ()> {
        let Some(writing) = self.read(evaluator, |inner| self.array_call(inner, callee, None))?
        else {
            return Ok(None);
        };
        self.write_array(evaluator, &writing, callee.syntax().text_range())?;
        Ok(Some(Flow::Next))
    }

    /// A method that gives a value, written as a statement of a constant
    /// function (IEEE 1800-2017 Annex A.8.2, §13.4, §13.4.1): `a.sum();`, or
    /// without its parentheses, where `call` is `None`, `s.len;`, `e.next;`,
    /// `q.size;`, `a.num;` and `P.len;`, as a statement
    /// of its own or under `void'`. The method is read as the expression it
    /// stands in is, on a variable of the function, an argument, a member or
    /// an element of one, or a constant of the scope, and the value it gives
    /// is done without, as the value of a function called as a statement is.
    /// A method that writes an array is read before this, by
    /// [`Self::array_write`] or [`Self::bare_array_write`]. `Ok(None)` when
    /// the path names no method of what precedes its last name.
    fn value_method_statement(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        callee: &ast::PathExpr,
        call: Option<&ast::Call>,
    ) -> Result<Option<Flow>, ()> {
        if !callee.syntax().language().is_systemverilog() {
            return Ok(None);
        }
        let Some(name) = dotted_method_name(callee) else {
            return Ok(None);
        };
        let text = identifier_key(name.first_token_text().unwrap_or_default());
        // A method of an enum can be called on a variable declared around
        // the function: `first`, `last` and `num` read its type alone, and
        // the others are refused for its value, as in an expression.
        let named = self.method_receiver_named(callee);
        if !named && EnumMethod::from_name(text).is_none() {
            return Ok(None);
        }
        // The type of what precedes the name tells a method from a member of
        // a struct of the same name, and is read without a value.
        let receiver = self.read(evaluator, |inner| {
            inner.path_before(callee, false, Some(&name))
        });
        if receiver.ty == DataType::Error {
            return Err(());
        }
        if receiver.is_type
            || method_of(&receiver.ty, text).is_none()
            || (!named && !matches!(receiver.ty, DataType::Enum(_)))
        {
            return Ok(None);
        }
        let whole = call.map_or_else(|| callee.syntax(), |call| call.syntax());
        let read = self.read(evaluator, |inner| inner.evaluate_whole(whole));
        if read.ty == DataType::Error {
            return Err(());
        }
        Ok(Some(Flow::Next))
    }

    /// An enum literal may share the method's name. Use the receiver's
    /// binding, before the dot, when validating a bare statement.
    fn check_bare_method_receiver(
        &self,
        evaluator: &mut Evaluator<'_>,
        callee: &ast::PathExpr,
    ) -> Result<(), ()> {
        let Some(method) = dotted_method_name(callee) else {
            return Ok(());
        };
        if callee.selects().next().is_some() {
            return Ok(());
        }
        let is_type = self.read_declarations(evaluator, |inner| {
            let names = inner.path_binding_names(callee.syntax(), Some(&method));
            matches!(inner.scope.lookup_type(&names), Some(Binding::Type(_)))
        });
        if is_type {
            let receiver = callee
                .syntax()
                .child_nodes(SyntaxKind::PATH_NAME)
                .take_while(|part| part != &method)
                .last();
            if let Some(receiver) = receiver {
                return report(
                    evaluator,
                    receiver.text_range(),
                    "a method receiver must be a value",
                );
            }
        }
        Ok(())
    }

    /// A path that is a statement of its own and names a value: `s;`, `x;`,
    /// `P;` or `A;` is a call of a task or a function by its name alone (IEEE
    /// 1800-2017 Annex A.6.10, A.8.2) of a name that is none, an error at
    /// the name in a statement that runs and in one that does not, as
    /// Verilator 5.054 refuses it at compile time. `false` when the path is
    /// not such a name: the statement is reported in its own words.
    fn name_alone(&self, evaluator: &mut Evaluator<'_>, callee: &ast::PathExpr) -> bool {
        let Some((name, what)) = self.value_alone(callee) else {
            return false;
        };
        evaluator.diags.error(
            callee.syntax().text_range(),
            format!("`{name}` is {what}, not a task or a function, and no statement can call it"),
        );
        true
    }

    /// What a path without a dot names, when its one name is a value: `"a
    /// variable of the function"` for a local, an argument or the function's
    /// own name, `"a `const` variable of the function"` for one declared
    /// `const`, `"a constant of the function"` for a parameter or a name of
    /// an enum its body declares, and `"a constant of the scope"` for one
    /// declared around it. `None` for a function, a type, a name that is
    /// neither, and a path with a dot, whose last name is a method or a
    /// member (§6.16, §6.19.5, §7.5, §7.8).
    fn value_alone(&self, callee: &ast::PathExpr) -> Option<(String, &'static str)> {
        let segments: Vec<String> = callee.segments().collect();
        let [name] = &segments[..] else {
            return None;
        };
        let name = name.clone();
        if let Some(local) = self.bindings.borrow().get(identifier_key(&name)) {
            return match local {
                Local::Variable(..) | Local::FunctionResult(..) => {
                    Some((name, "a variable of the function"))
                }
                Local::ReadOnly(_) => Some((name, "a `const` variable of the function")),
                Local::ConstantOrType(Binding::Value { .. }) => {
                    Some((name, "a constant of the function"))
                }
                _ => None,
            };
        }
        let scope = self.declaring_scope.resolver();
        (scope.constant_name(&name) == ConstantName::ConstantOrType
            && matches!(
                scope.lookup_type(&[name.as_str()]),
                Some(Binding::Value { .. })
            ))
        .then_some((name, "a constant of the scope"))
    }

    /// `q.pop_front()` or `q.pop_back()`, the whole of an expression the
    /// function reads a value or a condition from: the element the method
    /// removes, in its type, and the queue without it (IEEE 1800-2017
    /// §7.10.2). `Ok(None)` when the call is not one.
    fn pop_call(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        call: &ast::Call,
    ) -> Result<Option<(Value, DataType)>, ()> {
        let Some(callee) = call.callee() else {
            return Ok(None);
        };
        let Some(writing) = self.read(evaluator, |inner| {
            self.array_call(inner, &callee, Some(call))
        })?
        else {
            return Ok(None);
        };
        // The other methods are called as statements (`array_write`).
        if !writing.method.pops() {
            let range = call
                .callee()
                .and_then(|callee| dotted_method_name(&callee))
                .map_or_else(|| call.syntax().text_range(), |name| name.text_range());
            return report(
                evaluator,
                range,
                gives_no_value(writing.method, &writing.ty),
            );
        }
        let range = call.syntax().text_range();
        let popped = self.write_array(evaluator, &writing, range)?;
        let element = writing
            .ty
            .array()
            .map(|array| array.element_type())
            .ok_or(())?;
        Ok(Some((popped.ok_or(())?, element)))
    }

    /// `q.pop_front()` or `q.pop_back()` as an operand of a larger
    /// expression of the function, read where it is written, before the
    /// selects of its receiver and the operands after it are read: the
    /// queue loses the element and the call gives it, in its type (IEEE
    /// 1800-2017 §7.10.2). `callee` names the method and `call` is its call
    /// when it is written with parentheses; without them the path is a pop
    /// where it names a queue before the method, and a member of a struct
    /// of the same name otherwise. A method without parentheses is checked
    /// for the array it writes, and where no value is read (`want`)
    /// nothing is removed. `Ok(None)` when the path pops no queue a
    /// variable of the function holds. The iterator of an array method is
    /// one for the pop ([`Frame::through_iterator`]).
    fn pop_operand(
        &self,
        evaluator: &mut Evaluator<'_>,
        callee: &ast::PathExpr,
        call: Option<&ast::Call>,
        want: bool,
    ) -> Result<Option<Evaluated>, ()> {
        self.through_iterator(evaluator, callee, |evaluator| {
            self.pop_of_variable(evaluator, callee, call, want)
        })
    }

    /// Reads `write` with the iterator of an array method that `path`
    /// starts with held as a variable of the frame, so that a pop or a key
    /// iterator writes it as it writes any other (IEEE 1800-2017 §7.12). The
    /// iterator holds a copy of its element, and the copy takes what the
    /// method made of it: the array keeps the element. The variable hides
    /// one of the function of the same name, as the iterator does in its
    /// clause, and only while `write` is read. A path that starts with
    /// another name is read as it is.
    fn through_iterator<T>(
        &self,
        evaluator: &mut Evaluator<'_>,
        path: &ast::PathExpr,
        write: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T {
        let scope = evaluator.scope;
        let Some((key, element)) = path
            .name()
            .and_then(|name| Some((identifier_key(name), scope.iterator_element(name)?)))
        else {
            return write(evaluator);
        };
        // A select of the path may write the iterator too, as the pop in
        // `a.first(item[item.pop_front()])` does. The frame holds the copy
        // already then, and each write leaves the iterator what it made.
        let held = element.lend();
        let hidden = if held {
            None
        } else {
            let variable = Local::Variable(element.binding(), None);
            self.bindings.borrow_mut().insert(key.to_owned(), variable)
        };
        let result = write(evaluator);
        let mut bindings = self.bindings.borrow_mut();
        if let Some(variable) = bindings.get(key) {
            element.set(variable.binding().clone());
        }
        if !held {
            match hidden {
                Some(local) => bindings.insert(key.to_owned(), local),
                None => bindings.remove(key),
            };
            element.give_back();
        }
        result
    }

    /// [`Frame::pop_operand`] of a path that starts with a variable of the
    /// frame.
    fn pop_of_variable(
        &self,
        evaluator: &mut Evaluator<'_>,
        callee: &ast::PathExpr,
        call: Option<&ast::Call>,
        want: bool,
    ) -> Result<Option<Evaluated>, ()> {
        if call.is_none() {
            // Where a value is read, a pop of a `const` queue is read and
            // nothing is written, as the call with parentheses is: the
            // check of the body has refused the one a statement runs.
            let read_only = want
                && callee.name().is_some_and(|base| {
                    matches!(
                        self.bindings.borrow().get(identifier_key(base)),
                        Some(Local::ReadOnly(_))
                    )
                });
            let written = if read_only {
                self.bare_written(evaluator, callee)?
            } else {
                self.bare_write_target(evaluator, callee)?
            };
            if !(want && written.is_some_and(ArrayMethod::pops)) {
                return Ok(None);
            }
        }
        if let Some(read) = self.read_only_pop(evaluator, callee, call) {
            return Ok(Some(read));
        }
        let Some(writing) = self.array_call(evaluator, callee, call)? else {
            return Ok(None);
        };
        if !writing.method.pops() {
            return Ok(None);
        }
        let range = call.map_or_else(
            || callee.syntax().text_range(),
            |call| call.syntax().text_range(),
        );
        let popped = self.write_array(evaluator, &writing, range)?;
        let element = writing
            .ty
            .array()
            .map(|array| array.element_type())
            .ok_or(())?;
        Ok(Some(Evaluated::new(element, popped)))
    }

    /// `first`, `last`, `next` or `prev` of an associative array in a
    /// constant function (IEEE 1800-2017 §7.8): the key the method finds is
    /// written into the variable that is its argument, a variable of the
    /// function, or a member or an element of one, and the call gives
    /// whether one was found. Resolve the argument's selections once,
    /// then use the target to read the key for `next` or `prev` and to
    /// write the key the method finds.
    fn iterator_operand(
        &self,
        evaluator: &mut Evaluator<'_>,
        found: &KeyCall<'_>,
        want: bool,
    ) -> Evaluated {
        self.iterator_in_frame(evaluator, found, want)
            .unwrap_or_else(|()| Evaluator::poison())
    }

    fn iterator_in_frame(
        &self,
        evaluator: &mut Evaluator<'_>,
        found: &KeyCall<'_>,
        want: bool,
    ) -> Result<Evaluated, ()> {
        let KeyCall {
            method,
            call,
            receiver,
            ..
        } = *found;
        // The wildcard index type is refused where the method is read
        // (`Evaluator::method_call`, §7.8.1): an index type is declared.
        let Some(ArrayDimension::Associative(index)) =
            receiver.ty.array().and_then(|array| array.dims.first())
        else {
            return Err(());
        };
        let index = (**index).clone();
        let path = evaluator.iterator_target(method, call)?;
        self.through_iterator(evaluator, &path, |evaluator| {
            self.key_into_variable(evaluator, found, &path, &index, want)
        })
    }

    /// [`Frame::iterator_in_frame`] of the argument `path`, which starts
    /// with a variable of the frame, for an array whose index type is
    /// `index`.
    fn key_into_variable(
        &self,
        evaluator: &mut Evaluator<'_>,
        found: &KeyCall<'_>,
        path: &ast::PathExpr,
        index: &DataType,
        want: bool,
    ) -> Result<Evaluated, ()> {
        let KeyCall {
            method,
            name,
            receiver,
            receiver_path,
            ..
        } = *found;
        let at = path.syntax().text_range();
        let (variable, steps) = self.variable_of(evaluator, path)?;
        if !want {
            let declared = evaluator.in_constant_scope().type_of_write_target(path);
            if !evaluator.check_iterator_assignment(method, path, &declared, index) {
                return Err(());
            }
            return Ok(Evaluated::new(DataType::int(), None));
        }
        // Declaration-time scopes expose only the types of runtime locals.
        // An iterator may write a local only while the function is running.
        if !evaluator
            .scope
            .lookup(&[&variable])
            .is_some_and(|binding| binding.value().is_some())
        {
            evaluator
                .diags
                .runtime_value_error(at, variable_read(&variable));
            return Err(());
        }
        let (ty, mut target) = self.selection_path(evaluator, &variable, &steps, false)?;
        self.refit(evaluator, &variable, &steps, &mut target)?;
        if !evaluator.check_iterator_assignment(method, path, &ty, index) {
            return Err(());
        }
        let from = if matches!(method, ArrayMethod::Next | ArrayMethod::Prev) {
            Some(
                self.selected_value(evaluator, &variable, &target, at)?
                    .convert_to(index),
            )
        } else {
            None
        };
        // The argument's selectors may have created an entry in the
        // receiver. Read its current value through the saved selections.
        let current = receiver_path.map(|path| path.read(evaluator));
        let receiver = current.as_ref().unwrap_or(receiver);
        let Some(Value::Assoc(entries, _)) = receiver.value.as_ref() else {
            return Err(());
        };
        let keys = sorted_keys(entries);
        let found = iterated_key(method, &keys, from.as_ref());
        // An argument whose selects reach no element takes no key, as an
        // assignment to it gives none a value.
        if let Some(key) = found.clone().filter(|_| target.reaches()) {
            self.store(
                evaluator,
                &variable,
                &target,
                key.convert_to(&ty),
                name.text_range(),
            )?;
        }
        // An argument of an integral type smaller than the index type takes
        // the key truncated to fit it, and the method gives -1 in place of
        // 1 (IEEE 1800-2017 §7.9.8). The two types decide, whether or not
        // the key found fits the argument.
        let status = match found {
            Some(_) if narrower_than_index(&ty, index) => -1,
            Some(_) => 1,
            None => 0,
        };
        Ok(Evaluated::new(
            DataType::int(),
            Some(Value::int(status, 32, Sign::Signed)),
        ))
    }

    /// A statement that calls `first`, `last`, `next` or `prev` of an
    /// associative array of the function (IEEE 1800-2017 §7.8),
    /// `a.first(s);` or `void'(a.next(s));`: the call is read as an operand
    /// of an expression is, and the bit it gives is done without.
    /// `Ok(None)` when the call is not one.
    fn iterator_statement(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        call: &ast::Call,
    ) -> Result<Option<Flow>, ()> {
        let Some(callee) = call.callee() else {
            return Ok(None);
        };
        let Some(method) = dotted_method_name(&callee) else {
            return Ok(None);
        };
        if !ArrayMethod::iterates_name(identifier_key(
            method.first_token_text().unwrap_or_default(),
        )) {
            return Ok(None);
        }
        self.read(evaluator, |inner| inner.evaluate(call.syntax(), None))
            .ok_or(())?;
        Ok(Some(Flow::Next))
    }

    /// `q.pop_front()` or `q.pop_back()` of a `const` queue of the function,
    /// read where an operand is evaluated without being run, as the argument
    /// of `$bits` is for a string: the element the call names, the queue
    /// untouched. A `const` variable is never written, and a pop a body
    /// runs is rejected where the body is checked. `None` when the call is
    /// no such pop.
    fn read_only_pop(
        &self,
        evaluator: &mut Evaluator<'_>,
        callee: &ast::PathExpr,
        call: Option<&ast::Call>,
    ) -> Option<Evaluated> {
        let method = dotted_method_name(callee)?;
        let base = callee.name()?;
        if !matches!(
            self.bindings.borrow().get(identifier_key(base)),
            Some(Local::ReadOnly(_))
        ) {
            return None;
        }
        let receiver = evaluator.path_before(callee, true, Some(&method));
        if receiver.ty == DataType::Error {
            return Some(receiver);
        }
        let text = method.first_token_text()?;
        let Some(Method::Array(pop)) = method_of(&receiver.ty, identifier_key(text)) else {
            return Some(evaluator.error(method.text_range(), no_such_method(text, &receiver.ty)));
        };
        let arguments = match call {
            Some(call) => evaluator.method_arguments(
                Method::Array(pop),
                &receiver.ty,
                &MethodCall::from(call),
                true,
            ),
            None => evaluator.no_arguments(Method::Array(pop), &receiver.ty, &method),
        };
        if let Err(error) = arguments {
            return Some(error);
        }
        let element = receiver.ty.array()?.element_type();
        let held = match receiver.value {
            Some(Value::Array(elements)) => {
                let mut elements = elements.into_iter();
                let popped = if pop == ArrayMethod::PopFront {
                    elements.next()
                } else {
                    elements.next_back()
                };
                popped.or_else(|| Value::initial(&element))
            }
            _ => None,
        };
        Some(Evaluated::new(element, held))
    }

    /// The method that writes an array a path names without parentheses
    /// (IEEE 1800-2017 Annex A.8.2), as `q.pop_front` and `q.delete` do:
    /// the type of what precedes the name tells it from a member of a
    /// struct of the same name, and is read without a value. `Ok(None)`
    /// when the path names no such method, and `Err` after what precedes
    /// the name reported an error.
    fn bare_written(
        &self,
        evaluator: &mut Evaluator<'_>,
        callee: &ast::PathExpr,
    ) -> Result<Option<ArrayMethod>, ()> {
        let Some(method) = bare_write_name(callee) else {
            return Ok(None);
        };
        let receiver = evaluator.path_before(callee, false, Some(&method));
        if receiver.ty == DataType::Error {
            return Err(());
        }
        let text = identifier_key(method.first_token_text().unwrap_or_default());
        Ok(method_of(&receiver.ty, text).and_then(Method::array_write))
    }

    /// The method of [`Frame::bare_written`], checked for the array it
    /// writes: the method writes the array it is called on, so `Err`
    /// reports an array that is not the function's to write, at the path: a
    /// `const` variable (§6.20.6), and in a constant function a name that
    /// is no variable of it, as the names of the body tell of the call with
    /// parentheses (`validate.rs`); a function the initializer of a runtime
    /// variable calls writes the variables of its scope, and no net.
    /// `Ok(None)` when the path names no such method.
    fn bare_write_target(
        &self,
        evaluator: &mut Evaluator<'_>,
        callee: &ast::PathExpr,
    ) -> Result<Option<ArrayMethod>, ()> {
        let Some(written) = self.bare_written(evaluator, callee)? else {
            return Ok(None);
        };
        let Some(base) = callee.segments().next() else {
            return Ok(None);
        };
        if self.writable(&base) {
            return Ok(Some(written));
        }
        let at = callee.syntax().text_range();
        let read_only = matches!(
            self.bindings.borrow().get(identifier_key(&base)),
            Some(Local::ReadOnly(_))
        );
        if read_only {
            return report(
                evaluator,
                at,
                format!("cannot assign to const variable `{base}`"),
            );
        }
        if self.mode != FrameMode::CheckRuntime {
            return report(evaluator, at, invalid_target(&base));
        }
        if evaluator.check_writable(callee) {
            Ok(Some(written))
        } else {
            Err(())
        }
    }

    /// What a call of a method that writes an array names (IEEE 1800-2017
    /// §7.5, §7.10.2), as an [`ArrayCall`]: `callee` is the path that names
    /// the method and `call` its call, with its arguments, when the method
    /// is written with parentheses. Without them it takes no argument
    /// (Annex A.8.2), and a method with one that may not be left out is an
    /// error at its name. `Ok(None)` when the path names no such method. An
    /// element a select appends to a queue is not read as the array a
    /// method writes: what such a select gives the method is not settled by
    /// the standard, and Verilator 5.054 reads it another way.
    fn array_call(
        &self,
        evaluator: &mut Evaluator<'_>,
        callee: &ast::PathExpr,
        call: Option<&ast::Call>,
    ) -> Result<Option<ArrayCall>, ()> {
        let Some(name_of_method) = dotted_method_name(callee) else {
            return Ok(None);
        };
        let method = &name_of_method;
        let text = identifier_key(method.first_token_text().unwrap_or_default());
        if !ArrayMethod::writes_name(text) {
            return Ok(None);
        }
        let segments: Vec<String> = callee.segments().collect();
        let [base, _, ..] = segments.as_slice() else {
            return Ok(None);
        };
        if !self.writable(base) {
            return Ok(None);
        }
        let (name, mut steps) = self.variable_of(evaluator, callee)?;
        steps.pop();
        let (ty, path) = self.selection_path(evaluator, &name, &steps, false)?;
        let Some(Method::Array(method)) = method_of(&ty, text) else {
            return Ok(None);
        };
        if !method.writes() {
            return Ok(None);
        }
        if path
            .parts
            .iter()
            .take_while(|part| !part.missing())
            .any(|part| matches!(part, Part::Append(..)))
        {
            evaluator.diags.unsupported(
                callee.syntax().text_range(),
                "a method that writes an array through a select that appends an element to a \
                 queue in a constant function",
            );
            return Err(());
        }
        let args = match call {
            Some(call) => evaluator.method_arguments(
                Method::Array(method),
                &ty,
                &MethodCall::from(call),
                true,
            ),
            None => evaluator.no_arguments(Method::Array(method), &ty, &name_of_method),
        }
        .map_err(|_| ())?;
        // A supplied argument that gives no value was reported where it was
        // read; the method is not applied as if it had none.
        if args.iter().any(Option::is_none) {
            return Err(());
        }
        Ok(Some(ArrayCall {
            name,
            ty,
            path,
            method,
            args,
        }))
    }

    /// Gives the array a call of a method that writes one names the
    /// elements its method makes it hold (IEEE 1800-2017 §7.5, §7.10.2,
    /// §7.10.3), charging what it adds to the width of the constant as a
    /// write to a part of a variable is charged, and for a pop gives the
    /// element it removes: the default value of the element type when the
    /// queue holds none. A path that reaches no element writes nothing.
    /// `None` when the method gives no element.
    fn write_array(
        &self,
        evaluator: &mut Evaluator<'_>,
        writing: &ArrayCall,
        range: TextRange,
    ) -> Result<Option<Value>, ()> {
        let ArrayCall {
            name,
            ty,
            path,
            method,
            args,
        } = writing;
        let Some(array) = ty.array() else {
            return Err(());
        };
        self.check_counted(evaluator, name, path, range)?;
        let element = array.element_type();
        let pop_default = || {
            if method.pops() {
                Value::initial(&element)
            } else {
                None
            }
        };
        let mut bindings = self.bindings.borrow_mut();
        let Some(Local::Variable(binding, size) | Local::FunctionResult(binding, size)) =
            bindings.get_mut(identifier_key(name))
        else {
            return Err(());
        };
        let Binding::Value {
            ty: declared,
            value: slot,
        } = binding
        else {
            return Err(());
        };
        let Some(mut current) = slot.as_mut() else {
            if path.reaches() {
                return report(
                    evaluator,
                    range,
                    format!("the array `{name}` has no constant value to update"),
                );
            }
            return Ok(pop_default());
        };
        let size = size.get_or_insert_with(|| AggregateSize::of(declared, current));
        for part in &path.parts {
            let next = match (part, current) {
                (Part::Element(position), Value::Array(elements)) => elements.get_mut(*position),
                (Part::Last { .. }, Value::Array(elements)) => elements.last_mut(),
                (Part::Member(index, tag), value) => Some(
                    value
                        .member_mut(*index)
                        .map_err(|message| evaluator.diags.error(tag.unwrap_or(range), message))?,
                ),
                (Part::Key(Some(key), ty), Value::Assoc(entries, default)) => {
                    Some(match Value::entry_position(entries, key) {
                        Some(position) => &mut entries[position].1,
                        None => {
                            Self::insert_default_entry(entries, default.as_deref(), key, ty, size)
                                .map_err(|message| evaluator.diags.error(range, message))?
                        }
                    })
                }
                _ => None,
            };
            let Some(next) = next else {
                size.check()
                    .map_err(|message| evaluator.diags.error(range, message))?;
                return Ok(pop_default());
            };
            current = next;
        }
        let popped = match current {
            Value::Assoc(entries, _) => {
                let key = args.first().and_then(Option::as_ref);
                Self::delete_entries(entries, key, &element, size);
                None
            }
            Value::Array(elements) => {
                // A bounded queue keeps its first `bound + 1` elements (§7.10.3).
                let capacity = match array.dims.first() {
                    Some(ArrayDimension::Queue { bound: Some(bound) }) => {
                        Some(usize::try_from(bound.saturating_add(1)).unwrap_or(usize::MAX))
                    }
                    _ => None,
                };
                array_written(*method, elements, args, capacity, &element, size)
                    .map_err(|message| evaluator.diags.error(range, message))?
            }
            _ => return Err(()),
        };
        size.check()
            .map_err(|message| evaluator.diags.error(range, message))?;
        Ok(popped)
    }

    /// Release the keys and values of the selected entries (§7.8).
    fn delete_entries(
        entries: &mut Vec<(Value, Value)>,
        key: Option<&Value>,
        ty: &DataType,
        size: &mut AggregateSize,
    ) {
        if key.is_some_and(Value::is_unknown) {
            return;
        }
        entries.retain(|(stored, value)| {
            if key.is_none_or(|key| Value::key_names(key, stored)) {
                size.remove_entry(stored, value, ty);
                false
            } else {
                true
            }
        });
    }

    /// A write through a key creates and charges its default element once
    /// (§7.8): the value the `default` of an assignment pattern gave the
    /// array, where one did, as a read of the key takes it (§10.9), and the
    /// default value of the element type otherwise.
    /// Check the total width after the write: it can shrink the copied default.
    fn insert_default_entry<'a>(
        entries: &'a mut Vec<(Value, Value)>,
        default: Option<&Value>,
        key: &Value,
        ty: &DataType,
        size: &mut AggregateSize,
    ) -> Result<&'a mut Value, String> {
        // A new entry can only add to its enclosing array, even if the
        // operation about to run removes most of the entry's initial value.
        size.check()?;
        let initial = default
            .cloned()
            .or_else(|| Value::initial(ty))
            .ok_or_else(|| "the array element has no default constant value".to_owned())?;
        size.add_entry(key, &initial, ty);
        entries.push((key.clone(), initial));
        Ok(&mut entries.last_mut().expect("just added").1)
    }

    /// The length of a dynamic array or queue reached by these selects. In
    /// a new entry or appended element, every variable-size array starts empty.
    fn variable_array_len(
        &self,
        evaluator: &mut Evaluator<'_>,
        name: &str,
        parts: &[Part],
    ) -> Result<Option<usize>, ()> {
        let bindings = self.bindings.borrow();
        let Some(mut current) = bindings
            .get(identifier_key(name))
            .and_then(|local| local.binding().value())
        else {
            return Ok(None);
        };
        for part in parts {
            let next = match (part, current) {
                (Part::Element(position), Value::Array(elements)) => elements.get(*position),
                (Part::Last { .. }, Value::Array(elements)) => elements.last(),
                (Part::Key(key, _), Value::Assoc(entries, default)) => {
                    Value::entry_or_default(entries, default, key.as_ref())
                }
                (Part::Append(..) | Part::Missing(..), _) => None,
                // An index such as `$ - 1` needs the length before the
                // store can check the tag. Diagnose an inactive member here.
                (Part::Member(index, Some(at)), value) => Some(
                    value
                        .member(*index)
                        .map_err(|message| evaluator.diags.error(*at, message))?,
                ),
                (Part::Member(index, None), Value::Struct(members)) => members.get(*index),
                _ => return Ok(None),
            };
            // Below a select that reads its element's default, all queues
            // and dynamic arrays are empty, including those inside aggregates.
            let Some(next) = next else { return Ok(Some(0)) };
            current = next;
        }
        Ok(match current {
            Value::Array(elements) => Some(elements.len()),
            _ => None,
        })
    }

    /// Resolve each select and each member name using the type the
    /// ones before it give: an element of an unpacked array, a member of a
    /// struct, then the bits of the integral value they lead to. A member of
    /// a packed struct is a part select of its bits. The next index of a
    /// queue with room to grow selects a new element. Further selections
    /// apply to its default value.
    ///
    /// Where `plain` is set, the path is what an assignment without an
    /// operator writes. Its last select can be a slice of a queue (IEEE
    /// 1800-2017 §7.10.1). The right-hand side is read in the type of an
    /// unbounded queue of the same elements so its length is preserved.
    /// Nothing reads the elements the path reaches now, and a pop on the
    /// right-hand side can move the write to others. `refit` therefore
    /// reports an inactive member or an index computed from `$` that cannot
    /// be read, if it is still so at the write.
    ///
    /// Keep the lengths used by computed `$` indices so `refit` can
    /// update just those indices if a pop changes their queue.
    /// The caller supplies the scope of the write. A statement enters the
    /// frame with `read`, while a method inside an expression already sees
    /// its locals, including any iterator used in a selector.
    fn selection_path(
        &self,
        evaluator: &mut Evaluator<'_>,
        name: &str,
        steps: &[SyntaxNode],
        plain: bool,
    ) -> Result<(DataType, Target), ()> {
        let mut ty = self.declared(name).ok_or(())?;
        let mut path = Target::default();
        // A bit select leaves one bit, which no select writes again (IEEE
        // 1364-2005 §5.2.1, Annex A.8.4; IEEE 1800-2017 §11.5.1).
        let mut bit = false;
        for (position, step) in steps.iter().enumerate() {
            let member = step.kind() == SyntaxKind::PATH_NAME;
            if bit && !member {
                return report(evaluator, step.text_range(), REPEATED_BIT_SELECT);
            }
            bit = false;
            let packed = ty.is_integral() && !member;
            // What `$` counts from in an index of a queue (§7.10.1).
            let held = match ty.array().and_then(|array| array.dims.first()) {
                Some(ArrayDimension::Queue { .. }) => provisional(evaluator, plain, |evaluator| {
                    self.variable_array_len(evaluator, name, &path.parts)
                })?,
                _ => Ok(None),
            };
            let positions: Vec<SyntaxNode> = ast::exprs(step).collect();
            let counted = matches!(held, Err(_) | Ok(Some(_)))
                && counts_from_last(step)
                && part_select_operator(step).is_none();
            let written_slice = plain && position + 1 == steps.len() && path.bits.is_empty();
            let selected = match positions.as_slice() {
                [index] if counted => {
                    let index =
                        path.first_position(evaluator, &held, index, Place::Index, plain)?;
                    Selected::Element(index.position())
                }
                [low, high] if counted && written_slice => {
                    let low = path.first_position(evaluator, &held, low, Place::Low, plain)?;
                    let high = path.first_position(evaluator, &held, high, Place::High, plain)?;
                    Selected::Slice(low, high)
                }
                _ if member => evaluator.member_selection(&ty, step).map_err(|_| ())?,
                _ => evaluator
                    .selection(
                        &ty,
                        step,
                        true,
                        held.as_ref().map_or(None, |len| *len),
                        false,
                    )
                    .map_err(|_| ())?,
            };
            match selected {
                Selected::Bits(selection, selected_type) => {
                    bit = packed
                        && selected_type.bit_width() == Some(1)
                        && selected_type.packed_dims().is_empty();
                    path.bits.push(selection);
                    ty = selected_type;
                }
                Selected::Element(position) => {
                    let array = ty.array().expect("an array");
                    let element = array.element_type();
                    let len = match array.dims.first() {
                        Some(ArrayDimension::Dynamic | ArrayDimension::Queue { .. }) => {
                            provisional(evaluator, plain, |evaluator| {
                                self.variable_array_len(evaluator, name, &path.parts)
                            })?
                            .unwrap_or(None)
                        }
                        _ => None,
                    };
                    path.parts
                        .push(Part::element(position, len, array.dims.first(), &element));
                    ty = element;
                }
                Selected::Last => {
                    let element = ty.array().expect("a queue").element_type();
                    let empty = matches!(held, Ok(Some(0)));
                    path.parts.push(Part::Last {
                        ty: element.clone(),
                        empty,
                    });
                    ty = element;
                }
                Selected::Key(key) => {
                    let element = ty.array().expect("an array").element_type();
                    path.parts.push(Part::Key(key, element.clone()));
                    ty = element;
                }
                Selected::Member(index, member_type) => {
                    let tag = matches!(ty, DataType::Struct(ref record) if record.tagged)
                        .then(|| step.text_range());
                    path.parts.push(Part::Member(index, tag));
                    ty = member_type;
                }
                Selected::StringByte(index) => {
                    path.parts.push(Part::StringByte(index));
                    ty = DataType::Vector(VectorType::scalar(ElementType::Byte));
                }
                Selected::FixedSlice(_) => {
                    return report(
                        evaluator,
                        step.text_range(),
                        "a fixed unpacked array slice as an assignment target",
                    );
                }
                // A slice is a value of its own, not part of a variable
                // the function can write (§7.10.1), but as the last select
                // of what an assignment writes it gives the queue's elements
                // the right-hand side holds.
                Selected::Slice(low, high) => {
                    if !written_slice {
                        evaluator.diags.unsupported(
                            step.text_range(),
                            "a slice of a queue as what a method is called on, as a select of \
                             the left-hand side that another follows, or as what a compound \
                             assignment or an increment writes",
                        );
                        return Err(());
                    }
                    path.parts.push(Part::Slice(SliceTarget {
                        low,
                        high,
                        range: step.text_range(),
                    }));
                    // Keep all source elements until write_slice checks
                    // their count. Only the outer queue bound is removed.
                    if let DataType::Array(array) = &mut ty {
                        array.dims[0] = ArrayDimension::Queue { bound: None };
                    }
                }
            }
        }
        // A pop in an index may have shortened a queue counted from before
        // it, so report that before a caller reads or skips the element.
        if let Some(step) = steps.last() {
            self.check_counted(evaluator, name, &path, step.text_range())?;
        }
        Ok((ty, path))
    }

    /// Fit the destination to the arrays the variable holds at the write
    /// (IEEE 1800-2017 §7.10.1, §7.10.2). Keep every evaluated position but
    /// an index or a slice bound computed from a `$` that now names a
    /// different last index. Work from the outside in: changing the outer
    /// position can select a row of a different length.
    fn refit(
        &self,
        evaluator: &mut Evaluator<'_>,
        name: &str,
        steps: &[SyntaxNode],
        path: &mut Target,
    ) -> Result<(), ()> {
        self.fit(evaluator, name, steps, path, true)
    }

    /// Fit every position of the destination to the arrays the variable
    /// holds, as `refit` does. An index computed from `$` is read again
    /// only where `recount` is set, and otherwise keeps the position it has.
    fn fit(
        &self,
        evaluator: &mut Evaluator<'_>,
        name: &str,
        steps: &[SyntaxNode],
        path: &mut Target,
        recount: bool,
    ) -> Result<(), ()> {
        let mut ty = self.declared(name).ok_or(())?;
        let mut counts = path.counted.iter_mut().peekable();
        for (depth, step) in steps.iter().take(path.parts.len()).enumerate() {
            if let Part::Member(index, _) = path.parts[depth] {
                let DataType::Struct(record) = &ty else {
                    return Err(());
                };
                ty = record.members[index].ty.clone();
                continue;
            }
            let Some(array) = ty.array() else {
                break; // A string byte has no further unpacked selects.
            };
            let element = array.element_type();
            let dim = array.dims.first();
            if !matches!(
                dim,
                Some(ArrayDimension::Queue { .. } | ArrayDimension::Dynamic)
            ) {
                ty = element;
                continue;
            }

            let len = self.variable_array_len(evaluator, name, &path.parts[..depth])?;
            let part = &mut path.parts[depth];
            while let Some(count) = counts.next_if(|count| count.depth == depth) {
                if !recount {
                    count.len = len;
                    continue;
                }
                if count.len.is_some() && count.len == len {
                    // The first read stands, and so does what it reported.
                    if let Some(failure) = count.failure.take() {
                        evaluator.diags.extend(failure);
                        return Err(());
                    }
                    continue;
                }
                // A call can itself pop a queue or write an iterator
                // argument. Never run it a second time.
                if len.is_none() || self.runs_call(evaluator, &count.expr) {
                    evaluator
                        .diags
                        .unsupported(step.text_range(), COUNT_CHANGED);
                    return Err(());
                }
                let position = evaluator
                    .queue_position(&count.expr, len, count.place.in_slice())
                    .map_err(|_| ())?;
                match (&mut *part, count.place) {
                    (Part::Slice(slice), Place::Low) => slice.low = position,
                    (Part::Slice(slice), Place::High) => slice.high = position,
                    (part, _) => *part = Part::element(position.position(), len, dim, &element),
                }
                count.len = len;
            }
            match part {
                Part::Last { empty, .. } => *empty = len == Some(0),
                Part::Element(pos) | Part::Append(pos, _) | Part::Missing(Some(pos), _) => {
                    *part = Part::element(Some(*pos), len, dim, &element);
                }
                _ => {}
            }
            ty = element;
        }
        Ok(())
    }

    /// Whether `expr` holds a call, which reading it again would run again.
    /// The type before the name tells a pop without parentheses from a
    /// member of a struct named `pop_front` or `pop_back`.
    fn runs_call(&self, evaluator: &mut Evaluator<'_>, expr: &SyntaxNode) -> bool {
        contains_call_or(expr, |path| {
            // The read of `expr` reports what is wrong with the path.
            let reported = std::mem::take(evaluator.diags);
            let method = self.bare_written(evaluator, path);
            *evaluator.diags = reported;
            !matches!(method, Ok(None))
        })
    }

    /// Reports a path whose index counted from the last element of a queue
    /// with `$` as an operand, `q[$ - 1]`, where the queue's length has
    /// changed while reading the indices or the arguments of a method.
    fn check_counted(
        &self,
        evaluator: &mut Evaluator<'_>,
        name: &str,
        path: &Target,
        range: TextRange,
    ) -> Result<(), ()> {
        for count in path.counted.iter().filter(|count| count.len.is_some()) {
            if self.variable_array_len(evaluator, name, &path.parts[..count.depth])? != count.len {
                evaluator.diags.unsupported(range, COUNT_CHANGED);
                return Err(());
            }
        }
        Ok(())
    }

    fn selected_value(
        &self,
        evaluator: &mut Evaluator<'_>,
        name: &str,
        path: &Target,
        range: TextRange,
    ) -> Result<Value, ()> {
        let bindings = self.bindings.borrow();
        let Some(mut value) = bindings
            .get(identifier_key(name))
            .and_then(|local| local.binding().value())
        else {
            return report(
                evaluator,
                range,
                "the left-hand side of the assignment is not a value",
            );
        };
        let mut initial;
        for part in &path.parts {
            value = match (part, value) {
                (Part::Append(_, ty) | Part::Missing(_, ty), _) => {
                    initial = Value::initial(ty).ok_or_else(|| {
                        evaluator
                            .diags
                            .error(range, "the array element has no default constant value");
                    })?;
                    &initial
                }
                (Part::Element(position), Value::Array(elements)) => {
                    elements.get(*position).ok_or(())?
                }
                (Part::Last { ty, .. }, Value::Array(elements)) => match elements.last() {
                    Some(last) => last,
                    // A queue that holds no element has none for `$` to
                    // name, and a read takes the default value (IEEE 1800-2017
                    // §7.10.1).
                    None => {
                        initial = Value::initial(ty).ok_or_else(|| {
                            evaluator
                                .diags
                                .error(range, "the array element has no default constant value")
                        })?;
                        &initial
                    }
                },
                (Part::Member(index, tag), value) => value
                    .member(*index)
                    .map_err(|message| evaluator.diags.error(tag.unwrap_or(range), message))?,
                // A key no write has given an element reads the value the
                // `default` of an assignment pattern gave the array, and
                // without one the default value of the element type (IEEE
                // 1800-2017 §7.8, §10.9).
                (Part::Key(key, ty), Value::Assoc(entries, default)) => {
                    match Value::entry_or_default(entries, default, key.as_ref()) {
                        Some(value) => value,
                        None => {
                            initial = Value::initial(ty).ok_or_else(|| {
                                evaluator
                                    .diags
                                    .error(range, "the array element has no default constant value")
                            })?;
                            &initial
                        }
                    }
                }
                (Part::StringByte(index), Value::Str(bytes)) => {
                    let (bits, sign) = string_byte(bytes, *index);
                    return path.read_bits(evaluator, range, Value::Int(bits, sign));
                }
                _ => return Err(()),
            };
        }
        path.read_bits(evaluator, range, value.clone())
    }

    /// `++` or `--` as a statement: the left-hand side takes its value plus
    /// or minus one.
    fn inc_dec(&mut self, evaluator: &mut Evaluator<'_>, statement: &ast::IncDecStmt) -> Ran {
        let range = statement.syntax().text_range();
        let Some(lvalue) = statement.lvalue() else {
            return report(evaluator, range, "the increment has no left-hand side");
        };
        let kind = if statement.operator() == Some("++") {
            SyntaxKind::PLUS
        } else {
            SyntaxKind::DASH
        };
        self.increment(evaluator, &lvalue, kind, range)
    }

    /// `lvalue++` or `lvalue--`: the variable takes its value plus or minus
    /// one, in what the selects name.
    fn increment(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        lvalue: &ast::Lvalue,
        kind: SyntaxKind,
        range: TextRange,
    ) -> Ran {
        evaluator.refuse_call_result(lvalue)?;
        if let Some(concat) = lvalue.expr().and_then(ast::Concat::cast) {
            return self.assign_concat(evaluator, &concat, concat_target::Update::Step(kind));
        }
        let (name, steps) = self.target(evaluator, lvalue)?;
        let (ty, path) = self.read(evaluator, |inner| {
            self.selection_path(inner, &name, &steps, false)
        })?;
        let reaches = path.reaches();
        // A missing element still has a type for the operator to check.
        let selected = reaches
            .then(|| self.selected_value(evaluator, &name, &path, range))
            .transpose()?;
        let one = reaches.then(|| Value::int(1, ty.bit_width().unwrap_or(32), Sign::Unsigned));
        let new = evaluator.assignment_operator(
            kind,
            Operand::Value(&ty, selected.as_ref(), range),
            Operand::Value(&ty, one.as_ref(), range),
            &ty,
            reaches,
        )?;
        if reaches {
            self.store(
                evaluator,
                &name,
                &path,
                new.ok_or(())?,
                lvalue.syntax().text_range(),
            )
        } else {
            Ok(Flow::Next)
        }
    }

    /// Stores the converted value in a whole variable, in the element of one
    /// of its arrays or the member of one of its structs that the selects
    /// and member names reach, or in the packed select of one.
    fn store(
        &self,
        evaluator: &mut Evaluator<'_>,
        name: &str,
        path: &Target,
        value: Value,
        range: TextRange,
    ) -> Ran {
        self.check_counted(evaluator, name, path, range)?;
        let mut bindings = self.bindings.borrow_mut();
        let Some(Local::Variable(binding, size) | Local::FunctionResult(binding, size)) =
            bindings.get_mut(identifier_key(name))
        else {
            return Err(());
        };
        let Binding::Value { ty, value: slot } = binding else {
            return Err(());
        };
        if path.parts.is_empty() {
            // The variable itself, whole or in the bits the selects name.
            if path.bits.is_empty() {
                *size = None;
                *slot = Some(value);
            } else {
                let Some(Value::Int(base, _)) = slot else {
                    return Err(());
                };
                Selection::check_tags(&path.bits, base)
                    .map_err(|message| evaluator.diags.error(range, message))?;
                Selection::store(&path.bits, base, value.bits().ok_or(())?);
            }
            return Ok(Flow::Next);
        }
        // A part of one of the variable's aggregates. The callers return
        // before a target that reaches no element is stored.
        let Some(mut current) = slot.as_mut() else {
            let aggregate = if ty.array().is_some() {
                "array"
            } else {
                "struct"
            };
            let message = if let Some(width) = ty
                .value_bits()
                .filter(|&width| width > u128::from(MAX_WIDTH))
            {
                format!(
                    "the {aggregate} `{name}` needs {width} bits, exceeding the constant value limit of {MAX_WIDTH} bits"
                )
            } else {
                format!("the {aggregate} `{name}` has no constant value to update")
            };
            return report(evaluator, range, message);
        };
        // Only a string or an aggregate replacement can change the size of
        // a fixed-size array, but any element appended to a variable-size
        // one grows it. Count the enclosing array once, then charge each
        // changed element.
        if size.is_none()
            && (ty.value_bits().is_none() || matches!(value, Value::Str(_)) || value.is_aggregate())
        {
            *size = Some(AggregateSize::of(ty, current));
        }
        // The type of the part reached, to charge a value at its own width.
        let mut reached_ty = ty.clone();
        let mut parts = path.parts.iter();
        loop {
            let Some(part) = parts.next() else {
                if path.bits.is_empty() {
                    if let Some(size) = size {
                        size.remove(&reached_ty, current);
                        size.add(&reached_ty, &value);
                    }
                    *current = value;
                } else {
                    let Value::Int(base, _) = current else {
                        return Err(());
                    };
                    Selection::check_tags(&path.bits, base)
                        .map_err(|message| evaluator.diags.error(range, message))?;
                    Selection::store(&path.bits, base, value.bits().ok_or(())?);
                }
                break;
            };
            let inner_ty = match part {
                Part::Missing(..) => break,
                Part::Append(_, ty) | Part::Key(_, ty) => Some(ty.clone()),
                Part::Element(_) | Part::Last { .. } | Part::Slice(_) => {
                    reached_ty.array().map(|array| array.element_type())
                }
                Part::Member(index, _) => match &reached_ty {
                    DataType::Struct(record) => record.members.get(*index).map(|m| m.ty.clone()),
                    _ => None,
                },
                Part::StringByte(_) => None,
            };
            reached_ty = inner_ty.unwrap_or(DataType::Error);
            current = match (part, current) {
                (Part::Append(_, ty), Value::Array(elements)) => {
                    let mut push = |element: Value| {
                        if let Some(size) = size {
                            size.add(ty, &element);
                        }
                        elements.push(element);
                    };
                    if parts.as_slice().is_empty() && path.bits.is_empty() {
                        push(value);
                        break;
                    }
                    let Some(initial) = Value::initial(ty) else {
                        return report(
                            evaluator,
                            range,
                            "the queue element has no default constant value",
                        );
                    };
                    push(initial);
                    elements.last_mut().expect("just appended")
                }
                (Part::Element(position), Value::Array(elements)) => {
                    elements.get_mut(*position).ok_or(())?
                }
                // A queue that holds no element has none for `$` to name,
                // and the write gives none a value (IEEE 1800-2017 §7.10.1).
                (Part::Last { .. }, Value::Array(elements)) => match elements.last_mut() {
                    Some(last) => last,
                    None => break,
                },
                (Part::Member(index, tag), value) => value
                    .member_mut(*index)
                    .map_err(|message| evaluator.diags.error(tag.unwrap_or(range), message))?,
                // A whole-entry write supplies its own initial value. A
                // partial write starts from what a read would see (§7.8.7).
                (Part::Key(key, ty), Value::Assoc(entries, default)) => {
                    let Some(key) = key else {
                        break;
                    };
                    let size = size
                        .as_mut()
                        .expect("associative arrays have variable width");
                    match Value::entry_position(entries, key) {
                        Some(position) => &mut entries[position].1,
                        None if parts.as_slice().is_empty() && path.bits.is_empty() => {
                            size.add_entry(key, &value, ty);
                            entries.push((key.clone(), value));
                            break;
                        }
                        None => {
                            Self::insert_default_entry(entries, default.as_deref(), key, ty, size)
                                .map_err(|message| evaluator.diags.error(range, message))?
                        }
                    }
                }
                (Part::StringByte(index), Value::Str(bytes)) => {
                    let (mut byte, _) = string_byte(bytes, *index);
                    Selection::store(&path.bits, &mut byte, value.bits().ok_or(())?);
                    putc(bytes, *index, byte.to_u64().ok_or(())? as u8);
                    break;
                }
                (Part::Slice(slice), Value::Array(elements)) => {
                    Self::write_slice(
                        evaluator,
                        elements,
                        *slice,
                        &value,
                        &reached_ty,
                        size.as_mut(),
                    )?;
                    break;
                }
                _ => return Err(()),
            };
        }
        if let Some(size) = size {
            size.check()
                .map_err(|message| evaluator.diags.error(range, message))?;
        }
        Ok(Flow::Next)
    }

    /// A slice of a queue as the last select of the left-hand side of an
    /// assignment gives the elements at the indices from its low to its high
    /// bound those of the right-hand side, a `$` in a bound naming the last
    /// element the queue holds when the write happens (IEEE 1800-2017
    /// §7.10.1). The slice lies within the queue and the right-hand side
    /// gives as many elements as it names. A slice that reaches past the
    /// elements the queue holds, one whose bounds are reversed and a
    /// right-hand side of another count are reported as unsupported at the
    /// slice.
    fn write_slice(
        evaluator: &mut Evaluator<'_>,
        elements: &mut [Value],
        slice: SliceTarget,
        value: &Value,
        element: &DataType,
        size: Option<&mut AggregateSize>,
    ) -> Result<(), ()> {
        let SliceTarget { low, high, range } = slice;
        let unsupported = |evaluator: &mut Evaluator<'_>| {
            evaluator.diags.unsupported(
                range,
                "a slice of a queue on the left-hand side of an assignment that reaches past \
                 the elements the queue holds, whose bounds are reversed, or that takes a \
                 right-hand side of another number of elements than it names",
            );
            Err(())
        };
        let len = elements.len() as i128;
        let (Some(low), Some(high)) = (low.index(elements.len()), high.index(elements.len()))
        else {
            return unsupported(evaluator);
        };
        let count = high
            .checked_sub(low)
            .filter(|&width| low >= 0 && high < len && width >= 0)
            .and_then(|width| usize::try_from(width).ok())
            .and_then(|width| width.checked_add(1));
        let Some(count) = count else {
            return unsupported(evaluator);
        };
        let Value::Array(values) = value else {
            return unsupported(evaluator);
        };
        if values.len() != count {
            return unsupported(evaluator);
        }
        let written = low as usize..=high as usize;
        if let Some(size) = size {
            // Check the width of the completed write before replacing any
            // elements. A shrinking element can offset a growing one.
            for (old, new) in elements[written.clone()].iter().zip(values) {
                size.remove(element, old);
                size.add(element, new);
            }
            size.check()
                .map_err(|message| evaluator.diags.error(range, message))?;
        }
        elements[written].clone_from_slice(values);
        Ok(())
    }
}

/// What the nested loops of one `foreach` share.
struct Loops<'a> {
    statement: &'a ast::ForeachStmt,
    /// The array the header names, whose value the elements of a dynamic
    /// array or a queue in a later dimension are counted from.
    array: SyntaxNode,
    /// One slot of the header, in order.
    slots: Vec<Slot>,
    range: TextRange,
    /// An outer dimension can have elements while every inner row is empty.
    /// Check a skipped body once, only if no pass reached it.
    entered: Cell<bool>,
}

/// A slot of the header of a `foreach` as it is run.
enum Slot {
    /// An empty slot: its dimension is skipped.
    Skipped,
    /// The name of a loop variable, and the range of the dimension it
    /// iterates.
    Variable(SyntaxNode, Range),
    /// The name of a loop variable over the elements of a dynamic array or
    /// a queue in a dimension after the first the loop variables name: they
    /// are counted each time the loop over that dimension starts, at the
    /// element the loop variables before it select (IEEE 1800-2017 §12.7.3,
    /// §7.5.1, §7.10.1).
    Elements(SyntaxNode),
    /// The name of a loop variable over the keys of an associative array,
    /// and the index type it has. The keys are read in the order of that
    /// type when the loop over that dimension starts: once for the first
    /// dimension the loop variables name, and at each pass of the loop
    /// before for a later one, from the element the loop variables before
    /// it select, and are kept for the loop (IEEE 1800-2017 §12.7.3, §7.8).
    Key(SyntaxNode, DataType),
}

/// Whether the argument of a key iterator, of type `argument`, is of an
/// integral type smaller than the index type `index` of its array, so that
/// the key it takes is truncated (IEEE 1800-2017 §7.9.8). A string, and an
/// argument as wide as the index type or wider, hold every key.
fn narrower_than_index(argument: &DataType, index: &DataType) -> bool {
    match (argument.bit_width(), index.bit_width()) {
        (Some(argument), Some(index)) => argument < index,
        _ => false,
    }
}

/// A loop variable of a `foreach`, an `int` that holds `index`.
fn loop_variable(index: i128) -> Local {
    Local::Variable(
        Binding::Value {
            ty: DataType::int(),
            value: Some(Value::int(index, 32, Sign::Signed)),
        },
        None,
    )
}

/// A `foreach` loop variable takes the index type of an associative array
/// and `int` otherwise (IEEE 1800-2017 §12.7.3). The header checks for
/// missing dimensions and wildcard indices (§7.8.1) after binding.
fn loop_variable_type(dimension: Option<&ArrayDimension>) -> DataType {
    match dimension {
        Some(ArrayDimension::Associative(index)) => (**index).clone(),
        _ => DataType::int(),
    }
}

/// The dimensions a `foreach` over a value of `ty` iterates, outermost
/// first: the unpacked dimensions of an array, then the packed dimensions
/// of its element, where an integer atom type has the implicit range of its
/// width and an enum the range of its base (IEEE 1800-2017 §6.3.2, §7.4,
/// §12.7.3). A struct, a real and a string have none.
fn foreach_dimensions(mut ty: DataType) -> Vec<ArrayDimension> {
    let mut dimensions = Vec::new();
    loop {
        ty = match ty {
            DataType::Array(array) => {
                dimensions.extend(array.dims);
                *array.element
            }
            DataType::PackedArray(array) => {
                dimensions.extend(array.dims.into_iter().map(ArrayDimension::Fixed));
                *array.element
            }
            DataType::Enum(enumeration) => *enumeration.base,
            DataType::Vector(vector) => {
                dimensions.extend(vector.matching_ranges().map(ArrayDimension::Fixed));
                break;
            }
            _ => break,
        };
    }
    dimensions
}

fn has_pattern_or_tagged(node: &SyntaxNode) -> bool {
    node.descendant(SyntaxKind::ASSIGN_PATTERN).is_some()
        || node.descendant(SyntaxKind::TAGGED_EXPR).is_some()
}

/// A dynamic array allocation also gives its initializer the target (§7.5.1).
fn array_source(node: &SyntaxNode) -> bool {
    Evaluator::has_array_concatenation(node)
        || whole_expression::<ast::NewExpr>(node)
            .and_then(|new| new.args())
            .as_ref()
            .is_some_and(has_braced_argument)
}

fn has_braced_argument(args: &ast::ArgList) -> bool {
    args.exprs()
        .any(|expr| expr.node().is_some_and(Evaluator::has_array_concatenation))
}

/// Whether to check the source in its declaration's type even when no
/// value is read (IEEE 1800-2017 §10.9, §10.10, §11.9).
fn needs_target(node: &SyntaxNode, ty: &DataType) -> bool {
    has_pattern_or_tagged(node) || ty.array().is_some() && array_source(node)
}

/// The selects of the left-hand side of an assignment in a constant
/// function: the elements of the unpacked arrays and the members of the
/// unpacked structs it descends through, in source order, then the bits of
/// the integral value they lead to.
#[derive(Default)]
struct Target {
    parts: Vec<Part>,
    bits: Vec<Selection>,
    /// Each index or slice bound with `$` as an operand, in the order of
    /// the parts.
    counted: Vec<Counted>,
}

impl Target {
    /// The first read of an index of a queue, or of a bound of a slice of
    /// one, against the elements it `held` then. One computed from `$` is
    /// kept in `counted`. In a `plain` assignment it is no error yet if it
    /// cannot be read: the write may count from another length.
    fn first_position(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        held: &Result<Option<usize>, Diagnostics>,
        expr: &SyntaxNode,
        place: Place,
        plain: bool,
    ) -> Result<Bound, ()> {
        let len = held.as_ref().map_or(None, |len| *len);
        let read = |evaluator: &mut Evaluator<'_>| {
            evaluator
                .queue_position(expr, len, place.in_slice())
                .map_err(|_| ())
        };
        if !position_counts_from_last(expr) {
            return read(evaluator);
        }
        let (position, failure) = match len {
            Some(_) => match provisional(evaluator, plain, read)? {
                Ok(position) => (position, None),
                Err(failure) => (Bound::Unknown, Some(failure)),
            },
            None => (Bound::Unknown, None),
        };
        self.counted.push(Counted {
            depth: self.parts.len(),
            expr: expr.clone(),
            place,
            len,
            failure,
        });
        Ok(position)
    }
}

/// An index or a slice bound computed from the `$` of a queue.
struct Counted {
    /// The number of parts that lead to the queue.
    depth: usize,
    expr: SyntaxNode,
    place: Place,
    /// The elements the queue held when `expr` was read. `None` if the path
    /// did not reach the queue, and `expr` has not been read.
    len: Option<usize>,
    /// What the read reported, for the write to report if the length stays.
    failure: Option<Diagnostics>,
}

/// Where an expression stands in a select of a queue.
#[derive(Clone, Copy)]
enum Place {
    Index,
    Low,
    High,
}

impl Place {
    fn in_slice(self) -> bool {
        matches!(self, Self::Low | Self::High)
    }
}

/// Runs `read`, and where `hold` is set returns what a failure reported in
/// place of reporting it. Exhausting an evaluation limit always fails.
fn provisional<T>(
    evaluator: &mut Evaluator<'_>,
    hold: bool,
    read: impl FnOnce(&mut Evaluator<'_>) -> Result<T, ()>,
) -> Result<Result<T, Diagnostics>, ()> {
    if !hold {
        return read(evaluator).map(Ok);
    }
    let reported = std::mem::take(evaluator.diags);
    let result = read(evaluator);
    let trial = std::mem::replace(evaluator.diags, reported);
    if result.is_err() && !trial.evaluation_limited {
        return Ok(Err(trial));
    }
    evaluator.diags.extend(trial);
    result.map(Ok)
}

/// A step of the left-hand side of an assignment through an aggregate value
/// of a constant function.
enum Part {
    /// An existing element at its position in the unpacked array.
    Element(usize),
    /// The last element the queue holds, the one its `$` names (IEEE
    /// 1800-2017 §7.10.1), in the type of its element. It is read from what
    /// the queue holds when the path is fitted and when the write is stored:
    /// the right-hand side may have removed the element `$` named first.
    Last { ty: DataType, empty: bool },
    /// The next element of a queue with room to grow, at its evaluated index.
    Append(usize, DataType),
    /// An invalid index reads the element type's default and ignores writes.
    /// Keep a known index in case an outer select changes the array.
    Missing(Option<usize>, DataType),
    /// An unpacked member, with the select to diagnose if a tag is required.
    Member(usize, Option<TextRange>),
    /// The entry of an associative array a key names (IEEE 1800-2017 §7.8),
    /// in the type of its element. A read takes the element the key names,
    /// or the default value where no write gave it one; a write gives the
    /// key an entry. A key that is not known names none.
    Key(Option<Value>, DataType),
    /// A character of a string. Only packed selects can follow it.
    StringByte(Option<i128>),
    /// A slice `q[lo:hi]` of a queue as the last select of the left-hand
    /// side of an assignment (IEEE 1800-2017 §7.10.1).
    Slice(SliceTarget),
}

/// The slice of a queue a left-hand side ends with: where it is written and
/// what its bounds name, a `$` being read from what the queue holds when the
/// write is stored.
#[derive(Clone, Copy)]
struct SliceTarget {
    low: Bound,
    high: Bound,
    range: TextRange,
}

impl Part {
    /// At the first index beyond a queue, a write appends if the bound
    /// permits it. Other indices beyond the array ignore the write.
    fn element(
        position: Option<usize>,
        len: Option<usize>,
        dim: Option<&ArrayDimension>,
        element: &DataType,
    ) -> Self {
        match (position, len, dim) {
            (Some(pos), Some(len), Some(ArrayDimension::Queue { bound }))
                if pos == len && bound.is_none_or(|b| (pos as i128) <= b) =>
            {
                Self::Append(pos, element.clone())
            }
            (Some(pos), Some(len), _) if pos >= len => Self::Missing(Some(pos), element.clone()),
            (Some(pos), _, _) => Self::Element(pos),
            (None, _, _) => Self::Missing(None, element.clone()),
        }
    }

    fn missing(&self) -> bool {
        matches!(
            self,
            Self::Missing(..) | Self::Key(None, _) | Self::Last { empty: true, .. }
        )
    }
}

impl Target {
    fn read_bits(
        &self,
        evaluator: &mut Evaluator<'_>,
        range: TextRange,
        mut value: Value,
    ) -> Result<Value, ()> {
        if self.bits.is_empty() {
            return Ok(value);
        }
        let base = value.bits().ok_or(())?;
        Selection::check_tags(&self.bits, base)
            .map_err(|message| evaluator.diags.error(range, message))?;
        for selection in &self.bits {
            value = selection.read(value.bits().ok_or(())?);
        }
        Ok(value)
    }

    /// Even if a later select is out of range, an append or a known key
    /// can create an element and a tagged member must check its tag.
    fn reaches(&self) -> bool {
        for part in &self.parts {
            match part {
                Part::Append(..) | Part::Key(Some(_), _) | Part::Member(_, Some(_)) => return true,
                part if part.missing() => return false,
                _ => {}
            }
        }
        true
    }
}

fn invalid_target(name: &str) -> String {
    format!("a constant function shall only assign its own variables, its arguments and its name, and `{name}` is none of them")
}

fn checked_void_operand(
    evaluator: &mut Evaluator<'_>,
    statement: &ast::ExprStmt,
) -> Result<Option<ast::ExprKind>, ()> {
    body_rules::void_operand(statement)
        .map_err(|error| evaluator.diags.error(error.range, error.message))
}

/// Whether `call` is of a constant system function, which a statement calls
/// in IEEE 1800 as it calls a function (§13.4.1, Annex A.8.2). A misspelling
/// of one is included, to be reported as it is where its value is read.
fn is_constant_system_call(call: &ast::Call) -> bool {
    call.syntax().language().is_systemverilog()
        && call.callee().is_some_and(|callee| {
            callee.name().is_some_and(|name| {
                name.starts_with('$') && !matches!(constant_function(name), Ok(None))
            })
        })
}

/// The terms of the condition of an `if` that holds a `matches` or terms
/// joined by `&&&` (§12.6.2).
fn predicate_of(node: &SyntaxNode) -> Option<Vec<case_matches::Term>> {
    let statement = ast::IfStmt::cast(node.clone())?;
    case_matches::predicate_terms(&statement.condition()?)
}

/// The path `node` is when it ends in the name of a method that writes an
/// array: the method written without its parentheses, where the path names
/// an array before the name (IEEE 1800-2017 Annex A.8.2).
fn bare_write(node: &SyntaxNode) -> Option<ast::PathExpr> {
    ast::PathExpr::cast(node.clone()).filter(|path| bare_write_name(path).is_some())
}

/// The error for a select of the one bit a bit select leaves, in what a
/// statement writes.
const REPEATED_BIT_SELECT: &str = "a bit select reads one bit, which no select writes again";

/// Whether `node` is a left-hand side that is a concatenation, whose
/// operands shall be of integral types in either language (IEEE 1364-2005
/// §5.1.14; IEEE 1800-2017 §11.4.12), which their declarations tell.
fn assigns_concatenation(node: &SyntaxNode) -> bool {
    node.kind() == SyntaxKind::LVALUE && node.child_node(SyntaxKind::CONCAT).is_some()
}

/// A possible method on a named receiver (IEEE 1800-2017 Annex A.8.2).
/// A bare method can have selects on its result, as in `a.sum[0]`. The
/// receiver's type distinguishes a method from a struct member.
fn dotted_method(node: &SyntaxNode) -> Option<(ast::PathExpr, SyntaxNode, Option<ast::Call>)> {
    if let Some(call) = ast::Call::cast(node.clone()) {
        let path = call.callee()?;
        let name = dotted_method_name(&path)?;
        Some((path, name, Some(call)))
    } else {
        let path = ast::PathExpr::cast(node.clone())?;
        let name = bare_method_name(&path)?;
        Some((path, name, None))
    }
}

/// Every path of `expression` that ends in the name of a method that writes
/// an array, the expression itself included, outside the operand of a type
/// query, which is not evaluated: of `type( ... )`, and the first argument
/// of `$typename`, `$bits` and an array query function (IEEE 1800-2017 §6.23, §20.6,
/// §20.7).
fn bare_writes(expression: &SyntaxNode) -> Vec<ast::PathExpr> {
    let mut found = Vec::new();
    let mut pending = vec![expression.clone()];
    while let Some(node) = pending.pop() {
        if node.kind() == SyntaxKind::TYPE_EXPR {
            continue;
        }
        if let Some(call) = ast::Call::cast(node.clone()).filter(queries_a_type) {
            pending.extend(
                Evaluator::arguments(&call)
                    .iter()
                    .skip(1)
                    .map(|argument| argument.syntax().clone()),
            );
            continue;
        }
        found.extend(bare_write(&node));
        pending.extend(children_in_scope(&node));
    }
    found
}

/// Whether the first argument of `call` is a type query operand.
fn queries_a_type(call: &ast::Call) -> bool {
    call.callee().as_ref().is_some_and(validate::is_type_query)
}

/// Reports and fails.
fn report<T>(
    evaluator: &mut Evaluator<'_>,
    range: TextRange,
    message: impl Into<String>,
) -> Result<T, ()> {
    evaluator.diags.error(range, message);
    Err(())
}

#[cfg(test)]
mod tests {
    use iapyx_syntax::Language;

    use super::*;
    use crate::typing::scope::MapScope;

    /// An initializer checks every function it calls, so it collects `g`,
    /// which only the type of an argument of `f` names, for each call of
    /// `f`: after a type query that read `f` and collects nothing, and for
    /// a second initializer that starts a list of its own.
    #[test]
    fn an_initializer_collects_the_calls_of_argument_types_resolved_before() {
        let parse = Language::SystemVerilog.parse(
            "module m;\n\
             function automatic int g(input int x); return x; endfunction\n\
             function automatic int f(input logic [(1 ? 8 : g(1))-1:0] a); return 1; endfunction\n\
             wire [31:0] w = f(1);\nendmodule\n",
        );
        assert!(parse.is_ok());
        let mut diagnostics = Diagnostics::new();
        let mut scope = MapScope::new();
        for function in parse.syntax().descendants() {
            if let Some(function) = ast::FunctionDecl::cast(function) {
                scope.add_item(&ast::Item::Function(function), &mut diagnostics);
            }
        }
        let call = parse
            .syntax()
            .descendants()
            .filter_map(ast::Call::cast)
            .find(|call| call.syntax().text() == "f(1)")
            .unwrap();
        let (first, second) = (RefCell::default(), RefCell::default());
        let mut evaluator = Evaluator::new(&scope, &mut diagnostics);
        assert_eq!(evaluator.type_of(call.syntax()), DataType::int());
        for calls in [&first, &second] {
            evaluator.initializer_calls = Some(calls);
            assert_eq!(evaluator.type_of(call.syntax()), DataType::int());
            let calls = calls.borrow();
            let names: Vec<_> = calls.iter().filter_map(ast::FunctionDecl::name).collect();
            assert_eq!(names, ["g", "f"]);
        }
        assert!(diagnostics.is_empty(), "{:?}", diagnostics.messages());
    }
}
