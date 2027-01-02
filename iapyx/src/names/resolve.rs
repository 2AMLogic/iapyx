//! The third pass: package imports, instantiation targets, the instance
//! tree, and every name the files use.
//!
//! The order of a name search is the one IEEE 1800 §23.8 gives, read a
//! scope at a time: what the scope declares, then what it explicitly
//! imports (an explicit import is a symbol of the scope), then what its
//! wildcard imports export, and only then the enclosing scope. Icarus
//! Verilog 13.0 reads it the same way: a wildcard import of a block hides
//! a declaration of the enclosing module. A declaration that follows the
//! use is not visible to it (§6.5, §3.12.1): the search passes over it, and
//! a miss names it when nothing else is found.
//!
//! The names of an inline constraint of `randomize()`,
//! `obj.randomize() with { ... }`, are searched in the class of the object
//! being randomized before the scope of the call (§18.7): the constraint
//! is read with the object on a stack, as the predicate of an array method
//! is with its array (§7.12).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::rc::Rc;

mod checker_formals;
mod interface_names;
mod method_types;
mod specialization;
mod virtual_interface_context;
use specialization::{ConstructorTarget, HandlePath, MemberPrefix};
pub(super) use specialization::{
    DependentBase, DependentMember, DependentNew, DependentScope, ScopedMember,
};
pub(super) use virtual_interface_context::{SensitivityLists, SubprogramCalls, VirtualComponent};

use iapyx_syntax::ast::{self, AstNode, ClassDecl, DataType};
use iapyx_syntax::syntax::{SyntaxElement, SyntaxNode, SyntaxNodeChildren};
use iapyx_syntax::text::TextSize;
use iapyx_syntax::Language;
use iapyx_syntax::SyntaxKind::*;

use super::build::{
    self, ArrayShape, BindForm, BindScope, BindTarget, Builder, ClassArgument, ClassBindings,
    Declared, HeldArgument, HeldAssignments, InBind, OutsideClass, PendingTarget, PendingType,
    Placed, TypeActual, TypeName, TypeRef,
};
use super::instances::{ActiveBody, Declaration};
use super::path::{Link, Path, Segment};
use super::patterns::{ScopedChildren, Step};
use super::symbol::{
    Direction, Element as DesignElement, ElementKind, Export, Instance, Scope, ScopeKind, Symbol,
    SymbolKind, WildcardImport,
};
use super::{
    builtin, opens_scope, path, Design, ElementId, FileId, InstanceId, Reference, ScopeId, Site,
    SymbolId, Target, TextRange, ROOT,
};
use crate::connections::{match_connections, Matches, Reached, Wildcard};
use crate::directives::NetTypeHistory;
use crate::elab::plan::IndexRead;
use crate::lvalue::destination_paths;
use crate::typing::data_type::Range;
use crate::typing::methods::{
    optional_predicate_method, predicate_locator, EnumMethod, Method, StringMethod,
};
use crate::typing::reductions::IteratorClause;
use crate::typing::scope::identifier_key;

/// Why an argument of a class parameter assignment is given to no parameter
/// of the class (IEEE 1800 §8.25).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unassigned {
    /// The name is a local parameter, which is not overridden.
    Local,
    /// The class declares no parameter of the name.
    Undeclared,
    /// The position is past the last overridable parameter.
    Excess,
}

/// A written specialization can forward a parameter whose enclosing
/// specialization has not been selected yet (§8.25.1).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Substitution {
    Concrete,
    Forwarding,
}

/// Why a name was not found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Miss {
    NotFound,
    /// No previous declaration, and `default_nettype none` forbids a net.
    ForbiddenNet,
    /// More than one wildcard import exports the name, from these packages.
    Ambiguous(Vec<ElementId>),
    /// The nearest scope that declares the name declares it after the use,
    /// so the declaration is not visible there (IEEE 1800 §6.5, §3.12.1).
    DeclaredLater(SymbolId),
}

/// Where a name is used: its file and where it starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Use {
    pub file: FileId,
    pub start: TextSize,
}

impl Use {
    fn at(file: FileId, node: &SyntaxNode) -> Self {
        Self {
            file,
            start: node.text_range().start,
        }
    }

    /// Whether the declaration `declaration` of `file` stands at or before
    /// the use. A use written at the position of the declaration is the
    /// declaration itself, as the name of an implicit net is (§6.10).
    fn follows(self, file: FileId, declaration: &SyntaxNode) -> bool {
        Self::at(file, declaration) <= self
    }
}

/// The object whose built-in `randomize` is called (IEEE 1800 §18.11): the
/// scope of the class of the object, and whether a type parameter gives
/// that class, which reads the arguments of the call in each specialization
/// the design uses.
#[derive(Clone, Copy)]
pub(crate) struct Randomized {
    pub class: ScopeId,
    pub held: bool,
}

/// Whether `node` is the `foreach` of a constraint (IEEE 1800 §18.5.8.1).
/// The parser reads it as the `if` of a constraint is, whose first token
/// tells the two apart.
fn is_constraint_foreach(node: &SyntaxNode) -> bool {
    node.kind() == PROPERTY_IF
        && node
            .first_token()
            .is_some_and(|token| token.kind() == KW_foreach)
}

/// The full span distinguishes a queried type from a qualifier starting at the same name.
pub(super) fn source_loc(file: FileId, node: &SyntaxNode) -> crate::design::Loc {
    let range = node.text_range();
    crate::design::Loc::new(file as u32, range.start.as_usize(), range.end.as_usize())
}

/// The class and the member a declaration outside the class names, `C` and
/// `m` in `function C::m` (IEEE 1800 §8.24) and `C` and `k` in `constraint
/// C::k { ... }` (§18.5.1).
struct NamedOutside {
    path: SyntaxNode,
    /// The name as it is written, `pk::C::m`.
    written: String,
    /// What is written before the member, `pk::C`.
    class: String,
    member: String,
    element: ElementId,
    /// The symbol the name of the class reaches.
    symbol: Option<SymbolId>,
}

/// The name of a declaration outside its class: a method writes it in its
/// `NAME`, and a constraint has it in place of one.
fn outside_class_name(declaration: &SyntaxNode) -> Option<SyntaxNode> {
    match declaration.child_node(NAME) {
        Some(name) => name.child_node(PATH_EXPR),
        None => declaration.child_node(PATH_EXPR),
    }
}

/// Operations whose lexical bindings depend on earlier source locations.
pub(super) enum OrderedUse {
    Name(ScopeId, String),
    Instantiation {
        scope: ScopeId,
        node: SyntaxNode,
        bound: bool,
    },
    Base {
        derived: ElementId,
        base: ast::ClassType,
        first: bool,
        clause: Clause,
    },
    /// A method or a constraint declared outside its class.
    External {
        scope: ScopeId,
        file: FileId,
        node: SyntaxNode,
        completes: OutsideClass,
    },
    Export {
        element: ElementId,
        package: ElementId,
        member: String,
        item: SyntaxNode,
    },
}

/// The clause a class type is named by: `extends`, which binds a base, or
/// `implements`, which requires an interface class (§8.26.2).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Clause {
    Extends,
    Implements,
}

impl Clause {
    /// What the clause does with the class it names.
    fn verb(self) -> &'static str {
        match self {
            Self::Extends => "extended",
            Self::Implements => "implemented",
        }
    }
}

/// Each distinct base in an `extends` list and the first name that binds it.
type BaseList = BTreeMap<ElementId, TextRange>;

/// Array methods callable without an argument list or predicate (A.8.2).
const PARAMETERLESS_ARRAY_METHODS: &[&str] = &[
    "size",
    "num",
    "delete",
    "pop_front",
    "pop_back",
    "shuffle",
    "reverse",
];

/// The coverage methods of Table 19-5 that take no argument, and so can be
/// written without parentheses.
const PARAMETERLESS_COVERAGE_METHODS: &[&str] =
    &["get_coverage", "get_inst_coverage", "start", "stop"];

/// Other array methods that take arguments (§7.9, §7.10).
const ARRAY_METHODS_WITH_ARGUMENTS: &[&str] = &[
    "insert",
    "push_front",
    "push_back",
    "exists",
    // Traversal methods of an associative array (§7.9), which the array
    // answers before an element field of the same name.
    "first",
    "last",
    "next",
    "prev",
];

/// How [`Resolver::object_of_class`] names the initializer of a static
/// property, before the name of the property.
const STATIC_INITIALIZER: &str = "the initializer of the static property";

/// Whether `name` is a method built into every object: `randomize()` and
/// `get_randstate()` are read with or without parentheses, the others
/// only as calls (IEEE 1800 §18.8, §18.9, §18.13.3). A declaration of the
/// name is read before it.
fn object_method(name: &str, call: bool) -> bool {
    matches!(name, "get_randstate" | "randomize")
        || (call
            && matches!(
                name,
                "set_randstate" | "srandom" | "rand_mode" | "constraint_mode"
            ))
}

/// Whether a path written without parentheses is read as a value, which can
/// be a call of a class method that takes no argument (IEEE 1800 §13.5.5);
/// `around` is the nodes around its first name, the outermost first. The
/// target of an assignment, the array of a `foreach`, a variable a `solve`
/// orders, the event a trigger names, what `disable` names, the type of a
/// cast and the key of an assignment pattern are not read.
fn is_value_read(around: &[SyntaxNode]) -> bool {
    let Some(path) = around.iter().rposition(|node| node.kind() == PATH_EXPR) else {
        return false;
    };
    let outside = &around[..path];
    let steps = |operation: &SyntaxNode| {
        operation
            .children_with_tokens()
            .any(|part| matches!(part.kind(), PLUS2 | DASH2))
    };
    let other_use = outside.last().is_some_and(|parent| match parent.kind() {
        FOREACH_STMT | PROPERTY_IF | EVENT_TRIGGER | DISABLE_STMT | WAIT_ORDER_STMT | CAST_EXPR => {
            true
        }
        UNARY_EXPR | POSTFIX_EXPR => steps(parent),
        _ => false,
    });
    let ends = around[path].text_range().end;
    // An index or an argument written inside a target is read.
    !other_use
        && !outside
            .iter()
            .rev()
            .take_while(|node| !matches!(node.kind(), SELECT | ARG_LIST))
            .any(|node| match node.kind() {
                LVALUE => true,
                PATTERN_ITEM => node
                    .children_with_tokens()
                    .any(|part| part.kind() == COLON && part.text_range().start >= ends),
                _ => false,
            })
}

/// A path supplied as an operand or connection, possibly in parentheses.
fn expression_path(expr: &ast::Expr) -> Option<SyntaxNode> {
    let mut value = expr.clone();
    while let ast::Expr::Node(ast::ExprKind::Paren(paren)) = &value {
        value = paren.inner().and_then(ast::expr_of)?;
    }
    match value {
        ast::Expr::Node(ast::ExprKind::Path(path)) => Some(path.syntax().clone()),
        _ => None,
    }
}

/// A single path in an unpacked dimension can name its associative key type
/// or a constant size. Ordinary lexical lookup distinguishes the two.
fn dimension_path(node: &SyntaxNode) -> Option<SyntaxNode> {
    let size = ast::UnpackedDimension::cast(node.clone())?.size()?;
    expression_path(&ast::expr_of(size)?)
}

/// Whether a select is a range: `a[i:j]`, `a[i+:j]` or `a[i-:j]`. It selects
/// a slice of a dimension, which it keeps.
fn is_range(select: &SyntaxNode) -> bool {
    select
        .children_with_tokens()
        .any(|child| matches!(child.kind(), COLON | PLUS_COLON | DASH_COLON))
}

/// The text of `node` without white space, as a diagnostic quotes a path.
fn compact(node: &SyntaxNode) -> String {
    node.text().replace(char::is_whitespace, "")
}

/// The expression parentheses enclose, past the `EXPR` that wraps it: `(v)`
/// and `((v))` are the name `v`, and `(make())` the call.
fn enclosed(mut node: SyntaxNode) -> SyntaxNode {
    while matches!(node.kind(), PAREN_EXPR | EXPR) {
        let Some(inner) = node.children().next() else {
            break;
        };
        node = inner;
    }
    node
}

/// The operand of the constant cast `cast`, `const' ( expression )` (IEEE
/// 1800 §6.24.2), past its parentheses; `None` for any other cast.
fn constant_cast_operand(cast: &SyntaxNode) -> Option<SyntaxNode> {
    let before = cast
        .children_with_tokens()
        .take_while(|element| element.kind() != APOSTROPHE)
        .find(|element| !element.is_trivia())?;
    matches!(before, SyntaxElement::Token(token) if token.kind() == KW_const)
        .then(|| cast.child_node(PAREN_EXPR))
        .flatten()
        .map(enclosed)
}

/// The argument list of a signing function with one positional value
/// expression (IEEE 1800 §11.7, Annex A.8.2).
fn signing_function_arguments(call: &SyntaxNode) -> Option<SyntaxNode> {
    let name = call
        .child_node(PATH_EXPR)
        .as_ref()
        .and_then(only_child)?
        .first_token()?;
    if name.kind() != SYSTEM_IDENT
        || !matches!(name.text(), "$signed" | "$unsigned")
        || call.child_node(WITH_CLAUSE).is_some()
    {
        return None;
    }
    let list = call.child_node(ARG_LIST)?;
    let argument = ast::Arg::cast(only_argument(&list)?)?;
    let operand = argument.expr()?;
    if argument.name().is_some()
        || operand
            .node()
            .is_some_and(|node| enclosed(node.clone()).kind() == TYPE_EXPR)
    {
        return None;
    }
    Some(list)
}

/// The chain of members, or the select, that `node` encloses when nothing
/// but parentheses and constant casts is written around it (IEEE 1800
/// §6.24.2): `(const'(v.a)).x` starts from `v.a`, as `const'(v.a).x`,
/// `const'(const'(v.a)).x` and `(v.a).x` do, since each gives its operand
/// its own type. A bare member or select stays in the ordinary chain traversal.
fn enclosed_chain(mut node: SyntaxNode) -> Option<SyntaxNode> {
    loop {
        node = match node.kind() {
            PAREN_EXPR | EXPR => node.children().next()?,
            CAST_EXPR => constant_cast_operand(&node)?,
            _ => return None,
        };
        if matches!(node.kind(), MEMBER_EXPR | SELECT_EXPR) {
            return Some(node);
        }
    }
}

/// The return type the header of a function writes before its name (IEEE
/// 1800 A.2.7), for a diagnostic.
struct ReturnType {
    /// The header declares `void`, so the function returns no value.
    void: bool,
    /// How the type is written, or that none is.
    written: String,
}

/// The value a cast or signing function produces (IEEE 1800 §6.24, §11.7),
/// for the first member read after it.
#[derive(Clone)]
struct CastValue {
    /// The spelling of the expression for diagnostics.
    text: String,
    written: String,
    ty: CastType,
}

impl CastValue {
    fn missing_member(&self, name: &str, expression: &str) -> String {
        format!(
            "`{}` casts to {}, which has no member `{name}` ({expression})",
            self.text, self.written
        )
    }
}

#[derive(Clone)]
enum CastType {
    Builtin,
    Named(TypeRef),
    /// A signing function returns a packed vector whose width depends on
    /// its operand. No select of the vector can expose a member.
    PackedVector,
}

impl CastType {
    fn named(&self) -> Option<&TypeRef> {
        match self {
            Self::Named(ty) => Some(ty),
            _ => None,
        }
    }
}

/// A receiver in a member chain, with its class arguments and instance.
#[derive(Clone, Default)]
struct ResultReceiver {
    value: Option<Cursor>,
    bindings: ClassBindings,
    site: Option<Site>,
    /// The instance reached by a hierarchical call, including one with a single target.
    callee_instance: Option<InstanceId>,
    /// The receiver path before its lexical class arguments are known.
    qualifier: Option<HandlePath>,
    /// The lexical specialization when replaying a deferred member read.
    enclosing: Option<ClassBindings>,
    /// The name that gave `value`, for a member read after a type.
    previous: Option<Segment>,
    /// The value is the one a cast produces, whose type is its own.
    cast: Option<CastValue>,
}

/// The label after the keyword that closes a construct, with what it names:
/// the construct, its name, and the symbol a label that names it refers to.
struct ClosedLabel {
    scope: ScopeId,
    file: FileId,
    node: SyntaxNode,
    what: &'static str,
    name: String,
    rule: String,
    symbol: Option<SymbolId>,
}

/// What a chain of members starts from: the text of its receiver, the
/// values the first member is read in, the callee of a deferred member
/// and the selects the receiver already applies.
type Receiver = (String, Vec<ResultReceiver>, Option<Use>, ReceiverSelects);

/// The receivers a name reached, the last name (possibly held for
/// specialization), and the selections already applied to its value.
type SelectedReceivers = (Vec<ResultReceiver>, Option<Use>, ReceiverSelects);

impl ResultReceiver {
    fn callee(id: SymbolId, bindings: ClassBindings) -> Self {
        Self {
            value: Some(Cursor::Member(id)),
            bindings,
            ..Self::default()
        }
    }
}

/// The diagnostic of `found` indices written after `name`, which takes
/// `rank` of them.
fn index_count(kind: &str, name: &str, rank: usize, found: usize, text: &str) -> String {
    if rank == 0 {
        format!("`{name}` is not an array and cannot be indexed ({text})")
    } else if rank == 1 && found == 0 {
        format!("{kind} `{name}` requires an index ({text})")
    } else {
        let unit = if rank == 1 { "index" } else { "indices" };
        format!("{kind} `{name}` requires {rank} {unit}, found {found} ({text})")
    }
}

/// The selects written on a receiver before a member of it is read.
#[derive(Clone, Default, PartialEq)]
struct ReceiverSelects {
    /// For an iterator's `index`, the array dimension whose key is read.
    /// Subsequent selects apply to the key itself.
    index_dimension: Option<usize>,
    /// For a bare iterator, the dimension whose key it can query.
    iterator_dimension: Option<usize>,
    /// The element indices: each selects one element of a dimension.
    indices: usize,
    /// For each range select, the element indices written before it. A range
    /// select written after every dimension is indexed selects bits of the
    /// element, and the value is then a vector of them (§11.5.1).
    ranges: Vec<usize>,
    /// The receiver as written, its selects included: `v[7:4]`.
    written: String,
}

impl ReceiverSelects {
    /// The selects written after the name `name`. The receiver is written
    /// out only when a range select is among them, as only a diagnostic of
    /// a range select quotes it.
    fn after(name: &str, selects: &[SyntaxNode]) -> Self {
        let mut written = Self::default();
        for select in selects {
            written.push(select);
        }
        if !written.ranges.is_empty() {
            written.written.insert_str(0, name);
        }
        written
    }

    /// The receiver as written before its selects are read, `name` alone.
    fn named(name: &str) -> Self {
        Self {
            written: name.to_owned(),
            ..Self::default()
        }
    }

    fn push(&mut self, select: &SyntaxNode) {
        // The index query belongs to the iterator, before any explicit select.
        self.iterator_dimension = None;
        if is_range(select) {
            self.ranges.push(self.indices);
        } else {
            self.indices += 1;
        }
        self.written.push_str(&compact(select));
    }

    /// Apply another receiver's selections to an already selected value.
    /// An iterator key is a new value whose dimension is counted on the array.
    fn append(&mut self, next: &Self) {
        if let Some(dimension) = next.index_dimension {
            self.index_dimension = Some(self.indices + dimension);
            self.indices = 0;
            self.ranges.clear();
        }
        self.ranges
            .extend(next.ranges.iter().map(|before| self.indices + before));
        self.indices += next.indices;
    }

    /// The key queried by `index` immediately after the iterator itself.
    fn iterator_index(&self, member: &str) -> Option<usize> {
        self.iterator_dimension.filter(|_| member == "index")
    }
}

/// The remainder of a result chain after a (possibly deferred) lookup.
#[derive(Clone)]
struct ResultTail {
    text: String,
    steps: Vec<ResultStep>,
    /// A dotted iterator path is one reference, even when its lookup is deferred.
    path_node: Option<SyntaxNode>,
    /// How many of the first steps are the names after a member a dotted
    /// path held for the specializations of a generic class: the ordinary
    /// walk recorded the reference of the whole path, so they add none and
    /// only tell what it resolves to. The steps after them are a chain that
    /// follows the path, each recorded as a chain's are.
    dotted: usize,
}

impl ResultTail {
    fn ends_at(&self, file: FileId, last: Use) -> bool {
        self.steps
            .last()
            .is_some_and(|step| Use::at(file, &step.segment.node) == last)
    }
}

#[derive(Clone)]
struct ResultStep {
    segment: Segment,
    /// The full member expression when this step was parsed as a MEMBER_EXPR.
    expression_range: Option<TextRange>,
    /// Restart the diagnostic spelling when parentheses enclose the preceding steps.
    parenthesized: Option<String>,
    /// The selects written on the receiver before this member.
    selects: ReceiverSelects,
    call: bool,
    written: String,
    arguments: Option<SyntaxNode>,
    filter: Option<(SyntaxNode, String)>,
    /// The `with` clause that is an inline constraint of a call of
    /// `randomize()` (§18.7), read once the receiver of the call is known.
    constraint: Option<SyntaxNode>,
}

/// A locator iterator denotes an element of the array supplying the method.
#[derive(Clone)]
pub(super) struct ArrayIterator {
    file: FileId,
    range: TextRange,
    /// Where the call is written.
    scope: ScopeId,
    name: String,
    receivers: Vec<ResultReceiver>,
    /// Zero-based dimension of the array on which the locator was invoked.
    dimension: usize,
}

impl ArrayIterator {
    /// The prefix denoting the iterator's element or its key, and the
    /// implicit selection of that value before any explicit selects.
    fn receiver_prefix(&self, path: &Path) -> (usize, ReceiverSelects) {
        // A selected element or a nested field named `index` uses ordinary
        // member lookup. Only the iterator itself supplies its index.
        if matches!(path.segments.as_slice(), [head, member, ..]
            if head.selects.is_empty() && member.text == "index")
        {
            (
                2,
                ReceiverSelects {
                    index_dimension: Some(self.dimension),
                    ..ReceiverSelects::default()
                },
            )
        } else {
            (
                1,
                ReceiverSelects {
                    indices: self.dimension + 1,
                    iterator_dimension: Some(self.dimension),
                    ..ReceiverSelects::default()
                },
            )
        }
    }
}

/// The object an inline constraint belongs to (IEEE 1800 §18.7): while the
/// constraint block of `randomize() with` is read, a name is searched in
/// the class of the object being randomized before the scope of the call,
/// `this` and `super` name that object and its base class, and `local::`
/// skips the class and searches the scope of the call.
#[derive(Clone)]
pub(super) struct InlineConstraint {
    file: FileId,
    /// The constraint block, in which the names are read this way.
    range: TextRange,
    /// Where the call is written.
    scope: ScopeId,
    /// The object being randomized, one per instance or specialization.
    receivers: Vec<ResultReceiver>,
    /// The selects written on the object before the call, `arr[0].randomize()`.
    selects: ReceiverSelects,
    /// The names of the identifier list, which alone are searched in the
    /// class (§18.7.1); `None` when none is written, when every name is.
    listed: Option<Vec<String>>,
}

/// The source of a pattern binding can differ between the instances reading
/// the same expression. A missing entry means the selector did not resolve there.
#[derive(Clone)]
pub(super) enum PatternValues {
    Shared(PatternValue),
    ByInstance(BTreeMap<InstanceId, PatternValue>),
}

impl PatternValues {
    fn at(&self, site: Option<InstanceId>) -> Option<&PatternValue> {
        match self {
            Self::Shared(value) => Some(value),
            Self::ByInstance(values) => values.get(&site?),
        }
    }

    fn select(&mut self, selects: &ReceiverSelects) {
        match self {
            Self::Shared(value) => value.selects.append(selects),
            Self::ByInstance(values) => {
                for value in values.values_mut() {
                    value.selects.append(selects);
                }
            }
        }
    }

    fn project(&self, mut f: impl FnMut(&PatternValue) -> Option<PatternValue>) -> Option<Self> {
        match self {
            Self::Shared(value) => f(value).map(Self::Shared),
            Self::ByInstance(values) => Some(Self::ByInstance(
                values
                    .iter()
                    .filter_map(|(&site, value)| Some((site, f(value)?)))
                    .collect(),
            )),
        }
    }
}

/// A pattern variable binds a value with its receiver's type arguments and
/// selections. Keep the declaration so lookup can still specialize a type
/// parameter and recognize a built-in type written directly on the variable.
#[derive(Clone, PartialEq)]
pub(super) struct PatternValue {
    source: PatternSource,
    bindings: ClassBindings,
    /// The handles whose types give `bindings` in each specialization, when
    /// they forward a type parameter of the class the match is written in.
    qualifier: Option<HandlePath>,
    /// The fields taken from a value whose type a type parameter gives, each
    /// after the selects written before it. They are looked up in each
    /// specialization (§8.25).
    fields: Vec<(ReceiverSelects, PatternField)>,
    /// The selects written after the last of `fields`.
    selects: ReceiverSelects,
}

/// What gives the type of a matched value.
#[derive(Clone, Copy, PartialEq)]
enum PatternSource {
    Declaration(SymbolId),
    /// The object `this` names, which has no declaration of its own (§8.11).
    Object(ScopeId),
}

/// A part of a structure or tagged union that a subpattern matches.
#[derive(Clone, PartialEq)]
pub(super) enum PatternField {
    Named(String),
    Position(usize),
}

impl PatternValue {
    pub(super) fn new(declaration: SymbolId, bindings: &[(SymbolId, ClassArgument)]) -> Self {
        Self::of(PatternSource::Declaration(declaration), bindings)
    }

    fn of(source: PatternSource, bindings: &[(SymbolId, ClassArgument)]) -> Self {
        Self {
            source,
            bindings: bindings.to_vec(),
            qualifier: None,
            fields: Vec::new(),
            selects: ReceiverSelects::default(),
        }
    }

    /// Read `field` of the value after the selects written so far.
    fn push_field(&mut self, field: PatternField) {
        let selects = std::mem::take(&mut self.selects);
        self.fields.push((selects, field));
    }
}

/// The type on which a member lookup operates. An iterator index has a type
/// of its own, independent of the declaration supplying the array.
#[derive(Default)]
struct ValueMembers {
    declaration: Option<SymbolId>,
    scope: Option<ScopeId>,
    bindings: ClassBindings,
    unpacked_rank: usize,
    packed_rank: usize,
    /// The virtual interface the type of the value is (§25.9), when it is
    /// one: its members are the components of its interface that the
    /// modport its type selects reaches (§25.5).
    virtual_interface: Option<VirtualInterface>,
    /// A pattern variable holds a copy of the matched value, so it has none
    /// of the methods that belong to the declaration of that value.
    copied: bool,
    /// The named or parameterized type the value is written with, read
    /// through its typedefs and what the type parameters are given, when
    /// `scope` holds no members for it. A type parameter given nothing here
    /// stays one, as its default need not be the type a design gives it.
    written: Option<TypeRef>,
}

/// Whether the modport `declaration` lets a name reach the interface member
/// `symbol` (IEEE 1800 §25.5): a net, a variable or a port shall be one of
/// its ports, a task or a function one it imports or exports, and a
/// clocking block one it names; any other member of the interface is
/// reached.
fn modport_reaches(declaration: &super::Modport, kind: &SymbolKind, name: &str) -> bool {
    match kind {
        SymbolKind::Net | SymbolKind::Var | SymbolKind::Port { .. } => {
            declaration.ports.contains_key(name)
        }
        SymbolKind::Function | SymbolKind::Task => declaration.subprograms.contains(name),
        SymbolKind::Clocking => declaration.clocking.contains(name),
        _ => true,
    }
}

impl ValueMembers {
    /// Whether a range select among the selects of a receiver selects bits
    /// of the element of this type: written after each unpacked and each
    /// packed dimension was indexed, it leaves a vector of those bits, which
    /// has no member (§11.5.1). A range select of a packed dimension selects
    /// a subarray and keeps the dimension.
    fn bits_selected(&self, ranges: &[usize]) -> bool {
        ranges
            .iter()
            .any(|&before| before >= self.unpacked_rank + self.packed_rank)
    }

    /// Consume element indices from the outside in. Slices retain their
    /// dimension, except for a select of the element's bits (§11.5.1).
    fn selected(mut self, selects: &ReceiverSelects) -> Self {
        if self.bits_selected(&selects.ranges)
            || selects.indices > self.unpacked_rank + self.packed_rank
        {
            return Self::default();
        }
        let packed = selects.indices.saturating_sub(self.unpacked_rank);
        self.unpacked_rank = self.unpacked_rank.saturating_sub(selects.indices);
        self.packed_rank -= packed;
        self
    }
}

/// Whether the type `node` writes before a name is the keyword of a built-in
/// type. `None` when it writes nothing before the name.
fn writes_built_in_type(node: &SyntaxNode) -> Option<bool> {
    let mut written = None;
    for child in node.children_with_tokens() {
        match child {
            child if child.is_trivia() || child.kind() == ATTRIBUTE => {}
            child if child.kind().is_data_type_keyword() => return Some(true),
            SyntaxElement::Node(ty) if ty.kind() == DATA_TYPE => {
                return Some(writes_built_in_type(&ty) == Some(true));
            }
            child if matches!(child.kind(), DECL_ITEM | PARAM_ASSIGN | NAME) => break,
            _ => written = Some(false),
        }
    }
    written
}

/// The last name of each path written on a left-hand side, including in
/// concatenations and assignment patterns (IEEE 1800 A.8.5).
fn assigned_names(root: &SyntaxNode) -> HashSet<TextRange> {
    root.descendants()
        .filter(|node| node.kind() == LVALUE)
        .flat_map(destination_paths)
        .filter_map(|path| path.child_nodes(PATH_NAME).last())
        .map(|name| name.text_range())
        .collect()
}

fn result_target(cursor: &Cursor) -> Option<Target> {
    match cursor {
        Cursor::Member(id) => Some(Target::Member(*id)),
        Cursor::CoverageOption(..) | Cursor::Builtin | Cursor::TriggerState => {
            Some(Target::Builtin)
        }
        _ => None,
    }
}

/// Where a hierarchical name has got to.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
enum Cursor {
    /// A declaration, including an instance with no node in the tree.
    Symbol(SymbolId),
    /// A modport carries the interface instance whose view it selects.
    Modport(SymbolId, Option<InstanceId>),
    /// A member of a value: a struct member, an enum name or a class member.
    Member(SymbolId),
    Scope(ScopeId, Option<InstanceId>),
    Instance(InstanceId),
    /// An instance array an interface declares, reached through a virtual
    /// interface, which denotes no one instance of the interface (IEEE 1800
    /// §25.9): the path indexes it and reads an element by its definition.
    Elements(SymbolId),
    /// The state `triggered` or `matched` reads of an event or a sequence:
    /// one bit, which has no member (IEEE 1800 §15.5.3, §16.13.5).
    TriggerState,
    /// A port of an interface, with the interface and the modport it names.
    /// `site` is the instance of the declaring element the port is read in;
    /// `binding` holds the view when generic_port has already resolved it.
    Interface {
        port: SymbolId,
        site: Option<InstanceId>,
        binding: Option<InterfaceBinding>,
    },
    Package(ElementId),
    Builtin,
    /// The `option` or the `type_option` structure of a covergroup, a
    /// coverpoint or a cross; the flag is set for `type_option` (IEEE 1800
    /// §19.7). Its members are those Tables 19-2 and 19-4 list at the level.
    CoverageOption(bool, ScopeKind),
}

/// The use of a path determines whether its last name is called, may
/// select a modport of a whole interface array (§25.3, §25.5), or is the
/// actual of an interface port, which shall not resolve through an arrayed
/// instance or a generate block (§25.3).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PathUse {
    Value,
    /// Preserve the final cursor and its specialization for an expression suffix.
    Receiver,
    Call,
    /// Keep the declaration and bindings of the array supplying a predicate.
    ArrayMethod,
    /// An operand or array dimension that may name either a type or a value.
    TypeQuery,
    /// An interface actual that may supply an array (to an array port or
    /// to an array of instances).
    ArrayActual,
    /// The actual of one interface port.
    InterfaceActual,
    /// The value of a parameter override of a use clause of a configuration,
    /// which shall not resolve through an arrayed instance or a generate
    /// block either (§33.4.3).
    ConfigValue,
}

impl PathUse {
    fn is_actual(self) -> bool {
        matches!(self, Self::ArrayActual | Self::InterfaceActual)
    }

    /// Whether a path with this use records the arrayed instance or the
    /// generate block it resolves through.
    fn records_through(self) -> bool {
        self.is_actual() || self == Self::ConfigValue
    }

    /// A path read in each instance of the element it is written in: one
    /// whose value supplies the receiver of a later expression, or a value
    /// a member is read through, as a type parameter of the element can
    /// give the type of that value in each instance (§6.20.3).
    fn retains_receiver(self) -> bool {
        matches!(
            self,
            Self::Value | Self::TypeQuery | Self::Receiver | Self::Call | Self::ArrayMethod
        )
    }
}

/// A missing index leaves a subarray. An excess index has no dimension to
/// select. An index out of range selects no element.
enum IndexProblem {
    Missing(String),
    Excess(super::TextRange, String),
    Range(super::TextRange, String),
    Outside(super::TextRange, String),
}

impl IndexProblem {
    fn diagnostic(&self, segment: &Segment) -> (super::TextRange, String) {
        match self {
            Self::Missing(message) => (segment.node.text_range(), message.clone()),
            Self::Excess(at, message) | Self::Range(at, message) | Self::Outside(at, message) => {
                (*at, message.clone())
            }
        }
    }
}

enum RangeEnds {
    /// Lowest endpoint first when both are known. A single known endpoint
    /// can prove a select invalid, but both are needed to count its elements.
    Bounds([IndexRead; 2]),
    InvalidWidth(super::TextRange, i128),
}

impl RangeEnds {
    fn size(&self) -> Option<u128> {
        let Self::Bounds([first, second]) = self else {
            return None;
        };
        Range::new(first.value()?, second.value()?).checked_len()
    }
}

/// What an instance select selects an element of (IEEE 1800 §23.6): an
/// instance array, whose legal index values are those of each dimension it
/// declares, or a loop generate block, whose are the values its genvar
/// assumed during elaboration (§27.4).
enum Selected {
    /// The lexical scope that declares the instance array and the instance
    /// it is declared in, with the dimensions the declaration writes.
    Array {
        declared: (InstanceId, ScopeId),
        dimensions: Vec<SyntaxNode>,
    },
    /// An array of interface ports and the instance the path reached, if it
    /// reached one: the port is declared in the element of the instance it
    /// is read in, with the dimensions the declaration writes.
    Port {
        port: SymbolId,
        instance: Option<InstanceId>,
    },
    /// The loop generate construct, its enclosing lexical scope, and the
    /// instance the path reached, if the path resolved to one.
    Loop {
        construct: super::TextRange,
        enclosing: ScopeId,
        instance: Option<InstanceId>,
    },
}

/// The legal index values of one dimension of an instance array, or of the
/// blocks of a loop generate block.
#[derive(Debug, PartialEq, Eq)]
enum Values {
    /// Every index from the lowest to the highest; a lowest above the
    /// highest is an array that declares no element.
    Between(i128, i128),
    /// The values the genvar assumed, in order; none when the loop ran no
    /// iteration.
    Assumed(Vec<i128>),
}

impl Values {
    fn contains(&self, value: i128) -> bool {
        match self {
            Self::Between(low, high) => *low <= value && value <= *high,
            Self::Assumed(values) => values.contains(&value),
        }
    }

    /// `its elements are indexed from 0 to 1`, or `its blocks are indexed
    /// 1, 3, 5`.
    fn describe(&self) -> String {
        fn span(low: i128, high: i128) -> String {
            if low == high {
                low.to_string()
            } else {
                format!("from {low} to {high}")
            }
        }
        match self {
            Self::Between(low, high) if low <= high => {
                format!("its elements are indexed {}", span(*low, *high))
            }
            Self::Between(..) => "the array declares no element".to_owned(),
            Self::Assumed(values) if values.is_empty() => "the loop ran no iteration".to_owned(),
            Self::Assumed(values) => {
                let contiguous = values
                    .windows(2)
                    .all(|pair| pair[0].checked_add(1) == Some(pair[1]));
                if contiguous {
                    let last = values[values.len() - 1];
                    format!("its blocks are indexed {}", span(values[0], last))
                } else {
                    let values: Vec<String> = values.iter().map(i128::to_string).collect();
                    format!("its blocks are indexed {}", values.join(", "))
                }
            }
        }
    }
}

/// An iteration of a loop generate block that an index of a hierarchical
/// name selected before a name the path reads on: what follows the block is
/// declared in that iteration (IEEE 1800 §23.6, §27.4).
#[derive(Clone)]
struct Iteration {
    /// The scope of the loop generate block.
    scope: ScopeId,
    /// The instance the path reached the block in.
    instance: Option<InstanceId>,
    /// The index that selected the iteration.
    index: SyntaxNode,
}

/// Where a hierarchical name is written: its scope, and each instance of
/// its element the name is read in.
#[derive(Clone, Copy)]
struct ReadIn<'a> {
    scope: ScopeId,
    sites: &'a [InstanceId],
    /// Each iteration of a loop generate block an earlier index of the path
    /// selected, in the order of the path: the declarations after it are
    /// those of that iteration, not of the one the name is written in.
    iterations: &'a [Iteration],
    /// Takes what each name of the path denotes, as far as it is read.
    trace: Option<&'a RefCell<Vec<Cursor>>>,
}

/// A diagnostic that some of the instances reading a hierarchical name
/// produced: what they said; where the name is read again to name them; the
/// instances, by their index among those that read the name; and those of
/// the group that said it first, in which it is read again.
struct Failure {
    reported: Vec<super::Diagnostic>,
    start: PathStart,
    covered: Vec<usize>,
    sites: Vec<InstanceId>,
}

/// What reading a path resolved to, and the diagnostics it reported.
type Reading = (Resolved, Vec<super::Diagnostic>);

/// A symbol found above the reader can take its type from the instance
/// that declares it (§6.20.3, §23.8). Keep that instance with the first
/// name so readers can share a lookup only when they found the same value.
type PathStart = (Cursor, Option<InstanceId>);

/// For each instance that reads a hierarchical name, where the upward
/// search of its first name got to (§23.8): each scope that has the name,
/// nearest first; none when no enclosing instance declares it.
type SiteStarts = Vec<(InstanceId, Vec<PathStart>)>;

/// The one place a first name got to.
fn one(cursor: Cursor) -> Vec<PathStart> {
    vec![(cursor, None)]
}

/// Where the first name of a hierarchical name got to.
#[derive(Clone, Debug)]
enum Head {
    /// One cursor, the same in every instance: the name is read where it is
    /// written, through `::`, or from `$root`.
    Lexical(Option<Cursor>),
    /// Read in each instance of the element the name is written in, by an
    /// upward search (§23.8) or through a generic interface port (§25.3.3):
    /// what each instance found, in the order of the instance tree.
    Each(SiteStarts),
    /// A lexical path read in several instances. Its target can vary with
    /// a port binding or with the value of an index.
    Downward(SiteStarts),
}

/// One port binding on the recursion stack. A cycle marks a single actual
/// so checking its instantiation produces one source-located diagnostic.
pub(super) struct ActiveConnection {
    key: (SymbolId, InstanceId),
    circular: bool,
}

/// What an instantiation connects to an interface port in one instance of
/// the element that declares it (IEEE 1800 §25.3). A connection is named or
/// at the position of the port in the header (§23.3.2).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Connection {
    /// An instance of an interface, a modport of one, or an interface port
    /// of the instantiating element; the modport when the connection names
    /// one.
    Interface(InterfaceBinding),
    /// Nothing is connected to the port: it is omitted, left open, or its
    /// positional connection is blank (§23.3.2.1). The port `port` of the
    /// instance `site` is the one nothing is connected to: this port, or
    /// the generic interface port of an enclosing instance that this port
    /// is connected on to.
    Open { port: SymbolId, site: InstanceId },
    /// The expression does not resolve; its own reference says so.
    Unresolved,
    /// The expression is wrong for the port.
    Wrong(Problem),
}

/// Why the expression connected to an interface port is wrong for it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Problem {
    /// The expression as written, or the implicit connection.
    written: String,
    /// Where it is written, or the select that is wrong.
    at: super::TextRange,
    kind: ProblemKind,
}

/// How the expression connected to an interface port is wrong for it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ProblemKind {
    /// It names what no interface port takes: what it names.
    NotAnInterface(String),
    Circular,
    /// What `indexed` says of an array connected without one single index
    /// per dimension.
    Unindexed(String),
    /// An implicit `.name` or `.*` connection to a generic interface port,
    /// which the standard allows none of (§25.3.3).
    Implicit,
    /// It names interface `ElementId` as an instance, a modport or an
    /// interface port, and the port declares another interface.
    OtherInterface(&'static str, ElementId),
    /// The port names a modport the interface it is connected to does not
    /// declare.
    NoModport(ElementId),
    /// The connection names a modport other than the one the port names; the
    /// two shall be identical (§25.5): the interface, the modport the port
    /// names and the modport the connection names.
    OtherModport {
        interface: ElementId,
        declared: String,
        named: String,
    },
    /// The expression is a hierarchical reference that resolves through
    /// what the string names: an arrayed instance or a generate block,
    /// which the actual of an interface port shall not (§25.3).
    Through(String),
    /// The expression has fewer or more dimensions than the array of
    /// interface ports it is connected to; the number that remain after
    /// its single indices.
    Dimensions(usize),
    /// The actual has neither the port's rank nor the rank required to
    /// distribute it across the array of instances (§23.3.3.5).
    DistributionRank {
        instance: SymbolId,
        actual: usize,
    },
    /// The leading actual dimensions must match the instance array.
    InstanceSize {
        instance: SymbolId,
        expected: Vec<u128>,
        actual: Vec<u128>,
    },
    /// A dimension of the expression has another size than the dimension
    /// of the array of interface ports it corresponds to (§23.3.3.5): the
    /// sizes of the port's dimensions and of the expression's.
    Size {
        port: Vec<u128>,
        actual: Vec<u128>,
        distributed_by: Option<SymbolId>,
    },
}

/// The interface view supplied by a connection. Its instance owns any ports
/// reached by descending through this view (§25.3, §25.3.3).
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct InterfaceBinding {
    interface: ElementId,
    modport: Option<String>,
    instance: Option<InstanceId>,
}

/// What the expression connected to an interface port denotes.
struct Denoted {
    binding: InterfaceBinding,
    /// Whether it is an instance, a modport or an interface port.
    what: &'static str,
    /// Where it lets a hierarchical name go, for the index an array needs.
    cursor: Cursor,
}

/// A virtual interface type (IEEE 1800 §25.9): the interface a variable
/// represents an instance of, and the modport its type selects, which is
/// part of its type and restricts the members reached through it (§25.5).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct VirtualInterface {
    pub interface: ElementId,
    pub modport: Option<String>,
}

/// What a name denotes in the interface a virtual interface is of.
enum VirtualMember {
    /// A member the modport its type selects reaches, or an alias the
    /// modport declares, or an instance the interface declares, read by
    /// its definition.
    Found(Cursor),
    /// A member the interface declares that the modport does not reach.
    Hidden,
}

/// A name between the first and the last of a hierarchical reference
/// through which the reference reaches an interface: an arrayed instance
/// or a generate block, which the actual of an interface port shall not
/// resolve through (IEEE 1800 §25.3).
#[derive(Debug, PartialEq, Eq)]
struct Through {
    /// `the arrayed instance `h`` or `the generate block `g``.
    what: String,
    /// The name as written, its indices included.
    at: super::TextRange,
}

/// An interface array on the path of the actual of an interface port: how
/// many unpacked dimensions it has, how many of them the single indices
/// written after its name select, and its range selects, each of which
/// keeps its dimension. An array port takes an actual with as many
/// dimensions as it declares (§23.3.3.5).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Array {
    rank: usize,
    selected: usize,
    ranges: Vec<SyntaxNode>,
}

impl Array {
    /// The dimensions that remain after the single indices.
    fn remaining(&self) -> usize {
        self.rank.saturating_sub(self.selected)
    }
}

/// Where the actual of an interface port is read and connected: the instance
/// the expression's path was read in, the instance whose port it connects,
/// and the scope, in the instance above it, that the connection is written
/// in.
#[derive(Clone, Copy)]
struct At {
    read_in: Option<InstanceId>,
    site: InstanceId,
    scope: ScopeId,
}

/// The bounds of an unpacked dimension of a fixed-size array, `[size]` or
/// `[left:right]` (IEEE 1800 §7.6, A.2.5), as the scope `scope` of the
/// elaboration plan reads its constant expressions: `size` alone, or `left`
/// and `right`. `None` for a dynamic, an associative or a queue dimension,
/// and for a bound with no integer in the resolver's signed 128-bit range.
/// A known bound outside the design's signed 64-bit range still contributes
/// to the size and index checks here. Elaboration reports it at the declaration.
fn dimension_bounds(
    plan: &crate::elab::plan::Plan,
    scope: crate::elab::plan::ScopeId,
    dimension: &SyntaxNode,
) -> Option<(i128, Option<i128>)> {
    if dimension
        .children_with_tokens()
        .any(|child| matches!(child.kind(), DOLLAR | STAR))
    {
        return None;
    }
    let mut bounds = ast::exprs(dimension);
    let left = plan.constant_index(scope, &bounds.next()?).value()?;
    let Some(right) = bounds.next() else {
        // A nonpositive size declares no legal index. Elaboration diagnoses
        // the declaration itself. Keep its empty extent for comparisons.
        return Some((left.max(0), None));
    };
    let range = bounds.next().is_none()
        && dimension
            .children_with_tokens()
            .any(|child| child.kind() == COLON);
    if !range {
        return None;
    }
    let right = plan.constant_index(scope, &right).value()?;
    Some((left, Some(right)))
}

/// The size of an unpacked dimension of a fixed-size array, `[size]` or
/// `[left:right]` (IEEE 1800 §7.6, A.2.5), as the scope `scope` of the
/// elaboration plan reads its constant expressions. `None` for a dynamic, an
/// associative or a queue dimension, or an unknown or unrepresentable size.
fn dimension_size(
    plan: &crate::elab::plan::Plan,
    scope: crate::elab::plan::ScopeId,
    dimension: &SyntaxNode,
) -> Option<u128> {
    match dimension_bounds(plan, scope, dimension)? {
        (size, None) => u128::try_from(size).ok(),
        (left, Some(right)) => Range::new(left, right).checked_len(),
    }
}

/// The lowest and the highest index of an unpacked dimension of a fixed-size
/// array, `[size]` or `[left:right]` (IEEE 1800 §7.6, A.2.5), as the scope
/// `scope` of the elaboration plan reads its constant expressions. `None`
/// where [`dimension_bounds`] gives none.
fn dimension_range(
    plan: &crate::elab::plan::Plan,
    scope: crate::elab::plan::ScopeId,
    dimension: &SyntaxNode,
) -> Option<(i128, i128)> {
    match dimension_bounds(plan, scope, dimension)? {
        (size, None) => Some((0, size.checked_sub(1)?)),
        (left, Some(right)) => Some((left.min(right), left.max(right))),
    }
}

/// `2 elements`, `2x3 instances`: the size of each array dimension.
fn shape(sizes: &[u128], unit: &str) -> String {
    let sizes: Vec<_> = sizes.iter().map(u128::to_string).collect();
    let sizes = sizes.join("x");
    if sizes == "1" {
        format!("1 {unit}")
    } else {
        format!("{sizes} {unit}s")
    }
}

/// Whether `other` is `scope` itself or one of the scopes of the plan that
/// enclose it.
fn within(
    plan: &crate::elab::plan::Plan,
    scope: crate::elab::plan::ScopeId,
    other: crate::elab::plan::ScopeId,
) -> bool {
    std::iter::successors(Some(scope), |&id| plan.scopes[id].parent).any(|id| id == other)
}

/// The scopes of the elaboration plan that give a constant expression its
/// value at a connection to an array of interface ports: where the port's
/// dimensions are written, where the connection is, and where the dimensions
/// of the actual are declared.
struct Scopes {
    port: Vec<crate::elab::plan::ScopeId>,
    connection: Vec<crate::elab::plan::ScopeId>,
    declared: Vec<crate::elab::plan::ScopeId>,
}

impl Scopes {
    /// The declaration reached from this connection. When elaboration repeats
    /// the declaration, the matching copy shares the innermost enclosing
    /// instance or generate iteration with the connection.
    fn declaration_at(
        &self,
        plan: &crate::elab::plan::Plan,
        connection: crate::elab::plan::ScopeId,
    ) -> Option<crate::elab::plan::ScopeId> {
        if let [only] = self.declared.as_slice() {
            return Some(*only);
        }
        for ancestor in std::iter::successors(Some(connection), |&id| plan.scopes[id].parent) {
            let mut candidates = self
                .declared
                .iter()
                .copied()
                .filter(|&id| within(plan, id, ancestor));
            if let Some(scope) = candidates.next() {
                return candidates.next().is_none().then_some(scope);
            }
        }
        None
    }
}

/// The generate scopes of the plan below the scopes `under`, reached through
/// generate scopes only, whose construct stands at `construct`: the block a
/// conditional took there, or the iterations of a loop. A loop that is the
/// branch of a conditional has a scope for the branch and one per iteration,
/// all from the construct's node (IEEE 1800 clause 27).
fn nested_blocks(
    plan: &crate::elab::plan::Plan,
    under: &[crate::elab::plan::ScopeId],
    construct: super::TextRange,
) -> Vec<crate::elab::plan::ScopeId> {
    let mut found = Vec::new();
    let mut stack = under.to_vec();
    while let Some(id) = stack.pop() {
        for &child in &plan.scopes[id].children {
            if !matches!(
                plan.scopes[child].kind,
                crate::elab::plan::ScopeKind::Generate { .. }
            ) {
                continue;
            }
            if plan.scopes[child]
                .node
                .as_ref()
                .is_some_and(|node| node.text_range() == construct)
            {
                found.push(child);
            }
            stack.push(child);
        }
    }
    found
}

/// What a path resolved to.
struct Resolved {
    target: Option<Target>,
    instance: Option<InstanceId>,
    sites: Vec<Site>,
    /// The receiver of a suffix: a callee, a parenthesized name or an iterator’s array at each site.
    calls: Vec<ResultReceiver>,
    /// For the actual of an interface port, the first name the path
    /// resolves through that is an arrayed instance or a generate block
    /// (§25.3).
    through: Option<Through>,
    /// The last interface array the path reaches: the dimensions of the
    /// actual of an interface port (§25.3).
    array: Option<Array>,
    /// What the specialization written before the last `::` gives the
    /// parameters of its class (§8.25.1): the bindings a typedef or a
    /// static property read through `C#(D)::` is declared against.
    scope_arguments: ClassBindings,
    /// A path that did not resolve after it reached a value past its
    /// first name, after which the upward search takes no further step
    /// wherever the path fails (§23.8).
    stopped: bool,
}

impl Resolved {
    fn single(target: Option<Target>, instance: Option<InstanceId>) -> Self {
        Self {
            target,
            instance,
            sites: Vec::new(),
            calls: Vec::new(),
            through: None,
            array: None,
            scope_arguments: Vec::new(),
            stopped: false,
        }
    }

    /// A lexical reference needs site records only when its targets differ.
    fn compact_sites(mut self) -> Self {
        compact_lexical_sites(&mut self.sites, self.target);
        self
    }
}

fn compact_lexical_sites(sites: &mut Vec<Site>, target: Option<Target>) {
    if sites.iter().all(|site| site.target == target) {
        sites.clear();
    }
}

/// What the `extends` clause of a class names (IEEE 1800 §8.26).
enum Base {
    /// The base class, and the name it is written with.
    Class(SymbolId, ElementId),
    /// The typedef named in the clause (§6.18), the class it denotes and
    /// the arguments its declaration gives the class.
    Typedef(SymbolId, ElementId, ClassBindings),
}

/// What a class that implements an interface class lacks for one of its
/// pure virtual methods (IEEE 1800 §8.26, §8.26.7).
#[derive(Clone, Copy)]
enum Lack {
    /// No method of the name in the class or in a base class.
    Missing,
    /// A method of the name that is not virtual: an inherited one provides
    /// no implementation (§8.26.2), and the keyword `virtual` shall be used
    /// unless the virtual method is inherited.
    NotVirtual,
    /// The method is a `pure` prototype, in a class that is not virtual.
    Pure,
    /// A virtual class has neither a prototype nor an implementation.
    Neither,
}

/// What a name is where it is read.
enum Read {
    /// The same in every instance that reads it, and no name a `bind`
    /// directive introduces.
    Shared(Result<SymbolId, Miss>),
    /// What it is in each instance that reads it, where a directive
    /// introduces the name in one of them (IEEE 1800 §23.11).
    Each(Vec<(InstanceId, Result<SymbolId, Miss>)>),
}

/// The instances that do not find a name, each with the reason.
fn missing_reads(found: &[(InstanceId, Result<SymbolId, Miss>)]) -> Vec<(InstanceId, Miss)> {
    found
        .iter()
        .filter_map(|(reader, read)| Some((*reader, read.as_ref().err()?.clone())))
        .collect()
}

struct Tables<'a> {
    scopes: &'a [Scope],
    elements: &'a [DesignElement],
    symbols: &'a [Symbol],
    /// Whether lookup is reading the actual ports or parameters of a bind
    /// instantiation from the target (IEEE 1800 §23.11).
    hide_unit: bool,
    /// For a name read in one instance, the names on its scope chain that
    /// `bind` directives introduce, each with the declaration that instance
    /// has, if any (§23.11).
    bound: &'a [(SymbolId, Option<SymbolId>)],
}

impl Tables<'_> {
    /// What `scope` itself declares as `name`, in the instance it is read in.
    fn declared(&self, scope: ScopeId, name: &str) -> Option<SymbolId> {
        let &symbol = self.scopes[scope].symbols.get(name)?;
        match self.bound.iter().find(|(shared, _)| *shared == symbol) {
            Some(&(_, declaration)) => declaration,
            None => Some(symbol),
        }
    }

    /// A member of a class, its base classes included.
    fn class_member(&self, element: ElementId, name: &str) -> Option<SymbolId> {
        self.scopes[self.elements[element].scope]
            .symbols
            .get(name)
            .copied()
            .or_else(|| self.inherited_class_member(element, name))
    }

    /// Search each base and its ancestors before moving to the next base
    /// (§8.26). Skip the starting class even if an invalid cycle reaches it.
    fn inherited_class_member(&self, element: ElementId, name: &str) -> Option<SymbolId> {
        let mut pending: Vec<_> = self.elements[element].bases().rev().collect();
        let mut seen = BTreeSet::new();
        while let Some(base) = pending.pop() {
            if base == element || !seen.insert(base) {
                continue;
            }
            let class = &self.elements[base];
            if let Some(&symbol) = self.scopes[class.scope].symbols.get(name) {
                return Some(symbol);
            }
            pending.extend(class.bases().rev());
        }
        None
    }
}

/// The class a symbol names, when it names a class.
fn class_named(t: &Tables, symbol: Option<SymbolId>) -> Option<ElementId> {
    symbol
        .and_then(|symbol| match t.symbols[symbol].kind {
            SymbolKind::Element(element) => Some(element),
            _ => None,
        })
        .filter(|&element| t.elements[element].kind == ElementKind::Class)
}

/// Whether the declaration of `symbol`, in the names `scope` holds, is
/// visible to a name used at `used`. A net or a variable is declared before
/// it is used (IEEE 1800 §6.5). In the compilation unit, only a task or a
/// function and a name of a global name space may be defined after the
/// reference (§3.12.1, §13.7, §23.3.2); `$unit::` does not change that. A
/// symbol declared in another scope, which an import brings in, is visible
/// where the import is.
fn declared_before(t: &Tables, scope: ScopeId, symbol: SymbolId, used: Option<Use>) -> bool {
    let Some(used) = used else {
        return true;
    };
    // A net a `bind` directive declares is at the very end of its target
    // scope, wherever the directive is written (§23.11).
    if t.scopes[scope].bound_nets.contains(&symbol) {
        return false;
    }
    let declaration = &t.symbols[symbol];
    if let Some((file, node)) = t.scopes[scope].explicit_import_sites.get(&declaration.name) {
        return used.follows(*file, node);
    }
    // A type is declared from its first forward typedef on (§6.18, §8.27).
    let (declared_file, declared_node) = declaration.declared_from();
    if declaration.scope != scope || used.follows(declared_file, declared_node) {
        return true;
    }
    let global = |element: ElementId| {
        t.elements[element].kind.is_instantiated()
            || matches!(
                t.elements[element].kind,
                ElementKind::Package | ElementKind::Primitive | ElementKind::Config
            )
    };
    let ordered = match &declaration.kind {
        SymbolKind::Net
        | SymbolKind::Var
        | SymbolKind::Port { .. }
        | SymbolKind::Imported { .. } => true,
        SymbolKind::Function | SymbolKind::Task => false,
        SymbolKind::Element(element) if t.scopes[scope].kind == ScopeKind::Unit => {
            !global(*element)
        }
        // A local class or checker can hide a wildcard name only once it
        // has been declared (§26.3).
        SymbolKind::Element(element)
            if matches!(
                t.elements[*element].kind,
                ElementKind::Class | ElementKind::Checker
            ) =>
        {
            t.scopes[scope].wildcard_imports.iter().any(|import| {
                wildcard_candidate(t, import, &declaration.name, Some(used)).is_some()
            })
        }
        _ if t.scopes[scope].kind == ScopeKind::Unit => true,
        // §26.3 searches for a locally visible declaration at the reference.
        // A later parameter or type cannot hide an available wildcard name.
        // In the absence of a matching import, retain ordinary forward lookup.
        SymbolKind::Param { .. }
        | SymbolKind::TypeParam { .. }
        | SymbolKind::Typedef { .. }
        | SymbolKind::EnumLiteral
        | SymbolKind::Event
        | SymbolKind::Specparam
        | SymbolKind::Nettype
        | SymbolKind::Genvar => t.scopes[scope]
            .wildcard_imports
            .iter()
            .any(|import| wildcard_candidate(t, import, &declaration.name, Some(used)).is_some()),
        _ => false,
    };
    !ordered
}

fn wildcard_candidate(
    t: &Tables,
    import: &WildcardImport,
    name: &str,
    used: Option<Use>,
) -> Option<(ElementId, SymbolId)> {
    if used.is_some_and(|used| !used.follows(import.file, &import.node)) {
        return None;
    }
    let package = import.package?;
    Some((package, exported(t, package, name)?))
}

/// The immediate packages through which this scope imported the same symbol.
struct WildcardBinding {
    scope: ScopeId,
    packages: Vec<ElementId>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ActiveWildcard {
    symbol: SymbolId,
    package: ElementId,
    reference: Use,
    /// A named export can appear before the import that makes it visible.
    visible_from: Use,
}

/// Finds the simple name `name` as seen from `start`: each scope up to
/// `$unit`, its declarations, then its wildcard imports (§23.8). A
/// declaration that follows the use is not visible to it (§6.5, §23.7), so
/// the search goes on; when nothing else is found, the name that was passed
/// is what the miss reports.
fn lookup(
    t: &Tables,
    start: ScopeId,
    name: &str,
    used: Option<Use>,
) -> Result<(SymbolId, Option<WildcardBinding>), Miss> {
    lookup_with_net_scope(t, start, name, used, None)
}

/// At an implicit-net position (§6.10), only previous declarations in
/// scopes enclosing `net_scope` can prevent a net. Skip a later declaration
/// even of a kind normally visible throughout its scope, but still search
/// the wildcard imports of that scope (§26.3).
fn lookup_with_net_scope(
    t: &Tables,
    start: ScopeId,
    name: &str,
    used: Option<Use>,
    net_scope: Option<ScopeId>,
) -> Result<(SymbolId, Option<WildcardBinding>), Miss> {
    let mut scope = Some(start);
    let mut enclosing = false;
    let mut later = None;
    while let Some(id) = scope {
        let current = &t.scopes[id];
        if t.hide_unit && current.kind == ScopeKind::Unit {
            break;
        }
        let active = current
            .active_wildcards
            .get(name)
            .filter(|active| used.is_none_or(|used| used >= active.visible_from));
        if let Some(symbol) = t.declared(id, name) {
            let explicit = current.explicit_import_sites.contains_key(name)
                || matches!(t.symbols[symbol].kind, SymbolKind::Imported { .. });
            let visible = if enclosing && !explicit {
                let (file, node) = t.symbols[symbol].declared_from();
                used.is_none_or(|at| at.follows(file, node))
                    && !current.bound_nets.contains(&symbol)
            } else {
                declared_before(t, id, symbol, used)
            };
            if visible && !(explicit && active.is_some()) {
                return Ok((symbol, None));
            }
            if !explicit && !enclosing {
                later = later.or(Some(symbol));
            }
        }
        // Inherited declarations are visible before the search reaches
        // the enclosing scope (§8.15, §8.26).
        if let Some(member) = current
            .element
            .and_then(|element| t.inherited_class_member(element, name))
        {
            return Ok((member, None));
        }
        if let Some(active) = active {
            return Ok((active.symbol, None));
        }
        let mut found: Vec<(ElementId, SymbolId)> = Vec::new();
        for import in &current.wildcard_imports {
            if let Some(candidate) = wildcard_candidate(t, import, name, used) {
                if !found.contains(&candidate) {
                    found.push(candidate);
                }
            }
        }
        if let Some(&(_, symbol)) = found.first() {
            let unambiguous = found.iter().all(|&(_, candidate)| candidate == symbol);
            let packages = found.into_iter().map(|(package, _)| package).collect();
            if unambiguous {
                return Ok((
                    symbol,
                    Some(WildcardBinding {
                        scope: id,
                        packages,
                    }),
                ));
            }
            return Err(Miss::Ambiguous(packages));
        }
        enclosing |= net_scope == Some(id);
        scope = t.scopes[id].parent;
    }
    Err(match later {
        Some(symbol) => Miss::DeclaredLater(symbol),
        None => Miss::NotFound,
    })
}

/// The original declaration published by a package (§26.6).
fn exported(t: &Tables, package: ElementId, name: &str) -> Option<SymbolId> {
    let package = &t.elements[package];
    // A successfully re-exported name keeps its origin even if a later,
    // conflicting local declaration is present during error recovery.
    if let Some(&symbol) = package.reexports.get(name) {
        return Some(symbol);
    }
    t.scopes[package.scope]
        .symbols
        .get(name)
        .copied()
        .filter(|&id| {
            t.symbols[id].scope == package.scope
                && !matches!(t.symbols[id].kind, SymbolKind::Imported { .. })
        })
}

/// Why a name that a `bind` directive writes for its target and that
/// nothing declares does not resolve (IEEE 1800 §23.11).
const BIND_TARGET: &str = "a bind shall name a target scope, a module or an interface, or a target instance, an instance of a module or an interface visible from the directive (§23.11)";

/// `a` or `an`, for a kind named without its article.
fn article(kind: &str) -> String {
    if kind.starts_with(['a', 'e', 'i', 'o', 'u']) {
        format!("an {kind}")
    } else {
        format!("a {kind}")
    }
}

fn join(names: &[&str]) -> String {
    match names.len() {
        0 => String::new(),
        1 => format!("`{}`", names[0]),
        2 => format!("`{}` and `{}`", names[0], names[1]),
        _ => format!(
            "{} and `{}`",
            names[..names.len() - 1]
                .iter()
                .map(|name| format!("`{name}`"))
                .collect::<Vec<_>>()
                .join(", "),
            names[names.len() - 1]
        ),
    }
}

/// The library every cell of a compilation is in, as iapyx reads no
/// library map file (IEEE 1800 §33.3.1).
const WORK: &str = "work";

/// One name of a cell reference of a configuration (A.1.5): an identifier,
/// or the `*` the parser reads in its place.
struct CellName {
    /// The identifier key or `*`.
    text: String,
    /// The `NAME` node; `None` for `*`.
    node: Option<SyntaxNode>,
    range: TextRange,
}

/// What a clause of a configuration selects (§33.4.1.3, §33.4.1.4): the cell
/// an instance or a cell clause is about, and the scopes the names of its
/// overrides are resolved starting in: for an instance, the scope it is
/// declared in; for a cell, the declaring scope of each instance it
/// selects (§33.4.3).
#[derive(Default)]
struct Selection<'a> {
    cell: Option<ElementId>,
    parents: Vec<ScopeId>,
    // A potentially selected instance is under a generate branch whose
    // activity the static hierarchy cannot establish.
    unknown_generate: Option<ScopeId>,
    tops: &'a [ElementId],
    bindings: Option<&'a ConfigBindings>,
}

/// The declared hierarchy at this occurrence, as long as the configuration
/// has kept its definition and parameter assignments.
#[derive(Clone, Copy)]
enum ConfigSite<'a> {
    Static(InstanceId),
    Planned(&'a ActiveBody),
}

/// Instance clauses indexed by their path from a design top. A rule may keep
/// the declared cell (e.g. `liblist work`) and still supersede a cell clause.
#[derive(Clone, Default)]
struct InstanceRules {
    selected: bool,
    bound: Option<ElementId>,
    parameters: bool,
    children: BTreeMap<String, InstanceRules>,
}

#[derive(Clone, Default)]
struct ConfigBindings {
    instances: InstanceRules,
    cells: BTreeMap<ElementId, ElementId>,
    cell_parameters: BTreeSet<ElementId>,
}

impl ConfigBindings {
    /// The definition to enter at this instance (§33.4.1, §33.4.2).
    fn effective(&self, declared: ElementId, path: Option<&InstanceRules>) -> ElementId {
        match path {
            Some(rule) if rule.selected => rule.bound.unwrap_or(declared),
            _ => self.cells.get(&declared).copied().unwrap_or(declared),
        }
    }

    fn overrides_parameters(&self, declared: ElementId, path: Option<&InstanceRules>) -> bool {
        match path {
            Some(rule) if rule.selected => rule.parameters,
            _ => self.cell_parameters.contains(&declared),
        }
    }

    /// The instance clause that selects the instance at `path`, the names
    /// from its top-level instance to it (§33.4.1.3).
    fn rule(&self, path: Option<&[String]>) -> Option<&InstanceRules> {
        path?
            .iter()
            .try_fold(&self.instances, |rules, name| rules.children.get(name))
    }
}

/// An instance a hierarchical identifier in the value of an override has
/// entered, whose members are read in a definition the static instance tree
/// was not built from (IEEE 1800 §33.4.1).
#[derive(Clone)]
struct Entered {
    /// The definition the configuration gives the instance.
    definition: ElementId,
    /// The configuration binds the instance to another definition than the
    /// one it is declared with.
    rebound: bool,
    /// The names of the occurrence from its top-level instance; `None` when
    /// no instance clause can select it.
    path: Option<Vec<String>>,
}

/// The configuration a hierarchical identifier in the value of an override
/// is resolved through, while it is (IEEE 1800 §33.4.1): its rules and the
/// top-level cells of its design statement. An instance below another
/// top-level cell keeps the declared hierarchy. The rules are a copy of
/// those `resolve_configs` builds, as the walk that reads them takes
/// `&mut self`.
pub(super) struct ConfigLens {
    bindings: ConfigBindings,
    tops: Vec<ElementId>,
    /// The instance the identifier entered last below a definition the
    /// configuration changed. It has no instance in the static instance
    /// tree, so its declaration says where the identifier got to.
    entered: Option<(SymbolId, Entered)>,
}

/// Whether `node` is a literal, a signed number included: the sign is one
/// operator on a number, so `- -1`, which applies two, is not (§33.4.3).
fn is_literal(node: &SyntaxNode) -> bool {
    match ast::expr_kind(node.clone()) {
        Some(ast::ExprKind::Number(_)) => true,
        Some(ast::ExprKind::Unary(unary)) => {
            matches!(unary.op(), Some("-" | "+"))
                && unary.operand().is_some_and(|operand| {
                    matches!(ast::expr_kind(operand), Some(ast::ExprKind::Number(_)))
                })
        }
        Some(_) => false,
        None => ast::first_expr(node).is_some_and(|expr| expr.string().is_some()),
    }
}

/// The names of a `CELL_REF` of a configuration, `library.cell` or
/// `top.a1.u`, in order.
fn cell_names(cell: &SyntaxNode) -> Vec<CellName> {
    let mut names = Vec::new();
    for element in cell.children_with_tokens() {
        match element {
            SyntaxElement::Node(node) if node.kind() == NAME => {
                if let Some(text) = path::identifier(&node) {
                    names.push(CellName {
                        range: node.text_range(),
                        node: Some(node),
                        text,
                    });
                }
            }
            SyntaxElement::Token(token) if token.kind() == STAR => names.push(CellName {
                text: "*".to_owned(),
                node: None,
                range: token.text_range(),
            }),
            _ => {}
        }
    }
    names
}

impl CellName {
    /// The names as written, joined by `.`.
    fn path(names: &[Self]) -> String {
        names
            .iter()
            .map(|name| name.text.as_str())
            .collect::<Vec<_>>()
            .join(".")
    }
}

/// Where the keyword `kind` is written directly in `node`, or where `node`
/// itself is when it has no such token.
fn keyword(node: &SyntaxNode, kind: iapyx_syntax::SyntaxKind) -> TextRange {
    node.children_with_tokens()
        .filter_map(|element| element.into_token())
        .find(|token| token.kind() == kind)
        .map_or_else(|| node.text_range(), |token| token.text_range())
}

/// Whether a design statement may name the element as a top of the design:
/// a module, an interface or a program (IEEE 1800 §23.3.1, §33.4.1.1).
fn is_top(kind: ElementKind) -> bool {
    matches!(
        kind,
        ElementKind::Module
            | ElementKind::Macromodule
            | ElementKind::Interface
            | ElementKind::Program
    )
}

/// Whether a cell clause selects the instances of the element: a module, a
/// primitive, an interface or a program (IEEE 1800 §33.4, §33.4.1.4).
fn is_selectable(kind: ElementKind) -> bool {
    is_top(kind) || matches!(kind, ElementKind::Primitive)
}

/// Whether a use clause binds instances to the element: what a cell clause
/// selects, or a configuration an instance is bound to (IEEE 1800 §33.4,
/// §33.4.1.6, §33.4.2).
fn is_bindable(kind: ElementKind) -> bool {
    is_selectable(kind) || matches!(kind, ElementKind::Config)
}

/// `1 dimension`, `2 dimensions`.
fn dimensions(count: usize) -> String {
    if count == 1 {
        "1 dimension".to_owned()
    } else {
        format!("{count} dimensions")
    }
}

/// The package and the name an import or an export item writes.
fn import_parts(item: &SyntaxNode) -> (Option<String>, Option<String>, bool) {
    let mut paths = item.child_nodes(PATH_EXPR);
    let package = paths
        .next()
        .and_then(|path| path.child_node(PATH_NAME))
        .and_then(|name| path::identifier(&name));
    let rest = paths
        .next()
        .and_then(|path| path.child_node(PATH_NAME))
        .and_then(|name| path::identifier(&name));
    let wildcard = item.descendant_tokens().any(|token| token.kind() == STAR);
    (package, rest, wildcard)
}

/// The simple names the left of a continuous assignment assigns to: the
/// name `written` is, and each one among the operands of a concatenation,
/// a stream or an assignment pattern (IEEE 1800 §6.10, §10.9, §11.4.14.3).
/// The index of a select and the slice size of a stream are constants
/// there (§10.3.1, §11.4.14.2), which no net is.
pub(crate) fn assigned_net_names(written: &SyntaxNode, names: &mut Vec<SyntaxNode>) {
    match ast::expr_kind(written.clone()) {
        Some(ast::ExprKind::Path(path)) => names.push(path.syntax().clone()),
        Some(ast::ExprKind::TypedPattern(typed)) => {
            if let Some(pattern) = typed.pattern() {
                assigned_net_names(pattern.syntax(), names);
            }
        }
        Some(ast::ExprKind::Pattern(pattern)) => {
            for member in pattern.values() {
                assigned_net_names(&member, names);
            }
        }
        Some(ast::ExprKind::Paren(paren)) => {
            if let Some(inner) = paren.inner() {
                assigned_net_names(&inner, names);
            }
        }
        Some(ast::ExprKind::Concat(concat)) => {
            for operand in concat.operands() {
                assigned_net_names(&operand, names);
            }
        }
        Some(ast::ExprKind::Streaming(stream)) => {
            for streamed in scalars_streamed(&stream) {
                assigned_net_names(&streamed, names);
            }
        }
        _ => {}
    }
}

/// The expressions of `stream` that a scalar may be: a `with` range selects
/// from an array (IEEE 1800 §11.4.14.4), which no implicit net is.
fn scalars_streamed(stream: &ast::StreamConcat) -> Vec<SyntaxNode> {
    let mut streamed: Vec<SyntaxNode> = Vec::new();
    for node in stream.expressions() {
        if node.kind() == WITH_CLAUSE {
            streamed.pop();
        } else {
            streamed.push(node);
        }
    }
    streamed
}

/// What a port connection connects: the nodes of its expression, or of the
/// event or the sequence a checker instance may connect to a formal (IEEE
/// 1800 §17.3).
fn connected(connection: &ast::PortConnection) -> impl Iterator<Item = SyntaxNode> {
    let connection = connection.syntax();
    connection
        .child_node(ARG_LIST)
        .and_then(|list| list.child_node(ARG))
        .unwrap_or_else(|| connection.clone())
        .children()
        .filter(|child| !matches!(child.kind(), NAME | ATTRIBUTE | ARG_LIST))
}

/// The expressions of all the connections, in declaration order.
fn connection_values(instantiation: &SyntaxNode) -> impl Iterator<Item = SyntaxNode> + '_ {
    instantiation
        .child_nodes(INSTANCE)
        .filter_map(|instance| ast::Instance::from_syntax(instance).connections())
        .flat_map(|connections| connections.connections())
        .flat_map(|connection| connected(&connection))
}

/// The name `path` writes when it can be that of an implicit net: one
/// identifier, neither a system name nor a keyword, with no select.
fn simple_name(path: &SyntaxNode) -> Option<String> {
    let parsed = path::parse(path);
    let [name] = parsed.segments.as_slice() else {
        return None;
    };
    (!name.system && name.keyword.is_none() && name.selects.is_empty()).then(|| name.text.clone())
}

/// What the files say of implicit nets (IEEE 1800 §6.10) before any is
/// declared.
struct ImplicitNetRules {
    /// The `default_nettype` history of each file.
    defaults: Vec<NetTypeHistory>,
    /// The scope each construct is the scope of.
    owners: HashMap<(FileId, TextRange), ScopeId>,
    /// The body of the module or the interface each instance and each
    /// interface port names.
    bodies: HashMap<SymbolId, ScopeId>,
}

struct MethodArgument {
    name: String,
    direction: &'static str,
    default: Option<SyntaxNode>,
    /// The type, when the header and its scope determine it.
    data_type: Option<method_types::Written>,
}

/// The named arguments of the subroutine `node`, their types unread.
fn method_arguments(node: &SyntaxNode) -> Vec<MethodArgument> {
    arguments_of(node, None)
}

/// The named arguments of a subroutine with the types its header declares.
fn typed_arguments(subroutine: &method_types::Subroutine<'_>) -> Vec<MethodArgument> {
    arguments_of(subroutine.node(), Some(subroutine))
}

fn arguments_of(
    node: &SyntaxNode,
    typed: Option<&method_types::Subroutine<'_>>,
) -> Vec<MethodArgument> {
    let mut arguments = Vec::new();
    let mut direction = "input";
    // A port that writes nothing before its name takes the type of the one
    // before it (§13.3).
    let mut inherited = None;
    for list in node
        .children()
        .filter(|n| matches!(n.kind(), ARG_LIST | BLOCK_ITEM))
    {
        let ports = list.child_nodes(TF_PORT).map(ast::TfPort::from_syntax);
        for (index, port) in ports.enumerate() {
            let explicit = port.direction().and_then(Direction::parse);
            // In a body, only the names of one declaration share its type.
            let inherits = port.inherits_type()
                && if list.kind() == BLOCK_ITEM {
                    index > 0
                } else {
                    !arguments.is_empty()
                };
            let own = typed.and_then(|subroutine| {
                match method_types::port_type(subroutine, port.syntax()) {
                    method_types::Header::Read(written) => Some(written),
                    method_types::Header::Unread => None,
                    method_types::Header::Omitted if inherits => inherited.clone(),
                    // A later declaration in the body may complete the type
                    // of a port declared there.
                    method_types::Header::Omitted if list.kind() == BLOCK_ITEM => None,
                    method_types::Header::Omitted => {
                        match method_types::default_port_type(subroutine, port.syntax()) {
                            method_types::Header::Read(written) => Some(written),
                            _ => None,
                        }
                    }
                }
            });
            inherited.clone_from(&own);
            if let Some(explicit) = explicit {
                direction = if port.is_const() {
                    "const ref"
                } else {
                    explicit.as_str()
                };
            }
            if let Some(name) = port.name() {
                arguments.push(MethodArgument {
                    name: identifier_key(name).to_owned(),
                    direction,
                    default: port.default_value(),
                    data_type: own.zip(typed).and_then(|(own, subroutine)| {
                        method_types::with_dimensions(subroutine, &own, port.syntax())
                    }),
                });
            }
        }
    }
    arguments
}

/// IEEE 1800 §8.24 permits omitting a prototype default. A default repeated
/// in the definition must be syntactically identical.
fn method_argument_mismatch(
    method: &str,
    prototype: &method_types::Subroutine<'_>,
    definition: &method_types::Subroutine<'_>,
) -> Option<String> {
    fn tokens(node: &SyntaxNode) -> impl Iterator<Item = (iapyx_syntax::SyntaxKind, &str)> {
        node.descendant_tokens()
            .filter(|token| !token.is_trivia())
            .map(|token| {
                let text = node.text_at(token.text_range());
                match token.kind() {
                    ESCAPED_IDENT => (IDENT, identifier_key(text)),
                    kind => (kind, text),
                }
            })
    }

    let declared = typed_arguments(prototype);
    let given = typed_arguments(definition);
    if let (Some(declared), Some(given)) = (
        method_types::return_type(prototype),
        method_types::return_type(definition),
    ) {
        if !given.matches(&declared) {
            return Some(format!(
                "declares the return type {} where the prototype of `{method}` declares {}",
                given.shown(),
                declared.shown()
            ));
        }
    }
    if given.len() != declared.len() {
        return Some(format!(
            "declares {} arguments where the prototype of `{method}` declares {}",
            given.len(),
            declared.len()
        ));
    }
    for (given, declared) in given.iter().zip(declared) {
        let name = &given.name;
        if *name != declared.name {
            return Some(format!(
                "declares the argument `{name}` where the prototype of `{method}` declares `{}`",
                declared.name
            ));
        }
        if given.direction != declared.direction {
            return Some(format!(
                "declares argument `{name}` with direction `{}` where the prototype declares `{}`",
                given.direction, declared.direction
            ));
        }
        if let (Some(given), Some(declared)) = (&given.data_type, &declared.data_type) {
            if !given.matches(declared) {
                return Some(format!(
                    "declares argument `{name}` of type {} where the prototype declares {}",
                    given.shown(),
                    declared.shown()
                ));
            }
        }
        if let Some(default) = &given.default {
            if !declared
                .default
                .as_ref()
                .is_some_and(|other| tokens(default).eq(tokens(other)))
            {
                return Some(format!("specifies a default for argument `{name}` without an identical default in the prototype"));
            }
        }
    }
    None
}

/// The argument of `binsof ( ... )`, when `node` is that call.
fn binsof_argument(node: &SyntaxNode) -> Option<SyntaxNode> {
    let callee = node.child_node(PATH_EXPR)?;
    callee
        .first_token()
        .filter(|token| token.kind() == KW_binsof)?;
    node.child_node(ARG_LIST)
}

/// The only child of `node` that is not trivia, when it is a node and
/// there is no other.
fn only_child(node: &SyntaxNode) -> Option<SyntaxNode> {
    let mut children = node
        .children_with_tokens()
        .filter(|element| !element.is_trivia());
    match (children.next(), children.next()) {
        (Some(SyntaxElement::Node(only)), None) => Some(only),
        _ => None,
    }
}

/// The one argument of an argument list `( ... )`, when the list holds
/// nothing else between its parentheses: no second argument and no comma.
fn only_argument(list: &SyntaxNode) -> Option<SyntaxNode> {
    let mut children = list
        .children_with_tokens()
        .filter(|element| !element.is_trivia());
    match (
        children.next(),
        children.next(),
        children.next(),
        children.next(),
    ) {
        (
            Some(SyntaxElement::Token(open)),
            Some(SyntaxElement::Node(argument)),
            Some(SyntaxElement::Token(close)),
            None,
        ) if open.kind() == LPAREN && argument.kind() == ARG && close.kind() == RPAREN => {
            Some(argument)
        }
        _ => None,
    }
}

/// The leading identifier of a path that can name an implicitly bound value.
fn identifier_head(path: &Path) -> Option<&Segment> {
    path.segments.first().filter(|head| {
        !head.system
            && head.keyword.is_none()
            && head
                .node
                .first_token()
                .is_some_and(|token| matches!(token.kind(), IDENT | ESCAPED_IDENT))
    })
}

/// A dotted array manipulation call with an iterator expression (§7.12).
fn array_method_predicate(call: &SyntaxNode) -> Option<(SyntaxNode, SyntaxNode, String)> {
    let filter = call.child_node(WITH_CLAUSE)?;
    let receiver = call.child_node(PATH_EXPR)?;
    let iterator = IteratorClause::of_call(call)?.name;
    Some((receiver, filter, iterator))
}

/// The constraint block of a `with` clause: the clause is then an inline
/// constraint of a call of `randomize()` (§18.7), not the `with` of an
/// array method (§7.12.2), whose clause holds an expression.
fn constraint_block(filter: &SyntaxNode) -> Option<SyntaxNode> {
    filter.child_node(CONSTRAINT_BLOCK)
}

/// The identifier list of an inline constraint, `with (a, b) { ... }`
/// (§18.7.1): each name and where it is written. `None` when the clause
/// writes no list, and empty for an empty one.
fn constraint_list(filter: &SyntaxNode) -> Option<Vec<(SyntaxNode, String)>> {
    filter
        .children_with_tokens()
        .any(|element| element.kind() == LPAREN)
        .then(|| {
            filter
                .child_nodes(NAME)
                .filter_map(|name| {
                    let token = name.first_token()?;
                    matches!(token.kind(), IDENT | ESCAPED_IDENT)
                        .then(|| (name, identifier_key(token.text()).to_owned()))
                })
                .collect()
        })
}

/// A call written `name with (...)`: the selection of a bin that is the
/// name of the item the bin belongs to, with its filter (IEEE 1800
/// §19.5.1.1, §19.6.1.2). Returns where the name is written, the name, and
/// the expression of the filter.
fn item_filter(node: &SyntaxNode) -> Option<(SyntaxNode, String, Option<SyntaxNode>)> {
    let filter = node.child_node(WITH_CLAUSE)?;
    let path = node.child_node(PATH_EXPR)?;
    let name = path.child_node(PATH_NAME)?;
    let token = name.first_token()?;
    (matches!(token.kind(), IDENT | ESCAPED_IDENT) && path.children().count() == 1).then(|| {
        (
            path.clone(),
            identifier_key(token.text()).to_owned(),
            filter.child_node(EXPR),
        )
    })
}

/// The levels at which a coverage option may be given: Tables 19-2 and 19-4
/// (IEEE 1800 §19.7, §19.10). None for a name that is no option.
fn option_levels(option: &str, name: &str) -> &'static [ScopeKind] {
    const EVERY: &[ScopeKind] = &[
        ScopeKind::Covergroup,
        ScopeKind::Coverpoint,
        ScopeKind::Cross,
    ];
    match (option, name) {
        ("option", "weight" | "goal" | "comment" | "at_least") => EVERY,
        ("option", "auto_bin_max" | "detect_overlap") => {
            &[ScopeKind::Covergroup, ScopeKind::Coverpoint]
        }
        ("option", "cross_num_print_missing") => &[ScopeKind::Covergroup, ScopeKind::Cross],
        ("option", "name" | "per_instance" | "get_inst_coverage") => &[ScopeKind::Covergroup],
        ("type_option", "weight" | "goal" | "comment") => EVERY,
        ("type_option", "strobe" | "merge_instances" | "distribute_first") => {
            &[ScopeKind::Covergroup]
        }
        _ => &[],
    }
}

/// The members of `option` or `type_option`, for a message.
fn option_members(option: &str) -> &'static str {
    if option == "type_option" {
        "weight, goal, comment, strobe, merge_instances and distribute_first"
    } else {
        "name, weight, goal, comment, at_least, auto_bin_max, cross_num_print_missing, detect_overlap, per_instance and get_inst_coverage"
    }
}

/// The range of the `static` lifetime a method declares after `function`
/// or `task` (IEEE 1800 §6.21, A.1.4), when it declares one.
fn static_lifetime(method: &SyntaxNode) -> Option<TextRange> {
    method
        .children_with_tokens()
        .filter(|part| !part.is_trivia())
        .nth(1)?
        .into_token()
        .filter(|token| token.kind() == KW_static)
        .map(|token| token.text_range())
}

/// The `super.new` call a statement is, when the statement is that call,
/// with an argument list or without one (A.6.1 `task_enable`): the node of
/// the call, which without a list is the path alone.
fn super_new_call(statement: SyntaxNode) -> Option<SyntaxNode> {
    let enable = statement.child_node(TASK_ENABLE)?;
    let call = match enable.child_node(CALL) {
        Some(call) => call,
        None => enable.child_node(PATH_EXPR)?,
    };
    let path_node = if call.kind() == PATH_EXPR {
        call.clone()
    } else {
        call.child_node(PATH_EXPR)?
    };
    let path = path::parse(&path_node);
    let constructor = path
        .segments
        .get(1)
        .and_then(|new| new.node.first_token())
        .is_some_and(|token| token.kind() == KW_new);
    (path.segments.len() == 2
        && path.links == [Link::Member]
        && path.segments[0].keyword == Some("super")
        && constructor)
        .then_some(call)
}

/// The `super.new( ... )` calls of `statement` and of the statements within
/// it.
fn super_new_calls_in(statement: &SyntaxNode) -> Vec<SyntaxNode> {
    std::iter::once(statement.clone())
        .chain(statement.descendants().filter(|node| node.kind() == STMT))
        .filter_map(super_new_call)
        .collect()
}

/// The `super.new( ... )` calls of a constructor's `statements` that are
/// not the first statement it executes (IEEE 1800 §8.15): the first
/// statement is the call, or a sequential block, whose first statement is
/// read the same way because a sequential block only executes its own
/// statements in order. A call in any later statement is late, and so is
/// one within a first statement that is neither the call nor a sequential
/// block.
fn late_super_new_calls(statements: &[SyntaxNode], calls: &mut Vec<SyntaxNode>) {
    let Some((first, rest)) = statements.split_first() else {
        return;
    };
    for statement in rest {
        calls.extend(super_new_calls_in(statement));
    }
    let block = ast::Stmt::cast(first.clone()).and_then(|statement| match statement.kind() {
        ast::StmtKind::Seq(block) => Some(block.syntax().child_nodes(STMT).collect::<Vec<_>>()),
        _ => None,
    });
    if let Some(inner) = block {
        late_super_new_calls(&inner, calls);
    } else if super_new_call(first.clone()).is_none() {
        calls.extend(super_new_calls_in(first));
    }
}

/// Each set of classes that extend one another around a cycle: the
/// strongly connected components of the resolved `extends` edges that have
/// a cycle, a class that extends itself or two or more classes. `classes`
/// are the classes with an `extends` clause by their declaration; each set
/// and the sets follow that order, so the first class of a set is the one
/// declared first. Two walks of Kosaraju's algorithm read each edge once,
/// however many simple cycles the edges close.
fn extending_sets(classes: &[ElementId], bases: &[BaseList]) -> Vec<Vec<ElementId>> {
    let mut derived = vec![Vec::new(); bases.len()];
    for (class, edges) in bases.iter().enumerate() {
        for &base in edges.keys() {
            derived[base].push(class);
        }
    }
    // The order in which a walk of the base classes is done with each
    // class.
    let mut left = vec![false; bases.len()];
    let mut order = Vec::with_capacity(classes.len());
    for &root in classes {
        if left[root] {
            continue;
        }
        left[root] = true;
        let mut stack = vec![(root, bases[root].keys())];
        while let Some((class, edges)) = stack.last_mut() {
            if let Some(&base) = edges.next() {
                if !left[base] {
                    left[base] = true;
                    stack.push((base, bases[base].keys()));
                }
            } else {
                order.push(*class);
                stack.pop();
            }
        }
    }
    // A walk of the classes that extend each class, started from the class
    // a walk of the bases left last, stays in one component.
    let mut component = vec![usize::MAX; bases.len()];
    let mut count = 0;
    for &root in order.iter().rev() {
        if component[root] != usize::MAX {
            continue;
        }
        component[root] = count;
        count += 1;
        let mut stack = vec![root];
        while let Some(class) = stack.pop() {
            for &subclass in &derived[class] {
                if component[subclass] == usize::MAX {
                    component[subclass] = component[root];
                    stack.push(subclass);
                }
            }
        }
    }
    let mut position = vec![usize::MAX; count];
    let mut sets = Vec::new();
    for &class in classes {
        let at = &mut position[component[class]];
        if *at == usize::MAX {
            *at = sets.len();
            sets.push(Vec::new());
        }
        sets[*at].push(class);
    }
    sets.retain(|set| set.len() > 1 || bases[set[0]].contains_key(&set[0]));
    sets
}

/// A shortest cycle through the first class of `set`, a set of classes
/// that extend one another: that class, then the classes it extends to
/// return to it. A walk of the bases that reads each class at its shortest
/// distance from the first meets the first edge back to it on a shortest
/// cycle; of two of a length it names the one whose classes were reached
/// first.
fn shortest_cycle(set: &[ElementId], bases: &[BaseList]) -> Vec<ElementId> {
    let index: BTreeMap<_, _> = set
        .iter()
        .enumerate()
        .map(|(position, &class)| (class, position))
        .collect();
    let mut before = vec![None; set.len()];
    let mut reached = vec![0];
    let mut next = 0;
    while let Some(&position) = reached.get(next) {
        next += 1;
        for base in bases[set[position]]
            .keys()
            .filter_map(|base| index.get(base))
        {
            if *base == 0 {
                let mut cycle: Vec<_> = std::iter::successors(Some(position), |&at| before[at])
                    .map(|at| set[at])
                    .collect();
                cycle.reverse();
                return cycle;
            }
            if before[*base].is_none() {
                before[*base] = Some(position);
                reached.push(*base);
            }
        }
    }
    unreachable!("each class of a set that extends one another is on a cycle")
}

/// The deepest the walk recurses into a construct that a function of its own
/// reads, as a call's arguments and a select's index are. The parser bounds
/// the nesting of those at 200 levels, and this leaves room for the walks
/// that enclose them; a chain of operators or of members is read without
/// recursing, however long, and never counts. A nesting past the limit is
/// reported, not read, in place of overflowing the stack.
pub(super) const MAX_WALK_DEPTH: usize = 256;

/// The children still to read and how to interpret a nested generate item.
struct Level {
    selector: Option<Box<PatternValues>>,
    conditional: bool,
    children: ScopedChildren,
}

/// Whether a name of `names`, which are in source order, is written under
/// `node`.
fn written_under(names: &[SyntaxNode], node: &SyntaxNode) -> bool {
    let range = node.text_range();
    names
        .get(names.partition_point(|name| name.text_range().start < range.start))
        .is_some_and(|name| name.text_range().start < range.end)
}

impl Builder {
    fn tables(&self) -> Tables<'_> {
        Tables {
            scopes: &self.scopes,
            elements: &self.elements,
            symbols: &self.symbols,
            hide_unit: self.in_bind == InBind::Target,
            bound: &[],
        }
    }

    pub(crate) fn resolve(&mut self) {
        self.instances.push(Instance::new(
            "$root".to_owned(),
            None,
            None,
            None,
            self.unit,
            false,
        ));
        // Finish each package before its consumers. An actual use in its
        // body can make a wildcard candidate eligible for re-export (§26.6).
        let mut package_scopes = vec![Vec::new(); self.elements.len()];
        let mut other = Vec::new();
        for scope in 0..self.scopes.len() {
            let package = std::iter::successors(Some(scope), |&id| self.scopes[id].parent)
                .find_map(|id| {
                    self.scopes[id]
                        .element
                        .filter(|&el| self.elements[el].kind == ElementKind::Package)
                });
            match package {
                Some(package) => package_scopes[package].push(scope),
                None => other.push(scope),
            }
        }
        let mut bases = vec![BaseList::new(); self.elements.len()];
        // Any package can use the classes of `std`, so it comes first (§26.7).
        let std = self.std;
        let packages = (0..package_scopes.len()).filter(|&id| Some(id) != std);
        // The imports of a group of scopes resolved, an undeclared name of a
        // port connection or of the left of a continuous assignment declares
        // its implicit net before any use in the group is read (§6.10).
        let nets = self.implicit_net_rules();
        for element in std.into_iter().chain(packages) {
            let mut scopes = std::mem::take(&mut package_scopes[element]);
            if scopes.is_empty() {
                continue;
            }
            for &scope in &scopes {
                self.resolve_imports(scope);
            }
            self.declare_implicit_nets(&scopes, &nets);
            let exports = self.collect_exports(element);
            self.resolve_bases_and_wildcards(&mut scopes, exports, &mut bases);
            for &scope in &scopes {
                self.resolve_types(scope);
            }
            self.resolve_deferred_types();
            self.resolve_type_members();
            for scope in scopes {
                self.resolve_names(scope);
            }
            self.resolve_exports(element);
        }
        for &scope in &other {
            self.resolve_imports(scope);
        }
        self.declare_implicit_nets(&other, &nets);
        self.resolve_bases_and_wildcards(&mut other, Vec::new(), &mut bases);
        self.check_extern_prototypes();
        self.check_base_cycles(&bases);
        self.check_implementations();
        self.check_overrides();
        for &scope in &other {
            self.resolve_types(scope);
            if let Some(element) = self.scopes[scope].element {
                self.finalize_ports(element);
            }
        }
        self.check_port_dimensions();
        self.resolve_deferred_types();
        self.resolve_type_members();
        let mut interface_checks = self.check_interface_names();
        self.classify_binds();
        let parameterized = self.resolve_targets();
        self.check_method_lifetimes();
        self.check_super_new_placement();
        // The tree of the design stands before the instances the `bind`
        // directives declare are placed in it: a directive may name, as
        // the instance it binds into, any instance of the design (§23.11).
        self.build_instances();
        // A connection can name a child placed by another directive, but
        // its end-of-scope net must never influence either target search.
        self.declare_bound_nets(&nets);
        // A function can read its module's parameter before the ordinary name
        // walk reaches the instance supplying it. Resolve the overrides first.
        for (scope, file, element, inst) in parameterized {
            self.check_instance_parameters(scope, file, element, &inst);
        }
        self.check_bind_parameters();
        self.check_nested_binds();
        self.check_recursion();
        for scope in other {
            self.resolve_names(scope);
        }
        self.resolve_configs();
        self.check_end_labels();
        self.check_wildcard_conflicts();
        self.check_specialized_receivers(&mut interface_checks);
        self.report_interface_conflicts(interface_checks);
        self.check_forward_typedefs();
        self.report_virtual_components();
        self.check_genvar_references();
        self.check_checker_input_writes();
    }

    /// "A genvar shall not be referenced anywhere other than in a loop
    /// generate scheme" (IEEE 1800 §27.4). In the header and the body of a
    /// loop, the name is the genvar or the implicit localparam that the loop
    /// declares in its own scope, as it is through a hierarchical name, so
    /// a name that reaches a `genvar` declaration that no loop declares is
    /// outside every scheme over it. A name another rule already reports
    /// there is not reported again.
    fn check_genvar_references(&mut self) {
        let mut reported: HashSet<(FileId, TextRange)> = self
            .diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.file, diagnostic.range))
            .collect();
        let mut reports = Vec::new();
        for reference in &self.references {
            let Some(Target::Symbol(symbol) | Target::Member(symbol)) = reference.target else {
                continue;
            };
            let declared = &self.symbols[symbol];
            if declared.kind != SymbolKind::Genvar
                || self.loop_indices.get(&declared.scope) == Some(&declared.name)
            {
                continue;
            }
            let range = reference.node.text_range();
            if reported.insert((reference.file, range)) {
                let written = path::parse(&reference.node).text();
                reports.push((
                    reference.file,
                    range,
                    format!(
                        "`{}` is a genvar, which shall not be referenced outside a loop generate scheme (§27.4) ({written})",
                        declared.name
                    ),
                ));
            }
        }
        for (file, range, message) in reports {
            self.error(file, range, message);
        }
    }

    /// An interface port declares unpacked dimensions (IEEE 1800 A.1.3),
    /// each a constant range or a constant expression (A.2.5), so that each
    /// dimension of the port has a size to compare with the dimension of the
    /// array connected to it (§23.3.3.5). Variable dimensions are reported
    /// where they are written.
    fn check_port_dimensions(&mut self) {
        // Classifying a dimension resolves its name as the walk does; what
        // that activates is the walk's to record, so it is put back.
        let active: Vec<_> = self
            .scopes
            .iter()
            .map(|scope| scope.active_wildcards.clone())
            .collect();
        self.check_port_dimensions_in();
        for (scope, active) in self.scopes.iter_mut().zip(active) {
            scope.active_wildcards = active;
        }
    }

    fn check_port_dimensions_in(&mut self) {
        for symbol in 0..self.symbols.len() {
            let declaration = &self.symbols[symbol];
            if !matches!(declaration.kind, SymbolKind::InterfacePort { .. }) {
                continue;
            }
            let file = declaration.file;
            let declaration_scope = declaration.scope;
            let port = declaration.name.clone();
            let owner = self
                .element_of(declaration.scope)
                .map_or(String::new(), |element| self.elements[element].name.clone());
            for dimension in self.dimensions_of(symbol) {
                let Some(dimension) = ast::UnpackedDimension::cast(dimension) else {
                    continue;
                };
                let kind = if dimension.is_unbounded() {
                    "an unsized"
                } else if dimension.is_associative() {
                    "an associative array"
                } else if dimension.is_queue() {
                    "a queue"
                } else if self.names_type(declaration_scope, file, &dimension) {
                    "an associative array"
                } else {
                    continue;
                };
                let node = dimension.syntax();
                let text = node.text();
                self.error(
                    file,
                    node.text_range(),
                    format!(
                        "the interface port `{port}` of `{owner}` declares {kind} dimension `{text}`: each dimension of an array of interface ports shall have a size"
                    ),
                );
            }
        }
    }

    /// Whether the one expression of a dimension is the name of a type, the
    /// index type of an associative array (§7.8): `[index_t]` after
    /// `typedef int index_t;`, `[pk::index_t]` or a type parameter, while a
    /// parameter in brackets is a size. The full path is resolved where it
    /// is written, so an import or declaration that follows it is not seen.
    fn names_type(
        &mut self,
        scope: ScopeId,
        file: FileId,
        dimension: &ast::UnpackedDimension,
    ) -> bool {
        let Some(path) = dimension_path(dimension.syntax()) else {
            return false;
        };
        let parsed = path::parse(&path);
        let reported = self.diagnostics.len();
        let resolved = self.resolve_path(scope, file, &path, &parsed, PathUse::TypeQuery, None);
        // The walk reports what does not resolve; only the kind is wanted.
        self.diagnostics.truncate(reported);
        resolved
            .target
            .is_some_and(|target| self.require_type(target).is_ok())
    }

    /// The class a declaration outside it names, `C` in `function C::m`
    /// (IEEE 1800 §8.24) and in `constraint C::k { ... }` (§18.5.1), where
    /// the class declares the prototype. The declaration shall follow the
    /// class and be in the scope of the class. A member of a nested class is
    /// completed in the scope that declares the nested class, `D::m` inside
    /// `C` after `endclass` of `D` (§8.23, §8.24); `C::D::m` after both
    /// classes is outside that scope. The class is named where the
    /// declaration is: through the class that declares it, `C::D::m` inside
    /// `C`, through its package, `pk::G::m`, which is in the scope of the
    /// class only where it is written in the package, or through `$unit`,
    /// `$unit::G::m`, for a class the compilation unit declares (§3.12.1),
    /// in the compilation unit alone. Each name before the last is a class
    /// declared in the class before it. Each rule the declaration breaks is
    /// reported at its name.
    fn class_named_outside(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        completes: OutsideClass,
    ) -> Option<NamedOutside> {
        let noun = match completes {
            OutsideClass::Method(_) => "method",
            OutsideClass::Constraint => "constraint",
        };
        let path = outside_class_name(node)?;
        let parsed = path::parse(&path);
        if parsed.links.is_empty() || !parsed.links.iter().all(|&link| link == path::Link::Scope) {
            return None;
        }
        // A qualifier can be missing on a recovery path; the syntax
        // diagnostic stands for it.
        let Some((last, [first, rest @ ..])) = parsed.segments.split_last() else {
            return None;
        };
        let classes = &parsed.segments[..parsed.segments.len() - 1];
        let written = parsed.text();
        let at = path.text_range();
        // The first name is read where the declaration is (§8.24, §18.5.1). It
        // names the class, or the package the class is named in,
        // `pk::G::m` (A.1.4, A.2.2.2); `$unit::G::m` names a class the
        // compilation unit declares (§3.12.1).
        let unit = first.system && first.text == "$unit";
        let used = Use::at(file, &path);
        let found = if unit {
            None
        } else {
            match self.lookup_prefix(scope, &first.text, Some(used)) {
                // Preserve the more specific diagnostic for the class that follows
                // its method definition.
                Ok(symbol) | Err(Miss::DeclaredLater(symbol)) => Some(symbol),
                // Two wildcard imports supplying the name leave it ambiguous, as
                // at a type use (§26.3); that is not a missing class.
                Err(ambiguous @ Miss::Ambiguous(_)) => {
                    self.miss(file, &first.node, &first.text, ambiguous);
                    return None;
                }
                Err(_) => None,
            }
        };
        let package = match found.map(|symbol| &self.symbols[symbol].kind) {
            Some(SymbolKind::Element(element)) => {
                (self.elements[*element].kind == ElementKind::Package).then_some(*element)
            }
            _ => None,
        };
        let (outer, nested, declared): (&Segment, &[Segment], Option<SymbolId>) = if unit {
            let Some((outer, nested)) = rest.split_first() else {
                self.error(
                    file,
                    at,
                    format!(
                        "`{written}` names `$unit`, which is the compilation-unit scope, not a class: a declaration outside the class names the class that declares the {noun} ({written})"
                    ),
                );
                return None;
            };
            (
                outer,
                nested,
                self.scopes[self.unit].symbols.get(&outer.text).copied(),
            )
        } else if let Some(package) = package {
            let Some((outer, nested)) = rest.split_first() else {
                self.error(
                        file,
                        at,
                        format!(
                            "`{written}` names `{}`, which is a package, not a class: a declaration outside the class names the class that declares the {noun} ({written})",
                            first.text
                        ),
                    );
                return None;
            };
            (
                outer,
                nested,
                exported(&self.tables(), package, &outer.text),
            )
        } else {
            (first, rest, found)
        };
        // The class, with the scope it is declared in, which a declaration
        // of its own methods and constraints shall be in (§8.24, §18.5.1).
        let Some((declared, outer_element)) = declared.and_then(|symbol| {
            class_named(&self.tables(), Some(symbol)).map(|element| (symbol, element))
        }) else {
            let elsewhere = self
                .elements
                .iter()
                .any(|element| element.kind == ElementKind::Class && element.name == outer.text);
            let rule = if elsewhere && package.is_none() && !unit {
                "a declaration outside the class shall be in the scope of the class".to_owned()
            } else {
                format!("a declaration outside the class names the class that declares the {noun}")
            };
            let what = if let Some(package) = package {
                format!(
                    "names `{}`, which the package `{}` does not declare as a class",
                    outer.text, self.elements[package].name
                )
            } else if unit {
                format!(
                    "names `{}`, which `$unit` does not declare as a class",
                    outer.text
                )
            } else if elsewhere {
                format!(
                    "is declared in another scope than the class `{}`",
                    outer.text
                )
            } else {
                format!(
                    "names `{}`, which the scope does not declare as a class",
                    outer.text
                )
            };
            self.error(file, at, format!("`{written}` {what}: {rule} ({written})"));
            return None;
        };
        let mut element = outer_element;
        let mut class_symbol = Some(declared);
        let mut chain = vec![outer_element];
        let mut missing = None;
        for class in nested {
            let found = self.tables().class_member(element, &class.text);
            match class_named(&self.tables(), found) {
                Some(nested) => {
                    element = nested;
                    chain.push(nested);
                    class_symbol = found;
                }
                None => {
                    missing = Some((class.text.clone(), self.elements[element].name.clone()));
                    break;
                }
            }
        }
        if let Some((missing, owner)) = missing {
            self.error(
                file,
                at,
                format!(
                    "`{written}` names `{missing}`, which the class `{owner}` does not declare as a class: a declaration outside the class names the class that declares the {noun} ({written})"
                ),
            );
            return None;
        }
        // The declaration follows the class that declares the prototype: a
        // nested class is defined inside the class that declares it,
        // after its own `endclass`. The diagnostic names the first class
        // of the name the declaration precedes.
        let start = node.text_range().start;
        let follows = |class: ElementId| {
            (
                self.elements[class].file,
                self.elements[class].node.text_range().start,
            ) <= (file, start)
        };
        let class_file = self.elements[element].file;
        let class_end = self.elements[element].node.text_range().end;
        // The file of `std` is read last and its classes are declared before
        // every file (§26.7).
        if (class_file, class_end) > (file, start) && self.std_file() != Some(class_file) {
            let before = chain
                .iter()
                .copied()
                .find(|&class| !follows(class))
                .unwrap_or(element);
            self.error(
                file,
                at,
                format!(
                    "`{written}` is declared before the class `{}`: a declaration outside the class shall follow the class declaration ({written})",
                    self.elements[before].name
                ),
            );
            return None;
        }
        // The class is defined in the scope that declares it (§8.24): for
        // `C::D::m`, the scope of the class `C`, as `D::m` there; for
        // `pk::G::m`, the package `pk`; for `$unit::G::m`, the compilation
        // unit.
        let scope_of_class = self.scopes[self.elements[element].scope].parent;
        if scope_of_class != Some(scope) {
            let last_class = &classes[classes.len() - 1].text;
            self.error(
                file,
                at,
                format!(
                    "`{written}` is declared in another scope than the class `{last_class}`: a declaration outside the class shall be in the scope of the class ({written})"
                ),
            );
            return None;
        }
        let class = classes
            .iter()
            .map(|class| class.text.as_str())
            .collect::<Vec<_>>()
            .join("::");
        Some(NamedOutside {
            member: last.text.clone(),
            path,
            written,
            class,
            element,
            symbol: class_symbol,
        })
    }

    /// Reports the second declaration outside the class for one prototype.
    fn outside_again(
        &mut self,
        file: FileId,
        at: TextRange,
        written: &str,
        (first_file, first): (FileId, TextRange),
    ) {
        let mut where_ = self.position(first_file, first);
        if first_file != file {
            where_ = format!("{}:{where_}", self.files[first_file].name);
        }
        self.error(
            file,
            at,
            format!(
                "`{written}` is declared outside the class again: the first declaration is at {where_} ({written})"
            ),
        );
    }

    /// The declarations of methods outside their class, `function C::m` (IEEE
    /// 1800 §8.24): the class declares the prototype, `extern function int
    /// m(...)`, and the declaration outside gives the method its body, whose
    /// names are read in the class, then in the scopes that enclose it. The
    /// declaration names the class (`class_named_outside`), shall match the
    /// prototype, and shall be the only one for the method. The type before
    /// the name of the method is read in the scope of the declaration, and
    /// the arguments and the body in the class. Each rule the declaration
    /// breaks is reported at the declaration.
    fn resolve_out_of_block(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: SyntaxNode,
        kind: ScopeKind,
    ) -> Option<(ScopeId, usize)> {
        let named = self.class_named_outside(scope, file, &node, OutsideClass::Method(kind))?;
        let (written, class, method) = (&named.written, &named.class, &named.member);
        let at = named.path.text_range();
        let class_scope = self.elements[named.element].scope;
        let prototype = self.scopes[class_scope].symbols.get(method).copied();
        let (symbol, prototype_kind) = match prototype
            .map(|symbol| (symbol, &self.symbols[symbol].kind))
        {
            Some((symbol, SymbolKind::Function)) => (symbol, ScopeKind::Function),
            Some((symbol, SymbolKind::Task)) => (symbol, ScopeKind::Task),
            _ => {
                self.error(
                    file,
                    at,
                    format!(
                        "`{class}` declares no method `{method}` for the declaration outside the class to give a body ({written})"
                    ),
                );
                return None;
            }
        };
        let in_class = self.symbols[symbol].node.clone();
        if !self.extern_methods.contains(&symbol) {
            self.error(
                file,
                at,
                format!(
                    "the method `{method}` of `{class}` has its body in the class, and `{written}` declares it again ({written})"
                ),
            );
            return None;
        }
        if kind != prototype_kind {
            let (prototype, written_as) = match kind {
                ScopeKind::Task => ("function", "a task"),
                _ => ("task", "a function"),
            };
            self.error(
                file,
                at,
                format!(
                    "the prototype of `{method}` in `{class}` is a {prototype} and `{written}` {written_as}; the declaration outside the class shall match the prototype ({written})"
                ),
            );
            return None;
        }
        // `endfunction [ : function_identifier ]` (A.2.3, A.2.4): the label
        // of the declaration names the method whose body it gives.
        self.out_of_block_label(class_scope, file, &node, kind, symbol, method);
        let inner = self.symbols[symbol].members?;
        if let Some((first, first_file, _)) = self.out_of_block_bodies.get(&inner) {
            let first = (*first_file, first.text_range());
            self.outside_again(file, at, written, first);
            return None;
        }
        // The arguments of both are read in the class, and the type before
        // the name where each is written (§8.24).
        let prototype_file = self.symbols[symbol].file;
        let constants = specialization::ConstantBindings::default();
        let difference = method_argument_mismatch(
            method,
            &method_types::Subroutine::new(
                self,
                &constants,
                prototype_file,
                &in_class,
                class_scope,
                class_scope,
            ),
            &method_types::Subroutine::new(self, &constants, file, &node, class_scope, scope),
        );
        if let Some(difference) = difference {
            self.error(
                file,
                at,
                format!(
                    "`{written}` {difference}; the declaration outside the class shall match the prototype ({written})"
                ),
            );
            return None;
        }
        // The body is the body of the prototype: its locals belong to
        // the scope of the method, whose parent is the class.
        self.out_of_block_bodies
            .insert(inner, (node.clone(), file, scope));
        let existing_types = self.types[inner].len();
        for item in node.child_nodes(BLOCK_ITEM) {
            self.declare_item(inner, file, ast::Item::from_node(item));
        }
        self.walk_statements(inner, file, &node, Some(node.kind()));
        // The name of the class is a reference to the class the method
        // is declared in.
        self.references.push(Reference {
            node: named.path,
            scope,
            file,
            target: named.symbol.map(Target::Symbol),
            instance: None,
            sites: Vec::new(),
        });
        Some((inner, existing_types))
    }

    /// The constraint declared outside its class, `constraint C::k { ... }`
    /// (IEEE 1800 §18.5.1): the class declares the prototype, `extern
    /// constraint k;` or `constraint k;`, and the declaration outside gives
    /// it its block. The declaration names the class
    /// (`class_named_outside`) and shall be the only one for the prototype.
    /// A constraint that has its block in the class and a pure one (§18.5.2)
    /// take none, and `static` is written on both declarations or on neither
    /// (§18.5.11). Returns the scope of the class, in which the names of the
    /// block are read. Each rule the declaration breaks is reported once, at
    /// its name, and its block is then not read.
    fn resolve_external_constraint(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
    ) -> Option<ScopeId> {
        let named = self.class_named_outside(scope, file, node, OutsideClass::Constraint)?;
        let (written, class, constraint) = (&named.written, &named.class, &named.member);
        let at = named.path.text_range();
        let class_scope = self.elements[named.element].scope;
        let prototype = self.scopes[class_scope]
            .symbols
            .get(constraint)
            .copied()
            .and_then(|symbol| {
                let declared = &self.symbols[symbol];
                (declared.kind == SymbolKind::Constraint)
                    .then(|| ast::ConstraintDecl::cast(declared.node.clone()))
                    .flatten()
                    .map(|prototype| (symbol, prototype))
            });
        let Some((symbol, prototype)) = prototype else {
            self.error(
                file,
                at,
                format!(
                    "`{class}` declares no constraint `{constraint}` for the declaration outside the class to give a block ({written})"
                ),
            );
            return None;
        };
        if prototype.is_pure() {
            self.error(
                file,
                at,
                format!(
                    "the constraint `{constraint}` of `{class}` is pure, so `{written}` gives it no block: a class derived from `{class}` declares it ({written})"
                ),
            );
            return None;
        }
        if prototype.block().is_some() {
            self.error(
                file,
                at,
                format!(
                    "the constraint `{constraint}` of `{class}` has its block in the class, and `{written}` declares it again ({written})"
                ),
            );
            return None;
        }
        if let Some((first, first_file)) = self.out_of_block_constraints.get(&symbol) {
            let first = (*first_file, first.text_range());
            self.outside_again(file, at, written, first);
            return None;
        }
        let is_static = ast::ConstraintDecl::cast(node.clone())
            .is_some_and(|constraint| constraint.is_static());
        if is_static != prototype.is_static() {
            let (with, without) = if is_static {
                (
                    format!("`{written}`"),
                    format!("its prototype in `{class}`"),
                )
            } else {
                (
                    format!("the prototype of `{constraint}` in `{class}`"),
                    format!("`{written}`"),
                )
            };
            self.error(
                file,
                at,
                format!(
                    "{with} is `static` and {without} is not; both declarations of a constraint shall be `static`, or neither ({written})"
                ),
            );
            return None;
        }
        self.out_of_block_constraints
            .insert(symbol, (node.clone(), file));
        self.references.push(Reference {
            node: named.path,
            scope,
            file,
            target: Some(Target::Symbol(symbol)),
            instance: None,
            sites: Vec::new(),
        });
        Some(class_scope)
    }

    /// Keeps the class and the member that a refused declaration outside a
    /// class names, whether or not they are found, so that
    /// `check_extern_prototypes` reports no prototype it stands for.
    fn refuse_outside(&mut self, node: &SyntaxNode) {
        let Some(path) = outside_class_name(node) else {
            return;
        };
        if let [.., class, member] = path::parse(&path).segments.as_slice() {
            self.refused_outside
                .insert((class.text.clone(), member.text.clone()));
        }
    }

    /// Reports each prototype a class declares with `extern` that no
    /// declaration outside the class completes, at its name: `extern
    /// function int m();` promises a body (IEEE 1800 §8.24), and `extern
    /// constraint k;` a block, without which it is an error; the implicit
    /// form, `constraint k;`, is then an empty constraint (§18.5.1). A
    /// declaration that names the prototype and is refused has its own
    /// report, which stands for both, and an interface class takes no
    /// `extern` item at all (`check_interface_class_item`).
    fn check_extern_prototypes(&mut self) {
        let mut missing = Vec::new();
        for (id, symbol) in self.symbols.iter().enumerate() {
            let lacks = match symbol.kind {
                SymbolKind::Function | SymbolKind::Task => {
                    let completed = symbol
                        .members
                        .is_some_and(|inner| self.out_of_block_bodies.contains_key(&inner));
                    (self.extern_methods.contains(&id) && !completed).then_some(("method", "body"))
                }
                SymbolKind::Constraint => {
                    let prototype = ast::ConstraintDecl::cast(symbol.node.clone())
                        .is_some_and(|declared| declared.is_extern() && declared.block().is_none());
                    (prototype && !self.out_of_block_constraints.contains_key(&id))
                        .then_some(("constraint", "block"))
                }
                _ => None,
            };
            let Some((noun, part)) = lacks else {
                continue;
            };
            let Some(class) = self.scopes[symbol.scope]
                .element
                .map(|element| &self.elements[element])
            else {
                continue;
            };
            let named = (class.name.clone(), symbol.name.clone());
            if class.interface_class || self.refused_outside.contains(&named) {
                continue;
            }
            let (class, name) = named;
            missing.push((
                symbol.file,
                build::named_range(&symbol.node),
                format!(
                    "the {noun} `{name}` of `{class}` is declared `extern`, and no declaration outside the class gives it a {part} ({name})"
                ),
            ));
        }
        for (file, at, message) in missing {
            self.error(file, at, message);
        }
    }

    /// Reads the names of the block of a constraint in the scope of its
    /// class, wherever the block is written (IEEE 1800 §18.5.1).
    fn walk_constraint_block(&mut self, class: ScopeId, file: FileId, constraint: &SyntaxNode) {
        if let Some(block) = constraint.child_node(CONSTRAINT_BLOCK) {
            self.walk(class, file, &block);
        }
    }

    /// Wildcard activation and reference resolution both follow the
    /// source-order decision made at an implicit-net position (§6.10). With
    /// `site`, a name that `bind` directives introduce is the one that
    /// instance has, and is not found where it has none.
    fn lookup_at(
        &self,
        scope: ScopeId,
        name: &str,
        used: Option<Use>,
        site: Option<InstanceId>,
    ) -> Result<(SymbolId, Option<WildcardBinding>), Miss> {
        let net_scope = used
            .and_then(|at| self.implicit_net_uses.get(&at))
            .cloned()
            .transpose()?;
        let bound: Vec<_> = site.map_or_else(Vec::new, |site| {
            self.bound_names(scope, name)
                .map(|symbol| (symbol, self.declaration_in(symbol, site)))
                .collect()
        });
        let tables = Tables {
            bound: &bound,
            ..self.tables()
        };
        lookup_with_net_scope(&tables, scope, name, used, net_scope)
    }

    /// The simple name `name` as seen from `scope`; `used` is where, so
    /// that a declaration which follows the use is not found.
    fn lookup(&mut self, scope: ScopeId, name: &str, used: Option<Use>) -> Result<SymbolId, Miss> {
        self.lookup_in(scope, name, used, None)
    }

    /// [`Self::lookup`] in the instance `site`, when it is given.
    fn lookup_in(
        &mut self,
        scope: ScopeId,
        name: &str,
        used: Option<Use>,
        site: Option<InstanceId>,
    ) -> Result<SymbolId, Miss> {
        let (symbol, wildcard) = self.lookup_at(scope, name, used, site)?;
        if let Some(binding) = wildcard {
            self.record_wildcard(name, used.map(|at| (at, at)), symbol, binding);
        }
        Ok(symbol)
    }

    /// The symbols `bind` directives introduce as `name` in the scopes
    /// around a use in `scope`.
    fn bound_names<'a>(
        &'a self,
        scope: ScopeId,
        name: &'a str,
    ) -> impl Iterator<Item = SymbolId> + 'a {
        let start = (!self.bound.is_empty()).then_some(scope);
        std::iter::successors(start, |&scope| self.scopes[scope].parent)
            .filter_map(move |scope| self.scopes[scope].symbols.get(name).copied())
            .filter(|symbol| self.bound.contains_key(symbol))
    }

    /// The declaration `symbol` stands for in the instance `reader`. A name
    /// that `bind` directives introduce is declared by the one that binds
    /// into that instance, and by none in the others (§23.11).
    fn declaration_in(&self, symbol: SymbolId, reader: InstanceId) -> Option<SymbolId> {
        match self.bound.get(&symbol) {
            Some(name) => name
                .at
                .get(&self.declaring_instance(symbol, reader))
                .copied(),
            None => Some(symbol),
        }
    }

    /// Whether a `bind` directive makes the declaration `symbol`.
    fn is_bound_declaration(&self, symbol: SymbolId) -> bool {
        let Symbol { scope, name, .. } = &self.symbols[symbol];
        self.scopes[*scope]
            .symbols
            .get(name)
            .and_then(|shared| self.bound.get(shared))
            .is_some_and(|name| name.declarations.values().any(|&id| id == symbol))
    }

    /// The target's own declarations precede all the actuals. Among the
    /// connections the source order of implicit nets still applies (§6.5,
    /// §6.10), and a later declaration cannot repair a connection forbidden
    /// at this site (§22.8).
    fn bound_actual(
        &self,
        scope: ScopeId,
        name: &str,
        at: Use,
        site: InstanceId,
    ) -> Result<SymbolId, Miss> {
        if self
            .forbidden_bound_nets
            .get(&at)
            .is_some_and(|sites| sites.contains(&site))
        {
            return Err(Miss::ForbiddenNet);
        }
        let (symbol, _) = self.lookup_at(scope, name, None, Some(site))?;
        let declaration = &self.symbols[symbol];
        if self.scopes[declaration.scope].bound_nets.contains(&symbol)
            && !at.follows(declaration.file, &declaration.node)
        {
            return Err(Miss::DeclaredLater(symbol));
        }
        Ok(symbol)
    }

    /// The simple name `name` in each instance that reads it in `scope`, or
    /// in `site` alone. The lookup in one instance does not see what a `bind`
    /// directive declares in another (§23.11).
    fn read_name(
        &mut self,
        scope: ScopeId,
        name: &str,
        file: FileId,
        node: &SyntaxNode,
        site: Option<InstanceId>,
    ) -> Read {
        let used = self.used(file, node);
        let at = Use::at(file, node);
        if self.bound_names(scope, name).next().is_none()
            && !self.forbidden_bound_nets.contains_key(&at)
        {
            return Read::Shared(self.lookup(scope, name, used));
        }
        let sites = self.reference_sites(scope, &site).to_vec();
        let mut read = |site| match self.in_bind {
            InBind::Target => self.bound_actual(scope, name, at, site),
            _ => self.lookup_in(scope, name, used, Some(site)),
        };
        let found: Vec<_> = sites.into_iter().map(|site| (site, read(site))).collect();
        let shared = match found.first() {
            Some((_, first)) if found.iter().all(|(_, read)| read == first) => first.clone(),
            Some(_) => return Read::Each(found),
            // No instance reads the name.
            None => self.lookup(scope, name, used),
        };
        match shared {
            Ok(symbol) if self.is_bound_declaration(symbol) => Read::Each(found),
            shared => Read::Shared(shared),
        }
    }

    /// The class of the built-in package `std` that `name` is, where `miss`
    /// says nothing else is, in a file `file` whose language has the
    /// package. The package is imported by wildcard into every compilation
    /// unit, and its names are available "unless they are redefined by user
    /// code" (§26.7): it is no wildcard import of `$unit`, so that no name a
    /// user package exports is ambiguous with it (§26.3), and it is searched
    /// where the grammar has a type or a name before `::`, so that a variable
    /// left undeclared is reported and not taken for the class of its name.
    ///
    /// A declaration or an import of the name in `$unit` that follows the use
    /// is illegal once the use has made the name of `std` visible there
    /// (§26.3), and stays reported as it is with no `std`. A `bind` directive
    /// sees nothing "present or imported into $unit" (§23.11).
    fn std_class(&self, file: FileId, name: &str, miss: &Miss) -> Option<SymbolId> {
        if matches!(miss, Miss::Ambiguous(_))
            || self.in_bind != InBind::None
            || !self.has_std(file)
            || self.scopes[self.unit].symbols.contains_key(name)
        {
            return None;
        }
        exported(&self.tables(), self.std?, name)
    }

    /// Whether the language of a file has the package `std`: IEEE 1364 has
    /// no packages.
    fn has_std(&self, file: FileId) -> bool {
        self.files[file].parse.syntax().language() == Language::SystemVerilog
    }

    /// [`Self::lookup`] for a name written as a type, which can be a class
    /// of `std` (§26.7).
    fn lookup_type(
        &mut self,
        scope: ScopeId,
        file: FileId,
        name: &str,
        used: Option<Use>,
    ) -> Result<SymbolId, Miss> {
        self.lookup(scope, name, used)
            .or_else(|miss| self.std_class(file, name, &miss).ok_or(miss))
    }

    /// Whether the path `node` is written where the grammar has a type: a
    /// data type, a class type, as after `extends`, or the type of a cast
    /// (A.2.2.1, A.8.4). A node does not know the one it is in, so it is
    /// found from the root of its file.
    fn is_written_as_type(&self, file: FileId, node: &SyntaxNode) -> bool {
        let start = node.text_range().start;
        let mut parent = self.files[file].parse.syntax();
        while let Some(child) = parent
            .children()
            .find(|child| child.text_range().contains(start))
        {
            if child == *node {
                return match parent.kind() {
                    DATA_TYPE | CLASS_TYPE => true,
                    CAST_EXPR => parent.children().next().as_ref() == Some(node),
                    _ => false,
                };
            }
            parent = child;
        }
        false
    }

    fn record_wildcard(
        &mut self,
        name: &str,
        positions: Option<(Use, Use)>,
        symbol: SymbolId,
        binding: WildcardBinding,
    ) {
        if let Some((reference, visible_from)) = positions {
            self.scopes[binding.scope].active_wildcards.insert(
                name.to_owned(),
                ActiveWildcard {
                    symbol,
                    package: binding.packages[0],
                    reference,
                    visible_from,
                },
            );
        }
        if self.scopes[binding.scope].kind == ScopeKind::Package {
            for package in binding.packages {
                self.scopes[binding.scope]
                    .imported
                    .entry(package)
                    .or_default()
                    .insert(name.to_owned(), symbol);
            }
        }
    }

    /// The first reference makes a wildcard candidate locally visible
    /// (§26.3). Collect lexical uses in source order because type and name
    /// resolution visit different kinds of references in separate passes,
    /// and a nested scope can use a name before a later use in its parent.
    fn resolve_bases_and_wildcards(
        &mut self,
        scopes: &mut Vec<ScopeId>,
        exports: Vec<(Use, OrderedUse)>,
        bases: &mut Vec<BaseList>,
    ) {
        let collect_names = !self.scopes[self.unit].wildcard_imports.is_empty()
            || scopes.iter().any(|&scope| {
                !self.scopes[scope].wildcard_imports.is_empty()
                    || self.out_of_block.contains_key(&scope)
            });
        let mut simple_types = BTreeMap::new();
        self.wildcard_uses = Some(exports);
        for &scope in scopes.iter() {
            self.collect_ordered_uses(scope, collect_names, &mut simple_types);
        }
        let mut ordered = BTreeMap::<Use, Vec<OrderedUse>>::new();
        for (used, action) in self.wildcard_uses.take().unwrap() {
            ordered.entry(used).or_default().push(action);
        }
        // At an extends clause, earlier references have selected any wildcard
        // base. Subsequent uses in the class can now find its inherited members.
        // Bind external methods and constraints at their definitions, after the
        // same earlier uses and bases. Their newly collected bodies also
        // contribute uses.
        while let Some((used, actions)) = ordered.pop_first() {
            for action in actions {
                match action {
                    OrderedUse::Name(scope, name) => {
                        let found = match simple_types.get(&(scope, used)) {
                            Some(&index) => self.lookup_simple_type(
                                scope,
                                &self.types[scope][index],
                                &name,
                                Some(used),
                            ),
                            None => self.lookup_at(scope, &name, Some(used), None),
                        };
                        if let Ok((symbol, Some(binding))) = found {
                            self.record_wildcard(&name, Some((used, used)), symbol, binding);
                        }
                    }
                    OrderedUse::Instantiation { scope, node, bound } => {
                        let Some((element, _)) = self.instantiated(scope, used.file, &node) else {
                            continue;
                        };
                        // The checker name binds where the directive is written.
                        // A bound instance's connections are read in its target (§23.11).
                        if !bound {
                            for (at, name) in
                                self.wildcard_connection_uses(element, scope, used.file, &node)
                            {
                                ordered.entry(at).or_default().push(name);
                            }
                        }
                    }
                    OrderedUse::Base {
                        derived,
                        base,
                        first,
                        clause,
                    } => {
                        if let Some((target, site)) =
                            self.resolve_base(derived, &base, first, clause)
                        {
                            bases[derived].entry(target).or_insert(site);
                        }
                    }
                    OrderedUse::Export {
                        element,
                        package,
                        member,
                        item,
                    } => {
                        self.resolve_named_export(element, package, member, &item, used);
                    }
                    OrderedUse::External {
                        scope,
                        file,
                        node,
                        completes: OutsideClass::Constraint,
                    } => {
                        let Some(class) = self.resolve_external_constraint(scope, file, &node)
                        else {
                            self.refuse_outside(&node);
                            continue;
                        };
                        self.wildcard_uses = Some(Vec::new());
                        self.walk_constraint_block(class, file, &node);
                        for (used, action) in self.wildcard_uses.take().unwrap() {
                            ordered.entry(used).or_default().push(action);
                        }
                    }
                    OrderedUse::External {
                        scope,
                        file,
                        node,
                        completes: OutsideClass::Method(kind),
                    } => {
                        let first_new_scope = self.scopes.len();
                        let Some((inner, existing_types)) =
                            self.resolve_out_of_block(scope, file, node.clone(), kind)
                        else {
                            self.refuse_outside(&node);
                            continue;
                        };
                        self.resolve_imports(inner);
                        let new_scopes = first_new_scope..self.scopes.len();
                        for scope in new_scopes.clone() {
                            self.index_scope(scope);
                            self.resolve_imports(scope);
                        }
                        bases.resize_with(self.elements.len(), BaseList::new);
                        self.wildcard_uses = Some(Vec::new());
                        // The leading type was queued in the declaring scope;
                        // the arguments and body belong to the class method.
                        let name_start = node.child_node(NAME).unwrap().text_range().start;
                        for child in node
                            .children()
                            .filter(|child| child.text_range().end > name_start)
                        {
                            self.walk_child(inner, file, &node, child);
                        }
                        self.collect_ordered_type_uses(inner, existing_types, &mut simple_types);
                        for scope in new_scopes.clone() {
                            self.collect_ordered_uses(scope, true, &mut simple_types);
                        }
                        scopes.extend(new_scopes);
                        for (used, action) in self.wildcard_uses.take().unwrap() {
                            ordered.entry(used).or_default().push(action);
                        }
                    }
                }
            }
        }
    }

    fn collect_ordered_uses(
        &mut self,
        scope: ScopeId,
        collect_names: bool,
        simple_types: &mut BTreeMap<(ScopeId, Use), usize>,
    ) {
        if let Some(derived) = self.scopes[scope].element {
            if let Some(class) = ClassDecl::cast(self.elements[derived].node.clone()) {
                for (index, base) in class.extends().enumerate() {
                    let used = Use::at(self.elements[derived].file, base.syntax());
                    self.wildcard_uses.as_mut().unwrap().push((
                        used,
                        OrderedUse::Base {
                            derived,
                            base,
                            first: index == 0,
                            clause: Clause::Extends,
                        },
                    ));
                }
                for class_type in class.implements() {
                    let used = Use::at(self.elements[derived].file, class_type.syntax());
                    self.wildcard_uses.as_mut().unwrap().push((
                        used,
                        OrderedUse::Base {
                            derived,
                            base: class_type,
                            first: false,
                            clause: Clause::Implements,
                        },
                    ));
                }
            }
        }
        for (file, node, completes) in self.out_of_block.remove(&scope).unwrap_or_default() {
            let Some(path) = outside_class_name(&node) else {
                continue;
            };
            // Read a leading return type at its position before the qualifier.
            for child in node
                .children()
                .filter(|child| child.text_range().end <= path.text_range().start)
            {
                self.walk_child(scope, file, &node, child);
            }
            self.wildcard_uses.as_mut().unwrap().push((
                Use::at(file, &path),
                OrderedUse::External {
                    scope,
                    file,
                    node,
                    completes,
                },
            ));
        }
        if collect_names {
            self.resolve_names(scope);
            self.collect_ordered_type_uses(scope, 0, simple_types);
        }
    }

    fn collect_ordered_type_uses(
        &mut self,
        scope: ScopeId,
        start: usize,
        simple_types: &mut BTreeMap<(ScopeId, Use), usize>,
    ) {
        for (index, pending) in self.types[scope].iter().enumerate().skip(start) {
            let Some(&symbol) = pending.symbols.first() else {
                continue;
            };
            let file = self.symbols[symbol].file;
            let (name, simple) = if pending.node.kind() == PATH_EXPR {
                let parsed = path::parse(&pending.node);
                (
                    Self::lexical_path_use(self.unit, scope, file, &parsed),
                    parsed.segments.len() == 1,
                )
            } else {
                (
                    path::identifier(&pending.node)
                        .map(|name| (Use::at(file, &pending.node), OrderedUse::Name(scope, name))),
                    true,
                )
            };
            // The walk can collect this same type as a path expression.
            // Both entries must use type lookup rather than value lookup.
            if let Some((used, _)) = &name {
                if simple {
                    simple_types.insert((scope, *used), index);
                }
            }
            self.wildcard_uses.as_mut().unwrap().extend(name);
        }
    }

    /// A locally visible wildcard name conflicts with a subsequent local
    /// declaration or an explicit import of a different symbol (§26.3).
    fn check_wildcard_conflicts(&mut self) {
        let mut conflicts = Vec::new();
        for scope in &self.scopes {
            for (name, active) in &scope.active_wildcards {
                let Some(&symbol) = scope.symbols.get(name) else {
                    continue;
                };
                let definition = &self.symbols[symbol];
                let explicit = scope.explicit_import_sites.get(name);
                let (file, node) = match explicit {
                    Some((file, node)) if symbol != active.symbol => (*file, node),
                    Some(_) => continue,
                    None => (definition.file, &definition.node),
                };
                if active.visible_from.follows(file, node) {
                    continue;
                }
                let package = &self.elements[active.package].name;
                let range = node.text_range();
                let used = active.reference;
                let reference =
                    self.position(used.file, super::TextRange::new(used.start, used.start));
                let reference = if used.file == file {
                    reference
                } else {
                    format!("{}:{reference}", self.files[used.file].name)
                };
                let message = if explicit.is_some() {
                    format!(
                        "explicit import of `{name}` conflicts with the wildcard import from package `{package}` made locally visible by the reference at {reference}"
                    )
                } else {
                    format!(
                        "`{name}` is declared after a reference made it locally visible from package `{package}` by wildcard import: a later declaration of the name in the scope is illegal (the reference is at {reference})"
                    )
                };
                conflicts.push((file, range, message));
            }
        }
        for (file, range, message) in conflicts {
            self.error(file, range, message);
        }
    }

    /// Where the name `node` is used, for the order of declarations; `None`
    /// in the port list of a module header, whose names bind to the
    /// declarations of the body wherever those are written (§23.2.2.1),
    /// and in a `bind` directive, whose names are read at the end of its
    /// target scope and whose target instance may be declared after it
    /// (§23.11).
    fn used(&self, file: FileId, node: &SyntaxNode) -> Option<Use> {
        (!self.binding_ports && self.in_bind == InBind::None).then(|| Use::at(file, node))
    }

    /// The diagnostic of a name used before its declaration: what is
    /// declared, and where, with the file when it is not the file of the use.
    fn used_before(&self, symbol: SymbolId, file: FileId) -> String {
        let declaration = &self.symbols[symbol];
        let kind = declaration.kind.as_str();
        let kind = kind
            .strip_prefix("an ")
            .or_else(|| kind.strip_prefix("a "))
            .unwrap_or(kind);
        let (declared_file, declared_node) = declaration.declared_from();
        let where_ = self.position(declared_file, declared_node.text_range());
        let where_ = if declared_file == file {
            where_
        } else {
            format!("{}:{where_}", self.files[declared_file].name)
        };
        format!(
            "`{}` is used before its declaration: the {kind} is declared at {where_}",
            declaration.name
        )
    }

    /// Reports the instances in which `name`, written in the path `text`, is
    /// not found while other instances find it or miss it for another reason,
    /// once for each reason.
    fn miss_in(
        &mut self,
        file: FileId,
        node: &SyntaxNode,
        name: &str,
        text: &str,
        missing: Vec<(InstanceId, Miss)>,
    ) {
        let mut reasons: Vec<(Miss, Vec<InstanceId>)> = Vec::new();
        for (reader, miss) in missing {
            match reasons.iter_mut().find(|(reason, _)| *reason == miss) {
                Some((_, readers)) => readers.push(reader),
                None => reasons.push((miss, vec![reader])),
            }
        }
        for (miss, readers) in reasons {
            let place = self.among(&readers);
            let message = match miss {
                Miss::NotFound => format!("`{name}` is not declared {place} ({text})"),
                Miss::ForbiddenNet => format!(
                    "`{name}` is not declared {place}, and `default_nettype none` forbids an implicit net ({text})"
                ),
                Miss::DeclaredLater(symbol) => {
                    format!("{}, {place} ({text})", self.used_before(symbol, file))
                }
                Miss::Ambiguous(packages) => {
                    let names: Vec<&str> = packages
                        .iter()
                        .map(|&package| self.elements[package].name.as_str())
                        .collect();
                    format!(
                        "`{name}` is ambiguous {place}: it is exported by {} ({text})",
                        join(&names)
                    )
                }
            };
            self.error(file, node.text_range(), message);
        }
    }

    fn miss(&mut self, file: FileId, node: &SyntaxNode, name: &str, miss: Miss) {
        let range = node.text_range();
        match miss {
            Miss::NotFound => {
                // A package is in a name space of its own (§3.13): it is
                // no declaration of `$unit`, and where nothing else has
                // the name, the report says what the name is.
                let package = self.package_seen(file, name).map(|_| {
                    format!(
                        "`{name}` is a package, which a simple name does not refer to: its names are read with `::` or through an import (§3.13, §26.3)"
                    )
                });
                let message = if self.in_bind == InBind::Instance {
                    format!("`{name}` is not declared: {BIND_TARGET}")
                } else if self.in_bind == InBind::Target
                    && self.scopes[self.unit].symbols.contains_key(name)
                {
                    format!(
                        "`{name}` is declared in the compilation unit: a `bind` directive reads its names in its target scope, which does not see the declarations of `$unit` (§23.11)"
                    )
                } else if let Some(package) = package {
                    package
                } else if self.in_bind == InBind::None {
                    format!(
                        "`{name}` is not declared: no declaration in this scope, its enclosing scopes, `$unit` or a package import"
                    )
                } else {
                    format!(
                        "`{name}` is not declared: a `bind` directive reads its names in its target scope, in that scope, its package imports and the instances that enclose it (§23.11)"
                    )
                };
                self.error(file, range, message);
            }
            Miss::ForbiddenNet => self.error(
                file,
                range,
                format!(
                    "`{name}` is not declared, and `default_nettype none` forbids an implicit net"
                ),
            ),
            Miss::DeclaredLater(symbol) => {
                let message = self.used_before(symbol, file);
                self.error(file, range, message);
            }
            Miss::Ambiguous(packages) => {
                let names: Vec<&str> = packages
                    .iter()
                    .map(|&package| self.elements[package].name.as_str())
                    .collect();
                self.error(
                    file,
                    range,
                    format!("`{name}` is ambiguous: it is exported by {}", join(&names)),
                );
            }
        }
    }

    fn resolve_imports(&mut self, scope: ScopeId) {
        for index in 0..self.scopes[scope].wildcard_imports.len() {
            let import = &self.scopes[scope].wildcard_imports[index];
            if import.package.is_none() {
                let file = import.file;
                let node = import.node.clone();
                let (package, _, _) = import_parts(&node);
                self.scopes[scope].wildcard_imports[index].package =
                    package.and_then(|name| self.package(scope, file, &name, &node));
            }
        }
        for (placeholder, node, file) in std::mem::take(&mut self.explicit_imports[scope]) {
            let (Some(package_name), Some(name), _) = import_parts(&node) else {
                continue;
            };
            let Some(package) = self.package(scope, file, &package_name, &node) else {
                continue;
            };
            let Some(original) = exported(&self.tables(), package, &name) else {
                self.error(
                    file,
                    node.text_range(),
                    format!("`{name}` is not exported by package `{package_name}`"),
                );
                continue;
            };
            let first = self.scopes[scope].symbols[&name];
            if first != placeholder && first != original {
                self.error(
                    file,
                    node.text_range(),
                    format!("explicit imports of `{name}` refer to different declarations"),
                );
            } else {
                self.scopes[scope].symbols.insert(name.clone(), original);
                self.scopes[scope]
                    .explicit_import_sites
                    .entry(name.clone())
                    .or_insert((file, node));
                if self.scopes[scope].kind == ScopeKind::Package {
                    self.scopes[scope]
                        .imported
                        .entry(package)
                        .or_default()
                        .insert(name, original);
                }
            }
        }
    }

    /// The package named `name`. The package name space unifies the
    /// packages of every compilation unit and is apart from the name space
    /// of the compilation-unit scope (IEEE 1800 §3.13): a package is none
    /// of the declarations of `$unit`, and the search of a simple name
    /// does not find one.
    pub(super) fn package_named(&self, name: &str) -> Option<ElementId> {
        let &symbol = self.packages.get(name)?;
        match self.symbols[symbol].kind {
            SymbolKind::Element(package) => Some(package),
            _ => None,
        }
    }

    /// [`Self::package_named`] as a file sees it: one read as Verilog-2005
    /// has no built-in package.
    fn package_seen(&self, file: FileId, name: &str) -> Option<ElementId> {
        self.package_named(name)
            .filter(|&package| Some(package) != self.std || self.has_std(file))
    }

    /// The name before `::` as seen from `scope` (IEEE 1800 §23.7.1): "If
    /// the prefix name can be resolved using the normal scope resolution
    /// rules, the `::` shall denote the class scope resolution operator.
    /// Otherwise the `::` shall denote the package scope resolution
    /// operator." What the scope rules find is the prefix, whatever it
    /// declares; a name they do not resolve, as one declared after its use
    /// is not (§6.5), is the package of that name. A name two wildcard
    /// imports export is ambiguous to those rules, which is not a name
    /// they do not find. A class of `std` is found after the packages, as a
    /// package of its name is a declaration of the user (§26.7).
    fn lookup_prefix(
        &mut self,
        scope: ScopeId,
        name: &str,
        used: Option<Use>,
    ) -> Result<SymbolId, Miss> {
        let found = self.lookup(scope, name, used);
        let file = used.map_or(self.scopes[scope].file, |used| used.file);
        self.prefix_or_package(file, name, found)
    }

    /// What the name before `::` is, where the scope rules give `found`
    /// ([`Self::lookup_prefix`]).
    fn prefix_or_package(
        &self,
        file: FileId,
        name: &str,
        found: Result<SymbolId, Miss>,
    ) -> Result<SymbolId, Miss> {
        match (&found, self.packages.get(name)) {
            (Err(Miss::NotFound | Miss::DeclaredLater(_)), Some(&package)) => Ok(package),
            _ => found.or_else(|miss| self.std_class(file, name, &miss).ok_or(miss)),
        }
    }

    /// The package `name` names as seen from `scope`; an error when it
    /// names none. An import or an export names a package by its grammar
    /// (A.2.1.3), so the package name space is read first, whatever the
    /// scope declares with the name.
    fn package(
        &mut self,
        scope: ScopeId,
        file: FileId,
        name: &str,
        node: &SyntaxNode,
    ) -> Option<ElementId> {
        if let Some(package) = self.package_named(name) {
            return Some(package);
        }
        match self.lookup(scope, name, self.used(file, node)) {
            Ok(symbol) => match self.symbols[symbol].kind {
                SymbolKind::Element(element) => {
                    let what = self.elements[element].kind.with_article();
                    self.error(
                        file,
                        node.text_range(),
                        format!("`{name}` is {what}, not a package"),
                    );
                    None
                }
                _ => {
                    let what = self.symbols[symbol].kind.as_str();
                    self.error(
                        file,
                        node.text_range(),
                        format!("`{name}` is {what}, not a package"),
                    );
                    None
                }
            },
            Err(miss) => {
                self.miss(file, node, name, miss);
                None
            }
        }
    }

    /// Collect named exports alongside other lexical uses. An export may
    /// precede its import (§26.6), in which case it binds as the import enters
    /// scope. A local declaration after both cannot supply that binding.
    fn collect_exports(&mut self, element: ElementId) -> Vec<(Use, OrderedUse)> {
        let scope = self.elements[element].scope;
        let file = self.elements[element].file;
        let mut uses = Vec::new();
        for declaration in self.scopes[scope].exports.clone() {
            for item in declaration.child_nodes(IMPORT_ITEM) {
                let (Some(name), member, _) = import_parts(&item) else {
                    continue;
                };
                let Some(package) = self.package(scope, file, &name, &item) else {
                    continue;
                };
                self.elements[element].exports.push(Export::new(
                    package,
                    member.clone(),
                    item.clone(),
                ));
                let Some(member) = member else { continue };
                let current = &self.scopes[scope];
                let explicit = current
                    .explicit_import_sites
                    .get(&member)
                    .filter(|_| {
                        current
                            .imported
                            .get(&package)
                            .is_some_and(|imports| imports.contains_key(&member))
                    })
                    .map(|(file, node)| (*file, node));
                let import = current
                    .wildcard_imports
                    .iter()
                    .filter(|import| import.package == Some(package))
                    .map(|import| (import.file, &import.node))
                    .chain(explicit)
                    .map(|(file, node)| Use {
                        file,
                        start: node.text_range().end,
                    })
                    .min();
                if let Some(import) = import {
                    let used = Use::at(file, &item).max(import);
                    uses.push((
                        used,
                        OrderedUse::Export {
                            element,
                            package,
                            member,
                            item,
                        },
                    ));
                } else {
                    self.error(file, item.text_range(), format!("cannot export `{name}::{member}`: it is not imported from that package"));
                }
            }
        }
        uses
    }

    fn resolve_named_export(
        &mut self,
        element: ElementId,
        package: ElementId,
        member: String,
        item: &SyntaxNode,
        used: Use,
    ) {
        let scope = self.elements[element].scope;
        let tables = self.tables();
        let binding = lookup(&tables, scope, &member, Some(used))
            .ok()
            .filter(|(symbol, _)| Some(*symbol) == exported(&tables, package, &member));
        if let Some((symbol, wildcard)) = binding {
            if let Some(binding) = wildcard {
                let reference = Use::at(self.elements[element].file, item);
                self.record_wildcard(&member, Some((reference, used)), symbol, binding);
            }
            self.elements[element].reexports.insert(member, symbol);
        } else {
            let name = &self.elements[package].name;
            self.error(
                self.elements[element].file,
                item.text_range(),
                format!("cannot export `{name}::{member}`: it is not imported from that package"),
            );
        }
    }

    /// A wildcard export publishes only names actually imported by the
    /// finished package, including uses in its last method body (§26.6).
    fn resolve_exports(&mut self, element: ElementId) {
        let package = &mut self.elements[element];
        let scope = &self.scopes[package.scope];
        let all = scope
            .exports
            .iter()
            .any(|decl| decl.child_node(IMPORT_ITEM).is_none());
        for (source, imports) in &scope.imported {
            if all
                || package
                    .exports
                    .iter()
                    .any(|export| export.package == *source && export.item.is_none())
            {
                for (name, &symbol) in imports {
                    // A later, conflicting explicit import cannot replace the
                    // wildcard binding that was already made locally visible.
                    if scope
                        .active_wildcards
                        .get(name)
                        .is_none_or(|active| active.symbol == symbol)
                    {
                        package.reexports.insert(name.clone(), symbol);
                    }
                }
            }
        }
    }

    /// Chooses the binding of a simple type name before activating any
    /// wildcard import. Interface declarations have their own namespace.
    fn lookup_simple_type(
        &self,
        scope: ScopeId,
        pending: &PendingType,
        name: &str,
        used: Option<Use>,
    ) -> Result<(SymbolId, Option<WildcardBinding>), Miss> {
        let lexical = lookup(&self.tables(), scope, name, used);
        // In `bus.m bus`, lexical lookup can find the port itself. Look
        // up its interface just as an instantiation of `bus` would.
        let Some(interface) = self.visible_definition(scope, name).filter(|&symbol| {
            matches!(self.symbols[symbol].kind, SymbolKind::Element(id) if self.is_interface(id))
        }) else {
            return lexical.or_else(|miss| self.std_type(pending, name, miss));
        };
        let is_port = pending
            .symbols
            .iter()
            .any(|&symbol| matches!(self.symbols[symbol].kind, SymbolKind::InterfacePort { .. }));
        let data_type =
            lexical
                .as_ref()
                .is_ok_and(|&(symbol, _)| match self.symbols[symbol].kind {
                    SymbolKind::Typedef { .. }
                    | SymbolKind::TypeParam { .. }
                    | SymbolKind::Nettype => true,
                    SymbolKind::Element(element) => {
                        self.elements[element].kind == ElementKind::Class
                    }
                    _ => false,
                });
        if is_port
            || (pending.interface_candidate
                && !data_type
                && !matches!(lexical, Err(Miss::Ambiguous(_))))
            || matches!(lexical, Err(Miss::NotFound))
        {
            Ok((interface, None))
        } else {
            lexical.or_else(|miss| self.std_type(pending, name, miss))
        }
    }

    /// The class of `std` a declaration names as its type (§26.7), or `miss`
    /// when it names none.
    fn std_type(
        &self,
        pending: &PendingType,
        name: &str,
        miss: Miss,
    ) -> Result<(SymbolId, Option<WildcardBinding>), Miss> {
        let file = self.symbols[pending.symbols[0]].file;
        match self.std_class(file, name, &miss) {
            Some(class) => Ok((class, None)),
            None => Err(miss),
        }
    }

    /// Decides what each declaration with a named type of the scope
    /// declares: an instance when the type is an interface, a value with
    /// members when the type is a typedef or a class.
    fn resolve_types(&mut self, scope: ScopeId) {
        let file = self.scopes[scope].file;
        self.type_defaults(scope, file);
        for pending in std::mem::take(&mut self.types[scope]) {
            self.resolve_declared_type(scope, pending);
        }
    }

    /// [`Self::resolve_types`] for one declaration.
    fn resolve_declared_type(&mut self, scope: ScopeId, pending: PendingType) {
        let Some(&first) = pending.symbols.first() else {
            return;
        };
        let file = self.symbols[first].file;
        let Some(name) = path::identifier(&pending.node) else {
            return;
        };
        let is_port = pending
            .symbols
            .iter()
            .any(|&symbol| matches!(self.symbols[symbol].kind, SymbolKind::InterfacePort { .. }));
        let mut target = None;
        let mut qualified = Vec::new();
        let parsed = path::parse(&pending.node);
        let binding = if parsed.segments.len() > 1 {
            let Resolved {
                target,
                scope_arguments,
                ..
            } = self.resolve_path(scope, file, &pending.node, &parsed, PathUse::Value, None);
            qualified = scope_arguments;
            match target {
                Some(Target::Symbol(id)) => Ok(id),
                Some(Target::Scope(id)) if self.scopes[id].kind == ScopeKind::Class => {
                    self.class_symbol(id).ok_or(Miss::NotFound)
                }
                _ => {
                    // A field whose type depends on a type parameter must
                    // be checked when that parameter's type is known (§7.2).
                    if let Some(held) = self
                        .dependent_scopes
                        .get_mut(&(source_loc(file, &pending.node), scope))
                    {
                        held.field_type =
                            self.scopes[self.symbols[first].scope].kind == ScopeKind::Struct;
                    }
                    self.typed.push(pending.node.clone());
                    self.references.push(Reference {
                        node: pending.node,
                        scope,
                        file,
                        target: None,
                        instance: None,
                        sites: Vec::new(),
                    });
                    return;
                }
            }
        } else {
            let used = self.used(file, &pending.node);
            self.lookup_simple_type(scope, &pending, &name, used)
                .map(|(symbol, wildcard)| {
                    if let Some(wildcard) = wildcard {
                        self.record_wildcard(&name, used.map(|at| (at, at)), symbol, wildcard);
                    }
                    symbol
                })
        };
        match binding {
            Ok(symbol) => {
                target = Some(symbol);
                for &declared in &pending.symbols {
                    let Some(node) = self.typed_net_ports.remove(&declared) else {
                        continue;
                    };
                    let port = &self.symbols[declared];
                    if self.symbols[symbol].kind == SymbolKind::Nettype {
                        self.nettype_declarations
                            .insert((file, node.text_range().start));
                    } else if matches!(
                        port.kind,
                        SymbolKind::Port {
                            direction: Direction::Input | Direction::Inout
                        }
                    ) {
                        // An `output` may be a variable of any type; an
                        // `input` or `inout` is a net. Report the later of
                        // the two declarations.
                        let (mut first, mut second) = (port.node.text_range(), node.text_range());
                        let mut kind = port.kind.as_str();
                        if second.start < first.start {
                            std::mem::swap(&mut first, &mut second);
                            kind = SymbolKind::Var.as_str();
                        }
                        let message = format!(
                            "`{}` is already declared in this scope as {kind}; the first declaration is at {}",
                            port.name,
                            self.position(port.file, first)
                        );
                        self.error(file, second, message);
                    }
                }
                if pending.delayed && self.symbols[symbol].kind != SymbolKind::Nettype {
                    self.error(
                        file,
                        pending.node.text_range(),
                        format!(
                            "`{}` is not a net type; only a net of a user-defined nettype takes a delay after its type name (§A.2.1.3)",
                            parsed.text()
                        ),
                    );
                }
                match self.symbols[symbol].kind {
                    SymbolKind::Nettype
                        if Self::virtual_type(pending.data_type.as_ref()).is_some() =>
                    {
                        self.error(
                            file,
                            pending.node.text_range(),
                            format!(
                                "`{}` is a net type, not an interface; a virtual interface names an interface (§25.9)",
                                parsed.text()
                            ),
                        );
                    }
                    SymbolKind::Nettype
                        if pending.net || self.symbols[first].kind == SymbolKind::Nettype =>
                    {
                        self.declare_of_nettype(file, symbol, &pending);
                    }
                    SymbolKind::Element(element)
                        if self.elements[element].kind == ElementKind::Interface =>
                    {
                        if let Some(class) = Self::virtual_type(pending.data_type.as_ref()) {
                            self.declare_virtual_interfaces(
                                scope, file, element, symbol, &class, &pending,
                            );
                        } else {
                            self.declare_interface(element, file, &pending);
                        }
                    }
                    SymbolKind::Element(element)
                        if self.elements[element].kind == ElementKind::Class =>
                    {
                        // `virtual C` names a virtual interface, whose name
                        // shall be an interface's (A.2.2.1, §25.9); a class
                        // is not one.
                        if let Some(range) = Self::virtual_type(pending.data_type.as_ref())
                            .and_then(|class| class.syntax().child_node(PATH_EXPR))
                            .map(|path| path.text_range())
                        {
                            self.error(
                                file,
                                range,
                                format!(
                                    "`{name}` is a class, not an interface; a virtual interface names an interface (§25.9)"
                                ),
                            );
                        }
                        for &declared in &pending.symbols {
                            self.type_bindings.insert(declared, symbol);
                        }
                        if let Some(reference) = self.class_type_reference(
                            scope,
                            file,
                            &pending.node,
                            pending
                                .data_type
                                .as_ref()
                                .and_then(DataType::class_type)
                                .and_then(|class| class.syntax().child_node(PARAM_VALUE_ASSIGNMENT))
                                .as_ref(),
                            symbol,
                        ) {
                            // `C#(D)::Inner` is `Inner` read in the
                            // specialization `C#(D)` (§8.25.1).
                            let mut reference = reference;
                            reference.arguments.extend(qualified.iter().cloned());
                            for &declared in &pending.symbols {
                                self.named_types.insert(declared, reference.clone());
                            }
                        }
                    }
                    // A variable of a covergroup type is instantiated by
                    // `new` and has the covergroup's coverage items
                    // (§19.3).
                    SymbolKind::Covergroup => {
                        for &declared in &pending.symbols {
                            self.type_bindings.insert(declared, symbol);
                            // A function returning the covergroup type, or a
                            // typedef of it, gives the result of a call its
                            // coverage items (§19.3).
                            if matches!(
                                self.symbols[declared].kind,
                                SymbolKind::Function | SymbolKind::Typedef { .. }
                            ) {
                                self.named_types.insert(
                                    declared,
                                    TypeRef {
                                        shape: Default::default(),
                                        name: TypeName::Symbol(symbol),
                                        arguments: Vec::new(),
                                    },
                                );
                            }
                        }
                    }
                    SymbolKind::Typedef { .. } | SymbolKind::TypeParam { .. } => {
                        // A virtual interface names an interface (§25.9), not
                        // a typedef or a type parameter.
                        if let Some(class) = Self::virtual_type(pending.data_type.as_ref()) {
                            let what = match self.symbols[symbol].kind {
                                SymbolKind::Typedef { .. } => "a typedef",
                                _ => "a type parameter",
                            };
                            let range = class.syntax().child_node(PATH_EXPR).map_or_else(
                                || pending.node.text_range(),
                                |path| path.text_range(),
                            );
                            self.error(
                                file,
                                range,
                                format!(
                                    "`{name}` is {what}, not an interface; a virtual interface names an interface (§25.9)"
                                ),
                            );
                        }
                        for &declared in &pending.symbols {
                            self.type_bindings.insert(declared, symbol);
                            // `C#(D)::t` is `t` read in the specialization
                            // `C#(D)` (§8.25.1).
                            self.named_types.insert(
                                declared,
                                TypeRef {
                                    shape: pending
                                        .data_type
                                        .as_ref()
                                        .map(|ty| ArrayShape::of_type(scope, ty))
                                        .unwrap_or_default(),
                                    name: TypeName::Symbol(symbol),
                                    arguments: qualified.clone(),
                                },
                            );
                        }
                        if is_port {
                            self.error(
                                file,
                                pending.node.text_range(),
                                format!("`{name}` is a type, not an interface"),
                            );
                        }
                    }
                    _ => {
                        // `p::nt` names `nt`, not the package before it.
                        let name = parsed
                            .segments
                            .last()
                            .map_or(name.as_str(), |segment| segment.text.as_str());
                        let message = match &self.symbols[symbol].kind {
                            SymbolKind::Element(element) => {
                                let what = self.elements[*element].kind.with_article();
                                if is_port {
                                    format!("`{name}` is {what}, not an interface")
                                } else {
                                    format!("`{name}` is {what}, not a type")
                                }
                            }
                            other => format!("`{name}` is {}, not a type", other.as_str()),
                        };
                        self.error(file, pending.node.text_range(), message);
                    }
                }
            }
            Err(miss) => {
                // A virtual interface names an interface (§25.9): a module,
                // a program or another element of that name is not one.
                let not_an_interface = Self::virtual_type(pending.data_type.as_ref())
                    .and_then(|class| class.syntax().child_node(PATH_EXPR))
                    .map(|path| path.text_range())
                    .filter(|_| {
                        matches!(
                            self.definitions.get(&name).map(|&definition| &self.symbols[definition].kind),
                            Some(SymbolKind::Element(element))
                                if self.elements[*element].kind != ElementKind::Interface
                        )
                    });
                if let Some(range) = not_an_interface {
                    let SymbolKind::Element(element) = self.symbols[self.definitions[&name]].kind
                    else {
                        unreachable!("filtered above")
                    };
                    self.error(
                        file,
                        range,
                        format!(
                            "`{name}` is {}, not an interface; a virtual interface names an interface (§25.9)",
                            self.elements[element].kind.with_article()
                        ),
                    );
                } else if (is_port || pending.interface_candidate) && miss == Miss::NotFound {
                    self.error(
                        file,
                        pending.node.text_range(),
                        format!("`{name}` is not declared: no interface of that name is declared"),
                    );
                } else if pending.delayed && self.definitions.contains_key(&name) {
                    self.error(
                        file,
                        pending.node.text_range(),
                        format!("`{name}` is instantiated without a list of port connections"),
                    );
                } else {
                    self.miss(file, &pending.node, &name, miss);
                }
            }
        }
        self.typed.push(pending.node.clone());
        self.references.push(Reference {
            node: pending.node,
            scope,
            file,
            target: target.map(Target::Symbol),
            instance: None,
            sites: Vec::new(),
        });
    }

    /// A net of the user-defined nettype `nettype`, or another name for
    /// it (IEEE 1800 §6.6.7): what is declared has the data type of the
    /// nettype.
    fn declare_of_nettype(&mut self, file: FileId, nettype: SymbolId, pending: &PendingType) {
        let name = self.symbols[nettype].name.clone();
        if let Some(data_type) = &pending.data_type {
            if data_type.packed_dimensions().next().is_some() {
                self.error(
                    file,
                    data_type.syntax().text_range(),
                    format!("`{name}` is a net type, which takes no packed dimension (§A.2.1.3)"),
                );
            }
            // `#( ... )` after the name is the delay, not parameter values.
            if let Some(values) = data_type
                .class_type()
                .and_then(|class| class.syntax().child_node(PARAM_VALUE_ASSIGNMENT))
            {
                let values_written: Vec<_> = values
                    .child_node(PARAM_VALUE_LIST)
                    .into_iter()
                    .flat_map(|list| list.child_nodes(PARAM_VALUE).collect::<Vec<_>>())
                    .collect();
                // A delay is one expression, neither named, a data type nor
                // `$`, and nothing follows it.
                let one_delay = !pending.delayed
                    && matches!(
                        &values_written[..],
                        [value] if value.child_node(NAME).is_none()
                            && value.child_node(DATA_TYPE).is_none()
                            && value.text() != "$"
                    );
                if !one_delay {
                    self.error(
                        file,
                        values.text_range(),
                        format!("a net of the net type `{name}` takes one delay (§A.2.1.3)"),
                    );
                }
            }
        }
        let ty = self.typedef_reference(nettype);
        for &declared in &pending.symbols {
            let at = (file, self.symbols[declared].node.text_range().start);
            match self.symbols[declared].kind {
                SymbolKind::Var => {
                    self.symbols[declared].kind = SymbolKind::Net;
                    self.nettype_declarations.insert(at);
                }
                SymbolKind::Nettype => {
                    self.nettype_declarations.insert(at);
                }
                _ => {}
            }
            self.type_bindings.insert(declared, nettype);
            if let Some(ty) = &ty {
                self.named_types.insert(declared, ty.clone());
            }
        }
    }

    /// The resolution function a nettype declaration names after `with`
    /// (IEEE 1800 §6.6.7): a function, and a static one when it is a method
    /// of a class.
    fn resolution_function(&mut self, scope: ScopeId, file: FileId, path: SyntaxNode) {
        let parsed = path::parse(&path);
        let name = parsed.text();
        let range = path.text_range();
        let reported = self.diagnostics.len();
        let (target, _) = self.reference_path(scope, file, path, PathUse::Call, None);
        let Some(Target::Symbol(symbol) | Target::Member(symbol)) = target else {
            return;
        };
        if self.diagnostics.len() > reported {
            return;
        }
        let what = match &self.symbols[symbol].kind {
            SymbolKind::Function => {
                let in_class = self.scopes[self.symbols[symbol].scope].kind == ScopeKind::Class;
                if !in_class || self.is_static_member(symbol) {
                    return;
                }
                "a method that is not static"
            }
            kind => kind.as_str(),
        };
        self.error(
            file,
            range,
            format!(
                "`{name}` is {what}; the resolution function of a nettype is a function, static when it is a class method (§6.6.7)"
            ),
        );
    }

    /// The type a declaration writes as a virtual interface (IEEE 1800
    /// §25.9), `virtual [interface] bus [. m]`: its `class_type`, which a
    /// class written `virtual C` has too, the class being told from the
    /// interface by what its name denotes.
    fn virtual_type(data_type: Option<&DataType>) -> Option<ast::ClassType> {
        data_type
            .and_then(DataType::class_type)
            .filter(|class| class.is_virtual())
    }

    /// A declaration whose type names an interface declares an instance of
    /// it, or an interface port (IEEE 1800 §25.3), except in a struct.
    fn declare_interface(&mut self, element: ElementId, file: FileId, pending: &PendingType) {
        for &declared in &pending.symbols {
            let current = self.symbols[declared].kind.clone();
            match &current {
                SymbolKind::Var
                    if self.scopes[self.symbols[declared].scope].kind != ScopeKind::Struct =>
                {
                    self.symbols[declared].kind = if self.port_slots.contains_key(&declared) {
                        SymbolKind::InterfacePort {
                            interface: Some(element),
                            modport: None,
                            generic: false,
                        }
                    } else {
                        SymbolKind::Instance {
                            target: Some(element),
                            gate: false,
                        }
                    };
                }
                SymbolKind::Port { .. } if pending.interface_candidate => {
                    self.symbols[declared].kind = SymbolKind::InterfacePort {
                        interface: Some(element),
                        modport: None,
                        generic: false,
                    };
                }
                SymbolKind::InterfacePort { modport, .. } => {
                    self.symbols[declared].kind = SymbolKind::InterfacePort {
                        interface: Some(element),
                        modport: modport.clone(),
                        generic: false,
                    };
                    if let Some(modport) = &modport {
                        if !self.elements[element].modports.contains_key(modport) {
                            let node = self.symbols[declared].node.clone();
                            let interface = self.elements[element].name.clone();
                            self.error(
                                file,
                                node.text_range(),
                                format!("interface `{interface}` has no modport `{modport}`"),
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// A declaration whose written type is a virtual interface (IEEE 1800
    /// §25.9): `virtual [interface] bus [. m] name`. A virtual interface is
    /// a variable that represents an interface instance, so what the
    /// declaration declares keeps the components of `interface` as its
    /// members and is no instance of it; a typedef names the type and a
    /// function returns it. The modport the type selects is part of the
    /// type (§25.5), so it is kept with the declaration, and one the
    /// interface does not declare is reported at its name. A virtual
    /// interface shall not be used as a port, as an interface item or as a
    /// member of a union, which is reported at the declaration.
    fn declare_virtual_interfaces(
        &mut self,
        scope: ScopeId,
        file: FileId,
        interface: ElementId,
        symbol: SymbolId,
        class: &ast::ClassType,
        pending: &PendingType,
    ) {
        let interface_name = self.elements[interface].name.clone();
        let modport = class.modport().map(str::to_owned);
        if let Some(modport) = &modport {
            if !self.elements[interface].modports.contains_key(modport) {
                let at = class
                    .syntax()
                    .child_node(NAME)
                    .map_or_else(|| pending.node.text_range(), |name| name.text_range());
                self.error(
                    file,
                    at,
                    format!("interface `{interface_name}` has no modport `{modport}`"),
                );
            }
        }
        let reference = TypeRef {
            shape: pending
                .data_type
                .as_ref()
                .map(|ty| ArrayShape::of_type(scope, ty))
                .unwrap_or_default(),
            name: TypeName::Symbol(symbol),
            arguments: Vec::new(),
        };
        for &declared in &pending.symbols {
            let name = self.symbols[declared].name.clone();
            let at = self.symbols[declared].node.text_range();
            let declared_in = self.symbols[declared].scope;
            let used_as = if matches!(
                self.symbols[declared].kind,
                SymbolKind::Port { .. } | SymbolKind::InterfacePort { .. }
            ) || self.port_slots.contains_key(&declared)
            {
                Some("as a port")
            } else if self.scopes[declared_in].kind == ScopeKind::Interface {
                Some("as an item of an interface")
            } else if self.union_members.contains(&declared_in) {
                Some("as a member of a union")
            } else {
                None
            };
            if let Some(used_as) = used_as {
                self.error(
                    file,
                    at,
                    format!(
                        "`{name}` is a virtual interface of `{interface_name}`; a virtual interface shall not be used {used_as} (§25.9)"
                    ),
                );
            }
            self.virtual_interfaces.insert(
                declared,
                VirtualInterface {
                    interface,
                    modport: modport.clone(),
                },
            );
            self.named_types.insert(declared, reference.clone());
        }
    }

    fn backing_port(&self, formal: SymbolId) -> SymbolId {
        self.port_slots
            .get(&formal)
            .map_or(formal, |slot| slot.backing)
    }

    fn is_interface_formal(&self, formal: SymbolId) -> bool {
        matches!(
            self.symbols[self.backing_port(formal)].kind,
            SymbolKind::InterfacePort { .. }
        )
    }

    /// A named body type can make a non-ANSI header name an interface
    /// port. A candidate that proved to be a variable or a net is internal.
    /// Keep its position empty and report it when binding the header.
    fn finalize_ports(&mut self, element: ElementId) {
        let valid = |symbol: SymbolId| {
            let kind = &self.symbols[symbol].kind;
            kind.is_port_declaration() || *kind == SymbolKind::PortAlias
        };
        self.elements[element]
            .ports
            .retain(|_, symbol| valid(*symbol));
        for slot in &mut self.elements[element].port_order {
            *slot = slot.filter(|&symbol| valid(symbol));
        }
    }

    /// Follow named types once their declarations in this group are bound.
    /// Every alias and value in a chain uses the original member scope.
    fn resolve_type_members(&mut self) {
        while let Some((first, mut target)) = self.type_bindings.pop_first() {
            let mut declarations = vec![first];
            while let Some(next) = self.type_bindings.remove(&target) {
                declarations.push(target);
                target = next;
            }
            if declarations.contains(&target) {
                let declaration = &self.symbols[target];
                self.error(
                    declaration.file,
                    declaration.node.text_range(),
                    format!("cyclic type alias `{}`", declaration.name),
                );
                continue;
            }
            let members = self.symbols[target].members;
            for symbol in declarations {
                let declaration = &mut self.symbols[symbol];
                match &mut declaration.kind {
                    SymbolKind::Typedef {
                        members: alias_members,
                    } => {
                        *alias_members = members;
                        declaration.members = members;
                    }
                    SymbolKind::Nettype => declaration.members = members,
                    kind if kind.is_value() => declaration.members = members,
                    _ => {}
                }
            }
        }
    }

    /// The module, interface or program each instantiation instantiates, or
    /// the checker a checker instantiation names (IEEE 1800 §17.3).
    fn resolve_targets(&mut self) -> Vec<(ScopeId, FileId, ElementId, SyntaxNode)> {
        let mut parameterized = Vec::new();
        let targets = std::mem::take(&mut self.targets);
        for mut pending in targets {
            let inst = pending.parameterized_instantiation.take();
            let scope = pending.scope;
            let file = self.symbols[pending.symbol].file;
            if let (Some(element), Some(inst)) = (self.resolve_target(pending), inst) {
                if self.modules_with_type_parameters.contains(&element) {
                    parameterized.push((scope, file, element, inst));
                }
            }
        }
        parameterized
    }

    /// Only a simple name can name a definition. In `p::chk`, `p` can
    /// name a package even when a module has the same name (§3.13, §17.3).
    fn instance_definition(&self, scope: ScopeId, path: &Path) -> Option<SymbolId> {
        let [name] = path.segments.as_slice() else {
            return None;
        };
        self.visible_definition(scope, &name.text)
    }

    /// Nested modules, programs and interfaces take precedence over a
    /// file-level definition throughout the enclosing body (§23.4, §24.3, §25.3).
    fn visible_definition(&self, scope: ScopeId, name: &str) -> Option<SymbolId> {
        let mut next = Some(scope);
        while let Some(scope) = next {
            if let Some(&symbol) = self.scopes[scope].symbols.get(name) {
                if matches!(self.symbols[symbol].kind, SymbolKind::Element(element) if self.is_nested(element))
                {
                    return Some(symbol);
                }
            }
            next = self.scopes[scope].parent;
        }
        self.definitions.get(name).copied()
    }

    /// A module item can name a definition in the global namespace. A
    /// procedural statement names a lexical checker first (§3.13, §17.3).
    fn instantiation_target(
        &mut self,
        scope: ScopeId,
        file: FileId,
        path: &Path,
        procedural: bool,
    ) -> Result<SymbolId, Miss> {
        let definition = self.instance_definition(scope, path);
        if let Some(definition) = definition.filter(|_| !procedural) {
            return Ok(definition);
        }
        match self.checker_named(scope, file, path) {
            Err(Miss::NotFound) => definition.ok_or(Miss::NotFound),
            checker => checker,
        }
    }

    /// What one instantiation instantiates: the element, or the element of
    /// the checker; `None` when that is reported where the name is written.
    fn resolve_target(&mut self, pending: PendingTarget) -> Option<ElementId> {
        let file = self.symbols[pending.symbol].file;
        let path = path::parse(&pending.node);
        let name = path.text();
        let node = pending.node;
        let procedural = pending.procedural;
        let target = self.instantiation_target(pending.scope, file, &path, procedural.is_some());
        self.typed.push(node.clone());
        let symbol = match target {
            Ok(symbol) => symbol,
            Err(Miss::NotFound) => {
                let what = if procedural.is_some() || path.links.contains(&Link::Scope) {
                    "checker"
                } else {
                    "module type"
                };
                self.error(file, node.text_range(), format!("unknown {what} `{name}`"));
                return None;
            }
            Err(miss) => {
                self.miss(file, &node, &name, miss);
                return None;
            }
        };
        let SymbolKind::Element(named) = self.symbols[symbol].kind else {
            unreachable!("a definition or checker is a design element")
        };
        let kind = self.elements[named].kind;
        let mut element = None;
        if kind == ElementKind::Checker {
            self.symbols[pending.symbol].kind = SymbolKind::CheckerInstance { target: named };
            element = Some(named);
            if let Some(procedure) = procedural {
                self.check_procedural_checker(procedure, pending.scope, file, &node, &name);
            }
        } else if kind.is_instantiated() || kind == ElementKind::Primitive {
            let what = kind.with_article();
            if procedural.is_some() {
                self.error(
                    file,
                    node.text_range(),
                    format!(
                        "`{name}` is {what}; only a checker is instantiated in procedural code (§17.3)"
                    ),
                );
            } else if self.written_in_a_checker(pending.scope) {
                self.error(
                    file,
                    node.text_range(),
                    format!(
                        "`{name}` is {what}; a module, an interface or a program shall not be instantiated in a checker"
                    ),
                );
            } else {
                self.symbols[pending.symbol].kind = SymbolKind::Instance {
                    target: Some(named),
                    gate: false,
                };
                element = Some(named);
            }
        } else {
            let what = kind.with_article();
            self.error(
                file,
                node.text_range(),
                format!("`{name}` is {what} and cannot be instantiated"),
            );
            return None;
        }
        self.references.push(Reference {
            node,
            scope: pending.scope,
            file,
            target: Some(Target::Symbol(symbol)),
            instance: None,
            sites: Vec::new(),
        });
        element
    }

    /// Where a checker shall not be instantiated in procedural code: outside
    /// an initial or an always procedure, in a fork-join block of any kind,
    /// and in a procedure of a checker (IEEE 1800 §17.3).
    fn check_procedural_checker(
        &mut self,
        procedure: iapyx_syntax::SyntaxKind,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        name: &str,
    ) {
        // Every block has a scope of its own, with a name or without.
        let forked =
            std::iter::successors(Some(scope), |&scope| self.scopes[scope].parent).any(|scope| {
                self.scopes[scope]
                    .node
                    .as_ref()
                    .is_some_and(|block| block.kind() == PAR_BLOCK)
            });
        let place = match procedure {
            FINAL => "a final procedure",
            TASK_DECL => "a task",
            FUNCTION_DECL => "a function",
            _ if forked => "a fork-join block",
            _ if self.written_in_a_checker(scope) => "a procedure of a checker",
            _ => return,
        };
        self.error(
            file,
            node.text_range(),
            format!("checker `{name}` shall not be instantiated in {place} (§17.3)"),
        );
    }

    /// The design element, by its symbol, that a checker instantiation
    /// names, when it names a checker: `[package_scope] checker_identifier`
    /// (IEEE 1800 §17.3) is read where the instantiation is written, simply
    /// or through a package or a class, and is not in the definitions
    /// namespace a module name is.
    fn checker_named(
        &mut self,
        scope: ScopeId,
        file: FileId,
        path: &Path,
    ) -> Result<SymbolId, Miss> {
        if path.links.iter().any(|link| *link != Link::Scope)
            || path
                .segments
                .iter()
                .any(|segment| !segment.selects.is_empty())
        {
            return Err(Miss::NotFound);
        }
        let (first, rest) = path.segments.split_first().ok_or(Miss::NotFound)?;
        let qualified_unit = first.system && first.text == "$unit";
        let (head, rest, scope) = if qualified_unit {
            let (second, rest) = rest.split_first().ok_or(Miss::NotFound)?;
            (second, rest, self.unit)
        } else {
            (first, rest, scope)
        };
        let used = Use::at(file, &head.node);
        // Even for a bind, the checker name is lexical. Only its actuals
        // use the target scope, which hides $unit (§23.11).
        let tables = Tables {
            hide_unit: false,
            ..self.tables()
        };
        let (mut found, binding) = match lookup(&tables, scope, &head.text, Some(used)) {
            Err(Miss::NotFound | Miss::DeclaredLater(_)) if !qualified_unit && !rest.is_empty() => {
                (*self.packages.get(&head.text).ok_or(Miss::NotFound)?, None)
            }
            result => result?,
        };
        let prefix = found;
        for segment in rest {
            let SymbolKind::Element(owner) = self.symbols[found].kind else {
                return Err(Miss::NotFound);
            };
            found = match self.elements[owner].kind {
                ElementKind::Package => exported(&tables, owner, &segment.text),
                ElementKind::Class => tables.class_member(owner, &segment.text),
                _ => None,
            }
            .ok_or(Miss::NotFound)?;
        }
        if !matches!(self.symbols[found].kind, SymbolKind::Element(element) if self.elements[element].kind == ElementKind::Checker)
        {
            return Err(Miss::NotFound);
        }
        if let Some(binding) = binding {
            self.record_wildcard(&head.text, Some((used, used)), prefix, binding);
        }
        Ok(found)
    }

    /// The names a `bind` directive writes before its instantiation: the
    /// target scope, a target instance, or the target scope and the
    /// instances of it that follow the `:` (§23.11).
    fn bind_names(node: &SyntaxNode) -> Vec<SyntaxNode> {
        node.children()
            .take_while(|child| child.kind() != INSTANTIATION)
            .filter(|child| child.kind() == PATH_EXPR)
            .collect()
    }

    /// Says of each `bind` directive what it names (IEEE 1800 §23.11). The
    /// directive can be specified in a module, an interface or the
    /// compilation-unit scope; elsewhere it is reported where it is
    /// written. `bind scope instantiation ;` names a target scope, which
    /// shall be a module or an interface, reported where it is named when
    /// it is another design element; its instances go into every instance
    /// of that element. A simple name that a scope enclosing the directive
    /// declares as an instance is the second form, `bind instance
    /// instantiation ;`, and names that instance: "if the second form of
    /// bind syntax is used and the bind_target_instance identifier resolves
    /// to both an instance name and a module name, binding shall only occur
    /// to the specified instance". So is a hierarchical name, `$root`
    /// included. `bind scope : instance, ... instantiation ;` names
    /// instances of the target scope. What a target instance denotes is
    /// read once the instance tree stands ([`Self::place_bound_instances`]).
    fn classify_binds(&mut self) {
        // Directives are collected by enclosing scope. Put those written
        // at compilation-unit level and inside elements in source order
        // before their connections declare nets in a common target.
        self.binds
            .sort_by_key(|bind| Use::at(bind.file, &bind.node));
        for bind in 0..self.binds.len() {
            let scope = self.binds[bind].scope;
            if !self.bind_allowed_in(scope) {
                self.binds[bind].form = BindForm::Rejected;
                continue;
            }
            let names = Self::bind_names(&self.binds[bind].node);
            let Some(first) = names.first() else {
                self.binds[bind].form = BindForm::Rejected;
                continue;
            };
            let parsed = path::parse(first);
            let simple = parsed.segments.len() == 1
                && parsed.segments[0].selects.is_empty()
                && !parsed.segments[0].system;
            let targets = |nodes: &[SyntaxNode]| {
                nodes
                    .iter()
                    .map(|node| BindTarget {
                        node: node.clone(),
                        reference: None,
                    })
                    .collect::<Vec<_>>()
            };
            if let Some((scope_name, listed)) =
                names.split_first().filter(|(_, rest)| !rest.is_empty())
            {
                let scope = self.target_scope(scope, self.binds[bind].file, scope_name);
                self.binds[bind].form = match scope {
                    Some(target) => BindForm::Instances {
                        scope: Some(target),
                        targets: targets(listed),
                    },
                    None => BindForm::Rejected,
                };
                continue;
            }
            let name = parsed.text();
            // A design element can only be a target scope.
            let element = self
                .definitions
                .get(&name)
                .copied()
                .or_else(|| {
                    lookup(&self.tables(), scope, &name, None)
                        .ok()
                        .map(|(symbol, _)| symbol)
                        .filter(|&symbol| {
                            matches!(self.symbols[symbol].kind, SymbolKind::Element(_))
                        })
                })
                .or_else(|| self.packages.get(&name).copied());
            if !simple || self.instance_in_scope(scope, &name) || element.is_none() {
                self.binds[bind].form = BindForm::Instances {
                    scope: None,
                    targets: targets(&names),
                };
                continue;
            }
            self.binds[bind].form = match self.target_scope(scope, self.binds[bind].file, first) {
                Some(target) => BindForm::Scope(target),
                None => BindForm::Rejected,
            };
        }
    }

    /// The module or interface `node` names as the target scope of a
    /// `bind` directive (IEEE 1800 §23.11): "a bind target scope shall be a
    /// module or an interface". Another design element, another name and a
    /// name nothing declares are reported where the scope is named.
    fn target_scope(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
    ) -> Option<BindScope> {
        let path = path::parse(node);
        let name = path.text();
        match self.instance_definition(scope, &path) {
            Some(symbol) => {
                let SymbolKind::Element(element) = self.symbols[symbol].kind else {
                    unreachable!("a definition is a design element")
                };
                if matches!(
                    self.elements[element].kind,
                    ElementKind::Module | ElementKind::Macromodule | ElementKind::Interface
                ) {
                    Some(BindScope { element, symbol })
                } else {
                    let what = self.elements[element].kind.with_article();
                    self.error(
                        file,
                        node.text_range(),
                        format!(
                            "`{name}` is {what}: a bind target scope shall be a module or an interface (§23.11)"
                        ),
                    );
                    None
                }
            }
            None => {
                let found = lookup(&self.tables(), scope, &name, None)
                    .ok()
                    .map(|(symbol, _)| symbol)
                    .or_else(|| self.packages.get(&name).copied());
                let message = match found.map(|symbol| &self.symbols[symbol].kind) {
                    Some(SymbolKind::Element(element)) => {
                        let what = self.elements[*element].kind.with_article();
                        format!("`{name}` is {what}, not a module or an interface: a bind target scope shall be one of them (§23.11)")
                    }
                    Some(kind) => format!(
                        "`{name}` is {}, not a module or an interface: a bind target scope shall be one of them (§23.11)",
                        kind.as_str()
                    ),
                    None => format!(
                        "`{name}` is not declared: a bind target scope shall be a module or an interface, and a bind target instance an instance visible from the directive (§23.11)"
                    ),
                };
                self.error(file, node.text_range(), message);
                None
            }
        }
    }

    /// Places the instances the `bind` directives declare (IEEE 1800
    /// §23.11), once the instance tree of the design stands: what a target
    /// instance names is read from the directive, which needs the instances
    /// it may name. A directive that names a target scope binds into every
    /// instance of that element, and one that names target instances into
    /// those alone. A directive binds where an instance reads it: one
    /// written in an element that only a directive instantiates is placed
    /// once the instance it is written in exists, and one that no instance
    /// reads, as in a generate block that is not elaborated, binds nothing.
    pub(super) fn place_bound_instances(&mut self, bodies: &BTreeMap<ElementId, ActiveBody>) {
        // Before reordering, each scope's sites grow by appending new IDs.
        // A bound subtree can add readers even to a directive already read.
        let mut seen = vec![(0, BTreeSet::new()); self.binds.len()];
        loop {
            let before = self.instances.len();
            for (bind, (count, placed)) in seen.iter_mut().enumerate() {
                let scope = self.binds[bind].scope;
                let sites = self.reference_sites(scope, &None);
                if *count == sites.len() {
                    continue;
                }
                let readers = sites[*count..].to_vec();
                *count = sites.len();
                self.bind_sites = self.element_of(scope).map(|element| (element, readers));
                let diagnostics = self.diagnostics.len();
                let references = self.references.len();
                let (_, bound) = self.instances_bound_into(bind);
                self.bind_sites = None;
                // Record lookup results once, with all readers and final IDs.
                self.diagnostics.truncate(diagnostics);
                self.references.truncate(references);
                if let Some(instantiation) = self.binds[bind].node.child_node(INSTANTIATION) {
                    for (element, mut parents) in bound {
                        parents.retain(|parent| placed.insert(*parent));
                        if parents.is_empty() {
                            continue;
                        }
                        self.declare_bound_instances(
                            bind,
                            element,
                            &parents,
                            &instantiation,
                            bodies,
                        );
                    }
                }
            }
            if self.instances.len() == before {
                break;
            }
        }
    }

    /// Records target references and diagnostics after placement and reordering.
    pub(super) fn read_bound_instances(&mut self) {
        for bind in 0..self.binds.len() {
            if !self
                .reference_sites(self.binds[bind].scope, &None)
                .is_empty()
            {
                let (form, placed) = self.instances_bound_into(bind);
                self.binds[bind].form = form;
                self.binds[bind].placed = placed;
            }
        }
    }

    /// The instances the directive binds into, by the element they
    /// instantiate (IEEE 1800 §23.11). One that names a target scope binds
    /// into every instance of that element, unless the name is also an
    /// instance the upward search finds from the directive, which then is
    /// the instance bound: "if the second form of bind syntax is used and
    /// the bind_target_instance identifier resolves to both an instance name
    /// and a module name, binding shall only occur to the specified
    /// instance". One that names target instances binds into those of them
    /// it may bind into.
    fn instances_bound_into(&mut self, bind: usize) -> (BindForm, Placed) {
        let (scope, file) = (self.binds[bind].scope, self.binds[bind].file);
        match self.binds[bind].form.clone() {
            form @ (BindForm::Unread | BindForm::Rejected) => (form, Vec::new()),
            BindForm::Scope(target) => {
                let element = target.element;
                let Some(first) = Self::bind_names(&self.binds[bind].node).into_iter().next()
                else {
                    return (BindForm::Rejected, Vec::new());
                };
                let before = self.diagnostics.len();
                let (found, reference) = self.instances_named(scope, file, &first);
                if found.is_empty() {
                    // The name is the module or the interface alone.
                    self.diagnostics.truncate(before);
                    let parents = self
                        .instances
                        .iter()
                        .enumerate()
                        .filter(|(id, instance)| {
                            instance.element == Some(element) && !self.under_bound(*id)
                        })
                        .map(|(id, _)| id)
                        .collect();
                    return (BindForm::Scope(target), vec![(element, parents)]);
                }
                let form = BindForm::Instances {
                    scope: None,
                    targets: vec![BindTarget {
                        node: first.clone(),
                        reference,
                    }],
                };
                let valid = self.instances_to_bind(&found, None, file, &first);
                (form, self.by_element(valid))
            }
            BindForm::Instances {
                scope: target,
                ref targets,
            } => {
                let mut parents = BTreeSet::new();
                let mut read = Vec::with_capacity(targets.len());
                for named in targets {
                    let (found, reference) = self.instances_named(scope, file, &named.node);
                    read.push(BindTarget {
                        node: named.node.clone(),
                        reference,
                    });
                    let valid = self.instances_to_bind(
                        &found,
                        target.map(|t| t.element),
                        file,
                        &named.node,
                    );
                    parents.extend(valid);
                }
                let form = BindForm::Instances {
                    scope: target,
                    targets: read,
                };
                (form, self.by_element(parents))
            }
        }
    }

    /// Declares each instance of the instantiation of the directive in the
    /// scope of the target element, as if present at the very end of it,
    /// and places it under each instance of the element the directive binds
    /// into (IEEE 1800 §23.11). A name of the module name space of the
    /// target an instance clashes with is reported at the instance name,
    /// and an interface is bound an interface or a checker only (Syntax
    /// 23-9).
    fn declare_bound_instances(
        &mut self,
        bind: usize,
        element: ElementId,
        parents: &[InstanceId],
        instantiation: &SyntaxNode,
        bodies: &BTreeMap<ElementId, ActiveBody>,
    ) {
        let file = self.binds[bind].file;
        let body = self.elements[element].scope;
        let type_node = instantiation.child_node(PATH_EXPR);
        if self.elements[element].kind == ElementKind::Interface {
            let named = type_node.as_ref().and_then(|node| {
                let named = path::identifier(node)?;
                let symbol = self.definitions.get(&named).copied()?;
                Some((named, symbol, node.text_range()))
            });
            if let Some((named, symbol, range)) = named {
                if let SymbolKind::Element(instantiated) = self.symbols[symbol].kind {
                    if self.elements[instantiated].kind != ElementKind::Interface {
                        let what = self.elements[instantiated].kind.with_article();
                        self.error(
                            file,
                            range,
                            format!(
                                "`{named}` is {what}: a bind into an interface shall instantiate an interface or a checker (§23.11)"
                            ),
                        );
                    }
                }
            }
        }
        for instance in instantiation.child_nodes(INSTANCE) {
            let parsed = ast::Instance::from_syntax(instance.clone());
            let Some(name) = parsed.name() else {
                continue;
            };
            let name = identifier_key(name);
            let first = self.scopes[body].symbols.get(name).copied();
            let mut available = Vec::new();
            let mut clash = None;
            for &parent in parents {
                let occupied = first.and_then(|first| match self.bound.get(&first) {
                    Some(bound) => bound.at.get(&parent).copied(),
                    None => Some(first),
                });
                if let Some(other) = occupied {
                    clash = Some(other);
                } else {
                    available.push(parent);
                }
            }
            if let Some(other) = clash {
                let what = self.symbols[other].kind.as_str();
                self.bind_clash(element, file, &instance, name, what);
            }
            if available.is_empty() {
                continue;
            }
            let symbol = self.bound_declaration(bind, body, &parsed, name, first);
            let bound = self
                .bound
                .get_mut(&first.unwrap_or(symbol))
                .expect("registered bound name");
            bound
                .at
                .extend(available.iter().map(|&parent| (parent, symbol)));
            // A checker instance is not in the static instance tree (§23.6).
            let SymbolKind::Instance {
                target: Some(child),
                gate: false,
            } = self.symbols[symbol].kind
            else {
                continue;
            };
            let declaration = Declaration {
                symbol: Some(symbol),
                scope: body,
                name: name.to_owned(),
                array: self.symbols[symbol].array,
            };
            for parent in available {
                let mut path = self.elements_above(parent);
                self.instantiate(
                    child,
                    declaration.clone(),
                    parent,
                    &mut path,
                    bodies.get(&child),
                    bodies,
                );
            }
        }
    }

    fn bind_clash(
        &mut self,
        element: ElementId,
        file: FileId,
        instance: &SyntaxNode,
        name: &str,
        what: &str,
    ) {
        let at = instance
            .child_node(NAME)
            .map_or_else(|| instance.text_range(), |node| node.text_range());
        let target = &self.elements[element].name;
        self.error(file, at, format!(
            "`{name}` clashes with {what} in the module name space of `{target}`: a bind instantiation shall not introduce an instance name that clashes with another name there (§23.11)"
        ));
    }

    /// Declares the implicit nets of the connections in each instance
    /// the directive was placed in. A bound instance stands at
    /// the very end of the target scope (IEEE 1800 §23.11), so a name of its
    /// connections that nothing declares there is a net of that scope
    /// (§6.10), of the default net type in effect where the directive writes
    /// the name (§22.8). A name of `$unit` can be referenced from the target
    /// and declares no net, though the directive does not see it: the walk of
    /// the references reports it.
    fn declare_bound_nets(&mut self, rules: &ImplicitNetRules) {
        let mut clashes = BTreeSet::new();
        for bind in 0..self.binds.len() {
            let directive = &self.binds[bind];
            let Some(instantiation) = directive.node.child_node(INSTANTIATION) else {
                continue;
            };
            let file = directive.file;
            let connections: Vec<_> = connection_values(&instantiation).collect();
            for (element, parents) in directive.placed.clone() {
                let body = self.elements[element].scope;
                for parent in parents {
                    // Which indices are value expressions depends on the
                    // children of this parent, even within one target scope.
                    self.in_bind = InBind::Target;
                    let names: Vec<_> = connections
                        .iter()
                        .flat_map(|written| {
                            self.names_used_in(body, file, written.clone(), rules, Some(parent))
                        })
                        .collect();
                    self.in_bind = InBind::None;
                    for (read_in, path) in names {
                        self.bound_net(
                            bind,
                            parent,
                            read_in,
                            path,
                            &rules.defaults[file],
                            &mut clashes,
                        );
                    }
                }
            }
        }
    }

    /// Apply §6.10 at one use in one target instance. All parents in which
    /// this use declares a net share the same symbol.
    fn bound_net(
        &mut self,
        bind: usize,
        parent: InstanceId,
        read_in: ScopeId,
        path: SyntaxNode,
        defaults: &NetTypeHistory,
        clashes: &mut BTreeSet<SymbolId>,
    ) {
        let Some(name) = simple_name(&path) else {
            return;
        };
        let directive = &self.binds[bind];
        let file = directive.file;
        let used = Use::at(file, &path);
        let net = defaults.at(used.start.as_u32());
        let element = self.instances[parent].element.expect("a bind target");
        let body = self.elements[element].scope;
        match self.lookup_at(read_in, &name, None, Some(parent)) {
            Err(Miss::NotFound) => {}
            // Placement has already installed later bound instances. An
            // instance of a later directive clashes with this net. Report
            // it once at the instance, even if several parents see it. A
            // connection that names an interface declares no net (§25.3),
            // as in an ordinary instantiation ([`Self::names_interface`]).
            Ok((id, _))
                if net.is_some()
                    && self.is_bound_declaration(id)
                    && !self
                        .instance_element(&Cursor::Symbol(id))
                        .is_some_and(|element| self.is_interface(element)) =>
            {
                let other = &self.symbols[id];
                if other.scope != body
                    || other.kind == SymbolKind::Net
                    || (other.file, other.node.text_range().start)
                        < (file, directive.node.text_range().end)
                {
                    return;
                }
                // An import or a compilation-unit name visible before the
                // later instance would prevent the net in the first place.
                let shared = self.scopes[body].symbols[&name];
                let earlier = Tables {
                    bound: &[(shared, None)],
                    ..self.tables()
                };
                if matches!(lookup(&earlier, read_in, &name, None), Err(Miss::NotFound))
                    && clashes.insert(id)
                {
                    self.bind_clash(
                        element,
                        other.file,
                        &other.node.clone(),
                        &name,
                        SymbolKind::Net.as_str(),
                    );
                }
                return;
            }
            _ => return,
        }
        let Some(net) = net else {
            self.forbidden_bound_nets
                .entry(used)
                .or_default()
                .insert(parent);
            return;
        };
        let scope = &mut self.scopes[body];
        let first = *scope
            .symbols
            .entry(name.clone())
            .or_insert(self.symbols.len());
        let bound = self.bound.entry(first).or_default();
        let key = (file, path.text_range());
        let symbol = *bound.declarations.entry(key).or_insert_with(|| {
            let id = self.symbols.len();
            self.symbols.push(Symbol {
                name,
                scope: body,
                net_type: Some(net),
                node: path,
                file,
                kind: SymbolKind::Net,
                forward: None,
                members: None,
                array: false,
            });
            scope.bound_nets.insert(id);
            id
        });
        bound.at.insert(parent, symbol);
    }

    /// Each source declaration has its own type and connections. The first
    /// declaration also holds the name's slot in the element's lexical scope.
    fn bound_declaration(
        &mut self,
        bind: usize,
        body: ScopeId,
        parsed: &ast::Instance,
        name: &str,
        first: Option<SymbolId>,
    ) -> SymbolId {
        let (scope, file) = (self.binds[bind].scope, self.binds[bind].file);
        let node = parsed.syntax();
        let key = (file, node.text_range());
        if let Some(&id) = first.and_then(|id| self.bound.get(&id)?.declarations.get(&key)) {
            return id;
        }
        let id = self.symbols.len();
        self.symbols.push(Symbol {
            name: name.to_owned(),
            scope: body,
            net_type: None,
            node: node.clone(),
            file,
            kind: SymbolKind::Instance {
                target: None,
                gate: false,
            },
            forward: None,
            members: None,
            array: parsed.array().is_some(),
        });
        let first = *self.scopes[body]
            .symbols
            .entry(name.to_owned())
            .or_insert(id);
        self.bound
            .entry(first)
            .or_default()
            .declarations
            .insert(key, id);
        if let Some(node) = self.binds[bind]
            .node
            .child_node(INSTANTIATION)
            .and_then(|inst| inst.child_node(PATH_EXPR))
        {
            self.resolve_target(PendingTarget {
                scope,
                symbol: id,
                node,
                parameterized_instantiation: None,
                procedural: None,
            });
        }
        id
    }

    /// Among the instances a directive names, those it can bind into
    /// (IEEE 1800 §23.11), each reported at `node` when it cannot: "a bind
    /// target instance shall be an instance of a module or an interface";
    /// an instance in the list of a directive is an instance of the target
    /// scope it names; and no instantiation is bound underneath the scope
    /// of another bind instantiation.
    fn instances_to_bind(
        &mut self,
        found: &[InstanceId],
        scope: Option<ElementId>,
        file: FileId,
        node: &SyntaxNode,
    ) -> BTreeSet<InstanceId> {
        let text = path::parse(node).text();
        let mut valid = BTreeSet::new();
        for &instance in found {
            let Some(element) = self.instances[instance].element else {
                continue;
            };
            let kind = self.elements[element].kind;
            if !matches!(
                kind,
                ElementKind::Module | ElementKind::Macromodule | ElementKind::Interface
            ) {
                let what = kind.with_article();
                self.error(
                    file,
                    node.text_range(),
                    format!(
                        "`{text}` is an instance of {what}: a bind target instance shall be an instance of a module or an interface (§23.11)"
                    ),
                );
                continue;
            }
            if let Some(target) = scope.filter(|target| *target != element) {
                self.error(
                    file,
                    node.text_range(),
                    format!(
                        "`{text}` is an instance of `{}`, not of `{}`, the target scope: an instance in the list of a bind directive shall be an instance of the target scope (§23.11)",
                        self.elements[element].name, self.elements[target].name
                    ),
                );
                continue;
            }
            if self.under_bound(instance) {
                self.error(
                    file,
                    node.text_range(),
                    "a bind statement shall not bind an instantiation underneath the scope of another bind instantiation (§23.11)"
                        .to_owned(),
                );
                continue;
            }
            valid.insert(instance);
        }
        valid
    }

    /// The instances grouped by the element they instantiate.
    fn by_element(&self, instances: BTreeSet<InstanceId>) -> Placed {
        let mut grouped: BTreeMap<ElementId, Vec<InstanceId>> = BTreeMap::new();
        for instance in instances {
            if let Some(element) = self.instances[instance].element {
                grouped.entry(element).or_default().push(instance);
            }
        }
        grouped.into_iter().collect()
    }

    /// Whether `instance` is an instance a `bind` directive declares, or is
    /// underneath one.
    fn under_bound(&self, mut instance: InstanceId) -> bool {
        while instance != ROOT {
            let current = &self.instances[instance];
            if self.scopes[current.scope]
                .symbols
                .get(&current.name)
                .is_some_and(|id| current.symbol.is_some() && self.bound.contains_key(id))
            {
                return true;
            }
            instance = current.parent.unwrap_or(ROOT);
        }
        false
    }

    /// The elements of the instances above `instance`, the top-level one
    /// first: the path a placement of an instance under it continues.
    fn elements_above(&self, mut instance: InstanceId) -> Vec<ElementId> {
        let mut path = Vec::new();
        while let Some(parent) = self.instances[instance].parent {
            path.extend(self.instances[parent].element);
            instance = parent;
        }
        path.reverse();
        path
    }

    /// The instances a `bind_target_instance` names (IEEE 1800 §23.11):
    /// its hierarchical identifier is read where the directive is written,
    /// in each instance of the element that holds it, as any hierarchical
    /// name is (§23.6–§23.8), and names an instance. The reference of the
    /// name is returned for the directive to record. A name that denotes
    /// something else is reported where it is written, naming the instances
    /// in which it does when the others name an instance.
    fn instances_named(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
    ) -> (Vec<InstanceId>, Option<Reference>) {
        let parsed = path::parse(node);
        let text = parsed.text();
        // A name the parser could not read as a path is its own to report.
        if parsed.links.len() + 1 != parsed.segments.len() {
            return (Vec::new(), None);
        }
        let before = self.diagnostics.len();
        for select in node.child_nodes(SELECT) {
            self.walk(scope, file, &select);
        }
        if self.diagnostics.len() > before {
            return (Vec::new(), None);
        }
        let in_bind = self.in_bind;
        self.in_bind = InBind::Instance;
        let resolved = self.resolve_hierarchical(scope, file, node, &parsed, PathUse::Value, None);
        self.in_bind = in_bind;
        let mut reported: Vec<_> = self.diagnostics.drain(before..).collect();
        let Resolved {
            target,
            instance,
            sites,
            ..
        } = resolved;
        let reading = self.site(scope).unwrap_or(ROOT);
        let read: Vec<(InstanceId, Option<Target>)> = if sites.is_empty() {
            vec![(reading, target)]
        } else {
            sites
                .iter()
                .map(|site| (site.instance, site.target))
                .collect()
        };
        let total = read.len();
        let mut found = Vec::new();
        let mut other: Vec<(String, Vec<InstanceId>)> = Vec::new();
        for (reading, target) in read {
            let what = match target {
                Some(Target::Instance(ROOT)) => "the root of the instance tree, `$root`".to_owned(),
                Some(Target::Instance(named)) => {
                    found.push(named);
                    continue;
                }
                Some(Target::Symbol(symbol)) => match &self.symbols[symbol].kind {
                    SymbolKind::Instance { gate: true, .. } => "a gate instance".to_owned(),
                    SymbolKind::Instance { target: None, .. } => {
                        "an instance of an unknown type".to_owned()
                    }
                    kind => kind.as_str().to_owned(),
                },
                Some(Target::Scope(scope)) => {
                    let kind = &self.scopes[scope];
                    match &kind.name {
                        Some(name) => format!("{} `{name}`", kind.kind.as_str()),
                        None => article(kind.kind.as_str()),
                    }
                }
                Some(Target::Member(_)) => "a member of a value".to_owned(),
                Some(Target::Builtin) => "a system name".to_owned(),
                None => continue,
            };
            match other.iter_mut().find(|(found, _)| *found == what) {
                Some((_, readings)) => readings.push(reading),
                None => other.push((what, vec![reading])),
            }
        }
        // One name that no instance declares is reported in the words of
        // the directive, not as the first name of a hierarchical one.
        let single = parsed.segments.len() == 1 && parsed.segments[0].selects.is_empty();
        if single && target.is_none() && found.is_empty() && other.is_empty() {
            reported.clear();
            self.error(
                file,
                node.text_range(),
                format!("`{text}` is not declared: {BIND_TARGET}"),
            );
        }
        self.diagnostics.extend(reported);
        for (what, mut readings) in other {
            readings.sort_unstable();
            let message = if readings.len() == total {
                format!(
                    "`{text}` is {what}, not an instance of a module or an interface: a bind target instance shall be one (§23.11)"
                )
            } else {
                format!(
                    "`{text}` is {what}, not an instance of a module or an interface {}: a bind target instance shall be one (§23.11)",
                    self.among(&readings)
                )
            };
            self.error(file, node.text_range(), message);
        }
        if let Some(select) = node.child_node(SELECT).filter(|_| !found.is_empty()) {
            self.error(
                file,
                select.text_range(),
                format!(
                    "placement for an indexed bind target is not supported yet: `{text}` (§23.11)"
                ),
            );
            return (Vec::new(), None);
        }
        (
            found,
            Some(Reference {
                node: node.clone(),
                scope,
                file,
                target,
                instance,
                sites,
            }),
        )
    }

    /// Whether `name` is an instance declared in `scope` or in one that
    /// encloses it. The second form of `bind` names such an instance, and
    /// a name that resolves to both an instance name and a module name
    /// names the instance (§23.11). A top-level instance is named after
    /// its own element, so binding to it is binding to every instance of
    /// the element.
    fn instance_in_scope(&self, scope: ScopeId, name: &str) -> bool {
        let mut at = Some(scope);
        while let Some(id) = at {
            if self.scopes[id].symbols.get(name).is_some_and(|&symbol| {
                matches!(self.symbols[symbol].kind, SymbolKind::Instance { .. })
            }) {
                return true;
            }
            at = self.scopes[id].parent;
        }
        false
    }

    /// The bind directive can be specified in a module, an interface or
    /// the compilation-unit scope (IEEE 1800 §23.11), a generate block of
    /// either included.
    pub(super) fn bind_allowed_in(&self, scope: ScopeId) -> bool {
        let mut at = Some(scope);
        while let Some(id) = at {
            match self.scopes[id].kind {
                ScopeKind::Unit => return true,
                ScopeKind::Module
                | ScopeKind::Interface
                | ScopeKind::GenerateBlock
                | ScopeKind::GenerateLoop => {}
                _ => return false,
            }
            at = self.scopes[id].parent;
        }
        true
    }

    /// It shall be an error for a bind statement to bind a bind
    /// instantiation underneath the scope of another bind instantiation
    /// (IEEE 1800 §23.11): the target scope of a directive shall not be an
    /// element instantiated inside one a directive binds.
    fn check_nested_binds(&mut self) {
        let mut edges = vec![Vec::new(); self.elements.len()];
        for symbol in self.symbols.iter() {
            let SymbolKind::Instance {
                target: Some(child),
                gate: false,
            } = symbol.kind
            else {
                continue;
            };
            if let Some(parent) = self.element_of(symbol.scope) {
                edges[parent].push(child);
            }
        }
        let mut under = BTreeSet::new();
        for &start in self
            .bound
            .values()
            .flat_map(|name| name.declarations.values())
        {
            let SymbolKind::Instance {
                target: Some(start),
                ..
            } = self.symbols[start].kind
            else {
                continue;
            };
            let mut stack = vec![start];
            while let Some(element) = stack.pop() {
                if under.insert(element) {
                    stack.extend(&edges[element]);
                }
            }
        }
        for bind in 0..self.binds.len() {
            let BindForm::Scope(target) = self.binds[bind].form else {
                continue;
            };
            if !under.contains(&target.element) {
                continue;
            }
            let (file, node) = (self.binds[bind].file, self.binds[bind].node.clone());
            self.error(
                file,
                node.text_range(),
                "a bind statement shall not bind an instantiation underneath the scope of another bind instantiation (§23.11)"
                    .to_owned(),
            );
        }
    }

    /// The names inside each configuration of the files (IEEE 1800 §33.4),
    /// read once the instance tree stands. A configuration names cells,
    /// libraries and instances; binding an instance as its rules say is
    /// elaboration's.
    fn resolve_configs(&mut self) {
        for element in 0..self.elements.len() {
            if self.elements[element].kind == ElementKind::Config {
                self.resolve_config(element);
            }
        }
    }

    /// The name `default clocking name ;` selects is that of a clocking
    /// block (IEEE 1800 §14.11). Any other clocking declaration is a scope,
    /// read on its own.
    fn default_clocking_reference(&mut self, scope: ScopeId, file: FileId, node: &SyntaxNode) {
        if self.wildcard_uses.is_some()
            || !ast::ClockingDecl::from_syntax(node.clone()).is_default_reference()
        {
            return;
        }
        let Some(node) = node.child_node(NAME) else {
            return;
        };
        let Some(name) = path::identifier(&node) else {
            return;
        };
        let used = self.used(file, &node);
        let target = match self.lookup(scope, &name, used) {
            Ok(symbol) if self.symbols[symbol].kind == SymbolKind::Clocking => Some(symbol),
            Ok(symbol) => {
                let what = self.symbols[symbol].kind.as_str();
                self.error(
                    file,
                    node.text_range(),
                    format!("`{name}` is {what}, not a clocking block (§14.11)"),
                );
                None
            }
            Err(miss) => {
                self.miss(file, &node, &name, miss);
                None
            }
        };
        self.references.push(Reference {
            node,
            scope,
            file,
            target: target.map(Target::Symbol),
            instance: None,
            sites: Vec::new(),
        });
    }

    /// The label after the keyword that closes a declaration, `endmodule : m`,
    /// `endfunction : f` and `endgroup : cg`, and after the `end` of a
    /// generate block, is the name of what the construct declares (IEEE 1800
    /// A.1.2, A.2.3, A.2.4, A.2.10, A.2.11, A.4.2, A.5.1, A.6.11). A mismatched
    /// label is reported at the label. A match refers to the declaration.
    /// The label of `endconfig` is read with its configuration (A.1.5).
    /// The parser checks the label of a named procedural block (A.6.3).
    fn check_end_labels(&mut self) {
        let mut closed = Vec::new();
        for (element, declaration) in self.elements.iter().enumerate() {
            let (what, end, clause) = match declaration.kind {
                ElementKind::Module | ElementKind::Macromodule => ("module", KW_endmodule, "A.1.2"),
                ElementKind::Interface => ("interface", KW_endinterface, "A.1.2"),
                ElementKind::Program => ("program", KW_endprogram, "A.1.2"),
                ElementKind::Package => ("package", KW_endpackage, "A.1.2"),
                ElementKind::Class => ("class", KW_endclass, "A.1.2"),
                ElementKind::Checker => ("checker", KW_endchecker, "A.1.2"),
                ElementKind::Primitive => ("primitive", KW_endprimitive, "A.5.1"),
                _ => continue,
            };
            let Some(node) = ast::end_label(&declaration.node, end) else {
                continue;
            };
            let declared_in = self.scopes[declaration.scope].parent;
            let symbol = self.element_symbol(element).or_else(|| {
                declared_in
                    .and_then(|scope| self.scopes[scope].symbols.get(&declaration.name).copied())
            });
            closed.push(ClosedLabel {
                scope: declaration.scope,
                file: declaration.file,
                node,
                what,
                name: declaration.name.clone(),
                rule: format!("the label of `end{what}` is the name of the {what} ({clause})"),
                symbol,
            });
        }
        for (symbol, declaration) in self.symbols.iter().enumerate() {
            // An embedded covergroup is a variable (§19.4), so it is told
            // by its declaration; the others by what the symbol is.
            let (what, end, keyword, clause) = match (&declaration.kind, declaration.node.kind()) {
                (SymbolKind::Function, _) => ("function", KW_endfunction, "endfunction", "A.2.3"),
                (SymbolKind::Task, _) => ("task", KW_endtask, "endtask", "A.2.4"),
                (SymbolKind::Sequence, _) => ("sequence", KW_endsequence, "endsequence", "A.2.10"),
                (SymbolKind::Property, _) => ("property", KW_endproperty, "endproperty", "A.2.10"),
                (_, COVERGROUP_DECL) => ("covergroup", KW_endgroup, "endgroup", "A.2.11"),
                (SymbolKind::Clocking, _) => {
                    ("clocking block", KW_endclocking, "endclocking", "A.6.11")
                }
                _ => continue,
            };
            if let Some(node) = ast::end_label(&declaration.node, end) {
                closed.push(ClosedLabel {
                    scope: declaration.scope,
                    file: declaration.file,
                    node,
                    what,
                    name: declaration.name.clone(),
                    rule: format!("the label of `{keyword}` is the name of the {what} ({clause})"),
                    symbol: Some(symbol),
                });
            }
        }
        // A generate block declares its name in the scope around it, and
        // the alternatives of a conditional share one symbol (§27.5, §27.6).
        let mut blocks = BTreeMap::new();
        for (symbol, declaration) in self.symbols.iter().enumerate() {
            match &declaration.kind {
                SymbolKind::Scope => {
                    if let Some(members) = declaration.members {
                        blocks.insert(members, symbol);
                    }
                }
                SymbolKind::ConditionalScope(alternatives) => {
                    for &alternative in alternatives {
                        blocks.insert(alternative, symbol);
                    }
                }
                _ => {}
            }
        }
        let mut seen = BTreeSet::new();
        for (scope, block) in self.scopes.iter().enumerate() {
            let (Some(name), Some(node), Some(declared_in)) =
                (block.name.clone(), block.node.clone(), block.parent)
            else {
                continue;
            };
            if !matches!(
                block.kind,
                ScopeKind::GenerateBlock | ScopeKind::GenerateLoop
            ) || node.kind() != GENERATE_BLOCK
            {
                continue;
            }
            let Some(label) = ast::end_label(&node, KW_end) else {
                continue;
            };
            let range = label.text_range();
            if !seen.insert((block.file, range.start, range.end)) {
                continue;
            }
            closed.push(ClosedLabel {
                scope: declared_in,
                file: block.file,
                node: label,
                what: "generate block",
                name,
                rule: "the label after `end` is the name of the generate block (A.4.2)".to_owned(),
                symbol: blocks.get(&scope).copied(),
            });
        }
        for label in closed {
            self.closed_label(label);
        }
    }

    /// The label after the keyword that closes the body a declaration
    /// outside the class gives a method (IEEE 1800 §8.24) names the method.
    fn out_of_block_label(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        kind: ScopeKind,
        symbol: SymbolId,
        name: &str,
    ) {
        let (what, end, clause) = match kind {
            ScopeKind::Task => ("task", KW_endtask, "A.2.4"),
            _ => ("function", KW_endfunction, "A.2.3"),
        };
        if let Some(node) = ast::end_label(node, end) {
            self.closed_label(ClosedLabel {
                scope,
                file,
                node,
                what,
                name: name.to_owned(),
                rule: format!("the label of `end{what}` is the name of the {what} ({clause})"),
                symbol: Some(symbol),
            });
        }
    }

    /// The label after a keyword that closes a construct names the `what`
    /// called `name`: one of another name is reported at the label, and one
    /// that names it is a reference to its `symbol`.
    fn closed_label(&mut self, label: ClosedLabel) {
        let named = path::identifier(&label.node).is_some_and(|written| written == label.name);
        if !named {
            self.error(
                label.file,
                label.node.text_range(),
                format!(
                    "`{}` does not name the {} `{}` it closes: {}",
                    label.node.text(),
                    label.what,
                    label.name,
                    label.rule
                ),
            );
        }
        let symbol = named.then_some(label.symbol).flatten();
        self.connection_reference(label.scope, label.file, label.node, symbol);
    }

    /// The names of one configuration. iapyx reads no library map file, so
    /// every cell of a compilation is in the library `work` (§33.3.1),
    /// which is the library that contains the configuration: a cell named
    /// without a library and one named with `work` are read among the cells
    /// of the compilation, and another library is reported at its name.
    fn resolve_config(&mut self, element: ElementId) {
        let file = self.elements[element].file;
        let scope = self.elements[element].scope;
        let name = self.elements[element].name.clone();
        let config = ast::ConfigDecl::from_syntax(self.elements[element].node.clone());
        let start = |node: &SyntaxNode| {
            node.first_token()
                .map_or_else(|| node.text_range(), |token| token.text_range())
        };
        let clauses: Vec<SyntaxNode> = config.clauses().collect();
        let designs: Vec<(usize, SyntaxNode)> = clauses
            .iter()
            .enumerate()
            .filter(|(_, clause)| clause.kind() == CONFIG_DESIGN)
            .map(|(index, clause)| (index, clause.clone()))
            .collect();
        let mut tops: Vec<ElementId> = Vec::new();
        if designs.is_empty() {
            let at = config
                .syntax()
                .child_node(NAME)
                .map_or_else(|| start(config.syntax()), |name| name.text_range());
            self.error(
                file,
                at,
                format!(
                    "configuration `{name}` has no design statement: there shall be one and only one (§33.4.1.1)"
                ),
            );
        }
        for (number, (order, design)) in designs.iter().enumerate() {
            let at = start(design);
            if number > 0 {
                let first = start(&designs[0].1);
                self.error(
                    file,
                    at,
                    format!(
                        "configuration `{name}` has a second design statement: there shall be one and only one, and the first is at {} (§33.4.1.1)",
                        self.position(file, first)
                    ),
                );
            } else if *order > 0 {
                self.error(
                    file,
                    at,
                    "the design statement shall appear before any config rule statement (§33.4.1.1)"
                        .to_owned(),
                );
            }
            let mut cells = 0;
            for cell in design.child_nodes(CELL_REF) {
                let names = cell_names(&cell);
                let Some(last) = names.last() else {
                    continue;
                };
                cells += 1;
                let Some(found) = self.config_cell(&names, file, scope, false) else {
                    continue;
                };
                let kind = self.elements[found].kind;
                if is_top(kind) {
                    if number == 0 {
                        tops.push(found);
                    }
                } else if kind == ElementKind::Config {
                    self.error(
                        file,
                        last.range,
                        format!(
                            "`{}` is a configuration: the cells a design statement names cannot be configurations (§33.4.1.1)",
                            last.text
                        ),
                    );
                } else {
                    self.error(
                        file,
                        last.range,
                        format!(
                            "`{}` is {}: the design statement names a top-level module, an interface or a program of the design (§33.4.1.1)",
                            last.text,
                            kind.with_article()
                        ),
                    );
                }
            }
            if cells == 0 {
                self.error(
                    file,
                    at,
                    format!(
                        "the design statement of configuration `{name}` names no cell (§33.4.1.1)"
                    ),
                );
            }
        }
        // The local parameters of the configuration (IEEE 1800 §33.4.3):
        // what their types and their values name is read in it.
        for param in config.localparams() {
            self.config_localparam(file, &param);
            self.walk(scope, file, param.syntax());
        }
        let mut default_liblist: Option<TextRange> = None;
        let mut bindings = ConfigBindings::default();
        let mut instance_clauses = Vec::new();
        let mut cell_overrides = Vec::new();
        let mut instance_overrides = Vec::new();
        for clause in &clauses {
            match clause.first_token().map(|token| token.kind()) {
                Some(KW_default) => {
                    if let Some(list) = clause.child_node(CONFIG_LIBLIST) {
                        if let Some(first) = default_liblist {
                            self.error(
                                file,
                                start(clause),
                                format!(
                                    "a second default clause for a liblist in configuration `{name}`: there cannot be more than one default clause that specifies the expansion clause, and the first is at {} (§33.4.1.2)",
                                    self.position(file, first)
                                ),
                            );
                        } else {
                            default_liblist = Some(start(clause));
                        }
                        self.config_liblist(&list, file);
                    } else if let Some(use_clause) = clause.child_node(CONFIG_USE) {
                        self.error(
                            file,
                            keyword(clause, KW_use),
                            "the use expansion clause cannot be used with a default selection clause (§33.4.1.2)"
                                .to_owned(),
                        );
                        let bound =
                            self.config_use(keyword(clause, KW_use), &use_clause, file, scope);
                        self.config_overrides(
                            bound,
                            Selection::default(),
                            &use_clause,
                            file,
                            scope,
                        );
                    }
                }
                Some(KW_instance) => {
                    if let Some(list) = clause.child_node(CONFIG_LIBLIST) {
                        self.config_liblist(&list, file);
                    }
                    let bound = clause.child_node(CONFIG_USE).and_then(|use_clause| {
                        self.config_use(keyword(clause, KW_use), &use_clause, file, scope)
                    });
                    let names = clause
                        .child_node(CELL_REF)
                        .map(|cell| cell_names(&cell))
                        .unwrap_or_default();
                    instance_clauses.push((names, bound, clause));
                }
                Some(KW_cell) => {
                    let names = clause
                        .child_node(CELL_REF)
                        .map(|cell| cell_names(&cell))
                        .unwrap_or_default();
                    let selection = if names.is_empty() {
                        self.error(
                            file,
                            start(clause),
                            format!(
                                "a cell clause of configuration `{name}` names no cell (§33.4.1.4)"
                            ),
                        );
                        None
                    } else {
                        if names.len() > 1 && clause.child_node(CONFIG_LIBLIST).is_some() {
                            self.error(
                                file,
                                names[0].range,
                                "a cell clause that names a library shall not have a liblist clause (§33.4.1.4)"
                                    .to_owned(),
                            );
                        }
                        let found = self.config_cell(&names, file, scope, false);
                        if let Some((last, cell)) = names.last().zip(found) {
                            if !is_selectable(self.elements[cell].kind) {
                                self.error(
                                    file,
                                    last.range,
                                    format!(
                                        "`{}` is {}: a cell clause selects instances of a module, a primitive, an interface or a program (§33.4, §33.4.1.4)",
                                        last.text,
                                        self.elements[cell].kind.with_article()
                                    ),
                                );
                            }
                        }
                        found
                    };
                    if let Some(list) = clause.child_node(CONFIG_LIBLIST) {
                        self.config_liblist(&list, file);
                    }
                    if let Some(use_clause) = clause.child_node(CONFIG_USE) {
                        let bound =
                            self.config_use(keyword(clause, KW_use), &use_clause, file, scope);
                        let bound = bound.or_else(|| {
                            self.implicit_config(
                                keyword(clause, KW_use),
                                &use_clause,
                                file,
                                selection,
                            )
                        });
                        // Instance selection takes precedence over a cell
                        // rule, including instance rules written later.
                        if Self::config_assigns_parameters(&use_clause) {
                            if let Some(cell) = selection {
                                bindings.cell_parameters.insert(cell);
                            }
                            cell_overrides.push((bound, selection, use_clause));
                        }
                        if let Some((cell, bound)) = selection.zip(bound) {
                            bindings.cells.insert(cell, bound);
                        }
                    }
                }
                _ => {}
            }
        }
        // Resolve ancestors before descendants, even when a rule appears
        // later in the source. A binding can introduce a different set of children.
        instance_clauses.sort_by_key(|(names, _, _)| names.len());
        for (names, mut bound, clause) in instance_clauses {
            let mut selected = Selection::default();
            'path: {
                let Some(first) = names.first() else {
                    self.error(
                        file,
                        start(clause),
                        format!(
                            "an instance clause of configuration `{name}` names no instance (§33.4.1.3)"
                        ),
                    );
                    break 'path;
                };
                let text = CellName::path(&names);
                // Nothing is under a top the design statement does not name.
                if tops.is_empty() {
                    break 'path;
                }
                let Some(&top) = tops
                    .iter()
                    .find(|&&top| self.elements[top].name == first.text)
                else {
                    let cells = join(
                        &tops
                            .iter()
                            .map(|&top| self.elements[top].name.as_str())
                            .collect::<Vec<_>>(),
                    );
                    if first.node.is_none() {
                        self.error(
                            file,
                            first.range,
                            format!(
                                "`*` names no instance: an instance clause starts at a top-level cell the design statement names, {cells} (§33.4.1.3)"
                            ),
                        );
                    } else {
                        self.error(
                            file,
                            first.range,
                            format!(
                                "`{}` is not a cell the design statement of configuration `{name}` names: an instance clause starts at a top-level cell it names, {cells} (§33.4.1.3)",
                                first.text
                            ),
                        );
                    }
                    break 'path;
                };
                if let Some(symbol) = self.element_symbol(top) {
                    self.config_reference(first, symbol, file, scope);
                }
                let Some(found) = self.config_instances(top, &names, &bindings, file, scope, &text)
                else {
                    break 'path;
                };
                selected = found;
                if let Some(use_clause) = clause.child_node(CONFIG_USE) {
                    bound = bound.or_else(|| {
                        self.implicit_config(
                            keyword(clause, KW_use),
                            &use_clause,
                            file,
                            selected.cell,
                        )
                    });
                }
                let mut rule = &mut bindings.instances;
                for name in &names {
                    rule = rule.children.entry(name.text.clone()).or_default();
                }
                rule.selected = true;
                rule.bound = bound;
                rule.parameters = clause
                    .child_node(CONFIG_USE)
                    .is_some_and(|use_clause| Self::config_assigns_parameters(&use_clause));
            }
            if let Some(use_clause) = clause.child_node(CONFIG_USE) {
                instance_overrides.push((bound, selected, use_clause));
            }
        }
        // Names in override values are read once every clause is known: the
        // definition an instance has depends on all of them (§33.4.1).
        for (bound, mut selected, use_clause) in instance_overrides {
            selected.tops = &tops;
            selected.bindings = Some(&bindings);
            self.config_overrides(bound, selected, &use_clause, file, scope);
        }
        if !cell_overrides.is_empty() {
            let root_sites: BTreeMap<_, _> = self
                .instances
                .iter()
                .enumerate()
                .filter_map(|(id, instance)| {
                    (instance.parent == Some(ROOT)).then_some((instance.element?, id))
                })
                .collect();
            let missing_roots = tops
                .iter()
                .copied()
                .filter(|top| !root_sites.contains_key(top))
                .collect();
            let default_bodies = self.default_bodies(&missing_roots);
            for (bound, cell, use_clause) in cell_overrides {
                let selected = match cell {
                    Some(cell) => {
                        self.cell_selection(&tops, cell, &bindings, &root_sites, &default_bodies)
                    }
                    None => Selection::default(),
                };
                self.config_overrides(bound, selected, &use_clause, file, scope);
            }
        }
        // `endconfig [ : config_identifier ]` (A.1.5): the label is the name
        // of the configuration it closes.
        let label = config
            .syntax()
            .children_with_tokens()
            .skip_while(|element| element.kind() != KW_endconfig)
            .filter_map(|element| match element {
                SyntaxElement::Node(node) if node.kind() == NAME => Some(node),
                _ => None,
            })
            .next();
        if let Some(node) = label {
            let named = path::identifier(&node).is_some_and(|label| label == name);
            if !named {
                self.error(
                    file,
                    node.text_range(),
                    format!(
                        "`{}` does not name the configuration `{name}` it closes: the label of `endconfig` is the name of the configuration (A.1.5)",
                        node.text()
                    ),
                );
            }
            let symbol = named.then(|| self.element_symbol(element)).flatten();
            self.connection_reference(scope, file, node, symbol);
        }
    }

    /// The cell a `[library .] cell` reference of a configuration names
    /// (IEEE 1800 §33.4.1.1, §33.4.1.4, §33.4.1.6), as a reference of
    /// `scope`. With `config`, the cell is a configuration; a module of the
    /// same name does not hide it (§33.2.1).
    fn config_cell(
        &mut self,
        names: &[CellName],
        file: FileId,
        scope: ScopeId,
        config: bool,
    ) -> Option<ElementId> {
        let (library, cell) = match names {
            [cell] => (None, cell),
            [library, cell] => (Some(library), cell),
            [first, ..] if first.node.is_none() => {
                self.error(
                    file,
                    first.range,
                    "`*` names no cell: a cell of a configuration is named `cell` or `library.cell` (§33.4.1)"
                        .to_owned(),
                );
                return None;
            }
            [_, _, third, ..] => {
                self.error(
                    file,
                    third.range,
                    format!(
                        "`{}` is one name too many: a cell of a configuration is named `cell` or `library.cell` (§33.4.1)",
                        third.text
                    ),
                );
                return None;
            }
            [] => return None,
        };
        if let Some(library) = library {
            if library.node.is_none() {
                self.error(
                    file,
                    library.range,
                    "`*` names no library: a cell of a configuration is named `cell` or `library.cell` (§33.4.1)"
                        .to_owned(),
                );
                return None;
            }
            if library.text != WORK {
                self.error(
                    file,
                    library.range,
                    format!(
                        "library `{}` is not `work`: iapyx reads no library map file, so every cell of a compilation is in the library `work` (§33.3.1)",
                        library.text
                    ),
                );
                return None;
            }
        }
        if cell.node.is_none() {
            self.error(
                file,
                cell.range,
                "`*` names no cell: a cell of a configuration is named `cell` or `library.cell` (§33.4.1)"
                    .to_owned(),
            );
            return None;
        }
        let symbol = if config {
            match self.config_named(&cell.text) {
                Some(symbol) => Some(symbol),
                None => match self.cell_named(&cell.text) {
                    Some(symbol) => {
                        self.error(
                            file,
                            cell.range,
                            format!(
                                "`{}` is {}: `:config` names a configuration (§33.4.1.6)",
                                cell.text,
                                self.elements[self.element_of_symbol(symbol)]
                                    .kind
                                    .with_article()
                            ),
                        );
                        return None;
                    }
                    None => None,
                },
            }
        } else {
            self.cell_named(&cell.text)
        };
        let Some(symbol) = symbol else {
            self.error(
                file,
                cell.range,
                format!(
                    "`{}` is not a cell of the compilation: no module, interface, program, primitive or configuration is declared with that name (§33.2.1)",
                    cell.text
                ),
            );
            return None;
        };
        self.config_reference(cell, symbol, file, scope);
        Some(self.element_of_symbol(symbol))
    }

    /// The libraries a liblist clause names (IEEE 1800 §33.4.1.5). `work`
    /// is the one iapyx knows, as it reads no library map file (§33.3.1).
    fn config_liblist(&mut self, list: &SyntaxNode, file: FileId) {
        for library in list.child_nodes(NAME) {
            let Some(text) = path::identifier(&library) else {
                continue;
            };
            if text != WORK {
                self.error(
                    file,
                    library.text_range(),
                    format!(
                        "library `{text}` is not `work`: iapyx reads no library map file, so every cell of a compilation is in the library `work` (§33.3.1)"
                    ),
                );
            }
        }
    }

    /// The names of a use clause of a configuration (IEEE 1800 §33.4.1.6):
    /// the cell an instance or a cell is bound to, a module, a primitive, an
    /// interface, a program or a configuration, and with `:config` a
    /// configuration. The element the clause binds to.
    fn config_use(
        &mut self,
        at: TextRange,
        use_clause: &SyntaxNode,
        file: FileId,
        scope: ScopeId,
    ) -> Option<ElementId> {
        let names = use_clause
            .child_node(CELL_REF)
            .map(|cell| cell_names(&cell))
            .unwrap_or_default();
        let config = use_clause
            .children_with_tokens()
            .any(|element| element.kind() == COLON);
        let Some(last) = names.last() else {
            // Parameter overrides alone, `use .W(4)`, bind the cell the
            // clause selects (§A.1.5), and with `:config` the configuration
            // of that cell's name ([`Self::implicit_config`]); with no
            // overrides there is nothing to bind.
            if use_clause.child_node(CONFIG_PARAM_LIST).is_none() {
                self.error(
                    file,
                    at,
                    "a use clause of a configuration names no cell (§33.4.1.6)".to_owned(),
                );
            }
            return None;
        };
        let found = self.config_cell(&names, file, scope, config);
        let bound = found.filter(|&found| is_bindable(self.elements[found].kind));
        if let Some(found) = found.filter(|_| bound.is_none()) {
            self.error(
                file,
                last.range,
                format!(
                    "`{}` is {}: a use clause binds an instance to a module, a primitive, an interface, a program or a configuration (§33.4, §33.4.1.6)",
                    last.text,
                    self.elements[found].kind.with_article()
                ),
            );
        }
        bound
    }

    /// The configuration `use .W(4):config;` binds: the clause names no cell,
    /// so the suffix names the configuration of the cell the clause selects
    /// (§33.4.1.6, A.1.5). `cell` is that cell; `None` when the clause is
    /// not that form or the selection has already been reported.
    fn implicit_config(
        &mut self,
        at: TextRange,
        use_clause: &SyntaxNode,
        file: FileId,
        cell: Option<ElementId>,
    ) -> Option<ElementId> {
        let configuration = use_clause
            .children_with_tokens()
            .any(|element| element.kind() == COLON);
        let names_a_cell = use_clause
            .child_node(CELL_REF)
            .is_some_and(|cell| !cell_names(&cell).is_empty());
        if !configuration || names_a_cell || use_clause.child_node(CONFIG_PARAM_LIST).is_none() {
            return None;
        }
        let name = self.elements[cell?].name.clone();
        let Some(symbol) = self.config_named(&name) else {
            self.error(
                file,
                at,
                format!(
                    "`{name}` names no configuration: a use clause with `:config` and no cell binds the cell it selects to the configuration of that name (§33.4.1.6)"
                ),
            );
            return None;
        };
        Some(self.element_of_symbol(symbol))
    }

    fn config_assigns_parameters(use_clause: &SyntaxNode) -> bool {
        use_clause
            .child_node(CONFIG_PARAM_LIST)
            .is_some_and(|list| ast::ConfigParam::from_list(&list).next().is_some())
    }

    /// The parameter overrides of a use clause (IEEE 1800 §33.4.3, A.1.5):
    /// each names a parameter of the cell the clause binds to, or, when it
    /// names no cell, of the instance or the cell the clause selects, and a
    /// local parameter is one that cannot be overridden. A clause with
    /// `:config` binds an instance to a configuration, and no clause of the
    /// standard says what its overrides name: the values are read and the
    /// names are not compared.
    fn config_overrides(
        &mut self,
        bound: Option<ElementId>,
        selected: Selection<'_>,
        use_clause: &SyntaxNode,
        file: FileId,
        scope: ScopeId,
    ) {
        let Some(list) = use_clause.child_node(CONFIG_PARAM_LIST) else {
            return;
        };
        let configuration = use_clause
            .children_with_tokens()
            .any(|element| element.kind() == COLON);
        let names_a_cell = use_clause
            .child_node(CELL_REF)
            .is_some_and(|cell| !cell_names(&cell).is_empty());
        let target = if configuration {
            None
        } else if names_a_cell {
            bound
        } else {
            selected.cell
        };
        for param in ast::ConfigParam::from_list(&list) {
            let node = param.syntax();
            let value = param.value();
            if let Some(name) = node.child_node(NAME) {
                let text = path::identifier(&name).unwrap_or_default();
                let symbol =
                    target.and_then(|cell| self.overridden_parameter(file, cell, &text, &name));
                // `.T()` gives a type parameter its declared default
                // (§33.4.3): only an actual is a type to check.
                if let Some(argument) = param.argument().filter(|_| value.is_some()) {
                    if (selected.unknown_generate.is_none()
                        || !self.config_depends_on_parent(scope, &argument))
                        && matches!(
                            symbol.map(|id| &self.symbols[id].kind),
                            Some(SymbolKind::TypeParam { .. })
                        )
                    {
                        let read = self.config_read_in(scope, &selected, &argument);
                        if let Ok(Some(actual)) = self.type_actual_path(file, &argument) {
                            self.config_name(&read, &selected, file, &actual, |this, read_in| {
                                let (reference, _) = this.type_reference(read_in, file, &actual);
                                this.references.push(reference);
                            });
                            // `config_name` records the name's reference
                            // last: what is not a type has no target.
                            if let Some(reference) = self.references.pop() {
                                let reference = self.checked_type(reference);
                                self.references.push(reference);
                            }
                            self.typed.push(actual);
                        }
                    }
                }
                self.connection_reference(scope, file, name, symbol);
            }
            if let Some(value) = value {
                let uncertain = selected
                    .unknown_generate
                    .filter(|_| self.config_depends_on_parent(scope, &value));
                if let Some(uncertain) = uncertain {
                    let parent = self.config_parent_name(uncertain);
                    let cell = &self.elements[selected.cell.expect("selected cell")].name;
                    self.error(
                        file,
                        value.text_range(),
                        format!(
                            "cannot determine generate activity in {parent} for this configuration: the value of the cell override depends on whether it selects an instance of `{cell}` there (§33.4.3)"
                        ),
                    );
                } else {
                    self.config_value(scope, &selected, file, &value);
                }
            }
        }
    }

    /// Whether reading `node`, the value of an override, depends on which
    /// parent scope it is read in (§33.4.3): it names something the
    /// configuration does not declare itself. While the activity of a
    /// generate branch is unknown, only such a value cannot be checked; a
    /// literal, a local parameter of the configuration or a type keyword
    /// reads the same in every parent.
    fn config_depends_on_parent(&self, scope: ScopeId, node: &SyntaxNode) -> bool {
        node.descendants()
            .filter(|inner| inner.kind() == PATH_EXPR)
            .any(|inner| {
                let parsed = path::parse(&inner);
                let Some(first) = parsed.segments.first() else {
                    return false;
                };
                !(first.system
                    || first.keyword.is_some()
                    || (parsed.segments.len() == 1
                        && self.scopes[scope].symbols.contains_key(&first.text)))
            })
    }

    /// The value of a parameter override (IEEE 1800 §33.4.3): a literal, a
    /// local parameter of the configuration, a parameter identifier resolved
    /// starting in the scope the selected instance is in, its parent, or in
    /// that of each instance of the selected cell, a built-in constant
    /// system function of those, or a hierarchical identifier of a design
    /// parameter, which stands alone. A name the configuration does not
    /// declare itself is the parent's: a declaration of the compilation unit
    /// that the configuration also sees does not hide the parent's.
    fn config_value(
        &mut self,
        scope: ScopeId,
        selected: &Selection<'_>,
        file: FileId,
        value: &SyntaxNode,
    ) {
        let parents = &selected.parents;
        let paths: Vec<SyntaxNode> = value
            .descendants()
            .filter(|node| node.kind() == PATH_EXPR)
            .collect();
        // A hierarchical identifier is the whole value.
        let alone = value.kind() == PATH_EXPR
            || (value.kind() == EXPR
                && value.children().count() == 1
                && value.children().all(|child| child.kind() == PATH_EXPR));
        let hierarchical = |node: &SyntaxNode| {
            let parsed = path::parse(node);
            parsed.segments.len() > 1
                && parsed.segments.first().is_some_and(|first| {
                    (!first.system || first.text == "$root") && first.keyword.is_none()
                })
        };
        if let Some(node) = paths.first().filter(|node| alone && hierarchical(node)) {
            self.config_path(scope, selected, file, node);
            return;
        }
        let mut in_parent = Vec::new();
        if !parents.is_empty() {
            for node in &paths {
                let parsed = path::parse(node);
                let Some(first) = parsed.segments.first() else {
                    continue;
                };
                if first.system || first.keyword.is_some() {
                    continue;
                }
                let own = parsed.segments.len() == 1
                    && self.scopes[scope].symbols.contains_key(&first.text);
                if !own {
                    in_parent.push(node.clone());
                }
            }
        }
        let before = self.references.len();
        if in_parent.is_empty() {
            self.walk(scope, file, value);
        } else {
            self.walk_in_parent(scope, selected, file, value, &in_parent);
        }
        // Only a built-in constant system function is called (§33.4.3).
        for call in value.descendants().filter(|node| node.kind() == CALL) {
            let Some(callee) = call.child_node(PATH_EXPR) else {
                continue;
            };
            let parsed = path::parse(&callee);
            if parsed.segments.first().is_some_and(|first| first.system) {
                continue;
            }
            // An unresolved callee has been reported.
            let resolved = self.references[before..]
                .iter()
                .any(|reference| reference.node == callee && reference.target.is_some());
            if resolved {
                self.error(
                    file,
                    callee.text_range(),
                    format!(
                        "`{}` is called in the value of an override: a call in an override is of a built-in constant system function, not of a function the design declares (§33.4.3)",
                        parsed.text()
                    ),
                );
            }
        }
        // A select on a standalone name can still contain a nested path.
        for node in paths.iter().skip(usize::from(alone)) {
            if path::parse(node).links.contains(&Link::Member) {
                self.error(
                    file,
                    node.text_range(),
                    format!(
                        "the hierarchical identifier `{}` is part of an expression: a hierarchical identifier of a design parameter stands alone as the value of an override (§33.4.3)",
                        path::parse(node).text()
                    ),
                );
            }
        }
    }

    /// The scopes the type `node`, the value of a type override, is resolved
    /// starting in: those of the selected instance or of each instance of
    /// the selected cell, unless the configuration declares its name itself
    /// (§33.4.3).
    fn config_read_in(
        &self,
        scope: ScopeId,
        selected: &Selection<'_>,
        node: &SyntaxNode,
    ) -> Vec<ScopeId> {
        let own = node
            .descendants()
            .find(|inner| inner.kind() == PATH_EXPR)
            .is_some_and(|inner| {
                matches!(path::parse(&inner).segments.as_slice(), [only]
                    if self.scopes[scope].symbols.contains_key(&only.text))
            });
        if own || selected.parents.is_empty() {
            vec![scope]
        } else {
            selected.parents.clone()
        }
    }

    /// A hierarchical identifier that is the whole value of an override
    /// (IEEE 1800 §33.4.3): resolved starting in the scope the selected
    /// instance is in, or in that of each instance of the selected cell, it
    /// names a parameter of the design, not through an arrayed instance or a
    /// generate block; an index it carries is a literal or a local parameter
    /// of the configuration.
    fn config_path(
        &mut self,
        scope: ScopeId,
        selected: &Selection<'_>,
        file: FileId,
        node: &SyntaxNode,
    ) {
        let parsed = path::parse(node);
        let text = parsed.text();
        for select in node.child_nodes(SELECT) {
            self.walk(scope, file, &select);
            if !self.config_index(scope, &select) {
                self.error(
                    file,
                    select.text_range(),
                    format!(
                        "the index `{}` of `{text}` is not a literal or a local parameter of the configuration: the index of a hierarchical identifier in an override is one of those (§33.4.3)",
                        select.text()
                    ),
                );
            }
        }
        let parents = match selected.parents.as_slice() {
            [] => vec![scope],
            parents => parents.to_vec(),
        };
        self.config_name(&parents, selected, file, node, |this, read_in| {
            this.config_path_in(read_in, file, node, &parsed, selected)
        });
    }

    /// A hierarchical identifier that is the whole value of an override, read
    /// starting in `read_in` (IEEE 1800 §33.4.3): it names a parameter and
    /// not another declaration, and does not resolve through an arrayed
    /// instance or a generate block. Each instance it passes through below
    /// a top-level cell of the design statement is read in the definition
    /// the configuration gives that occurrence (§33.4.1), which
    /// [`Self::config_entered`] tracks while the identifier is resolved.
    fn config_path_in(
        &mut self,
        read_in: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        parsed: &Path,
        selected: &Selection<'_>,
    ) {
        let text = parsed.text();
        let saved = self.config_lens.take();
        self.config_lens = selected.bindings.map(|bindings| ConfigLens {
            bindings: bindings.clone(),
            tops: selected.tops.to_vec(),
            entered: None,
        });
        let Resolved {
            target,
            instance,
            sites,
            through,
            ..
        } = self.resolve_path(read_in, file, node, parsed, PathUse::ConfigValue, None);
        self.config_lens = saved;
        if let Some(through) = through {
            self.error(
                file,
                through.at,
                format!(
                    "`{text}` resolves through {}: a hierarchical identifier in an override names a parameter without passing an arrayed instance or a generate block (§33.4.3)",
                    through.what
                ),
            );
        } else if let Some(found) = target {
            if let Some(what) = self.config_non_parameter(found, None) {
                self.error(
                    file,
                    parsed
                        .segments
                        .last()
                        .map_or(node.text_range(), |last| last.node.text_range()),
                    format!(
                        "`{text}` is {what}, not a parameter: a hierarchical identifier in an override names a parameter of the design (§33.4.3)"
                    ),
                );
            }
        }
        self.references.push(Reference {
            node: node.clone(),
            scope: read_in,
            file,
            target,
            instance,
            sites,
        });
    }

    /// Where a hierarchical identifier in the value of an override that has
    /// got to `cursor` is in the configuration being read (IEEE 1800
    /// §33.4.1): an instance, or a scope of one, whose members are read in
    /// a definition the configuration gives it, which the static instance
    /// tree was not built from. `None` everywhere else, where the declared
    /// hierarchy is read as it is. Such an instance has no instance in the
    /// tree, so the one the identifier entered last is kept by its
    /// declaration.
    fn config_entered(&mut self, cursor: &Cursor) -> Option<Entered> {
        let entered = match cursor {
            Cursor::Instance(id) => self.config_entered_instance(*id),
            // A generate block of the definition an instance is bound to.
            Cursor::Scope(_, Some(id)) => {
                self.config_entered_instance(*id).map(|entered| Entered {
                    path: None,
                    ..entered
                })
            }
            // A scope or a declaration without an instance of the tree is
            // read in the instance entered last.
            Cursor::Scope(_, None) => self.config_entered_last().map(|(_, entered)| Entered {
                path: None,
                ..entered
            }),
            Cursor::Symbol(symbol) => self
                .config_entered_last()
                .filter(|(reached, _)| reached == symbol)
                .map(|(_, entered)| entered),
            _ => None,
        };
        if !matches!(cursor, Cursor::Scope(_, None) | Cursor::Symbol(_)) {
            if let Some(lens) = self.config_lens.as_mut() {
                lens.entered = None;
            }
        }
        entered
    }

    /// The instance the identifier entered last and where it got to in it.
    fn config_entered_last(&self) -> Option<(SymbolId, Entered)> {
        self.config_lens.as_ref()?.entered.clone()
    }

    /// The instance `id` of the static instance tree, when it is below a
    /// top-level cell of the design statement and the configuration binds
    /// it to another definition than the one it is declared with.
    fn config_entered_instance(&self, id: InstanceId) -> Option<Entered> {
        let lens = self.config_lens.as_ref()?;
        let declared = self.instances[id].element?;
        let (names, direct) = self.config_site(id)?;
        let path = direct.then(|| names.iter().map(ToString::to_string).collect());
        let definition = lens
            .bindings
            .effective(declared, lens.bindings.rule(path.as_deref()));
        (definition != declared).then_some(Entered {
            definition,
            rebound: true,
            path,
        })
    }

    /// The names of the instance `id` from its top-level instance, and
    /// whether an instance clause can select it: it and each instance above
    /// it is declared directly in the element of the instance above, not in
    /// a generate block (§33.4.1.3). `None` below a top-level cell the
    /// design statement does not name, which the configuration binds nothing
    /// of.
    fn config_site(&self, id: InstanceId) -> Option<(Vec<&str>, bool)> {
        let tops = &self.config_lens.as_ref()?.tops;
        let mut names = Vec::new();
        let mut direct = true;
        let mut current = id;
        while let Some(above) = self.instances[current]
            .parent
            .filter(|&parent| parent != ROOT)
        {
            let instance = &self.instances[current];
            names.push(instance.name.as_str());
            let owner = self.instances[above].element?;
            direct &= instance.scope == self.elements[owner].scope;
            current = above;
        }
        let top = &self.instances[current];
        let declared = top.element?;
        names.push(top.name.as_str());
        names.reverse();
        tops.contains(&declared).then_some((names, direct))
    }

    /// The diagnostic of the member `segment` of the path `text` that the
    /// instance `instance` does not declare, in the definition the
    /// configuration entered: it names the definition the instance is bound
    /// to when that is what took the name away.
    fn config_undeclared(
        &self,
        segment: &Segment,
        text: &str,
        instance: &str,
        entered: Option<&Entered>,
    ) -> String {
        match entered {
            Some(Entered {
                rebound: true,
                definition,
                ..
            }) => {
                let definition = &self.elements[*definition];
                format!(
                    "the configuration binds the instance `{instance}` to {} `{}`, which does not declare `{}` ({text})",
                    definition.kind.as_str(),
                    definition.name,
                    segment.text
                )
            }
            _ => format!(
                "`{}` is not declared in `{instance}` ({text})",
                segment.text
            ),
        }
    }

    /// `member_cursor`, and, where the identifier has entered an instance
    /// whose definition the configuration changed, the instance a member
    /// declares is entered the same way: it has no instance in the static
    /// instance tree either (§33.4.1).
    fn config_member(
        &mut self,
        symbol: SymbolId,
        instance: Option<InstanceId>,
        segment: &Segment,
        file: FileId,
        text: &str,
        entered: Option<&Entered>,
    ) -> Option<Cursor> {
        let cursor = self.member_cursor(symbol, instance, segment, file, text);
        if !matches!(cursor, Some(Cursor::Symbol(reached)) if reached == symbol) {
            return cursor;
        }
        let (Some(entered), Some(lens)) = (entered, self.config_lens.as_mut()) else {
            return cursor;
        };
        let declaration = &self.symbols[symbol];
        let SymbolKind::Instance {
            target: Some(declared),
            gate: false,
        } = declaration.kind
        else {
            return cursor;
        };
        let path = entered.path.as_ref().map(|path| {
            let mut path = path.clone();
            path.push(declaration.name.clone());
            path
        });
        let definition = lens
            .bindings
            .effective(declared, lens.bindings.rule(path.as_deref()));
        lens.entered = Some((
            symbol,
            Entered {
                definition,
                rebound: definition != declared,
                path,
            },
        ));
        cursor
    }

    /// What an override name denotes when it resolves to a non-parameter.
    fn config_non_parameter(
        &self,
        target: Target,
        lexical_scope: Option<ScopeId>,
    ) -> Option<&'static str> {
        match target {
            Target::Symbol(symbol) => match &self.symbols[symbol].kind {
                SymbolKind::Param { .. } | SymbolKind::TypeParam { .. } => None,
                SymbolKind::Genvar => {
                    // The loop index is an implicit localparam in every
                    // iteration (§27.4), including for a separately declared genvar.
                    let declaration = &self.symbols[symbol];
                    let mut scope = lexical_scope;
                    while let Some(id) = scope {
                        if self.loop_indices.get(&id) == Some(&declaration.name) {
                            return None;
                        }
                        if id == declaration.scope {
                            break;
                        }
                        scope = self.scopes[id].parent;
                    }
                    Some(declaration.kind.as_str())
                }
                kind => Some(kind.as_str()),
            },
            Target::Instance(_) => Some("an instance"),
            Target::Scope(_) => Some("a scope"),
            Target::Member(_) => Some("a member"),
            Target::Builtin => None,
        }
    }

    /// Whether the select of a hierarchical identifier in an override is one
    /// index that is a literal or a local parameter of the configuration
    /// `scope`, not a name it only sees (§33.4.3).
    fn config_index(&self, scope: ScopeId, select: &SyntaxNode) -> bool {
        let parts: Vec<SyntaxNode> = select.children().collect();
        let [index] = parts.as_slice() else {
            return false;
        };
        if is_literal(index) {
            return true;
        }
        let Some(ast::ExprKind::Path(name)) = ast::expr_kind(index.clone()) else {
            return false;
        };
        let parsed = path::parse(name.syntax());
        matches!(parsed.segments.as_slice(), [only]
        if !only.system && only.keyword.is_none() && only.selects.is_empty()
            && self.scopes[scope].symbols.get(&only.text).is_some_and(|&symbol| {
                matches!(self.symbols[symbol].kind, SymbolKind::Param { local: true })
            }))
    }

    /// `walk`, with the names `in_parent` resolved starting in the scopes of
    /// `selected`. The names are in source order. The nodes still to read
    /// sit in a work list, as in [`Self::walk`]: a chain of operations on
    /// one of those names is a tree as deep as it is long.
    fn walk_in_parent(
        &mut self,
        scope: ScopeId,
        selected: &Selection<'_>,
        file: FileId,
        node: &SyntaxNode,
        in_parent: &[SyntaxNode],
    ) {
        /// The children of a node still to read, or a path, once the selects
        /// written after it are read.
        enum Reading {
            Children(SyntaxNode, SyntaxNodeChildren),
            Path(SyntaxNode, bool),
        }
        let mut readings = vec![Reading::Children(node.clone(), node.children())];
        while let Some(reading) = readings.pop() {
            match reading {
                Reading::Path(written, callee) => {
                    self.path_in_parent(scope, selected, file, &written, callee, in_parent)
                }
                Reading::Children(node, mut children) => {
                    let Some(child) = children.next() else {
                        continue;
                    };
                    readings.push(Reading::Children(node.clone(), children));
                    if child.kind() == PATH_EXPR {
                        // Each index is an expression of its own. Resolve it
                        // once, with the same per-name choice of
                        // configuration or parent scope.
                        let callee = node.kind() == CALL
                            && node.child_node(PATH_EXPR).as_ref() == Some(&child);
                        readings.push(Reading::Path(child.clone(), callee));
                        let selects: Vec<SyntaxNode> = child.child_nodes(SELECT).collect();
                        readings.extend(
                            selects
                                .into_iter()
                                .rev()
                                .map(|select| Reading::Children(select.clone(), select.children())),
                        );
                    } else if written_under(in_parent, &child) {
                        readings.push(Reading::Children(child.clone(), child.children()));
                    } else {
                        self.walk_child(scope, file, &node, child);
                    }
                }
            }
        }
    }

    /// A path of the value of an override (IEEE 1800 §33.4.3): as any path
    /// where the configuration declares it, and starting in the scopes of
    /// the selected instance where it does not.
    fn path_in_parent(
        &mut self,
        scope: ScopeId,
        selected: &Selection<'_>,
        file: FileId,
        written: &SyntaxNode,
        callee: bool,
        in_parent: &[SyntaxNode],
    ) {
        let usage = if callee {
            PathUse::Call
        } else {
            PathUse::Value
        };
        if !in_parent.contains(written) {
            self.reference_path(scope, file, written.clone(), usage, None);
            return;
        }
        let parsed = path::parse(written);
        self.config_name(
            &selected.parents,
            selected,
            file,
            written,
            |this, read_in| {
                let (target, _) = this.reference_path(read_in, file, written.clone(), usage, None);
                let Some(found) = target.filter(|_| !callee) else {
                    return;
                };
                let [name] = parsed.segments.as_slice() else {
                    return;
                };
                if let Some(what) = this.config_non_parameter(found, Some(read_in)) {
                    this.error(
                        file,
                        name.node.text_range(),
                        format!(
                            "`{}` is {what}, not a parameter: a parameter identifier in an override names a parameter (§33.4.3)",
                            name.text
                        ),
                    );
                }
            },
        );
    }

    /// Generate activity at a specific configured occurrence. Without a
    /// matching elaboration, a declared generate block may or may not exist.
    fn config_generate_activity(
        &self,
        scope: ScopeId,
        owner: ElementId,
        site: Option<ConfigSite<'_>>,
    ) -> Result<bool, ScopeId> {
        if let Some(ConfigSite::Static(instance)) = site {
            return Ok(self.sites_of[scope].contains(&instance));
        }
        let mut current = scope;
        let mut unknown = None;
        while current != self.elements[owner].scope {
            if let Some(&source) = self.generate_sources.get(&current) {
                let active = match site {
                    Some(ConfigSite::Planned(body)) => {
                        body.generate_activity(self.scopes[current].kind, source)
                    }
                    _ => None,
                };
                match active {
                    Some(true) => {}
                    Some(false) => return Ok(false),
                    None => unknown = Some(current),
                }
            }
            current = self.scopes[current]
                .parent
                .expect("scope has a design element");
        }
        unknown.map_or(Ok(true), Err)
    }

    /// The declaring scopes of instances of `cell` below the design tops,
    /// except instances selected by a more specific instance rule (§33.4.1).
    /// Reuse the declared hierarchy for unchanged occurrences. Below a
    /// changed binding or parameter assignment, track any relevant generate
    /// branch whose activity cannot be determined from that hierarchy.
    fn cell_selection<'a>(
        &self,
        tops: &'a [ElementId],
        cell: ElementId,
        bindings: &'a ConfigBindings,
        root_sites: &BTreeMap<ElementId, InstanceId>,
        default_bodies: &BTreeMap<ElementId, ActiveBody>,
    ) -> Selection<'a> {
        let mut selected = Selection {
            cell: Some(cell),
            tops,
            bindings: Some(bindings),
            ..Selection::default()
        };
        let mut parents = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut pending = Vec::new();
        for &top in tops {
            let path = bindings.instances.children.get(&self.elements[top].name);
            let site = root_sites
                .get(&top)
                .map(|&id| ConfigSite::Static(id))
                .or_else(|| default_bodies.get(&top).map(ConfigSite::Planned));
            pending.push((top, path, site, None));
        }
        while let Some((declared, path, site, uncertain)) = pending.pop() {
            let owner = bindings.effective(declared, path);
            let site = site
                .filter(|_| owner == declared && !bindings.overrides_parameters(declared, path));
            if path.is_none() && site.is_none() && !seen.insert((owner, uncertain)) {
                continue;
            }
            let root = self.elements[owner].scope;
            for &scope in &self.elements[owner].scopes {
                let mut unknown = uncertain;
                match self.config_generate_activity(scope, owner, site) {
                    Ok(true) => {}
                    Ok(false) => continue,
                    Err(generate) => {
                        unknown.get_or_insert(generate);
                    }
                }
                for &id in self.scopes[scope].symbols.values() {
                    let symbol = &self.symbols[id];
                    let SymbolKind::Instance {
                        target: Some(target),
                        gate: false,
                    } = symbol.kind
                    else {
                        continue;
                    };
                    if symbol.scope != scope {
                        continue;
                    }
                    // Instance paths name instances directly in their element.
                    let child = path
                        .filter(|_| scope == root)
                        .and_then(|rule| rule.children.get(&symbol.name));
                    if target == cell && !child.is_some_and(|rule| rule.selected) {
                        if let Some(generate) = unknown {
                            selected.unknown_generate.get_or_insert(generate);
                        } else {
                            parents.insert(scope);
                        }
                    }
                    let below = match site {
                        Some(ConfigSite::Static(parent)) => self
                            .instance_children
                            .get(&(parent, id))
                            .copied()
                            .map(ConfigSite::Static),
                        Some(ConfigSite::Planned(body)) => body
                            .child_at(symbol.node.text_range())
                            .map(ConfigSite::Planned),
                        None => None,
                    };
                    pending.push((target, child, below, unknown));
                }
            }
        }
        selected.parents = parents.into_iter().collect();
        selected
            .parents
            .sort_unstable_by_key(|&scope| (self.element_of(scope), scope));
        selected
    }

    /// Resolves the name `node` of an override starting in each scope of
    /// `scopes` (IEEE 1800 §33.4.3), `resolve` reading it starting in one. One
    /// scope is read as it is; several, the parents of the instances of a
    /// cell clause's cell, are each read by [`Self::config_name_in_each`].
    fn config_name(
        &mut self,
        scopes: &[ScopeId],
        selected: &Selection<'_>,
        file: FileId,
        node: &SyntaxNode,
        resolve: impl Fn(&mut Self, ScopeId),
    ) {
        let [scope] = scopes else {
            self.config_name_in_each(scopes, selected, file, node, resolve);
            return;
        };
        self.config_read(*scope, selected.tops, &resolve);
    }

    /// `resolve` the name of an override starting in `scope`, in the
    /// instances of its element that the configured design contains: an
    /// upward search (§23.8) does not leave the design for an instance of
    /// the element under another top-level module (§33.4.1.2).
    fn config_read(
        &mut self,
        scope: ScopeId,
        tops: &[ElementId],
        resolve: &impl Fn(&mut Self, ScopeId),
    ) {
        let kept = self.element_of(scope).and_then(|element| {
            let all = self.sites_of.get(scope)?;
            let kept: Vec<InstanceId> = all
                .iter()
                .copied()
                .filter(|&site| self.instance_in_design(site, tops))
                .collect();
            (!kept.is_empty() && kept.len() != all.len()).then_some((element, kept))
        });
        let saved = kept.map(|kept| self.bind_sites.replace(kept));
        resolve(self, scope);
        if let Some(saved) = saved {
            self.bind_sites = saved;
        }
    }

    /// Whether the static instance `site` is below one of the design `tops`.
    fn instance_in_design(&self, mut site: InstanceId, tops: &[ElementId]) -> bool {
        while site != ROOT {
            let instance = &self.instances[site];
            match instance.parent {
                Some(parent) if parent != ROOT => site = parent,
                _ => {
                    return instance
                        .element
                        .is_some_and(|element| tops.contains(&element))
                }
            }
        }
        false
    }

    /// The name `node`, resolved starting in each scope of `scopes` (IEEE
    /// 1800 §33.4.3): a cell clause overrides each instance of `cell`, and a
    /// parameter identifier in the value is resolved starting in the parent
    /// scope of each. The references are those of the first scope that
    /// resolves the name, or of the first that reads it when none does. The
    /// diagnostics retain their cause and location, with the parent scopes
    /// that produced them. Genuine undeclared-name misses are combined by
    /// [`Self::config_unresolved`].
    fn config_name_in_each(
        &mut self,
        scopes: &[ScopeId],
        selected: &Selection<'_>,
        file: FileId,
        node: &SyntaxNode,
        resolve: impl Fn(&mut Self, ScopeId),
    ) {
        let mut read = Vec::new();
        for &scope in scopes {
            let references = self.references.len();
            let diagnostics = self.diagnostics.len();
            self.config_read(scope, selected.tops, &resolve);
            let produced = self.references.split_off(references);
            let found = self.diagnostics.split_off(diagnostics);
            let own = produced
                .iter()
                .position(|reference| reference.node == *node)
                .map(|index| produced[index].target.is_some());
            read.push((scope, own, produced, found));
        }
        let first =
            |resolved: Option<bool>| read.iter().position(|(_, own, _, _)| *own == resolved);
        let references = first(Some(true))
            .or_else(|| first(Some(false)))
            .or_else(|| first(None));
        let parsed = path::parse(node);
        let mut unresolved_in = Vec::new();
        let mut reported: Vec<(super::Diagnostic, Vec<ScopeId>)> = Vec::new();
        for (index, (scope, own, produced, found)) in read.into_iter().enumerate() {
            if references == Some(index) {
                self.references.extend(produced);
            }
            for diagnostic in found {
                // Only combine an undeclared-name diagnostic of the path
                // itself. A failed lookup can also report an ambiguity,
                // a later declaration, an invalid path, or a name in a select.
                let missing = own == Some(false)
                    && diagnostic.file == file
                    && parsed.segments.iter().any(|segment| {
                        let prefix = format!("`{}` is not declared", segment.text);
                        (diagnostic.range == node.text_range()
                            || diagnostic.range == segment.node.text_range())
                            && diagnostic
                                .message
                                .strip_prefix(&prefix)
                                .is_some_and(|rest| rest.starts_with(':') || rest.starts_with(' '))
                    });
                if missing {
                    if !unresolved_in.contains(&scope) {
                        unresolved_in.push(scope);
                    }
                } else if let Some((_, parents)) = reported
                    .iter_mut()
                    .find(|(previous, _)| *previous == diagnostic)
                {
                    if !parents.contains(&scope) {
                        parents.push(scope);
                    }
                } else {
                    reported.push((diagnostic, vec![scope]));
                }
            }
        }
        for (mut diagnostic, parents) in reported {
            let names = parents
                .iter()
                .map(|&scope| self.config_parent_name(scope))
                .collect::<Vec<_>>();
            diagnostic
                .message
                .push_str(&format!(" (when read in {})", names.join(", ")));
            self.diagnostics.push(diagnostic);
        }
        if !unresolved_in.is_empty() {
            let message = self.config_unresolved(node, selected.cell, scopes, &unresolved_in);
            self.error(file, node.text_range(), message);
        }
    }

    /// The declaring scope of a selected instance, including the enclosing
    /// scope when it is in a generate block rather than the design element.
    fn config_parent_name(&self, scope: ScopeId) -> String {
        let mut name = self.describe_scope(scope);
        if self.scopes[scope].element.is_none() {
            if let Some(parent) = self.scopes[scope].parent {
                name.push_str(&format!(" of {}", self.config_parent_name(parent)));
            }
        }
        name
    }

    /// The diagnostic of a genuine miss of a name of an override (§33.4.3).
    fn config_unresolved(
        &self,
        node: &SyntaxNode,
        cell: Option<ElementId>,
        scopes: &[ScopeId],
        unresolved_in: &[ScopeId],
    ) -> String {
        let elements = |scopes: &[ScopeId]| -> Vec<String> {
            scopes
                .iter()
                .map(|&scope| self.config_parent_name(scope))
                .collect()
        };
        let list = |parts: &[String], and: &str| match parts {
            [] => String::new(),
            [only] => only.clone(),
            _ => format!(
                "{} {and} {}",
                parts[..parts.len() - 1].join(", "),
                parts[parts.len() - 1]
            ),
        };
        let cell = cell.map_or_else(
            || "the cell".to_owned(),
            |cell| format!("`{}`", self.elements[cell].name),
        );
        format!(
            "`{}` is not declared in {}: a cell clause overrides each instance of {cell}, in {}, and the value of its override is resolved starting in the parent scope of each instance (§33.4.3)",
            path::parse(node).text(),
            list(&elements(unresolved_in), "or"),
            list(&elements(scopes), "and")
        )
    }

    /// A local parameter of a configuration is assigned a literal value
    /// (IEEE 1800 §33.4.3).
    fn config_localparam(&mut self, file: FileId, param: &ast::ParamDecl) {
        if param.is_type() {
            return;
        }
        for assign in param.assignments() {
            let Some(value) = assign.value().filter(|value| !is_literal(value)) else {
                continue;
            };
            self.error(
                file,
                value.text_range(),
                format!(
                    "the value of local parameter `{}` of a configuration is not a literal: a local parameter of a configuration is assigned a literal value (§33.4.3)",
                    assign.name().unwrap_or_default()
                ),
            );
        }
    }

    /// Resolve each component of an instance path in the definition its
    /// ancestor rules bind (§33.4.1.3, §33.4.2). The last component selects
    /// the declared cell; its own binding is what the clause will specify.
    fn config_instances<'a>(
        &mut self,
        top: ElementId,
        names: &[CellName],
        bindings: &ConfigBindings,
        file: FileId,
        scope: ScopeId,
        text: &str,
    ) -> Option<Selection<'a>> {
        let mut selected = Selection {
            cell: Some(top),
            ..Selection::default()
        };
        let mut path = bindings.instances.children.get(&names[0].text);
        for (index, name) in names.iter().enumerate().skip(1) {
            let element = bindings.effective(selected.cell?, path);
            if self.elements[element].kind == ElementKind::Config {
                self.error(
                    file,
                    name.range,
                    format!(
                        "`{text}` names an instance within the hierarchy configuration `{}` specifies for `{}`: an instance clause shall not specify a hierarchical path to an instance that occurs within a hierarchy specified by another config (§33.4.2)",
                        self.elements[element].name, CellName::path(&names[..index])
                    ),
                );
                return None;
            }
            if name.node.is_none() {
                self.error(
                    file,
                    name.range,
                    format!(
                        "`*` names no instance: the instance name of an instance clause is a path of instance identifiers ({text}) (A.1.5)"
                    ),
                );
                return None;
            }
            let owner = &self.elements[element];
            let Some(&symbol) = self.scopes[owner.scope].symbols.get(&name.text) else {
                let (kind, owner) = (owner.kind.as_str(), owner.name.clone());
                self.error(
                    file,
                    name.range,
                    format!(
                        "`{}` is not declared in {kind} `{owner}` ({text}): the instance name of an instance clause is a path of instances (§33.4.1.3)",
                        name.text
                    ),
                );
                return None;
            };
            selected.parents = vec![owner.scope];
            let kind = self.symbols[symbol].kind.clone();
            selected.cell = match kind {
                SymbolKind::Instance {
                    target: Some(child),
                    gate: false,
                } => Some(child),
                SymbolKind::Instance { gate: true, .. } if index == names.len() - 1 => None,
                SymbolKind::Instance { gate: true, .. } => {
                    self.error(
                        file,
                        name.range,
                        format!(
                            "`{}` is a gate instance, which has no instance in it ({text}) (§33.4.1.3)",
                            name.text
                        ),
                    );
                    return None;
                }
                SymbolKind::Instance { target: None, .. } => return None,
                _ => {
                    let what = match (&kind, self.symbols[symbol].members) {
                        (SymbolKind::Scope | SymbolKind::ConditionalScope(_), Some(members))
                            if self.scopes[members].kind == ScopeKind::GenerateBlock =>
                        {
                            "a generate block"
                        }
                        _ => kind.as_str(),
                    };
                    self.error(
                        file,
                        name.range,
                        format!(
                            "`{}` is {what}, not an instance ({text}) (§33.4.1.3)",
                            name.text
                        ),
                    );
                    return None;
                }
            };
            self.config_reference(name, symbol, file, scope);
            path = path.and_then(|rule| rule.children.get(&name.text));
        }
        Some(selected)
    }

    /// A name of a configuration that resolved to `symbol`.
    fn config_reference(
        &mut self,
        name: &CellName,
        symbol: SymbolId,
        file: FileId,
        scope: ScopeId,
    ) {
        let Some(node) = &name.node else {
            return;
        };
        self.references.push(Reference {
            node: node.clone(),
            scope,
            file,
            target: Some(Target::Symbol(symbol)),
            instance: None,
            sites: Vec::new(),
        });
    }

    /// The symbol of the design element `element` at the compilation unit.
    fn element_symbol(&self, element: ElementId) -> Option<SymbolId> {
        self.definitions
            .values()
            .chain(self.packages.values())
            .chain(self.scopes[self.unit].symbols.values())
            .copied()
            .find(|&symbol| self.symbols[symbol].kind == SymbolKind::Element(element))
    }

    fn element_of_symbol(&self, symbol: SymbolId) -> ElementId {
        let SymbolKind::Element(element) = self.symbols[symbol].kind else {
            unreachable!("a cell of a configuration is a design element")
        };
        element
    }

    /// The design element named `name` that a configuration may name as a
    /// cell: a module, an interface, a program or a primitive of the
    /// definitions name space, or one declared in the compilation unit or
    /// in the package name space (§3.13, §33.2.1).
    fn cell_named(&self, name: &str) -> Option<SymbolId> {
        if let Some(&symbol) = self.definitions.get(name) {
            return Some(symbol);
        }
        self.scopes[self.unit]
            .symbols
            .get(name)
            .copied()
            .filter(|&symbol| matches!(self.symbols[symbol].kind, SymbolKind::Element(_)))
            .or_else(|| self.packages.get(name).copied())
    }

    /// The symbol of the configuration named `name`.
    fn config_named(&self, name: &str) -> Option<SymbolId> {
        let &symbol = self.scopes[self.unit].symbols.get(name)?;
        matches!(self.symbols[symbol].kind, SymbolKind::Element(element) if self.elements[element].kind == ElementKind::Config)
            .then_some(symbol)
    }

    /// Whether `scope` is the body of a checker or a scope nested in one.
    fn written_in_a_checker(&self, scope: ScopeId) -> bool {
        self.element_of(scope)
            .is_some_and(|element| self.elements[element].kind == ElementKind::Checker)
    }

    /// An element that contains itself, through the instantiations of the
    /// elements it instantiates, is reported where the cycle closes.
    fn check_recursion(&mut self) {
        let mut unconditional = vec![Vec::new(); self.elements.len()];
        let mut guarded = vec![Vec::new(); self.elements.len()];
        let mut parents = vec![Vec::new(); self.elements.len()];
        for (id, symbol) in self.symbols.iter().enumerate() {
            let SymbolKind::Instance {
                target: Some(child),
                gate: false,
            } = symbol.kind
            else {
                continue;
            };
            let Some(parent) = self.element_of(symbol.scope) else {
                continue;
            };
            parents[child].push(parent);
            let conditional =
                std::iter::successors(Some(symbol.scope), |&scope| self.scopes[scope].parent)
                    .take_while(|&scope| self.scopes[scope].element.is_none())
                    .any(|scope| self.guarded_scopes.contains(&scope));
            if conditional {
                guarded[parent].push((id, child));
            } else {
                unconditional[parent].push((id, child));
            }
        }

        let mut done = BTreeSet::new();
        let mut active = BTreeSet::new();
        for (element, branches) in guarded.iter().enumerate() {
            self.visit(element, &unconditional, &mut active, &mut done);
            if branches.is_empty() {
                continue;
            }
            // A guarded edge can participate in recursion only if its target
            // has a path back to this element (possibly through other guards).
            let mut ancestors = BTreeSet::new();
            let mut pending = vec![element];
            while let Some(id) = pending.pop() {
                if ancestors.insert(id) {
                    pending.extend(&parents[id]);
                }
            }
            for &(symbol, target) in branches {
                if ancestors.contains(&target) {
                    let decl = &self.symbols[symbol];
                    self.error(decl.file, decl.node.text_range(), format!(
                        "determining whether `{}` recursively instantiates `{}` requires generate elaboration",
                        decl.name, self.elements[target].name));
                }
            }
        }
    }

    fn visit(
        &mut self,
        element: ElementId,
        edges: &[Vec<(SymbolId, ElementId)>],
        active: &mut BTreeSet<ElementId>,
        done: &mut BTreeSet<ElementId>,
    ) {
        if done.contains(&element) {
            return;
        }
        active.insert(element);
        for &(symbol, child) in &edges[element] {
            if active.contains(&child) {
                let decl = &self.symbols[symbol];
                self.error(decl.file, decl.node.text_range(), format!(
                    "`{}` instantiates `{}`, which is being instantiated above it: an element cannot contain itself",
                    decl.name, self.elements[child].name));
            } else {
                self.visit(child, edges, active, done);
            }
        }
        active.remove(&element);
        done.insert(element);
    }

    /// Report each set of classes that extend one another around a cycle
    /// once (§8.13, §8.26): a shortest cycle through the class of the set
    /// that is declared first, at the name in its clause, then each other
    /// class of the set. The simple cycles a set closes grow factorially
    /// with its classes, so a report follows a set, never a cycle. An
    /// acyclic hierarchy, a diamond with many paths to a base included,
    /// closes none.
    fn check_base_cycles(&mut self, bases: &[BaseList]) {
        let mut classes: Vec<_> = (0..bases.len())
            .filter(|&id| !bases[id].is_empty())
            .collect();
        classes.sort_by_key(|&id| {
            let class = &self.elements[id];
            (class.file, class.node.text_range().start)
        });
        for set in extending_sets(&classes, bases) {
            let cycle = shortest_cycle(&set, bases);
            let site = bases[cycle[0]][cycle.get(1).unwrap_or(&cycle[0])];
            let named = BTreeSet::from_iter(cycle.iter().copied());
            let others = set
                .iter()
                .copied()
                .filter(|class| !named.contains(class))
                .collect::<Vec<_>>();
            self.report_base_cycle(&cycle, &others, site);
        }
    }

    fn report_base_cycle(&mut self, cycle: &[ElementId], others: &[ElementId], site: TextRange) {
        let first = &self.elements[cycle[0]];
        let mut counts = BTreeMap::new();
        for &id in cycle.iter().chain(others) {
            *counts.entry(&self.elements[id].name).or_insert(0) += 1;
        }
        let name = |id: ElementId| {
            let class = &self.elements[id];
            if counts[&class.name] == 1 {
                return format!("`{}`", class.name);
            }
            let mut scopes: Vec<_> =
                std::iter::successors(Some(class.scope), |&s| self.scopes[s].parent)
                    .filter_map(|s| self.scopes[s].name.as_deref())
                    .collect();
            scopes.reverse();
            format!("`{}`", scopes.join("::"))
        };
        let mut message = if cycle.len() == 1 {
            format!(
                "{} extends itself: a class cannot be its own base class",
                name(cycle[0])
            )
        } else {
            let chain = cycle[1..]
                .iter()
                .chain(&cycle[..1])
                .map(|&id| name(id))
                .collect::<Vec<_>>()
                .join(", which extends ");
            format!(
                "{} extends {chain}: a class cannot extend a class derived from it",
                name(cycle[0])
            )
        };
        let others = others.iter().map(|&id| name(id)).collect::<Vec<_>>();
        match others.as_slice() {
            [] => {}
            [only] => {
                message.push_str(&format!("; {only} is in the same cycle"));
            }
            [head @ .., last] => {
                message.push_str(&format!(
                    "; {} and {last} are in the same cycle",
                    head.join(", ")
                ));
            }
        }
        self.error(first.file, site, message);
    }

    /// The class and each class its `extends` clause names as its base, the
    /// class first. A class reached again around a cycle, and an interface
    /// class, which a class may not extend (§8.26.2), end the chain.
    fn class_chain(&self, element: ElementId) -> Vec<ElementId> {
        let mut chain = vec![element];
        let mut seen = BTreeSet::from([element]);
        let mut class = element;
        while let Some(base) = self.elements[class].base {
            if self.elements[base].interface_class || !seen.insert(base) {
                break;
            }
            chain.push(base);
            class = base;
        }
        chain
    }

    /// Whether the class is declared `virtual`, an abstract class (§8.21).
    fn is_virtual_class(&self, class: ElementId) -> bool {
        ClassDecl::cast(self.elements[class].node.clone()).is_some_and(|class| class.is_virtual())
    }

    /// Whether the method `symbol` is declared `virtual`, and whether it is
    /// declared `pure`, a prototype without an implementation (§8.21).
    fn method_qualifiers(&self, symbol: SymbolId) -> Option<(bool, bool)> {
        self.member_qualifiers
            .get(&symbol)
            .map(|qualifiers| (qualifiers.is_virtual, qualifiers.is_pure))
    }

    /// The names of the pure virtual methods the interface class declares
    /// and inherits from the interface classes it extends (§8.26, §8.26.3).
    fn interface_prototypes(&self, interface: ElementId) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut pending = vec![interface];
        while let Some(class) = pending.pop() {
            if !seen.insert(class) {
                continue;
            }
            for &symbol in self.scopes[self.elements[class].scope].symbols.values() {
                if matches!(
                    self.symbols[symbol].kind,
                    SymbolKind::Function | SymbolKind::Task
                ) && self.method_qualifiers(symbol) == Some((true, true))
                {
                    names.insert(self.symbols[symbol].name.clone());
                }
            }
            pending.extend(self.elements[class].bases());
        }
        names
    }

    /// The methods named `name` that the class `chain` names first and its
    /// base classes declare, the class's own first, each with whether it is
    /// declared `virtual` and whether it is `pure`.
    fn methods_named(&self, chain: &[ElementId], name: &str) -> Vec<(bool, bool)> {
        chain
            .iter()
            .filter_map(|&class| {
                let symbol = self.scopes[self.elements[class].scope]
                    .symbols
                    .get(name)
                    .copied()?;
                matches!(
                    self.symbols[symbol].kind,
                    SymbolKind::Function | SymbolKind::Task
                )
                .then(|| self.method_qualifiers(symbol))
                .flatten()
            })
            .collect()
    }

    /// Where the name of the class is written in its declaration.
    fn class_name_site(&self, class: ElementId) -> TextRange {
        ClassDecl::cast(self.elements[class].node.clone())
            .and_then(|class| class.child(NAME))
            .map_or_else(
                || self.elements[class].node.text_range(),
                |name| name.text_range(),
            )
    }

    /// Pure virtual prototypes still awaiting an implementation in a concrete
    /// class (§8.21). Its nearest concrete ancestor has already been checked.
    /// Replay the intervening declarations from base to derived so an abstract
    /// class can either implement a method or declare it pure again.
    fn unimplemented_pure_methods(&self, chain: &[ElementId]) -> Vec<(ElementId, SymbolId)> {
        let depth = 1 + chain[1..]
            .iter()
            .take_while(|&&base| self.is_virtual_class(base))
            .count();
        let mut pending = BTreeMap::new();
        for &class in chain[..depth].iter().rev() {
            let scope = self.elements[class].scope;
            for (name, &id) in &self.scopes[scope].symbols {
                let method = &self.symbols[id];
                if method.scope != scope || !self.is_subprogram(id) {
                    continue;
                }
                let Some(qualifiers) = self.member_qualifiers.get(&id) else {
                    continue;
                };
                let key = (name, method.node.kind());
                if qualifiers.is_pure && qualifiers.is_virtual {
                    pending.insert(key, (class, id));
                } else if !qualifiers.is_static && !qualifiers.is_pure {
                    // An override inherits virtual dispatch (§8.20). An extern
                    // declaration's body is checked by check_extern_prototypes.
                    pending.remove(&key);
                }
            }
        }
        pending.into_values().collect()
    }

    /// What the class `chain` names first lacks for the method `name` of an
    /// interface class it implements (§8.26, §8.26.7): nothing when a class
    /// that is not virtual has a virtual method implementation of it, or a
    /// virtual class a pure virtual method prototype or a virtual method
    /// implementation of it.
    fn lacks_method(&self, chain: &[ElementId], name: &str, virtual_class: bool) -> Option<Lack> {
        let methods = self.methods_named(chain, name);
        let virtual_method = methods.iter().any(|&(is_virtual, _)| is_virtual);
        if virtual_class {
            return (!virtual_method && !methods.first().is_some_and(|&(_, pure)| pure))
                .then_some(Lack::Neither);
        }
        match methods.first() {
            None => Some(Lack::Missing),
            Some(&(_, true)) => Some(Lack::Pure),
            Some(_) => (!virtual_method).then_some(Lack::NotVirtual),
        }
    }

    /// The diagnostic of the class `class` that lacks `lack` for the method
    /// `name` of the interface class `interface` it implements (§8.26,
    /// §8.26.7). The class implements the interface class through the base
    /// class `through` when its own clause does not name the interface
    /// class.
    fn lack_message(
        &self,
        class: ElementId,
        name: &str,
        through: Option<ElementId>,
        interface: ElementId,
        lack: Lack,
    ) -> String {
        let class = &self.elements[class].name;
        let interface = &self.elements[interface].name;
        let implements = match through {
            Some(through) => format!(
                "`{class}` implements `{interface}` through the base class `{}`",
                self.elements[through].name
            ),
            None => format!("`{class}` implements `{interface}`"),
        };
        let (what, rule, clauses) = match lack {
            Lack::Missing => (
                format!("and has no method `{name}`"),
                "each pure virtual method of an interface class shall have a virtual method implementation in a class that implements it",
                "§8.26",
            ),
            Lack::NotVirtual => (
                format!("and `{name}` is not a virtual method in it"),
                "each pure virtual method of an interface class shall have a virtual method implementation in a class that implements it, and the keyword `virtual` shall be used unless the virtual method is inherited",
                "§8.26",
            ),
            Lack::Pure => (
                format!(
                    "and is not virtual, and `{name}` is a pure virtual method prototype in it"
                ),
                "each pure virtual method of an interface class shall have a virtual method implementation in order to be implemented by a non-abstract class",
                "§8.26",
            ),
            Lack::Neither => (
                format!(
                    "and has neither a virtual method implementation of `{name}` nor a pure virtual method prototype of it"
                ),
                "a virtual class shall define or inherit a pure virtual method prototype or a virtual method implementation for each pure virtual method of each interface class it implements",
                "§8.26, §8.26.7",
            ),
        };
        format!("{implements} {what}; {rule} ({clauses})")
    }

    /// Report each class that implements an interface class without what
    /// each pure virtual method of the interface class requires of it
    /// (IEEE 1800 §8.26, §8.26.2, §8.26.7). Each pure virtual method shall
    /// have a virtual method implementation in a class that is not virtual:
    /// one the class declares, or one it inherits from a base class. An
    /// inherited method that is not virtual provides none, and a method
    /// stays virtual in the classes that override it (§8.20). A virtual
    /// class shall define or inherit a pure virtual method prototype or a
    /// virtual method implementation of each. A subclass implicitly
    /// implements the interface classes its base classes implement. The
    /// report is at the name in the `implements` clause of the class; a
    /// class that implements the interface class through a base class is
    /// reported at its own name, unless a base class is reported for the
    /// same method. Whether an implementation has the prototype's
    /// arguments and return value has their types (§8.20) is the typing's;
    /// `check_overrides` compares the rest. A concrete class
    /// must also implement pure virtual methods independently of any interface
    /// it implements (§8.21).
    fn check_implementations(&mut self) {
        for element in 0..self.elements.len() {
            if self.elements[element].kind != ElementKind::Class
                || self.elements[element].interface_class
            {
                continue;
            }
            let chain = self.class_chain(element);
            // Each interface class the chain implements, with the index of
            // the base class whose clause names it (§8.26).
            let mut implemented: Vec<(ElementId, usize)> = Vec::new();
            for (index, &class) in chain.iter().enumerate().rev() {
                for &(interface, _, _) in &self.elements[class].implemented {
                    if !implemented.iter().any(|&(other, _)| other == interface) {
                        implemented.push((interface, index));
                    }
                }
            }
            let file = self.elements[element].file;
            let virtual_class = self.is_virtual_class(element);
            let mut pure_interface_methods = BTreeSet::new();
            for (interface, owner) in implemented {
                let own = self.elements[element]
                    .implemented
                    .iter()
                    .find(|&&(other, _, _)| other == interface)
                    .map(|&(_, _, site)| site);
                for name in self.interface_prototypes(interface) {
                    let Some(lack) = self.lacks_method(&chain, &name, virtual_class) else {
                        continue;
                    };
                    // A base class that implements the interface class and
                    // lacks the method is reported for it; the class is
                    // reported too when its own clause names the interface.
                    let cascaded = (1..=owner).rev().any(|index| {
                        self.lacks_method(
                            &chain[index..],
                            &name,
                            self.is_virtual_class(chain[index]),
                        )
                        .is_some()
                    });
                    if cascaded && own.is_none() {
                        continue;
                    }
                    let (site, through) = match own {
                        Some(site) => (site, None),
                        None => (self.class_name_site(element), Some(chain[owner])),
                    };
                    self.error(
                        file,
                        site,
                        self.lack_message(element, &name, through, interface, lack),
                    );
                    if matches!(lack, Lack::Pure) {
                        pure_interface_methods.insert(name);
                    }
                }
            }
            if virtual_class {
                continue;
            }
            for (owner, id) in self.unimplemented_pure_methods(&chain) {
                let method = &self.symbols[id];
                let name = &method.name;
                // The interface diagnostic already identifies this prototype.
                if pure_interface_methods.contains(name) {
                    continue;
                }
                let class = &self.elements[element].name;
                let (site, message) = if owner == element {
                    let site = build::named_range(&method.node);
                    (site, format!("concrete class `{class}` declares pure virtual method `{name}` (§8.21)"))
                } else {
                    let base = &self.elements[owner].name;
                    let site = self.class_name_site(element);
                    (site, format!("concrete class `{class}` does not implement pure virtual method `{base}::{name}` (§8.21)"))
                };
                self.error(file, site, message);
            }
        }
    }

    /// The method `name` the class `class` declares itself.
    fn declared_method(&self, class: ElementId, name: &str) -> Option<SymbolId> {
        let scope = self.elements[class].scope;
        let symbol = *self.scopes[scope].symbols.get(name)?;
        (self.symbols[symbol].scope == scope && self.is_subprogram(symbol)).then_some(symbol)
    }

    /// The virtual method that `name`, declared in a class derived from
    /// those of `bases`, overrides: the nearest declaration of the name,
    /// when it or a method it overrides is `virtual` (§8.20). A `local`
    /// method is not visible to the derived class and is not read.
    fn overridden_method(&self, bases: &[ElementId], name: &str) -> Option<(ElementId, SymbolId)> {
        let index = bases.iter().position(|&class| {
            self.scopes[self.elements[class].scope]
                .symbols
                .contains_key(name)
        })?;
        let symbol = self.declared_method(bases[index], name)?;
        let qualifiers = self.member_qualifiers.get(&symbol)?;
        let hidden = qualifiers.visibility == Some("local");
        let virtual_method = self
            .methods_named(&bases[index..], name)
            .iter()
            .any(|&(is_virtual, _)| is_virtual);
        (!hidden && !qualifiers.is_static && virtual_method).then_some((bases[index], symbol))
    }

    /// The prototypes of `name` that the interface class declares, or else
    /// inherits from the interface classes it extends (§8.26.3).
    fn prototypes_named(&self, interface: ElementId, name: &str) -> Vec<(ElementId, SymbolId)> {
        let mut found = Vec::new();
        let mut seen = BTreeSet::new();
        let mut pending = vec![interface];
        while let Some(class) = pending.pop() {
            if !seen.insert(class) {
                continue;
            }
            match self.declared_method(class, name) {
                Some(symbol) => found.push((class, symbol)),
                None => pending.extend(self.elements[class].bases()),
            }
        }
        found
    }

    /// Report a method that overrides a virtual method, or implements a
    /// pure virtual method of an interface class, without matching it
    /// (IEEE 1800 §8.20, §8.26): one is a function and the other a task, or
    /// they differ in the number, names or directions of their arguments or
    /// in which arguments have a default. The defaults themselves may
    /// differ. Resolved argument and return types shall match
    /// ([`method_types`]).
    fn check_overrides(&mut self) {
        for element in 0..self.elements.len() {
            if self.elements[element].kind != ElementKind::Class {
                continue;
            }
            if self.elements[element].interface_class {
                self.check_interface_overrides(element);
                continue;
            }
            let chain = self.class_chain(element);
            let scope = self.elements[element].scope;
            let methods: Vec<SymbolId> = self.scopes[scope].symbols.values().copied().collect();
            let mut reported = BTreeSet::new();
            for method in methods {
                let name = self.symbols[method].name.clone();
                if name == "new" || self.declared_method(element, &name) != Some(method) {
                    continue;
                }
                if self
                    .member_qualifiers
                    .get(&method)
                    .is_none_or(|qualifiers| qualifiers.is_static)
                {
                    continue;
                }
                let Some((base, overridden)) = self.overridden_method(&chain[1..], &name) else {
                    continue;
                };
                // A concrete class that declares a function for a pure
                // virtual task, or the other way, does not implement it,
                // which is reported under §8.21.
                let unimplemented = self.symbols[method].node.kind()
                    != self.symbols[overridden].node.kind()
                    && !self.is_virtual_class(element)
                    && self.method_qualifiers(overridden) == Some((true, true));
                if unimplemented {
                    continue;
                }
                if let Some(difference) = self.override_difference(method, overridden) {
                    let base = &self.elements[base].name;
                    let message = format!(
                        "`{}::{name}` {difference}; a virtual method override shall match the method it overrides, `{base}::{name}` (§8.20)",
                        self.elements[element].name
                    );
                    let site = build::named_range(&self.symbols[method].node);
                    self.error(self.symbols[method].file, site, message);
                    reported.insert(name);
                }
            }
            self.check_implementation_signatures(element, &chain, reported);
        }
    }

    /// The methods of an interface class that override the prototypes of the
    /// interface classes it extends (§8.26.3).
    fn check_interface_overrides(&mut self, element: ElementId) {
        let scope = self.elements[element].scope;
        let methods: Vec<SymbolId> = self.scopes[scope].symbols.values().copied().collect();
        let bases: Vec<ElementId> = self.elements[element].bases().collect();
        for method in methods {
            let name = self.symbols[method].name.clone();
            if self.declared_method(element, &name) != Some(method) {
                continue;
            }
            for &interface in &bases {
                let difference = self
                    .prototypes_named(interface, &name)
                    .into_iter()
                    .find_map(|(base, prototype)| {
                        Some((base, self.override_difference(method, prototype)?))
                    });
                if let Some((base, difference)) = difference {
                    let base = &self.elements[base].name;
                    let message = format!(
                        "`{}::{name}` {difference}; a virtual method override shall match the method it overrides, `{base}::{name}` (§8.20, §8.26)",
                        self.elements[element].name
                    );
                    let site = build::named_range(&self.symbols[method].node);
                    self.error(self.symbols[method].file, site, message);
                    break;
                }
            }
        }
    }

    /// Compare the implementation the class `element` has of each prototype
    /// of the interface classes it implements (§8.26). A method `reported`
    /// as not matching a base class method is not reported again, and an
    /// implementation a base class already answers for is compared there.
    fn check_implementation_signatures(
        &mut self,
        element: ElementId,
        chain: &[ElementId],
        mut reported: BTreeSet<String>,
    ) {
        let mut implemented: Vec<(ElementId, TextRange, usize)> = Vec::new();
        for (index, &class) in chain.iter().enumerate() {
            for &(interface, _, site) in &self.elements[class].implemented {
                if !implemented.iter().any(|&(other, _, _)| other == interface) {
                    implemented.push((interface, site, index));
                }
            }
        }
        for &(interface, clause, _) in &implemented {
            for name in self.interface_prototypes(interface) {
                let Some((owner, method)) = chain
                    .iter()
                    .enumerate()
                    .find_map(|(index, &class)| Some((index, self.declared_method(class, &name)?)))
                else {
                    continue;
                };
                // A base class that implements the interface class and
                // reaches the same method has compared it.
                let compared = chain[1..].iter().take(owner).any(|&class| {
                    self.elements[class]
                        .implemented
                        .iter()
                        .any(|&(other, _, _)| other == interface)
                });
                // One that is not virtual implements nothing, which
                // `check_implementations` reports.
                let virtual_method = self
                    .methods_named(&chain[owner..], &name)
                    .iter()
                    .any(|&(is_virtual, _)| is_virtual);
                if compared || !virtual_method || reported.contains(&name) {
                    continue;
                }
                let difference = self
                    .prototypes_named(interface, &name)
                    .into_iter()
                    .find_map(|(base, prototype)| {
                        Some((base, self.override_difference(method, prototype)?))
                    });
                let Some((base, difference)) = difference else {
                    continue;
                };
                let base = &self.elements[base].name;
                let declaring = &self.elements[chain[owner]].name;
                let message = format!(
                    "`{declaring}::{name}` {difference}; the implementation of a pure virtual method of an interface class shall match its prototype, `{base}::{name}` (§8.20, §8.26)"
                );
                // An inherited method is reported at the clause or, when a
                // base class writes that, at the name of this class.
                let (file, site) = if owner == 0 {
                    let symbol = &self.symbols[method];
                    (symbol.file, build::named_range(&symbol.node))
                } else if self.elements[element]
                    .implemented
                    .iter()
                    .any(|&(other, _, _)| other == interface)
                {
                    (self.elements[element].file, clause)
                } else {
                    (self.elements[element].file, self.class_name_site(element))
                };
                self.error(file, site, message);
                reported.insert(name);
            }
        }
    }

    /// How the method `method` differs from `overridden` in what §8.20
    /// requires to match and name resolution can read.
    fn override_difference(&self, method: SymbolId, overridden: SymbolId) -> Option<String> {
        let (method, overridden) = (&self.symbols[method], &self.symbols[overridden]);
        let task = |symbol: &Symbol| matches!(symbol.kind, SymbolKind::Task);
        if task(method) != task(overridden) {
            let written = |symbol: &Symbol| if task(symbol) { "a task" } else { "a function" };
            return Some(format!(
                "is {} where the method it overrides is {}",
                written(method),
                written(overridden)
            ));
        }
        // Each header is read in the class that declares its method.
        let constants = specialization::ConstantBindings::default();
        let [given, declared] = [method, overridden].map(|symbol| {
            let (file, class) = (symbol.file, symbol.scope);
            method_types::Subroutine::new(self, &constants, file, &symbol.node, class, class)
        });
        if let (Some(given), Some(declared)) = (
            method_types::return_type(&given),
            method_types::return_type(&declared),
        ) {
            if !given.matches(&declared) {
                return Some(format!(
                    "returns {} where the method it overrides returns {}",
                    given.shown(),
                    declared.shown()
                ));
            }
        }
        // A prototype may leave an argument unnamed (A.2.7), and the list
        // read here holds the named ones alone.
        let unnamed = |node: &SyntaxNode| {
            node.children()
                .filter(|n| matches!(n.kind(), ARG_LIST | BLOCK_ITEM))
                .flat_map(|list| list.child_nodes(TF_PORT).collect::<Vec<_>>())
                .any(|port| ast::TfPort::from_syntax(port).name().is_none())
        };
        if unnamed(&method.node) || unnamed(&overridden.node) {
            return None;
        }
        let given = typed_arguments(&given);
        let declared = typed_arguments(&declared);
        if given.len() != declared.len() {
            return Some(format!(
                "has {} arguments where the method it overrides has {}",
                given.len(),
                declared.len()
            ));
        }
        given.iter().zip(&declared).find_map(|(given, declared)| {
            let name = &given.name;
            if *name != declared.name {
                Some(format!(
                    "names an argument `{name}` where the method it overrides names it `{}`",
                    declared.name
                ))
            } else if given.direction != declared.direction {
                Some(format!(
                    "has argument `{name}` with direction `{}` where the method it overrides has `{}`",
                    given.direction, declared.direction
                ))
            } else if let Some((given, declared)) = given
                .data_type
                .as_ref()
                .zip(declared.data_type.as_ref())
                .filter(|(given, declared)| !given.matches(declared))
            {
                Some(format!(
                    "has argument `{name}` of type {} where the method it overrides has {}",
                    given.shown(),
                    declared.shown()
                ))
            } else if given.default.is_some() != declared.default.is_some() {
                let (has, lacks) = if given.default.is_some() {
                    ("a default", "none")
                } else {
                    ("no default", "one")
                };
                Some(format!(
                    "gives argument `{name}` {has} where the method it overrides gives {lacks}"
                ))
            } else {
                None
            }
        })
    }

    /// Reads one class type of the `extends` or the `implements` clause of
    /// `element` (IEEE 1800 §8.26.2): what `extends` names is bound as the
    /// base of the class, or as an interface class it further extends, and
    /// what `implements` names is required to be an interface class.
    fn resolve_base(
        &mut self,
        element: ElementId,
        class_type: &ast::ClassType,
        first: bool,
        clause: Clause,
    ) -> Option<(ElementId, TextRange)> {
        let path = class_type.path()?;
        let file = self.elements[element].file;
        let parsed = path::parse(path.syntax());
        let last = parsed.segments.last()?;
        let interface = self.elements[element].interface_class;
        let name = self.elements[element].name.clone();
        let range = last.node.text_range();
        // An interface class may extend interface classes and may not
        // implement any; a class or a virtual class extends at most one
        // class (§8.26.2).
        if clause == Clause::Implements && interface {
            self.error(
                file,
                path.syntax().text_range(),
                format!(
                    "interface class `{name}` implements `{}`; an interface class may extend interface classes but may not implement one (§8.26.2)",
                    last.text
                ),
            );
            return None;
        }
        if !first && clause == Clause::Extends && !interface {
            self.error(
                file,
                range,
                format!(
                    "`{}` is a second base class of `{name}`; a class or a virtual class extends at most one other class (§8.26.2)",
                    last.text
                ),
            );
        }
        // The header parameters are already visible in `extends` (§8.25).
        // Other names are looked up outside the class, before its body.
        let parameter = self
            .class_parameters(element)
            .into_iter()
            .find(|&id| self.symbols[id].name == parsed.segments[0].text);
        let scope = match parameter.map(|id| &self.symbols[id].kind) {
            // A type parameter can denote a different base in each
            // specialization. The generic declaration has no fixed edge here.
            Some(SymbolKind::TypeParam { .. }) if parsed.segments.len() == 1 => {
                if interface || clause == Clause::Implements {
                    self.error(
                        file,
                        path.syntax().text_range(),
                        format!(
                            "`{}` is a type parameter; a class shall not implement a type parameter, nor shall an interface class extend one, even if it resolves to an interface class (§8.26.4)",
                            parsed.text()
                        ),
                    );
                } else if let Some(parameter) = parameter {
                    let held = DependentBase {
                        element,
                        parameter,
                        file,
                        range,
                    };
                    if !self.dependent_bases.contains(&held) {
                        self.dependent_bases.push(held);
                    }
                }
                return None;
            }
            Some(_) => self.elements[element].scope,
            None => self.scopes[self.elements[element].scope]
                .parent
                .unwrap_or(self.unit),
        };
        let assignment = class_type.parameters().or_else(|| last.assignment.clone());
        let (named, scope_arguments) = if parsed.segments.len() > 1 {
            // A qualified base such as `p::A` resolves like any other path.
            // The reference walk of the class reports a path that does not
            // resolve; only the base binding is wanted here.
            let reported = self.diagnostics.len();
            let typed = self.typed.len();
            let references = self.references.len();
            let Resolved {
                target,
                scope_arguments,
                ..
            } = self.resolve_path(scope, file, path.syntax(), &parsed, PathUse::Value, None);
            self.diagnostics.truncate(reported);
            self.typed.truncate(typed);
            self.references.truncate(references);
            let named = match target? {
                Target::Builtin => return None,
                Target::Symbol(symbol) => self.base_named(symbol, &scope_arguments),
                Target::Scope(found) => self.scopes[found]
                    .element
                    .filter(|&base| self.elements[base].kind == ElementKind::Class)
                    .and_then(|base| Some(Base::Class(self.class_symbol(found)?, base))),
                _ => None,
            };
            (named, scope_arguments)
        } else {
            let name = &last.text;
            // An `implements` name is read after the `extends` clause has
            // bound the base, so a type the base class inherits is found
            // before the enclosing scopes, as the reference walk finds it.
            let inherited = (clause == Clause::Implements && parameter.is_none())
                .then(|| self.tables().inherited_class_member(element, name))
                .flatten();
            let symbol = match inherited {
                Some(symbol) => symbol,
                None => match self.lookup_type(scope, file, name, self.used(file, path.syntax())) {
                    Ok(symbol) => symbol,
                    Err(miss) => {
                        let reported = self.diagnostics.len();
                        self.miss(file, path.syntax(), name, miss);
                        self.base_reported_since(reported);
                        return None;
                    }
                },
            };
            (self.base_named(symbol, &[]), Vec::new())
        };
        let Some(named) = named else {
            self.error(
                file,
                path.syntax().text_range(),
                format!(
                    "`{}` is not a class and cannot be {}",
                    parsed.text(),
                    clause.verb()
                ),
            );
            return None;
        };
        let symbol = match &named {
            Base::Class(symbol, _) | Base::Typedef(symbol, ..) => *symbol,
        };
        let (target, arguments) =
            self.base_specialization(element, &path, assignment.as_ref(), named, scope_arguments);
        // An interface class extends interface classes only; a class or a
        // virtual class does not extend an interface class, and implements
        // interface classes only (§8.26.2).
        let target_interface = self.elements[target].interface_class;
        // An interface class shall be declared before it is implemented or
        // extended; a class shall not implement a forward typedef for an
        // interface class, nor shall an interface class extend one
        // (§8.26.4).
        if target_interface && (clause == Clause::Implements || interface) {
            let declared = &self.elements[target];
            let verb = match clause {
                Clause::Implements => "implements",
                Clause::Extends => "extends",
            };
            let derived = &self.elements[element].name;
            let used = Use::at(file, path.syntax());
            let written = &self.symbols[symbol];
            if written.forward.is_some() && !used.follows(written.file, &written.node) {
                let message = format!(
                    "`{}` is a forward typedef of an interface class, which `{derived}` {verb}; a class shall not implement a forward typedef for an interface class, nor shall an interface class extend one (§8.26.4)",
                    last.text
                );
                self.error(file, range, message);
            } else if !used.follows(declared.file, &declared.node) {
                let message = format!(
                    "`{}` is declared after `{derived}`, which {verb} it; an interface class shall be declared before it is implemented or extended (§8.26.4)",
                    last.text
                );
                self.error(file, range, message);
            }
        }
        if clause == Clause::Extends
            && self.elements[target].name == builtin::PROCESS
            && self.std_file() == Some(self.elements[target].file)
        {
            self.error(
                file,
                range,
                format!(
                    "`{}` is the built-in class `process`, which cannot be extended (§9.7)",
                    parsed.text()
                ),
            );
        }
        let (what, rule) = match (clause, interface, target_interface) {
            (Clause::Extends, true, false) => (
                "is a class, not an interface class",
                "an interface class may extend interface classes only",
            ),
            (Clause::Extends, false, true) => (
                "is an interface class",
                "a class or a virtual class may not extend an interface class, and implements it",
            ),
            (Clause::Implements, _, false) => (
                "is a class, not an interface class",
                "a class or a virtual class implements interface classes only",
            ),
            _ => ("", ""),
        };
        if !what.is_empty() {
            self.error(
                file,
                last.node.text_range(),
                format!("`{}` {what}; {rule} (§8.26.2)", last.text),
            );
        }
        // An interface class inherits from every interface class it extends
        // (§8.26). The cycle check uses every resolved base, even if the
        // first is unbound. What `implements` names is kept for the check
        // that the class has a method for each pure virtual method of the
        // interface class (§8.26), and with what the clause gives the type
        // parameters of that class, for the names it inherits in that
        // specialization.
        if clause == Clause::Extends && first {
            self.elements[element].base = Some(target);
            self.elements[element].base_arguments = arguments;
        } else if clause == Clause::Extends && interface {
            self.elements[element]
                .further_bases
                .push((target, arguments));
        } else if clause == Clause::Implements && target_interface {
            self.elements[element]
                .implemented
                .push((target, arguments, range));
        }
        // Only what `extends` names closes a cycle of base classes.
        (clause == Clause::Extends).then_some((target, last.node.text_range()))
    }

    /// The class the `extends` clause names through `symbol` (IEEE 1800
    /// §8.26): the class itself, or, for a typedef of a class type, the
    /// class its own type names (§6.18), with what that type gives the type
    /// parameters of the class. `enclosing` is what a specialization written
    /// before the last `::` gives the type parameters the typedef is
    /// declared against (§8.25.1). A typedef of any other type names no
    /// class, and neither does a typedef of an array of a class type: the
    /// clause takes a class type (§8.13, §8.26.2, A.1.2), which an array of
    /// class handles is not (§7.4).
    fn base_named(
        &mut self,
        symbol: SymbolId,
        enclosing: &[(SymbolId, ClassArgument)],
    ) -> Option<Base> {
        match self.symbols[symbol].kind {
            SymbolKind::Element(base) if self.elements[base].kind == ElementKind::Class => {
                Some(Base::Class(symbol, base))
            }
            SymbolKind::Typedef { .. } => {
                let reference = self.typedef_reference(symbol)?;
                let (base, arguments) = self.typedef_base(&reference, enclosing, 0)?;
                // A typedef on the way to the class that declares a
                // dimension makes the type an array of the class (§6.18).
                // Each of them is read by now, which `defined_as` follows.
                if self.defined_as(symbol) == Some(Declared::Array) {
                    return None;
                }
                Some(Base::Typedef(symbol, base, arguments))
            }
            _ => None,
        }
    }

    /// What the typedef `symbol` names, as its declaration writes it (IEEE
    /// 1800 §6.18). An `extends` clause is bound before the third pass
    /// reads the types of its scope, so the declaration of a typedef the
    /// clause names is read here when the pass has not reached it; what
    /// that reading would record, its references and its diagnostics, is
    /// left to the pass. A struct, a union or an enum the declaration gives
    /// a type parameter in place declares its members in the first reading
    /// of it (§7.2, §6.19), this one: the pass takes the members as they
    /// are declared and reports nothing of the declarations, so what
    /// declaring them reports stays reported here.
    fn typedef_reference(&mut self, symbol: SymbolId) -> Option<TypeRef> {
        if let Some(reference) = self.named_types.get(&symbol) {
            return Some(reference.clone());
        }
        let scope = self.symbols[symbol].scope;
        let pending = self.types[scope]
            .iter()
            .find(|pending| pending.symbols.as_slice() == [symbol])
            .cloned()?;
        let typed = self.typed.len();
        let references = self.references.len();
        let reported = self.diagnostics.len();
        let declared = self.inline_reported.len();
        self.resolve_declared_type(scope, pending);
        self.typed.truncate(typed);
        self.references.truncate(references);
        self.diagnostics.truncate(reported);
        self.diagnostics
            .extend_from_slice(&self.inline_reported[declared..]);
        self.named_types.get(&symbol).cloned()
    }

    /// The class the typedef `reference` names and what its declaration
    /// gives the type parameters of that class (IEEE 1800 §6.18, §8.25.1):
    /// a typedef names what its own type names, each link read in the
    /// specialization an earlier qualifier writes, as [`Self::denoted`]
    /// reads it. Where no qualifier writes one, the arguments stay as
    /// written, to be read in the derived class as those of any `extends`
    /// clause are (§8.26). A typedef of a type parameter names no class.
    fn typedef_base(
        &mut self,
        reference: &TypeRef,
        enclosing: &[(SymbolId, ClassArgument)],
        depth: usize,
    ) -> Option<(ElementId, ClassBindings)> {
        if depth > 32 {
            return None;
        }
        let named = reference.symbol()?;
        match &self.symbols[named].kind {
            SymbolKind::Element(class) if self.elements[*class].kind == ElementKind::Class => {
                let arguments = if enclosing.is_empty() {
                    reference.arguments.clone()
                } else {
                    self.substitute_bindings(
                        &reference.arguments,
                        enclosing,
                        depth,
                        Substitution::Forwarding,
                    )
                };
                Some((*class, arguments))
            }
            SymbolKind::Typedef { .. } => {
                let scoped =
                    self.typedef_scope(reference, enclosing, depth, Substitution::Forwarding);
                let own = self.typedef_reference(named)?;
                self.typedef_base(&own, scoped.as_deref().unwrap_or(enclosing), depth + 1)
            }
            _ => None,
        }
    }

    /// Reads the base class of `element`, validating the specialization the
    /// `extends` clause writes as any class type is (§8.25.1, §8.26) and
    /// keeping what it gives the type parameters of the base. The walk of
    /// the class records the references of the clause; only its diagnostics
    /// are wanted here.
    fn base_specialization(
        &mut self,
        element: ElementId,
        path: &ast::PathExpr,
        assignment: Option<&SyntaxNode>,
        base: Base,
        scope_arguments: ClassBindings,
    ) -> (ElementId, ClassBindings) {
        let typed = self.typed.len();
        let references = self.references.len();
        let reported = self.diagnostics.len();
        let file = self.elements[element].file;
        // The derived class's header parameters are in scope for the
        // actuals in `extends`. Bind the base after reading those actuals.
        let scope = self.elements[element].scope;
        let (base, arguments) = match base {
            Base::Class(symbol, base) => (
                base,
                self.class_type_reference(scope, file, path.syntax(), assignment, symbol)
                    .map(|reference| reference.arguments),
            ),
            // The specialization a typedef names is the one its own
            // declaration writes; the clause adds none to it.
            Base::Typedef(_, base, arguments) => (base, Some(arguments)),
        };
        self.typed.truncate(typed);
        self.references.truncate(references);
        self.base_reported_since(reported);
        // `extends C#(D)::Inner` names `Inner` read in the specialization
        // `C#(D)` (§8.25.1), as the declaration spelling of the type does.
        let arguments = arguments.map_or_else(Vec::new, |mut own| {
            own.extend(scope_arguments);
            own
        });
        (base, arguments)
    }

    fn base_reported_since(&mut self, reported: usize) {
        for index in reported..self.diagnostics.len() {
            let seen = &self.diagnostics[index];
            self.base_reported
                .insert((seen.file, seen.range, seen.message.clone()), index);
        }
    }

    fn resolve_names(&mut self, scope: ScopeId) {
        let file = self.scopes[scope].file;
        if self.scopes[scope].kind == ScopeKind::Unit {
            for file in 0..self.files.len() {
                let root = self.files[file].parse.syntax();
                for item in root.child_nodes(MODULE_ITEM) {
                    self.walk(self.unit, file, &item);
                }
            }
            return;
        }
        if matches!(self.scopes[scope].kind, ScopeKind::Struct | ScopeKind::Enum) {
            return;
        }
        if let Some(element) = self.scopes[scope].element {
            let kind = self.elements[element].kind;
            if !kind.is_instantiated()
                && kind != ElementKind::Package
                && kind != ElementKind::Class
                && kind != ElementKind::Checker
            {
                return;
            }
        }
        let Some(node) = self.scopes[scope].node.clone() else {
            return;
        };
        let prototype_start = self.references.len();
        self.walk(scope, file, &node);
        if self.scopes[scope].kind == ScopeKind::Class && !self.out_of_block_constraints.is_empty()
        {
            let outside: Vec<_> = self.scopes[scope]
                .symbols
                .values()
                .filter_map(|symbol| self.out_of_block_constraints.get(symbol).cloned())
                .collect();
            for (constraint, file) in outside {
                self.walk_constraint_block(scope, file, &constraint);
            }
        }
        if let Some((body, body_file, declared_in)) = self.out_of_block_bodies.get(&scope).cloned()
        {
            let definition_start = self.references.len();
            // The type written before the name of the method is read where
            // the declaration is, not in the class: `function C::T C::f()`
            // (§8.24). The rest of the header and the body are read in the
            // class.
            let name_start = body
                .child_node(NAME)
                .map_or(body.text_range().start, |name| name.text_range().start);
            for child in body.children() {
                let leading = child.text_range().end <= name_start;
                let at = if leading { declared_in } else { scope };
                self.walk_child(at, body_file, &body, child);
            }
            if self.wildcard_uses.is_none() {
                self.check_external_defaults(
                    scope,
                    &body,
                    body_file,
                    prototype_start,
                    definition_start,
                );
            }
        }
    }

    /// Repeated defaults already match syntactically. Compare their bindings
    /// after the ordinary walk has resolved each header at its own location (§8.24).
    fn check_external_defaults(
        &mut self,
        scope: ScopeId,
        definition: &SyntaxNode,
        file: FileId,
        prototype_start: usize,
        definition_start: usize,
    ) {
        fn references_in<'a>(
            default: &SyntaxNode,
            references: &'a [Reference],
        ) -> impl Iterator<Item = &'a Reference> + use<'a> {
            let range = default.text_range();
            references
                .iter()
                .filter(move |reference| range.contains(reference.node.text_range().start))
        }

        let prototype = self.scopes[scope].node.as_ref().unwrap();
        let Some(path) = definition
            .child_node(NAME)
            .and_then(|name| name.child_node(PATH_EXPR))
        else {
            return;
        };
        let declared_refs = &self.references[prototype_start..definition_start];
        let defined_refs = &self.references[definition_start..];
        for (declared, defined) in method_arguments(prototype)
            .into_iter()
            .zip(method_arguments(definition))
        {
            let (Some(declared_default), Some(defined_default)) =
                (declared.default, defined.default)
            else {
                continue;
            };
            let mismatch = references_in(&declared_default, declared_refs)
                .zip(references_in(&defined_default, defined_refs))
                .find(|(declared, defined)| self.default_bindings_differ(declared, defined));
            if let Some((_, reference)) = mismatch {
                let method = path.text();
                let name = defined.name;
                let expression = reference.node.text();
                self.error(
                    file,
                    path.text_range(),
                    format!(
                        "`{method}` specifies a default for argument `{name}` in which `{expression}` resolves to a different declaration than in the prototype ({method})"
                    ),
                );
                return;
            }
        }
    }

    fn default_bindings_differ(&self, declared: &Reference, defined: &Reference) -> bool {
        let (Some(declared_target), Some(defined_target)) = (declared.target, defined.target)
        else {
            // The name walk reports an unresolved name at its use.
            return false;
        };
        if declared_target != defined_target {
            return true;
        }
        // Two paths can select the same member declaration through different
        // variables of the same type.
        let lexical_head = |reference: &Reference| {
            let path = path::parse(&reference.node);
            let [first, _, ..] = path.segments.as_slice() else {
                return None;
            };
            if first.system || first.keyword.is_some() {
                return None;
            }
            lookup(
                &self.tables(),
                reference.scope,
                &first.text,
                self.used(reference.file, &first.node),
            )
            .ok()
            .map(|(symbol, _)| symbol)
        };
        matches!((lexical_head(declared), lexical_head(defined)), (Some(a), Some(b)) if a != b)
    }

    /// The children of `node`, each in the scope it is read in. A scope of a
    /// pattern first met here is in the instances of the scope around it.
    fn indexed_children(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
    ) -> ScopedChildren {
        let before = self.scopes.len();
        let children = self.scoped_children(scope, file, node);
        for inner in before..self.scopes.len() {
            self.index_lexical_scope(inner);
        }
        children
    }

    /// Queue the children in source order, including the lexical scopes of
    /// pattern expressions first encountered outside a statement walk.
    fn queue(&mut self, pending: &mut Vec<Level>, scope: ScopeId, file: FileId, node: &SyntaxNode) {
        let children = self.indexed_children(scope, file, node);
        pending.push(Level {
            selector: None,
            conditional: Self::is_generate_conditional(node),
            children,
        });
    }

    /// Resolves every name under `node` as written in `scope`, and does not
    /// enter a construct that opens a scope: that scope is walked on its
    /// own.
    ///
    /// The nodes still to read sit in a work list, not in one stack frame
    /// per level of nesting: a chain of left-associative operators, or of
    /// members, is a tree as deep as it is long, which the parser reads
    /// without a limit. The walk recurses only where a construct is read by
    /// a function of its own, as a call's arguments and a select's index
    /// are, which the parser bounds; past [`MAX_WALK_DEPTH`] such a nesting
    /// is reported and not read.
    fn walk(&mut self, scope: ScopeId, file: FileId, node: &SyntaxNode) {
        if self.walk_depth >= self.walk_depth_limit {
            if !self.depth_reported {
                self.depth_reported = true;
                let limit = self.walk_depth_limit;
                self.error(
                    file,
                    node.text_range(),
                    format!(
                        "the names under this construct are not resolved: it is nested more than {limit} levels, deeper than the resolver reads without overflowing the stack"
                    ),
                );
            }
            return;
        }
        self.walk_depth += 1;
        let mut pending = Vec::new();
        self.queue(&mut pending, scope, file, node);
        self.read_queued(file, &mut pending);
        self.walk_depth -= 1;
        if self.walk_depth == 0 {
            self.depth_reported = false;
        }
    }

    /// [`Self::walk`] for `child`, a child of `node`.
    fn walk_child(&mut self, scope: ScopeId, file: FileId, node: &SyntaxNode, child: SyntaxNode) {
        let mut pending = Vec::new();
        let conditional = Self::is_generate_conditional(node);
        self.read_child(scope, file, conditional, child, &mut pending);
        self.read_queued(file, &mut pending);
    }

    /// Whether `node` is a generate conditional, which holds the conditionals
    /// nested in it without a block of their own.
    fn is_generate_conditional(node: &SyntaxNode) -> bool {
        matches!(node.kind(), GENERATE_IF | CASE_ITEM | CASE_DEFAULT)
    }

    /// Reads the children of each node queued, then what reading them
    /// queues.
    fn read_queued(&mut self, file: FileId, pending: &mut Vec<Level>) {
        while let Some(level) = pending.last_mut() {
            let Some(step) = level.children.next() else {
                pending.pop();
                continue;
            };
            let conditional = level.conditional;
            match step {
                Step::Selector((scope, node)) if self.wildcard_uses.is_none() => {
                    let mut value = enclosed(node.clone());
                    while let Some(operand) = constant_cast_operand(&value) {
                        value = operand;
                    }
                    if matches!(value.kind(), PATH_EXPR | MEMBER_EXPR | SELECT_EXPR | CALL) {
                        level.selector = self
                            .read_pattern_selector(scope, file, &value)
                            .map(Box::new);
                    } else {
                        level.selector = None;
                        self.read_child(scope, file, conditional, node, pending);
                    }
                }
                Step::Read((scope, child))
                | Step::Constant((scope, child))
                | Step::Selector((scope, child)) => {
                    self.read_child(scope, file, conditional, child, pending);
                }
                // The wildcard pass only records the names used.
                Step::Bind(scope, pattern) if self.wildcard_uses.is_none() => {
                    self.bind_pattern_types(scope, pattern, level.selector.as_deref().cloned());
                }
                Step::Bind(..) => {}
            }
        }
    }

    /// Reads `child` of a node that is a generate conditional when
    /// `conditional` is set. A construct that a function of its own reads is
    /// read here; any other queues its children, which [`Self::read_queued`]
    /// reads once the nodes before them are read.
    fn read_child(
        &mut self,
        scope: ScopeId,
        file: FileId,
        conditional: bool,
        child: SyntaxNode,
        pending: &mut Vec<Level>,
    ) {
        match child.kind() {
            PATH_EXPR => {
                self.reference(scope, file, child, PathUse::Value, None);
            }
            NETTYPE_DECL => {
                // The name after `with` is the resolution function; the
                // rest of the declaration is read as it is written.
                let function = child
                    .child_node(PATH_EXPR)
                    .or_else(|| child.child_node(CLASS_TYPE));
                if let Some(function) = function {
                    let alias = child.child_node(NAME).is_some_and(|name| {
                        self.nettype_declarations
                            .contains(&(file, name.text_range().start))
                    });
                    if let Some(data_type) = child.child_node(DATA_TYPE) {
                        if alias {
                            self.error(
                                file,
                                function.text_range(),
                                "another name for a net type takes no resolution function (§6.6.7)"
                                    .to_owned(),
                            );
                        }
                        self.walk(scope, file, &data_type);
                    }
                    // `C#(T)::f` is written as a class type holding the path.
                    let path = if function.kind() == CLASS_TYPE {
                        function.child_node(PATH_EXPR)
                    } else {
                        Some(function)
                    };
                    if let Some(path) = path {
                        self.resolution_function(scope, file, path);
                    }
                } else {
                    self.queue(pending, scope, file, &child);
                }
            }
            // The name after `tagged` is a member of the union its context
            // gives the expression (IEEE 1800 §11.9), not one of this scope.
            TAGGED_EXPR => {
                for value in child.children().skip(1) {
                    self.read_child(scope, file, conditional, value, pending);
                }
            }
            // A member following a call, parentheses or a cast (IEEE 1800 A.8.1).
            MEMBER_EXPR => {
                self.result_member(scope, file, &child);
            }
            CALL => {
                self.read_call(scope, file, &child);
            }
            GENERATE_ITEM if conditional => {
                // A conditional nested in a conditional is read as deep as
                // the generate items nest.
                let nested: Vec<SyntaxNode> = child
                    .children()
                    .filter(|node| matches!(node.kind(), GENERATE_IF | GENERATE_CASE))
                    .collect();
                for conditional in nested.into_iter().rev() {
                    self.queue(pending, scope, file, &conditional);
                }
            }
            GENERATE_FOR => {
                if let Some(inner) = self.loop_scope(&child) {
                    self.queue(pending, inner, file, &child);
                }
            }
            // The `foreach` of a constraint declares its loop variables for
            // its body (IEEE 1800 §18.5.8.1), as the statement does.
            PROPERTY_IF if is_constraint_foreach(&child) => {
                let inner = self.constraint_loop(scope, file, &child);
                self.queue(pending, inner, file, &child);
            }
            TYPE_EXPR if self.wildcard_uses.is_none() => {
                self.read_type_operand(scope, file, &child);
                self.queue(pending, scope, file, &child);
            }
            UNPACKED_DIMENSION => {
                if let Some(path) = dimension_path(&child) {
                    self.actual_uses
                        .insert((file, path.text_range()), PathUse::TypeQuery);
                }
                self.queue(pending, scope, file, &child);
            }
            MODULE_HEADER => self.walk_header(scope, file, &child),
            INSTANTIATION => {
                if let Some(uses) = &mut self.wildcard_uses {
                    uses.push((
                        Use::at(file, &child),
                        OrderedUse::Instantiation {
                            scope,
                            node: child.clone(),
                            bound: false,
                        },
                    ));
                    for item in child.children().filter(|item| item.kind() != PATH_EXPR) {
                        self.walk(scope, file, &item);
                    }
                } else {
                    self.check_connections(scope, file, &child);
                    self.walk(scope, file, &child);
                }
            }
            PORT_CONNECTION => self.implicit_connection(scope, file, &child),
            BIND_DECL => self.resolve_bind(scope, file, &child),
            // A covergroup is a scope of its own, whose names are read on
            // its own (IEEE 1800 §19.3).
            COVERGROUP_DECL => {}
            // A coverpoint and a cross are read in the covergroup: their
            // bins are in scopes of their own, which no expression reads
            // in (§19.5.1.2).
            COVERPOINT_DECL if self.scopes[scope].kind == ScopeKind::Covergroup => {
                self.resolve_coverpoint(scope, file, &child)
            }
            CROSS_DECL if self.scopes[scope].kind == ScopeKind::Covergroup => {
                self.resolve_cross(scope, file, &child)
            }
            COVERAGE_OPTION => self.coverage_option(
                scope,
                file,
                &child,
                self.scopes[scope]
                    .node
                    .clone()
                    .unwrap_or_else(|| child.clone()),
                ScopeKind::Covergroup,
            ),
            // `default clocking cb;` declares nothing: it names a block,
            // which may be declared after it (§14.11).
            CLOCKING_DECL => self.default_clocking_reference(scope, file, &child),
            _ if opens_scope(&child) => {}
            // The block of a constraint declared outside its class is read in
            // the class (§18.5.1), once the declaration is bound to it.
            CONSTRAINT_DECL if build::completes_constraint(&child) => {}
            IMPORT_DECL | EXPORT_DECL | NAME | MACRO_ITEM | ATTRIBUTE => {}
            DECL_ITEM | BLOCKING_ASSIGN | NONBLOCKING_ASSIGN => {
                self.note_constructed(file, &child);
                self.walk(scope, file, &child);
                self.check_new(scope, file, &child);
            }
            _ => self.queue(pending, scope, file, &child),
        }
    }

    /// A call: its callee is read as a call, and its arguments, a `with`
    /// clause included, where it is written. A selection of a bin of a
    /// coverpoint or of a cross that is a name, `cp with (...)`, names that
    /// coverpoint or that cross (§19.5.1.1, §19.6.1.2), and `binsof ( a )`
    /// names a coverpoint the cross lists, or a bin of one (§19.6.1).
    /// Returns what the callee resolved to.
    fn read_call(
        &mut self,
        scope: ScopeId,
        file: FileId,
        call: &SyntaxNode,
    ) -> Vec<ResultReceiver> {
        let bins = self.in_bins;
        let argument = bins
            .filter(|&owner| self.symbols[owner].kind == SymbolKind::Cross)
            .and_then(|_| binsof_argument(call));
        let filter = bins.and_then(|_| item_filter(call));
        if let Some(argument) = argument {
            self.binsof(bins.unwrap(), scope, file, &argument);
            // A `with` filter of a cross bin reads the crossed
            // values, which are variables (§19.6.1.2).
            if let Some(expression) = call
                .child_node(WITH_CLAUSE)
                .and_then(|filter| filter.child_node(EXPR))
            {
                self.walk_filter(scope, file, &expression, bins);
            }
            return Vec::new();
        }
        if let Some((written, name, filter)) = filter {
            self.coverpoint_named(scope, file, &written, &name, bins);
            if let Some(expression) = filter {
                self.walk_filter(scope, file, &expression, bins);
            }
            return Vec::new();
        }
        if let Some((path, filter, iterator)) = array_method_predicate(call) {
            // The argument declares the iterator. Its fields come from the
            // receiver. Other names in the predicate are lexical to the caller.
            self.reference(
                scope,
                file,
                path,
                PathUse::ArrayMethod,
                Some((filter, iterator)),
            );
            return Vec::new();
        }
        // The `with` clause of a call of `randomize()` that is an inline
        // constraint (§18.7). Its names are read in the class of the
        // object the call randomizes, which is the receiver of the call
        // before the method: the callee is read as the callee of an array
        // method is, which keeps that receiver.
        let constraint = call
            .child_node(WITH_CLAUSE)
            .filter(|filter| constraint_block(filter).is_some())
            .filter(|_| {
                call.child_node(PATH_EXPR)
                    .and_then(|path| path.child_nodes(PATH_NAME).last())
                    .is_some_and(|name| identifier_key(name.text()) == "randomize")
            });
        let parsed_callee = call.child_node(PATH_EXPR).map(|path| path::parse(&path));
        let mut object = Vec::new();
        let mut receivers = Vec::new();
        // Where the name called is written, when the callee is a path.
        let called = call.child_node(PATH_EXPR).and_then(|path| {
            path.child_nodes(PATH_NAME)
                .last()
                .map(|last| Use::at(file, &last))
        });
        for inner in call.children() {
            if inner.kind() == PATH_EXPR {
                let usage = if constraint.is_some() {
                    PathUse::ArrayMethod
                } else {
                    PathUse::Call
                };
                let found = self.reference(scope, file, inner, usage, None);
                if constraint.is_some() {
                    // What the callee gives is the object the call
                    // randomizes, the receiver before the method.
                    object = self.constraint_object(scope, found, parsed_callee.as_ref());
                    receivers = Vec::new();
                } else {
                    receivers = found;
                }
            } else if Some(&inner) == constraint.as_ref() {
                // A callee held for the specializations of a generic class
                // reads its constraint in each of them, after the member.
                let held = parsed_callee
                    .as_ref()
                    .and_then(|parsed| parsed.segments.last())
                    .map(|last| Use::at(file, &last.node))
                    .and_then(|at| self.dependent_members.get_mut(&at))
                    .and_then(|member| member.tail.as_mut())
                    .and_then(|tail| tail.steps.last_mut());
                match held {
                    Some(step) => step.constraint = Some(inner),
                    None => {
                        let selects = parsed_callee
                            .as_ref()
                            .and_then(|parsed| parsed.segments.iter().rev().nth(1))
                            .map_or_else(ReceiverSelects::default, |previous| {
                                ReceiverSelects::after(&previous.text, &previous.selects)
                            });
                        self.walk_inline_constraint(
                            scope,
                            file,
                            inner,
                            std::mem::take(&mut object),
                            selects,
                        );
                    }
                }
            } else {
                // The arguments of a `randomize` name the variables of the
                // object (§18.11) or of the scope (§18.12), read as such.
                let randomized = (self.wildcard_uses.is_none() && inner.kind() == ARG_LIST)
                    .then(|| {
                        called.as_ref().and_then(|at| {
                            self.randomized
                                .get(at)
                                .copied()
                                .map(Some)
                                .or_else(|| self.scope_randomize.contains(at).then_some(None))
                        })
                    })
                    .flatten();
                if inner.kind() == ARG_LIST && self.wildcard_uses.is_none() {
                    let callee = call.child_node(PATH_EXPR);
                    let system = callee
                        .as_ref()
                        .and_then(only_child)
                        .and_then(|name| name.first_token())
                        .is_some_and(|token| token.kind() == SYSTEM_IDENT);
                    if system {
                        self.system_type_operand(scope, file, &inner);
                    }
                    let written = callee.as_ref().map(compact);
                    // The arguments of a `randomize` held for the
                    // specializations of a generic class are read in each.
                    let deferred = randomized.is_some()
                        || called
                            .as_ref()
                            .and_then(|at| self.dependent_members.get(at))
                            .is_some_and(|member| member.name == "randomize");
                    // A path held at a type parameter, `T::new(.y(1))`, has
                    // its named arguments read in each specialization, after
                    // the name it calls resolves there.
                    let scoped = callee
                        .as_ref()
                        .map(|path| (source_loc(file, path), scope))
                        .filter(|at| self.dependent_scopes.contains_key(at));
                    let held = match callee
                        .and_then(|path| path.child_nodes(PATH_NAME).last())
                        .map(|last| Use::at(file, &last))
                    {
                        Some(at) if self.dependent_members.contains_key(&at) => Some((at, false)),
                        Some(at) => self.held_ending_at(&at).map(|held| (held, true)),
                        None => None,
                    };
                    match scoped.map(|at| self.dependent_scopes.get_mut(&at)) {
                        Some(Some(held)) => held.arguments = Some(inner.clone()),
                        Some(None) => {}
                        None => match held
                            .map(|(at, through)| (self.dependent_members.get_mut(&at), through))
                        {
                            // A method called through a member held for the
                            // specializations of a generic class has its named
                            // arguments read in each of them.
                            Some((
                                Some(DependentMember {
                                    tail: Some(held), ..
                                }),
                                true,
                            )) => {
                                held.text = written.unwrap_or_default();
                                if let Some(step) = held.steps.last_mut() {
                                    step.arguments = Some(inner.clone());
                                }
                            }
                            Some((Some(member), false)) => member.arguments = Some(inner.clone()),
                            _ if deferred => {}
                            _ => self.named_arguments(
                                scope,
                                file,
                                &inner,
                                &Callees::from_receivers(&receivers),
                            ),
                        },
                    }
                    if deferred {
                        let written = compact(call);
                        match randomized {
                            // A read held for the specializations of a generic
                            // class reads its arguments in each of them.
                            Some(Some(randomized)) => {
                                if !randomized.held {
                                    self.object_randomize_arguments(
                                        scope,
                                        file,
                                        &inner,
                                        randomized.class,
                                        &written,
                                        false,
                                    );
                                }
                            }
                            Some(None) => {
                                self.scope_randomize_arguments(file, &inner, &written);
                                self.walk(scope, file, &inner);
                            }
                            None => {}
                        }
                        continue;
                    }
                }
                self.walk(scope, file, &inner);
            }
        }
        // The constraint of the scope randomize function reads the variables
        // of its scope; it names none after `with` (§18.12, Syntax 18-11).
        if called
            .as_ref()
            .is_some_and(|at| self.scope_randomize.contains(at))
        {
            if let Some(list) = call
                .child_node(WITH_CLAUSE)
                .filter(|with| self.wildcard_uses.is_none() && with.child_node(NAME).is_some())
            {
                let callee = compact(&call.child_node(PATH_EXPR).unwrap_or_else(|| call.clone()));
                self.error(
                    file,
                    list.text_range(),
                    format!(
                        "the scope randomize function takes no list of variables after `with`: its constraint reads the variables of the scope ({callee} {}, §18.12)",
                        compact(&list)
                    ),
                );
            }
        }
        receivers
    }

    /// Notes that the member `segment` of a value of the class whose scope
    /// is `class` is the `randomize` built into every object, for its
    /// arguments to be read in that class (§18.11). A value whose type a
    /// type parameter gives is `held`.
    fn note_randomized(
        &mut self,
        cursor: &Cursor,
        segment: &Segment,
        file: FileId,
        class: Option<ScopeId>,
        held: bool,
    ) {
        let Some(class) = class.filter(|&class| self.scopes[class].kind == ScopeKind::Class) else {
            return;
        };
        if matches!(cursor, Cursor::Builtin) && segment.text == "randomize" {
            self.randomized
                .insert(Use::at(file, &segment.node), Randomized { class, held });
        }
    }

    /// Each argument of the `randomize` built into every object names a
    /// variable of the object, so it is read in the class `class` of the
    /// object and not where the call is written (IEEE 1800 §18.11): a
    /// property the class inherits included, a method or any other member
    /// not. A name the class declares no variable as, and an argument that
    /// is no name, are reported at the argument; a path after `this` is
    /// read where it is written, and `null` names none. What is reported
    /// once is when the call is read in each specialization.
    fn object_randomize_arguments(
        &mut self,
        scope: ScopeId,
        file: FileId,
        arguments: &SyntaxNode,
        class: ScopeId,
        text: &str,
        once: bool,
    ) {
        let owner = self.elements[self.scopes[class].element.expect("the scope of a class")]
            .name
            .clone();
        let rule =
            format!("the arguments of `randomize` name variables of the object ({text}, §18.11)");
        for argument in arguments.child_nodes(ARG) {
            let path = (!argument
                .children_with_tokens()
                .any(|element| element.kind() == DOT))
            .then(|| argument.child_node(EXPR))
            .flatten()
            .filter(|expression| expression.children().count() == 1)
            .and_then(|expression| expression.child_node(PATH_EXPR));
            let Some(path) = path else {
                // `null` names no variable (§18.7).
                if argument
                    .first_token()
                    .is_some_and(|token| token.kind() == KW_null)
                {
                    continue;
                }
                self.report_randomize(
                    file,
                    argument.text_range(),
                    &format!(
                        "`{}` is no name of a variable of the object: {rule}",
                        compact(&argument)
                    ),
                    once,
                );
                continue;
            };
            let parsed = path::parse(&path);
            let [name] = parsed.segments.as_slice() else {
                // A member after `this` or `super` is read where it is written.
                if parsed
                    .segments
                    .first()
                    .is_some_and(|first| first.keyword.is_some())
                {
                    self.walk(scope, file, &argument);
                } else {
                    self.report_randomize(
                        file,
                        argument.text_range(),
                        &format!(
                            "`{}` is no name of a variable of the object: {rule}",
                            compact(&argument)
                        ),
                        once,
                    );
                }
                continue;
            };
            if name.system || name.keyword.is_some() || !name.selects.is_empty() {
                self.report_randomize(
                    file,
                    argument.text_range(),
                    &format!(
                        "`{}` is no name of a variable of the object: {rule}",
                        compact(&argument)
                    ),
                    once,
                );
                continue;
            }
            match self.member_in(None, class, &name.text) {
                Some(symbol) if self.symbols[symbol].kind == SymbolKind::Var => {
                    if !self.references.iter().any(|read| read.node == path) {
                        self.references.push(Reference {
                            node: path,
                            scope,
                            file,
                            target: Some(Target::Member(symbol)),
                            instance: None,
                            sites: Vec::new(),
                        });
                    }
                    self.check_member_access(symbol, scope, file, &name.node, text, || None);
                }
                Some(symbol) => self.report_randomize(
                    file,
                    name.node.text_range(),
                    &format!(
                        "`{}` is {} of the class `{owner}`, not a variable: {rule}",
                        name.text,
                        self.symbols[symbol].kind.as_str()
                    ),
                    once,
                ),
                None => self.report_randomize(
                    file,
                    name.node.text_range(),
                    &format!(
                        "`{}` is not a variable of the class `{owner}`: {rule}",
                        name.text
                    ),
                    once,
                ),
            }
        }
    }

    /// Reports a diagnostic of an argument of `randomize`, unless `once` is
    /// set and it is listed already.
    fn report_randomize(&mut self, file: FileId, range: TextRange, message: &str, once: bool) {
        if once
            && self.diagnostics.iter().any(|diagnostic| {
                diagnostic.file == file
                    && diagnostic.range == range
                    && diagnostic.message == message
            })
        {
            return;
        }
        self.error(file, range, message.to_owned());
    }

    /// The arguments of the scope randomize function name variables of the
    /// scope the call is written in (IEEE 1800 §18.12, Syntax 18-11). A
    /// name, its selects included, is read where it is written as any other
    /// is; `null` and an expression are reported at the argument.
    fn scope_randomize_arguments(&mut self, file: FileId, arguments: &SyntaxNode, text: &str) {
        for argument in arguments.child_nodes(ARG) {
            let path = argument
                .child_node(EXPR)
                .filter(|expression| expression.children().count() == 1)
                .and_then(|expression| expression.child_node(PATH_EXPR));
            if path.is_none() {
                self.error(
                    file,
                    argument.text_range(),
                    format!(
                        "`{}` is not a variable; the arguments of the scope randomize function name variables of the scope ({text}, §18.12)",
                        compact(&argument)
                    ),
                );
            }
        }
    }

    /// A member, or a method, read after the argument list of a call (IEEE
    /// 1800 A.8.1: a `select` may follow a `function_subroutine_call`):
    /// `make().x`, `u.f(1).g()` and `make().x.y`, or after a parenthesized
    /// expression, `(v).a` and `(make()).x`, or after a cast, `s_t'(y).a`.
    /// The first of them is read in the type of the value the call returns
    /// (§13.4.1), of what the parentheses enclose or of the type the cast
    /// names (§6.24), and each one after it in the type of the member before
    /// it, as a member of a value is. Each element index consumes an
    /// unpacked or packed dimension. The parser nests each member within
    /// the one after it, so the chain is collected whole and read from the
    /// call outward without one stack frame per link. If the call names no
    /// function of the design, the result type is unknown and its members
    /// are not read.
    fn result_member(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
    ) -> SelectedReceivers {
        // Each member of the chain, outermost first, with the nodes that
        // follow its receiver in it and the text of all that follows; a
        // select of a result holds its indices there.
        let mut chain = Vec::new();
        let mut current = node.clone();
        let receiver = loop {
            let mut children = current
                .children_with_tokens()
                .filter(|element| !element.is_trivia());
            let inner = match children.next() {
                Some(SyntaxElement::Node(inner)) => Some(inner),
                _ => None,
            };
            let rest: Vec<SyntaxElement> = children.collect();
            let written: String = rest
                .iter()
                .map(|element| match element {
                    SyntaxElement::Node(node) => compact(node),
                    SyntaxElement::Token(token) => token.text().to_owned(),
                })
                .collect();
            let rest: Vec<SyntaxNode> = rest
                .into_iter()
                .filter_map(SyntaxElement::into_node)
                .collect();
            // Parentheses around an already resolved chain change only its spelling,
            // as do the constant casts of it (§6.24.2) and either around the other.
            // Keep its steps together so deferred lookups also see the outer suffix.
            let mut parenthesized = None;
            let inner = inner.map(|node| match enclosed_chain(node.clone()) {
                Some(value) => {
                    parenthesized = Some(compact(&node));
                    value
                }
                None => node,
            });
            chain.push((current, rest, written, parenthesized));
            match inner {
                Some(inner) if matches!(inner.kind(), MEMBER_EXPR | SELECT_EXPR) => current = inner,
                other => break other,
            }
        };
        let (text, mut receivers, deferred, mut selects) = match receiver {
            Some(call) if call.kind() == CALL => {
                self.call_receiver(scope, file, &call, &compact(&call))
            }
            Some(paren) if paren.kind() == PAREN_EXPR => {
                self.parenthesized_receiver(scope, file, &paren, node)
            }
            Some(cast) if cast.kind() == CAST_EXPR => self.cast_receiver(scope, file, &cast),
            Some(other) => {
                self.walk(scope, file, &other);
                (String::new(), Vec::new(), None, ReceiverSelects::default())
            }
            None => (String::new(), Vec::new(), None, ReceiverSelects::default()),
        };
        let mut steps = Vec::new();
        let mut suffix = String::new();
        selects.written = text.clone();
        for (member, rest, written, parenthesized) in chain.into_iter().rev() {
            if let Some(paren) = &parenthesized {
                selects.written.clone_from(paren);
                suffix.clear();
            }
            suffix.push_str(&written);
            for part in rest.iter().filter(|part| part.kind() == SELECT) {
                selects.push(part);
            }
            let arguments = rest.iter().find(|part| part.kind() == ARG_LIST);
            let filter = rest.iter().find(|part| part.kind() == WITH_CLAUSE);
            let iterator = IteratorClause::of_call(&member).map(|clause| clause.name);
            let mut randomize = false;
            // A `with` clause that is an inline constraint of a call of
            // `randomize()` is read once the receiver of the call is known.
            let constraint = rest
                .iter()
                .find(|part| part.kind() == PATH_NAME)
                .filter(|name| identifier_key(name.text()) == "randomize")
                .and(filter)
                .filter(|_| iterator.is_none())
                .filter(|filter| constraint_block(filter).is_some())
                .cloned();
            if let Some(name) = rest.iter().find(|part| part.kind() == PATH_NAME) {
                // The member read, with what is written after it, is the
                // receiver of the member that follows it.
                let receiver = format!("{}{written}", selects.written);
                let name_text = identifier_key(name.text());
                randomize = name_text == "randomize";
                let index_dimension = selects.iterator_index(name_text);
                steps.push(ResultStep {
                    expression_range: Some(member.text_range()),
                    parenthesized,
                    segment: Segment {
                        text: name_text.to_owned(),
                        node: name.clone(),
                        system: false,
                        keyword: None,
                        selects: Vec::new(),
                        assignment: None,
                    },
                    written: std::mem::take(&mut suffix),
                    selects: std::mem::take(&mut selects),
                    call: arguments.is_some() || filter.is_some(),
                    arguments: arguments
                        .cloned()
                        .filter(|_| iterator.is_none() && index_dimension.is_none()),
                    filter: filter.cloned().zip(iterator.clone()),
                    constraint: constraint.clone(),
                });
                selects = ReceiverSelects::named(&receiver);
                selects.index_dimension = index_dimension;
            }
            // Argument and index expressions are read once at the call site,
            // even when the callee or one of its members has several targets.
            // The arguments of a `randomize` wait for the call to be read:
            // they name variables of the object (§18.11).
            let randomize = randomize && self.wildcard_uses.is_none();
            for part in rest {
                // The iterator argument declares a name, and its predicate
                // is walked once the receiver of the array method is known;
                // so are an inline constraint of `randomize()` and its arguments.
                let later = match part.kind() {
                    ARG_LIST => iterator.is_some() || randomize,
                    WITH_CLAUSE => iterator.is_some() || constraint.is_some(),
                    _ => false,
                };
                if !later {
                    self.walk(scope, file, &part);
                }
            }
        }
        if self.in_generic_class(scope) {
            for receiver in &mut receivers {
                receiver.qualifier.get_or_insert_with(HandlePath::default);
            }
        }
        let last = steps
            .last()
            .map(|step| Use::at(file, &step.segment.node))
            .or(deferred);
        let tail = ResultTail {
            text,
            steps,
            path_node: None,
            dotted: 0,
        };
        // A chain after a call held at a type parameter is read with it.
        if let Some(at) = &deferred {
            let held = self.dependent_scopes.values_mut().find(|held| {
                held.scope == scope
                    && held
                        .node
                        .child_nodes(PATH_NAME)
                        .last()
                        .is_some_and(|last| Use::at(held.file, &last) == *at)
            });
            if let Some(held) = held {
                held.tail = Some(tail);
                return (Vec::new(), last, selects);
            }
        }
        let held = match deferred {
            Some(at) if self.dependent_members.contains_key(&at) => Some((at, false)),
            Some(at) => self.held_ending_at(&at).map(|held| (held, true)),
            None => None,
        };
        let receivers = match held {
            Some((at, extend)) => {
                if let Some(member) = self.dependent_members.get_mut(&at) {
                    // Preserve the dotted steps between the held member and
                    // the expression suffix that continues the same path.
                    match (&mut member.tail, extend) {
                        (Some(prefix), true) => {
                            prefix.text = tail.text;
                            prefix.steps.extend(tail.steps);
                        }
                        _ => member.tail = Some(tail),
                    }
                }
                Vec::new()
            }
            None => self.read_result_steps(scope, file, receivers, tail).1,
        };
        (receivers, last, selects)
    }

    /// The member a dotted path held for the specializations of a generic
    /// class whose remaining names end at `last`: the name is read after
    /// that member in each specialization.
    fn held_ending_at(&self, last: &Use) -> Option<Use> {
        self.dependent_members.iter().find_map(|(at, member)| {
            member
                .tail
                .as_ref()
                .filter(|tail| tail.dotted > 0 && tail.ends_at(member.file, *last))
                .map(|_| *at)
        })
    }

    /// The call a chain of members follows, `make()` or `(make())`: read
    /// where it is written, and the values are what it returns (§13.4.1).
    fn call_receiver(
        &mut self,
        scope: ScopeId,
        file: FileId,
        call: &SyntaxNode,
        written: &str,
    ) -> Receiver {
        let callees = self.read_call(scope, file, call);
        let signing =
            signing_function_arguments(call).filter(|list| !self.operand_names_a_type(file, list));
        if let Some(arguments) = signing {
            let cast = CastValue {
                text: call.text().to_owned(),
                written: format!("a vector of `$bits{}` bits", arguments.text()),
                ty: CastType::PackedVector,
            };
            let receivers = vec![ResultReceiver {
                value: Some(Cursor::Builtin),
                cast: Some(cast),
                ..ResultReceiver::default()
            }];
            return (
                written.to_owned(),
                self.module_result_receivers(receivers, scope),
                None,
                ReceiverSelects::default(),
            );
        }
        let path = call.child_node(PATH_EXPR);
        if let Some(path) = &path {
            let parsed = path::parse(path);
            if let Some((receivers, selects)) = self.iterator_receiver(scope, file, path, &parsed) {
                if selects.index_dimension.is_some() {
                    return (written.to_owned(), receivers, None, selects);
                }
            }
        }
        let receivers = self.module_result_receivers(callees, scope);
        let callee = path
            .and_then(|path| path.child_nodes(PATH_NAME).last())
            .map(|name| Use::at(file, &name));
        (
            written.to_owned(),
            receivers,
            callee,
            ReceiverSelects::default(),
        )
    }

    /// Whether the operand in `list`, already read, is a name that denotes
    /// a type, which is no value of a signing function (IEEE 1800 §11.7):
    /// the call then has no result to read a member of.
    fn operand_names_a_type(&self, file: FileId, list: &SyntaxNode) -> bool {
        let Some(path) = only_argument(list)
            .and_then(ast::Arg::cast)
            .and_then(|argument| argument.expr())
            .and_then(|operand| operand.node().cloned())
            .map(enclosed)
            .filter(|node| node.kind() == PATH_EXPR)
        else {
            return false;
        };
        let target = self
            .references
            .iter()
            .rev()
            .find(|reference| reference.file == file && reference.node == path)
            .and_then(|reference| reference.target);
        matches!(target, Some(Target::Symbol(symbol)) if matches!(
            self.symbols[symbol].kind,
            SymbolKind::TypeParam { .. }
                | SymbolKind::Typedef { .. }
                | SymbolKind::Element(_)
                | SymbolKind::Covergroup
                | SymbolKind::Nettype
        ))
    }

    /// A member after a parenthesized expression (IEEE 1800 A.8.1): the
    /// parentheses are the expression they enclose, so the chain starts
    /// from that expression as it does from the same one written alone: a
    /// call gives the values it returns, a name the value it denotes and a
    /// cast the type it names. The type of any other expression in
    /// parentheses is not computed, and a member after it is not read.
    fn parenthesized_receiver(
        &mut self,
        scope: ScopeId,
        file: FileId,
        paren: &SyntaxNode,
        chain: &SyntaxNode,
    ) -> Receiver {
        let written = compact(paren);
        let inner = enclosed(paren.clone());
        match inner.kind() {
            CALL => self.call_receiver(scope, file, &inner, &written),
            PATH_EXPR => self.named_receiver(scope, file, &inner, &written, chain),
            CAST_EXPR => {
                let (_, receivers, deferred, selects) = self.cast_receiver(scope, file, &inner);
                (written, receivers, deferred, selects)
            }
            _ => {
                self.walk(scope, file, paren);
                (written, Vec::new(), None, ReceiverSelects::default())
            }
        }
    }

    /// A name in parentheses, `(v)`, `(arr[0])`, `(u1.v)`, `(this)` or
    /// `(super)`: read where it is written, as the name alone is, and the
    /// member after it in the type of the value the name denotes, past the
    /// element selects the name applies. A name that denotes no value names
    /// no members.
    fn named_receiver(
        &mut self,
        scope: ScopeId,
        file: FileId,
        path: &SyntaxNode,
        written: &str,
        chain: &SyntaxNode,
    ) -> Receiver {
        let (receivers, last, selects) = self.read_named_value(scope, file, path, chain);
        let receivers = if last.is_some() {
            self.module_result_receivers(receivers, scope)
        } else {
            receivers
        };
        (written.to_owned(), receivers, last, selects)
    }

    /// The declaration and arguments reached by the name, before a member
    /// or pattern use supplies its own enclosing specialization.
    fn read_named_value(
        &mut self,
        scope: ScopeId,
        file: FileId,
        path: &SyntaxNode,
        chain: &SyntaxNode,
    ) -> SelectedReceivers {
        let mut receivers = self.reference(scope, file, path.clone(), PathUse::Receiver, None);
        let parsed = path::parse(path);
        let Some(last) = parsed.segments.last() else {
            return (receivers, None, ReceiverSelects::default());
        };
        if let Some((receivers, selects)) = self.iterator_receiver(scope, file, path, &parsed) {
            return (receivers, None, selects);
        }
        if parsed.segments.len() == 1 && matches!(last.keyword, Some("this" | "super")) {
            let base = last.keyword == Some("super");
            // A bare object in a match denotes the same receiver as
            // `this.member` or `super.member` in the innermost constraint.
            let object = self
                .inline_constraints_at(file, path)
                .next()
                .filter(|constraint| !constraint.receivers.is_empty())
                .map(|constraint| (constraint.receivers.clone(), constraint.selects.clone()));
            if let Some((objects, selects)) = object {
                if !base {
                    return (objects, None, selects);
                }
                receivers = self.base_receivers(&objects, file, last, &compact(chain));
            } else {
                let value = self.class_context(scope, file, last, &compact(chain), base);
                receivers.push(ResultReceiver {
                    value,
                    ..ResultReceiver::default()
                });
            }
        }
        for receiver in &mut receivers {
            receiver.previous = Some(last.clone());
        }
        (
            receivers,
            Some(Use::at(file, &last.node)),
            ReceiverSelects::after(&last.text, &last.selects),
        )
    }

    /// A bare locator iterator or its `index` (with or without a call)
    /// is recorded as a built-in reference. Its value comes from the array
    /// being iterated, with the implicit selection of the element or key.
    fn iterator_receiver(
        &self,
        scope: ScopeId,
        file: FileId,
        path: &SyntaxNode,
        parsed: &Path,
    ) -> Option<(Vec<ResultReceiver>, ReceiverSelects)> {
        let iterator = self.iterator_at(scope, file, path.text_range().start, parsed)?;
        let (prefix, mut selects) = iterator.receiver_prefix(parsed);
        if parsed.segments.len() != prefix {
            return None;
        }
        for select in &parsed.segments.last()?.selects {
            selects.push(select);
        }
        Some((iterator.receivers.clone(), selects))
    }

    /// A member after a cast, `s_t'(y).a` (IEEE 1800 §6.24): the value has
    /// the type written before the apostrophe, so the member is read in it
    /// as the member of a value of that type is. A named type gives its
    /// members. A built-in type and a size have none a name reads, which is
    /// reported at the member. The constant cast gives the operand its own
    /// type (§6.24.2), so a member after it is read as one after the
    /// operand in parentheses is. A signing cast gives the value of its
    /// operand the signedness written and keeps its size; the clause says
    /// no more of the result than that (§6.24.1), so it is read as a cast
    /// to a vector of the bits of the operand, and a member after it is
    /// reported as one after a size is.
    /// `type ( ... )` gives the operand its own type, which is not
    /// computed, and a member after it is not read.
    fn cast_receiver(&mut self, scope: ScopeId, file: FileId, cast: &SyntaxNode) -> Receiver {
        let written = compact(cast);
        let before: Vec<SyntaxElement> = cast
            .children_with_tokens()
            .take_while(|element| element.kind() != APOSTROPHE)
            .filter(|element| !element.is_trivia())
            .collect();
        if let Some(operand) = constant_cast_operand(cast) {
            return self.constant_cast_receiver(scope, file, cast, &operand, &written);
        }
        let named = match before.as_slice() {
            [SyntaxElement::Node(path)] if path.kind() == PATH_EXPR => Some(path.clone()),
            _ => None,
        };
        if let Some(path) = &named {
            self.actual_uses
                .insert((file, path.text_range()), PathUse::TypeQuery);
        }
        let read = self.references.len();
        self.walk(scope, file, cast);
        let cast = if let Some(path) = &named {
            let spelling = compact(path);
            if let Some((_, ty)) = self.class_type_uses.get(&source_loc(file, path)) {
                Some(CastValue {
                    text: written.clone(),
                    written: format!("`{spelling}`"),
                    ty: CastType::Named(ty.clone()),
                })
            } else {
                // A constant name before the apostrophe gives the vector width (§6.24.1).
                let target = self.references[read..]
                    .iter()
                    .find(|reference| reference.node == *path)
                    .and_then(|reference| reference.target);
                match target {
                    Some(Target::Symbol(id) | Target::Member(id))
                        if matches!(
                            self.symbols[id].kind,
                            SymbolKind::Param { .. }
                                | SymbolKind::Specparam
                                | SymbolKind::EnumLiteral
                                | SymbolKind::Genvar
                        ) =>
                    {
                        Some(CastValue {
                            text: written.clone(),
                            written: format!("a vector of `{spelling}` bits"),
                            ty: CastType::Builtin,
                        })
                    }
                    _ => None,
                }
            }
        } else {
            match before.as_slice() {
                [SyntaxElement::Token(token), ..] if token.kind().is_data_type_keyword() => {
                    Some(CastValue {
                        text: written.clone(),
                        written: format!(
                            "`{}`",
                            before
                                .iter()
                                .map(|element| match element {
                                    SyntaxElement::Node(node) => compact(node),
                                    SyntaxElement::Token(token) => token.text().to_owned(),
                                })
                                .collect::<String>()
                        ),
                        ty: CastType::Builtin,
                    })
                }
                [SyntaxElement::Node(size)] if size.kind() == NUMBER => Some(CastValue {
                    text: written.clone(),
                    written: match size.first_token() {
                        Some(token) => format!("a vector of `{}` bits", token.text()),
                        None => "a vector type".to_owned(),
                    },
                    ty: CastType::Builtin,
                }),
                [SyntaxElement::Node(size)] if size.kind() == PAREN_EXPR => Some(CastValue {
                    text: written.clone(),
                    written: "a vector type".to_owned(),
                    ty: CastType::Builtin,
                }),
                // A signing cast: the signedness written for the bits of
                // the operand, as many as it holds (§6.24.1).
                [SyntaxElement::Node(signing)] if signing.kind() == SIGNING => {
                    let vector = cast.child_node(PAREN_EXPR).map(enclosed).map_or_else(
                        || "a vector of the bits of its operand".to_owned(),
                        |operand| format!("a vector of `$bits({})` bits", compact(&operand)),
                    );
                    Some(CastValue {
                        text: written.clone(),
                        written: vector,
                        ty: CastType::Builtin,
                    })
                }
                // `type ( ... )`: the type of the operand, which is not
                // computed.
                _ => None,
            }
        };
        let receivers = cast
            .map(|cast| ResultReceiver {
                value: Some(
                    cast.ty
                        .named()
                        .and_then(TypeRef::symbol)
                        .map_or(Cursor::Builtin, Cursor::Symbol),
                ),
                cast: Some(cast),
                ..ResultReceiver::default()
            })
            .into_iter()
            .collect();
        (
            written,
            self.module_result_receivers(receivers, scope),
            None,
            ReceiverSelects::default(),
        )
    }

    /// A member after the constant cast, `const'(v).a` (IEEE 1800 §6.24.2):
    /// the cast gives the operand its own type, so the member is read as it
    /// is after the operand itself in parentheses (A.8.1): after a name, in
    /// the value it denotes; after a call, in what it returns; after a cast,
    /// in the type it names. The type of any other operand is not computed,
    /// and a member after it is not read.
    fn constant_cast_receiver(
        &mut self,
        scope: ScopeId,
        file: FileId,
        cast: &SyntaxNode,
        operand: &SyntaxNode,
        written: &str,
    ) -> Receiver {
        let read = |this: &mut Self| {
            this.walk(scope, file, cast);
            (
                written.to_owned(),
                Vec::new(),
                None,
                ReceiverSelects::default(),
            )
        };
        match operand.kind() {
            CALL => self.call_receiver(scope, file, operand, written),
            PATH_EXPR => self.named_receiver(scope, file, operand, written, cast),
            CAST_EXPR => {
                let (_, receivers, deferred, selects) = self.cast_receiver(scope, file, operand);
                (written.to_owned(), receivers, deferred, selects)
            }
            _ => read(self),
        }
    }

    fn walk_array_predicate(
        &mut self,
        scope: ScopeId,
        file: FileId,
        filter: SyntaxNode,
        name: String,
        receivers: Vec<ResultReceiver>,
        dimension: usize,
    ) {
        self.array_iterators.push(ArrayIterator {
            file,
            range: filter.text_range(),
            scope,
            name,
            receivers,
            dimension,
        });
        self.walk(scope, file, &filter);
        self.array_iterators.pop();
    }

    /// Read the `with` clause `filter` of a call of `randomize()` that is
    /// an inline constraint (IEEE 1800 §18.7). Its names are read in the
    /// class of the object the call randomizes, `receivers` with the selects
    /// `selects` written on it, then where the call is written. The names
    /// of the identifier list are members of that class.
    fn walk_inline_constraint(
        &mut self,
        scope: ScopeId,
        file: FileId,
        filter: SyntaxNode,
        receivers: Vec<ResultReceiver>,
        selects: ReceiverSelects,
    ) {
        let Some(block) = constraint_block(&filter) else {
            return self.walk(scope, file, &filter);
        };
        let listed = constraint_list(&filter);
        if self.wildcard_uses.is_none() {
            self.check_constraint_list(file, listed.as_deref(), &receivers);
        }
        let range = block.text_range();
        self.inline_constraints.push(InlineConstraint {
            file,
            range,
            scope,
            receivers,
            selects,
            listed: listed.map(|listed| listed.into_iter().map(|(_, name)| name).collect()),
        });
        self.walk(scope, file, &block);
        self.inline_constraints.pop();
    }

    /// The object an inline constraint belongs to, when the callee of the
    /// call gives none: `randomize()` by name in a method of a class that is
    /// not static, and `super.randomize()` in one, randomize the object of
    /// the class (§8.10, §18.7). A receiver declared in a module reads its
    /// type parameters in each instance of the module (§6.20.3).
    fn constraint_object(
        &mut self,
        scope: ScopeId,
        receivers: Vec<ResultReceiver>,
        callee: Option<&Path>,
    ) -> Vec<ResultReceiver> {
        let receivers = if receivers.is_empty() {
            let by_name = callee
                .as_ref()
                .is_some_and(|parsed| matches!(parsed.segments.as_slice(), [segment] if segment.text == "randomize"));
            by_name
                .then(|| self.own_object(scope))
                .flatten()
                .map(|value| {
                    vec![ResultReceiver {
                        value: Some(value),
                        qualifier: self.in_generic_class(scope).then(HandlePath::default),
                        ..ResultReceiver::default()
                    }]
                })
                .unwrap_or_default()
        } else {
            match callee
                .and_then(Self::own_super)
                .and_then(|_| self.own_object(scope))
            {
                // `super` randomizes the object of the class, not of its base.
                Some(value) => receivers
                    .into_iter()
                    .map(|receiver| ResultReceiver {
                        value: Some(value.clone()),
                        ..receiver
                    })
                    .collect(),
                None => receivers,
            }
        };
        self.module_result_receivers(receivers, scope)
    }

    /// The object of the class whose method `scope` is in, which a method
    /// that is not static reads as `this` (IEEE 1800 §8.10, §8.11).
    fn own_object(&self, scope: ScopeId) -> Option<Cursor> {
        let method = self.method_of_class(scope)?;
        (!self.is_static_member(method)).then(|| Cursor::Scope(self.symbols[method].scope, None))
    }

    /// Whether the callee of a call is `super` and the method alone.
    fn own_super(callee: &Path) -> Option<()> {
        matches!(callee.segments.as_slice(), [base, _] if base.keyword == Some("super"))
            .then_some(())
            .filter(|_| callee.links.first() == Some(&Link::Member))
    }

    /// Each name of the identifier list of an inline constraint is a member
    /// of the class of the object randomized (IEEE 1800 §18.7.1): one no
    /// class of the object declares is reported in the list.
    fn check_constraint_list(
        &mut self,
        file: FileId,
        listed: Option<&[(SyntaxNode, String)]>,
        receivers: &[ResultReceiver],
    ) {
        let Some(listed) = listed else {
            return;
        };
        let classes: Vec<ElementId> = receivers
            .iter()
            .filter_map(|receiver| self.object_class(receiver).map(|(class, _)| class))
            .collect();
        let [class, ..] = classes.as_slice() else {
            return;
        };
        let class = self.elements[*class].name.clone();
        let written: Vec<&str> = listed.iter().map(|(_, name)| name.as_str()).collect();
        let text = format!("with ({})", written.join(", "));
        for (node, name) in listed {
            if classes
                .iter()
                .any(|&element| self.tables().class_member(element, name).is_some())
            {
                continue;
            }
            self.error(
                file,
                node.text_range(),
                format!(
                    "`{name}` is not declared in class `{class}`: the identifier list of an inline constraint names the members of the class of the object that are searched in it ({text}, §18.7.1)"
                ),
            );
        }
    }

    /// Advance every instance or specialization through the same source
    /// selections. Record one reference per name, preserving its site order.
    fn read_result_steps(
        &mut self,
        scope: ScopeId,
        file: FileId,
        mut receivers: Vec<ResultReceiver>,
        tail: ResultTail,
    ) -> (Option<Target>, Vec<ResultReceiver>) {
        let ResultTail {
            mut text,
            steps,
            path_node,
            dotted,
        } = tail;
        let mut steps = steps.into_iter();
        let mut target = None;
        let mut index = 0;
        while let Some(step) = steps.next() {
            if let Some(paren) = &step.parenthesized {
                text.clone_from(paren);
            }
            text.push_str(&step.written);
            let name = &step.segment.node;
            if let Some((filter, iterator)) = &step.filter {
                self.walk_array_predicate(
                    scope,
                    file,
                    filter.clone(),
                    iterator.clone(),
                    receivers.clone(),
                    step.selects.indices,
                );
            }
            // The names of an inline constraint are read in the object the
            // call randomizes, which is the receiver of this step.
            if let Some(filter) = &step.constraint {
                self.walk_inline_constraint(
                    scope,
                    file,
                    filter.clone(),
                    receivers.clone(),
                    step.selects.clone(),
                );
            }
            // The wildcard pass needs only lexical uses in the receiver,
            // arguments, selects and iterator predicate.
            if self.wildcard_uses.is_some() {
                continue;
            }
            let sites = if step.selects.iterator_index(&step.segment.text).is_some() {
                // `(item).index` is the same built-in reference as
                // `item.index`. Keep the array receivers for the next step,
                // whose selects describe the key rather than the element.
                target = Some(Target::Builtin);
                Vec::new()
            } else {
                self.step_result_receivers(&mut receivers, &step, scope, file, &text);
                let sites: Vec<_> = receivers
                    .iter()
                    .filter_map(|receiver| receiver.site)
                    .collect();
                target = if let Some(first) = sites.first() {
                    first.target
                } else {
                    receivers
                        .iter()
                        .filter_map(|receiver| receiver.value.as_ref())
                        .find_map(result_target)
                };
                sites
            };
            // The names of a dotted path itself add no reference: the
            // ordinary walk recorded the path as one. A chain after them
            // records each of its names, as a chain does.
            if (path_node.is_none() || steps.len() == 0 || dotted > 0) && index >= dotted {
                self.references.push(Reference {
                    node: path_node.clone().unwrap_or_else(|| name.clone()),
                    scope,
                    file,
                    target,
                    instance: sites.first().and_then(|first| first.descended),
                    sites,
                });
            }
            // The arguments of the `randomize` built into every object name
            // variables of the object (§18.11): a read in each specialization
            // reports each problem once. A method of a class named
            // `randomize` has its arguments read where the call is written.
            if step.segment.text == "randomize" {
                if let Some(arguments) = &step.arguments {
                    let replay = receivers
                        .iter()
                        .any(|receiver| receiver.enclosing.is_some());
                    let at = Use::at(file, name);
                    match self.randomized.get(&at) {
                        Some(randomized) if !randomized.held => self.object_randomize_arguments(
                            scope,
                            file,
                            arguments,
                            randomized.class,
                            &text,
                            replay,
                        ),
                        // A read held for the specializations of a generic
                        // class reads them in each.
                        Some(_) => {}
                        None if self.dependent_members.contains_key(&at) => {}
                        None => self.walk(scope, file, arguments),
                    }
                }
            }
            if let Some(member) = self.dependent_members.get_mut(&Use::at(file, name)) {
                member.arguments = step.arguments;
                if steps.len() > 0 {
                    member.tail = Some(ResultTail {
                        text,
                        steps: steps.collect(),
                        path_node,
                        dotted: dotted.saturating_sub(index + 1),
                    });
                }
                return (target, receivers);
            }
            if let Some(arguments) = step.arguments {
                self.named_arguments(
                    scope,
                    file,
                    &arguments,
                    &Callees::from_receivers(&receivers),
                );
            }
            index += 1;
        }
        (target, receivers)
    }

    /// A failed lookup shared by a subset of the upward call sites names
    /// just those instances. Identical diagnostics are reported together.
    fn step_result_receivers(
        &mut self,
        receivers: &mut [ResultReceiver],
        step: &ResultStep,
        scope: ScopeId,
        file: FileId,
        text: &str,
    ) {
        let multiple_sites = receivers.len() > 1 && receivers[0].site.is_some();
        let mut failures: Vec<(super::Diagnostic, Vec<InstanceId>)> = Vec::new();
        for receiver in receivers.iter_mut() {
            let before = self.diagnostics.len();
            let recorded = self.virtual_components.borrow().len();
            self.select_result_member(receiver, step, scope, file, text);
            if let Some(site) = receiver.site {
                self.read_components_in(recorded, &[site.instance]);
            }
            if let Some(site) = &mut receiver.site {
                site.target = receiver.value.as_ref().and_then(result_target);
                if multiple_sites {
                    for diagnostic in self.diagnostics.drain(before..) {
                        if let Some((_, sites)) =
                            failures.iter_mut().find(|(seen, _)| *seen == diagnostic)
                        {
                            sites.push(site.instance);
                        } else {
                            failures.push((diagnostic, vec![site.instance]));
                        }
                    }
                }
            }
        }
        for (problem, sites) in failures {
            let mut message = problem.message;
            if sites.len() < receivers.len() {
                message.push(' ');
                message.push_str(&self.among(&sites));
            }
            self.error(file, problem.range, message);
        }
    }

    fn select_result_member(
        &mut self,
        receiver: &mut ResultReceiver,
        step: &ResultStep,
        scope: ScopeId,
        file: FileId,
        text: &str,
    ) {
        let Some(value) = receiver.value.take() else {
            return;
        };
        let bindings = &receiver.bindings;
        let segment = &step.segment;
        let is_call = step.call;
        let symbol = match value {
            Cursor::Member(symbol) | Cursor::Symbol(symbol) => Some(symbol),
            _ => None,
        };
        // The name of a type is no object, as after any other dotted name:
        // `make().T.x` reads no field through the typedef `T`.
        if let Some(previous) = receiver.previous.take() {
            if self.wildcard_uses.is_none()
                && self.member_after_type(&value, &previous, segment, file, text, scope, bindings)
            {
                return;
            }
        }
        if let Some(symbol) = symbol {
            if self.defer_result_member(symbol, receiver, step, scope, file, text) {
                return;
            }
        }
        receiver.previous = Some(segment.clone());
        let cast = receiver.cast.take();
        let mut selected_type = None;
        let next = if let Some(dimension) = step.selects.index_dimension {
            let ty = selected_type.insert(if let Some(cast) = &cast {
                cast.ty.named().map_or_else(ValueMembers::default, |ty| {
                    self.cast_type_members(ty, bindings, Some(dimension))
                })
            } else if let Some(array) = symbol {
                self.value_members(
                    array,
                    bindings,
                    Some(dimension),
                    receiver.site.map(|site| site.instance),
                )
            } else {
                // A built-in receiver supplies no declared key type.
                return;
            });
            match self.value_member(ty, &segment.text, is_call, step.selects.indices) {
                Ok(cursor) if !ty.bits_selected(&step.selects.ranges) => Some(cursor),
                Ok(_) | Err(_) => {
                    self.error(
                        file,
                        segment.node.text_range(),
                        format!(
                            "the iterator index has no member `{}` ({text})",
                            segment.text
                        ),
                    );
                    None
                }
            }
        } else if let Some(cast) = cast {
            if matches!(cast.ty, CastType::PackedVector) {
                let expression = step.expression_range.map_or(text, |range| {
                    iapyx_syntax::text::slice(self.files[file].parse.source(), range)
                });
                self.error(
                    file,
                    segment.node.text_range(),
                    cast.missing_member(&segment.text, expression),
                );
                return;
            }
            let ty =
                selected_type.insert(cast.ty.named().map_or_else(ValueMembers::default, |ty| {
                    self.cast_type_members(ty, bindings, None)
                }));
            self.cast_member(&cast, ty, step, file, text, scope)
        } else if let Some(function) = symbol.filter(|&id| self.is_subprogram(id)) {
            // A method can omit its argument list (IEEE 1800 A.8.1).
            self.returned_member(
                function,
                segment,
                file,
                text,
                is_call,
                &step.selects,
                scope,
                bindings,
            )
        } else {
            self.step_member(
                value.clone(),
                segment,
                file,
                text,
                is_call,
                &step.selects,
                bindings,
                scope,
                receiver.site.map(|site| site.instance),
            )
        };
        receiver.value = match next {
            // A member read after `this` or `super`, in parentheses, is a
            // member of the object they name (§8.11, §8.15).
            Some(Cursor::Symbol(symbol)) if matches!(value, Cursor::Scope(..)) => {
                Some(Cursor::Member(symbol))
            }
            next => next,
        };
        let Some(Cursor::Member(member)) = receiver.value else {
            return;
        };
        let given = if let Some(ty) = selected_type {
            receiver.qualifier = Some(HandlePath {
                arguments: ty.bindings.clone(),
                handles: Vec::new(),
            });
            ty.bindings
        } else {
            if let Some(path) = &mut receiver.qualifier {
                path.handles.extend(symbol);
            }
            self.type_bindings(&value, bindings, receiver.site.map(|site| site.instance))
        };
        if let Some(enclosing) = &receiver.enclosing {
            if let Some(problem) = self.specialized_visibility(
                member,
                scope,
                file,
                &segment.node,
                text,
                &given,
                enclosing,
            ) {
                self.error(file, segment.node.text_range(), problem);
            }
        } else {
            self.check_member_access(member, scope, file, &segment.node, text, || {
                let path = receiver.qualifier.clone().unwrap_or_else(|| HandlePath {
                    handles: symbol.into_iter().collect(),
                    arguments: bindings.clone(),
                });
                Some(MemberPrefix::Handles(path))
            });
        }
        receiver.bindings = given;
    }

    /// If the receiver or its return type depends on a class parameter, save
    /// the member and its receiver path until the lexical specialization is known.
    fn defer_result_member(
        &mut self,
        symbol: SymbolId,
        receiver: &ResultReceiver,
        step: &ResultStep,
        scope: ScopeId,
        file: FileId,
        text: &str,
    ) -> bool {
        if receiver.enclosing.is_some() {
            return false;
        }
        let cast_type = receiver.cast.as_ref().and_then(|cast| cast.ty.named());
        let array_type = cast_type.or_else(|| self.named_types.get(&symbol));
        let key_type = self.selected_key_type(symbol, &step.selects);
        let parameters_read = |bindings: &[(SymbolId, ClassArgument)], scope| {
            array_type
                .into_iter()
                .chain(key_type)
                .flat_map(|ty| self.type_parameters_read(ty, bindings, scope))
                .collect::<Vec<_>>()
        };
        let mut parameters = parameters_read(&receiver.bindings, scope);
        let mut qualified = None;
        let site = receiver.site.map(|site| site.instance);
        if let Some((value, declaration, key)) = self.matched_key_type(symbol, &step.selects, site)
        {
            // The parameters of the class declaring the matched array, read
            // through the handle it was matched through, if one forwards them.
            if let Some(path) = &value.qualifier {
                let owner = self.symbols[declaration].scope;
                parameters = self.type_parameters_read(key, &[], owner);
                qualified = Some(path.clone());
            } else {
                let key = self.substitute_type(key, &value.bindings, 0, Substitution::Forwarding);
                parameters = self.type_parameters_read(&key, &receiver.bindings, scope);
            }
        } else if let Some(path) = &receiver.qualifier {
            let types = array_type.into_iter().chain(key_type);
            if self.forwards_parameters(symbol, types, path, scope) {
                parameters = parameters_read(&[], self.symbols[symbol].scope);
                qualified = Some(path.clone());
            }
        }
        if parameters.is_empty() {
            return false;
        }
        let declaration = &self.symbols[symbol];
        let (owner, what) = if let Some(cast) = &receiver.cast {
            (cast.text.clone(), format!("a cast to {}", cast.written))
        } else if self.is_subprogram(symbol) {
            (
                format!("{}()", declaration.name),
                "the result of a function call".to_owned(),
            )
        } else {
            (
                declaration.name.clone(),
                declaration.kind.as_str().to_owned(),
            )
        };
        let segment = &step.segment;
        self.dependent_members.insert(
            Use::at(file, &segment.node),
            DependentMember {
                range: segment.node.text_range(),
                scope,
                file,
                node: segment.node.clone(),
                handle: symbol,
                cast_type: cast_type.cloned(),
                qualifier: qualified,
                name: segment.text.clone(),
                owner,
                what,
                call: step.call,
                selects: step.selects.clone(),
                arguments: None,
                tail: None,
                text: text.to_owned(),
                parameters,
                constraint: None,
            },
        );
        true
    }

    /// The declared type of the associative key `selects` reads. A member
    /// reached through it depends on the parameters this type names, which
    /// the type of the array's elements need not.
    fn selected_key_type(&self, symbol: SymbolId, selects: &ReceiverSelects) -> Option<&TypeRef> {
        selects
            .index_dimension
            .and_then(|dimension| self.declared_index_key(symbol, dimension))
    }

    /// The key `selects` reads of an array a pattern variable holds. The
    /// variable has no dimensions of its own: they are those of the
    /// declaration it matched, after the selects written in the match.
    fn matched_key_type(
        &self,
        symbol: SymbolId,
        selects: &ReceiverSelects,
        site: Option<InstanceId>,
    ) -> Option<(&PatternValue, SymbolId, &TypeRef)> {
        let dimension = selects.index_dimension?;
        let value = self.pattern_values.get(&symbol)?.as_ref()?.at(site)?;
        let (declaration, _) = self.pattern_declaration(value, &[])?;
        let key = self.declared_index_key(declaration, dimension + value.selects.indices)?;
        Some((value, declaration, key))
    }

    /// Whether the types `declared` of `symbol` read a type parameter that
    /// the handles of `path` give from one of the class `scope` is in. A
    /// handle declared `G#(U)` must be read in the caller's specialization.
    /// `G#(Item)` already supplies a concrete type, even in an unused
    /// generic class.
    fn forwards_parameters<'a>(
        &'a self,
        symbol: SymbolId,
        declared: impl IntoIterator<Item = &'a TypeRef>,
        path: &'a HandlePath,
        scope: ScopeId,
    ) -> bool {
        let owner = self.symbols[symbol].scope;
        declared
            .into_iter()
            .any(|ty| !self.type_parameters_read(ty, &[], owner).is_empty())
            && self.path_forwards_type(path, scope)
    }

    fn path_forwards_type(&self, path: &HandlePath, scope: ScopeId) -> bool {
        let types = path
            .handles
            .iter()
            .filter_map(|id| self.named_types.get(id))
            .chain(path.arguments.iter().filter_map(|(_, arg)| arg.as_type()));
        self.uses_type_parameter(types, scope)
    }

    /// Whether a handle or scope qualifier forwards a lexical type parameter,
    /// including inside the arguments of a class named through a typedef.
    fn uses_type_parameter<'a>(
        &'a self,
        types: impl Iterator<Item = &'a TypeRef>,
        scope: ScopeId,
    ) -> bool {
        let mut types: Vec<_> = types.collect();
        let mut aliases = BTreeSet::new();
        while let Some(reference) = types.pop() {
            if !self.type_parameters_read(reference, &[], scope).is_empty() {
                return true;
            }
            if let Some(alias) = reference.symbol().filter(|&symbol| {
                matches!(self.symbols[symbol].kind, SymbolKind::Typedef { .. })
                    && aliases.insert(symbol)
            }) {
                types.extend(self.named_types.get(&alias));
            }
            types.extend(
                reference
                    .arguments
                    .iter()
                    .filter_map(|(_, arg)| arg.as_type()),
            );
        }
        false
    }

    /// The member `segment` of the value a call of `subprogram` returns
    /// (IEEE 1800 §13.4.1): the result of a function has the type its
    /// header declares, and its members are read as those of a value of the
    /// type are. A task returns no value (§13.3), nor does a function
    /// declared `void`. A range select of the bits of the result leaves a
    /// vector, which has no member (§11.5.1).
    #[allow(clippy::too_many_arguments)]
    fn returned_member(
        &mut self,
        subprogram: SymbolId,
        segment: &Segment,
        file: FileId,
        text: &str,
        is_call: bool,
        selects: &ReceiverSelects,
        written_in: ScopeId,
        bindings: &ClassBindings,
    ) -> Option<Cursor> {
        let called = format!("{}()", self.symbols[subprogram].name);
        let name = &segment.text;
        let task = self.symbols[subprogram].kind == SymbolKind::Task;
        let declared = self.return_type(subprogram);
        if task || declared.void {
            let what = if task {
                "is a call of a task, which"
            } else {
                "is declared `void`, which"
            };
            self.error(
                file,
                segment.node.text_range(),
                format!(
                    "`{called}` {what} returns no value, so it has no member `{name}` ({text})"
                ),
            );
            return None;
        }
        // A type the header names that resolved to none is reported at its
        // name; what members the result has is not known here.
        let names_type = self.symbols[subprogram]
            .node
            .child_node(DATA_TYPE)
            .is_some_and(|data_type| data_type.child_node(PATH_EXPR).is_some());
        if names_type && !self.named_types.contains_key(&subprogram) {
            return None;
        }
        let ty = self.value_members(subprogram, bindings, None, None);
        if ty.bits_selected(&selects.ranges) {
            let typed = self.enum_type_written(ty.scope).unwrap_or(declared.written);
            self.range_select_member(&selects.written, &typed, segment, file, text);
            return None;
        }
        let members = match self.value_member(&ty, name, is_call, selects.indices) {
            Ok(cursor) => {
                self.check_virtual_component(
                    &ty,
                    name,
                    selects.indices,
                    (written_in, file),
                    &segment.node,
                    text,
                );
                self.check_state_write(&cursor, file, &segment.node, text);
                self.note_randomized(&cursor, segment, file, ty.scope, false);
                return Some(cursor);
            }
            Err(members) => members,
        };
        let message = if let Some(message) =
            self.virtual_interface_problem(&ty, selects.indices, name, &called, text)
        {
            message
        } else if let Some(enumeration) =
            members.filter(|&members| self.scopes[members].kind == ScopeKind::Enum)
        {
            let guidance =
                self.enum_literal_guidance(enumeration, name, &segment.node, file, written_in);
            format!(
                "`{called}` returns a value of {} and has no member `{name}`: {guidance} ({text})",
                self.enum_type_name(enumeration)
            )
        } else {
            format!(
                "`{called}` returns {}, which has no member `{name}` ({text})",
                declared.written
            )
        };
        self.error(file, segment.node.text_range(), message);
        None
    }

    fn is_subprogram(&self, id: SymbolId) -> bool {
        matches!(
            self.symbols[id].kind,
            SymbolKind::Function | SymbolKind::Task
        )
    }

    /// A cast names the type itself, including any specialization or array dimensions.
    fn cast_type_members(
        &self,
        ty: &TypeRef,
        enclosing: &ClassBindings,
        index_dimension: Option<usize>,
    ) -> ValueMembers {
        let shape = self.substituted(ty, enclosing, 0).shape;
        if let Some(dimension) = index_dimension {
            return self.index_members(shape.unpacked, dimension, enclosing);
        }
        let (scope, bindings) = self.denoted(ty, enclosing).unzip();
        ValueMembers {
            copied: false,
            written: self.written_type(scope, ty, enclosing),
            declaration: ty.symbol(),
            virtual_interface: ty
                .symbol()
                .and_then(|symbol| self.virtual_interface_of(symbol))
                .cloned(),
            scope,
            bindings: bindings.unwrap_or_default(),
            packed_rank: shape.packed.len(),
            unpacked_rank: shape.unpacked.len(),
        }
    }

    /// The member `segment` of the value a cast produces (IEEE 1800 §6.24):
    /// a value of the type the cast names, whose members are read as those
    /// of a value of the type are. A built-in type and a size have no
    /// member a name reads.
    fn cast_member(
        &mut self,
        cast: &CastValue,
        ty: &ValueMembers,
        step: &ResultStep,
        file: FileId,
        text: &str,
        written_in: ScopeId,
    ) -> Option<Cursor> {
        let segment = &step.segment;
        let name = &segment.text;
        let receiver_indices = step.selects.indices;
        let members = match self.value_member(ty, name, step.call, receiver_indices) {
            Ok(cursor) => {
                self.check_virtual_component(
                    ty,
                    name,
                    receiver_indices,
                    (written_in, file),
                    &segment.node,
                    text,
                );
                self.check_state_write(&cursor, file, &segment.node, text);
                return Some(cursor);
            }
            Err(members) => members,
        };
        let message = if let Some(enumeration) =
            members.filter(|&members| self.scopes[members].kind == ScopeKind::Enum)
        {
            let guidance =
                self.enum_literal_guidance(enumeration, name, &segment.node, file, written_in);
            format!(
                "`{}` casts to a value of {} and has no member `{name}`: {guidance} ({text})",
                cast.text,
                self.enum_type_name(enumeration)
            )
        } else {
            cast.missing_member(name, text)
        };
        self.error(file, segment.node.text_range(), message);
        None
    }

    /// The return type the header of `function` writes before its name (IEEE
    /// 1800 A.2.7), for a diagnostic: whether it is `void`, and how the
    /// type is written. A header that writes none returns the implicit
    /// one-bit type. The lifetime the header writes (§13.4.1) is that of
    /// the function's variables, not of its result, and is left out.
    fn return_type(&self, function: SymbolId) -> ReturnType {
        let elements: Vec<SyntaxElement> = self.symbols[function]
            .node
            .children_with_tokens()
            .filter(|element| !element.is_trivia())
            .skip_while(|element| element.kind() != KW_function)
            .skip(1)
            .take_while(|element| element.kind() != NAME)
            .filter(|element| !element.kind().is_lifetime())
            .collect();
        let data_type = elements.iter().find_map(|element| match element {
            SyntaxElement::Node(node) if node.kind() == DATA_TYPE => Some(node),
            _ => None,
        });
        let written = match data_type.map(|node| (node, node.children().next())) {
            Some((_, Some(aggregate))) if aggregate.kind() == STRUCT_DECL => {
                "a struct written in place".to_owned()
            }
            Some((_, Some(aggregate))) if aggregate.kind() == UNION_DECL => {
                "a union written in place".to_owned()
            }
            Some((_, Some(aggregate))) if aggregate.kind() == ENUM_DECL => {
                "an enum type written in place".to_owned()
            }
            Some((node, _)) => self
                .named_types
                .get(&function)
                .and_then(|reference| self.spelled_type(reference))
                .map_or_else(
                    || format!("`{}`", compact(node)),
                    |name| format!("`{name}`"),
                ),
            None if elements.is_empty() => "a one-bit value".to_owned(),
            None => {
                let written: String = elements
                    .iter()
                    .map(|element| match element {
                        SyntaxElement::Node(node) => compact(node),
                        SyntaxElement::Token(token) => token.text().to_owned(),
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                format!("`{written}`")
            }
        };
        ReturnType {
            void: elements.iter().any(|element| element.kind() == KW_void),
            written,
        }
    }

    /// `the enum type `E``, or `an enum type` for one written in place.
    fn enum_type_name(&self, enumeration: ScopeId) -> String {
        self.scopes[enumeration]
            .owner
            .filter(|&id| matches!(self.symbols[id].kind, SymbolKind::Typedef { .. }))
            .map_or_else(
                || "an enum type".to_owned(),
                |id| format!("the enum type `{}`", self.symbols[id].name),
            )
    }

    /// A constructor declared `local` is called in its class alone, and one
    /// declared `protected` there and in a class derived from it (IEEE 1800
    /// §8.18). `new` and `new(...)` without a class name construct an object
    /// of the class its context names (§8.7): the variable whose declaration
    /// it initializes, or the value it is assigned to, through a handle's
    /// member and an element of an array. An object of a class that is
    /// abstract is not constructed, wherever the `new` is written (§8.21,
    /// §8.26.5); its constructor's access is then not read. A `new[...]`
    /// that allocates an array and a shallow copy `new handle` (§8.12) call
    /// no constructor. The check reads a `new` directly in the initializer
    /// or the assigned expression. A context that names no class, the
    /// return type of a function and an argument of a call, is not read.
    fn check_new(&mut self, scope: ScopeId, file: FileId, context: &SyntaxNode) {
        if self.wildcard_uses.is_some() {
            return;
        }
        let Some(expression) = context.child_node(EXPR) else {
            return;
        };
        let Some(allocated) = expression.child_node(NEW_EXPR) else {
            return;
        };
        let Some(new) = allocated
            .first_token()
            .filter(|token| token.kind() == KW_new)
        else {
            return;
        };
        if allocated.child_node(SELECT).is_some() || allocated.child_node(EXPR).is_some() {
            return;
        }
        // A path whose names are held for the specializations of a generic
        // class names a declaration in each of them: the `new` is read
        // once they do.
        let assigned = context
            .child_node(LVALUE)
            .and_then(|lvalue| lvalue.child_node(PATH_EXPR))
            .and_then(|path| path::parse(&path).segments.pop())
            .map(|last| Use::at(file, &last.node));
        if assigned.is_some_and(|last| self.held_ending_at(&last).is_some()) {
            self.held_news.push((scope, file, context.clone()));
            return;
        }
        let read_in = self.enclosing_classes(scope, file, &allocated);
        let mut deferred = Vec::new();
        let mut hidden = BTreeSet::new();
        let targets = self.new_targets(scope, file, context);
        self.note_constructors(scope, file, context, &allocated, &targets);
        for (declared, bindings) in targets {
            let Some(reference) = self.named_types.get(&declared) else {
                continue;
            };
            // A type parameter of the enclosing class is known only once
            // the specializations used by the design are known (§8.25).
            let reader = if self
                .type_parameters_read(reference, &bindings, scope)
                .is_empty()
            {
                // The class is known here, and an abstract one is not
                // constructed.
                if let Some(class) = self.abstract_class_denoted(reference, &bindings) {
                    self.error(
                        file,
                        new.text_range(),
                        self.constructed_abstract(
                            class,
                            "new",
                            &Self::context_text(context),
                            false,
                        ),
                    );
                    continue;
                }
                let Some((class, qualifier, _)) = self.hidden_constructor_of(declared, &bindings)
                else {
                    continue;
                };
                let Some(&reader) = read_in.iter().find(|&&reader| {
                    reader == class
                        || (qualifier == "protected" && self.derives_from(reader, class))
                }) else {
                    hidden.insert((class, qualifier));
                    continue;
                };
                if !self.in_generic_class(self.elements[class].scope) {
                    continue;
                }
                // The reader may hold the constructor for one specialization only.
                self.elements[reader].scope
            } else {
                scope
            };
            deferred.push(ConstructorTarget {
                declared,
                bindings,
                reader,
            });
        }
        for (class, qualifier) in hidden {
            self.error(
                file,
                new.text_range(),
                self.hidden_constructor(scope, &Self::context_text(context), class, qualifier),
            );
        }
        if !deferred.is_empty() {
            self.dependent_news.insert(
                Use::at(file, &allocated),
                DependentNew {
                    range: new.text_range(),
                    scope,
                    file,
                    allocated,
                    targets: deferred,
                    text: Self::context_text(context),
                },
            );
        }
    }

    /// Marks the name `context` assigns a `new` to, before it is resolved:
    /// only such a name records what it denotes in each instance.
    fn note_constructed(&mut self, file: FileId, context: &SyntaxNode) {
        let constructs = context
            .child_node(EXPR)
            .is_some_and(|expression| expression.child_node(NEW_EXPR).is_some());
        if !constructs {
            return;
        }
        if let Some(last) = context
            .child_node(LVALUE)
            .and_then(|lvalue| lvalue.child_node(PATH_EXPR))
            .and_then(|path| path::parse(&path).segments.pop())
        {
            self.instance_bindings
                .entry(Use::at(file, &last.node))
                .or_default();
        }
    }

    /// Notes that the name at `at` denotes `symbol` in `instance`, its class
    /// taking `bindings` there, when a `new` is assigned to it.
    fn bind_in_instance(
        &mut self,
        at: Use,
        instance: InstanceId,
        symbol: SymbolId,
        bindings: &ClassBindings,
    ) {
        let Some(instances) = self.instance_bindings.get_mut(&at) else {
            return;
        };
        let seen = instances.entry(instance).or_default();
        let target = (symbol, bindings.clone());
        if !seen.contains(&target) {
            seen.push(target);
        }
    }

    /// Records the constructors the `new` at `allocated` calls, for the
    /// direction of its arguments. A name that resolves to its own target in
    /// each instance calls the constructor of that target's class there.
    fn note_constructors(
        &mut self,
        scope: ScopeId,
        file: FileId,
        context: &SyntaxNode,
        allocated: &SyntaxNode,
        targets: &[(SymbolId, ClassBindings)],
    ) {
        let assigned = context
            .child_node(LVALUE)
            .and_then(|lvalue| lvalue.child_node(PATH_EXPR));
        let sites = assigned
            .as_ref()
            .and_then(|path| {
                self.references
                    .iter()
                    .rev()
                    .find(|reference| reference.node == *path)
            })
            .map_or(&[][..], |reference| &reference.sites);
        let mut found = Vec::new();
        let bound = assigned
            .as_ref()
            .and_then(|path| path::parse(path).segments.pop())
            .and_then(|last| self.instance_bindings.get(&Use::at(file, &last.node)))
            .filter(|instances| !instances.is_empty());
        let in_instances = bound.into_iter().flatten().flat_map(|(instance, seen)| {
            seen.iter()
                .map(move |(declared, bindings)| (instance, declared, bindings))
        });
        for (instance, declared, bindings) in in_instances {
            let constructor = self
                .named_types
                .get(declared)
                .and_then(|reference| self.constructor_called(reference, bindings, scope));
            found.extend(constructor.map(|constructor| (Some(*instance), constructor)));
        }
        let targets = if bound.is_some() { &[] } else { targets };
        for (declared, bindings) in targets {
            let Some(constructor) = self
                .named_types
                .get(declared)
                .and_then(|reference| self.constructor_called(reference, bindings, scope))
            else {
                continue;
            };
            if sites.is_empty() {
                found.push((None, constructor));
                continue;
            }
            found.extend(
                sites
                    .iter()
                    .filter(|site| {
                        matches!(
                            site.target,
                            Some(Target::Symbol(symbol) | Target::Member(symbol))
                                if symbol == *declared
                        )
                    })
                    .map(|site| (Some(site.instance), constructor)),
            );
        }
        if !found.is_empty() {
            self.constructors
                .entry(source_loc(file, allocated))
                .or_default()
                .extend(found);
        }
    }

    /// The constructor a `new` of the type `reference` calls, unless a type
    /// parameter still decides the class (§8.7, §8.25).
    fn constructor_called(
        &self,
        reference: &TypeRef,
        bindings: &ClassBindings,
        scope: ScopeId,
    ) -> Option<SymbolId> {
        if !self
            .type_parameters_read(reference, bindings, scope)
            .is_empty()
        {
            return None;
        }
        let (members, _) = self.denoted(reference, bindings)?;
        let class = self.scopes[members].element?;
        self.scopes[self.elements[class].scope]
            .symbols
            .get("new")
            .copied()
    }

    /// A declaration initializer has one target. An assignment path can
    /// reach a distinct declaration or specialization in each instance (§23.6).
    fn new_targets(
        &self,
        scope: ScopeId,
        file: FileId,
        context: &SyntaxNode,
    ) -> Vec<(SymbolId, ClassBindings)> {
        let declared = if context.kind() == DECL_ITEM {
            context
                .child_node(NAME)
                .and_then(|name| path::identifier(&name))
                .and_then(|name| self.scopes[scope].symbols.get(&name).copied())
        } else {
            let Some(path) = context
                .child_node(LVALUE)
                .and_then(|lvalue| lvalue.child_node(PATH_EXPR))
            else {
                return Vec::new();
            };
            if let Some(targets) = path::parse(&path)
                .segments
                .last()
                .and_then(|last| self.member_bindings.get(&Use::at(file, &last.node)))
            {
                return targets.clone();
            }
            self.references
                .iter()
                .rev()
                .find(|reference| reference.node == path)
                .and_then(|reference| match reference.target {
                    Some(Target::Symbol(symbol) | Target::Member(symbol)) => Some(symbol),
                    _ => None,
                })
        };
        declared
            .into_iter()
            .map(|symbol| (symbol, Vec::new()))
            .collect()
    }

    /// The declaration or the assignment a `new` is written in, on one line.
    fn context_text(context: &SyntaxNode) -> String {
        context
            .text()
            .trim()
            .trim_end_matches(';')
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The class whose object a `new` in the context of the declared type
    /// of `symbol` constructs, the access qualifier of
    /// that constructor and what the type parameters of the class denote
    /// there, read against `arguments` (§8.7, §8.25). `None` when no class
    /// is named, or its constructor is not declared `local` or `protected`.
    fn hidden_constructor_of(
        &self,
        symbol: SymbolId,
        arguments: &ClassBindings,
    ) -> Option<(ElementId, &'static str, ClassBindings)> {
        let reference = self.named_types.get(&symbol)?;
        let (members, given) = self.denoted(reference, arguments)?;
        if self.scopes[members].kind != ScopeKind::Class {
            return None;
        }
        let class = self.scopes[members].element?;
        let constructor = *self.scopes[self.elements[class].scope].symbols.get("new")?;
        let qualifier = self.member_qualifiers.get(&constructor)?.visibility?;
        Some((class, qualifier, given))
    }

    /// The class `reference` denotes whose object shall not be constructed:
    /// a `virtual` class, which is abstract (IEEE 1800 §8.21), or an
    /// `interface class` (§8.26.5). `None` for any other type.
    fn abstract_class_denoted(
        &self,
        reference: &TypeRef,
        arguments: &ClassBindings,
    ) -> Option<ElementId> {
        let (members, _) = self.denoted(reference, arguments)?;
        if self.scopes[members].kind != ScopeKind::Class {
            return None;
        }
        self.scopes[members]
            .element
            .filter(|&class| self.is_abstract(class))
    }

    /// Whether an object of the class shall not be constructed: a `virtual`
    /// class is abstract (IEEE 1800 §8.21), and so is an `interface class`
    /// (§8.26.5).
    fn is_abstract(&self, class: ElementId) -> bool {
        self.elements[class].interface_class
            || ClassDecl::cast(self.elements[class].node.clone())
                .is_some_and(|class| class.is_virtual())
    }

    /// The diagnostic of `written`, written in `text`, that constructs an
    /// object of the abstract `class` (IEEE 1800 §8.21, §8.26.5). A typed
    /// constructor call cites §8.8.
    fn constructed_abstract(
        &self,
        class: ElementId,
        written: &str,
        text: &str,
        typed: bool,
    ) -> String {
        let name = &self.elements[class].name;
        let call = if typed { ", §8.8" } else { "" };
        if self.elements[class].interface_class {
            format!(
                "`{written}` constructs an object of the interface class `{name}`; an object of an interface class shall not be constructed (§8.26.5{call}) ({text})"
            )
        } else {
            format!(
                "`{written}` constructs an object of the virtual class `{name}`; an object of an abstract class shall not be constructed directly, and its constructor is called only through the constructor of a class derived from it that is not virtual (§8.21{call}) ({text})"
            )
        }
    }

    /// The diagnostic of a `new` written outside the classes that may call
    /// the constructor of `class`, which is declared `qualifier` (§8.18).
    fn hidden_constructor(
        &self,
        scope: ScopeId,
        text: &str,
        class: ElementId,
        qualifier: &str,
    ) -> String {
        let owner = &self.elements[class].name;
        let written = self.where_written(scope);
        format!(
            "`new` is `{qualifier}` in the class `{owner}`, so it is called {}, and this `new` is written in {written} ({text})",
            Self::readers(qualifier)
        )
    }

    /// Where a member declared `local`, or one declared `protected`, may be
    /// read (§8.18).
    fn readers(qualifier: &str) -> &'static str {
        if qualifier == "local" {
            "in that class alone"
        } else {
            "in that class and in a class derived from it"
        }
    }

    /// Whether one of the classes `read_in` is `owner` or, for a member
    /// declared `protected`, is derived from it (§8.18).
    fn may_read(&self, read_in: &[ElementId], owner: ElementId, qualifier: &str) -> bool {
        read_in.iter().any(|&class| {
            class == owner || (qualifier == "protected" && self.derives_from(class, owner))
        })
    }

    /// The diagnostic of the member `symbol`, which the class `owner`
    /// declares `qualifier`, read by a name written in `scope` outside the
    /// classes that may read it (§8.18).
    fn hidden_member(
        &self,
        symbol: SymbolId,
        owner: ElementId,
        scope: ScopeId,
        text: &str,
    ) -> String {
        let member = &self.symbols[symbol].name;
        let owner_name = &self.elements[owner].name;
        let qualifier = self
            .member_qualifiers
            .get(&symbol)
            .and_then(|qualifiers| qualifiers.visibility)
            .unwrap_or_default();
        let written = self.where_written(scope);
        format!(
            "`{member}` is `{qualifier}` in the class `{owner_name}`, so it is read {}, and this name is written in {written} ({text})",
            Self::readers(qualifier)
        )
    }

    /// A coverpoint of a covergroup (IEEE 1800 §19.5): its expression, its
    /// guard and the expressions of its bins are read in the covergroup, so
    /// in the scope of the covergroup and those that enclose it; its bins
    /// are in a scope of their own, which no expression reads in
    /// (§19.5.1.2). The name a bin's selection writes alone, `bins f[] = cp
    /// with (...)`, is the coverpoint's own and no other, and `item` in a
    /// `with` filter is the candidate value (§19.5.1.1).
    fn resolve_coverpoint(&mut self, scope: ScopeId, file: FileId, node: &SyntaxNode) {
        for child in node.children() {
            match child.kind() {
                NAME | BINS_DECL => {}
                COVERAGE_OPTION => {
                    self.coverage_option(scope, file, &child, node.clone(), ScopeKind::Coverpoint)
                }
                _ => self.walk(scope, file, &child),
            }
        }
        self.in_bins = self
            .coverage_owner
            .get(&(file, node.text_range().start))
            .copied();
        for bins in node.child_nodes(BINS_DECL) {
            self.resolve_bins(scope, file, &bins, self.in_bins);
        }
        self.in_bins = None;
    }

    /// A cross of a covergroup (IEEE 1800 §19.6): each item of its list
    /// names a coverpoint of the covergroup, or a variable visible in it,
    /// for which a coverpoint is created as if `coverpoint V ;` were
    /// written. A coverpoint of another covergroup does not take part, and
    /// neither does a cross. The guard and the expressions of the bins are
    /// read in the covergroup.
    fn resolve_cross(&mut self, scope: ScopeId, file: FileId, node: &SyntaxNode) {
        let cross = self
            .coverage_owner
            .get(&(file, node.text_range().start))
            .copied();
        let group = self.scopes[scope].name.clone().unwrap_or_default();
        for item in build::cross_items(node) {
            let Some(name) = path::identifier(&item) else {
                continue;
            };
            let listed = self.scopes[scope].coverage.get(&name).copied();
            // A coverpoint the build made for the item is not a declaration
            // of one: the item names a variable, read as any name is.
            let declared = listed.filter(|&symbol| {
                let made = &self.symbols[symbol];
                made.kind != SymbolKind::Coverpoint
                    || made.file != file
                    || made.node.text_range() != item.text_range()
            });
            if let Some(uses) = &mut self.wildcard_uses {
                if declared.is_none() {
                    let parsed = path::Path {
                        segments: vec![path::Segment {
                            text: name.clone(),
                            node: item.clone(),
                            system: false,
                            keyword: None,
                            selects: Vec::new(),
                            assignment: None,
                        }],
                        links: Vec::new(),
                    };
                    uses.extend(Self::lexical_path_use(self.unit, scope, file, &parsed));
                }
                continue;
            }
            let found = match declared {
                Some(symbol) if self.symbols[symbol].kind == SymbolKind::Cross => {
                    self.error(
                        file,
                        item.text_range(),
                        format!(
                            "`{name}` is a cross of covergroup `{group}`; a cross lists coverpoints and variables (§19.6)"
                        ),
                    );
                    None
                }
                Some(coverpoint) => Some(coverpoint),
                None => match self.lookup(scope, &name, self.used(file, &item)) {
                    Ok(symbol)
                        if matches!(
                            self.symbols[symbol].kind,
                            SymbolKind::Net | SymbolKind::Var | SymbolKind::Port { .. }
                        ) =>
                    {
                        // The item stands for the coverpoint made for the
                        // variable, when the build made one.
                        listed.or(Some(symbol))
                    }
                    Ok(symbol) => {
                        let what = self.symbols[symbol].kind.as_str();
                        self.error(
                            file,
                            item.text_range(),
                            format!(
                                "`{name}` is {what}; a cross of covergroup `{group}` lists its coverpoints and variables (§19.6)"
                            ),
                        );
                        None
                    }
                    Err(Miss::NotFound) => {
                        self.error(
                            file,
                            item.text_range(),
                            format!(
                                "`{name}` is neither a coverpoint of covergroup `{group}` nor a variable visible in it: a cross lists coverpoints of its own covergroup and variables (§19.6)"
                            ),
                        );
                        None
                    }
                    Err(miss) => {
                        self.miss(file, &item, &name, miss);
                        None
                    }
                },
            };
            self.references.push(Reference {
                node: item,
                scope,
                file,
                target: found.map(Target::Symbol),
                instance: None,
                sites: Vec::new(),
            });
        }
        self.in_bins = cross;
        for child in node.children() {
            match child.kind() {
                NAME | KW_cross | BINS_DECL => {}
                COVERAGE_OPTION => {
                    self.coverage_option(scope, file, &child, node.clone(), ScopeKind::Cross)
                }
                _ => self.walk(scope, file, &child),
            }
        }
        for bins in node.child_nodes(BINS_DECL) {
            self.resolve_bins(scope, file, &bins, cross);
        }
        self.in_bins = None;
    }

    /// The expressions of the bins of a coverpoint or of a cross (IEEE 1800
    /// §19.5.1, §19.6.1) are read while `owner` is the item they belong to,
    /// so that a selection that is a name is read as naming it, and `item`
    /// in a coverpoint's `with` filter is the candidate value (§19.5.1.1).
    fn resolve_bins(
        &mut self,
        scope: ScopeId,
        file: FileId,
        bins: &SyntaxNode,
        owner: Option<SymbolId>,
    ) {
        let mut in_filter = false;
        for child in bins.children_with_tokens() {
            match child {
                SyntaxElement::Token(token) if token.kind() == KW_with => in_filter = true,
                SyntaxElement::Node(child) => match child.kind() {
                    NAME => {}
                    EXPR if in_filter => {
                        in_filter = false;
                        self.walk_filter(scope, file, &child, owner);
                    }
                    EXPR => self.walk_select(scope, file, &child, owner),
                    _ => self.walk(scope, file, &child),
                },
                _ => {}
            }
        }
    }

    /// A select expression of a bin of a cross (§19.6.1): conditions, each
    /// of which may have a `with ( ... )` filter whose expression reads the
    /// crossed values.
    fn walk_select(
        &mut self,
        scope: ScopeId,
        file: FileId,
        select: &SyntaxNode,
        owner: Option<SymbolId>,
    ) {
        let mut in_filter = false;
        for child in select.children_with_tokens() {
            match child {
                SyntaxElement::Token(token) => match token.kind() {
                    KW_with => in_filter = true,
                    RPAREN => in_filter = false,
                    _ => {}
                },
                SyntaxElement::Node(child) if in_filter && child.kind() == EXPR => {
                    in_filter = false;
                    self.walk_filter(scope, file, &child, owner);
                }
                SyntaxElement::Node(child) => self.walk_child(scope, file, select, child),
            }
        }
    }

    /// The name a bin selects, `bins f[] = cp with (...)` or
    /// `bins c = X with (...)`: it is the coverpoint, or the cross, the bin
    /// is declared in, and no other (§19.5.1.1, §19.6.1.2).
    fn coverpoint_named(
        &mut self,
        scope: ScopeId,
        file: FileId,
        written: &SyntaxNode,
        name: &str,
        owner: Option<SymbolId>,
    ) {
        let own = owner.filter(|&symbol| self.symbols[symbol].name == name);
        if let Some(uses) = &mut self.wildcard_uses {
            if own.is_none() {
                uses.extend(Self::lexical_path_use(
                    self.unit,
                    scope,
                    file,
                    &path::parse(written),
                ));
            }
            return;
        }
        match own {
            Some(symbol) => self.references.push(Reference {
                node: written.clone(),
                scope,
                file,
                target: Some(Target::Symbol(symbol)),
                instance: None,
                sites: Vec::new(),
            }),
            None => {
                let (item, rule) = match owner.map(|symbol| &self.symbols[symbol].kind) {
                    Some(SymbolKind::Cross) => ("cross", "§19.6.1.2"),
                    _ => ("coverpoint", "§19.5.1.1"),
                };
                self.error(
                    file,
                    written.text_range(),
                    format!(
                        "`{name}` is not the {item} this bin is declared in; the selection of a bin of a {item} names that {item} only ({rule})"
                    ),
                );
            }
        }
    }

    /// Reads the expression of a `with` filter. In a bin of a coverpoint,
    /// `item` is the candidate value (IEEE 1800 §19.5.1.1).
    fn walk_filter(
        &mut self,
        scope: ScopeId,
        file: FileId,
        expression: &SyntaxNode,
        coverpoint: Option<SymbolId>,
    ) {
        let before = self.coverage_filter;
        self.coverage_filter = coverpoint.map(|owner| (expression.text_range(), owner));
        self.walk(scope, file, expression);
        self.coverage_filter = before;
    }

    /// A coverage option of a covergroup, a coverpoint or a cross (IEEE
    /// 1800 §19.7, §19.10): `option` and `type_option` are built-in
    /// structures, and Tables 19-2 and 19-4 list the members each has at
    /// each level. An option specified twice for one item is an error. The
    /// value is read where the option is written.
    fn coverage_option(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        holder: SyntaxNode,
        level: ScopeKind,
    ) {
        let Some(member) = node.child_node(NAME) else {
            return;
        };
        if self.wildcard_uses.is_none() {
            let option = node
                .first_token()
                .map_or(String::new(), |token| token.text().to_owned());
            let name = identifier_key(member.text());
            let spelled = format!("{option}.{name}");
            let allowed = option_levels(&option, name);
            if allowed.is_empty() {
                let members = option_members(&option);
                self.error(
                    file,
                    member.text_range(),
                    format!(
                        "`{spelled}` names no coverage option; `{option}` has the members {members} (§19.10)"
                    ),
                );
            } else if !allowed.contains(&level) {
                let levels = allowed
                    .iter()
                    .map(|kind| format!("a {}", kind.as_str()))
                    .collect::<Vec<_>>();
                let at = match levels.as_slice() {
                    [] => String::new(),
                    [one] => one.clone(),
                    [all @ .., last] => format!("{} or {last}", all.join(", ")),
                };
                self.error(
                    file,
                    member.text_range(),
                    format!(
                        "`{spelled}` is an option of {at}, not of a {} (§19.7)",
                        level.as_str()
                    ),
                );
            } else if !self.coverage_options.insert((
                file,
                holder.text_range().start,
                spelled.clone(),
            )) {
                self.error(
                    file,
                    member.text_range(),
                    format!(
                        "`{spelled}` is specified twice for this {}; an option is specified once (§19.7)",
                        level.as_str()
                    ),
                );
            }
        }
        for expression in node.child_nodes(EXPR) {
            self.walk(scope, file, &expression);
        }
    }

    /// `binsof ( a )`, the bins of the coverpoint `a` the cross lists, or
    /// `binsof ( a.b )`, the bin `b` of that coverpoint (IEEE 1800 §19.6.1).
    fn binsof(&mut self, cross: SymbolId, scope: ScopeId, file: FileId, list: &SyntaxNode) {
        let Some(path) = list.descendants().find(|inner| inner.kind() == PATH_EXPR) else {
            return;
        };
        let parsed = path::parse(&path);
        let Some(first) = parsed.segments.first() else {
            return;
        };
        if let Some(uses) = &mut self.wildcard_uses {
            uses.extend(Self::lexical_path_use(self.unit, scope, file, &parsed));
            return;
        }
        // The argument is the coverpoint, or the coverpoint and a bin of it,
        // and nothing else: the list holds one argument, which is the path
        // alone, its white space and comments aside.
        let written = list.text().trim().to_owned();
        let whole = only_argument(list)
            .and_then(|argument| only_child(&argument))
            .and_then(|expression| only_child(&expression))
            .is_some_and(|alone| alone == path);
        if !whole || parsed.segments.len() > 2 || parsed.links.contains(&Link::Scope) {
            self.error(
                file,
                list.text_range(),
                format!(
                    "the argument of `binsof` is a coverpoint of the cross or a bin of one, `binsof(a)` or `binsof(a.b)`, not `{}` (§19.6.1)",
                    written
                        .trim_start_matches('(')
                        .trim_end_matches(')')
                        .trim()
                ),
            );
            return;
        }
        let text = parsed.text();
        let group = self.scopes[scope].name.clone().unwrap_or_default();
        let listed = build::cross_items(&self.symbols[cross].node)
            .iter()
            .any(|item| path::identifier(item).as_deref() == Some(first.text.as_str()));
        let coverpoint = if !listed {
            None
        } else {
            // An item the cross lists is a coverpoint; one made for a
            // variable the build did not see is read as that variable.
            self.scopes[scope]
                .coverage
                .get(&first.text)
                .copied()
                .or_else(|| {
                    self.lookup(scope, &first.text, self.used(file, &first.node))
                        .ok()
                        .filter(|&symbol| self.symbols[symbol].kind.is_value())
                })
        };
        let target = match coverpoint {
            None => {
                self.error(
                    file,
                    first.node.text_range(),
                    format!(
                        "`{}` is not a coverpoint cross `{}` lists; `binsof` names a coverpoint of the cross, or a bin of one ({text})",
                        first.text,
                        self.symbols[cross].name
                    ),
                );
                None
            }
            Some(coverpoint) => match parsed.segments.get(1) {
                None => Some(Target::Symbol(coverpoint)),
                Some(bin) => {
                    let found = self.symbols[coverpoint]
                        .members
                        .and_then(|bins| self.scopes[bins].symbols.get(&bin.text).copied());
                    match found {
                        Some(bin) => Some(Target::Member(bin)),
                        None => {
                            self.error(
                                file,
                                bin.node.text_range(),
                                format!(
                                    "`{}` is not a bin of coverpoint `{}` of covergroup `{group}` ({text})",
                                    bin.text,
                                    self.symbols[coverpoint].name
                                ),
                            );
                            None
                        }
                    }
                }
            },
        };
        self.references.push(Reference {
            node: path.clone(),
            scope,
            file,
            target,
            instance: None,
            sites: Vec::new(),
        });
    }

    /// The names of a `bind` directive (IEEE 1800 §23.11). Its target is a
    /// scope or instances, and the ports and the parameters of the
    /// instantiation are read from the viewpoint of the target, as if the
    /// instance were present at the very end of its scope: a name binds to
    /// what that scope declares or imports and never to a declaration of
    /// the scope the directive is written in; the declarations of `$unit`
    /// are not seen; and a wildcard import of the target is visible without
    /// the directive making it locally visible. A directive that names
    /// target instances reads its names in those instances alone; one that
    /// binds into instances of several elements reads them once in each,
    /// and reports a name that fails the same way everywhere once.
    fn resolve_bind(&mut self, scope: ScopeId, file: FileId, node: &SyntaxNode) {
        if !self.bind_allowed_in(scope) {
            if self.wildcard_uses.is_none() {
                self.error(
                    file,
                    node.text_range(),
                    "a `bind` directive shall be in a module, an interface or the compilation unit (§23.11)"
                        .to_owned(),
                );
            }
            return;
        }
        if let Some(uses) = &mut self.wildcard_uses {
            if let Some(inst) = node.child_node(INSTANTIATION) {
                uses.push((
                    Use::at(file, &inst),
                    OrderedUse::Instantiation {
                        scope,
                        node: inst,
                        bound: true,
                    },
                ));
            }
            return;
        }
        let Some(bind) = self.binds.iter().position(|bind| {
            bind.node.text_range() == node.text_range() && bind.file == file && bind.scope == scope
        }) else {
            return;
        };
        let form = self.binds[bind].form.clone();
        if matches!(form, BindForm::Unread | BindForm::Rejected) {
            return;
        }
        if let BindForm::Scope(target)
        | BindForm::Instances {
            scope: Some(target),
            ..
        } = &form
        {
            if let Some(first) = Self::bind_names(node).into_iter().next() {
                self.references.push(Reference {
                    node: first,
                    scope,
                    file,
                    target: Some(Target::Symbol(target.symbol)),
                    instance: None,
                    sites: Vec::new(),
                });
            }
        }
        if let BindForm::Instances { targets, .. } = &form {
            self.references
                .extend(targets.iter().filter_map(|target| target.reference.clone()));
        }
        let Some(instantiation) = node.child_node(INSTANTIATION) else {
            return;
        };
        self.read_bind(bind, |this, target| {
            this.check_connections(target, file, &instantiation);
            for item in instantiation
                .children()
                .filter(|item| item.kind() != PATH_EXPR)
            {
                this.walk(target, file, &item);
            }
        });
    }

    /// Reads the instantiation of the directive `bind` with `read`, once in
    /// each scope its names are read in: the scope of the target, and, for
    /// a directive that names target instances, the scope of each element
    /// it is bound into, in the instances of that element alone. Nothing
    /// is bound for a directive that no instance reads or that names no
    /// instance it can bind into, so nothing is read. What reading it in
    /// several scopes reports the same way is reported once.
    fn read_bind(&mut self, bind: usize, mut read: impl FnMut(&mut Self, ScopeId)) {
        let before = self.diagnostics.len();
        self.in_bind = InBind::Target;
        self.checker_scope = Some(self.binds[bind].scope);
        for (element, parents) in self.binds[bind].placed.clone() {
            if !parents.is_empty() {
                self.bind_sites = Some((element, parents));
                read(self, self.elements[element].scope);
            }
        }
        self.bind_sites = None;
        self.checker_scope = None;
        self.in_bind = InBind::None;
        let mut reported = Vec::new();
        for diagnostic in self.diagnostics.split_off(before) {
            if !reported.contains(&diagnostic) {
                reported.push(diagnostic);
            }
        }
        self.diagnostics.extend(reported);
    }

    /// Reads what each `bind` directive gives the parameters of the element
    /// it instantiates, before the names of the design are read. The
    /// instance a directive binds is in its target wherever the directive is
    /// written (IEEE 1800 §23.11), and a hierarchical name reaches it
    /// through the instance tree, not in source order (§23.6): a name
    /// written before the directive reads a variable of the bound instance
    /// with the type the directive gives its type parameter. The walk
    /// reaches the directive later and does not read the overrides again.
    fn check_bind_parameters(&mut self) {
        for bind in 0..self.binds.len() {
            let file = self.binds[bind].file;
            let Some(instantiation) = self.binds[bind].node.child_node(INSTANTIATION) else {
                continue;
            };
            self.read_bind(bind, |this, target| {
                if let Some((element, _)) = this.instantiated(target, file, &instantiation) {
                    this.check_instance_parameters(target, file, element, &instantiation);
                }
            });
        }
    }

    /// A module header. The name of a non-ANSI port and the expression of
    /// an explicit port, `.external(internal)`, bind to the declarations of
    /// the body, wherever those are written (IEEE 1800 §23.2.2.1), so the
    /// order of declarations does not apply to them; the rest of the header,
    /// the default value of an ANSI port included, is read as written.
    fn walk_header(&mut self, scope: ScopeId, file: FileId, header: &SyntaxNode) {
        for child in header.children() {
            // An import of the header names a package by its grammar
            // (A.2.1.3), as one of the body does: the imports of the scope
            // are resolved on their own, and the package is no name the
            // search of a simple name finds (§3.13).
            if child.kind() == IMPORT_DECL {
                continue;
            }
            if child.kind() != PORT_LIST {
                self.walk(scope, file, &child);
                continue;
            }
            for port in child.children() {
                match port.kind() {
                    PORT => {
                        self.binding_ports = true;
                        self.walk_non_ansi_port(scope, file, &port);
                        self.binding_ports = false;
                    }
                    PORT_DECL => {
                        for part in port.children() {
                            if part.kind() == ARG_LIST {
                                self.binding_ports = true;
                                self.walk(scope, file, &part);
                                self.binding_ports = false;
                            } else {
                                self.walk(scope, file, &part);
                            }
                        }
                    }
                    _ => self.walk(scope, file, &port),
                }
            }
        }
    }

    /// Each reference in a non-ANSI port expression names a port declared
    /// in this body (§23.2.2.1), including the references in a concatenation
    /// or a renamed port. The expressions in selects use ordinary lookup.
    fn walk_non_ansi_port(&mut self, scope: ScopeId, file: FileId, node: &SyntaxNode) {
        for child in node.children() {
            match child.kind() {
                ARG_LIST | ARG | EXPR | CONCAT => self.walk_non_ansi_port(scope, file, &child),
                PATH_EXPR => {
                    let Some(name) = child.child_node(PATH_NAME) else {
                        continue;
                    };
                    let key = identifier_key(name.text());
                    let declared = self.scopes[scope]
                        .symbols
                        .get(key)
                        .is_some_and(|&id| self.symbols[id].kind.is_port_declaration());
                    if declared {
                        self.reference(scope, file, child, PathUse::Value, None);
                    } else if self.wildcard_uses.is_none() {
                        self.error(
                            file,
                            name.text_range(),
                            format!("non-ANSI port `{key}` requires a port direction"),
                        );
                        self.walk(scope, file, &child);
                        self.connection_reference(scope, file, child, None);
                    }
                }
                _ => self.walk_child(scope, file, node, child),
            }
        }
    }

    fn check_instance_parameters(
        &mut self,
        scope: ScopeId,
        file: FileId,
        element: ElementId,
        inst: &SyntaxNode,
    ) {
        // Only a gate or a primitive takes a delay, and neither is
        // instantiated here, so the bare `#value` is the first ordered
        // value.
        let values = ast::Instantiation::from_syntax(inst.clone()).param_values(false);
        if values.is_empty() {
            return;
        }
        // A single bind can supply arguments in several distinct target
        // scopes, and reads them once in each.
        let target = (self.in_bind == InBind::Target).then_some(scope);
        if !self
            .checked_parameters
            .insert((Use::at(file, inst), target))
        {
            return;
        }
        let mut arguments = Vec::new();
        let mut held_types = Vec::new();
        let bound_sites: Vec<_> = inst
            .child_nodes(INSTANCE)
            .filter(|_| !self.bound.is_empty())
            .flat_map(|node| self.sites_of_instance(scope, file, &node))
            .filter(|&site| self.under_bound(site))
            .collect();
        let body = self.elements[element].scope;
        let type_name = self.elements[element].name.clone();
        // For positional overrides use the same declaration order as
        // elaboration (header parameters, or body parameters without a header).
        let positional: Vec<_> = self
            .plan
            .as_ref()
            .and_then(|plan| {
                plan.definitions.iter().find(|definition| {
                    definition.name == type_name && definition.file == self.elements[element].file
                })
            })
            .map(|definition| {
                let header = definition.params.iter().any(|parameter| parameter.header);
                definition
                    .params
                    .iter()
                    .filter(|parameter| !parameter.local && (!header || parameter.header))
                    .filter_map(|parameter| self.scopes[body].symbols.get(&parameter.name).copied())
                    .collect()
            })
            .unwrap_or_default();
        let mut position = 0;
        for value in values {
            let name = value.child_node(NAME);
            let (symbol, argument) = if let Some(name) = name {
                let symbol = self.named_instance_parameter(scope, file, element, name);
                let argument = value
                    .child_node(ARG_LIST)
                    .and_then(|list| list.child_node(ARG));
                (symbol, argument)
            } else {
                let symbol = positional.get(position).copied();
                position += 1;
                (symbol, Some(value))
            };
            let (Some(symbol), Some(argument)) = (symbol, argument) else {
                continue;
            };
            if matches!(self.symbols[symbol].kind, SymbolKind::TypeParam { .. }) {
                let actual = self.module_type_actual(scope, file, &argument);
                match actual {
                    Some(_) if bound_sites.is_empty() => {}
                    Some(TypeActual::Read(ty)) => {
                        arguments.push((symbol, ClassArgument::Type(ty)));
                    }
                    Some(held @ TypeActual::Held { .. }) => held_types.push((symbol, held)),
                    None => {}
                }
            } else if !bound_sites.is_empty() {
                if let Some(expr) = argument.child_node(EXPR) {
                    arguments.push((symbol, ClassArgument::Value { scope, expr }));
                }
            }
        }
        for site in bound_sites {
            self.bound_arguments.insert(site, arguments.clone());
            self.bound_held_types.insert(site, held_types.clone());
        }
    }

    /// The parameter of `element` that a named override written at `name`
    /// names, `text` being its identifier. A name that is no value or type
    /// parameter of the element is an error; so is a local parameter, which
    /// is still returned for the reference and the checks of its actual.
    fn overridden_parameter(
        &mut self,
        file: FileId,
        element: ElementId,
        text: &str,
        name: &SyntaxNode,
    ) -> Option<SymbolId> {
        let target = &self.elements[element];
        let declared = self.scopes[target.scope].symbols.get(text).copied();
        match declared.map(|id| &self.symbols[id].kind) {
            Some(SymbolKind::Param { local } | SymbolKind::TypeParam { local }) => {
                if *local {
                    self.error(
                        file,
                        name.text_range(),
                        format!(
                            "local parameter `{text}` of `{}` cannot be overridden",
                            target.name
                        ),
                    );
                }
                declared
            }
            _ => {
                self.error(
                    file,
                    name.text_range(),
                    format!("parameter `{text}` is not declared by `{}`", target.name),
                );
                None
            }
        }
    }

    fn named_instance_parameter(
        &mut self,
        scope: ScopeId,
        file: FileId,
        element: ElementId,
        name: SyntaxNode,
    ) -> Option<SymbolId> {
        let text = path::identifier(&name)?;
        let symbol = self.overridden_parameter(file, element, &text, &name);
        self.connection_reference(scope, file, name, symbol);
        symbol
    }

    /// The element whose ports an instantiation connects and its written
    /// name: a module is named in the definitions namespace; a
    /// checker where the instance is written (IEEE 1800 §17.3), and a
    /// statement instantiates nothing else.
    fn instantiated(
        &mut self,
        scope: ScopeId,
        file: FileId,
        inst: &SyntaxNode,
    ) -> Option<(ElementId, Path)> {
        let path = path::parse(&inst.child_node(PATH_EXPR)?);
        let procedural = match self
            .procedural_instantiations
            .get(&(file, inst.text_range().start))
        {
            Some(None) => return None, // The builder reported the assertion action.
            Some(Some(_)) => true,
            None => false,
        };
        let symbol = self
            .instantiation_target(self.checker_scope.unwrap_or(scope), file, &path, procedural)
            .ok()?;
        let SymbolKind::Element(element) = self.symbols[symbol].kind else {
            unreachable!("a definition or checker is a design element")
        };
        let kind = self.elements[element].kind;
        (kind == ElementKind::Checker || (!procedural && kind.is_instantiated()))
            .then_some((element, path))
    }

    /// Checks the connections of an instantiation against the element it
    /// instantiates (IEEE 1800 §23.3.2, §23.10), a checker instance against
    /// the formals of its checker (§17.3). The connections are matched to
    /// the ports of the element by [`Self::matched`]: a named port or
    /// parameter the element does not declare is an error, positional and
    /// named port connections are not mixed in one instantiation, `.*`
    /// binds each port the instantiation does not name to the same name in
    /// the instantiating scope, where an input with a default keeps it
    /// (§23.3.2.4), and is written at most once in the connections of an
    /// instance (§23.3.2.4; Annex A, footnote 29), the first binding the
    /// ports, and an ordered connection reaches the port
    /// at its position in the header (§23.3.2.1), while one past the last
    /// position is an error. What is connected to an interface port is
    /// checked, by name and by position; the compatibility of the other
    /// ports is not.
    fn check_connections(&mut self, scope: ScopeId, file: FileId, inst: &SyntaxNode) {
        let Some((element, path)) = self.instantiated(scope, file, inst) else {
            return;
        };
        let type_name = path.text();
        self.check_instance_parameters(scope, file, element, inst);
        for instance in inst.child_nodes(INSTANCE) {
            let Some(matches) = self.matched(element, file, &instance) else {
                continue;
            };
            if self.elements[element].kind == ElementKind::Checker
                && self.written_in_a_checker(scope)
            {
                self.check_checker_output_connections(scope, file, element, &matches);
            }
            // Positional and named connections are not mixed in one
            // instantiation (§23.3.2), and the first connection written in
            // the other form is reported.
            if let Some(mixed) = matches.mixing() {
                self.error(
                    file,
                    mixed.connection.syntax().text_range(),
                    format!(
                        "positional and named port connections shall not be mixed in one instantiation of `{type_name}`"
                    ),
                );
            }
            for (index, matched) in matches.connections.iter().enumerate() {
                let named = matched.connection.is_named();
                let connection = matched.connection.syntax();
                let (symbol, selected) = match matched.target {
                    Reached::Port(port) => (
                        self.elements[element].port_order[port],
                        matches.by_port[port] == Some(index),
                    ),
                    _ => (None, false),
                };
                let interface_port =
                    symbol.filter(|&formal| selected && self.is_interface_formal(formal));
                if !named {
                    // The port an ordered connection reaches is the one at
                    // its position in the header (§23.3.2.1).
                    if let Reached::PastLast(position) = matched.target {
                        let ports = self.elements[element].port_order.len();
                        self.no_port(file, connection, &type_name, position, ports);
                        continue;
                    }
                    if let Some(port) = interface_port {
                        self.check_interface_connection(scope, file, &instance, port, connection);
                    }
                    continue;
                }
                // "The .* token shall appear at most once in a list of port
                // connections" (Annex A, footnote 29; §23.3.2.4): each one
                // after the first is reported where it is written, and the
                // first binds the ports.
                if matched.repeated_wildcard {
                    self.error(
                        file,
                        connection.text_range(),
                        format!(
                            "`.*` shall appear at most once in the port connections of an instance of `{type_name}`"
                        ),
                    );
                    continue;
                }
                let Some(name) = connection.child_node(NAME) else {
                    continue;
                };
                let Some(text) = path::identifier(&name) else {
                    continue;
                };
                if matched.target == Reached::UnknownName {
                    self.error(
                        file,
                        name.text_range(),
                        format!("port `{text}` is not declared by `{type_name}`"),
                    );
                }
                if matched.repeated_name {
                    self.error(
                        file,
                        name.text_range(),
                        format!("port `{text}` is connected more than once"),
                    );
                }
                self.connection_reference(scope, file, name, symbol);
                // What is connected to an interface port, and the named
                // connection a generic one needs (§25.3.3).
                let Some(port) = interface_port else {
                    continue;
                };
                let generic = matches!(
                    self.symbols[self.backing_port(port)].kind,
                    SymbolKind::InterfacePort { generic: true, .. }
                );
                if generic && connection.child_node(ARG_LIST).is_none() {
                    self.implicit_ports.push(connection.clone());
                }
                self.check_interface_connection(scope, file, &instance, port, connection);
            }
            let Some(wildcard) = &matches.wildcard else {
                continue;
            };
            for (position, symbol) in self.wildcard_ports(element, wildcard) {
                let port = self.symbols[symbol].name.clone();
                let interface_port = self.is_interface_formal(symbol).then_some(symbol);
                // No implicit connection gives a generic interface port an
                // interface (§25.3.3): the connection is reported, and its
                // name is not looked for.
                let generic = interface_port.is_some_and(|symbol| {
                    matches!(
                        self.symbols[self.backing_port(symbol)].kind,
                        SymbolKind::InterfacePort { generic: true, .. }
                    )
                });
                let selected = matches.by_port[position] == Some(wildcard.index);
                let wildcard = matches.connections[wildcard.index].connection.syntax();
                // A defaulted input takes its default where the scope has
                // no name of the port, and nothing is reported (§23.3.2.4).
                let defaulted = self.defaulted_ports.contains(&symbol);
                match self.read_name(scope, &port, file, wildcard, None) {
                    Read::Shared(found) => {
                        let target = found.as_ref().ok().copied();
                        match found {
                            Err(Miss::DeclaredLater(symbol)) if !generic => {
                                let message = self.used_before(symbol, file);
                                self.error(file, wildcard.text_range(), message);
                            }
                            Err(_) if !generic && !defaulted => self.error(
                                file,
                                wildcard.text_range(),
                                format!(
                                    "`.*` finds no `{port}` in scope for the port of `{type_name}`"
                                ),
                            ),
                            _ => {}
                        }
                        self.connection_reference(scope, file, wildcard.clone(), target);
                    }
                    Read::Each(found) => {
                        if !generic {
                            let mut missing = missing_reads(&found);
                            missing.retain(|(_, miss)| {
                                !defaulted || matches!(miss, Miss::DeclaredLater(_))
                            });
                            self.miss_in(file, wildcard, &port, ".*", missing);
                        }
                        self.connection_reference_in_each(scope, file, wildcard.clone(), &found);
                    }
                }
                if let Some(port) = interface_port.filter(|_| selected) {
                    self.check_interface_connection(scope, file, &instance, port, wildcard);
                }
            }
        }
    }

    /// While the ordered uses of a scope are collected, the names a
    /// connecting `.*` of each instance of `inst` reads in `scope`: one
    /// use per port the wildcard connects, in the order of the header.
    fn wildcard_connection_uses(
        &mut self,
        element: ElementId,
        scope: ScopeId,
        file: FileId,
        inst: &SyntaxNode,
    ) -> Vec<(Use, OrderedUse)> {
        let mut added = Vec::new();
        for instance in inst.child_nodes(INSTANCE) {
            let Some(matched) = self.matched(element, file, &instance) else {
                continue;
            };
            let Some(wildcard) = &matched.wildcard else {
                continue;
            };
            let used = Use::at(
                file,
                matched.connections[wildcard.index].connection.syntax(),
            );
            added.extend(
                self.wildcard_ports(element, wildcard)
                    .into_iter()
                    .map(|(_, symbol)| {
                        (
                            used,
                            OrderedUse::Name(scope, self.symbols[symbol].name.clone()),
                        )
                    }),
            );
        }
        added
    }

    /// The connections of an instantiation of `element` matched to the
    /// ports of its header, by position and by the name an instance
    /// connects each one by (IEEE 1800 §23.3.2).
    fn matched(
        &mut self,
        element: ElementId,
        file: FileId,
        instance: &SyntaxNode,
    ) -> Option<Rc<Matches>> {
        let key = (file, instance.text_range(), element);
        if let Some(matches) = self.connection_matches.get(&key) {
            return Some(Rc::clone(matches));
        }
        let connections = ast::Instance::cast(instance.clone())?.connections()?;
        let ports: Vec<Option<&str>> = self.elements[element]
            .port_order
            .iter()
            .map(|slot| {
                slot.as_ref()
                    .map(|&symbol| self.symbols[symbol].name.as_str())
            })
            .collect();
        let matches = Rc::new(match_connections(&connections, &ports, identifier_key));
        self.connection_matches.insert(key, Rc::clone(&matches));
        Some(matches)
    }

    /// The ports a connecting `.*` of an instantiation of `element`
    /// reaches, each once, in the order of the header.
    fn wildcard_ports(&self, element: ElementId, wildcard: &Wildcard) -> Vec<(usize, SymbolId)> {
        let mut seen = BTreeSet::new();
        wildcard
            .ports
            .iter()
            .filter_map(|&index| {
                self.elements[element].port_order[index].map(|symbol| (index, symbol))
            })
            .filter(|(_, symbol)| seen.insert(*symbol))
            .collect()
    }

    /// An ordered connection past the last position of the header of
    /// `type_name`: the port expressions listed for an instance are in the
    /// order of the ports of the declaration (IEEE 1800 §23.3.2.1), so it
    /// has no port to connect to. Reported at its expression, or at the
    /// connection when it is blank.
    fn no_port(
        &mut self,
        file: FileId,
        connection: &SyntaxNode,
        type_name: &str,
        position: usize,
        ports: usize,
    ) {
        let port = ast::PortConnection::from_syntax(connection.clone());
        let (written, at) = match port.expr() {
            Some(expr) => (format!("`{}`", expr.text()), expr.text_range()),
            None => ("blank".to_owned(), connection.text_range()),
        };
        let declared = match ports {
            0 => "no ports".to_owned(),
            1 => "one port".to_owned(),
            _ => format!("{ports} ports"),
        };
        self.error(
            file,
            at,
            format!(
                "`{type_name}` declares {declared}; ordered connection {} ({written}) has no port",
                position + 1
            ),
        );
    }

    fn named_formal(&self, formals: ScopeId, name: &str) -> Option<SymbolId> {
        // Both header and body formals retain their TF_PORT declaration.
        self.scopes[formals]
            .symbols
            .get(name)
            .copied()
            .filter(|&symbol| self.symbols[symbol].node.kind() == TF_PORT)
    }

    /// A named argument `.a(x)` of a call binds `a` to the formal of the
    /// called task or function (IEEE 1800 §13.5.1); an unknown name is
    /// reported where it is written.
    fn named_arguments(
        &mut self,
        scope: ScopeId,
        file: FileId,
        arguments: &SyntaxNode,
        callees: &Callees,
    ) {
        // Each callee an upward name found is bound on its own (§23.8): the
        // formals of one need not be those of another.
        let callees: Vec<(SymbolId, SymbolId, &Vec<InstanceId>)> = callees
            .found
            .iter()
            .filter(|(id, _)| {
                matches!(
                    self.symbols[*id].kind,
                    SymbolKind::Function | SymbolKind::Task
                )
            })
            .filter_map(|(id, instances)| Some((*id, self.symbols[*id].members?, instances)))
            .collect();
        if callees.is_empty() {
            return;
        }
        for argument in arguments.child_nodes(ARG) {
            let dot = argument
                .children_with_tokens()
                .any(|element| element.kind() == DOT);
            let Some(name) = argument.child_node(NAME).filter(|_| dot) else {
                continue;
            };
            let Some(text) = path::identifier(&name) else {
                continue;
            };
            let mut bound = None;
            let mut missing: Vec<(SymbolId, &Vec<InstanceId>)> = Vec::new();
            for &(callee, formals, instances) in &callees {
                match self.named_formal(formals, &text) {
                    Some(formal) => bound = bound.or(Some(formal)),
                    None => missing.push((callee, instances)),
                }
            }
            for (callee, instances) in missing {
                let owner = self.symbols[callee].name.clone();
                let mut message = format!("argument `{text}` is not declared by `{owner}`");
                if callees.len() > 1 && !instances.is_empty() {
                    message = format!("{message} {}", self.among(instances));
                }
                self.error(file, name.text_range(), message);
            }
            self.connection_reference(scope, file, name, bound);
        }
    }

    /// The declaration naming a class reached through a qualified scope.
    fn class_symbol(&self, scope: ScopeId) -> Option<SymbolId> {
        let class = &self.scopes[scope];
        if class.kind != ScopeKind::Class {
            return None;
        }
        self.scopes[class.parent?]
            .symbols
            .get(class.name.as_ref()?)
            .copied()
    }

    /// `::` selects a type through `class`, named by the segment `prefix` of
    /// the path at `node`; `written` is what that segment names. While it,
    /// a typedef it stands for or the class is an incomplete forward type,
    /// which each is before its definition, only a typedef declaration may
    /// do that (IEEE 1800 §6.18).
    fn incomplete_type_prefix(
        &mut self,
        written: Option<SymbolId>,
        class: ElementId,
        prefix: &path::Segment,
        node: &SyntaxNode,
        file: FileId,
        parsed: &Path,
    ) {
        if self.wildcard_uses.is_some() {
            return;
        }
        let range = node.text_range();
        // Typedef declarations do not nest, so only the last one to start
        // before the path, which its keyword does, can hold it.
        let in_typedef = self
            .typedef_ranges
            .range(..(file, range.start, range.start))
            .next_back()
            .is_some_and(|&(holder, _, end)| holder == file && range.end <= end);
        if in_typedef {
            return;
        }
        let used = Use::at(file, node);
        let incomplete = |symbol: &SymbolId| {
            let definition = &self.symbols[*symbol];
            self.forward_typedefs.contains_key(symbol)
                && used < Use::at(definition.file, &definition.node)
        };
        // The class of a typedef is complete no sooner than each typedef
        // that leads to it.
        let mut visited = BTreeSet::new();
        let aliases = std::iter::successors(written, |symbol| {
            matches!(self.symbols[*symbol].kind, SymbolKind::Typedef { .. })
                .then(|| self.named_types.get(symbol)?.symbol())
                .flatten()
        })
        .take_while(|&symbol| visited.insert(symbol));
        let Some(symbol) = aliases
            .chain(self.class_symbol(self.elements[class].scope))
            .find(incomplete)
        else {
            return;
        };
        let range = prefix.node.text_range();
        let message = format!(
            "`{}` is an incomplete forward type before its definition, so only a typedef declaration may select a type with `::` through it ({parsed}) (§6.18)",
            self.symbols[symbol].name
        );
        // A path is read once for each instance and specialization.
        let reported = self
            .diagnostics
            .iter()
            .any(|seen| seen.file == file && seen.range == range && seen.message == message);
        if !reported {
            self.error(file, range, message);
        }
    }

    /// A class name may resolve to its declaration or to its qualified scope.
    fn require_type(&self, target: Target) -> Result<(), &'static str> {
        match target {
            Target::Symbol(id) | Target::Member(id) => match &self.symbols[id].kind {
                SymbolKind::Typedef { .. } | SymbolKind::TypeParam { .. } => Ok(()),
                SymbolKind::Element(element)
                    if self.elements[*element].kind == ElementKind::Class =>
                {
                    Ok(())
                }
                kind => Err(kind.as_str()),
            },
            Target::Scope(id) if self.scopes[id].kind == ScopeKind::Class => Ok(()),
            Target::Scope(_) => Err("a scope"),
            Target::Instance(_) => Err("an instance"),
            Target::Builtin => Err("a built-in name"),
        }
    }

    /// The first system call argument can be a data type (§20.6, A.8.2).
    /// A terminal class parameter assignment makes it unambiguously a type.
    /// For a plain name, let ordinary lookup decide between a type and a value.
    fn system_type_operand(&mut self, scope: ScopeId, file: FileId, list: &SyntaxNode) {
        let Some(arg) = list.child_node(ARG) else {
            return;
        };
        self.read_type_operand(scope, file, &arg);
    }

    /// Both a type reference (§6.23) and a type-query system call (§20.6)
    /// admit a data type or an expression in the scope of the operand.
    fn read_type_operand(&mut self, scope: ScopeId, file: FileId, operand: &SyntaxNode) {
        let at = source_loc(file, operand);
        if self
            .class_type_uses
            .get(&at)
            .is_some_and(|(read_in, _)| *read_in == scope)
        {
            return;
        }
        if Self::type_data(operand).is_some_and(|ty| ty.child_node(CLASS_TYPE).is_some()) {
            if let Some(ty) = self.check_type_value(scope, file, operand) {
                self.class_type_uses.insert(at, (scope, ty));
            }
        } else if let Some(path) = operand
            .child_node(EXPR)
            .and_then(ast::expr_of)
            .and_then(|expr| expression_path(&expr))
        {
            self.actual_uses
                .insert((file, path.text_range()), PathUse::TypeQuery);
        }
    }

    /// Checks the outer type of an override (§6.20.3). The ordinary walk
    /// resolves dimensions and other nested expressions in the caller. A
    /// type named through a type parameter of the element the override is
    /// written in is kept held where the walk holds it: each instantiation
    /// of the element gives it its type, which is read there. The override
    /// of a `bind` directive is read in `scope`, the scope of one definition
    /// it is bound into, and keeps the path held for that scope (§23.11).
    fn module_type_actual(
        &mut self,
        scope: ScopeId,
        file: FileId,
        argument: &SyntaxNode,
    ) -> Option<TypeActual> {
        let mut actual = self.type_override(scope, file, argument)?;
        if let TypeActual::Held {
            path, assignments, ..
        } = &mut actual
        {
            *assignments = self.held_assignments(path);
        }
        self.module_type_actuals
            .insert((source_loc(file, argument), scope), actual.clone());
        Some(actual)
    }

    /// What the parameter assignments written on the names of the held path
    /// `held` give, `#(X)` in `T::Inner#(X)::TD` (IEEE 1800 §8.25.1): each
    /// argument as it is written, with the type it names where the path is
    /// written. The class a name denotes, and so the parameter an argument
    /// is given to, is known in each instantiation that gives the type
    /// parameter its type, where [`Self::held_type`] binds them; a name
    /// read before the instantiations are, a hierarchical name into the
    /// instance the override is written for, needs the type by then. The
    /// names the arguments write are recorded, and what is wrong with them
    /// is reported, where the path is read in an instantiation, as its
    /// other names are: this reading records none of them, and reports
    /// only what declaring the members of a type an argument writes in
    /// place reports, which that reading does not declare again.
    fn held_assignments(&mut self, held: &DependentScope) -> HeldAssignments {
        let mut assignments = HeldAssignments::new();
        let names = held.parsed.segments.iter().enumerate();
        for (index, segment) in names.skip(held.start + 1) {
            let Some(assignment) = &segment.assignment else {
                continue;
            };
            let mut arguments = Vec::new();
            let values = assignment.child_node(PARAM_VALUE_LIST);
            for value in values.iter().flat_map(|list| list.child_nodes(PARAM_VALUE)) {
                let written = value.child_node(NAME);
                let name = written.as_ref().and_then(path::identifier);
                // An empty named assignment selects the declaration default.
                let argument = if written.is_some() {
                    value
                        .child_node(ARG_LIST)
                        .and_then(|list| list.child_node(ARG))
                } else {
                    Some(value)
                };
                let ty = argument.as_ref().and_then(|argument| {
                    self.type_value_unrecorded(held.scope, held.file, argument)
                });
                arguments.push(HeldArgument { name, argument, ty });
            }
            assignments.insert(index, arguments);
        }
        assignments
    }

    /// The type `argument` names in `scope`, as [`Self::check_type_value`]
    /// reads it for a type parameter, with no name recorded or reported:
    /// the reading that records the names of the argument comes later.
    /// `None` for what names no type there. An override is read before the
    /// walk reads what it writes, so the walk holds no path of the argument
    /// yet that this reading could take from it. A struct, a union or an
    /// enum the argument writes in place declares its members in the first
    /// reading of it (§7.2, §6.19), this one: the later reading takes the
    /// members as they are declared and reports nothing of the
    /// declarations, so what declaring them reports stays reported here.
    fn type_value_unrecorded(
        &mut self,
        scope: ScopeId,
        file: FileId,
        argument: &SyntaxNode,
    ) -> Option<TypeRef> {
        let typed = self.typed.len();
        let references = self.references.len();
        let reported = self.diagnostics.len();
        let declared = self.inline_reported.len();
        let ty = self.check_type_value(scope, file, argument);
        self.typed.truncate(typed);
        self.references.truncate(references);
        self.diagnostics.truncate(reported);
        self.diagnostics
            .extend_from_slice(&self.inline_reported[declared..]);
        ty
    }

    /// The parameters of the header of a class, `class C #(...)`, in the
    /// order the header declares them (IEEE 1800 §8.25).
    fn class_parameters(&self, element: ElementId) -> Vec<SymbolId> {
        let scope = self.elements[element].scope;
        self.elements[element]
            .node
            .children()
            .take_while(|child| child.kind() != CLASS_ITEM)
            .find(|child| child.kind() == PARAM_DECL)
            .map(|params| {
                params
                    .child_nodes(PARAM_DECL)
                    .filter_map(|entry| {
                        let assign = entry.child_node(PARAM_ASSIGN)?;
                        let symbol = self.scopes[scope]
                            .symbols
                            .get(&path::identifier(&assign.child_node(NAME)?)?)?;
                        Some(*symbol)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The parameters of the header of a class that a parameter assignment
    /// may give a value, in the order the header declares them: a local
    /// parameter is given none (IEEE 1800 §8.25, §6.20.4).
    fn overridable_parameters(&self, element: ElementId) -> Vec<SymbolId> {
        self.class_parameters(element)
            .into_iter()
            .filter(|&parameter| {
                !matches!(
                    self.symbols[parameter].kind,
                    SymbolKind::Param { local: true } | SymbolKind::TypeParam { local: true }
                )
            })
            .collect()
    }

    /// The parameter of the class `element` that one argument of a
    /// parameter assignment is given to (IEEE 1800 §8.25): the parameter
    /// `name` names, `.X(...)`, or the one at `position` among
    /// `overridable`, the parameters [`Self::overridable_parameters`] lists
    /// for the class.
    fn assigned_parameter(
        &self,
        element: ElementId,
        overridable: &[SymbolId],
        position: usize,
        name: Option<&str>,
    ) -> Result<SymbolId, Unassigned> {
        let Some(name) = name else {
            return overridable.get(position).copied().ok_or(Unassigned::Excess);
        };
        let body = self.elements[element].scope;
        match self.scopes[body].symbols.get(name).copied() {
            Some(parameter) => match self.symbols[parameter].kind {
                SymbolKind::Param { local } | SymbolKind::TypeParam { local } if local => {
                    Err(Unassigned::Local)
                }
                SymbolKind::Param { .. } | SymbolKind::TypeParam { .. } => Ok(parameter),
                _ => Err(Unassigned::Undeclared),
            },
            None => Err(Unassigned::Undeclared),
        }
    }

    /// Whether a parameter declares a default value.
    fn has_default(&self, parameter: SymbolId) -> bool {
        self.symbols[parameter]
            .node
            .children_with_tokens()
            .any(|item| item.kind() == EQ)
    }

    /// What the parameter assignment written after the type name `path`,
    /// which names the class `element`, gives the class (IEEE 1800 §8.25):
    /// the bindings of its explicit type and value arguments, and the
    /// set of formals given an argument.
    fn class_assignment(
        &mut self,
        scope: ScopeId,
        file: FileId,
        assignment: &SyntaxNode,
        element: ElementId,
    ) -> (ClassBindings, BTreeSet<SymbolId>) {
        let parameters = self.overridable_parameters(element);
        let mut arguments = Vec::new();
        let mut given = BTreeSet::new();
        let Some(assignment) = assignment.child_node(PARAM_VALUE_LIST) else {
            return (arguments, given);
        };
        let name = self.elements[element].name.clone();
        for (position, value) in assignment.child_nodes(PARAM_VALUE).enumerate() {
            let written = value.child_node(NAME);
            let at = written
                .as_ref()
                .map_or_else(|| value.text_range(), |name| name.text_range());
            let text = written.as_ref().and_then(path::identifier);
            let parameter =
                match self.assigned_parameter(element, &parameters, position, text.as_deref()) {
                    Ok(parameter) => parameter,
                    Err(Unassigned::Local) => {
                        let text = text.unwrap_or_default();
                        self.error(
                            file,
                            at,
                            format!("local parameter `{text}` of `{name}` cannot be overridden"),
                        );
                        continue;
                    }
                    Err(Unassigned::Undeclared) => {
                        let text = text.unwrap_or_default();
                        self.error(
                            file,
                            at,
                            format!("parameter `{text}` is not declared by `{name}`"),
                        );
                        continue;
                    }
                    Err(Unassigned::Excess) => {
                        self.error(
                            file,
                            value.text_range(),
                            format!(
                                "`{name}` has {} and its assignment gives more",
                                match parameters.len() {
                                    0 => "no overridable parameters".to_owned(),
                                    1 => "1 overridable parameter".to_owned(),
                                    count => format!("{count} overridable parameters"),
                                }
                            ),
                        );
                        continue;
                    }
                };
            // An empty named assignment selects the declaration default.
            let argument = if written.is_some() {
                value
                    .child_node(ARG_LIST)
                    .and_then(|list| list.child_node(ARG))
            } else {
                Some(value)
            };
            let Some(argument) = argument else {
                continue;
            };
            given.insert(parameter);
            if matches!(self.symbols[parameter].kind, SymbolKind::TypeParam { .. }) {
                let reference = self
                    .check_type_value(scope, file, &argument)
                    .unwrap_or_else(TypeRef::unknown);
                arguments.push((parameter, ClassArgument::Type(reference)));
            } else if let Some(expr) = argument.child_node(EXPR) {
                arguments.push((parameter, ClassArgument::Value { scope, expr }));
            }
        }
        (arguments, given)
    }

    /// The type parameter defaults in the declaring scope. The unadorned
    /// name of a class denotes its default specialization (§8.25); a
    /// module instance also takes its declared type default when nothing
    /// overrides that parameter (§6.20.3).
    fn type_defaults(&mut self, scope: ScopeId, file: FileId) {
        let parameters: Vec<SymbolId> = self.scopes[scope]
            .symbols
            .values()
            .copied()
            .filter(|&parameter| {
                matches!(self.symbols[parameter].kind, SymbolKind::TypeParam { .. })
                    && self.symbols[parameter].node.child_node(DATA_TYPE).is_some()
            })
            .collect();
        for parameter in parameters {
            let declared = self.symbols[parameter].node.clone();
            if let Some(reference) = self.check_type_value(scope, file, &declared) {
                self.named_types.insert(parameter, reference);
            }
        }
    }

    /// An unqualified nested class type belongs to its enclosing classes'
    /// specializations (§8.23, §8.25). Keep their parameters as type
    /// references so a later read through a property or typedef substitutes
    /// them in the same way as written type arguments.
    fn enclosing_class_arguments(&self, element: ElementId) -> ClassBindings {
        let mut arguments = Vec::new();
        let mut seen = BTreeSet::new();
        let parent = self.scopes[self.elements[element].scope].parent;
        for scope in std::iter::successors(parent, |&scope| self.scopes[scope].parent) {
            if self.scopes[scope].kind != ScopeKind::Class {
                continue;
            }
            let mut outer = self.scopes[scope].element;
            while let Some(class) = outer {
                if !seen.insert(class) {
                    break;
                }
                for &parameter in self.scopes[self.elements[class].scope].symbols.values() {
                    if matches!(self.symbols[parameter].kind, SymbolKind::TypeParam { .. }) {
                        arguments.push((
                            parameter,
                            ClassArgument::Type(TypeRef {
                                shape: Default::default(),
                                name: TypeName::Symbol(parameter),
                                arguments: Vec::new(),
                            }),
                        ));
                    }
                }
                outer = self.elements[class].base;
            }
        }
        arguments
    }

    /// What the type that names the class `symbol` denotes (IEEE 1800
    /// §8.25): the class, with what its parameter assignment gives its
    /// type parameters. The unadorned name of a
    /// class denotes its default specialization, which a class lacks when
    /// a parameter of its header has no default value: its name is then not
    /// a type, which is reported at the type.
    fn class_type_reference(
        &mut self,
        scope: ScopeId,
        file: FileId,
        path: &SyntaxNode,
        assignment: Option<&SyntaxNode>,
        symbol: SymbolId,
    ) -> Option<TypeRef> {
        let element = match &self.symbols[symbol].kind {
            SymbolKind::Element(element) => *element,
            _ => {
                return Some(TypeRef {
                    shape: Default::default(),
                    name: TypeName::Symbol(symbol),
                    arguments: Vec::new(),
                });
            }
        };
        let (mut arguments, given) = match assignment {
            Some(assignment) => self.class_assignment(scope, file, assignment, element),
            None => (Vec::new(), BTreeSet::new()),
        };
        let name = &self.symbols[symbol].name;
        let written = assignment.map_or_else(
            || name.clone(),
            |assignment| {
                format!(
                    "{name}{}",
                    assignment.text().replace(char::is_whitespace, "")
                )
            },
        );
        let missing = self
            .class_parameters(element)
            .into_iter()
            .find(|&parameter| !self.has_default(parameter) && !given.contains(&parameter));
        if let Some(parameter) = missing {
            let parameter = self.symbols[parameter].name.clone();
            self.error(
                file,
                path.text_range(),
                format!(
                    "`{name}` has no default specialization: parameter `{parameter}` has no default value, so the name alone is not a type ({written})"
                ),
            );
            return None;
        }
        if path.child_nodes(PATH_NAME).count() == 1 {
            arguments.extend(self.enclosing_class_arguments(element));
        }
        Some(TypeRef {
            shape: Default::default(),
            name: TypeName::Symbol(symbol),
            arguments,
        })
    }

    /// A type needed immediately, outside an instance parameter override.
    fn check_type_value(
        &mut self,
        scope: ScopeId,
        file: FileId,
        argument: &SyntaxNode,
    ) -> Option<TypeRef> {
        match self.type_override(scope, file, argument)? {
            TypeActual::Read(ty) => Some(ty),
            TypeActual::Held { path, .. } => {
                self.dependent_scopes
                    .remove(&(source_loc(file, &path.node), scope));
                self.error(
                    file,
                    path.range,
                    format!(
                        "a type read through a type parameter is not supported yet ({})",
                        path.text
                    ),
                );
                None
            }
        }
    }

    /// Reads the type given to a type parameter (§6.20.3). A name such as
    /// `T::TD` is held until the enclosing instance gives `T` its type.
    fn type_override(
        &mut self,
        scope: ScopeId,
        file: FileId,
        argument: &SyntaxNode,
    ) -> Option<TypeActual> {
        // A type reference with a data-type operand denotes that very type
        // (§6.23). Preserve the operand's actuals when this argument is
        // forwarded through another class or module parameter.
        let data_type = Self::type_data(argument);
        let query = argument
            .child_node(EXPR)
            .or_else(|| {
                data_type
                    .clone()
                    .filter(|ty| ty.child_node(DIMENSION).is_none())
            })
            .and_then(|parent| parent.child_node(TYPE_EXPR));
        if let Some(query) = query.filter(|query| Self::type_data(query).is_some()) {
            let actual = self.type_override(scope, file, &query)?;
            if let TypeActual::Read(ty) = &actual {
                self.class_type_uses
                    .insert(source_loc(file, &query), (scope, ty.clone()));
            }
            return Some(actual);
        }
        let actual = match self.type_actual_path(file, argument) {
            Ok(Some(path)) => path,
            Ok(None) => {
                return data_type.map(|node| TypeActual::Read(self.inline_type(scope, file, node)));
            }
            // A rejected expression still overrides the parameter's default.
            Err(()) => return Some(TypeActual::Read(TypeRef::unknown())),
        };
        let (reference, scope_arguments) = self.type_reference(scope, file, &actual);
        let reference = self.checked_type(reference);
        let target = reference.target;
        self.typed.push(actual.clone());
        self.references.push(reference);
        // A value or an unknown name already has a diagnostic. Interpret
        // its selects as dimensions only if this path names (or may name) a type.
        let location = (source_loc(file, &actual), scope);
        if target.is_none() && !self.dependent_scopes.contains_key(&location) {
            return Some(TypeActual::Read(TypeRef::unknown()));
        }
        let last = path::parse(&actual).segments.pop();
        let assignment = data_type
            .as_ref()
            .and_then(|node| node.child_node(CLASS_TYPE))
            .and_then(|class| class.child_node(PARAM_VALUE_ASSIGNMENT))
            .or_else(|| last.as_ref()?.assignment.clone());

        // A named type can be parsed as an expression. Its trailing selects
        // must spell packed ranges just like dimensions on a data type (A.2.5).
        let dimensions = match data_type {
            Some(node) => node.child_nodes(DIMENSION).collect(),
            None => last?.selects,
        };
        if let Some(invalid) = dimensions.iter().find(|dim| {
            !dim.children_with_tokens()
                .any(|child| child.kind() == COLON)
        }) {
            self.error(
                file,
                invalid.text_range(),
                format!(
                    "a packed dimension requires a range `[left:right]`, found `{}`",
                    compact(invalid)
                ),
            );
            // An explicit, invalid type still overrides the parameter's default.
            return Some(TypeActual::Read(TypeRef::unknown()));
        }
        let shape = ArrayShape::of_packed(scope, dimensions);
        let Some(target) = target else {
            let path = self.dependent_scopes.get_mut(&location)?;
            // CLASS_TYPE can carry the final assignment beside PATH_EXPR.
            // Keep it on the selected name for both binding and validation.
            path.parsed.segments.last_mut()?.assignment = assignment;
            return Some(TypeActual::Held {
                path: Box::new(path.clone()),
                shape,
                assignments: HeldAssignments::new(),
            });
        };
        let Some(mut ty) = self.argument_type(
            scope,
            file,
            &actual,
            assignment.as_ref(),
            target,
            scope_arguments,
        ) else {
            // A class without the requested specialization still occupies the override.
            return Some(TypeActual::Read(TypeRef::unknown()));
        };
        ty.shape = shape;
        Some(TypeActual::Read(ty))
    }

    /// The type supplied by a named argument that resolved to a type,
    /// including any specialization supplied by its qualifying scope.
    fn argument_type(
        &mut self,
        scope: ScopeId,
        file: FileId,
        path: &SyntaxNode,
        assignment: Option<&SyntaxNode>,
        target: Target,
        scope_arguments: ClassBindings,
    ) -> Option<TypeRef> {
        self.require_type(target).ok()?;
        let symbol = match target {
            Target::Symbol(symbol) | Target::Member(symbol) => symbol,
            Target::Scope(scope) => self.class_symbol(scope)?,
            _ => return None,
        };
        let mut reference = self.class_type_reference(scope, file, path, assignment, symbol)?;
        // `C#(D)::t` names `t` read in the specialization `C#(D)` (§8.25.1).
        if matches!(
            self.symbols[symbol].kind,
            SymbolKind::Typedef { .. } | SymbolKind::TypeParam { .. }
        ) {
            reference.arguments = scope_arguments;
        } else {
            reference.arguments.extend(scope_arguments);
        }
        Some(reference)
    }

    /// The type `node` writes in place, where a type parameter is given its
    /// type (IEEE 1800 §8.25): a struct or a union declares its members in
    /// a scope of its own, as one written in a declaration does (§7.2,
    /// §7.3), whose field types are read where the type is written; an enum
    /// declares its names in that scope (§6.19), and a built-in type
    /// declares nothing. A type the pass reads again keeps the members it
    /// declared. The named types of its fields are read with the
    /// declarations of every scope, or at once when those have been read.
    fn inline_type(&mut self, scope: ScopeId, file: FileId, node: SyntaxNode) -> TypeRef {
        let at = (source_loc(file, &node), scope);
        let members = match self.inline_aggregates.get(&at) {
            Some(&members) => members,
            None => {
                let scopes = self.scopes.len();
                let types = self.types[scope].len();
                let reported = self.diagnostics.len();
                let members = DataType::cast(node.clone())
                    .and_then(|data_type| self.inline_members(scope, file, None, &data_type));
                self.inline_aggregates.insert(at, members);
                // No later reading declares the members again, so none
                // repeats what declaring them reported.
                self.inline_reported
                    .extend_from_slice(&self.diagnostics[reported..]);
                for created in scopes..self.scopes.len() {
                    self.index_scope(created);
                    // `sites_of` has one list per scope.
                    if self.instances_built() {
                        self.sites_of.push(Vec::new());
                    }
                }
                let pending = self.types[scope].split_off(types);
                if self.instances_built() {
                    for pending in pending {
                        self.resolve_declared_type(scope, pending);
                    }
                    self.resolve_type_members();
                } else {
                    self.deferred_types
                        .extend(pending.into_iter().map(|pending| (scope, pending)));
                }
                members
            }
        };
        TypeRef {
            shape: ArrayShape::of_node(scope, &node),
            name: TypeName::Inline {
                scope,
                node,
                members,
            },
            arguments: Vec::new(),
        }
    }

    /// Whether the static instance tree stands: [`Self::build_instances`]
    /// gives each scope its instances then.
    fn instances_built(&self) -> bool {
        !self.sites_of.is_empty()
    }

    /// Reads the named types of the fields of the aggregates the pass read
    /// in place (§7.2), once the declarations of every scope are read.
    fn resolve_deferred_types(&mut self) {
        // A field's class specialization can introduce another inline aggregate.
        while !self.deferred_types.is_empty() {
            for (scope, pending) in std::mem::take(&mut self.deferred_types) {
                self.resolve_declared_type(scope, pending);
            }
        }
    }

    /// The `data_type` of an override's argument, the grammar wrapping a
    /// named or an inline type in another.
    fn type_data(argument: &SyntaxNode) -> Option<SyntaxNode> {
        argument
            .child_node(DATA_TYPE)
            .map(|outer| outer.child_node(DATA_TYPE).unwrap_or(outer))
    }

    /// The path naming the type of an override, if it has one (§6.20.3).
    /// An inline type or an unhandled expression has no path. An expression
    /// known to be a value is diagnosed and returns an error.
    fn type_actual_path(
        &mut self,
        file: FileId,
        argument: &SyntaxNode,
    ) -> Result<Option<SyntaxNode>, ()> {
        if let Some(data_type) = Self::type_data(argument) {
            let class_type = data_type.child_node(CLASS_TYPE);
            if class_type.as_ref().is_some_and(|class| {
                class
                    .first_token()
                    .is_some_and(|token| token.kind() == KW_virtual)
            }) {
                return Ok(None);
            }
            return Ok(DataType::cast(data_type)
                .and_then(|data_type| data_type.type_name())
                .map(|named| named.syntax().clone())
                .or_else(|| class_type.and_then(|class| class.child_node(PATH_EXPR))));
        }
        let expression = argument
            .child_node(EXPR)
            .and_then(|expr| expr.children().next());
        match expression {
            Some(node) if node.kind() == PATH_EXPR => Ok(Some(node)),
            Some(node) if matches!(node.kind(), TYPE_EXPR | MACRO_ITEM | ERROR) => Ok(None),
            _ => {
                self.error(
                    file,
                    argument.text_range(),
                    "a type parameter override requires a type".to_owned(),
                );
                Err(())
            }
        }
    }

    /// What the type `actual` of an override resolves to, read starting in
    /// `scope`: something that is not a type is reported, and keeps its
    /// target until [`Self::checked_type`] reads it (§6.20.3). The second
    /// value holds the specialization arguments of the scope the path
    /// went through.
    fn type_reference(
        &mut self,
        scope: ScopeId,
        file: FileId,
        actual: &SyntaxNode,
    ) -> (Reference, ClassBindings) {
        let parsed = path::parse(actual);
        let Resolved {
            target,
            instance,
            sites,
            scope_arguments,
            ..
        } = self.resolve_path(scope, file, actual, &parsed, PathUse::TypeQuery, None);
        if let Some(kind) = target.and_then(|target| self.require_type(target).err()) {
            let name = parsed.text();
            let range = parsed
                .segments
                .last()
                .map_or(actual.text_range(), |segment| segment.node.text_range());
            self.error(file, range, format!("`{name}` is {kind}, not a type"));
        }
        let reference = Reference {
            node: actual.clone(),
            scope,
            file,
            target,
            instance,
            sites,
        };
        (reference, scope_arguments)
    }

    /// The reference of a type an override is given, with no target when what
    /// the name resolved to is not a type, which was reported where the name
    /// was read (§6.20.3).
    fn checked_type(&self, mut reference: Reference) -> Reference {
        if reference
            .target
            .is_some_and(|target| self.require_type(target).is_err())
        {
            reference.target = None;
            reference.sites.clear();
        }
        reference
    }

    /// A bare `.x` connection reads `x` in the instantiating scope (IEEE 1800
    /// §23.3.2.3); `.x()` is explicitly open and `.x(expr)` is walked as written.
    fn implicit_connection(&mut self, scope: ScopeId, file: FileId, connection: &SyntaxNode) {
        let bare = ast::PortConnection::from_syntax(connection.clone()).is_named()
            && connection.child_node(ARG_LIST).is_none();
        let Some(name) = connection.child_node(NAME).filter(|_| bare) else {
            self.walk(scope, file, connection);
            return;
        };
        // An instantiation that connects a generic interface port implicitly
        // has reported the connection (§25.3.3).
        if self.implicit_ports.contains(connection) {
            return;
        }
        let Some(text) = path::identifier(&name) else {
            return;
        };
        if let Some(uses) = &mut self.wildcard_uses {
            uses.push((Use::at(file, &name), OrderedUse::Name(scope, text)));
            return;
        }
        let target = match self.read_name(scope, &text, file, &name, None) {
            Read::Shared(Ok(symbol)) => Some(symbol),
            Read::Shared(Err(miss)) => {
                self.miss(file, &name, &text, miss);
                None
            }
            Read::Each(found) => {
                let missing = missing_reads(&found);
                self.miss_in(file, &name, &text, &text, missing);
                self.connection_reference_in_each(scope, file, name, &found);
                return;
            }
        };
        self.connection_reference(scope, file, name, target);
    }

    /// The reference of a `.name` or a `.*` to a name that `bind` directives
    /// introduce, with what it connects in each instance that reads it, as
    /// the same name written in an expression has.
    fn connection_reference_in_each(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: SyntaxNode,
        found: &[(InstanceId, Result<SymbolId, Miss>)],
    ) {
        let mut sites: Vec<Site> = found
            .iter()
            .map(|&(instance, ref read)| {
                let symbol = read.as_ref().ok().copied();
                // An instance a directive binds is named in its parent.
                let descended = symbol.and_then(|symbol| {
                    let parent = self.declaring_instance(symbol, instance);
                    self.instance_children
                        .contains_key(&(parent, symbol))
                        .then_some(parent)
                });
                Site {
                    instance,
                    target: symbol.map(Target::Symbol),
                    descended,
                }
            })
            .collect();
        let first = sites.first().copied();
        let target = first.and_then(|site| site.target);
        compact_lexical_sites(&mut sites, target);
        self.references.push(Reference {
            node,
            scope,
            file,
            target,
            instance: first.and_then(|site| site.descended),
            sites,
        });
    }

    fn connection_reference(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: SyntaxNode,
        symbol: Option<SymbolId>,
    ) {
        self.references.push(Reference {
            node,
            scope,
            file,
            target: symbol.map(Target::Symbol),
            instance: None,
            sites: Vec::new(),
        });
    }

    /// An identifier used in a port connection of an instance, in a
    /// terminal of a gate or a primitive, or on the left of a continuous
    /// assignment, which nothing declares before it there, declares an
    /// implicit net of the scope the construct is written in (IEEE 1800
    /// §6.10; IEEE 1364-2005 §4.5). The net is declared where that
    /// identifier stands, so a use before it is a use before its declaration
    /// (§6.5) and the name resolves from there on. A connection and a
    /// terminal use each name of their expression; the left of an assignment
    /// uses the names it assigns to. A name that is selected, a hierarchical
    /// name, a `.name` connection, a `.*` and a statement, a procedural
    /// checker instance included (§17.3), declare none. While
    /// `default_nettype none` is in effect, none is declared and the use is
    /// reported there: a directive reaches the files after its own, which
    /// are of one compilation unit here (IEEE 1364-2005 clause 19).
    /// The instantiation of a `bind` directive declares its nets in its
    /// target (§23.11), once that is known ([`Self::declare_bound_nets`]).
    fn declare_implicit_nets(&mut self, scopes: &[ScopeId], rules: &ImplicitNetRules) {
        let ImplicitNetRules {
            defaults, owners, ..
        } = rules;
        // Read in source order, the walk enters a generate scope when it
        // reaches its construct and passes over what belongs to any other
        // scope, where no continuous assignment and no static instantiation
        // stands.
        for &root in scopes {
            if !matches!(
                self.scopes[root].kind,
                ScopeKind::Module | ScopeKind::Interface | ScopeKind::Program | ScopeKind::Checker
            ) {
                continue;
            }
            let Some(node) = self.scopes[root].node.clone() else {
                continue;
            };
            let file = self.scopes[root].file;
            let mut pending = vec![(root, node)];
            while let Some((scope, node)) = pending.pop() {
                match node.kind() {
                    NET_ASSIGN => {
                        let mut names = Vec::new();
                        for lvalue in node.child_nodes(LVALUE) {
                            for written in ast::exprs(&lvalue) {
                                assigned_net_names(&written, &mut names);
                            }
                        }
                        for name in names {
                            self.implicit_net(scope, scope, file, name, &defaults[file]);
                        }
                        continue;
                    }
                    INSTANTIATION => {
                        for written in connection_values(&node) {
                            for (read_in, name) in
                                self.names_used_in(scope, file, written, rules, None)
                            {
                                if !self.names_interface(read_in, file, &name, rules) {
                                    self.implicit_net(scope, read_in, file, name, &defaults[file]);
                                }
                            }
                        }
                        continue;
                    }
                    BIND_DECL | STMT => continue,
                    _ => {}
                }
                let children: Vec<SyntaxNode> = node.children().collect();
                for child in children.into_iter().rev() {
                    match owners.get(&(file, child.text_range())) {
                        Some(&owner)
                            if matches!(
                                self.scopes[owner].kind,
                                ScopeKind::GenerateBlock | ScopeKind::GenerateLoop
                            ) =>
                        {
                            pending.push((owner, child))
                        }
                        Some(_) => {}
                        None => pending.push((scope, child)),
                    }
                }
            }
        }
    }

    /// The rules [`Self::declare_implicit_nets`] reads, of every file: a
    /// directive carries into the files after its own.
    fn implicit_net_rules(&mut self) -> ImplicitNetRules {
        let mut defaults = Vec::with_capacity(self.files.len());
        for file in 0..self.files.len() {
            let root = self.files[file].parse.syntax();
            let history = NetTypeHistory::read(&root, defaults.last(), |token, message| {
                self.error(file, token.text_range(), message);
            });
            defaults.push(history);
        }
        let owners = self
            .scopes
            .iter()
            .enumerate()
            .filter_map(|(scope, inner)| {
                let node = inner.node.as_ref()?;
                Some(((inner.file, node.text_range()), scope))
            })
            .collect();
        // A port is one of an interface where its type name is no type of the
        // scope (§25.3).
        let tables = &self.tables();
        let ports = self.types.iter().enumerate().flat_map(|(scope, types)| {
            types
                .iter()
                .filter(|pending| pending.interface_candidate)
                .filter(move |pending| {
                    let name = path::parse(&pending.node).text();
                    lookup(tables, scope, &name, None).is_err()
                })
                .flat_map(|pending| pending.symbols.iter().map(|&port| (port, &pending.node)))
        });
        let bodies = self
            .targets
            .iter()
            .map(|pending| (pending.symbol, &pending.node))
            .chain(ports)
            .filter_map(|(symbol, node)| {
                let definition =
                    self.instance_definition(self.symbols[symbol].scope, &path::parse(node))?;
                Some((symbol, self.element_scope(definition)?))
            })
            .collect();
        ImplicitNetRules {
            defaults,
            owners,
            bodies,
        }
    }

    /// The body of the design element `symbol` names.
    fn element_scope(&self, symbol: SymbolId) -> Option<ScopeId> {
        match self.symbols[symbol].kind {
            SymbolKind::Element(element) => Some(self.elements[element].scope),
            _ => None,
        }
    }

    /// What the names of `path` declare, from the first on, as far as the
    /// scopes tell before any type is resolved: up to the first value, whose
    /// members are of its type, or up to a name they do not find.
    fn named_by_scopes(
        &self,
        scope: ScopeId,
        file: FileId,
        path: &Path,
        rules: &ImplicitNetRules,
    ) -> Vec<SymbolId> {
        let mut named = Vec::new();
        let mut segments = path.segments.iter().peekable();
        // `$root.top` starts at a definition, as an upward name may (§23.6).
        let rooted = segments
            .next_if(|first| first.system && first.text == "$root")
            .is_some();
        let Some(first) = segments.next() else {
            return named;
        };
        let definition = || self.definitions.get(&first.text).copied();
        let package = || {
            self.package_seen(file, &first.text)?;
            self.packages.get(&first.text).copied()
        };
        let found = if rooted {
            definition()
        } else {
            lookup(
                &self.tables(),
                scope,
                &first.text,
                self.used(file, &first.node),
            )
            .ok()
            .map(|(symbol, _)| symbol)
            .or_else(|| match path.links.first() {
                Some(Link::Scope) => package(),
                Some(Link::Member) => definition(),
                None => None,
            })
        };
        let mut next = found;
        while let Some(symbol) = next {
            named.push(symbol);
            let inner = match self.symbols[symbol].kind {
                SymbolKind::Scope => self.symbols[symbol].members,
                SymbolKind::Element(_) => self.element_scope(symbol),
                _ => rules.bodies.get(&symbol).copied(),
            };
            next = inner.zip(segments.next()).and_then(|(inner, segment)| {
                self.scopes[inner].symbols.get(&segment.text).copied()
            });
        }
        named
    }

    /// Whether `path` names an instance of an interface or an interface port.
    /// An interface port connects to one and to no net (§25.3), so a
    /// connection names the instance though an enclosing scope declares it
    /// later.
    fn names_interface(
        &self,
        scope: ScopeId,
        file: FileId,
        path: &SyntaxNode,
        rules: &ImplicitNetRules,
    ) -> bool {
        self.named_by_scopes(scope, file, &path::parse(path), rules)
            .last()
            .and_then(|symbol| rules.bodies.get(symbol))
            .is_some_and(|&body| self.scopes[body].kind == ScopeKind::Interface)
    }

    /// The selects of `path` that index a value, whose index an implicit net
    /// may be. A select of an instance array, of a loop generate or of an
    /// array of interfaces is a constant (§23.6, §27.4), which no net is, and
    /// so is one of a name within a hierarchical name that the scopes do not
    /// tell (A.9.3). The instance tree stands when the connections of a
    /// `bind` directive are read: what their paths denote in the instance
    /// `site` tells, and not the scopes alone.
    fn value_selects(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        usage: PathUse,
        rules: &ImplicitNetRules,
        site: Option<InstanceId>,
    ) -> Vec<SyntaxNode> {
        let path = path::parse(node);
        if path.segments.iter().all(|name| name.selects.is_empty()) {
            return Vec::new();
        }
        let rooted = usize::from(path.segments[0].system);
        let names = &path.segments[rooted..];
        let named: Vec<Cursor> = match site {
            Some(site) => self
                .named_in_instance(scope, file, node, &path, usage, site)
                .into_iter()
                .skip(rooted)
                .collect(),
            None => self
                .named_by_scopes(scope, file, &path, rules)
                .into_iter()
                .map(Cursor::Symbol)
                .collect(),
        };
        let hierarchical = |cursor: &Cursor| match cursor {
            Cursor::Scope(..)
            | Cursor::Instance(_)
            | Cursor::Interface { .. }
            | Cursor::Modport(..)
            | Cursor::Elements(_)
            | Cursor::Package(_) => true,
            Cursor::Symbol(symbol) => {
                rules.bodies.contains_key(symbol)
                    || matches!(
                        self.symbols[*symbol].kind,
                        SymbolKind::Instance { .. }
                            | SymbolKind::CheckerInstance { .. }
                            | SymbolKind::InterfacePort { .. }
                            | SymbolKind::Scope
                            | SymbolKind::ConditionalScope(_)
                            | SymbolKind::Element(_)
                    )
            }
            Cursor::Member(_)
            | Cursor::TriggerState
            | Cursor::Builtin
            | Cursor::CoverageOption(..) => false,
        };
        let value = named
            .iter()
            .position(|cursor| !hierarchical(cursor))
            .or_else(|| {
                names
                    .len()
                    .checked_sub(1)
                    .filter(|&last| named.len() <= last)
            });
        value
            .into_iter()
            .flat_map(|value| &names[value..])
            .flat_map(|name| name.selects.iter().cloned())
            .collect()
    }

    /// Whether the arguments of the call `node` name something other than
    /// what its scope declares, as the walk of the references reads them
    /// ([`Self::read_call`]): with a `with` clause they are the iterator of
    /// an array method (§7.12) or the variables of a `randomize`, and
    /// `randomize` names the variables of its object (§18.11) or variables
    /// of the scope (§18.12), which no net is, without one as well. A
    /// function the design declares by that name is called as any other.
    fn arguments_are_bound(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        rules: &ImplicitNetRules,
        site: Option<InstanceId>,
    ) -> bool {
        if node.child_node(WITH_CLAUSE).is_some() {
            return true;
        }
        let Some(callee) = node.child_node(PATH_EXPR).filter(|_| node.kind() == CALL) else {
            // A method read after a call, `make().randomize(x)`.
            return node
                .child_node(PATH_NAME)
                .is_some_and(|name| identifier_key(name.text()) == builtin::RANDOMIZE);
        };
        let path = path::parse(&callee);
        path.segments
            .last()
            .is_some_and(|name| name.text == builtin::RANDOMIZE)
            && {
                let named = match site {
                    Some(site) => self
                        .named_in_instance(scope, file, &callee, &path, PathUse::Call, site)
                        .into_iter()
                        .map(|cursor| match cursor {
                            Cursor::Symbol(symbol) => Some(symbol),
                            _ => None,
                        })
                        .collect(),
                    None => self
                        .named_by_scopes(scope, file, &path, rules)
                        .into_iter()
                        .map(Some)
                        .collect::<Vec<_>>(),
                };
                named.len() != path.segments.len()
                    || !named[named.len() - 1].is_some_and(|symbol| self.is_subprogram(symbol))
            }
    }

    /// The names the expression of a connection or a terminal uses as the
    /// value of a net could stand there, in source order, each with the
    /// scope it is read in, which is an inner one where a pattern binds
    /// names (§12.6). A name that is selected is not one of them, as an
    /// implicit net is a scalar (§6.10), and neither is the name of a
    /// function, a type, a member or an argument, nor a name within a
    /// constant: a repeat count, the bounds or the width of a part-select, the
    /// index of an instance array or of a loop generate, a size of a cast or
    /// of a stream, a pattern constant (§12.6), a cycle delay or a sequence
    /// repetition bound (§16.9). The `with` clause of an array method is
    /// read with the names of the method (§7.12), and the arguments of a call
    /// that binds them are none of the scope.
    fn names_used_in(
        &mut self,
        scope: ScopeId,
        file: FileId,
        written: SyntaxNode,
        rules: &ImplicitNetRules,
        site: Option<InstanceId>,
    ) -> Vec<(ScopeId, SyntaxNode)> {
        let mut names = Vec::new();
        let mut pending = vec![(scope, written)];
        while let Some((scope, node)) = pending.pop() {
            let same = |nodes: Vec<SyntaxNode>| {
                nodes
                    .into_iter()
                    .map(|node| (scope, node))
                    .collect::<Vec<_>>()
            };
            let parts = match node.kind() {
                PATH_EXPR => {
                    let selects =
                        self.value_selects(scope, file, &node, PathUse::Value, rules, site);
                    if node.child_node(SELECT).is_none() {
                        names.push((scope, node));
                    }
                    same(selects)
                }
                // `[i]` and the base of `[i +: w]` and `[i -: w]`.
                SELECT
                    if node
                        .children_with_tokens()
                        .any(|element| element.kind() == COLON) =>
                {
                    Vec::new()
                }
                SELECT => same(ast::exprs(&node).take(1).collect()),
                CALL | MEMBER_EXPR => {
                    let bound = self.arguments_are_bound(scope, file, &node, rules, site);
                    same(
                        node.children()
                            .filter(|child| child.kind() != ARG_LIST || !bound)
                            .flat_map(|child| match child.kind() {
                                PATH_EXPR if node.kind() == CALL => self.value_selects(
                                    scope,
                                    file,
                                    &child,
                                    PathUse::Call,
                                    rules,
                                    site,
                                ),
                                _ => vec![child],
                            })
                            .collect(),
                    )
                }
                REPLICATION => same(node.child_nodes(CONCAT).collect()),
                CAST_EXPR => same(
                    ast::CastExpr::from_syntax(node)
                        .expression()
                        .into_iter()
                        .collect(),
                ),
                ASSIGN_PATTERN => same(ast::AssignPattern::from_syntax(node).values().collect()),
                TAGGED_EXPR => same(node.children().skip(1).collect()),
                STREAM_CONCAT => same(scalars_streamed(&ast::StreamConcat::from_syntax(node))),
                CONDITIONAL_EXPR | MATCHES_EXPR | COND_PREDICATE => self
                    .indexed_children(scope, file, &node)
                    .filter_map(|step| match step {
                        Step::Read(read) | Step::Selector(read) => Some(read),
                        Step::Constant(_) | Step::Bind(..) => None,
                    })
                    .collect(),
                DATA_TYPE | WITH_CLAUSE | ATTRIBUTE | CYCLE_DELAY | SEQUENCE_REPEAT => Vec::new(),
                _ => same(node.children().collect()),
            };
            pending.extend(parts.into_iter().rev());
        }
        names
    }

    /// The name `path`, read in the scope `read_in`, declared as an implicit
    /// net of `scope` with the default net type at the first use that
    /// declares it (IEEE 1800 §6.10, §22.8).
    /// A declaration that follows in an enclosing scope is not a previous
    /// one, so the net hides it in `scope`. One that follows in `scope`
    /// itself is the name used before its declaration (§6.5), and an import
    /// that does is one the net makes illegal (§26.3): no net is declared and
    /// the walk of the references reports the use, once.
    fn implicit_net(
        &mut self,
        scope: ScopeId,
        read_in: ScopeId,
        file: FileId,
        path: SyntaxNode,
        defaults: &NetTypeHistory,
    ) {
        let Some(name) = simple_name(&path) else {
            return;
        };
        let used = Use::at(file, &path);
        match lookup_with_net_scope(&self.tables(), read_in, &name, Some(used), Some(scope)) {
            // A local declaration wins under either lookup rule.
            Ok((symbol, _)) if self.symbols[symbol].scope == scope => return,
            Ok(_) | Err(Miss::Ambiguous(_)) => {
                self.implicit_net_uses.insert(used, Ok(scope));
                return;
            }
            // A later explicit import already occupies the local slot.
            Err(Miss::NotFound) if !self.scopes[scope].symbols.contains_key(&name) => {}
            Err(miss) => {
                self.implicit_net_uses.insert(used, Err(miss));
                return;
            }
        }
        if let Some(net) = defaults.at(used.start.as_u32()) {
            if let Some(symbol) = self.declare(scope, &name, SymbolKind::Net, path, file) {
                self.symbols[symbol].net_type = Some(net);
            }
        } else {
            self.implicit_net_uses.insert(used, Err(Miss::ForbiddenNet));
        }
    }

    /// The scope of the block of the loop generate `node`, whose genvar the
    /// loop header uses.
    fn loop_scope(&self, node: &SyntaxNode) -> Option<ScopeId> {
        let block = node.child_node(GENERATE_BLOCK)?;
        self.scopes.iter().position(|candidate| {
            candidate.kind == ScopeKind::GenerateLoop && candidate.node.as_ref() == Some(&block)
        })
    }

    /// A lexical scope first declared during name resolution belongs to
    /// the same instances as its parent, including after the tree is built.
    fn index_lexical_scope(&mut self, inner: ScopeId) {
        self.index_scope(inner);
        if self.instances_built() {
            let parent = self.scopes[inner].parent.expect("a nested lexical scope");
            self.sites_of.push(self.sites_of[parent].clone());
        }
    }

    /// The scope of the loop variables of the `foreach` of a constraint
    /// `node`, written in `scope` (IEEE 1800 §18.5.8.1), a block scope of
    /// its own as the one of the statement is. The third pass declares it
    /// the first time it reads the loop: the pass that collects the uses a
    /// wildcard import may supply reads the same names again, and that
    /// reading finds the scope and declares nothing twice.
    fn constraint_loop(&mut self, scope: ScopeId, file: FileId, node: &SyntaxNode) -> ScopeId {
        let at = (source_loc(file, node), scope);
        if let Some(&inner) = self.constraint_loops.get(&at) {
            return inner;
        }
        let inner = self.new_scope(
            ScopeKind::Block,
            None,
            Some(scope),
            Some(node.clone()),
            file,
        );
        self.constraint_loops.insert(at, inner);
        self.index_lexical_scope(inner);
        for name in node.child_nodes(NAME) {
            self.declare(inner, name.text(), SymbolKind::Var, node.clone(), file);
        }
        inner
    }

    fn reference(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: SyntaxNode,
        usage: PathUse,
        predicate: Option<(SyntaxNode, String)>,
    ) -> Vec<ResultReceiver> {
        for select in node.child_nodes(SELECT) {
            self.walk(scope, file, &select);
        }
        let reported = self.diagnostics.len();
        let (target, calls) = self.reference_path(scope, file, node.clone(), usage, predicate);
        if self.diagnostics.len() == reported {
            self.check_nettype_name(file, &node, target);
        }
        // The specialization check reads type actuals. The ordinary walk
        // reads value actuals and any nested expressions in the caller.
        for assignment in node.child_nodes(PARAM_VALUE_ASSIGNMENT) {
            self.walk(scope, file, &assignment);
        }
        calls
    }

    /// A nettype name is neither a value nor a data type (IEEE 1800
    /// §6.6.7), so an expression that names one is reported, the operand of
    /// a type query or a cast included. A declaration's type is read
    /// elsewhere.
    fn check_nettype_name(&mut self, file: FileId, node: &SyntaxNode, target: Option<Target>) {
        let Some(Target::Symbol(symbol) | Target::Member(symbol)) = target else {
            return;
        };
        if self.symbols[symbol].kind != SymbolKind::Nettype {
            return;
        }
        let parsed = path::parse(node);
        let range = parsed
            .segments
            .last()
            .map_or(node.text_range(), |segment| segment.node.text_range());
        let message = format!(
            "`{}` is a net type, not a value or a data type (§6.6.7)",
            self.symbols[symbol].name
        );
        self.error(file, range, message);
    }

    /// Resolve the path itself after its select expressions have been read.
    fn reference_path(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: SyntaxNode,
        usage: PathUse,
        mut predicate: Option<(SyntaxNode, String)>,
    ) -> (Option<Target>, Vec<ResultReceiver>) {
        if self.typed.contains(&node) || node.children().any(|child| self.typed.contains(&child)) {
            return (None, Vec::new());
        }
        let parsed = path::parse(&node);
        if self.wildcard_uses.is_some() {
            if let Some((filter, iterator)) = predicate.take() {
                self.walk_array_predicate(scope, file, filter, iterator, Vec::new(), 0);
            }
        }
        // `item` in the `with` filter of a coverpoint's bin is the
        // candidate value, which no scope declares (§19.5.1.1); in the
        // filter of a cross's bin, a coverpoint the cross lists stands for
        // the crossed value (§19.6.1.2). Either is the head of the path:
        // the selects and the members after it are the value's.
        let head = identifier_head(&parsed);
        let at = node.text_range().start;
        let iterator = self.iterator_at(scope, file, at, &parsed);
        if let Some(iterator) = iterator {
            if self.wildcard_uses.is_some() {
                return (None, Vec::new());
            }
            let (first_field, mut prefix_selects) = iterator.receiver_prefix(&parsed);
            if parsed.segments.len() > first_field {
                let iterator = iterator.clone();
                let text = if prefix_selects.index_dimension.is_some() {
                    format!("{}.index", iterator.name)
                } else {
                    iterator.name
                };
                let mut receiver = text.clone();
                let mut steps = Vec::new();
                for (index, segment) in parsed.segments.iter().enumerate().skip(first_field) {
                    let mut selects = std::mem::take(&mut prefix_selects);
                    // Each field uses the selects on the preceding segment,
                    // including those on `index` when the receiver is the key.
                    for select in &parsed.segments[index - 1].selects {
                        selects.push(select);
                    }
                    let written = format!("{}.{}", selects.written, segment.text);
                    if !selects.ranges.is_empty() {
                        selects.written.insert_str(0, &receiver);
                    }
                    receiver.push_str(&written);
                    steps.push(ResultStep {
                        expression_range: None,
                        parenthesized: None,
                        segment: segment.clone(),
                        selects,
                        call: matches!(usage, PathUse::Call | PathUse::ArrayMethod)
                            && index + 1 == parsed.segments.len(),
                        written,
                        arguments: None,
                        filter: if index + 1 == parsed.segments.len() {
                            predicate.take()
                        } else {
                            None
                        },
                        constraint: None,
                    });
                }
                let tail = ResultTail {
                    text,
                    steps,
                    path_node: Some(node),
                    dotted: 0,
                };
                return self.read_result_steps(scope, file, iterator.receivers, tail);
            }
        }
        let bound = if iterator.is_some() {
            Some(Target::Builtin)
        } else {
            head.and_then(|head| {
                self.coverage_filter_target(scope, at, &head.text, parsed.segments.len() == 1)
            })
        };
        if let Some(target) = bound {
            if self.wildcard_uses.is_some() {
                return (None, Vec::new());
            }
            self.references.push(Reference {
                node,
                scope,
                file,
                target: Some(target),
                instance: None,
                sites: Vec::new(),
            });
            return (Some(target), Vec::new());
        }
        if let Some(uses) = &mut self.wildcard_uses {
            if !self.binding_ports {
                uses.extend(Self::lexical_path_use(self.unit, scope, file, &parsed));
            }
            return (None, Vec::new());
        }
        let usage = if usage == PathUse::Value {
            *self
                .actual_uses
                .get(&(file, node.text_range()))
                .unwrap_or(&usage)
        } else {
            usage
        };
        let Resolved {
            target,
            instance,
            sites,
            calls,
            scope_arguments,
            ..
        } = self.resolve_path(scope, file, &node, &parsed, usage, None);
        if usage == PathUse::TypeQuery {
            if let Some(ty) = target.and_then(|target| {
                self.argument_type(scope, file, &node, None, target, scope_arguments)
            }) {
                self.class_type_uses
                    .insert(source_loc(file, &node), (scope, ty));
            }
        }
        self.references.push(Reference {
            node,
            scope,
            file,
            target,
            instance,
            sites,
        });
        if let Some((filter, iterator)) = predicate {
            // A locator called through a member held for the
            // specializations of a generic class reads its predicate in
            // each of them, after the member.
            let held = if calls.is_empty() {
                parsed
                    .segments
                    .last()
                    .map(|last| Use::at(file, &last.node))
                    .and_then(|last| self.held_ending_at(&last))
            } else {
                None
            };
            if let Some(held) = held {
                let predicate = Some((filter, iterator));
                if let Some(step) = self
                    .dependent_members
                    .get_mut(&held)
                    .and_then(|member| member.tail.as_mut())
                    .and_then(|tail| tail.steps.last_mut())
                {
                    step.filter = predicate;
                }
                return (target, Vec::new());
            }
            let dimension = parsed.segments.iter().rev().nth(1).map_or(0, |receiver| {
                receiver
                    .selects
                    .iter()
                    .filter(|select| !is_range(select))
                    .count()
            });
            self.walk_array_predicate(scope, file, filter, iterator, calls, dimension);
            return (target, Vec::new());
        }
        (target, calls)
    }

    fn iterator_at(
        &self,
        scope: ScopeId,
        file: FileId,
        at: TextSize,
        path: &Path,
    ) -> Option<&ArrayIterator> {
        // Scope qualifiers refer to lexical declarations, even when a package
        // or class has the same name as the locator iterator.
        let head = identifier_head(path).filter(|_| !path.links.contains(&Link::Scope))?;
        let iterator = self.array_iterators.iter().rev().find(|iterator| {
            iterator.file == file && iterator.range.contains(at) && iterator.name == head.text
        })?;
        (!self.shadowed_in_filter(scope, iterator.scope, &head.text)).then_some(iterator)
    }

    /// A bin filter reads the candidate value or a listed coverpoint in
    /// the owning covergroup, even inside a successful pattern (§19.5.1.1,
    /// §19.6.1.2).
    fn coverage_filter_target(
        &self,
        scope: ScopeId,
        at: TextSize,
        name: &str,
        bare: bool,
    ) -> Option<Target> {
        let (range, owner) = self.coverage_filter?;
        let owner = &self.symbols[owner];
        if !range.contains(at) || self.shadowed_in_filter(scope, owner.scope, name) {
            return None;
        }
        if owner.kind == SymbolKind::Coverpoint {
            return (name == "item").then_some(Target::Builtin);
        }
        if !build::cross_items(&owner.node)
            .iter()
            .any(|item| path::identifier(item).as_deref() == Some(name))
        {
            return None;
        }
        let coverpoint = self.scopes[owner.scope].coverage.get(name);
        Some(match coverpoint {
            Some(&id) if bare => Target::Symbol(id),
            _ => Target::Builtin,
        })
    }

    /// A declaration inside a filter, such as a pattern variable, hides its
    /// iterator or coverage name. The filter itself hides outer declarations.
    fn shadowed_in_filter(&self, scope: ScopeId, filter: ScopeId, name: &str) -> bool {
        std::iter::successors(Some(scope), |&id| self.scopes[id].parent)
            .take_while(|&id| id != filter)
            .any(|id| self.scopes[id].symbols.contains_key(name))
    }

    fn lexical_path_use(
        unit: ScopeId,
        scope: ScopeId,
        file: FileId,
        path: &Path,
    ) -> Option<(Use, OrderedUse)> {
        let first = path.segments.first()?;
        let (scope, segment) =
            if first.system && first.text == "$unit" && path.links.first() == Some(&Link::Scope) {
                (unit, path.segments.get(1)?)
            } else if first.system || first.keyword.is_some() {
                return None;
            } else {
                (scope, first)
            };
        Some((
            Use::at(file, &segment.node),
            OrderedUse::Name(scope, segment.text.clone()),
        ))
    }

    /// A nested class has no handle to an instance of the class that
    /// declares it, so its code reads a property of that class through an
    /// object, or reads a static one by name (IEEE 1800 §8.23): a bare name
    /// that is a non-static property of an enclosing class is an error.
    /// A member is static by the class-item qualifier `static` (§8.9,
    /// §8.10), not by the lifetime of the same spelling (§6.21). Returns
    /// whether the name was reported.
    fn check_outer_instance_property(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        symbol: SymbolId,
        name: &str,
    ) -> bool {
        let declared = &self.symbols[symbol];
        if !matches!(
            declared.kind,
            SymbolKind::Var | SymbolKind::Function | SymbolKind::Task
        ) {
            return false;
        }
        if !self.scopes[declared.scope]
            .element
            .is_some_and(|element| self.elements[element].kind == ElementKind::Class)
        {
            return false;
        }
        // The classes that enclose the reference, innermost first.
        let mut classes = Vec::new();
        let mut at = Some(scope);
        while let Some(current) = at {
            if let Some(element) = self.scopes[current]
                .element
                .filter(|&element| self.elements[element].kind == ElementKind::Class)
            {
                classes.push(element);
            }
            at = self.scopes[current].parent;
        }
        let Some((&inner, outer)) = classes.split_first() else {
            return false;
        };
        // A member the innermost class declares or inherits is its own.
        if self.tables().class_member(inner, name) == Some(symbol) {
            return false;
        }
        // Lookup found it through an enclosing class, declared there or in
        // a base class of it.
        let tables = self.tables();
        let Some(&through) = outer
            .iter()
            .find(|&&class| tables.class_member(class, name) == Some(symbol))
        else {
            return false;
        };
        // The member is static by its declaration, which `is_static_member` reads.
        if self.is_static_member(symbol) {
            return false;
        }
        let class = self.elements[through].name.clone();
        let what = if self.symbols[symbol].kind == SymbolKind::Var {
            "property"
        } else {
            "method"
        };
        self.error(
            file,
            node.text_range(),
            format!(
                "`{name}` is a {what} of the class `{class}`, which a nested class reads through an object: a nested class has no handle to an instance of its outer class, so a name that is not static does not name it ({name})"
            ),
        );
        true
    }

    /// A method of a class does not take a static lifetime (IEEE 1800
    /// §6.21): `static` after `function` or `task` is the lifetime, where
    /// the `static` of a static method stands before (§8.10). The lifetime
    /// is reported where it is written, and the method is read as declared.
    fn check_method_lifetimes(&mut self) {
        for symbol in 0..self.symbols.len() {
            let declared = &self.symbols[symbol];
            if !matches!(declared.kind, SymbolKind::Function | SymbolKind::Task) {
                continue;
            }
            let Some(class) = self.scopes[declared.scope]
                .element
                .filter(|&element| self.elements[element].kind == ElementKind::Class)
            else {
                continue;
            };
            let Some(at) = static_lifetime(&declared.node) else {
                continue;
            };
            let (file, name, class) = (
                declared.file,
                declared.name.clone(),
                self.elements[class].name.clone(),
            );
            self.error(
                file,
                at,
                format!(
                    "`{name}` is a method of the class `{class}`, which cannot have a static lifetime: `static` after `function` or `task` is the lifetime, and the `static` of a static method stands before it ({name})"
                ),
            );
        }
    }

    /// A `super.new()` call is the first statement executed in a
    /// constructor (IEEE 1800 §8.15), after its declarations. A call a
    /// statement precedes is reported at the call, in a constructor declared
    /// in its class and in one whose body is declared outside it (§8.24). A
    /// method that is not a constructor has no first statement of a
    /// constructor for the call to be, so every call in it is reported at
    /// the call, a function as a task, in the class as outside it.
    fn check_super_new_placement(&mut self) {
        let mut reports = Vec::new();
        for symbol in 0..self.symbols.len() {
            let declared = &self.symbols[symbol];
            if !matches!(declared.kind, SymbolKind::Function | SymbolKind::Task) {
                continue;
            }
            let Some(class) = self.scopes[declared.scope]
                .element
                .filter(|&element| self.elements[element].kind == ElementKind::Class)
            else {
                continue;
            };
            let class = &self.elements[class].name;
            let method = &declared.name;
            let constructor = self.is_constructor(symbol);
            let mut bodies = vec![(declared.node.clone(), declared.file)];
            if let Some((body, file, _)) = declared
                .members
                .and_then(|inner| self.out_of_block_bodies.get(&inner))
            {
                bodies.push((body.clone(), *file));
            }
            for (body, file) in bodies {
                let statements: Vec<SyntaxNode> = body.child_nodes(STMT).collect();
                let mut calls = Vec::new();
                if constructor {
                    late_super_new_calls(&statements, &mut calls);
                } else {
                    for statement in &statements {
                        calls.extend(super_new_calls_in(statement));
                    }
                }
                reports.extend(calls.into_iter().map(|call| {
                    let report = if constructor {
                        format!(
                            "`super.new()` shall be the first statement executed in the constructor of the class `{class}`, after its declarations, and a statement is executed before this one (§8.15)"
                        )
                    } else {
                        format!(
                            "`super.new()` shall be the first statement executed in a constructor of the class `{class}`, and `{method}` is not a constructor (§8.15)"
                        )
                    };
                    (file, call.text_range(), report)
                }));
            }
        }
        for (file, at, report) in reports {
            self.error(file, at, report);
        }
    }

    /// What a name resolves to. A path of one name is an ordinary
    /// reference; a path of two names or more is hierarchical
    /// ([`Self::resolve_hierarchical`]). A name written in the constraint
    /// block of an inline constraint is read in the class of the object
    /// being randomized first ([`Self::resolve_in_constraint`]).
    fn resolve_path(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        parsed: &Path,
        usage: PathUse,
        site: Option<InstanceId>,
    ) -> Resolved {
        let contexts: Vec<InlineConstraint> =
            self.inline_constraints_at(file, node).cloned().collect();
        if !contexts.is_empty() {
            return self.resolve_in_constraint(scope, file, node, parsed, usage, site, &contexts);
        }
        self.resolve_parsed(scope, file, node, parsed, usage, site)
    }

    /// The inline constraints whose constraint blocks the name `node` is
    /// written in, the innermost first.
    fn inline_constraints_at<'a>(
        &'a self,
        file: FileId,
        node: &SyntaxNode,
    ) -> impl Iterator<Item = &'a InlineConstraint> {
        let at = node.text_range().start;
        self.inline_constraints
            .iter()
            .rev()
            .filter(move |constraint| constraint.file == file && constraint.range.contains(at))
    }

    /// A name written in the constraint block of a call of `randomize()`
    /// (IEEE 1800 §18.7): `contexts` holds that constraint first and, after
    /// it, each one the call is written in. A name without a qualifier is
    /// read as a member of the object first, and where the call is written
    /// when the object has no member of the name; with an identifier list,
    /// only a name of the list is read in the object (§18.7.1). `this` and
    /// `super` name the object and its base class alone. `local::` skips
    /// the object and searches where the call is written, `local::this`
    /// being the object of that scope. A name that is no member of the
    /// object, `this` or `super` included, is reported as `x` or as
    /// `this.x` names it.
    #[allow(clippy::too_many_arguments)]
    fn resolve_in_constraint(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        parsed: &Path,
        usage: PathUse,
        site: Option<InstanceId>,
        contexts: &[InlineConstraint],
    ) -> Resolved {
        let constraint = &contexts[0];
        let first = &parsed.segments[0];
        let text = parsed.text();
        let link = parsed.links.first();
        let keyword = first.keyword.filter(|_| !first.system);
        let outside = |this: &mut Self, parsed: &Path| {
            this.resolve_outside_constraint(scope, file, node, parsed, usage, site, contexts)
        };
        match keyword {
            Some("local") if link == Some(&Link::Scope) => {
                let local = Path {
                    segments: parsed.segments[1..].to_vec(),
                    links: parsed.links[1..].to_vec(),
                };
                return outside(self, &local);
            }
            Some("this") | Some("super") if link == Some(&Link::Member) => {
                if !constraint.receivers.is_empty() {
                    let base = keyword == Some("super");
                    let before = self.diagnostics.len();
                    let read = self.references.len();
                    let receivers = if base {
                        self.base_receivers(&constraint.receivers, file, first, &text)
                    } else {
                        constraint.receivers.clone()
                    };
                    let resolved = self.read_in_object(
                        scope,
                        file,
                        node,
                        parsed,
                        usage,
                        1,
                        &receivers,
                        &ReceiverSelects::default(),
                    );
                    let deferred = parsed.segments.iter().any(|segment| {
                        self.dependent_members
                            .contains_key(&Use::at(file, &segment.node))
                    });
                    if resolved.target.is_some() || deferred {
                        return resolved;
                    }
                    self.references.truncate(read);
                    // The object has no member of the name, or the class of
                    // the object is not known. The read of a member that is
                    // not there says which value lacks it; the name is
                    // reported as one the class does not declare.
                    let member = &parsed.segments[1];
                    let reported = self.diagnostics.split_off(before);
                    let missing = format!("has no member `{}`", member.text);
                    let class = receivers
                        .iter()
                        .filter_map(|receiver| self.object_class(receiver))
                        .next()
                        .filter(|_| {
                            reported.iter().all(|diagnostic| {
                                diagnostic.range == member.node.text_range()
                                    && diagnostic.message.contains(&missing)
                            })
                        });
                    match class {
                        Some((class, _)) => {
                            let class = &self.elements[class].name;
                            self.error(
                                file,
                                member.node.text_range(),
                                format!(
                                    "`{}` is not declared in class `{class}` ({text})",
                                    member.text
                                ),
                            );
                        }
                        // The class of the object is not known, and no value
                        // says it lacks the member.
                        None if reported.is_empty() => self.error(
                            file,
                            member.node.text_range(),
                            format!(
                                "`{}` is not declared in the class of the object being randomized ({text})",
                                member.text
                            ),
                        ),
                        None => self.diagnostics.extend(reported),
                    }
                    return resolved;
                }
            }
            None if !first.system && link != Some(&Link::Scope) => {
                // A loop variable of a `foreach` of the constraint is
                // local to the loop and hides a member of the object.
                if self.declared_in_constraint(scope, constraint, &first.text) {
                    return self.resolve_parsed(scope, file, node, parsed, usage, site);
                }
                let listed = constraint
                    .listed
                    .as_ref()
                    .is_none_or(|names| names.contains(&first.text));
                if listed && !constraint.receivers.is_empty() {
                    let before = self.diagnostics.len();
                    let read = self.references.len();
                    let resolved = self.read_in_object(
                        scope,
                        file,
                        node,
                        parsed,
                        usage,
                        0,
                        &constraint.receivers,
                        &constraint.selects,
                    );
                    let held = parsed
                        .segments
                        .iter()
                        .map(|segment| Use::at(file, &segment.node))
                        .find(|at| self.dependent_members.contains_key(at));
                    if let Some(at) = held {
                        // The class of the object is known in each
                        // specialization only (§8.25): the name is read
                        // there, or where the call is written where that
                        // class has no member of it.
                        if let Some(member) = self.dependent_members.get_mut(&at) {
                            member.constraint = Some((node.clone(), usage));
                        }
                        return resolved;
                    }
                    if resolved.target.is_some() {
                        return resolved;
                    }
                    // The object has no member of the name: the diagnostics
                    // of that read are dropped, and the name is read where
                    // the call is written.
                    self.diagnostics.truncate(before);
                    self.references.truncate(read);
                }
            }
            _ => {}
        }
        outside(self, parsed)
    }

    /// Whether `name`, read in `scope`, is declared by a scope inside the
    /// constraint block of `constraint`: a loop variable of one of its
    /// `foreach` constraints (IEEE 1800 §18.5.8.1).
    fn declared_in_constraint(
        &self,
        scope: ScopeId,
        constraint: &InlineConstraint,
        name: &str,
    ) -> bool {
        std::iter::successors(Some(scope), |&scope| self.scopes[scope].parent)
            .take_while(|&scope| {
                self.scopes[scope]
                    .node
                    .as_ref()
                    .map(|node| node.text_range().start)
                    .or_else(|| self.pattern_starts.get(&scope).copied())
                    .is_some_and(|start| constraint.range.contains(start))
            })
            .any(|scope| self.scopes[scope].symbols.contains_key(name))
    }

    /// A name read where the call of the first of `contexts` is written: in
    /// the constraint block of the next one, whose object is searched first
    /// in turn, or in the scope of the call when the call is in none.
    #[allow(clippy::too_many_arguments)]
    fn resolve_outside_constraint(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        parsed: &Path,
        usage: PathUse,
        site: Option<InstanceId>,
        contexts: &[InlineConstraint],
    ) -> Resolved {
        let Some((innermost, outer)) = contexts.split_first() else {
            return self.resolve_parsed(scope, file, node, parsed, usage, site);
        };
        if outer.is_empty() {
            self.resolve_parsed(innermost.scope, file, node, parsed, usage, site)
        } else {
            self.resolve_in_constraint(scope, file, node, parsed, usage, site, outer)
        }
    }

    /// The object of `super` in an inline constraint: the base class of the
    /// class of the object randomized (IEEE 1800 §8.15, §18.7), with the
    /// arguments the derived class gives it (§8.25.1).
    fn base_receivers(
        &mut self,
        receivers: &[ResultReceiver],
        file: FileId,
        first: &Segment,
        text: &str,
    ) -> Vec<ResultReceiver> {
        let mut bases = Vec::new();
        for receiver in receivers {
            let Some((class, bindings)) = self.object_class(receiver) else {
                continue;
            };
            match self.elements[class].base {
                Some(base) => bases.push(ResultReceiver {
                    value: Some(Cursor::Scope(self.elements[base].scope, None)),
                    bindings,
                    ..ResultReceiver::default()
                }),
                None => {
                    let name = &self.elements[class].name;
                    self.error(
                        file,
                        first.node.text_range(),
                        format!(
                            "`super` is used in class `{name}`, which has no base class ({text})"
                        ),
                    );
                }
            }
        }
        bases
    }

    /// The class whose object a receiver of an inline constraint is, and
    /// what its type parameters denote there (§8.25); `None` for a value of
    /// any other type, or of a type not known here.
    fn object_class(&self, receiver: &ResultReceiver) -> Option<(ElementId, ClassBindings)> {
        match receiver.value.as_ref()? {
            Cursor::Scope(scope, _) if self.scopes[*scope].kind == ScopeKind::Class => {
                Some((self.scopes[*scope].element?, Vec::new()))
            }
            Cursor::Symbol(symbol) | Cursor::Member(symbol) => {
                let members = self.value_members(
                    *symbol,
                    &receiver.bindings,
                    None,
                    receiver.site.map(|site| site.instance),
                );
                let element = self.scopes[members.scope?].element?;
                (self.scopes[self.elements[element].scope].kind == ScopeKind::Class)
                    .then_some((element, members.bindings))
            }
            _ => None,
        }
    }

    /// The names of `parsed` from `first` on, read as members of the object
    /// an inline constraint belongs to, as the members after a call are
    /// read (IEEE 1800 §18.7): `selects` are those written on the object.
    /// The path is one reference, recorded by the caller.
    #[allow(clippy::too_many_arguments)]
    fn read_in_object(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        parsed: &Path,
        usage: PathUse,
        first: usize,
        receivers: &[ResultReceiver],
        selects: &ReceiverSelects,
    ) -> Resolved {
        let call = matches!(usage, PathUse::Call | PathUse::ArrayMethod);
        let steps = parsed
            .segments
            .iter()
            .enumerate()
            .skip(first)
            .map(|(index, segment)| ResultStep {
                expression_range: None,
                segment: segment.clone(),
                parenthesized: None,
                selects: if index == first {
                    selects.clone()
                } else {
                    ReceiverSelects::after(
                        &parsed.segments[index - 1].text,
                        &parsed.segments[index - 1].selects,
                    )
                },
                call: call && index + 1 == parsed.segments.len(),
                written: String::new(),
                arguments: None,
                filter: None,
                constraint: None,
            })
            .collect();
        let tail = ResultTail {
            text: parsed.text(),
            steps,
            path_node: Some(node.clone()),
            // The path is one reference, the one the caller records: the
            // names add none, here or after a held one (§8.25).
            dotted: parsed.segments.len() - first,
        };
        let read = self.references.len();
        let (target, calls, stepped) = if usage == PathUse::ArrayMethod && tail.steps.len() > 1 {
            // The predicate of an array method reads the receiver of the
            // method (§7.12), as the callee of an array method gives it.
            let (prefix, last) = tail.steps.split_at(tail.steps.len() - 1);
            let prefix = ResultTail {
                steps: prefix.to_vec(),
                ..tail.clone()
            };
            let (_, receivers) = self.read_result_steps(scope, file, receivers.to_vec(), prefix);
            let last = ResultTail {
                steps: last.to_vec(),
                ..tail
            };
            // The receiver is known in each specialization only (§8.25): the
            // method follows the member held there in each, with its
            // predicate, as the names after a held member of a path do.
            let held = parsed.segments[..parsed.segments.len() - 1]
                .iter()
                .map(|segment| Use::at(file, &segment.node))
                .find(|at| self.dependent_members.contains_key(at));
            match held.and_then(|at| self.dependent_members.get_mut(&at)) {
                Some(member) => {
                    let mut after = member.tail.take().unwrap_or_else(|| ResultTail {
                        steps: Vec::new(),
                        ..last.clone()
                    });
                    after.steps.extend(last.steps);
                    member.tail = Some(after);
                    (None, Vec::new(), Vec::new())
                }
                None => {
                    let (target, stepped) =
                        self.read_result_steps(scope, file, receivers.clone(), last);
                    (target, receivers, stepped)
                }
            }
        } else {
            let (target, stepped) = self.read_result_steps(scope, file, receivers.to_vec(), tail);
            let calls = stepped.clone();
            (target, calls, stepped)
        };
        let mut resolved = Resolved::single(None, None);
        resolved.sites = stepped
            .iter()
            .filter_map(|receiver| receiver.site)
            .collect();
        resolved.instance = resolved.sites.first().and_then(|first| first.descended);
        self.references.truncate(read);
        resolved.target = target;
        resolved.calls = calls;
        resolved
    }

    fn resolve_parsed(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        parsed: &Path,
        usage: PathUse,
        site: Option<InstanceId>,
    ) -> Resolved {
        let mut segments = parsed.segments.iter();
        let Some(first) = segments.next() else {
            return Resolved::single(Some(Target::Builtin), None);
        };
        if segments.next().is_none() {
            return match first.keyword {
                Some("this") | Some("super") => Resolved::single(Some(Target::Builtin), None),
                _ if first.system => Resolved::single(Some(Target::Builtin), None),
                _ => match self.read_name(scope, &first.text, file, node, site) {
                    Read::Each(_) => {
                        let mut resolved =
                            self.resolve_hierarchical(scope, file, node, parsed, usage, site);
                        // A simple expression names its declaration, including when
                        // a different bind supplies it in each enclosing instance.
                        let declaration =
                            |target: &mut Option<Target>, owner: &mut Option<InstanceId>| {
                                if let Some(Target::Instance(id)) = *target {
                                    let instance = &self.instances[id];
                                    if let Some(symbol) = instance.symbol {
                                        *target = Some(Target::Symbol(symbol));
                                        *owner = instance.parent;
                                    }
                                }
                            };
                        declaration(&mut resolved.target, &mut resolved.instance);
                        for read in &mut resolved.sites {
                            declaration(&mut read.target, &mut read.descended);
                        }
                        resolved.compact_sites()
                    }
                    Read::Shared(Ok(symbol)) => {
                        self.check_bare_member(scope, file, node, symbol, &first.text);
                        let array = self
                            .cursor_of(symbol, site)
                            .and_then(|cursor| self.array_at(&cursor, first));
                        let mut resolved = Resolved::single(Some(Target::Symbol(symbol)), site);
                        let sites = self.reference_sites(scope, &site);
                        if !first.selects.is_empty() && !sites.is_empty() {
                            let text = parsed.text();
                            let found = sites
                                .iter()
                                .map(|&reading| {
                                    let cursor = self
                                        .cursor_of(symbol, Some(reading))
                                        .unwrap_or(Cursor::Symbol(symbol));
                                    (reading, one(cursor))
                                })
                                .collect();
                            resolved = self
                                .follow_each(found, &text, true, |this, start, text, sites| {
                                    let (cursor, _) = start;
                                    let read_in = ReadIn {
                                        scope,
                                        sites,
                                        iterations: &[],
                                        trace: None,
                                    };
                                    match this.outside_last(&cursor, first, text, usage, read_in) {
                                        Some(problem) => {
                                            let (range, message) = problem.diagnostic(first);
                                            this.error(file, range, message);
                                            Resolved::single(None, None)
                                        }
                                        None => {
                                            Resolved::single(Some(Target::Symbol(symbol)), site)
                                        }
                                    }
                                })
                                .compact_sites();
                        }
                        if usage == PathUse::Call
                            && self.is_subprogram(symbol)
                            && resolved.target.is_some()
                        {
                            resolved
                                .calls
                                .push(ResultReceiver::callee(symbol, Vec::new()));
                        }
                        if usage == PathUse::Receiver && resolved.target.is_some() {
                            resolved.calls.push(ResultReceiver {
                                value: self.cursor_of(symbol, site),
                                ..ResultReceiver::default()
                            });
                        }
                        resolved.array = resolved.target.and(array);
                        resolved
                    }
                    Read::Shared(Err(miss)) => {
                        let call = matches!(usage, PathUse::Call | PathUse::ArrayMethod);
                        if matches!(miss, Miss::NotFound) {
                            if let Some(found) =
                                self.called_object_method(scope, first, file, &first.text, call)
                            {
                                return Resolved::single(found.map(|_| Target::Builtin), None);
                            }
                            // Outside a class, `randomize` is the scope
                            // randomize function (§18.12, §26.7).
                            if call && first.text == "randomize" && first.selects.is_empty() {
                                self.scope_randomize.insert(Use::at(file, &first.node));
                                return Resolved::single(Some(Target::Builtin), None);
                            }
                        }
                        let class = self.std_class(file, &first.text, &miss).filter(|_| {
                            usage == PathUse::TypeQuery || self.is_written_as_type(file, node)
                        });
                        if let Some(class) = class {
                            return Resolved::single(Some(Target::Symbol(class)), site);
                        }
                        self.miss(file, node, &first.text, miss);
                        Resolved::single(None, None)
                    }
                },
            };
        }
        self.resolve_hierarchical(scope, file, node, parsed, usage, site)
    }

    /// A path of two names or more: its first name is searched where the
    /// name is written and then upward through the instances that enclose
    /// it (§23.8), or starts from `$root`; the names after it are read from
    /// where the first one got to. The target instance of a `bind` directive
    /// is read this way with one name as well (§23.11).
    fn resolve_hierarchical(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        parsed: &Path,
        usage: PathUse,
        site: Option<InstanceId>,
    ) -> Resolved {
        if parsed.segments.is_empty() {
            return Resolved::single(None, None);
        }
        let text = parsed.text();
        // An instance select is read where the name is written, in each
        // instance of its element that reads it (§23.6). The type arguments
        // of a receiver, or of a value a member is read through, can also
        // differ in those instances, including the instances enclosing a
        // class body.
        let specialized = usage.retains_receiver()
            && self.plan.is_some()
            && !self.modules_with_type_parameters.is_empty();
        let sites = self.reference_sites(scope, &site).to_vec();
        let read_in = ReadIn {
            scope,
            sites: &sites,
            iterations: &[],
            trace: None,
        };
        let mut head = self.path_head(scope, file, node, parsed, usage, site);
        // Even readers that reach the same declaration can supply different
        // indices, or different type arguments. Keep their results separate
        // until the diagnostics are combined.
        let indexed = parsed
            .segments
            .iter()
            .any(|segment| !segment.selects.is_empty())
            || (specialized && self.read_in_each_instance(&head, usage))
            || matches!(&head, Head::Lexical(Some(Cursor::Symbol(id))) if self.pattern_varies_by_instance(*id));
        if indexed && sites.len() > 1 {
            if let Head::Lexical(Some(cursor)) = &head {
                head = Head::Downward(
                    sites
                        .iter()
                        .map(|&site| (site, one(cursor.clone())))
                        .collect(),
                );
            }
        }
        let read = |this: &mut Self, cursor, text: &str, sites: &[InstanceId]| {
            this.follow(
                cursor,
                parsed,
                node,
                file,
                text,
                usage,
                ReadIn { sites, ..read_in },
                Vec::new(),
            )
        };
        match head {
            Head::Lexical(None) => Resolved::single(None, None),
            Head::Lexical(Some(cursor)) => read(self, (cursor, None), &text, &sites),
            Head::Each(found) => self.follow_each(found, &text, indexed, read),
            Head::Downward(found) => self
                .follow_each(found, &text, indexed, read)
                .compact_sites(),
        }
    }

    /// Where the first name of a path of [`Self::resolve_hierarchical`] gets
    /// to.
    fn path_head(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        parsed: &Path,
        usage: PathUse,
        site: Option<InstanceId>,
    ) -> Head {
        let first = &parsed.segments[0];
        let text = parsed.text();
        match first.keyword {
            // `local::` is allowed in an inline constraint only, where the
            // name is read before this (IEEE 1800 Annex A, footnote 43).
            Some("local") if parsed.links.first() == Some(&Link::Scope) => {
                self.error(
                    file,
                    first.node.text_range(),
                    format!(
                        "`local::` is used outside an inline constraint of `randomize()` ({text})"
                    ),
                );
                Head::Lexical(None)
            }
            Some("this") if parsed.links.first() == Some(&Link::Member) => {
                Head::Lexical(self.class_context(scope, file, first, &text, false))
            }
            Some("super") if parsed.links.first() == Some(&Link::Member) => {
                Head::Lexical(self.class_context(scope, file, first, &text, true))
            }
            _ if first.system
                && first.text == "$unit"
                && parsed.links.first() == Some(&Link::Scope) =>
            {
                Head::Lexical(Some(Cursor::Scope(self.unit, None)))
            }
            _ if first.system && first.text == "$root" => {
                Head::Lexical(Some(Cursor::Instance(ROOT)))
            }
            _ if first.system => {
                self.error(
                    file,
                    first.node.text_range(),
                    format!(
                        "`{}` is a system name and has no member ({text})",
                        first.text
                    ),
                );
                Head::Lexical(None)
            }
            _ if parsed.links.first() == Some(&Link::Scope) => {
                self.prefix_head(scope, file, node, parsed, usage, &text, site)
            }
            _ => {
                // A name alone is looked up in the scopes around it, and only
                // a target instance is searched in the enclosing instances.
                let simple = parsed.segments.len() == 1 && self.in_bind != InBind::Instance;
                self.head(scope, file, &text, first, site, simple)
            }
        }
    }

    /// What each name of `parsed` denotes in the instance `site`, as far as
    /// the path is read there: from the start the walk of the references
    /// reads it from, past the nearer ones that lack the rest of the path
    /// (§23.8). That walk reports the path, so this reports nothing and holds
    /// nothing for the specializations: what is held here would stand for
    /// what that walk holds, for the instances the directive names alone. A
    /// name alone is looked up in the scopes around it, as that walk does.
    fn named_in_instance(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        parsed: &Path,
        usage: PathUse,
        site: InstanceId,
    ) -> Vec<Cursor> {
        if let [name] = parsed.segments.as_slice() {
            if name.system {
                return Vec::new();
            }
            let at = Use::at(file, &name.node);
            return self
                .bound_actual(scope, &name.text, at, site)
                .map_or_else(|_| Vec::new(), |symbol| vec![Cursor::Symbol(symbol)]);
        }
        let diagnostics = self.diagnostics.len();
        let references = self.references.len();
        let components = self.virtual_components.borrow().len();
        let dependent_scopes = std::mem::take(&mut self.dependent_scopes);
        let dependent_members = std::mem::take(&mut self.dependent_members);
        let scoped_members = std::mem::take(&mut self.scoped_members);
        let scope_randomize = std::mem::take(&mut self.scope_randomize);
        let starts = match self.path_head(scope, file, node, parsed, usage, Some(site)) {
            Head::Lexical(cursor) => cursor.map_or_else(Vec::new, one),
            Head::Each(found) | Head::Downward(found) => found
                .into_iter()
                .next()
                .map_or_else(Vec::new, |(_, starts)| starts),
        };
        let trace = RefCell::new(Vec::new());
        if !starts.is_empty() {
            let text = parsed.text();
            let read = |this: &mut Self, start, text: &str, sites: &[InstanceId]| {
                trace.borrow_mut().clear();
                let read_in = ReadIn {
                    scope,
                    sites,
                    iterations: &[],
                    trace: Some(&trace),
                };
                this.follow(start, parsed, node, file, text, usage, read_in, Vec::new())
            };
            let (start, ..) = self.choose(site, &starts, &text, &read);
            read(self, start, &text, &[site]);
        }
        self.diagnostics.truncate(diagnostics);
        self.references.truncate(references);
        self.virtual_components.borrow_mut().truncate(components);
        self.dependent_members = dependent_members;
        self.scoped_members = scoped_members;
        self.scope_randomize = scope_randomize;
        let held = std::mem::replace(&mut self.dependent_scopes, dependent_scopes);
        let mut named = trace.into_inner();
        // A path held at a type parameter is read no further here. A class
        // has no instances, so no name after the parameter is a level of the
        // hierarchy: what it selects is a value (§8.25).
        if !held.is_empty() {
            named.push(Cursor::Builtin);
        }
        named
    }

    /// Whether a path is read once for all the instances that read it or
    /// once in each. A call, a receiver and an array method are read in
    /// each instance whatever they start from. A value is read in each
    /// instance when its first name denotes a value or a scope in an element
    /// with a type parameter (§6.20.3). For example, `this.v` and `super.v`
    /// start at a class scope, and the enclosing module can supply the type
    /// of `v` separately in each instance.
    fn read_in_each_instance(&self, head: &Head, usage: PathUse) -> bool {
        if !matches!(usage, PathUse::Value | PathUse::TypeQuery) {
            return true;
        }
        let declared_in = |cursor: &Cursor| {
            let scope = match cursor {
                Cursor::Symbol(id) | Cursor::Member(id) => self.symbols[*id].scope,
                Cursor::Scope(scope, _) => *scope,
                _ => return false,
            };
            self.element_of(self.scope_outside_classes(scope))
                .is_some_and(|element| self.modules_with_type_parameters.contains(&element))
        };
        match head {
            Head::Lexical(cursor) => cursor.as_ref().is_some_and(declared_in),
            Head::Each(found) | Head::Downward(found) => found
                .iter()
                .any(|(_, starts)| starts.iter().any(|(cursor, _)| declared_in(cursor))),
        }
    }

    /// The names after the first, read from where the first name got to.
    /// `read_in` is where the name is written: an instance select is read
    /// there, in each instance that reads the name.
    #[allow(clippy::too_many_arguments)]
    fn follow(
        &mut self,
        start: PathStart,
        parsed: &Path,
        node: &SyntaxNode,
        file: FileId,
        text: &str,
        usage: PathUse,
        read_in: ReadIn<'_>,
        scope_arguments: ClassBindings,
    ) -> Resolved {
        self.follow_from(
            1,
            start,
            parsed,
            node,
            file,
            text,
            usage,
            read_in,
            scope_arguments,
            None,
        )
    }

    /// Continue after the prefix at `first - 1`. For a deferred path, `head`
    /// already denotes that prefix in the enclosing specialization (§8.25.1).
    #[allow(clippy::too_many_arguments)]
    fn follow_from(
        &mut self,
        first: usize,
        start: PathStart,
        parsed: &Path,
        node: &SyntaxNode,
        file: FileId,
        text: &str,
        usage: PathUse,
        read_in: ReadIn<'_>,
        scope_arguments: ClassBindings,
        enclosing: Option<&ClassBindings>,
    ) -> Resolved {
        let recorded = self.virtual_components.borrow().len();
        let readers = read_in.sites;
        let resolved = self.follow_names(
            first,
            start,
            parsed,
            node,
            file,
            text,
            usage,
            read_in,
            scope_arguments,
            enclosing,
        );
        self.read_components_in(recorded, readers);
        resolved
    }

    #[allow(clippy::too_many_arguments)]
    fn follow_names(
        &mut self,
        first: usize,
        (head, upward_owner): PathStart,
        parsed: &Path,
        node: &SyntaxNode,
        file: FileId,
        text: &str,
        usage: PathUse,
        read_in: ReadIn<'_>,
        mut scope_arguments: ClassBindings,
        enclosing: Option<&ClassBindings>,
    ) -> Resolved {
        let mut cursor = Some(head);
        let mut array_receiver = None;
        // What the type parameters of the type of the value a member is
        // read through denote (§8.25). A module value takes its initial
        // bindings from the instance that supplied its declaration.
        let mut bindings = Vec::new();
        // Preserve the declarations along a handle path. A generic method's
        // lexical bindings are only known when its specialization is checked.
        let mut handles = Vec::new();
        let mut handle_arguments = Vec::new();
        let mut forwarded_prefix = None;
        let mut explicit_scope_assignment = false;
        let mut last_instance = None;
        let mut through = None;
        let mut array = None;
        let mut stopped = false;
        let mut reached_object = false;
        let mut iterations: Vec<Iteration> = Vec::new();
        let specialized = (usage.retains_receiver() || upward_owner.is_some())
            && self.plan.is_some()
            && !self.modules_with_type_parameters.is_empty();
        for index in first..parsed.segments.len() {
            let Some(current) = cursor else {
                break;
            };
            if let Some(trace) = read_in.trace {
                trace.borrow_mut().push(current.clone());
            }
            let segment = &parsed.segments[index];
            let previous = &parsed.segments[index - 1];
            if through.is_none() {
                through = self.through(&current, previous, segment, usage);
            }
            // The last interface instance, instance array or interface port
            // the path reaches gives an actual its dimensions; a modport
            // after it selects a view of that array.
            array = self.array_at(&current, previous).or(array);
            // An index is compared in the iterations the path selected
            // before it.
            let read = ReadIn {
                iterations: &iterations,
                ..read_in
            };
            let select = self.indexed(&current, previous, text);
            if let Some(problem) = select
                .as_ref()
                .filter(|problem| self.index_reported(&current, segment, through.as_ref(), problem))
            {
                // An array actual may name the modport of a subarray (§25.3, §25.5).
                if usage == PathUse::ArrayActual
                    && index + 1 == parsed.segments.len()
                    && parsed.links[index - 1] == Link::Member
                    && matches!(problem, IndexProblem::Missing(_))
                    && matches!(current, Cursor::Instance(_) | Cursor::Interface { .. })
                {
                    match self.step_member(
                        current.clone(),
                        segment,
                        file,
                        text,
                        false,
                        &ReceiverSelects::default(),
                        &bindings,
                        read_in.scope,
                        read_in.sites.first().copied(),
                    ) {
                        view @ Some(Cursor::Modport(..)) => {
                            if let Some(problem) = self.outside(&current, previous, text, read) {
                                let (range, message) = problem.diagnostic(previous);
                                self.error(file, range, message);
                                return Resolved::single(None, last_instance);
                            }
                            cursor = view;
                            break;
                        }
                        None => return Resolved::single(None, last_instance),
                        _ => {}
                    }
                }
                let (range, message) = problem.diagnostic(previous);
                self.error(file, range, message);
                return Resolved::single(None, last_instance);
            }
            // Each index written selects an element (§23.6).
            if select.is_none() {
                if let Some(problem) = self.outside(&current, previous, text, read) {
                    let (range, message) = problem.diagnostic(previous);
                    self.error(file, range, message);
                    return Resolved::single(None, last_instance);
                }
            }
            if let Cursor::Instance(id) = current {
                last_instance = Some(id);
            }
            if let Cursor::Scope(scope, instance) = &current {
                if let [index] = previous.selects.as_slice() {
                    if self.scopes[*scope].kind == ScopeKind::GenerateLoop {
                        // The index names one iteration of the block (§27.4):
                        // what the path reads after it is declared there.
                        iterations.push(Iteration {
                            scope: *scope,
                            instance: *instance,
                            index: index.clone(),
                        });
                    }
                }
            }
            let link = parsed.links[index - 1];
            if let (true, Link::Member, Cursor::Symbol(symbol)) = (specialized, link, &current) {
                let symbol = *symbol;
                // A direct member read on an unbound type parameter already
                // visits each specialization and reports once per actual type.
                // Longer paths need the instance bindings here so they can
                // continue through the selected member.
                let deferred = parsed.segments.len() == 2
                    && matches!(usage, PathUse::Value | PathUse::TypeQuery)
                    && self.wildcard_uses.is_none()
                    && self.named_types.get(&symbol).is_some_and(|reference| {
                        !self
                            .type_parameters_read(reference, &bindings, read_in.scope)
                            .is_empty()
                    });
                if !deferred {
                    // Read the type of a module value in the instance reached
                    // by the path before substituting its class arguments. A
                    // later field can be declared in a class outside that module.
                    let receiver = ResultReceiver {
                        value: Some(current.clone()),
                        site: read_in.sites.first().copied().map(|instance| Site {
                            instance,
                            descended: last_instance,
                            target: Some(Target::Symbol(symbol)),
                        }),
                        callee_instance: last_instance.or(upward_owner),
                        bindings: bindings.clone(),
                        ..ResultReceiver::default()
                    };
                    if let Some(receiver) = self
                        .module_result_receivers(vec![receiver], read_in.scope)
                        .into_iter()
                        .next()
                    {
                        bindings = receiver.bindings;
                    }
                }
            }
            let call = matches!(usage, PathUse::Call | PathUse::ArrayMethod)
                && index == parsed.segments.len() - 1;
            if call && usage == PathUse::ArrayMethod {
                // The predicate reads elements of the object before the method.
                // Keep its bindings before the final lookup advances the cursor.
                let qualifier = self.in_generic_class(read_in.scope).then(|| HandlePath {
                    arguments: if handles.is_empty() {
                        bindings.clone()
                    } else {
                        handle_arguments.clone()
                    },
                    handles: handles.clone(),
                });
                array_receiver = Some(ResultReceiver {
                    value: Some(current.clone()),
                    bindings: bindings.clone(),
                    qualifier,
                    ..ResultReceiver::default()
                });
            }
            let stepped = match link {
                Link::Scope => {
                    // A type parameter the path reaches after `::`.
                    let reached = self.scope_parameter(&current);
                    let resumed_prefix = enclosing.is_some() && index == first;
                    if !resumed_prefix
                        && self.invalid_scope_prefix(
                            &current,
                            previous,
                            file,
                            parsed,
                            read_in.scope,
                        )
                    {
                        return Resolved::single(None, last_instance);
                    }
                    let specialized_prefix = reached.is_some() || resumed_prefix;
                    // A bare qualifier naming the receiver class denotes
                    // the current specialization, including its bases.
                    explicit_scope_assignment |= previous.assignment.is_some();
                    let current_specialization = !specialized_prefix
                        && !explicit_scope_assignment
                        && scope_arguments.is_empty()
                        && matches!(current, Cursor::Scope(scope, _) if self.scopes[scope].kind == ScopeKind::Class
                            && self.scopes[scope].element.is_some_and(|class| self.written_in_class(read_in.scope, file, &previous.node, class)));
                    // A type parameter reached after a specialization that
                    // gives it a type that is no scope, `Box#(int)::T`, is
                    // reported at the parameter as one read in each
                    // specialization is, and at the typedef of it the path
                    // names, `Box#(int)::TD` for `typedef T TD;`.
                    if let Some(symbol) = reached {
                        let reference = TypeRef {
                            shape: Default::default(),
                            name: TypeName::Symbol(symbol),
                            arguments: Vec::new(),
                        };
                        // Type substitution retains the dimensions on typedefs.
                        // The scope of an array's element cannot qualify the path.
                        let actual = self.substituted(&reference, &scope_arguments, 0);
                        let array =
                            !actual.shape.unpacked.is_empty() || !actual.shape.packed.is_empty();
                        if array || self.denoted(&actual, &[]).is_none() {
                            let alias = match &current {
                                Cursor::Symbol(written) if *written != symbol => Some(*written),
                                _ => None,
                            };
                            if let Some(message) =
                                self.not_a_scope(symbol, alias, &actual, &parsed.to_string())
                            {
                                self.error(file, previous.node.text_range(), message);
                                return Resolved::single(None, last_instance);
                            }
                        }
                    } else if self.is_array_typedef(&current, &scope_arguments) {
                        // A typedef of an array is no scope, whatever its
                        // elements are: `::` takes a class type (§8.23), and
                        // an array of class handles is not one.
                        self.error(
                            file,
                            previous.node.text_range(),
                            format!(
                                "`{}` is an array type, which is not a scope; `::` needs a package, a type or a class ({parsed})",
                                previous.text
                            ),
                        );
                        return Resolved::single(None, last_instance);
                    }
                    // Keep a qualified typedef as written for specialization discovery.
                    // Expanding Outer#(U)::Alias here can replace U with its default.
                    let alias = match current {
                        Cursor::Symbol(id)
                            if matches!(self.symbols[id].kind, SymbolKind::Typedef { .. }) =>
                        {
                            Some((id, scope_arguments.clone()))
                        }
                        _ => None,
                    };
                    let qualifier = if resumed_prefix {
                        current.clone()
                    } else {
                        let qualifier = self.scope_qualifier(
                            current.clone(),
                            previous,
                            file,
                            read_in.scope,
                            &mut scope_arguments,
                        );
                        // A later qualifier can forward another lexical argument,
                        // e.g. U::Nested#(U)::T. Read it at the same use site.
                        if let Some(enclosing) = enclosing {
                            scope_arguments =
                                self.substituted_bindings(&scope_arguments, enclosing);
                        }
                        qualifier
                    };
                    let class = match &qualifier {
                        Cursor::Scope(scope, _) if self.scopes[*scope].kind == ScopeKind::Class => {
                            self.scopes[*scope].element
                        }
                        _ => None,
                    };
                    let written = match &current {
                        Cursor::Symbol(id) => Some(*id),
                        _ => None,
                    };
                    let stepped = self.step_scope(
                        qualifier,
                        segment,
                        file,
                        parsed,
                        read_in.scope,
                        (!current_specialization).then_some(scope_arguments.as_slice()),
                    );
                    if let Some(class) = class {
                        let continues_in_scope = parsed.links.get(index) == Some(&Link::Scope)
                            && self.wildcard_uses.is_none()
                            && enclosing.is_none();
                        if self.wildcard_uses.is_none()
                            && !current_specialization
                            && !specialized_prefix
                        {
                            if let Some(symbol) = self.class_symbol(self.elements[class].scope) {
                                let (symbol, arguments) =
                                    alias.unwrap_or_else(|| (symbol, scope_arguments.clone()));
                                let reference = TypeRef {
                                    shape: Default::default(),
                                    name: TypeName::Symbol(symbol),
                                    arguments,
                                };
                                // Remember the first dependent qualifier, before a typedef
                                // or base class substitutes any intermediate arguments.
                                if continues_in_scope
                                    && forwarded_prefix.is_none()
                                    && self.uses_type_parameter(
                                        std::iter::once(&reference),
                                        read_in.scope,
                                    )
                                {
                                    forwarded_prefix =
                                        Some((index - 1, symbol, reference.arguments.clone()));
                                }
                                self.class_type_uses.insert(
                                    source_loc(file, &previous.node),
                                    (read_in.scope, reference),
                                );
                            }
                        }
                        if continues_in_scope {
                            if let Some(parameter) = stepped
                                .as_ref()
                                .and_then(|cursor| self.scope_parameter(cursor))
                                .filter(|_| current_specialization || forwarded_prefix.is_some())
                            {
                                let forwarded = forwarded_prefix.is_some();
                                let (start, prefix, bindings) =
                                    forwarded_prefix.unwrap_or((index, parameter, Vec::new()));
                                // A path held at its qualifier, `Box#(U)::TD::P`,
                                // names the typedef where it reaches it.
                                let alias = match (forwarded, stepped.as_ref()) {
                                    (false, Some(Cursor::Symbol(written)))
                                        if *written != parameter =>
                                    {
                                        Some(*written)
                                    }
                                    _ => None,
                                };
                                self.hold_parameter_path(
                                    read_in.scope,
                                    file,
                                    node,
                                    parsed,
                                    usage,
                                    text,
                                    start,
                                    segment.node.text_range(),
                                    prefix,
                                    alias,
                                    bindings,
                                );
                                return Resolved::single(None, last_instance);
                            }
                        }
                        let selects_type = stepped.as_ref().is_some_and(|cursor| match cursor {
                            Cursor::Symbol(id) => matches!(
                                self.symbols[*id].kind,
                                SymbolKind::TypeParam { .. } | SymbolKind::Typedef { .. }
                            ),
                            Cursor::Scope(scope, _) => self.scopes[*scope].kind == ScopeKind::Class,
                            _ => false,
                        });
                        if selects_type {
                            self.incomplete_type_prefix(
                                written, class, previous, node, file, parsed,
                            );
                            if !current_specialization {
                                self.bind_scope_type_defaults(class, &mut scope_arguments);
                                self.bind_class_bases(
                                    class,
                                    &mut scope_arguments,
                                    0,
                                    false,
                                    Substitution::Forwarding,
                                );
                            }
                        } else {
                            self.bind_base_parameters(class, &mut scope_arguments, 0);
                        }
                    }
                    stepped
                }
                Link::Member => {
                    forwarded_prefix = None;
                    scope_arguments.clear();
                    explicit_scope_assignment = false;
                    if self.wildcard_uses.is_none()
                        && self.member_after_type(
                            &current,
                            previous,
                            segment,
                            file,
                            text,
                            read_in.scope,
                            &bindings,
                        )
                    {
                        return Resolved::single(None, last_instance);
                    }
                    // A member read through a handle whose type a type
                    // parameter of the generic class gives, `Box#(T) b;
                    // b.item.x`, is held for the specializations of the
                    // class, as a member of a value of that type is.
                    if self.wildcard_uses.is_none()
                        && self.in_class(read_in.scope)
                        && self.held_through_handle(
                            &current,
                            &bindings,
                            &handles,
                            &handle_arguments,
                            segment,
                            previous,
                            read_in.scope,
                            file,
                            text,
                        )
                    {
                        if index + 1 < parsed.segments.len() {
                            self.hold_path_tail(parsed, index, usage, text, file, &segment.node);
                        }
                        return Resolved::single(None, last_instance);
                    }
                    self.step_member(
                        current.clone(),
                        segment,
                        file,
                        text,
                        call,
                        &ReceiverSelects::after(&previous.text, &previous.selects),
                        &bindings,
                        read_in.scope,
                        read_in.sites.first().copied(),
                    )
                }
            };
            // Once a name after the first matched an object, a structure, a
            // union, a class or a covergroup, no further upwards step is
            // taken even if the item name does not find a match (§23.8),
            // in the object or in a scope the path reads on to through it.
            reached_object |= link == Link::Member && index > 1 && self.is_object(&current);
            stopped = stepped.is_none() && reached_object;
            // A member held for the specializations of a generic class, one
            // of a value whose type a type parameter gives, ends the read
            // of the path here: the names after it are read in each
            // specialization, after the member resolves there (§8.25). A
            // module reads the names after it in each instance itself.
            if index + 1 < parsed.segments.len()
                && self.wildcard_uses.is_none()
                && self.held_for_class(&Use::at(file, &segment.node))
            {
                self.hold_path_tail(parsed, index, usage, text, file, &segment.node);
                return Resolved::single(None, last_instance);
            }
            match (link, &current, &stepped) {
                (
                    Link::Member,
                    Cursor::Symbol(handle) | Cursor::Member(handle) | Cursor::Modport(handle, _),
                    Some(Cursor::Member(member)),
                ) => {
                    if handles.is_empty() {
                        handle_arguments.clone_from(&bindings);
                    }
                    handles.push(*handle);
                    let prefix = || {
                        Some(MemberPrefix::Handles(HandlePath {
                            handles: handles.clone(),
                            arguments: handle_arguments.clone(),
                        }))
                    };
                    // A held read is checked in each specialization the
                    // design uses, not in the one written.
                    if !self
                        .dependent_members
                        .contains_key(&Use::at(file, &segment.node))
                    {
                        self.check_member_access(
                            *member,
                            read_in.scope,
                            file,
                            &segment.node,
                            text,
                            prefix,
                        );
                    }
                }
                _ => handles.clear(),
            }
            bindings = if !scope_arguments.is_empty() {
                scope_arguments.clone()
            } else if matches!(stepped, Some(Cursor::Member(_))) {
                self.type_bindings(&current, &bindings, read_in.sites.first().copied())
            } else if matches!(stepped, Some(Cursor::Symbol(_))) {
                // A value of an instance the name entered is declared
                // against the parameters of its element, read with the
                // arguments of that instance (§6.20.3, §23.6).
                self.entered_bindings(
                    &current,
                    ReadIn {
                        iterations: &iterations,
                        ..read_in
                    },
                )
            } else {
                Vec::new()
            };
            cursor = stepped;
        }
        if let Some((trace, last)) = read_in.trace.zip(cursor.as_ref()) {
            trace.borrow_mut().push(last.clone());
        }
        // The last name's own index selects an element too (§23.6).
        if let Some((current, last)) = cursor.as_ref().zip(parsed.segments.last()) {
            let read = ReadIn {
                iterations: &iterations,
                ..read_in
            };
            if let Some(problem) = self.outside_last(current, last, text, usage, read) {
                let (range, message) = problem.diagnostic(last);
                self.error(file, range, message);
                return Resolved::single(None, last_instance);
            }
        }
        // A member read through a handle is declared against what the
        // handle's type gives the class's parameters (§8.25): a `new` that
        // assigns it constructs the class that specialization names. A value
        // of an instance is declared against the type arguments of that
        // instance (§6.20.3), which a `new` assigning it constructs the
        // same way.
        if let (None, Some(Cursor::Member(symbol) | Cursor::Symbol(symbol)), Some(last)) =
            (&self.wildcard_uses, &cursor, parsed.segments.last())
        {
            let seen = self
                .member_bindings
                .entry(Use::at(file, &last.node))
                .or_default();
            let target = (*symbol, bindings.clone());
            if !seen.contains(&target) {
                seen.push(target);
            }
            for &instance in read_in.sites {
                self.bind_in_instance(Use::at(file, &last.node), instance, *symbol, &bindings);
            }
        }
        let target = cursor.as_ref().map(|cursor| match cursor {
            Cursor::Symbol(symbol) | Cursor::Modport(symbol, _) | Cursor::Elements(symbol) => {
                Target::Symbol(*symbol)
            }
            Cursor::Member(symbol) => Target::Member(*symbol),
            Cursor::Scope(scope, _) => Target::Scope(*scope),
            Cursor::Instance(instance) => Target::Instance(*instance),
            Cursor::Interface { port, .. } => Target::Symbol(*port),
            Cursor::Package(package) => Target::Scope(self.elements[*package].scope),
            Cursor::Builtin | Cursor::TriggerState | Cursor::CoverageOption(..) => Target::Builtin,
        });
        // The last name can be the array itself, as in `.p(a[0])`.
        if let Some(found) = cursor
            .as_ref()
            .zip(parsed.segments.last())
            .and_then(|(cursor, last)| self.array_at(cursor, last))
        {
            array = Some(found);
        }
        let instance = match cursor {
            Some(Cursor::Instance(id)) => Some(id),
            Some(Cursor::Interface { site, .. } | Cursor::Modport(_, site)) => site,
            _ => last_instance,
        };
        let value = match target {
            Some(Target::Symbol(id) | Target::Member(id))
                if usage == PathUse::Call && self.is_subprogram(id) =>
            {
                Some(Cursor::Member(id))
            }
            _ if usage == PathUse::Receiver => cursor,
            _ => None,
        };
        let calls = if let Some(value) = value {
            let qualifier = self.in_generic_class(read_in.scope).then(|| HandlePath {
                arguments: if handles.is_empty() {
                    bindings.clone()
                } else {
                    handle_arguments
                },
                handles,
            });
            vec![ResultReceiver {
                value: Some(value),
                bindings,
                qualifier,
                callee_instance: instance.or(upward_owner),
                ..ResultReceiver::default()
            }]
        } else {
            array_receiver.into_iter().collect()
        };
        Resolved {
            target,
            instance,
            sites: Vec::new(),
            calls,
            through,
            array,
            scope_arguments,
            stopped,
        }
    }

    /// Whether `cursor` is an object a path reached after its first name,
    /// which ends its upward search wherever the path fails after it
    /// (§23.8): a member of a value or a value itself. An instance, a
    /// subprogram, a block and a view of an interface are scopes, which the
    /// search goes on past.
    fn is_object(&self, cursor: &Cursor) -> bool {
        match cursor {
            Cursor::Member(_) => true,
            Cursor::Symbol(symbol) => !matches!(
                self.symbols[*symbol].kind,
                SymbolKind::Instance { .. }
                    | SymbolKind::CheckerInstance { .. }
                    | SymbolKind::ConditionalScope(_)
                    | SymbolKind::Function
                    | SymbolKind::Task
            ),
            _ => false,
        }
    }

    /// Whether the member a dotted path holds at `at` is held for the
    /// specializations of a generic class, which a base class of the one
    /// the path is written in may be (§8.25), and not for the instantiations
    /// of a module, whose body reads the names after it in each instance.
    fn held_for_class(&self, at: &Use) -> bool {
        self.dependent_members.get(at).is_some_and(|member| {
            member.parameters.iter().any(|&parameter| {
                self.scopes[self.symbols[parameter].scope].kind == ScopeKind::Class
            })
        })
    }

    /// Whether the member `segment` of the value `cursor` is read through
    /// a handle whose type is written with a type parameter of the generic
    /// class the path is written in, or of a base class of it (IEEE 1800
    /// §8.25), `Box #(T) b; b.item.x`: the read is held until the
    /// specializations of the class the design uses are known. A value
    /// whose own type reads a type parameter is held where the member is
    /// read.
    #[allow(clippy::too_many_arguments)]
    fn held_through_handle(
        &mut self,
        cursor: &Cursor,
        bindings: &[(SymbolId, ClassArgument)],
        handles: &[SymbolId],
        handle_arguments: &[(SymbolId, ClassArgument)],
        segment: &Segment,
        previous: &Segment,
        scope: ScopeId,
        file: FileId,
        text: &str,
    ) -> bool {
        let symbol = match cursor {
            Cursor::Symbol(symbol) | Cursor::Member(symbol) | Cursor::Modport(symbol, _) => *symbol,
            _ => return false,
        };
        let reads = self.named_types.get(&symbol).is_some_and(|reference| {
            !self
                .type_parameters_read(reference, bindings, scope)
                .is_empty()
        });
        if reads {
            return false;
        }
        let receiver = ResultReceiver {
            value: Some(cursor.clone()),
            bindings: bindings.to_vec(),
            qualifier: Some(HandlePath {
                handles: handles.to_vec(),
                arguments: handle_arguments.to_vec(),
            }),
            ..ResultReceiver::default()
        };
        let step = ResultStep {
            expression_range: None,
            segment: segment.clone(),
            parenthesized: None,
            selects: ReceiverSelects::after(&previous.text, &previous.selects),
            call: false,
            written: String::new(),
            arguments: None,
            filter: None,
            constraint: None,
        };
        self.defer_result_member(symbol, &receiver, &step, scope, file, text)
    }

    /// The names after the one at `from` in the dotted path `parsed` are
    /// what is read after the member held there: in each specialization of
    /// the generic class, after that member resolves in it (§8.25). The
    /// path is one reference, which the ordinary walk recorded.
    fn hold_path_tail(
        &mut self,
        parsed: &Path,
        from: usize,
        usage: PathUse,
        text: &str,
        file: FileId,
        held: &SyntaxNode,
    ) {
        let steps: Vec<ResultStep> = parsed
            .segments
            .iter()
            .enumerate()
            .skip(from + 1)
            .map(|(index, segment)| {
                let previous = &parsed.segments[index - 1];
                ResultStep {
                    expression_range: None,
                    segment: segment.clone(),
                    parenthesized: None,
                    selects: ReceiverSelects::after(&previous.text, &previous.selects),
                    call: matches!(usage, PathUse::Call | PathUse::ArrayMethod)
                        && index + 1 == parsed.segments.len(),
                    written: String::new(),
                    arguments: None,
                    filter: None,
                    constraint: None,
                }
            })
            .collect();
        if steps.is_empty() {
            return;
        }
        if let Some(member) = self.dependent_members.get_mut(&Use::at(file, held)) {
            member.tail = Some(ResultTail {
                text: text.to_owned(),
                dotted: steps.len(),
                steps,
                path_node: None,
            });
        }
    }

    /// The unpacked dimensions of what `cursor` denotes when it is an
    /// interface instance, an instance array or an interface port, which
    /// the actual of an interface port can be.
    fn arrayed(&self, cursor: &Cursor) -> Option<usize> {
        match cursor {
            Cursor::Instance(id) => Some(
                self.instances[*id]
                    .symbol
                    .map_or(0, |id| self.hierarchy_rank(id)),
            ),
            Cursor::Symbol(id) => matches!(
                &self.symbols[*id].kind,
                SymbolKind::Instance { gate: false, .. } | SymbolKind::InterfacePort { .. }
            )
            .then(|| self.hierarchy_rank(*id)),
            Cursor::Interface { port, .. } => Some(self.hierarchy_rank(*port)),
            _ => None,
        }
    }

    /// The array the name `segment` denotes from `cursor`: its unpacked
    /// dimensions, and how many of them the single indices written after
    /// the name select. A range select keeps its dimension (§25.3).
    fn array_at(&self, cursor: &Cursor, segment: &Segment) -> Option<Array> {
        let rank = self.arrayed(cursor)?;
        Some(Array {
            rank,
            selected: segment
                .selects
                .iter()
                .filter(|select| !is_range(select))
                .count(),
            ranges: segment
                .selects
                .iter()
                .filter(|select| is_range(select))
                .cloned()
                .collect(),
        })
    }

    /// What the name `previous` denotes that a hierarchical reference
    /// resolves through to the name `next`: an arrayed instance or a
    /// generate block, which the actual of an interface port shall not
    /// (IEEE 1800 §25.3). A modport selects a view of an interface instance
    /// array; the reference does not resolve through the array to reach it.
    fn through(
        &self,
        cursor: &Cursor,
        previous: &Segment,
        next: &Segment,
        usage: PathUse,
    ) -> Option<Through> {
        if !usage.records_through() {
            return None;
        }
        let arrayed = match cursor {
            Cursor::Instance(id) => self.instances[*id].array,
            Cursor::Symbol(id) => {
                matches!(self.symbols[*id].kind, SymbolKind::Instance { .. })
                    && self.hierarchy_rank(*id) > 0
            }
            _ => false,
        };
        let what = if arrayed {
            if self
                .instance_element(cursor)
                .is_some_and(|element| self.names_modport(element, next))
            {
                return None;
            }
            format!("the arrayed instance `{}`", previous.text)
        } else {
            match cursor {
                Cursor::Scope(scope, _)
                    if matches!(
                        self.scopes[*scope].kind,
                        ScopeKind::GenerateBlock | ScopeKind::GenerateLoop
                    ) =>
                {
                    format!("the {}", self.describe_scope(*scope))
                }
                _ => return None,
            }
        };
        Some(Through {
            what,
            at: previous.node.text_range(),
        })
    }

    /// Whether the problem with the index of `previous` is reported where
    /// the path is read. An actual of an interface port that resolves
    /// through `cursor` is illegal whatever index is written (§25.3): the
    /// path is read on to what it refers to, and the connection is refused
    /// there. Reading a data member of an interface instance array still
    /// requires an index.
    fn index_reported(
        &self,
        cursor: &Cursor,
        next: &Segment,
        through: Option<&Through>,
        problem: &IndexProblem,
    ) -> bool {
        if through.is_none() || !matches!(problem, IndexProblem::Missing(_)) {
            return true;
        }
        let Some(interface) = self
            .instance_element(cursor)
            .filter(|&id| self.is_interface(id))
        else {
            return false;
        };
        // A data member needs an element of the array. For a path into the
        // hierarchy or to a modport, keep the first forbidden hop (§25.3).
        let members = &self.scopes[self.elements[interface].scope].symbols;
        !matches!(
            members.get(&next.text).map(|&id| &self.symbols[id].kind),
            Some(
                SymbolKind::Instance { .. }
                    | SymbolKind::InterfacePort { .. }
                    | SymbolKind::Scope
                    | SymbolKind::ConditionalScope(_)
                    | SymbolKind::Modport
            )
        )
    }

    /// The element the instance `cursor` denotes.
    fn instance_element(&self, cursor: &Cursor) -> Option<ElementId> {
        match cursor {
            Cursor::Instance(id) => self.instances[*id].element,
            Cursor::Symbol(id) => match self.symbols[*id].kind {
                SymbolKind::Instance {
                    target: Some(element),
                    gate: false,
                } => Some(element),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether `segment` names a modport the interface `element` declares.
    fn names_modport(&self, element: ElementId, segment: &Segment) -> bool {
        self.is_interface(element)
            && matches!(
                self.scopes[self.elements[element].scope].symbols.get(&segment.text),
                Some(&symbol) if matches!(self.symbols[symbol].kind, SymbolKind::Modport)
            )
    }

    /// Reads the path from what each instance found. A reader whose first
    /// name several enclosing scopes have reads it from the nearest one
    /// where the whole path is read ([`Self::choose`]). Readers with the same
    /// cursor and declaring instance can share a result when they supply no
    /// indices. A diagnostic shared by only some readers names those instances.
    fn follow_each(
        &mut self,
        found: SiteStarts,
        text: &str,
        indexed: bool,
        resolve: impl Fn(&mut Self, PathStart, &str, &[InstanceId]) -> Resolved,
    ) -> Resolved {
        let total = found.len();
        // Each group: where it reads the path from, the readers it covers
        // by their index, and what it read already, when choosing the start
        // read the path.
        let mut groups: Vec<(Option<PathStart>, Vec<usize>, Option<Reading>)> = Vec::new();
        let mut by_cursor = HashMap::new();
        for (index, &(reader, ref starts)) in found.iter().enumerate() {
            let (start, reading) = if starts.len() > 1 {
                let (start, resolved, reported) = self.choose(reader, starts, text, &resolve);
                (Some(start), Some((resolved, reported)))
            } else {
                (starts.first().cloned(), None)
            };
            // A reader that chose among several starts was read on its own.
            let own = (indexed || reading.is_some()).then_some(reader);
            let group = by_cursor.entry((start.clone(), own)).or_insert_with(|| {
                groups.push((start, Vec::new(), None));
                groups.len() - 1
            });
            groups[*group].1.push(index);
            groups[*group].2 = reading;
        }
        // Each group is read on its own, and its diagnostics held back: groups
        // that fail the same way report once, naming the instances of all of
        // them (§23.8).
        let mut read = vec![None; total];
        let mut call_receivers = Vec::new();
        let mut through = None;
        let mut array = None;
        // The arguments written before the last `::` are the same in each
        // instance; keep those of the first reading for a type reference.
        let mut scope_arguments = Vec::new();
        let mut failures: Vec<Failure> = Vec::new();
        for (start, indices, reading) in groups {
            let Some(start) = start else {
                continue;
            };
            // The instances this group reads the name in.
            let sites: Vec<InstanceId> = indices.iter().map(|&index| found[index].0).collect();
            let (resolved, reported) = match reading {
                Some(reading) => reading,
                None => {
                    let before = self.diagnostics.len();
                    let resolved = resolve(self, start.clone(), text, &sites);
                    let reported: Vec<super::Diagnostic> =
                        self.diagnostics.drain(before..).collect();
                    (resolved, reported)
                }
            };
            let Resolved {
                target,
                instance,
                calls,
                through: found,
                array: found_array,
                scope_arguments: found_arguments,
                ..
            } = resolved;
            for &index in &indices {
                read[index] = Some((target, instance));
            }
            if let Some(callee) = calls.first() {
                call_receivers.resize_with(total, ResultReceiver::default);
                for &index in &indices {
                    call_receivers[index] = callee.clone();
                }
            }
            through = through.or(found);
            array = array.or(found_array);
            if scope_arguments.is_empty() {
                scope_arguments = found_arguments;
            }
            if reported.is_empty() {
                continue;
            }
            match failures
                .iter_mut()
                .find(|failure| failure.reported == reported)
            {
                Some(failure) => failure.covered.extend(indices),
                None => failures.push(Failure {
                    reported,
                    start,
                    covered: indices,
                    sites,
                }),
            }
        }
        for Failure {
            reported,
            start,
            mut covered,
            sites,
        } in failures
        {
            if covered.len() == total {
                self.diagnostics.extend(reported);
                continue;
            }
            covered.sort_unstable();
            let instances: Vec<InstanceId> = covered.iter().map(|&index| found[index].0).collect();
            let named = format!("{text} {}", self.among(&instances));
            resolve(self, start, &named, &sites);
        }
        let (target, instance) = read.first().copied().flatten().unwrap_or((None, None));
        let sites: Vec<Site> = found
            .iter()
            .cloned()
            .zip(read)
            .map(|((instance, _), read)| {
                let (target, descended) = read.unwrap_or((None, None));
                Site {
                    instance,
                    target,
                    descended,
                }
            })
            .collect();
        for (receiver, &site) in call_receivers.iter_mut().zip(&sites) {
            receiver.site = Some(site);
        }
        Resolved {
            calls: call_receivers,
            target,
            instance,
            sites,
            through,
            array,
            scope_arguments,
            stopped: false,
        }
    }

    /// Where the path is read from in the instance `reader`, among the
    /// starts `starts` its first name got to, nearest first (§23.8): the
    /// nearest one from which every name of the path is read. A scope that
    /// has the first name and not the rest does not end the search, nor
    /// does a net or a variable of the name; a value the path reaches
    /// after its first name does. When no start reads the whole path, the
    /// nearest reports what it found, as the only start would. Returns what
    /// was read from the start chosen, with the diagnostics it reported.
    fn choose(
        &mut self,
        reader: InstanceId,
        starts: &[PathStart],
        text: &str,
        resolve: &impl Fn(&mut Self, PathStart, &str, &[InstanceId]) -> Resolved,
    ) -> (PathStart, Resolved, Vec<super::Diagnostic>) {
        let mut nearest: Option<Reading> = None;
        for start in starts {
            let before = self.diagnostics.len();
            let resolved = resolve(self, start.clone(), text, &[reader]);
            let reported: Vec<super::Diagnostic> = self.diagnostics.drain(before..).collect();
            // A path held for the specializations of a class reports nothing
            // and resolves to nothing, and ends the search as well.
            let complete = resolved.target.is_some() || reported.is_empty();
            let stopped = resolved.stopped;
            if complete {
                return (start.clone(), resolved, reported);
            }
            if nearest.is_none() {
                nearest = Some((resolved, reported));
            }
            if stopped {
                break;
            }
        }
        let (resolved, reported) = nearest.expect("a reader is given at least one start");
        (starts[0].clone(), resolved, reported)
    }

    /// `in the instance `top.c``, or `in the instances `top.a.c` and
    /// `top.b.c``.
    fn among(&self, instances: &[InstanceId]) -> String {
        let paths: Vec<String> = instances
            .iter()
            .map(|&instance| self.hierarchical_path(instance))
            .collect();
        let names: Vec<&str> = paths.iter().map(String::as_str).collect();
        if names.len() == 1 {
            format!("in the instance `{}`", names[0])
        } else {
            format!("in the instances {}", join(&names))
        }
    }

    /// The path of an instance as a hierarchical name writes it, through the
    /// explicit and implicit generate block names (§27.6): `top.dead.c`, not
    /// `top.c`, when `c` is declared in the block `dead` of `top`.
    fn hierarchical_path(&self, mut instance: InstanceId) -> String {
        let mut names: Vec<&str> = Vec::new();
        while instance != ROOT {
            let node = &self.instances[instance];
            names.push(node.name.as_str());
            let blocks =
                std::iter::successors(Some(node.scope), |&scope| self.scopes[scope].parent)
                    .take_while(|&scope| self.scopes[scope].element.is_none())
                    .filter(|&scope| {
                        matches!(
                            self.scopes[scope].kind,
                            ScopeKind::GenerateBlock | ScopeKind::GenerateLoop
                        )
                    })
                    .filter_map(|scope| {
                        self.scopes[scope]
                            .name
                            .as_ref()
                            .or_else(|| self.generate_names.get(&scope))
                            .map(String::as_str)
                    });
            names.extend(blocks);
            instance = node.parent.unwrap_or(ROOT);
        }
        names.reverse();
        names.join(".")
    }

    /// The instance the element of `scope` is instantiated as; the first in
    /// the tree when the element is instantiated more than once.
    fn site(&self, scope: ScopeId) -> Option<InstanceId> {
        self.sites(scope).first().copied()
    }

    /// Instances in which this lexical scope is active, in instance-tree
    /// order. While the instantiation of a directive that names target
    /// instances is read, the scopes of the element those instances
    /// instantiate are active in those instances alone (§23.11).
    fn sites(&self, scope: ScopeId) -> &[InstanceId] {
        if let Some((element, instances)) = &self.bind_sites {
            if self.element_of(scope) == Some(*element) {
                return instances;
            }
        }
        self.sites_of.get(scope).map_or(&[], Vec::as_slice)
    }

    /// The diagnostic for an invalid or missing index before descending.
    fn indexed(&self, cursor: &Cursor, previous: &Segment, text: &str) -> Option<IndexProblem> {
        let name = &previous.text;
        let selects = &previous.selects;
        let (kind, rank) = match cursor {
            Cursor::Instance(id) => (
                "instance array",
                self.instances[*id]
                    .symbol
                    .map_or(0, |id| self.hierarchy_rank(id)),
            ),
            Cursor::Scope(scope, _) if self.scopes[*scope].kind == ScopeKind::GenerateLoop => {
                ("loop generate block", 1)
            }
            Cursor::Scope(_, _) => {
                return Some(IndexProblem::Excess(
                    selects.first()?.text_range(),
                    format!("`{name}` is not a loop generate block and cannot be indexed ({text})"),
                ))
            }
            Cursor::Interface { port, .. } => ("interface port array", self.hierarchy_rank(*port)),
            Cursor::Modport(..) => ("modport", 0),
            Cursor::Elements(id) => ("instance array", self.hierarchy_rank(*id)),
            Cursor::Symbol(id) if matches!(self.symbols[*id].kind, SymbolKind::Instance { .. }) => {
                ("instance array", self.hierarchy_rank(*id))
            }
            Cursor::Package(_) => {
                return Some(IndexProblem::Excess(
                    selects.first()?.text_range(),
                    format!("a package cannot be indexed ({text})"),
                ))
            }
            _ => return None,
        };
        if selects.len() <= rank {
            if let Some(range) = selects.iter().find(|select| is_range(select)) {
                return Some(IndexProblem::Range(
                    range.text_range(),
                    format!("a range select cannot select one element of {kind} `{name}` ({text})"),
                ));
            }
            if selects.len() == rank {
                return None;
            }
        }
        let message = index_count(kind, name, rank, selects.len(), text);
        Some(match selects.get(rank) {
            Some(extra) => IndexProblem::Excess(extra.text_range(), message),
            None => IndexProblem::Missing(message),
        })
    }

    /// At the end of an array actual, a single index can select a
    /// subarray and a range can keep its dimension (§25.3).
    fn outside_last(
        &self,
        cursor: &Cursor,
        last: &Segment,
        text: &str,
        usage: PathUse,
        read_in: ReadIn<'_>,
    ) -> Option<IndexProblem> {
        if last.selects.is_empty() {
            return None;
        }
        match self.indexed(cursor, last, text) {
            None => {}
            Some(IndexProblem::Missing(_) | IndexProblem::Range(..))
                if usage == PathUse::ArrayActual => {}
            Some(_) => return None,
        }
        self.outside(cursor, last, text, read_in)
    }

    /// The instance select of the name `previous`, when one of its indices
    /// selects no element of what `cursor` denotes: an index of an instance
    /// array or of an array of interface ports that is not one of the legal
    /// index values of the dimension it selects, the lowest or the highest
    /// index of a range select on one that is not, or an index of a loop
    /// generate block that is not a value its genvar assumed (IEEE 1800
    /// §23.6, §27.4). An index is a constant expression a hierarchical name
    /// reads where it is written, so it is compared in each instance that
    /// reads the name and, within a generate loop, in each iteration; the
    /// first index that selects nothing is reported, once in each instance.
    /// A known nonpositive indexed range width is reported at the width
    /// expression, even without the base or the extent of the dimension.
    /// `None` when no known index or width proves the select invalid, or
    /// when the name has no index. The array declaration is read in the
    /// iteration of each loop generate block an earlier index of the path
    /// selected ([`Self::in_iterations`]), and without one, where the name
    /// is written.
    fn outside(
        &self,
        cursor: &Cursor,
        previous: &Segment,
        text: &str,
        read_in: ReadIn<'_>,
    ) -> Option<IndexProblem> {
        // A name without an index selects all of what it names.
        if previous.selects.is_empty() {
            return None;
        }
        let plan = self.plan.as_ref()?;
        let (what, selected) = match cursor {
            // An instance array, declared in the instance above it.
            Cursor::Instance(id) => {
                let symbol = self.instances[*id].symbol?;
                (
                    "instance array",
                    Selected::Array {
                        declared: (self.instances[*id].parent?, self.symbols[symbol].scope),
                        dimensions: self.dimensions_of(symbol),
                    },
                )
            }
            // An array of interface ports, declared in the element of the
            // instance it is read in.
            Cursor::Interface { port, site, .. } => (
                "interface port array",
                Selected::Port {
                    port: *port,
                    instance: *site,
                },
            ),
            Cursor::Scope(scope, instance)
                if self.scopes[*scope].kind == ScopeKind::GenerateLoop =>
            {
                (
                    "loop generate block",
                    Selected::Loop {
                        construct: *self.generate_sources.get(scope)?,
                        enclosing: self.scopes[*scope].parent?,
                        instance: *instance,
                    },
                )
            }
            _ => return None,
        };
        let (written, sites) = self.select_sites(read_in);
        for &site in sites {
            let declared = self.declared_in(plan, &selected, site);
            let mut failure = None;
            for reference in self.plan_scopes_in(plan, site, written) {
                let declared = self.in_iterations(plan, &declared, site, reference, read_in);
                let legal = self.legal_values(
                    plan,
                    &selected,
                    &declared,
                    reference,
                    !read_in.iterations.is_empty(),
                );
                // A name inside a generate block is read once per
                // iteration; the iteration whose index selects nothing
                // is named.
                let block = matches!(
                    plan.scopes[reference].kind,
                    crate::elab::plan::ScopeKind::Generate { .. }
                )
                .then(|| format!(" in the generate block `{}`", plan.path(reference)))
                .unwrap_or_default();
                for (dimension, select) in previous.selects.iter().enumerate() {
                    let values = legal.get(dimension).and_then(Option::as_ref);
                    // A single index selects an element. A range select on
                    // an array names every element from its lowest to its
                    // highest index, so each of the two shall be a legal
                    // index (§23.6). A loop generate block takes none.
                    let range = is_range(select).then(|| compact(select));
                    let indices = if let Some(written) = &range {
                        if matches!(selected, Selected::Loop { .. }) {
                            continue;
                        }
                        // Width validity does not depend on the array extent.
                        match self.range_ends(plan, reference, read_in.scope, select) {
                            Some(RangeEnds::Bounds(indices)) => indices,
                            Some(RangeEnds::InvalidWidth(at, width)) => {
                                failure = Some(IndexProblem::Range(
                                    at,
                                    format!(
                                        "the indexed range select `{written}` of {what} `{}` must have a positive width, found {width} ({text}{block})",
                                        previous.text
                                    ),
                                ));
                                break;
                            }
                            None => continue,
                        }
                    } else {
                        let Some(index) = ast::exprs(select).next() else {
                            continue;
                        };
                        [self.select_index(plan, reference, read_in.scope, &index); 2]
                    };
                    let Some(values) = values else {
                        continue;
                    };
                    let Some(index) = indices.into_iter().find(|index| match index {
                        IndexRead::Unknown => false,
                        IndexRead::Overflow => true,
                        IndexRead::Index(n) => !values.contains(i128::from(*n)),
                        IndexRead::Unaddressable(n) => !values.contains(*n),
                    }) else {
                        continue;
                    };
                    let index = match index.value() {
                        Some(value) => format!("index {value}"),
                        None if range.is_some() => "an endpoint".to_owned(),
                        None => format!("index {}", compact(&ast::exprs(select).next()?)),
                    };
                    let range = range
                        .map(|written| format!("the range select `{written}` of "))
                        .unwrap_or_default();
                    failure = Some(IndexProblem::Outside(
                        select.text_range(),
                        format!(
                            "{index} of {}{what} `{}` is out of range: {} ({text}{block})",
                            range,
                            previous.text,
                            values.describe()
                        ),
                    ));
                    break;
                }
                if failure.is_some() {
                    break;
                }
            }
            if let Some(failure) = failure {
                return Some(failure);
            }
        }
        None
    }

    /// The lowest and the highest index that the range select `select`
    /// names, `[left:right]`, `[base+:width]` or `[base-:width]` (IEEE 1800
    /// §11.5.1), as the scope `scope` reads its constant expressions in the
    /// plan scope `reference` (§23.6), or the location and value of an invalid
    /// width. Sizing an interface slice and checking its endpoints use
    /// this same reading in the scope of the connection.
    fn range_ends(
        &self,
        plan: &crate::elab::plan::Plan,
        reference: crate::elab::plan::ScopeId,
        scope: ScopeId,
        select: &SyntaxNode,
    ) -> Option<RangeEnds> {
        let mut bounds = ast::exprs(select);
        let first_expr = bounds.next()?;
        let second_expr = bounds.next()?;
        let form = select
            .children_with_tokens()
            .find_map(|child| match child.kind() {
                COLON | PLUS_COLON | DASH_COLON => Some(child.kind()),
                _ => None,
            })?;
        let first = self.select_index(plan, reference, scope, &first_expr);
        let second = self.select_index(plan, reference, scope, &second_expr);
        if form == COLON {
            let mut ends = [first, second];
            if matches!((first.value(), second.value()), (Some(a), Some(b)) if a > b) {
                ends.reverse();
            }
            return Some(RangeEnds::Bounds(ends));
        }
        // A known base can be checked even if the width is unknown.
        let end = match (first.value(), second.value()) {
            (_, Some(width)) if width <= 0 => {
                return Some(RangeEnds::InvalidWidth(second_expr.text_range(), width));
            }
            (Some(base), Some(width)) => {
                let span = width - 1;
                let end = if form == PLUS_COLON {
                    base.checked_add(span)
                } else {
                    base.checked_sub(span)
                };
                end.map_or(IndexRead::Overflow, IndexRead::from)
            }
            _ if second == IndexRead::Overflow => IndexRead::Overflow,
            _ => IndexRead::Unknown,
        };
        Some(RangeEnds::Bounds(if form == PLUS_COLON {
            [first, end]
        } else {
            [end, first]
        }))
    }

    /// The plan scopes that elaborate the declaration in the instance the
    /// path reached. A lexical loop name without a bound instance uses the
    /// reading instance `site`, as an interface port does, which is declared
    /// in the element of each instance that reads it. There is one scope per
    /// iteration when an enclosing generate loop repeats the declaration.
    fn declared_in(
        &self,
        plan: &crate::elab::plan::Plan,
        selected: &Selected,
        site: InstanceId,
    ) -> Vec<crate::elab::plan::ScopeId> {
        let (instance, scope) = match selected {
            Selected::Array {
                declared: (instance, scope),
                ..
            } => (*instance, *scope),
            Selected::Port { port, instance } => {
                (instance.unwrap_or(site), self.symbols[*port].scope)
            }
            Selected::Loop {
                enclosing,
                instance,
                ..
            } => (instance.unwrap_or(site), *enclosing),
        };
        self.plan_scopes_in(plan, instance, scope)
    }

    /// The scopes among `declared` that elaborate a declaration in the
    /// iteration of each loop generate block an earlier index of the path
    /// selected, as the scope `reference` of the plan reads those indices
    /// (IEEE 1800 §23.6, §27.4): the iteration is the block whose genvar
    /// took the value of the index, below the iteration selected before it
    /// and in the instance the path reached its loop in. Every scope when
    /// the path selected none, and when the plan gives an index no value it
    /// can read or no iteration takes it; `legal_values` then needs the
    /// scopes to agree.
    fn in_iterations(
        &self,
        plan: &crate::elab::plan::Plan,
        declared: &[crate::elab::plan::ScopeId],
        site: InstanceId,
        reference: crate::elab::plan::ScopeId,
        read_in: ReadIn<'_>,
    ) -> Vec<crate::elab::plan::ScopeId> {
        // The plan scope of the iteration the path has selected so far.
        let mut reached = None;
        for iteration in read_in.iterations {
            let Some(value) = ast::exprs(&iteration.index).next().and_then(|index| {
                self.select_index(plan, reference, read_in.scope, &index)
                    .value()
            }) else {
                return declared.to_vec();
            };
            let mut blocks =
                self.plan_scopes_in(plan, iteration.instance.unwrap_or(site), iteration.scope);
            if let Some(reached) = reached {
                blocks.retain(|&block| within(plan, block, reached));
            }
            let Some(&block) = blocks
                .iter()
                .find(|&&block| plan.scopes[block].index() == Some(value))
            else {
                return declared.to_vec();
            };
            reached = Some(block);
        }
        let Some(reached) = reached else {
            return declared.to_vec();
        };
        let narrowed: Vec<_> = declared
            .iter()
            .copied()
            .filter(|&scope| within(plan, scope, reached))
            .collect();
        match narrowed.is_empty() {
            true => declared.to_vec(),
            false => narrowed,
        }
    }

    /// The legal index values of what `selected` is, for a hierarchical name
    /// written in the scope `reference` of the plan, among the scopes
    /// `declared` that elaborate its declaration: one per dimension of an
    /// instance array or of an array of interface ports, or the values the
    /// genvar of a loop generate block assumed. An array dimension has no
    /// values when its bounds are unavailable or differ across the scopes
    /// reached by the name. A loop has no result when the plan cannot run
    /// it or the scopes disagree on the values its genvar assumed.
    fn legal_values(
        &self,
        plan: &crate::elab::plan::Plan,
        selected: &Selected,
        declared: &[crate::elab::plan::ScopeId],
        reference: crate::elab::plan::ScopeId,
        pinned: bool,
    ) -> Vec<Option<Values>> {
        // The scopes that enclose the one the name is written in give the
        // values there. When none does, the name is written outside what it
        // selects, which must be the same in every scope.
        let inner: Vec<_> = declared
            .iter()
            .copied()
            .filter(|&scope| within(plan, reference, scope))
            .collect();
        let scopes = if inner.is_empty() || pinned {
            declared
        } else {
            inner.as_slice()
        };
        let Some((&first, rest)) = scopes.split_first() else {
            return Vec::new();
        };
        // The legal index values of each dimension of an array, as every one
        // of the scopes reads its constant expressions.
        let array = |dimensions: &[SyntaxNode]| {
            dimensions
                .iter()
                .map(|dimension| {
                    let (low, high) = dimension_range(plan, first, dimension)?;
                    rest.iter()
                        .all(|&scope| dimension_range(plan, scope, dimension) == Some((low, high)))
                        .then_some(Values::Between(low, high))
                })
                .collect()
        };
        match selected {
            Selected::Array { dimensions, .. } => array(dimensions),
            Selected::Port { port, .. } => array(&self.dimensions_of(*port)),
            Selected::Loop { construct, .. } => {
                let mut first: Option<Vec<i128>> = None;
                for &scope in scopes {
                    // A loop the plan could not run leaves the index values open.
                    if plan.scopes[scope]
                        .incomplete_generates
                        .iter()
                        .any(|&range| construct.contains_range(range))
                    {
                        return Vec::new();
                    }
                    let mut indices: Vec<i128> = nested_blocks(plan, &[scope], *construct)
                        .iter()
                        .filter_map(|&block| plan.scopes[block].index())
                        .collect();
                    indices.sort_unstable();
                    match &first {
                        None => first = Some(indices),
                        // Another set of index values in another scope.
                        Some(set) if *set != indices => return Vec::new(),
                        _ => {}
                    }
                }
                first.map_or_else(Vec::new, |values| vec![Some(Values::Assumed(values))])
            }
        }
    }

    /// The unpacked dimensions a declaration writes, in order: those of an
    /// instance array, of an array of interface ports or of an array
    /// variable. Instantiations and interface-typed declarators use different
    /// syntax nodes.
    pub(super) fn dimensions_of(&self, symbol: SymbolId) -> Vec<SyntaxNode> {
        self.symbols[symbol]
            .node
            .children()
            .filter(|child| {
                child.kind() == UNPACKED_DIMENSION
                    || (child.kind() == DIMENSION
                        && !matches!(self.symbols[symbol].kind, SymbolKind::Typedef { .. }))
            })
            .collect()
    }

    pub(super) fn hierarchy_rank(&self, symbol: SymbolId) -> usize {
        self.dimensions_of(symbol).len()
    }

    fn describe_scope(&self, scope: ScopeId) -> String {
        let scope = &self.scopes[scope];
        match &scope.name {
            Some(name) => format!("{} `{name}`", scope.kind.as_str()),
            None => scope.kind.as_str().to_owned(),
        }
    }

    /// The first name of `a.b`, searched where the name is written and
    /// then upward through the enclosing instances (§23.8). A generic
    /// interface port is read in each instance of the element the name is
    /// written in, through the connection of the port there (§25.3.3).
    fn head(
        &mut self,
        scope: ScopeId,
        file: FileId,
        text: &str,
        first: &Segment,
        site: Option<InstanceId>,
        simple: bool,
    ) -> Head {
        let used = self.used(file, &first.node);
        let found = match self.read_name(scope, &first.text, file, &first.node, site) {
            Read::Shared(found) => found,
            // Look for the name a `bind` directive introduces before
            // searching upward from each reader.
            Read::Each(read) => {
                let mut found = Vec::new();
                let mut missing = Vec::new();
                let mut upward = false;
                for (reader, read) in read {
                    let cursor = match read {
                        Ok(symbol) => self
                            .cursor_of(symbol, Some(reader))
                            .or(simple.then_some(Cursor::Symbol(symbol)))
                            .ok_or(Miss::NotFound),
                        Err(miss) => Err(miss),
                    };
                    let starts = match cursor {
                        Ok(cursor) => one(cursor),
                        Err(miss) => {
                            // An ambiguous name is not one the scopes lack
                            // (§26.3), and ends the search.
                            let missing_here =
                                matches!(miss, Miss::NotFound | Miss::DeclaredLater(_));
                            let starts = if simple || !missing_here {
                                Vec::new()
                            } else {
                                self.search_upward(reader, &first.text, used)
                            };
                            if starts.is_empty() {
                                missing.push((reader, miss));
                            }
                            upward |= !starts.is_empty();
                            starts
                        }
                    };
                    found.push((reader, starts));
                }
                self.miss_in(file, &first.node, &first.text, text, missing);
                // Readers that search upward can reach one declaration in
                // different instances: each keeps what it found.
                return if upward {
                    Head::Each(found)
                } else {
                    Head::Downward(found)
                };
            }
        };
        if let Ok(symbol) = found {
            self.check_bare_member(scope, file, &first.node, symbol, &first.text);
        }
        match found {
            // A conditional instantiation of a nested module or program
            // can leave a child of this name in only some parents. Look
            // for that child before searching upward from each reader.
            Ok(symbol) if matches!(self.symbols[symbol].kind, SymbolKind::Element(id) if self.is_nested(id)) =>
            {
                let mut found = Vec::new();
                let mut missing = Vec::new();
                for &reader in self.reference_sites(scope, &site) {
                    let starts = match self.cursor_of(symbol, Some(reader)) {
                        Some(cursor) => one(cursor),
                        None => self.search_upward(reader, &first.text, used),
                    };
                    if starts.is_empty() {
                        missing.push(reader);
                    }
                    found.push((reader, starts));
                }
                if !missing.is_empty() {
                    self.error(
                        file,
                        first.node.text_range(),
                        format!(
                            "`{}` is not declared {} ({text})",
                            first.text,
                            self.among(&missing)
                        ),
                    );
                }
                Head::Downward(found)
            }
            Ok(symbol) if matches!(self.symbols[symbol].kind, SymbolKind::Element(id) if self.elements[id].kind.is_instantiated()) => {
                Head::Each(self.upward(scope, file, text, first, &Miss::NotFound, site))
            }
            Ok(symbol)
                if matches!(
                    self.symbols[symbol].kind,
                    SymbolKind::InterfacePort { generic: true, .. }
                ) =>
            {
                Head::Each(self.generic_port(scope, file, text, first, symbol, site))
            }
            Ok(symbol) => match &self.symbols[symbol].kind {
                // An instance is read in an instance of the element that
                // declares it. A reference in a block that is not
                // elaborated, or in an element instantiated only in such
                // blocks, is in no instance (§27.5): nothing of its path
                // is read, as for an upward reference there.
                SymbolKind::Instance { .. } if self.reference_sites(scope, &site).is_empty() => {
                    Head::Each(Vec::new())
                }
                SymbolKind::Instance { .. }
                | SymbolKind::Scope
                | SymbolKind::InterfacePort { .. } => {
                    self.downward(scope, site, |site| self.cursor_of(symbol, site))
                }
                SymbolKind::ConditionalScope(branches) => {
                    let branch = std::iter::successors(Some(scope), |&id| self.scopes[id].parent)
                        .find(|id| branches.contains(id));
                    match branch {
                        Some(branch) => {
                            self.downward(scope, site, |site| Some(Cursor::Scope(branch, site)))
                        }
                        None => Head::Lexical(self.cursor_of(symbol, None)),
                    }
                }
                _ => Head::Lexical(self.cursor_of(symbol, None)),
            },
            Err(miss @ (Miss::NotFound | Miss::DeclaredLater(_))) => {
                Head::Each(self.upward(scope, file, text, first, &miss, site))
            }
            Err(miss) => {
                self.miss(file, &first.node, &first.text, miss);
                Head::Lexical(None)
            }
        }
    }

    /// A local instance or scope can lead to a differently connected port
    /// in each instance of the enclosing element (§25.3). A class has no
    /// instances of its own, so a name written in its body is read in each
    /// instance of the module or generate block that declares the class
    /// (§23.8 step a).
    fn downward(
        &self,
        scope: ScopeId,
        site: Option<InstanceId>,
        cursor: impl Fn(Option<InstanceId>) -> Option<Cursor>,
    ) -> Head {
        let scope = self.scope_outside_classes(scope);
        let sites = self.sites(scope);
        if site.is_none() && sites.len() > 1 {
            return Head::Downward(
                sites
                    .iter()
                    .map(|&id| (id, cursor(Some(id)).map_or_else(Vec::new, one)))
                    .collect(),
            );
        }
        Head::Lexical(cursor(site.or_else(|| self.site(scope))))
    }

    /// A connection is read in its enclosing instance. Other names are
    /// read in each active instance of the scope's element, or once from
    /// `$root` when written outside an instantiated element. A class is a
    /// scope and not a design element (§23.9, §3.2): a name written in a
    /// class body, or in a method of one, leaves the classes enclosing it
    /// in step a) of the upward search, and is read in each instance of
    /// the element that declares the outermost class, as a name written
    /// there is.
    fn reference_sites<'a>(
        &'a self,
        scope: ScopeId,
        site: &'a Option<InstanceId>,
    ) -> &'a [InstanceId] {
        if site.is_some() {
            return site.as_slice();
        }
        let scope = self.scope_outside_classes(scope);
        match self.element_of(scope) {
            Some(element)
                if !self.sites_of.is_empty() && self.elements[element].kind.is_instantiated() =>
            {
                self.sites(scope)
            }
            // A checker's names are resolved from the scope it is declared
            // in (§17.2): an upward name is searched from each instance of
            // the element that declares it.
            Some(element)
                if !self.sites_of.is_empty()
                    && self.elements[element].kind == ElementKind::Checker
                    && !self.sites(scope).is_empty() =>
            {
                self.sites(scope)
            }
            _ => &[ROOT][..],
        }
    }

    /// A generic interface port, read in each instance of the element that
    /// declares it: the interface each instance connects to the port (IEEE
    /// 1800 §25.3.3). As with an upward search, an element instantiated more
    /// than once resolves the port in each of its instances, so one member
    /// may be declared by the interface of some connections and not of
    /// others. A port nothing is connected to is reported where its member
    /// is read, in each instance that reads it.
    fn generic_port(
        &mut self,
        scope: ScopeId,
        file: FileId,
        text: &str,
        first: &Segment,
        port: SymbolId,
        site: Option<InstanceId>,
    ) -> SiteStarts {
        if self.sites_of.is_empty() {
            return Vec::new();
        }
        let sites = self.reference_sites(scope, &site).to_vec();
        let mut found = Vec::with_capacity(sites.len());
        let mut open = Vec::new();
        for site in sites {
            let cursor = match self.connection(port, site) {
                Connection::Interface(binding) => Some(Cursor::Interface {
                    port,
                    site: None,
                    binding: Some(binding),
                }),
                Connection::Open {
                    port: origin,
                    site: at,
                } => {
                    open.push((site, origin, at));
                    None
                }
                _ => None,
            };
            found.push((site, cursor.map_or_else(Vec::new, one)));
        }
        self.unconnected(file, &first.node, text, port, &open, found.len());
        found
    }

    /// The diagnostics for a generic interface port `port` whose member is
    /// read where nothing is connected to it. `open` holds each instance
    /// that reads it, with the port nothing is connected to and the instance
    /// of it: the port is this port itself, or a port of an enclosing
    /// instance it is connected on to. No instance is named when all
    /// `total` of them read so; the ones that do are named otherwise.
    fn unconnected(
        &mut self,
        file: FileId,
        node: &SyntaxNode,
        text: &str,
        port: SymbolId,
        open: &[(InstanceId, SymbolId, InstanceId)],
        total: usize,
    ) {
        let name = self.symbols[port].name.clone();
        let direct: Vec<InstanceId> = open
            .iter()
            .filter(|(_, origin, _)| *origin == port)
            .map(|(site, _, _)| *site)
            .collect();
        if !direct.is_empty() {
            let named = self.named_unless_all(&direct, total);
            self.error(
                file,
                node.text_range(),
                format!("`{name}` is a generic interface port, and nothing is connected to it{named} ({text})"),
            );
        }
        let mut passed_on: Vec<(SymbolId, InstanceId, Vec<InstanceId>)> = Vec::new();
        for &(site, origin, at) in open.iter().filter(|(_, origin, _)| *origin != port) {
            match passed_on
                .iter_mut()
                .find(|(first, instance, _)| *first == origin && *instance == at)
            {
                Some((_, _, sites)) => sites.push(site),
                None => passed_on.push((origin, at, vec![site])),
            }
        }
        for (origin, at, sites) in passed_on {
            let named = self.named_unless_all(&sites, total);
            let origin = self.symbols[origin].name.clone();
            let at = self.hierarchical_path(at);
            self.error(
                file,
                node.text_range(),
                format!(
                    "`{name}` is connected to the generic interface port `{origin}` of the instance `{at}`, which has nothing connected to it{named} ({text})"
                ),
            );
        }
    }

    /// ` in the instance `top.u``, naming each of `instances`, unless they
    /// are all the `total` instances there are.
    fn named_unless_all(&self, instances: &[InstanceId], total: usize) -> String {
        if instances.len() < total {
            format!(" {}", self.among(instances))
        } else {
            String::new()
        }
    }

    /// What the instantiation of `site` connects to the interface port `port`
    /// of its element (IEEE 1800 §25.3): an instance of an interface, a
    /// modport of one, or an interface port of the instantiating element. A
    /// named connection gives its expression; `.name` and `.*` read the name
    /// of the port where the instantiation is written (§23.3.2.3,
    /// §23.3.2.4), which no generic interface port takes (§25.3.3). An
    /// ordered connection gives the expression at the position of the port
    /// in the header (§23.3.2.1), and a blank one leaves the port
    /// unconnected. The names of the expression are read silently: its own
    /// reference says what does not resolve. The connection is the one
    /// indexed by [`Self::matched`] for this instance and header position.
    fn connection(&mut self, port: SymbolId, site: InstanceId) -> Connection {
        // A nested module can read an enclosing port directly or pass it
        // on to another instance. Both use the declaring instance's slots.
        let site = self.declaring_instance(port, site);
        let backing = self.backing_port(port);
        let open = Connection::Open {
            port: backing,
            site,
        };
        // A top-level instance has no instantiation that connects it.
        let Some(declaration) = self.instances[site].symbol else {
            return open;
        };
        // An ordered connection reaches the port at its position in the header.
        let Some(slot) = self.port_slots.get(&port) else {
            return open;
        };
        let (position, formal) = (slot.position, slot.formal);
        let name = self.symbols[formal].name.clone();
        let Some(element) = self.element_of(self.symbols[port].scope) else {
            return open;
        };
        let file = self.symbols[declaration].file;
        let instance = self.symbols[declaration].node.clone();
        let Some(matches) = self.matched(element, file, &instance) else {
            return open;
        };
        let Some(index) = matches.by_port[position] else {
            return open;
        };
        let connection = &matches.connections[index].connection;
        let key = (backing, site);
        if let Some(start) = self
            .resolving_connections
            .iter()
            .position(|entry| entry.key == key)
        {
            // Choose the same actual whichever port started the search.
            let origin = self.resolving_connections[start..]
                .iter_mut()
                .min_by_key(|entry| entry.key)
                .unwrap();
            origin.circular = true;
            return Connection::Unresolved;
        }
        self.resolving_connections.push(ActiveConnection {
            key,
            circular: false,
        });
        let scope = self.instances[site].scope;
        let expr = connection.expr();
        let binding = if connection.is_named() && connection.syntax().child_node(ARG_LIST).is_none()
        {
            self.implicit(backing, &name, site, scope, file, connection.syntax())
        } else if let Some(expr) = &expr {
            self.expression(backing, site, scope, file, expr)
        } else {
            open
        };
        if self.resolving_connections.pop().unwrap().circular {
            let at = expr
                .as_ref()
                .and_then(ast::Expr::node)
                .unwrap_or(connection.syntax());
            return Connection::Wrong(Problem {
                written: at.text().to_owned(),
                at: at.text_range(),
                kind: ProblemKind::Circular,
            });
        }
        binding
    }

    /// The interface the expression gives the port, read where the
    /// instantiation is written. Parentheses preserve what the expression
    /// denotes for the interface connection (IEEE 1800 §25.3).
    fn expression(
        &mut self,
        port: SymbolId,
        site: InstanceId,
        scope: ScopeId,
        file: FileId,
        expr: &ast::Expr,
    ) -> Connection {
        if let Some(path) = expression_path(expr) {
            return self.actual(port, site, scope, file, &path);
        }
        self.other(
            expr.text(),
            expr.text_range(),
            "not an interface instance, a modport or an interface port".to_owned(),
        )
    }

    /// `.p(expr)`: the interface the expression names, read where the
    /// instantiation is written. A hierarchical reference that resolves
    /// through an arrayed instance or a generate block is refused (IEEE
    /// 1800 §25.3).
    fn actual(
        &mut self,
        port: SymbolId,
        site: InstanceId,
        scope: ScopeId,
        file: FileId,
        expr: &SyntaxNode,
    ) -> Connection {
        let parsed = path::parse(expr);
        // Read the actual in the instance where this instantiation occurs.
        // Its own reference reports any name-resolution diagnostics.
        let enclosing = self.instances[site].parent;
        let before = self.diagnostics.len();
        let usage = if self.hierarchy_rank(port) > 0
            || self.instances[site]
                .symbol
                .is_some_and(|id| self.hierarchy_rank(id) > 0)
        {
            PathUse::ArrayActual
        } else {
            PathUse::InterfaceActual
        };
        let resolved = self.resolve_path(scope, file, expr, &parsed, usage, enclosing);
        self.diagnostics.truncate(before);
        let Some(last) = parsed.segments.last() else {
            return Connection::Unresolved;
        };
        self.classify(port, last, &parsed.text(), resolved, site, scope)
    }

    /// `.p` or `.*`: the name of the port, read where the instantiation is
    /// written (§23.3.2.3, §23.3.2.4). No implicit connection gives a
    /// generic interface port an interface (§25.3.3).
    fn implicit(
        &mut self,
        port: SymbolId,
        name: &str,
        site: InstanceId,
        scope: ScopeId,
        file: FileId,
        connection: &SyntaxNode,
    ) -> Connection {
        if matches!(
            self.symbols[port].kind,
            SymbolKind::InterfacePort { generic: true, .. }
        ) {
            return Connection::Wrong(Problem {
                written: connection.text().to_owned(),
                at: connection.text_range(),
                kind: ProblemKind::Implicit,
            });
        }
        let parent = self.instances[site].parent;
        let found = match (self.in_bind, parent) {
            (InBind::Target, Some(parent)) => {
                self.bound_actual(scope, name, Use::at(file, connection), parent)
            }
            _ => self.lookup_in(scope, name, None, parent),
        };
        let Ok(symbol) = found else {
            return Connection::Unresolved;
        };
        let last = Segment {
            text: name.to_owned(),
            node: connection.clone(),
            system: false,
            keyword: None,
            selects: Vec::new(),
            assignment: None,
        };
        let mut resolved = Resolved::single(Some(Target::Symbol(symbol)), parent);
        resolved.array = self.array_at(&Cursor::Symbol(symbol), &last);
        self.classify(port, &last, name, resolved, site, scope)
    }

    /// Whether what the expression connected to `port` gives the port an
    /// interface: `resolved` is what the expression's path resolved to, with
    /// the arrayed instance or the generate block it resolves through and
    /// the interface array it denotes, `last` its last name and `written`
    /// its text (§25.3). The port is a port of the instance `site`, and the
    /// connection is written in the scope `scope` of the instance above it.
    fn classify(
        &mut self,
        port: SymbolId,
        last: &Segment,
        written: &str,
        resolved: Resolved,
        site: InstanceId,
        scope: ScopeId,
    ) -> Connection {
        let Resolved {
            target,
            instance: owner,
            through,
            array,
            ..
        } = resolved;
        let at = At {
            read_in: owner,
            site,
            scope,
        };
        let place = last.node.text_range();
        let denoted = match target {
            Some(Target::Instance(id)) => match self.instances[id].element {
                Some(element) if self.is_interface(element) => Denoted {
                    binding: InterfaceBinding {
                        interface: element,
                        modport: None,
                        instance: Some(id),
                    },
                    what: "an instance",
                    cursor: Cursor::Instance(id),
                },
                Some(element) => return self.instance_of(element, written, place),
                None => return Connection::Unresolved,
            },
            Some(Target::Symbol(id)) => {
                let cursor = self.cursor_of(id, owner).unwrap_or(Cursor::Symbol(id));
                match &self.symbols[id].kind {
                    SymbolKind::Instance {
                        target: Some(element),
                        gate: false,
                    } if self.is_interface(*element) => Denoted {
                        binding: InterfaceBinding {
                            interface: *element,
                            modport: None,
                            instance: match cursor {
                                Cursor::Instance(site) => Some(site),
                                _ => None,
                            },
                        },
                        what: "an instance",
                        cursor,
                    },
                    SymbolKind::Instance {
                        target: Some(element),
                        gate: false,
                    } => return self.instance_of(*element, written, place),
                    SymbolKind::Instance {
                        target: None,
                        gate: false,
                    } => return Connection::Unresolved,
                    SymbolKind::Modport => {
                        let Some(interface) = self.scopes[self.symbols[id].scope].element else {
                            return Connection::Unresolved;
                        };
                        Denoted {
                            binding: InterfaceBinding {
                                interface,
                                modport: Some(self.symbols[id].name.clone()),
                                instance: owner,
                            },
                            what: "a modport",
                            cursor,
                        }
                    }
                    SymbolKind::InterfacePort { .. } => match self.port_binding(id, owner) {
                        Connection::Interface(binding) => Denoted {
                            binding,
                            what: "an interface port",
                            cursor,
                        },
                        open @ Connection::Open { .. } => {
                            // The forbidden hop is refused whatever the last
                            // name denotes (§25.3).
                            return match through {
                                Some(through) => Connection::Wrong(Problem {
                                    written: written.to_owned(),
                                    at: through.at,
                                    kind: ProblemKind::Through(through.what),
                                }),
                                None => open,
                            };
                        }
                        _ => return Connection::Unresolved,
                    },
                    SymbolKind::Element(element) => {
                        return self.other(
                            written,
                            place,
                            format!(
                                "the definition of {} `{}`, not an instance of it",
                                self.elements[*element].kind.as_str(),
                                self.elements[*element].name
                            ),
                        );
                    }
                    kind => return self.other(written, place, kind.as_str().to_owned()),
                }
            }
            Some(Target::Scope(scope)) => {
                return self.other(written, place, self.describe_scope(scope));
            }
            Some(Target::Member(_) | Target::Builtin) => {
                return self.other(written, place, "a member of a value".to_owned());
            }
            None => return Connection::Unresolved,
        };
        // The forbidden hop is refused whatever the last name denotes (§25.3).
        if let Some(through) = through {
            return Connection::Wrong(Problem {
                written: written.to_owned(),
                at: through.at,
                kind: ProblemKind::Through(through.what),
            });
        }
        self.suits(port, denoted, last, written, array, at)
    }

    /// The view exposed by a port at its declaring instance (§25.3, §25.5.3).
    /// A typed port has a declared interface even in a top-level module.
    /// Its connection may supply the modport when the declaration omits it.
    fn port_binding(&mut self, port: SymbolId, site: Option<InstanceId>) -> Connection {
        let declared = match &self.symbols[port].kind {
            SymbolKind::InterfacePort { generic: true, .. } => None,
            SymbolKind::InterfacePort {
                interface: Some(interface),
                modport,
                ..
            } => Some(Connection::Interface(InterfaceBinding {
                interface: *interface,
                modport: modport.clone(),
                instance: None,
            })),
            _ => return Connection::Unresolved,
        };
        let connected = site.map_or(Connection::Unresolved, |site| self.connection(port, site));
        match connected {
            Connection::Interface(..) => connected,
            _ => declared.unwrap_or(connected),
        }
    }

    /// The connection of an expression that names an instance of an element
    /// that is not an interface.
    fn instance_of(&self, element: ElementId, written: &str, at: super::TextRange) -> Connection {
        let element = &self.elements[element];
        self.other(
            written,
            at,
            format!(
                "an instance of {} `{}`",
                element.kind.as_str(),
                element.name
            ),
        )
    }

    /// The connection of an expression that gives an interface port no
    /// interface: it is `what`.
    fn other(&self, written: &str, at: super::TextRange, what: String) -> Connection {
        Connection::Wrong(Problem {
            written: written.to_owned(),
            at,
            kind: ProblemKind::NotAnInterface(what),
        })
    }

    /// Whether the element is an interface.
    fn is_interface(&self, element: ElementId) -> bool {
        self.elements[element].kind == ElementKind::Interface
    }

    /// Whether what the expression denotes suits the port `port`, which it
    /// does not resolve through an arrayed instance or a generate block to
    /// reach (§25.3): the port declares that interface, or, being generic,
    /// declares no modport the interface lacks (§25.3.3). An array is
    /// connected according to its shape: the actual matches the port's
    /// dimensions, or supplies one leading dimension for each dimension of
    /// the instance array before the port dimensions (§23.3.3.5). `at` is
    /// where the expression was read and the port connected.
    fn suits(
        &self,
        port: SymbolId,
        mut denoted: Denoted,
        last: &Segment,
        written: &str,
        array: Option<Array>,
        at: At,
    ) -> Connection {
        let SymbolKind::InterfacePort {
            interface: declared,
            modport,
            generic,
        } = &self.symbols[port].kind
        else {
            unreachable!("an interface port")
        };
        let wrong = |at: super::TextRange, kind: ProblemKind| {
            Connection::Wrong(Problem {
                written: written.to_owned(),
                at,
                kind,
            })
        };
        let port_rank = self.hierarchy_rank(port);
        let instance_array = self.instances[at.site]
            .symbol
            .filter(|&id| self.hierarchy_rank(id) > 0);
        if let Some(problem) = self.indexed(&denoted.cursor, last, written) {
            // An array actual may be a subarray or slice, but every supplied
            // select still needs a dimension on the declaration.
            if matches!(problem, IndexProblem::Excess(..))
                || (port_rank == 0 && instance_array.is_none())
            {
                let (at, message) = problem.diagnostic(last);
                return wrong(at, ProblemKind::Unindexed(message));
            }
        }
        if *generic {
            if let Some(modport) = modport {
                if !self.elements[denoted.binding.interface]
                    .modports
                    .contains_key(modport)
                {
                    return wrong(
                        last.node.text_range(),
                        ProblemKind::NoModport(denoted.binding.interface),
                    );
                }
            }
        } else if let Some(declared) = declared {
            if *declared != denoted.binding.interface {
                return wrong(
                    last.node.text_range(),
                    ProblemKind::OtherInterface(denoted.what, denoted.binding.interface),
                );
            }
        }
        if let Some(array) = array {
            let remaining = array.remaining();
            // IEEE 1800-2017 §23.3.3.5 and §25.3: an actual matching the
            // port is shared by every instance. Otherwise its leading
            // dimensions must match the instance array and the suffix
            // must match the port.
            let distribution = if remaining == port_rank {
                None
            } else if let Some(instance) = instance_array {
                if remaining != self.hierarchy_rank(instance) + port_rank {
                    return wrong(
                        last.node.text_range(),
                        ProblemKind::DistributionRank {
                            instance,
                            actual: remaining,
                        },
                    );
                }
                Some(instance)
            } else {
                return wrong(last.node.text_range(), ProblemKind::Dimensions(remaining));
            };
            if remaining > 0 {
                if let Some(problem) =
                    self.different_sizes(port, &denoted.cursor, &array, at, distribution)
                {
                    return wrong(last.node.text_range(), problem);
                }
            }
        }
        // A connection that names a modport names the one the port names
        // (§25.5).
        if let (Some(declared), Some(named)) = (modport, denoted.binding.modport.as_deref()) {
            if named != declared {
                return wrong(
                    last.node.text_range(),
                    ProblemKind::OtherModport {
                        interface: denoted.binding.interface,
                        declared: declared.clone(),
                        named: named.to_owned(),
                    },
                );
            }
        }
        if modport.is_some() {
            denoted.binding.modport.clone_from(modport);
        }
        Connection::Interface(denoted.binding)
    }

    /// Compare the actual's remaining dimensions with the dimensions it
    /// supplies, using the elaborated scopes to evaluate their constant
    /// expressions (IEEE 1800 §23.3.3.5). A distributed actual supplies
    /// the instance array's shape followed by the port's shape.
    ///
    /// A loop that repeats the instantiation may give the port one size in
    /// an iteration and another in the next, the actual likewise, so the
    /// port is read in the receiving instance, selects at the connection,
    /// and the actual's declared dimensions where its path resolves.
    fn different_sizes(
        &self,
        port: SymbolId,
        cursor: &Cursor,
        array: &Array,
        at: At,
        distribution: Option<SymbolId>,
    ) -> Option<ProblemKind> {
        let plan = self.plan.as_ref()?;
        let (declared, written_in) = self.declaration_of(cursor, at.read_in)?;
        let parent = self.instances[at.site].parent?;
        let scopes = Scopes {
            port: self.plan_scopes_in(plan, at.site, self.symbols[port].scope),
            connection: self.plan_scopes_in(plan, parent, at.scope),
            declared: self.plan_scopes_in(plan, written_in, self.symbols[declared].scope),
        };
        if scopes.port.is_empty() || scopes.connection.is_empty() || scopes.declared.is_empty() {
            return None;
        }
        let port_dimensions = self.dimensions_of(port);
        let instance_dimensions = distribution
            .map(|instance| self.dimensions_of(instance))
            .unwrap_or_default();
        let dimensions = self.dimensions_of(declared);
        // A single index consumes a dimension; a range keeps its dimension,
        // of the size the range selects, which is written at the connection.
        let unselected = array.selected + array.ranges.len();
        for scope in &scopes.port {
            let connection = scopes
                .connection
                .iter()
                .copied()
                .find(|connection| within(plan, *scope, *connection))?;
            let Some(declaration) = scopes.declaration_at(plan, connection) else {
                continue;
            };
            let mut actual = Vec::with_capacity(array.remaining());
            for select in &array.ranges {
                actual.push(
                    self.range_ends(plan, connection, at.scope, select)
                        .and_then(|ends| ends.size()),
                );
            }
            for dimension in dimensions.iter().skip(unselected) {
                actual.push(dimension_size(plan, declaration, dimension));
            }
            // A size the plan cannot read leaves that comparison to
            // elaboration. Each iteration uses its own connection scope.
            let Some(actual) = actual.into_iter().collect::<Option<Vec<_>>>() else {
                continue;
            };
            let prefix = instance_dimensions.len();
            let (leading, trailing) = actual.split_at_checked(prefix)?;
            if let Some(instance) = distribution {
                let expected = instance_dimensions
                    .iter()
                    .map(|dimension| dimension_size(plan, connection, dimension))
                    .collect::<Option<Vec<_>>>()?;
                if leading != expected {
                    return Some(ProblemKind::InstanceSize {
                        instance,
                        expected,
                        actual: leading.to_vec(),
                    });
                }
            }
            let port_sizes = port_dimensions
                .iter()
                .map(|dimension| dimension_size(plan, *scope, dimension))
                .collect::<Option<Vec<_>>>()?;
            if trailing != port_sizes {
                return Some(ProblemKind::Size {
                    port: port_sizes,
                    actual,
                    distributed_by: distribution,
                });
            }
        }
        None
    }

    /// The declaration whose dimensions give the actual its own, and the
    /// instance they are written in: an interface instance, or an array a
    /// modport selects a view of, is declared in the instance above it; an
    /// interface port is declared in the element of the instance it is read
    /// in.
    fn declaration_of(
        &self,
        cursor: &Cursor,
        owner: Option<InstanceId>,
    ) -> Option<(SymbolId, InstanceId)> {
        match cursor {
            Cursor::Instance(id) | Cursor::Modport(_, Some(id)) => {
                Some((self.instances[*id].symbol?, self.instances[*id].parent?))
            }
            Cursor::Interface {
                port,
                site: Some(id),
                ..
            } => Some((*port, *id)),
            Cursor::Symbol(id) => Some((*id, owner?)),
            _ => None,
        }
    }

    /// The scopes of the plan where the names scope `scope` is elaborated in
    /// the instance `instance`: those of the instance when the scope is the
    /// one of its element, else those of the generate blocks below them
    /// whose constructs enclose the scope, nested as in the source. A named
    /// block or a subprogram body is no scope of the plan: the generate
    /// blocks that enclose it are the ones looked for.
    fn plan_scopes_in(
        &self,
        plan: &crate::elab::plan::Plan,
        instance: InstanceId,
        scope: ScopeId,
    ) -> Vec<crate::elab::plan::ScopeId> {
        let Some(element) = self.instances[instance].element else {
            return Vec::new();
        };
        // The generate constructs between the element and the scope,
        // outermost first.
        let mut constructs = Vec::new();
        let mut current = scope;
        while current != self.elements[element].scope {
            if let Some(construct) = self.generate_sources.get(&current) {
                constructs.push(*construct);
            }
            let Some(parent) = self.scopes[current].parent else {
                return Vec::new();
            };
            current = parent;
        }
        constructs.reverse();
        let Some(scopes) = self.instance_scopes.get(instance) else {
            return Vec::new();
        };
        let mut scopes = scopes.clone();
        for construct in constructs {
            scopes = nested_blocks(plan, &scopes, construct);
        }
        scopes
    }

    /// The instances of the static tree that the `INSTANCE` node declares.
    fn sites_of_instance(
        &self,
        scope: ScopeId,
        file: FileId,
        instance: &SyntaxNode,
    ) -> Vec<InstanceId> {
        let symbol = instance
            .child_node(NAME)
            .and_then(|name| path::identifier(&name))
            .and_then(|name| self.scopes[scope].symbols.get(&name));
        let symbol = symbol.and_then(|&id| match self.bound.get(&id) {
            Some(bound) => bound
                .declarations
                .get(&(file, instance.text_range()))
                .copied(),
            None => (self.symbols[id].node == *instance).then_some(id),
        });
        let Some(symbol) = symbol else {
            return Vec::new();
        };
        self.sites(scope)
            .iter()
            .filter_map(|&parent| self.instance_children.get(&(parent, symbol)).copied())
            .collect()
    }

    /// What each instance of the instantiation `instance` connects to the
    /// interface port `port` (IEEE 1800 §25.3). The instances that are
    /// connected wrongly the same way are reported together, once: at the
    /// connection when all of them are, and naming the instances otherwise.
    /// An instantiation in no active generate branch has no instance to
    /// connect.
    fn check_interface_connection(
        &mut self,
        scope: ScopeId,
        file: FileId,
        instance: &SyntaxNode,
        formal: SymbolId,
        connection: &SyntaxNode,
    ) {
        if let Some(path) = ast::PortConnection::from_syntax(connection.clone())
            .expr()
            .as_ref()
            .and_then(expression_path)
        {
            // The reference walk reads the expression as the actual of the
            // port: an array actual may name a modport of a subarray (§25.3,
            // §25.5), and no actual resolves through an arrayed instance or
            // a generate block (§25.3).
            let usage = if self.hierarchy_rank(self.backing_port(formal)) > 0
                || instance.child_node(DIMENSION).is_some()
            {
                PathUse::ArrayActual
            } else {
                PathUse::InterfaceActual
            };
            self.actual_uses.insert((file, path.text_range()), usage);
        }
        let sites = self.sites_of_instance(scope, file, instance);
        let total = sites.len();
        let mut failures: Vec<(Problem, Vec<InstanceId>)> = Vec::new();
        for site in sites {
            let Connection::Wrong(problem) = self.connection(formal, site) else {
                continue;
            };
            match failures.iter_mut().find(|(first, _)| *first == problem) {
                Some((_, sites)) => sites.push(site),
                None => failures.push((problem, vec![site])),
            }
        }
        for (problem, wrong) in failures {
            let of = (wrong.len() < total).then_some(wrong.as_slice());
            self.diagnostics
                .push(self.problem(&problem, formal, of, file));
        }
    }

    /// The diagnostic of a wrong connection to the interface port `port`, at
    /// the expression or at the connection; `of` names the instances
    /// connected so when they are not all of them.
    fn problem(
        &self,
        problem: &Problem,
        formal: SymbolId,
        of: Option<&[InstanceId]>,
        file: FileId,
    ) -> super::Diagnostic {
        let name = self.symbols[formal].name.as_str();
        let port = self.backing_port(formal);
        let owner = self
            .element_of(self.symbols[port].scope)
            .map_or("", |element| self.elements[element].name.as_str());
        let SymbolKind::InterfacePort {
            interface: declared,
            modport,
            ..
        } = &self.symbols[port].kind
        else {
            unreachable!("an interface port")
        };
        let modport = modport.as_deref().unwrap_or_default();
        let named = of
            .map(|of| format!(" {}", self.among(of)))
            .unwrap_or_default();
        let written = format!("{}{named}", problem.written);
        let message = match &problem.kind {
            ProblemKind::NotAnInterface(what) => format!(
                "`{}` is {what}; the port `{name}` of `{owner}` is an interface port ({written})",
                problem.written
            ),
            ProblemKind::Circular => format!(
                "circular interface connection for port `{name}` of `{owner}` ({written})"
            ),
            ProblemKind::Unindexed(message) => message.clone(),
            ProblemKind::Implicit => format!(
                "an implicit connection cannot give the generic interface port `{name}` of `{owner}` an interface; connect it by name, `.{name}(expr)` ({written})"
            ),
            ProblemKind::OtherInterface(what, interface) => {
                let declared = declared.unwrap_or(*interface);
                format!(
                    "`{}` is {what} of interface `{}`; the port `{name}` of `{owner}` is an instance of interface `{}` ({written})",
                    problem.written,
                    self.elements[*interface].name,
                    self.elements[declared].name
                )
            }
            ProblemKind::NoModport(interface) => format!(
                "interface `{}` has no modport `{modport}`, which the port `{name}` of `{owner}` names ({written})",
                self.elements[*interface].name
            ),
            ProblemKind::OtherModport {
                interface,
                declared,
                named,
            } => format!(
                "`{}` specifies modport `{named}` of interface `{}`; the port `{name}` of `{owner}` specifies modport `{declared}`, and the two shall be identical ({written})",
                problem.written,
                self.elements[*interface].name
            ),
            ProblemKind::Through(what) => format!(
                "`{}` resolves through {what}; the actual of the interface port `{name}` of `{owner}` shall refer to an interface instance and shall not resolve through an arrayed instance or a generate block ({written})",
                problem.written
            ),
            ProblemKind::Dimensions(remaining) => {
                let actual = if *remaining == 0 {
                    "is not an array".to_owned()
                } else {
                    format!("is an array of {}", dimensions(*remaining))
                };
                format!(
                    "`{}` {actual}; the port `{name}` of `{owner}` is an array of {} of interface ports ({written})",
                    problem.written,
                    dimensions(self.hierarchy_rank(port))
                )
            }
            ProblemKind::DistributionRank { instance, actual } => {
                let instance_name = &self.symbols[*instance].name;
                let port_rank = self.hierarchy_rank(port);
                let port_shape = if port_rank == 0 {
                    "none".to_owned()
                } else {
                    dimensions(port_rank)
                };
                let actual_shape = if *actual == 0 {
                    "is not an array".to_owned()
                } else {
                    format!("is an array of {}", dimensions(*actual))
                };
                format!(
                    "`{}` {actual_shape}; the instance array `{instance_name}` of `{owner}` takes {} and the port `{name}` of `{owner}` takes {port_shape} ({written})",
                    problem.written,
                    dimensions(self.hierarchy_rank(*instance))
                )
            }
            ProblemKind::InstanceSize {
                instance,
                expected,
                actual,
            } => {
                let instance_name = &self.symbols[*instance].name;
                let count = shape(expected, "instance");
                format!(
                    "`{}` is an array of {}; the instance array `{instance_name}` of `{owner}` has {count} ({written})",
                    problem.written,
                    shape(actual, "element"),
                )
            }
            ProblemKind::Size {
                port: port_sizes,
                actual,
                distributed_by,
            } => {
                let prefix = distributed_by.map_or_else(String::new, |instance| {
                    format!(
                        ", of which the instance array `{}` of `{owner}` takes {}",
                        self.symbols[instance].name,
                        dimensions(self.hierarchy_rank(instance))
                    )
                });
                format!(
                    "`{}` is an array of {}{prefix}; the port `{name}` of `{owner}` is an array of interface ports with {} ({written})",
                    problem.written,
                    shape(actual, "element"),
                    shape(port_sizes, "element")
                )
            }
        };
        super::Diagnostic {
            file,
            range: problem.at,
            message,
        }
    }

    /// Upward name referencing, through each instance of the element the
    /// name is written in: the scopes that enclose the instance, instance by
    /// instance, then the top-level instances under `$root` (IEEE 1800
    /// §23.8). Each instance that has the name in several scopes keeps them
    /// all, nearest first ([`Self::search_upward`]), and the path is read
    /// from the nearest one that reads it whole ([`Self::choose`]). An
    /// element instantiated in more than one place resolves the name in
    /// each of its instances, so one name may be found by some and not by
    /// others; each that does not find it is reported. `miss` is why the
    /// scopes where the name is written did not find it: a declaration that
    /// follows the use is the reason to give when no instance finds the
    /// name either.
    fn upward(
        &mut self,
        scope: ScopeId,
        file: FileId,
        text: &str,
        first: &Segment,
        miss: &Miss,
        site: Option<InstanceId>,
    ) -> SiteStarts {
        let name = first.text.as_str();
        let sites = self.reference_sites(scope, &site).to_vec();
        let mut found: SiteStarts = sites
            .iter()
            .map(|&site| {
                (
                    site,
                    self.search_upward(site, name, self.used(file, &first.node)),
                )
            })
            .collect();
        // `get_randstate.len()` in a class reads the result of the method
        // built into its object where nothing else declares the name.
        if matches!(miss, Miss::NotFound) && found.iter().any(|(_, starts)| starts.is_empty()) {
            if let Some(method) = self.called_object_method(scope, first, file, text, false) {
                let start = method.map_or_else(Vec::new, one);
                for (_, starts) in &mut found {
                    if starts.is_empty() {
                        starts.clone_from(&start);
                    }
                }
                return found;
            }
        }
        let missing: Vec<InstanceId> = found
            .iter()
            .filter(|(_, starts)| starts.is_empty())
            .map(|&(reader, _)| reader)
            .collect();
        let reason = if self.in_bind == InBind::Instance {
            BIND_TARGET
        } else {
            "no declaration in this scope, its enclosing scopes, `$unit`, a package import or an enclosing instance"
        };
        let message = match miss {
            Miss::DeclaredLater(symbol) if missing.len() == sites.len() => {
                Some(format!("{} ({text})", self.used_before(*symbol, file)))
            }
            _ if missing.is_empty() => None,
            // The package name space is apart from the names a dotted
            // name searches (§3.13, §23.6); a package is read with `::`.
            _ if missing.len() == sites.len()
                && self.in_bind != InBind::Instance
                && self.package_seen(file, name).is_some() =>
            {
                Some(format!(
                    "`{name}` is a package; its names are read with `::` ({text})"
                ))
            }
            _ if missing.len() == sites.len() => {
                Some(format!("`{name}` is not declared: {reason} ({text})"))
            }
            _ => {
                let where_ = self.among(&missing);
                Some(format!(
                    "`{name}` is not declared {where_}: {reason} ({text})"
                ))
            }
        };
        if let Some(message) = message {
            self.error(file, first.node.text_range(), message);
        }
        found
    }

    /// The upward search of `name` from the instance `site` (IEEE 1800
    /// §23.8): each place the name is found, nearest first, and with a
    /// value, the instance whose arguments supply its type. In each
    /// instance, the instance itself when it, or its element, has the
    /// name; then what the scopes around the instance declared in it have,
    /// up to its element. A scope that has the name and not the rest of a
    /// path does not end the search, so all of them are kept, and the last
    /// is the top-level instance of the name. In `site` itself the search
    /// is over the scopes the name is written in, so a declaration that
    /// follows the use at `used` is not visible there either (§6.5, §23.7).
    fn search_upward(&self, site: InstanceId, name: &str, used: Option<Use>) -> Vec<PathStart> {
        let mut starts = Vec::new();
        let mut current = site;
        while current != ROOT {
            let instance = &self.instances[current];
            let itself = instance.name == name
                || instance
                    .element
                    .is_some_and(|id| self.elements[id].name == name);
            if itself {
                starts.push((Cursor::Instance(current), None));
            }
            let mut lexical = Some(instance.scope);
            while let Some(id) = lexical {
                let declared = self.scopes[id].symbols.get(name).and_then(|&symbol| {
                    instance
                        .parent
                        .map_or(Some(symbol), |parent| self.declaration_in(symbol, parent))
                });
                if let Some(symbol) = declared.filter(|&symbol| {
                    current != site || declared_before(&self.tables(), id, symbol, used)
                }) {
                    if let Some(cursor) = self.cursor_of(symbol, instance.parent) {
                        // The instance itself, found again by its declaration.
                        let again =
                            itself && matches!(cursor, Cursor::Instance(id) if id == current);
                        if !again {
                            let upward_owner = instance.parent.filter(|&owner| {
                                matches!(cursor, Cursor::Symbol(_))
                                    && self.instances[owner].element.is_some_and(|el| {
                                        self.modules_with_type_parameters.contains(&el)
                                    })
                            });
                            starts.push((cursor, upward_owner));
                        }
                    }
                }
                if self.scopes[id].element.is_some() {
                    break;
                }
                lexical = self.scopes[id].parent;
            }
            current = instance.parent.unwrap_or(ROOT);
        }
        // The top-level instance of the name, unless the search reached it.
        if let Some(child) = self.children_of_root(name) {
            let reached = starts
                .iter()
                .any(|(cursor, _)| matches!(cursor, Cursor::Instance(id) if *id == child));
            if !reached {
                starts.push((Cursor::Instance(child), None));
            }
        }
        starts
    }

    /// The instance directly under `$root` named `name`.
    fn children_of_root(&self, name: &str) -> Option<InstanceId> {
        self.instances
            .iter()
            .enumerate()
            .find(|(_, instance)| instance.parent == Some(ROOT) && instance.name == name)
            .map(|(id, _)| id)
    }

    /// Where the name before `::` gets to, in each instance that reads it: a
    /// name a `bind` directive introduces in one instance hides no package in
    /// another, nor from a connection before it (IEEE 1800 §23.7.1, §23.11).
    #[allow(clippy::too_many_arguments)]
    fn prefix_head(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        parsed: &Path,
        usage: PathUse,
        text: &str,
        site: Option<InstanceId>,
    ) -> Head {
        let first = &parsed.segments[0];
        let name = first.text.as_str();
        let read = match self.read_name(scope, name, file, &first.node, site) {
            Read::Shared(found) => {
                let found = self.prefix_or_package(file, name, found);
                let cursor = self.scope_link(scope, file, node, parsed, usage, text, found);
                return Head::Lexical(cursor);
            }
            Read::Each(read) => read,
        };
        // What the name is, each with the readers it is that in.
        let mut groups: Vec<(Result<SymbolId, Miss>, Vec<InstanceId>)> = Vec::new();
        for (reader, found) in &read {
            let found = self.prefix_or_package(file, name, found.clone());
            match groups.iter_mut().find(|(other, _)| *other == found) {
                Some((_, readers)) => readers.push(*reader),
                None => groups.push((found, vec![*reader])),
            }
        }
        if let [(found, _)] = groups.as_slice() {
            let found = found.clone();
            let cursor = self.scope_link(scope, file, node, parsed, usage, text, found);
            return Head::Lexical(cursor);
        }
        let mut cursors = BTreeMap::new();
        for (found, readers) in groups {
            let cursor = match found {
                Err(miss) if !self.definitions.contains_key(name) => {
                    let missing = readers.iter().map(|&id| (id, miss.clone())).collect();
                    self.miss_in(file, &first.node, name, text, missing);
                    None
                }
                found => {
                    let text = format!("{text} {}", self.among(&readers));
                    self.scope_link(scope, file, node, parsed, usage, &text, found)
                }
            };
            cursors.extend(readers.into_iter().map(|reader| (reader, cursor.clone())));
        }
        let starts = read
            .into_iter()
            .map(|(reader, _)| (reader, cursors[&reader].clone().map_or_else(Vec::new, one)))
            .collect();
        Head::Downward(starts)
    }

    /// What the name after `::` is read in, where the name before it is
    /// `found`. A type parameter of a generic
    /// class, or of an element with a type parameter, is the class each
    /// specialization or instantiation gives it (IEEE 1800 §8.25, §6.20.3):
    /// the path is held until those are known and read in each of them. A
    /// type parameter of the compilation unit is held too and read from
    /// the type its default names, as one of a package is. A typedef of
    /// such a parameter is another name of the type it gives (§6.18), so
    /// a path held at one is held at the parameter it names.
    #[allow(clippy::too_many_arguments)]
    fn scope_link(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        parsed: &Path,
        usage: PathUse,
        text: &str,
        found: Result<SymbolId, Miss>,
    ) -> Option<Cursor> {
        let first = &parsed.segments[0];
        // What the scope rules resolve is the name before `::`, and what
        // they do not is a package (§23.7.1). A declaration that is no
        // scope is still what the name is there, so it hides a package
        // of its name, which the report says. The lookup of a `bind`
        // directive stops before the names of the compilation unit, which
        // the directive does not see (§23.11); a package is none of them
        // (§3.13), so the directive names it by the same rule.
        let hidden = |this: &Self| {
            this.package_named(&first.text).map_or_else(String::new, |_| {
                format!(
                    ", and this declaration hides package `{}`: a prefix the scope rules resolve is not looked up among the packages (§23.7.1)",
                    first.text
                )
            })
        };
        match found {
            Ok(symbol) => match self.symbols[symbol].kind.clone() {
                SymbolKind::Typedef { .. }
                    if self.wildcard_uses.is_none()
                        && self
                            .parameter_named_by(symbol)
                            .is_some_and(|parameter| self.parameter_path_is_held(parameter)) =>
                {
                    let parameter = self.parameter_named_by(symbol)?;
                    self.hold_parameter_path(
                        scope,
                        file,
                        node,
                        parsed,
                        usage,
                        text,
                        0,
                        first.node.text_range(),
                        parameter,
                        Some(symbol),
                        Vec::new(),
                    );
                    None
                }
                SymbolKind::Element(element)
                    if self.elements[element].kind == ElementKind::Package =>
                {
                    Some(Cursor::Package(element))
                }
                SymbolKind::Element(element)
                    if self.elements[element].kind == ElementKind::Class =>
                {
                    Some(Cursor::Scope(self.elements[element].scope, None))
                }
                SymbolKind::Typedef {
                    members: Some(members),
                } if self.scopes[members].kind == ScopeKind::Class => Some(Cursor::Symbol(symbol)),
                SymbolKind::Typedef {
                    members: Some(members),
                } => Some(Cursor::Scope(members, None)),
                // A declaration can follow a class typedef before the pass
                // has populated the typedef's cached member scope.
                SymbolKind::Typedef { members: None }
                    if self
                        .named_types
                        .get(&symbol)
                        .cloned()
                        .is_some_and(|reference| {
                            self.typedef_base(&reference, &[], 0).is_some()
                        }) =>
                {
                    Some(Cursor::Symbol(symbol))
                }
                // A covergroup type, a coverpoint or a cross is read after
                // `::` (§19.5, §19.6, §8.23).
                SymbolKind::Covergroup | SymbolKind::Coverpoint | SymbolKind::Cross => {
                    Some(Cursor::Symbol(symbol))
                }
                SymbolKind::TypeParam { .. }
                    if self.wildcard_uses.is_none() && self.parameter_path_is_held(symbol) =>
                {
                    self.hold_parameter_path(
                        scope,
                        file,
                        node,
                        parsed,
                        usage,
                        text,
                        0,
                        first.node.text_range(),
                        symbol,
                        None,
                        Vec::new(),
                    );
                    None
                }
                SymbolKind::Element(element) => {
                    let what = self.elements[element].kind.with_article();
                    let hidden = hidden(self);
                    self.error(
                        file,
                        first.node.text_range(),
                        format!(
                            "`{}` is {what}, not a package, a type or a class{hidden} ({text})",
                            first.text
                        ),
                    );
                    None
                }
                _ => {
                    let what = self.symbols[symbol].kind.as_str();
                    let hidden = hidden(self);
                    self.error(
                        file,
                        first.node.text_range(),
                        format!(
                            "`{}` is {what}; `::` needs a package, a type or a class{hidden} ({text})",
                            first.text
                        ),
                    );
                    None
                }
            },
            Err(Miss::NotFound) if self.definitions.contains_key(&first.text) => {
                // A definition is not a value; `::` cannot reach through it.
                let SymbolKind::Element(element) = self.symbols[self.definitions[&first.text]].kind
                else {
                    return None;
                };
                let what = self.elements[element].kind.with_article();
                self.error(
                    file,
                    first.node.text_range(),
                    format!(
                        "`{}` is {what}, not a package, a type or a class ({text})",
                        first.text
                    ),
                );
                None
            }
            Err(miss) => {
                self.miss(file, &first.node, &first.text, miss);
                None
            }
        }
    }

    /// Hold a path whose first name is the type parameter `prefix`, written
    /// as the parameter itself or as the typedef `alias` of it (§6.18), at
    /// the segment `start` of it, reported at `range`: it is read once the
    /// specializations or instantiations that give the parameter a type are
    /// known, as [`Self::check_dependent_scopes`] reads it. It is held for
    /// `scope`, the scope it is read in: the instantiation of a `bind`
    /// directive is read in the scope of each definition it is bound into,
    /// and `prefix` is the parameter of that definition (§23.11).
    #[allow(clippy::too_many_arguments)]
    fn hold_parameter_path(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        parsed: &Path,
        usage: PathUse,
        text: &str,
        start: usize,
        range: TextRange,
        prefix: SymbolId,
        alias: Option<SymbolId>,
        bindings: ClassBindings,
    ) {
        // The instantiation of a directive that names target instances is
        // read in those instances of the target alone (§23.11).
        let sites = match &self.bind_sites {
            Some((element, instances))
                if self.in_bind == InBind::Target && self.element_of(scope) == Some(*element) =>
            {
                Some(instances.clone())
            }
            _ => None,
        };
        self.dependent_scopes
            .entry((source_loc(file, node), scope))
            .or_insert_with(|| DependentScope {
                range,
                start,
                scope,
                file,
                node: node.clone(),
                parsed: parsed.clone(),
                usage,
                prefix,
                alias,
                bindings,
                text: text.to_owned(),
                arguments: None,
                tail: None,
                field_type: false,
                sites,
            });
    }

    /// Whether a path whose first name is the type parameter `symbol` is
    /// held to be read where the parameter is given a type: in an element,
    /// whose specializations or instantiations give it one, or at the
    /// compilation unit, which is instantiated nowhere and whose parameter
    /// keeps the type its default names (A.1.1, A.1.2).
    fn parameter_path_is_held(&self, symbol: SymbolId) -> bool {
        let scope = self.symbols[symbol].scope;
        self.scopes[scope].element.is_some() || scope == self.unit
    }

    /// The type parameter the typedef `symbol` is another name of (IEEE
    /// 1800 §6.18), through the typedefs its own type is written against;
    /// `None` for a typedef of any other type, and for one with a
    /// dimension of its own, whose element cannot qualify a path.
    fn parameter_named_by(&self, mut symbol: SymbolId) -> Option<SymbolId> {
        for _ in 0..=32 {
            match &self.symbols[symbol].kind {
                SymbolKind::Typedef { .. } => {
                    if !self.dimensions_of(symbol).is_empty() {
                        return None;
                    }
                    let named = self.named_types.get(&symbol)?;
                    if !named.shape.unpacked.is_empty() || !named.shape.packed.is_empty() {
                        return None;
                    }
                    symbol = named.symbol()?;
                }
                SymbolKind::TypeParam { .. } => return Some(symbol),
                _ => return None,
            }
        }
        None
    }

    /// The type parameter `cursor` names before `::`: the parameter
    /// itself, or the parameter a typedef names (§6.18).
    fn scope_parameter(&self, cursor: &Cursor) -> Option<SymbolId> {
        match *cursor {
            Cursor::Symbol(id) => match self.symbols[id].kind {
                SymbolKind::TypeParam { .. } => Some(id),
                SymbolKind::Typedef { .. } => self.parameter_named_by(id),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether `cursor` is a typedef that names an array type where
    /// `arguments` specialize the class that declares it: a typedef that
    /// declares a dimension, or a typedef of one (IEEE 1800 §6.18). Type
    /// substitution retains the dimensions each typedef on the way declares.
    fn is_array_typedef(&self, cursor: &Cursor, arguments: &ClassBindings) -> bool {
        let Cursor::Symbol(symbol) = *cursor else {
            return false;
        };
        if !matches!(self.symbols[symbol].kind, SymbolKind::Typedef { .. }) {
            return false;
        }
        let reference = TypeRef {
            shape: Default::default(),
            name: TypeName::Symbol(symbol),
            arguments: Vec::new(),
        };
        let actual = self.substituted(&reference, arguments, 0);
        !actual.shape.unpacked.is_empty() || !actual.shape.packed.is_empty()
    }

    /// The diagnostic of `::` written after the type parameter `parameter`,
    /// which the path names as the typedef `alias` when it does not name
    /// the parameter itself, whose resolved type `actual` is no scope,
    /// `text` being the path; `None` when the type given cannot be named.
    fn not_a_scope(
        &self,
        parameter: SymbolId,
        alias: Option<SymbolId>,
        actual: &TypeRef,
        text: &str,
    ) -> Option<String> {
        let name = &self.symbols[parameter].name;
        let unnamable = actual.symbol() == Some(parameter)
            || alias.is_some_and(|alias| actual.symbol() == Some(alias));
        let array = !actual.shape.unpacked.is_empty() || !actual.shape.packed.is_empty();
        let given = if array {
            // The scope of an array's element cannot qualify the path.
            "an array type".to_owned()
        } else if unnamable {
            return None;
        } else {
            // A declaration that gives the parameter no type leaves it
            // an empty one, which names no scope either.
            match self.spelled_type(actual)? {
                given if given.is_empty() => given,
                given => format!("`{given}`"),
            }
        };
        let tail = "`::` needs a package, a type or a class";
        Some(match alias {
            Some(alias) if given.is_empty() => format!(
                "`{}` is a typedef of the type parameter `{name}`, which names no type, which is not a scope; {tail} ({text})",
                self.symbols[alias].name
            ),
            Some(alias) => format!(
                "`{}` is a typedef of the type parameter `{name}`, which is {given}, which is not a scope; {tail} ({text})",
                self.symbols[alias].name
            ),
            None if given.is_empty() => format!(
                "`{name}` is a type parameter that names no type, which is not a scope; {tail} ({text})"
            ),
            None => format!("`{name}` is {given}, which is not a scope; {tail} ({text})"),
        })
    }

    /// The classes a name at `node`, written in `scope`, is written in:
    /// those whose scopes enclose it and, for the leading type or the body
    /// of a method declared outside its class, those that enclose its
    /// prototype (§8.24). The leading type of an external method is read in
    /// the enclosing lexical scope, so the declaration's location
    /// identifies that method.
    fn enclosing_classes(&self, scope: ScopeId, file: FileId, node: &SyntaxNode) -> Vec<ElementId> {
        let classes = |scope: ScopeId| {
            std::iter::successors(Some(scope), |&id| self.scopes[id].parent)
                .filter(|&id| self.scopes[id].kind == ScopeKind::Class)
                .filter_map(|id| self.scopes[id].element)
                .collect::<Vec<_>>()
        };
        let mut found = classes(scope);
        let outside = self
            .out_of_block_bodies
            .iter()
            .find(|(_, (definition, defined_file, declared_in))| {
                *declared_in == scope
                    && *defined_file == file
                    && definition.text_range().contains(node.text_range().start)
            })
            .map(|(&method, _)| method);
        if let Some(method) = outside {
            found.extend(classes(method));
        }
        found
    }

    /// Whether a name is inside the class `element` or a declaration of
    /// one of its methods outside the class (§8.25.1).
    fn written_in_class(
        &self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        element: ElementId,
    ) -> bool {
        self.enclosing_classes(scope, file, node).contains(&element)
    }

    /// Whether `class` is `owner` or a class derived from it: through its
    /// base class, or through an interface class it extends (§8.26).
    fn derives_from(&self, class: ElementId, owner: ElementId) -> bool {
        let mut seen = BTreeSet::new();
        let mut pending = vec![class];
        while let Some(current) = pending.pop() {
            if !seen.insert(current) {
                continue;
            }
            if current == owner {
                return true;
            }
            pending.extend(self.elements[current].bases());
        }
        false
    }

    /// The name before `::` names a parameterized class by its unadorned
    /// name (IEEE 1800 §8.25.1): outside the class and the declarations of
    /// its methods outside it, that name is not a prefix of `::`, wherever
    /// in the name it is written, by a first name or after a package,
    /// `$unit` or the class that declares it. A specialization, `C#()`, is
    /// one, and a typedef of the class names its default specialization.
    fn invalid_scope_prefix(
        &mut self,
        cursor: &Cursor,
        qualifier: &Segment,
        file: FileId,
        path: &Path,
        written_in: ScopeId,
    ) -> bool {
        let Cursor::Scope(scope, _) = cursor else {
            return false;
        };
        if self.scopes[*scope].kind != ScopeKind::Class || qualifier.keyword.is_some() {
            return false;
        }
        let Some(element) = self.scopes[*scope].element else {
            return false;
        };
        if self.class_parameters(element).is_empty()
            || qualifier.assignment.is_some()
            || self.written_in_class(written_in, file, &qualifier.node, element)
        {
            return false;
        }
        let name = &qualifier.text;
        self.error(
            file,
            qualifier.node.text_range(),
            format!(
                "`{name}` is a parameterized class; outside the class, `::` needs a specialization, `{name}#()` or `{name}#(...)` ({path})"
            ),
        );
        true
    }

    /// The class supplying the implicit object (§8.10, §8.23). The body of
    /// an out-of-block method is walked in the scope of its prototype.
    fn receiver_class(&self, scope: ScopeId) -> Option<ElementId> {
        for id in std::iter::successors(Some(scope), |&id| self.scopes[id].parent) {
            let scope = &self.scopes[id];
            if scope.kind == ScopeKind::Class {
                return scope.element;
            }
            if matches!(scope.kind, ScopeKind::Function | ScopeKind::Task)
                && scope
                    .owner
                    .is_some_and(|method| self.is_static_member(method))
            {
                return None;
            }
        }
        None
    }

    /// A member is read through `.` after an instance or a value (IEEE 1800
    /// §23.6, §7.2, §8.10), never after a name that denotes a type or a
    /// class. A typedef and a covergroup type name no object: the member of
    /// a struct or of a union is read through a value of the type (§7.2,
    /// §7.3), and the name of an enum where the enum is declared, or
    /// through the type after `::` (§6.19). The name of a class names no
    /// object either: a member is read through an object of the class or,
    /// for one that is static, after `::` (§8.7). `this` and `super` name
    /// an object. Returns whether the member was reported.
    #[allow(clippy::too_many_arguments)]
    fn member_after_type(
        &mut self,
        cursor: &Cursor,
        previous: &Segment,
        segment: &Segment,
        file: FileId,
        text: &str,
        written_in: ScopeId,
        bindings: &[(SymbolId, ClassArgument)],
    ) -> bool {
        let (names, members) = match *cursor {
            Cursor::Symbol(id) | Cursor::Member(id) => match self.symbols[id].kind {
                SymbolKind::Typedef { .. } | SymbolKind::TypeParam { .. } => {
                    let ty = TypeRef {
                        shape: Default::default(),
                        name: TypeName::Symbol(id),
                        arguments: Vec::new(),
                    };
                    let members = self
                        .denoted(&ty, bindings)
                        .map(|(scope, _)| scope)
                        .or(self.symbols[id].members);
                    (self.symbols[id].kind.as_str(), members)
                }
                SymbolKind::Covergroup => ("a covergroup type", self.symbols[id].members),
                SymbolKind::Nettype => ("a net type", self.symbols[id].members),
                SymbolKind::Element(id) if self.elements[id].kind == ElementKind::Class => {
                    ("a class", Some(self.elements[id].scope))
                }
                _ => return false,
            },
            Cursor::Scope(id, _) if previous.keyword.is_none() => match self.scopes[id].kind {
                ScopeKind::Class => ("a class", Some(id)),
                ScopeKind::Struct | ScopeKind::Enum => ("a type", Some(id)),
                _ => return false,
            },
            _ => return false,
        };
        let guidance = match members.map(|id| (id, self.scopes[id].kind)) {
            Some((id, ScopeKind::Enum)) => self.enum_literal_guidance(id, &segment.text, &segment.node, file, written_in),
            Some((_, ScopeKind::Class)) => "a member is read through an object of the class, or after `::` for a member that is static".into(),
            Some((_, ScopeKind::Covergroup)) => "a member is read through an instance of the covergroup".into(),
            Some((_, ScopeKind::Struct)) => "a member is read through a value of the type".into(),
            _ => "a dotted member requires a value or an instance".into(),
        };
        let prefix = &previous.text;
        self.error(
            file,
            segment.node.text_range(),
            format!(
                "`{}` is not read after `{prefix}`, which names {names} and no object: {guidance} ({text})",
                segment.text
            ),
        );
        true
    }

    /// After the name of a class, `::` reaches a member that is not static
    /// only through an implicit object of the class that declares it or of
    /// a class derived from it (§8.10, §8.23), and a static method has no
    /// such object. Returns whether the member was reported.
    fn check_scope_member(
        &mut self,
        symbol: SymbolId,
        segment: &Segment,
        file: FileId,
        path: &Path,
        written_in: ScopeId,
        qualifier: Option<(ElementId, &[(SymbolId, ClassArgument)])>,
    ) -> bool {
        let Some(owner) = self.object_member_class(symbol) else {
            return false;
        };
        if let Some(receiver) = self
            .receiver_class(written_in)
            .filter(|&class| self.derives_from(class, owner))
            .filter(|_| !self.in_static_property(file, &segment.node))
        {
            if let Some((qualifier, arguments)) = qualifier {
                if self.in_generic_class(self.elements[owner].scope) && self.wildcard_uses.is_none()
                {
                    self.scoped_members.insert(
                        Use::at(file, &segment.node),
                        ScopedMember {
                            range: segment.node.text_range(),
                            receiver,
                            qualifier: MemberPrefix::Class(qualifier, arguments.to_vec()),
                            visibility: None,
                            symbol,
                            path: path.to_string(),
                        },
                    );
                }
            }
            return false;
        }
        if self.check_static_method_member(
            symbol,
            written_in,
            file,
            &segment.node,
            &path.to_string(),
        ) {
            return true;
        }
        let declared = &self.symbols[symbol];
        let (what, how) = if declared.kind == SymbolKind::Var {
            ("property", "read")
        } else {
            ("method", "called")
        };
        let member = &declared.name;
        let owner = &self.elements[owner].name;
        self.error(file, segment.node.text_range(), format!(
            "`{member}` is a {what} of the class `{owner}` that is not static, so it is {how} through an object, not after `::` outside the class ({path})"
        ));
        true
    }

    /// Whether a method of a class is its constructor (§8.7).
    fn is_constructor(&self, symbol: SymbolId) -> bool {
        let declared = &self.symbols[symbol];
        declared.kind == SymbolKind::Function
            && declared
                .node
                .child_node(NAME)
                .and_then(|name| name.first_token())
                .is_some_and(|token| token.kind() == KW_new)
    }

    /// The class that declares a member which is read or called through an
    /// object of that class or of a class derived from it only (IEEE 1800
    /// §8.10, §8.23): a property, a function or a task that is not static.
    /// `None` for a static member, which `::` reaches without an object,
    /// for a constructor, which `C::new` calls on the object it creates
    /// (§8.8), and for a name declared outside a class.
    fn object_member_class(&self, symbol: SymbolId) -> Option<ElementId> {
        let declared = &self.symbols[symbol];
        if !matches!(
            declared.kind,
            SymbolKind::Var | SymbolKind::Function | SymbolKind::Task
        ) || self.is_static_member(symbol)
            || self.is_constructor(symbol)
        {
            return None;
        }
        self.scopes[declared.scope]
            .element
            .filter(|&id| self.elements[id].kind == ElementKind::Class)
    }

    /// The method of a class a name written at `scope` is in: that of the
    /// innermost function or task around the scope, when a class declares
    /// it (IEEE 1800 §8.10). `None` outside a method, in a property
    /// initializer or a constraint block of a class, and in a function or a
    /// task no class declares. The body of a method declared outside its
    /// class is in the scope of its prototype (§8.24).
    fn method_of_class(&self, scope: ScopeId) -> Option<SymbolId> {
        for id in std::iter::successors(Some(scope), |&id| self.scopes[id].parent) {
            let current = &self.scopes[id];
            if current.kind == ScopeKind::Class {
                return None;
            }
            if matches!(current.kind, ScopeKind::Function | ScopeKind::Task) {
                let method = current.owner?;
                return self.scopes[self.symbols[method].scope]
                    .element
                    .filter(|&element| self.elements[element].kind == ElementKind::Class)
                    .map(|_| method);
            }
        }
        None
    }

    /// The static method a name written at `scope` is in, and its class
    /// (IEEE 1800 §8.10): `None` outside a method, in a method that is not
    /// static and in a property initializer.
    fn static_method(&self, scope: ScopeId) -> Option<(SymbolId, ElementId)> {
        let method = self.method_of_class(scope)?;
        if !self.is_static_member(method) {
            return None;
        }
        Some((method, self.scopes[self.symbols[method].scope].element?))
    }

    /// The nodes around `name`, written at `scope` in a class or in a
    /// subroutine, the outermost first: from the declaration of the
    /// subroutine or of the class, or from the body of a method declared
    /// outside its class (§8.24), down to the node that holds `name`.
    fn nodes_around(&self, scope: ScopeId, file: FileId, name: &SyntaxNode) -> Vec<SyntaxNode> {
        let at = name.text_range().start;
        let holds = |node: &SyntaxNode| node.text_range().contains(at);
        let mut within = std::iter::successors(Some(scope), |&id| self.scopes[id].parent)
            .filter(|&id| {
                matches!(
                    self.scopes[id].kind,
                    ScopeKind::Class | ScopeKind::Function | ScopeKind::Task
                )
            })
            .find_map(|id| {
                let current = &self.scopes[id];
                let declared = current.node.as_ref().filter(|_| current.file == file);
                let body = self
                    .out_of_block_bodies
                    .get(&id)
                    .filter(|(_, defined, _)| *defined == file)
                    .map(|(body, ..)| body);
                declared.into_iter().chain(body).find(|node| holds(node))
            })
            .cloned();
        let mut around = Vec::new();
        while let Some(node) = within.filter(|node| node != name) {
            within = node.children().find(holds);
            around.push(node);
        }
        around
    }

    /// Whether the place in a class where a name is written has an object
    /// of the class, on which the methods built into every object are
    /// called: `Err` says what has none, for a diagnostic. `around` is the
    /// nodes around the name, which is written at `scope`.
    ///
    /// A method has the object it is called on, unless it is static (IEEE
    /// 1800 §8.10). A constraint and a covergroup of a class have the
    /// object they are part of (§8.11), and an inline constraint has the
    /// one its call randomizes (§18.7.1). The initializer of a property and
    /// the arguments the header gives the base class are read while the
    /// object is constructed (§8.7, §8.17): §8.11 lists neither as a place
    /// for `this`, which both references read in the initializer and in the
    /// arguments. A static property is part of no object (§8.9), and any
    /// other expression in the body of a class, a dimension or the value of
    /// a parameter, is a constant.
    fn object_of_class(
        &self,
        scope: ScopeId,
        file: FileId,
        around: &[SyntaxNode],
    ) -> Result<(), String> {
        if let Some(method) = self.method_of_class(scope) {
            if self.is_static_member(method) {
                return Err(format!("the static method `{}`", self.symbols[method].name));
            }
            return Ok(());
        }
        for (index, node) in around.iter().enumerate().rev() {
            let held = around.get(index + 1);
            match node.kind() {
                CONSTRAINT_BLOCK | COVERGROUP_DECL => return Ok(()),
                CLASS_DECL if held.is_some_and(|held| held.kind() == ARG_LIST) => return Ok(()),
                CLASS_DECL => break,
                VAR_DECL => {
                    let Some(property) = held.filter(|held| {
                        held.kind() == DECL_ITEM
                            && around
                                .get(index + 2)
                                .is_some_and(|part| part.kind() != UNPACKED_DIMENSION)
                    }) else {
                        break;
                    };
                    let start = node.text_range().start;
                    if !self.static_property_ranges.contains_key(&(file, start)) {
                        return Ok(());
                    }
                    return Err(format!(
                        "{STATIC_INITIALIZER} `{}`",
                        ast::DeclItem::from_syntax(property.clone())
                            .name()
                            .unwrap_or_default()
                    ));
                }
                _ => {}
            }
        }
        Err("a constant expression".to_owned())
    }

    /// Reads by name a method built into every object, on the object of the
    /// class the name is written in, as `this.name()` does (IEEE 1800 §8.10,
    /// §18.13.3); `call` is whether parentheses follow the name and `text`
    /// is the path that starts with it. `None` where the name is no such
    /// method: outside a class, and where it is neither called nor read as
    /// a value. `Some(None)` is a method reported there. A declaration of
    /// the name is read first.
    fn called_object_method(
        &mut self,
        scope: ScopeId,
        segment: &Segment,
        file: FileId,
        text: &str,
        call: bool,
    ) -> Option<Option<Cursor>> {
        if !object_method(&segment.text, call) {
            return None;
        }
        let class = self.class_written_in(scope)?;
        if !call && !is_value_read(&self.nodes_around(scope, file, &segment.node)) {
            return None;
        }
        let found = self.own_object_method(class, segment, file, text, scope);
        // The arguments of `randomize` name variables of the object (§18.11).
        if found.is_some() && segment.text == "randomize" {
            self.randomized.insert(
                Use::at(file, &segment.node),
                Randomized { class, held: false },
            );
        }
        Some(found)
    }

    /// The class a name written at `scope` is in, for the object of which
    /// the methods built into every object are called there (§8.10, §8.11):
    /// the innermost class scope around the place.
    fn class_written_in(&self, scope: ScopeId) -> Option<ScopeId> {
        std::iter::successors(Some(scope), |&id| self.scopes[id].parent)
            .find(|&id| self.scopes[id].kind == ScopeKind::Class)
    }

    /// The initializer of a static property a name is written in, as a
    /// diagnostic names it (IEEE 1800 §8.9). `None` anywhere else, the
    /// dimensions of the property included.
    fn static_initializer(
        &self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
    ) -> Option<String> {
        // Few names are written in such a declaration: look no further
        // for the rest.
        if !self.in_static_property(file, node) {
            return None;
        }
        self.object_of_class(scope, file, &self.nodes_around(scope, file, node))
            .err()
            .filter(|without| without.starts_with(STATIC_INITIALIZER))
    }

    /// Whether a name is written in the declaration of a static property.
    fn in_static_property(&self, file: FileId, node: &SyntaxNode) -> bool {
        let at = node.text_range().start;
        self.static_property_ranges
            .range((file, 0.into())..=(file, at))
            .next_back()
            .is_some_and(|(_, &end)| at < end)
    }

    /// A static method has no object of its class, and a static property is
    /// part of none, so a property or a method of the class that is not
    /// static is read or called there through an object only (IEEE 1800
    /// §8.9, §8.10). By name, after `::`, after `this` and
    /// after `super`, such a member is reported at the name, `text` being
    /// what the name is written as. Returns whether it was reported.
    fn check_static_method_member(
        &mut self,
        symbol: SymbolId,
        written_in: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        text: &str,
    ) -> bool {
        let Some(owner) = self.object_member_class(symbol) else {
            return false;
        };
        let Some(without) = self
            .static_method(written_in)
            .map(|(method, _)| format!("the static method `{}`", self.symbols[method].name))
            .or_else(|| self.static_initializer(written_in, file, node))
        else {
            return false;
        };
        let declared = &self.symbols[symbol];
        let (what, verb) = if declared.kind == SymbolKind::Var {
            ("property", "read")
        } else {
            ("method", "call")
        };
        let member = &declared.name;
        let owner = &self.elements[owner].name;
        self.error(
            file,
            node.text_range(),
            format!(
                "`{member}` is a {what} of the class `{owner}` that is not static, so {without} does not {verb} it without an object ({text})"
            ),
        );
        true
    }

    /// Where a name written at `scope` is, for a diagnostic: the class it
    /// is in, else the element whose body it is in, else the compilation
    /// unit.
    fn where_written(&self, scope: ScopeId) -> String {
        std::iter::successors(Some(scope), |&id| self.scopes[id].parent)
            .find_map(|id| {
                let element = self.scopes[id].element?;
                let kind = &self.elements[element];
                Some(format!(
                    "{}{} `{}`",
                    if kind.kind == ElementKind::Class {
                        "the "
                    } else {
                        ""
                    },
                    kind.kind.as_str(),
                    kind.name
                ))
            })
            .unwrap_or_else(|| "the compilation unit".to_owned())
    }

    /// A member declared `local` is available only to methods of the class
    /// that declares it, and one declared `protected` also to a class
    /// derived from it (IEEE 1800 §8.18). A name is read in the class it is
    /// written in, a class nested in that one included, as a nested class is
    /// a member of it (§8.23), and in the body of a method of it declared
    /// outside the class (§8.24). Returns whether the name was reported.
    fn check_member_access(
        &mut self,
        symbol: SymbolId,
        written_in: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        text: &str,
        selected: impl FnOnce() -> Option<MemberPrefix>,
    ) -> bool {
        if self.scopes[self.symbols[symbol].scope].kind != ScopeKind::Class {
            return false;
        }
        let Some(qualifier) = self
            .member_qualifiers
            .get(&symbol)
            .and_then(|q| q.visibility)
        else {
            return false;
        };
        let Some(owner) = self.scopes[self.symbols[symbol].scope].element else {
            return false;
        };
        let read_in = self.enclosing_classes(written_in, file, node);
        if let Some(receiver) = read_in.into_iter().find(|&class| {
            class == owner || (qualifier == "protected" && self.derives_from(class, owner))
        }) {
            // A bare, this or super access uses the accessing specialization's
            // own member. A class qualifier or handle can select another one.
            if self.wildcard_uses.is_none() && self.in_generic_class(self.elements[owner].scope) {
                if let Some(prefix) = selected() {
                    self.scoped_members.insert(
                        Use::at(file, node),
                        ScopedMember {
                            range: node.text_range(),
                            receiver,
                            qualifier: prefix,
                            visibility: Some(qualifier),
                            symbol,
                            path: text.to_owned(),
                        },
                    );
                }
            }
            return false;
        }
        let message = self.hidden_member(symbol, owner, written_in, text);
        self.error(file, node.text_range(), message);
        true
    }

    /// A name found by lexical lookup that is a member of a class is
    /// reported once, by the first rule it breaks: a nested class has no
    /// object of the class that declares it (§8.23), a static method has no
    /// object of its class (§8.10), and a class does not read a member
    /// whose access qualifier it does not hold (§8.18).
    fn check_bare_member(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        symbol: SymbolId,
        name: &str,
    ) {
        if self.check_outer_instance_property(scope, file, node, symbol, name)
            || self.check_static_method_member(symbol, scope, file, node, name)
        {
            return;
        }
        self.check_member_access(symbol, scope, file, node, name, || None);
    }

    /// Whether a member of a class carries the class-item qualifier
    /// `static` (§8.9, §8.10), not the lifetime of the same spelling
    /// (§6.21). The symbol names a declarator; its enclosing declaration
    /// owns the qualifiers.
    fn is_static_member(&self, symbol: SymbolId) -> bool {
        self.member_qualifiers
            .get(&symbol)
            .is_some_and(|q| q.is_static)
    }

    /// Whether `segment` reads the `new` of the class whose scope is
    /// `scope` while that class declares none: an implicit new is provided
    /// for it (IEEE 1800 §8.7), which names no declaration, read after
    /// `::` as after `this` or `super`.
    fn implicit_new(&self, scope: ScopeId, segment: &Segment) -> bool {
        self.scopes[scope].kind == ScopeKind::Class
            && segment
                .node
                .first_token()
                .is_some_and(|t| t.kind() == KW_new)
            && !self.scopes[scope].symbols.contains_key("new")
    }

    /// A method built into every object, read after `this` or `super`
    /// (§8.11, §8.15) or by name in the class whose scope is `scope`, which
    /// declares none of that name (IEEE 1800 §18.8, §18.9, §18.13.3): it is
    /// a method of the object of the class, so it is reported at the name
    /// where there is none, as [`Self::object_of_class`] says. A function in
    /// a constraint, an inline one included, does not change the
    /// constraints, so `rand_mode` and `constraint_mode` are reported there
    /// too (§18.5.12). Elsewhere it is a built-in.
    fn own_object_method(
        &mut self,
        scope: ScopeId,
        segment: &Segment,
        file: FileId,
        text: &str,
        written_in: ScopeId,
    ) -> Option<Cursor> {
        let name = &segment.text;
        let around = self.nodes_around(written_in, file, &segment.node);
        let message = match self.object_of_class(written_in, file, &around) {
            Err(place) => {
                let owner = self.scopes[scope].element.map_or_else(
                    || "a class".to_owned(),
                    |class| format!("the class `{}`", self.elements[class].name),
                );
                format!(
                    "`{name}` is a method of an object of {owner}, so {place} does not call it without an object ({text})"
                )
            }
            Ok(())
                if matches!(name.as_str(), "rand_mode" | "constraint_mode")
                    && around.iter().any(|node| node.kind() == CONSTRAINT_BLOCK) =>
            {
                format!(
                    "`{name}` changes how an object is randomized, so a constraint does not call it ({text})"
                )
            }
            Ok(()) => return Some(Cursor::Builtin),
        };
        self.error(file, segment.node.text_range(), message);
        None
    }

    /// The member `name` of the scope `scope`: one it declares or, in a
    /// class, one a base class declares (§8.25).
    fn scope_declared(&self, scope: ScopeId, name: &str) -> Option<SymbolId> {
        self.scopes[scope].symbols.get(name).copied().or_else(|| {
            (self.scopes[scope].kind == ScopeKind::Class)
                .then(|| self.scopes[scope].element)
                .flatten()
                .and_then(|element| self.tables().class_member(element, name))
        })
    }

    /// The member of the scope `scope` a path reads after `this`, `super`
    /// or `::`, reported where the scope declares none.
    fn scope_member(
        &mut self,
        scope: ScopeId,
        segment: &Segment,
        file: FileId,
        text: impl fmt::Display,
    ) -> Option<SymbolId> {
        let Some(found) = self.scope_declared(scope, &segment.text) else {
            let where_ = self.describe_scope(scope);
            self.error(
                file,
                segment.node.text_range(),
                format!("`{}` is not declared in {where_} ({text})", segment.text),
            );
            return None;
        };
        Some(found)
    }

    /// The class read before `::`, including its enclosing specialization
    /// from earlier qualifiers (§8.23, §8.25.1).
    fn scope_qualifier(
        &mut self,
        cursor: Cursor,
        name: &Segment,
        file: FileId,
        read_in: ScopeId,
        arguments: &mut ClassBindings,
    ) -> Cursor {
        let (class, instance) = match cursor {
            Cursor::Scope(scope, instance) if self.scopes[scope].kind == ScopeKind::Class => {
                (scope, instance)
            }
            Cursor::Symbol(symbol) => match self.symbols[symbol].kind {
                SymbolKind::Typedef { members } => {
                    // A typedef can start the path or be a member of an earlier scope.
                    if let Some(reference) = self
                        .named_types
                        .get(&symbol)
                        .cloned()
                        .filter(|_| name.assignment.is_none())
                    {
                        // Preserve free parameters of a class-local typedef until
                        // its receiver specialization is known.
                        let denoted = self
                            .typedef_base(&reference, arguments, 0)
                            .map(|(id, bindings)| (self.elements[id].scope, bindings))
                            .or_else(|| {
                                // A typedef of a type parameter names the class
                                // the specialization gives it (§6.18, §8.25).
                                if self.parameter_named_by(symbol).is_none() {
                                    members.filter(|&scope| {
                                        self.scopes[scope].kind == ScopeKind::Class
                                    })?;
                                }
                                self.denoted(&reference, arguments)
                            });
                        if let Some((class, bindings)) = denoted {
                            *arguments = bindings;
                            return Cursor::Scope(class, None);
                        }
                    }
                    match members {
                        Some(scope) if self.scopes[scope].kind == ScopeKind::Class => (scope, None),
                        _ => return cursor,
                    }
                }
                SymbolKind::TypeParam { .. } => {
                    // A type parameter reached after the name of its class
                    // is the type the specialization written gives it,
                    // `Box#(V)::T` (§8.25.1), and a type that is no scope
                    // is left to the step that reads the name after it.
                    let reference = TypeRef {
                        shape: Default::default(),
                        name: TypeName::Symbol(symbol),
                        arguments: Vec::new(),
                    };
                    match self.denoted(&reference, arguments) {
                        Some((class, bindings)) => {
                            *arguments = bindings;
                            (class, None)
                        }
                        None => return cursor,
                    }
                }
                _ => return cursor,
            },
            _ => return cursor,
        };
        if let (Some(assignment), Some(symbol)) = (&name.assignment, self.class_symbol(class)) {
            if let Some(reference) =
                self.class_type_reference(read_in, file, &name.node, Some(assignment), symbol)
            {
                arguments.extend(reference.arguments);
            }
        }
        Cursor::Scope(class, instance)
    }

    fn step_scope(
        &mut self,
        cursor: Cursor,
        segment: &Segment,
        file: FileId,
        path: &Path,
        written_in: ScopeId,
        arguments: Option<&[(SymbolId, ClassArgument)]>,
    ) -> Option<Cursor> {
        match cursor {
            // The scope randomize function of the built-in package (§18.12).
            Cursor::Package(package)
                if Some(package) == self.std && segment.text == builtin::RANDOMIZE =>
            {
                self.scope_randomize.insert(Use::at(file, &segment.node));
                Some(Cursor::Builtin)
            }
            Cursor::Package(package) => match exported(&self.tables(), package, &segment.text) {
                Some(symbol) => self.cursor_of(symbol, None),
                None => {
                    let name = self.elements[package].name.clone();
                    self.error(
                        file,
                        segment.node.text_range(),
                        format!(
                            "`{}` is not exported by package `{name}` ({path})",
                            segment.text
                        ),
                    );
                    None
                }
            },
            Cursor::Scope(scope, _) if scope == self.unit => {
                let used = self.used(file, &segment.node);
                match self.lookup_type(scope, file, &segment.text, used) {
                    Ok(symbol) => self.cursor_of(symbol, None),
                    Err(miss) => {
                        self.miss(file, &segment.node, &segment.text, miss);
                        None
                    }
                }
            }
            Cursor::Scope(scope, instance) => {
                if self.scopes[scope].kind == ScopeKind::Class
                    && segment
                        .node
                        .first_token()
                        .is_some_and(|t| t.kind() == KW_new)
                {
                    // A typed constructor call `C::new` constructs an object
                    // of `C` (§8.8), which shall not be abstract (§8.21,
                    // §8.26.5).
                    if let Some(class) = self.scopes[scope]
                        .element
                        .filter(|&class| self.is_abstract(class))
                    {
                        let written = path.to_string();
                        self.error(
                            file,
                            segment.node.text_range(),
                            self.constructed_abstract(class, &written, &written, true),
                        );
                        return Some(Cursor::Builtin);
                    }
                }
                if self.implicit_new(scope, segment) {
                    return Some(Cursor::Builtin);
                }
                let symbol = self.scope_member(scope, segment, file, path)?;
                if self.scopes[scope].kind == ScopeKind::Class {
                    let qualifier = self.scopes[scope].element.zip(arguments);
                    let reported =
                        self.check_scope_member(symbol, segment, file, path, written_in, qualifier);
                    if !reported
                        && self.check_member_access(
                            symbol,
                            written_in,
                            file,
                            &segment.node,
                            &path.to_string(),
                            || {
                                qualifier
                                    .map(|(class, args)| MemberPrefix::Class(class, args.to_vec()))
                            },
                        )
                    {
                        // The access was already diagnosed regardless of specialization.
                        self.scoped_members.remove(&Use::at(file, &segment.node));
                    }
                }
                if self.scopes[scope].kind == ScopeKind::Enum {
                    Some(Cursor::Member(symbol))
                } else {
                    self.member_cursor(symbol, instance, segment, file, path)
                }
            }
            Cursor::Symbol(symbol) | Cursor::Modport(symbol, _) => {
                let declaration = &self.symbols[symbol];
                let members = declaration.members.filter(|&scope| {
                    !matches!(
                        self.scopes[scope].kind,
                        ScopeKind::Function | ScopeKind::Task | ScopeKind::Clocking
                    )
                });
                match members {
                    Some(members) if self.scopes[members].kind == ScopeKind::Covergroup => {
                        match self.scopes[members].coverage.get(&segment.text) {
                            Some(&member) => Some(Cursor::Member(member)),
                            None if matches!(
                                segment.text.as_str(),
                                "type_option" | "get_coverage"
                            ) =>
                            {
                                // The type options of a covergroup type and
                                // its coverage (§19.7.1, §19.8).
                                if segment.text == "type_option" {
                                    Some(Cursor::CoverageOption(true, ScopeKind::Covergroup))
                                } else {
                                    Some(Cursor::Builtin)
                                }
                            }
                            None => {
                                let owner = self.symbols[symbol].name.clone();
                                self.error(
                                    file,
                                    segment.node.text_range(),
                                    format!(
                                        "`{owner}` has no coverage item `{}` ({path})",
                                        segment.text
                                    ),
                                );
                                None
                            }
                        }
                    }
                    Some(members) => match self.scopes[members].symbols.get(&segment.text) {
                        Some(&member) => Some(Cursor::Member(member)),
                        None => {
                            let owner = self.symbols[symbol].name.clone();
                            self.error(
                                file,
                                segment.node.text_range(),
                                format!("`{owner}` has no name `{}` ({path})", segment.text),
                            );
                            None
                        }
                    },
                    None => {
                        let owner = self.symbols[symbol].name.clone();
                        let what = self.symbols[symbol].kind.as_str();
                        self.error(
                        file,
                        segment.node.text_range(),
                        format!("`{owner}` is {what}; `::` needs a package, a type or a class ({path})"),
                    );
                        None
                    }
                }
            }
            Cursor::Interface { port, .. } | Cursor::Member(port) => {
                // After a coverpoint or a cross of a covergroup type, `::`
                // reads its type options and its coverage (§19.6, §19.8).
                if matches!(
                    self.symbols[port].kind,
                    SymbolKind::Coverpoint | SymbolKind::Cross
                ) && matches!(segment.text.as_str(), "type_option" | "get_coverage")
                {
                    return Some(if segment.text == "type_option" {
                        let level = if self.symbols[port].kind == SymbolKind::Cross {
                            ScopeKind::Cross
                        } else {
                            ScopeKind::Coverpoint
                        };
                        Cursor::CoverageOption(true, level)
                    } else {
                        Cursor::Builtin
                    });
                }
                let owner = self.symbols[port].name.clone();
                self.error(
                    file,
                    segment.node.text_range(),
                    format!("`{owner}` is not a scope; `::` needs a package, a type or a class ({path})"),
                );
                None
            }
            Cursor::Instance(_)
            | Cursor::Elements(_)
            | Cursor::Builtin
            | Cursor::TriggerState
            | Cursor::CoverageOption(..) => {
                self.error(
                    file,
                    segment.node.text_range(),
                    format!("`::` needs a package, a type or a class ({path})"),
                );
                None
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn step_member(
        &mut self,
        cursor: Cursor,
        segment: &Segment,
        file: FileId,
        text: &str,
        is_call: bool,
        selects: &ReceiverSelects,
        bindings: &[(SymbolId, ClassArgument)],
        written_in: ScopeId,
        site: Option<InstanceId>,
    ) -> Option<Cursor> {
        // Where the path is in the configured design, while a hierarchical
        // identifier in the value of an override is resolved.
        let entered = self.config_entered(&cursor);
        let entered_instance = match (&cursor, entered.as_ref()) {
            (Cursor::Symbol(symbol), Some(entered))
                if matches!(
                    self.symbols[*symbol].kind,
                    SymbolKind::Instance {
                        target: Some(_),
                        gate: false
                    }
                ) =>
            {
                Some((*symbol, entered))
            }
            _ => None,
        };
        match cursor {
            // Hierarchical references into checkers are not permitted
            // (IEEE 1800 §23.6): neither through an instance of one, which
            // is refused below, nor through the checker itself.
            Cursor::Scope(at, _)
                if self.scopes[at]
                    .element
                    .is_some_and(|element| self.elements[element].kind == ElementKind::Checker) =>
            {
                let checker = &self.elements[self.scopes[at].element.unwrap()].name;
                self.error(
                    file,
                    segment.node.text_range(),
                    format!("`{checker}` is a checker; a hierarchical name does not reach into a checker ({text})"),
                );
                None
            }
            // After `this` or `super`, a member of the class is read as
            // `::` reads it: a static method has no object of its class
            // (§8.10), and the class the name is written in holds the
            // member's access qualifier or does not (§8.18). A `new` the
            // class does not declare is its implicit one (§8.7), and a
            // method built into every object is a member of the object of
            // the class.
            Cursor::Scope(scope, instance) => {
                if self.implicit_new(scope, segment) {
                    return Some(Cursor::Builtin);
                }
                if self.scopes[scope].kind == ScopeKind::Class
                    && object_method(&segment.text, is_call)
                    && self.scope_declared(scope, &segment.text).is_none()
                {
                    let found = self.own_object_method(scope, segment, file, text, written_in);
                    // The object is the one of the class the name is written
                    // in, `super` included: its arguments name its variables (§18.11).
                    if found.is_some() && segment.text == "randomize" {
                        if let Some(class) = self.class_written_in(written_in) {
                            self.randomized.insert(
                                Use::at(file, &segment.node),
                                Randomized { class, held: false },
                            );
                        }
                    }
                    return found;
                }
                self.scope_member(scope, segment, file, text)
                    .and_then(|symbol| {
                        if self.scopes[scope].kind == ScopeKind::Class
                            && !self.check_static_method_member(
                                symbol,
                                written_in,
                                file,
                                &segment.node,
                                text,
                            )
                        {
                            self.check_member_access(
                                symbol,
                                written_in,
                                file,
                                &segment.node,
                                text,
                                || None,
                            );
                        }
                        self.config_member(symbol, instance, segment, file, text, entered.as_ref())
                    })
            }
            Cursor::Instance(ROOT) => match self.children_of_root(&segment.text) {
                Some(child) => Some(Cursor::Instance(child)),
                None => {
                    self.error(
                        file,
                        segment.node.text_range(),
                        format!(
                            "`$root` has no top-level instance `{}` ({text})",
                            segment.text
                        ),
                    );
                    None
                }
            },
            Cursor::Instance(id) => {
                let instance = self.instances[id].name.clone();
                let element = self.instances[id]
                    .element
                    .expect("only the root instance has no element");
                // The configuration may bind the instance to another
                // definition, whose members are read there (§33.4.1).
                let definition = entered
                    .as_ref()
                    .map(|entered| &self.elements[entered.definition]);
                // A hierarchy another configuration specifies is not read.
                if let Some(configuration) =
                    definition.filter(|definition| definition.kind == ElementKind::Config)
                {
                    self.error(
                        file,
                        segment.node.text_range(),
                        format!(
                            "the configuration binds the instance `{instance}` to configuration `{}`: iapyx does not resolve a hierarchical identifier in an override through a hierarchy another configuration specifies ({text}, §33.4.2)",
                            configuration.name
                        ),
                    );
                    return None;
                }
                let body = self.elements[entered
                    .as_ref()
                    .map_or(element, |entered| entered.definition)]
                .scope;
                match self.scopes[body].symbols.get(&segment.text).copied() {
                    Some(symbol) => {
                        self.config_member(symbol, Some(id), segment, file, text, entered.as_ref())
                    }
                    None => {
                        self.error(
                            file,
                            segment.node.text_range(),
                            self.config_undeclared(segment, text, &instance, entered.as_ref()),
                        );
                        None
                    }
                }
            }
            Cursor::Interface {
                port,
                site,
                binding,
            } => {
                let port_name = self.symbols[port].name.clone();
                let binding = match binding
                    .map(Connection::Interface)
                    .unwrap_or_else(|| self.port_binding(port, site))
                {
                    Connection::Interface(binding) => binding,
                    Connection::Open {
                        port: origin,
                        site: at,
                    } => {
                        self.unconnected(
                            file,
                            &segment.node,
                            text,
                            port,
                            &[(site?, origin, at)],
                            1,
                        );
                        return None;
                    }
                    Connection::Unresolved
                        if site.is_none()
                            && matches!(
                                self.symbols[port].kind,
                                SymbolKind::InterfacePort { generic: true, .. }
                            ) =>
                    {
                        self.error(file, segment.node.text_range(), format!(
                            "`{port_name}` is a generic interface port whose connection is not read here ({text})"
                        ));
                        return None;
                    }
                    _ => return None,
                };
                let InterfaceBinding {
                    interface,
                    modport,
                    instance,
                } = binding;
                if let Some(connected) = instance {
                    self.port_instances
                        .insert((port, site), (connected, interface));
                }
                let interface_name = self.elements[interface].name.clone();
                let body = self.elements[interface].scope;
                let declaration = match &modport {
                    // An unknown modport was diagnosed at its declaration.
                    Some(name) => Some(self.elements[interface].modports.get(name)?),
                    None => None,
                };
                if let Some(&alias) = declaration
                    .and_then(|declaration| declaration.aliases)
                    .and_then(|scope| self.scopes[scope].symbols.get(&segment.text))
                {
                    return Some(Cursor::Symbol(alias));
                }
                let Some(&symbol) = self.scopes[body].symbols.get(&segment.text) else {
                    self.error(
                        file,
                        segment.node.text_range(),
                        format!(
                            "`{}` is not declared in interface `{interface_name}` ({text})",
                            segment.text
                        ),
                    );
                    return None;
                };
                if let (Some(modport), Some(declaration)) = (&modport, declaration) {
                    let name = segment.text.as_str();
                    if !modport_reaches(declaration, &self.symbols[symbol].kind, name) {
                        self.error(
                            file,
                            segment.node.text_range(),
                            format!(
                                "`{}` is not declared in modport `{modport}` of interface `{interface_name}`, the port `{port_name}` names ({text})",
                                segment.text
                            ),
                        );
                        return None;
                    }
                }
                self.member_cursor(symbol, instance, segment, file, text)
            }
            Cursor::Package(package) => {
                let name = self.elements[package].name.clone();
                self.error(
                    file,
                    segment.node.text_range(),
                    format!("`{name}` is a package; its names are read with `::` ({text})"),
                );
                None
            }
            // Hierarchical references into checkers are not permitted
            // (IEEE 1800 §23.6).
            Cursor::Symbol(symbol)
                if matches!(
                    self.symbols[symbol].kind,
                    SymbolKind::CheckerInstance { .. }
                ) =>
            {
                let instance = &self.symbols[symbol];
                let SymbolKind::CheckerInstance { target } = instance.kind else {
                    unreachable!("matched above")
                };
                let checker = &self.elements[target].name;
                self.error(
                    file,
                    segment.node.text_range(),
                    format!(
                        "`{}` is an instance of checker `{checker}`; a hierarchical name does not reach into a checker ({text})",
                        instance.name
                    ),
                );
                None
            }
            // An instance entered through a definition the configuration
            // bound has no instance in the static instance tree (§33.4.1).
            Cursor::Symbol(symbol) if entered_instance.is_some() => {
                let entered = entered_instance.expect("guarded by the arm").1;
                let instance = self.symbols[symbol].name.clone();
                let body = self.elements[entered.definition].scope;
                match self.scopes[body].symbols.get(&segment.text).copied() {
                    Some(member) => {
                        self.config_member(member, None, segment, file, text, Some(entered))
                    }
                    None => {
                        self.error(
                            file,
                            segment.node.text_range(),
                            self.config_undeclared(segment, text, &instance, Some(entered)),
                        );
                        None
                    }
                }
            }
            Cursor::Symbol(symbol)
                if matches!(self.symbols[symbol].kind, SymbolKind::Instance { .. }) =>
            {
                let declaration = &self.symbols[symbol];
                let name = &declaration.name;
                let category = match declaration.kind {
                    SymbolKind::Instance { gate: true, .. } => "a gate instance",
                    SymbolKind::Instance { target: None, .. } => {
                        "an instance without a resolved module type"
                    }
                    _ => "an instance unavailable in the static instance tree",
                };
                self.error(
                    file,
                    segment.node.text_range(),
                    format!(
                        "`{name}` is {category} and has no accessible member `{}` ({text})",
                        segment.text
                    ),
                );
                None
            }
            Cursor::Symbol(symbol)
                if matches!(self.symbols[symbol].kind, SymbolKind::ConditionalScope(_)) =>
            {
                let label = &self.symbols[symbol].name;
                self.error(file, segment.node.text_range(), format!("selecting the active generate block `{label}` requires elaboration ({text})"));
                None
            }
            Cursor::Symbol(symbol) | Cursor::Member(symbol)
                if matches!(
                    self.symbols[symbol].kind,
                    SymbolKind::Function | SymbolKind::Task
                ) =>
            {
                let declaration = &self.symbols[symbol];
                if let Some(scope) = declaration.members {
                    let inner = &self.scopes[scope];
                    if let Some(&member) = inner.symbols.get(&segment.text) {
                        let automatic = self
                            .variable_lifetimes
                            .get(&member)
                            .copied()
                            .unwrap_or_else(|| self.automatic_subprogram(scope));
                        if !automatic {
                            return self.cursor_of(member, None);
                        }
                        self.error(file, segment.node.text_range(), format!(
                            "automatic local `{}` in {} `{}` cannot be reached hierarchically ({text})",
                            segment.text,
                            inner.kind.as_str(),
                            declaration.name,
                        ));
                        return None;
                    }
                }
                let owner = &declaration.name;
                self.error(
                    file,
                    segment.node.text_range(),
                    format!("`{}` is not declared in `{owner}` ({text})", segment.text),
                );
                None
            }
            Cursor::Symbol(symbol) | Cursor::Modport(symbol, _) | Cursor::Member(symbol) => self
                .member_of_value(
                    symbol, segment, file, text, is_call, selects, bindings, written_in, site,
                ),
            // Each element is an instance of the one definition, so a member
            // is read there, as of a single instance (§25.9).
            Cursor::Elements(symbol) => {
                let SymbolKind::Instance {
                    target: Some(target),
                    ..
                } = self.symbols[symbol].kind
                else {
                    unreachable!("made of an instance with a definition")
                };
                // A dotted path has its indices checked before it gets
                // here; a path after a call has them checked only here.
                let name = &self.symbols[symbol].name;
                let rank = self.hierarchy_rank(symbol);
                let problem = if !selects.ranges.is_empty() {
                    Some(format!(
                        "a range select cannot select one element of instance array `{name}` ({text})"
                    ))
                } else {
                    (selects.indices != rank)
                        .then(|| index_count("instance array", name, rank, selects.indices, text))
                };
                if let Some(message) = problem {
                    self.error(file, segment.node.text_range(), message);
                    return None;
                }
                self.step_member(
                    Cursor::Scope(self.elements[target].scope, None),
                    segment,
                    file,
                    text,
                    is_call,
                    selects,
                    bindings,
                    written_in,
                    site,
                )
            }
            // The members of a built-in member, `option.weight`, are
            // built-in too (§19.10).
            Cursor::Builtin => Some(Cursor::Builtin),
            Cursor::TriggerState => {
                self.error(
                    file,
                    segment.node.text_range(),
                    format!(
                        "the state of an event or a sequence is one bit and has no member `{}` ({text})",
                        segment.text
                    ),
                );
                None
            }
            Cursor::CoverageOption(type_option, level) => {
                let option = if type_option { "type_option" } else { "option" };
                let levels = option_levels(option, &segment.text);
                if levels.is_empty() {
                    self.error(
                        file,
                        segment.node.text_range(),
                        format!(
                            "`{}.{}` names no coverage option; `{option}` has the members {} ({text})",
                            option,
                            segment.text,
                            option_members(option)
                        ),
                    );
                    return None;
                }
                if !levels.contains(&level) {
                    self.error(
                        file,
                        segment.node.text_range(),
                        format!(
                            "`{option}.{}` is not an option of a {} (§19.7, {text})",
                            segment.text,
                            level.as_str()
                        ),
                    );
                    return None;
                }
                Some(Cursor::Builtin)
            }
        }
    }

    /// What the type parameters of the type of the value `cursor` denotes
    /// (IEEE 1800 §8.25), for a member read through it: a declared name
    /// writes them in its own type; a member's declared type is read
    /// against `enclosing`, what they denote for the value it is a member
    /// of.
    fn type_bindings(
        &self,
        cursor: &Cursor,
        enclosing: &[(SymbolId, ClassArgument)],
        site: Option<InstanceId>,
    ) -> ClassBindings {
        let symbol = match cursor {
            Cursor::Symbol(symbol) | Cursor::Modport(symbol, _) | Cursor::Member(symbol) => *symbol,
            _ => return Vec::new(),
        };
        if self.pattern_values.contains_key(&symbol) {
            return self.value_members(symbol, enclosing, None, site).bindings;
        }
        if let Some(reference) = self.named_types.get(&symbol) {
            return self
                .denoted(reference, enclosing)
                .map_or_else(Vec::new, |(_, bindings)| bindings);
        }
        // A field declared with an anonymous struct or union has a member
        // scope directly. Its fields still use the enclosing specialization.
        if self.symbols[symbol]
            .members
            .is_some_and(|scope| self.scopes[scope].kind == ScopeKind::Struct)
        {
            return enclosing.to_vec();
        }
        Vec::new()
    }

    /// The scope of the members of what `reference` names and what the type
    /// parameters of that type denote, `enclosing` being what the type
    /// parameters the reference is written against denote (IEEE 1800
    /// §8.25): a typedef names what its own type names, a type parameter
    /// what the specialization gives it, and an aggregate written in place
    /// its own members. `None` for a built-in type and a type
    /// parameter nothing gives a type.
    fn denoted(
        &self,
        reference: &TypeRef,
        enclosing: &[(SymbolId, ClassArgument)],
    ) -> Option<(ScopeId, ClassBindings)> {
        self.denoted_at(reference, enclosing, 0)
    }

    /// What the type parameters a typedef is declared against denote when
    /// the reference writes the specialization of its class (`C#(D)::t`),
    /// each argument read against `enclosing`; `None` when it writes none,
    /// the typedef then being read against `enclosing` (§8.25.1).
    fn typedef_scope(
        &self,
        reference: &TypeRef,
        enclosing: &[(SymbolId, ClassArgument)],
        depth: usize,
        substitution: Substitution,
    ) -> Option<ClassBindings> {
        if reference.arguments.is_empty() {
            return None;
        }
        Some(self.substitute_bindings(&reference.arguments, enclosing, depth + 1, substitution))
    }

    /// Omitted type arguments on a written class qualifier belong to that
    /// specialization, even when lookup is inside another use of the class.
    fn bind_scope_type_defaults(&self, class: ElementId, bindings: &mut ClassBindings) {
        for parameter in self.class_parameters(class) {
            if bindings.iter().any(|(id, _)| *id == parameter)
                || !matches!(self.symbols[parameter].kind, SymbolKind::TypeParam { .. })
            {
                continue;
            }
            if let Some(default) = self.named_types.get(&parameter) {
                let actual = self.substitute_type(default, bindings, 0, Substitution::Forwarding);
                bindings.push((parameter, ClassArgument::Type(actual)));
            }
        }
    }

    /// Add the parameters of each base to the specialization of `element`,
    /// reading its arguments in the derived class (§8.26).
    fn bind_base_parameters(&self, element: ElementId, bindings: &mut ClassBindings, depth: usize) {
        self.bind_class_bases(element, bindings, depth, false, Substitution::Concrete);
    }

    fn bind_class_bases(
        &self,
        element: ElementId,
        bindings: &mut ClassBindings,
        depth: usize,
        include_defaults: bool,
        substitution: Substitution,
    ) {
        // Each class is read once: the base of the one before it, and each
        // interface class an interface class extends after the first
        // (§8.26). What a clause gives the parameters of a base is read
        // against what the derived class is specialized with.
        let mut seen = BTreeSet::from([element]);
        let mut pending = vec![element];
        while let Some(derived) = pending.pop() {
            let class = &self.elements[derived];
            let first = class.base.map(|base| (base, class.base_arguments.clone()));
            for (base, arguments) in first.into_iter().chain(class.further_bases.clone()) {
                if !seen.insert(base) {
                    continue;
                }
                let inherited =
                    self.substitute_bindings(&arguments, bindings, depth + 1, substitution);
                // A nested class can extend a different specialization of the
                // same base as its outer class, including the default one.
                let scope = self.elements[base].scope;
                bindings.retain(|(parameter, _)| self.symbols[*parameter].scope != scope);
                if include_defaults {
                    self.bind_parameters(base, &inherited, &[], bindings);
                } else {
                    bindings.extend(inherited);
                    if substitution == Substitution::Forwarding {
                        self.bind_scope_type_defaults(base, bindings);
                    }
                }
                pending.push(base);
            }
        }
    }

    /// `denoted`, with the depth of typedefs and type parameters followed,
    /// which a cycle or a long chain keeps bounded.
    fn denoted_at(
        &self,
        reference: &TypeRef,
        enclosing: &[(SymbolId, ClassArgument)],
        depth: usize,
    ) -> Option<(ScopeId, ClassBindings)> {
        if depth > 32 {
            return None;
        }
        if let TypeName::Inline {
            members: Some(members),
            ..
        } = &reference.name
        {
            return Some((
                *members,
                self.inline_bindings(Some(*members), &reference.arguments, enclosing),
            ));
        }
        let named = reference.symbol()?;
        match &self.symbols[named].kind {
            SymbolKind::Element(element) if self.elements[*element].kind == ElementKind::Class => {
                let mut bindings = self.named_type_bindings(
                    named,
                    reference,
                    enclosing,
                    depth,
                    Substitution::Concrete,
                );
                // What a derived class gives its base's type parameters
                // is read against what it is itself specialized with, so
                // an inherited member's type is read in the base's
                // specialization (§8.26).
                self.bind_base_parameters(*element, &mut bindings, depth);
                Some((self.elements[*element].scope, bindings))
            }
            // The components of the interface a virtual interface is of
            // are the members of a value of that type (§25.9).
            SymbolKind::Element(element)
                if self.elements[*element].kind == ElementKind::Interface =>
            {
                Some((self.elements[*element].scope, Vec::new()))
            }
            SymbolKind::Typedef { .. } => {
                let scoped =
                    self.typedef_scope(reference, enclosing, depth, Substitution::Concrete);
                self.named_types.get(&named).and_then(|own| {
                    self.denoted_at(own, scoped.as_deref().unwrap_or(enclosing), depth + 1)
                })
            }
            // The result of a function of a covergroup type has the
            // covergroup's coverage items (§19.3).
            SymbolKind::Covergroup => self.symbols[named]
                .members
                .filter(|&scope| self.scopes[scope].kind == ScopeKind::Covergroup)
                .map(|scope| (scope, Vec::new())),
            SymbolKind::TypeParam { .. } => {
                // `C#(D)::T` reads `T` in the specialization written (§8.25.1).
                if let Some((_, given)) = reference
                    .arguments
                    .iter()
                    .find(|(parameter, _)| *parameter == named)
                {
                    let given = self.substituted(given.as_type()?, enclosing, depth + 1);
                    self.denoted_at(&given, &[], depth + 1)
                } else if let Some((_, given)) =
                    enclosing.iter().find(|(parameter, _)| *parameter == named)
                {
                    self.denoted_at(given.as_type()?, &[], depth + 1)
                } else {
                    // A default is read in the specialization the qualifier
                    // writes (`C#(D)::U`, `U = T`), then the enclosing one.
                    let scoped = self.qualified_bindings(
                        reference,
                        enclosing,
                        depth,
                        Substitution::Concrete,
                    );
                    self.named_types
                        .get(&named)
                        .and_then(|default| self.denoted_at(default, &scoped, depth + 1))
                }
            }
            _ => None,
        }
    }

    /// The specialization `reference` writes before `::`, each argument
    /// read against `enclosing`, followed by `enclosing` itself.
    fn qualified_bindings(
        &self,
        reference: &TypeRef,
        enclosing: &[(SymbolId, ClassArgument)],
        depth: usize,
        substitution: Substitution,
    ) -> ClassBindings {
        let mut bindings =
            self.substitute_bindings(&reference.arguments, enclosing, depth + 1, substitution);
        bindings.extend_from_slice(enclosing);
        bindings
    }

    /// Capture the declaration's environment before forwarding an inline type
    /// (§8.25). Packed bounds can use constants, and aggregate fields can use
    /// the type parameters of their lexical scopes and their base classes.
    fn inline_bindings(
        &self,
        members: Option<ScopeId>,
        captured: &[(SymbolId, ClassArgument)],
        enclosing: &[(SymbolId, ClassArgument)],
    ) -> ClassBindings {
        let type_in_scope = |id: SymbolId| {
            let declared = self.symbols[id].scope;
            std::iter::successors(members, |&scope| self.scopes[scope].parent).any(|scope| {
                scope == declared
                    || matches!((self.scopes[scope].element, self.scopes[declared].element),
                        (Some(class), Some(owner)) if self.derives_from(class, owner))
            })
        };
        let mut bindings = captured.to_vec();
        for (id, arg) in enclosing {
            let needed = match arg {
                ClassArgument::Type(_) => type_in_scope(*id),
                ClassArgument::Constant(_) => true,
                ClassArgument::Value { .. } => false,
            };
            if needed && !bindings.iter().any(|(bound, _)| bound == id) {
                bindings.push((*id, arg.clone()));
            }
        }
        bindings
    }

    /// `reference` with each type parameter `enclosing` gives a type to
    /// replaced by that type, and each typedef by what it names.
    fn substituted(
        &self,
        reference: &TypeRef,
        enclosing: &[(SymbolId, ClassArgument)],
        depth: usize,
    ) -> TypeRef {
        self.substitute_type(reference, enclosing, depth, Substitution::Concrete)
    }

    fn substitute_type(
        &self,
        reference: &TypeRef,
        enclosing: &[(SymbolId, ClassArgument)],
        depth: usize,
        substitution: Substitution,
    ) -> TypeRef {
        if depth > 32 {
            return reference.clone();
        }

        let named = match reference.name {
            TypeName::Symbol(named) => named,
            TypeName::Inline { members, .. } => {
                let arguments = self.inline_bindings(members, &reference.arguments, enclosing);
                let mut shape = reference.shape.clone();
                shape.packed = self.packed_dimensions(&shape.packed, enclosing);
                return TypeRef {
                    shape,
                    name: reference.name.clone(),
                    arguments,
                };
            }
            TypeName::Unknown | TypeName::Resolved(_) => return reference.clone(),
        };
        let mut substituted = match &self.symbols[named].kind {
            SymbolKind::Typedef { .. } => {
                let scoped = self.typedef_scope(reference, enclosing, depth, substitution);
                let Some(own) = self.named_types.get(&named) else {
                    return reference.clone();
                };
                let enclosing = scoped.as_deref().unwrap_or(enclosing);
                let mut ty = self.substitute_type(own, enclosing, depth + 1, substitution);
                ty.shape
                    .unpacked
                    .extend(self.declared_dimensions(named, enclosing, depth + 1));
                ty
            }
            SymbolKind::TypeParam { .. } => {
                if let Some(given) = reference
                    .arguments
                    .iter()
                    .find(|(parameter, _)| *parameter == named)
                    .and_then(|(_, arg)| arg.as_type())
                {
                    let given = self.substitute_type(given, enclosing, depth + 1, substitution);
                    self.substitute_type(&given, &[], depth + 1, substitution)
                } else if let Some((_, given)) =
                    enclosing.iter().find(|(parameter, _)| *parameter == named)
                {
                    let Some(ty) = given.as_type() else {
                        return reference.clone();
                    };
                    self.substitute_type(ty, &[], depth + 1, substitution)
                } else if substitution == Substitution::Forwarding {
                    // The unbound parameter belongs to the enclosing use.
                    // Reading its declaration default here would erase that dependency.
                    return reference.clone();
                } else {
                    let scoped = self.qualified_bindings(reference, enclosing, depth, substitution);
                    let Some(default) = self.named_types.get(&named) else {
                        return reference.clone();
                    };
                    self.substitute_type(default, &scoped, depth + 1, substitution)
                }
            }
            _ => TypeRef {
                shape: Default::default(),
                name: TypeName::Symbol(named),
                arguments: self.named_type_bindings(
                    named,
                    reference,
                    enclosing,
                    depth + 1,
                    substitution,
                ),
            },
        };
        substituted
            .shape
            .packed
            .extend(self.packed_dimensions(&reference.shape.packed, enclosing));
        substituted
            .shape
            .unpacked
            .extend(reference.shape.unpacked.iter().cloned());
        substituted
    }

    /// Preserve a module-local class's declaration environment when a named
    /// type is selected directly or forwarded as a type parameter's actual.
    fn named_type_bindings(
        &self,
        named: SymbolId,
        reference: &TypeRef,
        enclosing: &[(SymbolId, ClassArgument)],
        depth: usize,
        substitution: Substitution,
    ) -> ClassBindings {
        let mut bindings =
            self.substitute_bindings(&reference.arguments, enclosing, depth, substitution);
        if let SymbolKind::Element(class) = self.symbols[named].kind {
            if self.elements[class].kind == ElementKind::Class {
                self.capture_outer_class_bindings(class, &mut bindings, enclosing);
            }
        }
        bindings
    }

    /// Look up a possible correction without recording a wildcard import for
    /// a name the source did not actually use (§6.19, §26.3).
    fn enum_literal_guidance(
        &self,
        members: ScopeId,
        name: &str,
        node: &SyntaxNode,
        file: FileId,
        written_in: ScopeId,
    ) -> String {
        let Some(&literal) = self.scopes[members].symbols.get(name) else {
            return format!("the enum declares no literal `{name}`");
        };
        let used = self.used(file, node);
        if node
            .first_token()
            .is_some_and(|token| token.kind() == IDENT)
            && lookup(&self.tables(), written_in, name, used).is_ok_and(|(id, _)| id == literal)
        {
            return format!("use `{name}` from its declaring scope");
        }
        format!(
            "read the enum literal in its declaring {}",
            self.describe_scope(self.symbols[literal].scope)
        )
    }

    /// A member of a value, through the type its declaration names, read
    /// in the specialization of its class that `bindings` denotes (IEEE
    /// 1800 §8.25). What members the value has can depend on what a type
    /// parameter of the generic class `written_in` is given: such a read
    /// is held until the specializations the design uses are known.
    #[allow(clippy::too_many_arguments)]
    fn member_of_value(
        &mut self,
        symbol: SymbolId,
        segment: &Segment,
        file: FileId,
        text: &str,
        is_call: bool,
        selects: &ReceiverSelects,
        bindings: &[(SymbolId, ClassArgument)],
        written_in: ScopeId,
        site: Option<InstanceId>,
    ) -> Option<Cursor> {
        let owner = self.symbols[symbol].name.clone();
        let what = self.symbols[symbol].kind.as_str();
        // A match of an expression whose type is unknown leaves member
        // lookup to typing, including when another pattern binds it (§12.6).
        if self
            .pattern_values
            .get(&symbol)
            .is_some_and(|values| values.as_ref().and_then(|v| v.at(site)).is_none())
        {
            return None;
        }
        let ty = self.value_members(symbol, bindings, None, site);
        // What members the value has depends on what a type parameter of
        // the generic class is given (§8.25): the read is held until the
        // specializations the design uses are known.
        let mut held = false;
        // A pattern variable matched through a handle of a forwarded type is
        // read through that handle, as the matched value is.
        let forwarded = self
            .pattern_values
            .get(&symbol)
            .and_then(|values| values.as_ref()?.at(site))
            .and_then(|value| Some((value.qualifier.clone()?, self.pattern_root_type(value)?)));
        if let Some(reference) = self
            .named_types
            .get(&symbol)
            .filter(|_| self.wildcard_uses.is_none())
        {
            let (qualifier, parameters) = match forwarded {
                Some((path, root)) => {
                    // The parameters of the class declaring the matched value.
                    let owner = root
                        .symbol()
                        .map_or(written_in, |id| self.symbols[id].scope);
                    (Some(path), self.type_parameters_read(root, &[], owner))
                }
                None => (
                    None,
                    self.type_parameters_read(reference, bindings, written_in),
                ),
            };
            held = !parameters.is_empty();
            if held {
                self.dependent_members.insert(
                    Use::at(file, &segment.node),
                    DependentMember {
                        range: segment.node.text_range(),
                        scope: written_in,
                        file,
                        node: segment.node.clone(),
                        handle: symbol,
                        cast_type: None,
                        qualifier,
                        name: segment.text.clone(),
                        owner: owner.clone(),
                        what: what.to_owned(),
                        call: is_call,
                        selects: selects.clone(),
                        arguments: None,
                        tail: None,
                        text: text.to_owned(),
                        parameters,
                        constraint: None,
                    },
                );
            }
        }
        // A range select of the bits of the value leaves a vector, which has
        // no member (§11.5.1). A held read is reported per specialization.
        if ty.bits_selected(&selects.ranges) {
            if !held {
                let typed = self.value_type_written(symbol, ty.scope);
                self.range_select_member(&selects.written, &typed, segment, file, text);
            }
            return None;
        }
        let members = match self.value_member(&ty, &segment.text, is_call, selects.indices) {
            // A function in a constraint does not change the constraints,
            // an inline one included, so a mode method is not called on the
            // object it randomizes either (§18.5.12), as it is not after
            // `this` in a method of a class.
            Ok(Cursor::Builtin)
                if is_call
                    && matches!(segment.text.as_str(), "rand_mode" | "constraint_mode")
                    && self
                        .inline_constraints_at(file, &segment.node)
                        .next()
                        .is_some() =>
            {
                self.error(
                    file,
                    segment.node.text_range(),
                    format!(
                        "`{}` changes how an object is randomized, so a constraint does not call it ({text})",
                        segment.text
                    ),
                );
                // The name is the built-in it names, reported; the scope of
                // the call is not searched for it.
                return Some(Cursor::Builtin);
            }
            Ok(cursor) => {
                self.check_virtual_component(
                    &ty,
                    &segment.text,
                    selects.indices,
                    (written_in, file),
                    &segment.node,
                    text,
                );
                self.check_state_write(&cursor, file, &segment.node, text);
                self.note_randomized(&cursor, segment, file, ty.scope, held);
                return Some(cursor);
            }
            // A member of an untyped formal argument has the type of the
            // actual at each use, which is not read here (§11.12, §16.8).
            Err(None) if self.untyped_formal(symbol) => return None,
            Err(_) if held => return None,
            Err(members) => members,
        };
        let name = &segment.text;
        let message = if let Some(message) =
            self.virtual_interface_problem(&ty, selects.indices, name, &owner, text)
        {
            message
        } else if let Some(enumeration) =
            members.filter(|&id| self.scopes[id].kind == ScopeKind::Enum)
        {
            let guidance =
                self.enum_literal_guidance(enumeration, name, &segment.node, file, written_in);
            format!(
                "`{owner}` is a value of {} and has no member `{name}`: {guidance} ({text})",
                self.enum_type_name(enumeration)
            )
        } else {
            format!("`{owner}` is {what} and has no member `{name}` ({text})")
        };
        self.error(file, segment.node.text_range(), message);
        None
    }

    /// The state `triggered` or `matched` reads is what a method gives, not
    /// a variable, so no assignment names it as a target (IEEE 1800
    /// §15.5.3, §16.13.6). An index or an argument written inside a target
    /// is read, not assigned.
    fn check_state_write(
        &mut self,
        cursor: &Cursor,
        file: FileId,
        segment: &SyntaxNode,
        text: &str,
    ) {
        if !matches!(cursor, Cursor::TriggerState) {
            return;
        }
        let files = &self.files;
        let target = self
            .assigned_names
            .entry(file)
            .or_insert_with(|| assigned_names(&files[file].parse.syntax()))
            .contains(&segment.text_range());
        if target {
            self.error(
                file,
                segment.text_range(),
                format!(
                    "the state of an event or a sequence is read by a method and is not a variable, so it shall not be assigned (§15.5.3, §16.13.6) ({text})"
                ),
            );
        }
    }

    /// A failed member lookup on a virtual interface names the interface or
    /// the modport that excludes the member (IEEE 1800 §25.9, §25.5).
    /// A whole array or subarray has its own members.
    fn virtual_interface_problem(
        &self,
        ty: &ValueMembers,
        receiver_indices: usize,
        name: &str,
        owner: &str,
        text: &str,
    ) -> Option<String> {
        if receiver_indices < ty.unpacked_rank {
            return None;
        }
        let virtual_interface = ty.virtual_interface.as_ref()?;
        let interface = &self.elements[virtual_interface.interface];
        let declared = self.scopes[interface.scope].symbols.contains_key(name);
        Some(match (&virtual_interface.modport, declared) {
            (Some(modport), true) => format!(
                "`{name}` is not declared in modport `{modport}` of interface `{}`, the type of `{owner}` names ({text})",
                interface.name
            ),
            _ => format!(
                "`{name}` is not declared in interface `{}`, of which `{owner}` is a virtual interface ({text})",
                interface.name
            ),
        })
    }

    /// A member read after a range select of the bits of its receiver (IEEE
    /// 1800 §11.5.1): the range select yields a vector of those bits, which
    /// has no member.
    fn range_select_member(
        &mut self,
        receiver: &str,
        typed: &str,
        segment: &Segment,
        file: FileId,
        text: &str,
    ) {
        let message = Self::range_select_problem(receiver, typed, &segment.text, text);
        self.error(file, segment.node.text_range(), message);
    }

    fn range_select_problem(receiver: &str, typed: &str, name: &str, text: &str) -> String {
        format!(
            "`{receiver}` is a range select of {typed} and has no member `{name}`: a range select selects bits, not members ({text})"
        )
    }

    /// How the type of the value `symbol` is written, for a diagnostic: an
    /// enum type, the name of a named type, an aggregate written in place,
    /// a class, or a built-in type.
    fn value_type_written(&self, symbol: SymbolId, members: Option<ScopeId>) -> String {
        if let Some(enumeration) = self.enum_type_written(members) {
            return enumeration;
        }
        if let Some(reference) = self.named_types.get(&symbol) {
            if let Some(name) = self.spelled_type(reference) {
                return format!("`{name}`");
            }
        }
        match members.map(|scope| self.scopes[scope].kind) {
            Some(ScopeKind::Struct) => "a struct written in place".to_owned(),
            Some(ScopeKind::Class) => members
                .and_then(|scope| self.scopes[scope].element)
                .map_or_else(
                    || "a class".to_owned(),
                    |class| format!("the class `{}`", self.elements[class].name),
                ),
            _ => "a built-in type".to_owned(),
        }
    }

    /// `the enum type `E``, or `an enum type` for one written in place,
    /// when `members` is the scope of the names of an enum.
    fn enum_type_written(&self, members: Option<ScopeId>) -> Option<String> {
        members
            .filter(|&scope| self.scopes[scope].kind == ScopeKind::Enum)
            .map(|enumeration| self.enum_type_name(enumeration))
    }

    /// Find the key as written, before substitution can replace an enclosing
    /// type parameter with its default. A declarator's dimensions surround
    /// any contributed by its typedefs.
    fn declared_index_key(&self, mut handle: SymbolId, mut dimension: usize) -> Option<&TypeRef> {
        for _ in 0..=32 {
            let dimensions = self.dimensions_of(handle);
            if let Some(node) = dimensions.get(dimension) {
                return self.dimension_key(handle, node);
            }
            dimension -= dimensions.len();
            handle = self.named_types.get(&handle)?.symbol()?;
            if !matches!(self.symbols[handle].kind, SymbolKind::Typedef { .. }) {
                break;
            }
        }
        None
    }

    fn dimension_key(&self, symbol: SymbolId, node: &SyntaxNode) -> Option<&TypeRef> {
        let key = node
            .child_node(DATA_TYPE)
            .or_else(|| dimension_path(node))?;
        self.class_type_uses
            .get(&source_loc(self.symbols[symbol].file, &key))
            .map(|(_, key)| key)
    }

    /// Read a selector with the same receivers and selections a following
    /// member would use. This preserves the association between a declaration,
    /// its type arguments and the instance that reached it (§12.6, §23.6).
    fn read_pattern_selector(
        &mut self,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
    ) -> Option<PatternValues> {
        let (receivers, last, selects) = match node.kind() {
            PATH_EXPR => self.read_named_value(scope, file, node, node),
            MEMBER_EXPR | SELECT_EXPR => self.result_member(scope, file, node),
            CALL => {
                self.read_call(scope, file, node);
                // An iterator's index can also be spelled `i.index()`.
                let path = node.child_node(PATH_EXPR)?;
                let (receivers, selects) =
                    self.iterator_receiver(scope, file, &path, &path::parse(&path))?;
                selects.index_dimension?;
                (receivers, None, selects)
            }
            _ => unreachable!("expected a receiver expression"),
        };
        // A class parameter can still change the declaration reached by the
        // selector. Keep the path to that member until specialization.
        let held = last.and_then(|last| {
            self.dependent_members.get(&last).or_else(|| {
                self.dependent_members
                    .range(Use::at(file, node)..=last)
                    .find_map(|(_, member)| {
                        member.tail.as_ref()?.ends_at(file, last).then_some(member)
                    })
            })
        });
        let mut values = if let Some(member) = held {
            PatternValues::Shared(self.held_pattern_value(member)?)
        } else {
            self.receiver_pattern_values(&receivers, scope)?
        };
        values.select(&selects);
        Some(values)
    }

    fn receiver_pattern_values(
        &self,
        receivers: &[ResultReceiver],
        scope: ScopeId,
    ) -> Option<PatternValues> {
        // A lexical pattern variable already carries the sources for all
        // readers. A subsequent match on its name inherits the same set.
        if let [ResultReceiver {
            value: Some(Cursor::Symbol(symbol)),
            site: None,
            bindings,
            ..
        }] = receivers
        {
            return self.pattern_values.get(symbol).cloned().unwrap_or_else(|| {
                Some(PatternValues::Shared(PatternValue::new(*symbol, bindings)))
            });
        }
        let values = receivers.iter().map(|receiver| {
            let site = receiver.site.map(|site| site.instance);
            let value = receiver.value.as_ref().and_then(|cursor| match *cursor {
                Cursor::Symbol(symbol) | Cursor::Member(symbol) => {
                    let mut value = self.symbol_pattern_value(symbol, &receiver.bindings, site)?;
                    // A later subpattern or locator can read a type parameter
                    // absent from the element type (e.g. a field's array key).
                    if let Some(path) = &receiver.qualifier {
                        if self.path_forwards_type(path, scope) {
                            value.qualifier = Some(path.clone());
                        }
                    }
                    Some(value)
                }
                Cursor::Scope(class, _) if self.scopes[class].kind == ScopeKind::Class => Some(
                    PatternValue::of(PatternSource::Object(class), &receiver.bindings),
                ),
                _ => None,
            });
            (site, value)
        });
        let mut values = values.collect::<Vec<_>>();
        let (_, first) = values.first()?;
        if values.iter().all(|(_, value)| value == first) {
            return values.pop()?.1.map(PatternValues::Shared);
        }
        Some(PatternValues::ByInstance(
            values
                .into_iter()
                .filter_map(|(site, value)| Some((site?, value?)))
                .collect(),
        ))
    }

    fn symbol_pattern_value(
        &self,
        symbol: SymbolId,
        bindings: &[(SymbolId, ClassArgument)],
        site: Option<InstanceId>,
    ) -> Option<PatternValue> {
        match self.pattern_values.get(&symbol) {
            Some(previous) => previous.as_ref()?.at(site).cloned(),
            None => Some(PatternValue::new(symbol, bindings)),
        }
    }

    /// A member held for the specializations of a generic class has no one
    /// declaration: the value is that member of its receiver in each.
    fn held_pattern_value(&self, member: &DependentMember) -> Option<PatternValue> {
        let bindings = member
            .qualifier
            .as_ref()
            .map_or(&[][..], |path| path.arguments.as_slice());
        let mut value = self.symbol_pattern_value(member.handle, bindings, None)?;
        value.qualifier = member.qualifier.clone().or(value.qualifier);
        value.selects.append(&member.selects);
        value.push_field(PatternField::Named(member.name.clone()));
        for step in member.tail.iter().flat_map(|tail| &tail.steps) {
            value.selects.append(&step.selects);
            value.push_field(PatternField::Named(step.segment.text.clone()));
        }
        Some(value)
    }

    /// The part `field` of the matched value `source`, matched in `scope`.
    /// Only a whole struct or union supplies fields to a subpattern. Where a
    /// type parameter gives the type of the value, its default need not have
    /// the field a specialization does, so the field is kept by name or
    /// position until the value is read.
    pub(super) fn pattern_field(
        &self,
        source: &PatternValues,
        field: PatternField,
        scope: ScopeId,
    ) -> Option<PatternValues> {
        source.project(|value| self.project_pattern_field(value, field.clone(), scope))
    }

    fn project_pattern_field(
        &self,
        source: &PatternValue,
        field: PatternField,
        scope: ScopeId,
    ) -> Option<PatternValue> {
        let dependent = !source.fields.is_empty()
            || source.qualifier.is_some()
            || self.pattern_root_type(source).is_some_and(|ty| {
                let ty = self.substitute_type(ty, &source.bindings, 0, Substitution::Forwarding);
                !self.type_parameters_read(&ty, &[], scope).is_empty()
            });
        if dependent {
            let mut value = source.clone();
            value.push_field(field);
            return Some(value);
        }
        let ty = self.pattern_members(source, &[], None);
        let (symbol, bindings) = self.field_of(&ty, &field)?;
        Some(PatternValue::new(symbol, &bindings))
    }

    fn field_of(
        &self,
        ty: &ValueMembers,
        field: &PatternField,
    ) -> Option<(SymbolId, ClassBindings)> {
        let scope = ty.scope?;
        if ty.unpacked_rank != 0 || ty.packed_rank != 0 {
            return None;
        }
        // A held member can be a property of a class object.
        if let (ScopeKind::Class, PatternField::Named(name)) = (self.scopes[scope].kind, field) {
            let Ok(Cursor::Member(symbol) | Cursor::Symbol(symbol)) =
                self.value_member(ty, name, false, 0)
            else {
                return None;
            };
            return Some((symbol, ty.bindings.clone()));
        }
        if self.scopes[scope].kind != ScopeKind::Struct {
            return None;
        }
        let symbols = &self.scopes[scope].symbols;
        let symbol = match field {
            PatternField::Named(name) => *symbols.get(name)?,
            PatternField::Position(position) => {
                let mut ordered: Vec<_> = symbols.values().copied().collect();
                ordered.sort_by_key(|&field| self.symbols[field].node.text_range().start);
                *ordered.get(*position)?
            }
        };
        Some((symbol, ty.bindings.clone()))
    }

    /// The type whose parameters can change the root of this projection.
    /// A typed associative key can depend on a different parameter from the
    /// array's element type.
    fn pattern_root_type(&self, value: &PatternValue) -> Option<&TypeRef> {
        let selects = value
            .fields
            .first()
            .map_or(&value.selects, |(selects, _)| selects);
        let PatternSource::Declaration(declaration) = value.source else {
            return None;
        };
        selects
            .index_dimension
            .and_then(|dimension| self.declared_index_key(declaration, dimension))
            .or_else(|| self.named_types.get(&declaration))
    }

    /// Record the type in the ordinary type table so a parameter of an
    /// enclosing class can still be read in each used specialization.
    pub(super) fn bind_pattern_variable(
        &mut self,
        variable: SymbolId,
        value: Option<PatternValues>,
    ) {
        self.named_types.remove(&variable);
        if let Some(PatternValues::Shared(value)) = &value {
            if let Some(ty) = self.pattern_root_type(value) {
                let ty = self.substitute_type(ty, &value.bindings, 0, Substitution::Forwarding);
                self.named_types.insert(variable, ty);
            }
        }
        self.pattern_values.insert(variable, value);
        let ty = self.value_members(variable, &[], None, None);
        self.symbols[variable].members = ty.scope;
        self.symbols[variable].array = ty.unpacked_rank > 0;
    }

    fn pattern_varies_by_instance(&self, symbol: SymbolId) -> bool {
        matches!(
            self.pattern_values.get(&symbol),
            Some(Some(PatternValues::ByInstance(_)))
        )
    }

    fn value_members(
        &self,
        handle: SymbolId,
        bindings: &[(SymbolId, ClassArgument)],
        index_dimension: Option<usize>,
        site: Option<InstanceId>,
    ) -> ValueMembers {
        match self.pattern_values.get(&handle) {
            Some(values) => values
                .as_ref()
                .and_then(|values| values.at(site))
                .map_or_else(ValueMembers::default, |value| {
                    self.pattern_members(value, bindings, index_dimension)
                }),
            None => self.declared_value_members(handle, bindings, index_dimension),
        }
    }

    fn pattern_members(
        &self,
        value: &PatternValue,
        enclosing: &[(SymbolId, ClassArgument)],
        index_dimension: Option<usize>,
    ) -> ValueMembers {
        if let PatternSource::Object(class) = value.source {
            return ValueMembers {
                scope: Some(class),
                bindings: enclosing.to_vec(),
                copied: true,
                ..ValueMembers::default()
            }
            .selected(&value.selects);
        }
        let Some((declaration, bindings)) = self.pattern_declaration(value, enclosing) else {
            return ValueMembers::default();
        };
        let selects = &value.selects;
        let ty = match index_dimension {
            // The locator operates on the subarray left after the match.
            Some(dimension) => self.declared_value_members(
                declaration,
                &bindings,
                Some(dimension + selects.indices),
            ),
            None => self
                .declared_value_members(declaration, &bindings, selects.index_dimension)
                .selected(selects),
        };
        ValueMembers { copied: true, ..ty }
    }

    /// Follow the same projections for a matched value and its declared key.
    fn pattern_declaration(
        &self,
        value: &PatternValue,
        enclosing: &[(SymbolId, ClassArgument)],
    ) -> Option<(SymbolId, ClassBindings)> {
        let PatternSource::Declaration(mut declaration) = value.source else {
            return None;
        };
        // A read held for one specialization is given what the handles of
        // the match denote there, which replaces what they gave as written.
        let mut bindings = if value.qualifier.is_some() && !enclosing.is_empty() {
            Vec::new()
        } else {
            self.substitute_bindings(&value.bindings, enclosing, 0, Substitution::Forwarding)
        };
        bindings.extend_from_slice(enclosing);
        for (selects, field) in &value.fields {
            let ty = self.declared_value_members(declaration, &bindings, selects.index_dimension);
            (declaration, bindings) = self.field_of(&ty.selected(selects), field)?;
        }
        Some((declaration, bindings))
    }

    fn declared_value_members(
        &self,
        declaration: SymbolId,
        bindings: &[(SymbolId, ClassArgument)],
        index_dimension: Option<usize>,
    ) -> ValueMembers {
        let reference = self.named_types.get(&declaration);
        let mut shape = reference
            .map(|ty| self.substituted(ty, bindings, 0).shape)
            .unwrap_or_default();
        if let Some(dimension) = index_dimension {
            shape
                .unpacked
                .extend(self.declared_dimensions(declaration, bindings, 0));
            return self.index_members(shape.unpacked, dimension, bindings);
        }
        let (scope, denoted) = reference.and_then(|ty| self.denoted(ty, bindings)).unzip();
        ValueMembers {
            written: reference.and_then(|ty| self.written_type(scope, ty, bindings)),
            declaration: Some(declaration),
            copied: false,
            virtual_interface: self.virtual_interface_of(declaration).cloned(),
            scope: scope.or_else(|| {
                self.symbols[declaration]
                    .members
                    .filter(|_| !self.is_subprogram(declaration))
            }),
            bindings: denoted.unwrap_or_default(),
            unpacked_rank: shape.unpacked.len() + self.hierarchy_rank(declaration),
            packed_rank: shape.packed.len(),
        }
    }

    /// The virtual interface the declared type of `symbol` is (IEEE 1800
    /// §25.9), through the typedefs its type names.
    fn virtual_interface_of(&self, symbol: SymbolId) -> Option<&VirtualInterface> {
        let mut symbol = symbol;
        for _ in 0..32 {
            if let Some(virtual_interface) = self.virtual_interfaces.get(&symbol) {
                return Some(virtual_interface);
            }
            let next = self.named_types.get(&symbol)?.symbol()?;
            if next == symbol {
                return None;
            }
            symbol = next;
        }
        None
    }

    /// What `name` denotes in the interface a virtual interface is of
    /// (IEEE 1800 §25.9): a component the modport its type selects reaches,
    /// an alias the modport declares (§25.5), or an instance the interface
    /// declares, read by its definition as no one instance is denoted.
    /// `None` when the interface does not declare the name.
    fn virtual_member(
        &self,
        virtual_interface: &VirtualInterface,
        name: &str,
    ) -> Option<VirtualMember> {
        let element = &self.elements[virtual_interface.interface];
        let declaration = virtual_interface
            .modport
            .as_ref()
            .and_then(|modport| element.modports.get(modport));
        if let Some(&alias) = declaration
            .and_then(|declaration| declaration.aliases)
            .and_then(|scope| self.scopes[scope].symbols.get(name))
        {
            return Some(VirtualMember::Found(Cursor::Symbol(alias)));
        }
        let symbol = self.scopes[element.scope].symbols.get(name).copied()?;
        if declaration.is_some_and(|declaration| {
            !modport_reaches(declaration, &self.symbols[symbol].kind, name)
        }) {
            return Some(VirtualMember::Hidden);
        }
        let found = match &self.symbols[symbol].kind {
            // An instance the interface declares is read by its definition,
            // as a virtual interface denotes no one instance of it; an
            // element of an instance array is once the path indexes it.
            SymbolKind::Instance {
                target: Some(_),
                gate: false,
            } if self.symbols[symbol].array => Cursor::Elements(symbol),
            SymbolKind::Instance {
                target: Some(target),
                gate: false,
            } => Cursor::Scope(self.elements[*target].scope, None),
            _ => self.cursor_of(symbol, None)?,
        };
        Some(VirtualMember::Found(found))
    }

    /// An associative array's index has the type of its selected key.
    /// Other array indices are integers and have no fields.
    fn index_members(
        &self,
        dimensions: Vec<build::UnpackedDimension>,
        dimension: usize,
        bindings: &[(SymbolId, ClassArgument)],
    ) -> ValueMembers {
        let key = match dimensions.into_iter().rev().nth(dimension) {
            Some(build::UnpackedDimension::IndexType(key)) => key,
            Some(build::UnpackedDimension::Evaluated(_)) => return ValueMembers::default(),
            // The type of the index is not known, so nor are its members.
            Some(build::UnpackedDimension::Unknown) | None => {
                return ValueMembers {
                    written: Some(TypeRef::unknown()),
                    ..ValueMembers::default()
                };
            }
        };
        let (scope, denoted) = self.denoted(&key, bindings).unzip();
        ValueMembers {
            written: self.written_type(scope, &key, bindings),
            declaration: None,
            virtual_interface: None,
            copied: false,
            scope,
            bindings: denoted.unwrap_or_default(),
            unpacked_rank: key.shape.unpacked.len(),
            packed_rank: key.shape.packed.len(),
        }
    }

    /// Resolve a value member, or return the scope searched for diagnostics.
    /// Unpacked array methods take precedence over element lookup. A packed
    /// array exposes aggregate fields only after indexing down to the element.
    fn value_member(
        &self,
        ty: &ValueMembers,
        name: &str,
        call: bool,
        receiver_indices: usize,
    ) -> Result<Cursor, Option<ScopeId>> {
        let members = ty.scope;
        if let Some(cursor) = self.trigger_state(ty, name, receiver_indices) {
            return Ok(cursor);
        }
        // The mode belongs to the random property, including a whole array.
        if name == "rand_mode"
            && !ty.copied
            && receiver_indices <= ty.unpacked_rank
            && ty
                .declaration
                .and_then(|id| self.member_qualifiers.get(&id))
                .is_some_and(|q| q.is_rand)
        {
            return Ok(Cursor::Builtin);
        }
        let array_method =
            PARAMETERLESS_ARRAY_METHODS.contains(&name) || optional_predicate_method(name);
        let array_call = call
            && (array_method
                || predicate_locator(name)
                || ARRAY_METHODS_WITH_ARGUMENTS.contains(&name));
        if receiver_indices < ty.unpacked_rank {
            return (array_method || array_call)
                .then_some(Cursor::Builtin)
                .ok_or(None);
        }
        // An index beyond the outer dimensions of an aggregate selects a
        // bit of its packed representation, which has no aggregate fields.
        let aggregate = members.is_some_and(|scope| {
            matches!(self.scopes[scope].kind, ScopeKind::Struct | ScopeKind::Enum)
        });
        if (aggregate || ty.packed_rank > 0)
            && receiver_indices - ty.unpacked_rank != ty.packed_rank
        {
            return Err(None);
        }
        if members.is_some_and(|scope| self.scopes[scope].kind == ScopeKind::Covergroup) {
            if let Some(cursor) = self.built_in_cursor(Some(ScopeKind::Covergroup), call, name) {
                return Ok(cursor);
            }
        }
        let method = StringMethod::from_name(name)
            .map(Method::String)
            .or_else(|| EnumMethod::from_name(name).map(Method::Enum));
        if matches!(method, Some(Method::Enum(_)))
            && members.is_some_and(|scope| self.scopes[scope].kind == ScopeKind::Enum)
        {
            return Ok(Cursor::Builtin);
        }
        // The components of the interface a virtual interface is of, as
        // its modport reaches them (§25.9, §25.5). One the modport does not
        // reach is not read, as one the interface does not declare is not.
        if let Some(virtual_interface) = &ty.virtual_interface {
            match self.virtual_member(virtual_interface, name) {
                Some(VirtualMember::Found(cursor)) => return Ok(cursor),
                Some(VirtualMember::Hidden) => return Err(members),
                None => {}
            }
        }
        if let Some(member) = members.and_then(|scope| self.member_in(ty.declaration, scope, name))
        {
            return Ok(Cursor::Member(member));
        }
        if let Some(cursor) = self.built_in_cursor(
            ty.declaration.and_then(|id| self.coverage_level(id)),
            call,
            name,
        ) {
            return Ok(cursor);
        }
        // The methods built into every object are members of a class
        // object: `srandom` takes the seed it is given (IEEE 1800
        // §18.13.3).
        if members.is_some_and(|scope| self.scopes[scope].kind == ScopeKind::Class)
            && object_method(name, call)
        {
            return Ok(Cursor::Builtin);
        }
        if name == "constraint_mode"
            && ty
                .declaration
                .is_some_and(|id| self.symbols[id].kind == SymbolKind::Constraint)
        {
            return Ok(Cursor::Builtin);
        }
        let builtin_call = array_call || (call && (method.is_some() || name == "srandom"));
        // No built-in type has a `strlen` or a `puts` method (§6.16), but a
        // class can declare one.
        let class_method = call && matches!(name, "strlen" | "puts");
        let recognized = match members {
            None => {
                let bare_string_method = matches!(method, Some(method @ Method::String(_)) if !method.takes_arguments(&crate::typing::data_type::DataType::String));
                builtin_call
                    || array_method
                    || bare_string_method
                    || (class_method && !self.built_in_type(ty))
            }
            // Bare names still require a declared member.
            Some(scope) => (builtin_call || class_method) && self.unread_base(scope),
        };
        recognized.then_some(Cursor::Builtin).ok_or(members)
    }

    /// Whether the class whose members the scope `scope` holds has a base
    /// whose members are not read, in the class itself or in an ancestor of
    /// it: a type the `extends` clause writes that is bound to no class. A
    /// type parameter, of the header of the class or of a scope around it,
    /// can denote a different base in each specialization (IEEE 1800
    /// §8.25), and a name that resolves to no class is reported there.
    fn unread_base(&self, scope: ScopeId) -> bool {
        if self.scopes[scope].kind != ScopeKind::Class {
            return false;
        }
        let mut seen = BTreeSet::new();
        let mut pending: Vec<ElementId> = self.scopes[scope].element.into_iter().collect();
        while let Some(class) = pending.pop() {
            if !seen.insert(class) {
                continue;
            }
            let element = &self.elements[class];
            let unbound = ClassDecl::cast(element.node.clone())
                .and_then(|declared| declared.extends().nth(element.bases().count()));
            if unbound.is_some() {
                return true;
            }
            pending.extend(element.bases());
        }
        false
    }

    /// `reference` as `ValueMembers::written` holds it, when its members
    /// `scope` are not known.
    fn written_type(
        &self,
        scope: Option<ScopeId>,
        reference: &TypeRef,
        enclosing: &[(SymbolId, ClassArgument)],
    ) -> Option<TypeRef> {
        scope
            .is_none()
            .then(|| self.substitute_type(reference, enclosing, 0, Substitution::Forwarding))
    }

    /// Whether a value with no known members is known to be of a built-in
    /// type: its keyword is written in the declaration of the value, or in
    /// that of the type it names. The type is not known when it is `type ( )`
    /// of an expression (IEEE 1800 §6.23), a type parameter nothing here
    /// gives a type or a name that resolves to none, or when none is
    /// written, as for a formal argument of a `let` (§11.12).
    fn built_in_type(&self, ty: &ValueMembers) -> bool {
        let Some(mut written) = ty.written.as_ref() else {
            // The index of an array with no key type is an integer, and a
            // cast that names no type gives a value of a built-in one.
            return ty
                .declaration
                .is_none_or(|declared| self.declares_built_in_type(declared));
        };
        for _ in 0..=32 {
            match &written.name {
                TypeName::Inline { node, .. } => return writes_built_in_type(node) == Some(true),
                // No design gives a local type parameter another type
                // (§6.20.4).
                TypeName::Symbol(symbol)
                    if self.symbols[*symbol].kind == (SymbolKind::TypeParam { local: true }) =>
                {
                    let Some(value) = self.named_types.get(symbol) else {
                        return false;
                    };
                    written = value;
                }
                _ => return false,
            }
        }
        false
    }

    /// The declarators of the list `symbol` is one of, from the first of
    /// the list to the one of `symbol` itself. `None` when no list holds it.
    fn list_entries(&self, symbol: SymbolId) -> Option<Vec<SyntaxNode>> {
        let declared = &self.symbols[symbol];
        let start = declared.node.text_range().start;
        let named = matches!(declared.node.kind(), DECL_ITEM | PARAM_ASSIGN);
        let mut list = self.files[declared.file].parse.syntax().clone();
        // The type is written beside a declarator, in the node that holds
        // it, and a node does not know the one it is in.
        let entry = loop {
            let child = list
                .children()
                .find(|child| child.text_range().contains(start))?;
            let found = if named {
                child.children().any(|item| item == declared.node)
            } else {
                child == declared.node
            };
            if found {
                break child;
            }
            list = child;
        };
        Some(
            list.child_nodes(entry.kind())
                .take_while(|other| other.text_range().start <= entry.text_range().start)
                .collect(),
        )
    }

    /// Whether the declaration of `symbol` writes the keyword of a built-in
    /// type. A formal argument, a port or a parameter that writes its name
    /// alone has the type of the one before it in its list (IEEE 1800
    /// §6.20.1, §13.3, §23.2.2.3).
    fn declares_built_in_type(&self, symbol: SymbolId) -> bool {
        self.list_entries(symbol).is_some_and(|entries| {
            entries.iter().rev().find_map(writes_built_in_type) == Some(true)
        })
    }

    /// Whether `symbol` is an untyped formal argument of a `let`, a
    /// property, a sequence or a checker (IEEE 1800 §11.12, §16.8, §16.12,
    /// §17.2): it is declared `untyped`, or writes no type before its name
    /// as no formal before it in its list does. Its type is that of the
    /// actual at each use, so none of its members is read in the declaration.
    fn untyped_formal(&self, symbol: SymbolId) -> bool {
        let declared = &self.symbols[symbol];
        if declared.node.kind() != TF_PORT {
            return false;
        }
        let scope = &self.scopes[declared.scope];
        let assertion = match scope.kind {
            ScopeKind::Checker => true,
            ScopeKind::Block => scope.owner.is_some_and(|owner| {
                matches!(
                    self.symbols[owner].kind,
                    SymbolKind::Let | SymbolKind::Property | SymbolKind::Sequence
                )
            }),
            _ => false,
        };
        if !assertion {
            return false;
        }
        let Some(entries) = self.list_entries(symbol) else {
            return false;
        };
        for entry in entries.iter().rev() {
            let Some(port) = ast::TfPort::cast(entry.clone()) else {
                return false;
            };
            if port.is_untyped() {
                return true;
            }
            if port.writes_type() {
                return false;
            }
        }
        true
    }

    /// The property `triggered` of an event (IEEE 1800 §15.5.3), and the
    /// methods `triggered` and `matched` of a named sequence (§16.13.5,
    /// §16.13.6). An element of an array of events has the property; the
    /// array has not.
    fn trigger_state(&self, ty: &ValueMembers, name: &str, indices: usize) -> Option<Cursor> {
        if !matches!(name, "triggered" | "matched") {
            return None;
        }
        let declaration = ty.declaration?;
        if self.symbols[declaration].kind == SymbolKind::Sequence
            || self.is_sequence_formal(declaration)
        {
            return (indices == 0).then_some(Cursor::TriggerState);
        }
        (name == "triggered" && indices == ty.unpacked_rank && self.is_event(declaration))
            .then_some(Cursor::TriggerState)
    }

    /// Whether `symbol` is a formal argument of type `sequence`, which it
    /// writes or takes from a formal before it (§16.8.1).
    fn is_sequence_formal(&self, symbol: SymbolId) -> bool {
        if self.symbols[symbol].node.kind() != TF_PORT {
            return false;
        }
        let Some(entries) = self.list_entries(symbol) else {
            return false;
        };
        entries
            .iter()
            .rev()
            .filter_map(|entry| ast::TfPort::cast(entry.clone()))
            .find(|port| port.writes_type())
            .is_some_and(|port| {
                port.syntax()
                    .descendant_tokens()
                    .any(|token| token.kind() == KW_sequence)
            })
    }

    /// Whether the value `symbol` declares is an event (§6.17): it is
    /// declared by `event`, or its type names one through typedefs.
    fn is_event(&self, symbol: SymbolId) -> bool {
        let mut symbol = symbol;
        for _ in 0..32 {
            if self.symbols[symbol].kind == SymbolKind::Event || self.event_typed.contains(&symbol)
            {
                return true;
            }
            match self.named_types.get(&symbol).and_then(TypeRef::symbol) {
                Some(next) if next != symbol => symbol = next,
                _ => return false,
            }
        }
        false
    }

    /// The cursor of a member every value at a coverage `level` has, when
    /// `name` is one of them; `None` when it is not.
    fn built_in_cursor(
        &self,
        coverage: Option<ScopeKind>,
        call: bool,
        name: &str,
    ) -> Option<Cursor> {
        if !self.built_in_member(coverage, call, name) {
            return None;
        }
        Some(match (name, coverage) {
            ("option" | "type_option", Some(level)) => {
                Cursor::CoverageOption(name == "type_option", level)
            }
            _ => Cursor::Builtin,
        })
    }

    /// The member named `name` of what the scope `members` holds: a class
    /// looks through its base classes (§8.25), a covergroup in its coverage
    /// items, which its formal arguments are not reached through (§19.3),
    /// and any other scope in its names.
    fn member_in(
        &self,
        handle: Option<SymbolId>,
        members: ScopeId,
        name: &str,
    ) -> Option<SymbolId> {
        match self.scopes[members].kind {
            ScopeKind::Enum => {
                // Preserve lookup through a declaration of a class-local enum type.
                let class_enum = handle.is_some_and(|id| self.symbols[id].members == Some(members))
                    && self.scopes[members]
                        .parent
                        .is_some_and(|p| self.scopes[p].kind == ScopeKind::Class);
                self.scopes[members]
                    .symbols
                    .get(name)
                    .copied()
                    .filter(|_| class_enum)
            }
            ScopeKind::Class => self.scopes[members]
                .element
                .and_then(|element| self.tables().class_member(element, name)),
            ScopeKind::Covergroup => self.scopes[members].coverage.get(name).copied(),
            _ => self.scopes[members].symbols.get(name).copied(),
        }
    }

    /// The coverage level of the members of the value `symbol`, when it is
    /// a covergroup, a coverpoint or a cross (§19.7).
    fn coverage_level(&self, symbol: SymbolId) -> Option<ScopeKind> {
        let kind = self.symbols[symbol]
            .members
            .map(|members| self.scopes[members].kind);
        match (kind, &self.symbols[symbol].kind) {
            (Some(ScopeKind::Covergroup), _) | (_, SymbolKind::Covergroup) => {
                Some(ScopeKind::Covergroup)
            }
            (Some(ScopeKind::Cross), _) | (_, SymbolKind::Cross) => Some(ScopeKind::Cross),
            (Some(ScopeKind::Coverpoint), _) | (_, SymbolKind::Coverpoint) => {
                Some(ScopeKind::Coverpoint)
            }
            _ => None,
        }
    }

    /// Whether `name` is a member every value at a coverage `level` has:
    /// the built-in structures of §19.7 and the methods of Table 19-5: a
    /// method that takes no argument with or without parentheses, the rest
    /// for a call.
    fn built_in_member(&self, coverage: Option<ScopeKind>, is_call: bool, name: &str) -> bool {
        (coverage.is_some() && matches!(name, "option" | "type_option"))
            || (coverage.is_some() && PARAMETERLESS_COVERAGE_METHODS.contains(&name))
            || (coverage == Some(ScopeKind::Covergroup)
                && (name == "sample" || (is_call && name == "set_inst_name")))
    }

    fn automatic_subprogram(&self, scope: ScopeId) -> bool {
        for id in std::iter::successors(Some(scope), |&id| self.scopes[id].parent) {
            let current = &self.scopes[id];
            if current.kind == ScopeKind::Class {
                return true;
            }
            let Some(node) = &current.node else {
                continue;
            };
            let header = node
                .child_node(MODULE_HEADER)
                .unwrap_or_else(|| node.clone());
            if let Some(lifetime) = header
                .children_with_tokens()
                .find(|item| item.kind().is_lifetime())
            {
                return lifetime.kind() == KW_automatic;
            }
        }
        false
    }

    fn member_cursor(
        &mut self,
        symbol: SymbolId,
        instance: Option<InstanceId>,
        segment: &Segment,
        file: FileId,
        text: impl fmt::Display,
    ) -> Option<Cursor> {
        let cursor = self.cursor_of(symbol, instance);
        if let Some(id) = instance.filter(|_| cursor.is_none()) {
            if self.scopes[self.symbols[symbol].scope]
                .bound_nets
                .contains(&symbol)
            {
                self.error(file, segment.node.text_range(), format!(
                    "`{}` is not declared in `{}`: it is an implicit net of the instances a `bind` directive names ({text})",
                    segment.text, self.instances[id].name
                ));
            } else if self.bound.contains_key(&symbol) {
                self.error(file, segment.node.text_range(), format!(
                    "`{}` is not an instance in `{}`: a `bind` directive binds it into the instances it names ({text})",
                    segment.text, self.instances[id].name
                ));
            } else if matches!(self.symbols[symbol].kind, SymbolKind::Element(element) if self.is_nested(element))
            {
                self.error(
                    file,
                    segment.node.text_range(),
                    format!(
                        "`{}` is not an instance in `{}` ({text})",
                        segment.text, self.instances[id].name
                    ),
                );
            }
        }
        cursor
    }

    /// A nested body can find a symbol in an enclosing module (§23.4).
    /// Follow the reader's own parent chain to the instance that owns that
    /// declaration. A local declaration, including one hiding an outer
    /// name, stays in the reader.
    fn declaring_instance(&self, symbol: SymbolId, reader: InstanceId) -> InstanceId {
        if !self.instances[reader]
            .element
            .is_some_and(|id| self.is_nested(id))
        {
            return reader;
        }
        let Some(owner) = self.element_of(self.symbols[symbol].scope) else {
            return reader;
        };
        std::iter::successors(Some(reader), |&id| self.instances[id].parent)
            .find(|&id| self.instances[id].element == Some(owner))
            .unwrap_or(reader)
    }

    /// Where a symbol lets a hierarchical name go.
    fn cursor_of(&self, symbol: SymbolId, instance: Option<InstanceId>) -> Option<Cursor> {
        let instance = instance.map(|reader| self.declaring_instance(symbol, reader));
        let symbol = match instance {
            Some(parent) => self.declaration_in(symbol, parent)?,
            None => symbol,
        };
        match &self.symbols[symbol].kind {
            SymbolKind::Instance { .. } => Some(
                instance
                    .and_then(|instance| self.instance_children.get(&(instance, symbol)).copied())
                    .map_or(Cursor::Symbol(symbol), Cursor::Instance),
            ),
            // A port written with a virtual interface type is the variable
            // its type declares (§25.9), reported where it is declared.
            SymbolKind::InterfacePort { .. } if self.virtual_interfaces.contains_key(&symbol) => {
                Some(Cursor::Symbol(symbol))
            }
            SymbolKind::InterfacePort { .. } => Some(Cursor::Interface {
                port: symbol,
                site: instance,
                binding: None,
            }),
            SymbolKind::Modport => Some(Cursor::Modport(symbol, instance)),
            SymbolKind::Scope => self.symbols[symbol]
                .members
                .map(|scope| Cursor::Scope(scope, instance)),
            SymbolKind::Element(element) => {
                if self.elements[*element].kind == ElementKind::Package {
                    return Some(Cursor::Package(*element));
                }
                if self.elements[*element].kind.is_instantiated() {
                    // An implicit nested instance may exist only in the
                    // parents where a generate branch was inactive.
                    return self
                        .instance_children
                        .get(&(instance?, symbol))
                        .copied()
                        .map(Cursor::Instance);
                }
                Some(Cursor::Scope(self.elements[*element].scope, None))
            }
            _ => Some(Cursor::Symbol(symbol)),
        }
    }

    /// The scope a `this` or `super` name is read in: the class the name is
    /// written in, or its base class (IEEE 1800 §8).
    fn class_context(
        &mut self,
        scope: ScopeId,
        file: FileId,
        first: &Segment,
        text: &str,
        is_super: bool,
    ) -> Option<Cursor> {
        let mut current = Some(scope);
        let mut class = None;
        while let Some(id) = current {
            if self.scopes[id].kind == ScopeKind::Class {
                class = Some(id);
                break;
            }
            current = self.scopes[id].parent;
        }
        let Some(class) = class else {
            let keyword = if is_super { "super" } else { "this" };
            self.error(
                file,
                first.node.text_range(),
                format!("`{keyword}` is used outside a class ({text})"),
            );
            return None;
        };
        if !is_super {
            return Some(Cursor::Scope(class, None));
        }
        let element = self.scopes[class].element?;
        match self.elements[element].base {
            Some(base) => Some(Cursor::Scope(self.elements[base].scope, None)),
            None => {
                let name = self.elements[element].name.clone();
                self.error(
                    file,
                    first.node.text_range(),
                    format!("`super` is used in class `{name}`, which has no base class ({text})"),
                );
                None
            }
        }
    }
}

impl Design {
    fn tables(&self) -> Tables<'_> {
        Tables {
            scopes: &self.scopes,
            elements: &self.elements,
            symbols: &self.symbols,
            hide_unit: false,
            bound: &[],
        }
    }
}

pub(crate) fn lookup_lexical(
    design: &Design,
    scope: ScopeId,
    name: &str,
) -> Result<SymbolId, Miss> {
    lookup(&design.tables(), scope, name, None)
        .map(|(symbol, _)| symbol)
        .or_else(|miss| match miss {
            Miss::NotFound => std_class_seen(design, scope, name).ok_or(miss),
            _ => Err(miss),
        })
}

/// The class `name` of the built-in package `std` (IEEE 1800 §26.7) as
/// `scope` sees it where nothing else has the name: a scope of a file read
/// as Verilog-2005 has no package.
fn std_class_seen(design: &Design, scope: ScopeId, name: &str) -> Option<SymbolId> {
    let read_in = &design.scopes[scope];
    let language = design.files[read_in.file].parse.syntax().language();
    if read_in.kind != ScopeKind::Unit && language != Language::SystemVerilog {
        return None;
    }
    exported(&design.tables(), design.std?, name)
}

/// The packages whose wildcard import, in the scopes from `scope` out to
/// `$unit`, exports `name`.
pub(crate) fn wildcard_sources(design: &Design, scope: ScopeId, name: &str) -> Vec<ElementId> {
    let mut sources = Vec::new();
    let mut current = Some(scope);
    while let Some(id) = current {
        if design.scopes[id].symbols.contains_key(name) {
            break;
        }
        for import in &design.scopes[id].wildcard_imports {
            if let Some(package) = import.package {
                if exported(&design.tables(), package, name).is_some() {
                    sources.push(package);
                }
            }
        }
        current = design.scopes[id].parent;
    }
    sources
}

/// The functions or tasks an upward call name found, each with the instances
/// that found it; one function with no instances for any other name.
#[derive(Default)]
struct Callees {
    found: Vec<(SymbolId, Vec<InstanceId>)>,
}

impl Callees {
    fn from_receivers(receivers: &[ResultReceiver]) -> Self {
        let mut callees = Self::default();
        for receiver in receivers {
            let Some(Cursor::Member(id)) = receiver.value else {
                continue;
            };
            callees.add(id, receiver.site.map(|site| site.instance));
        }
        callees
    }

    fn add(&mut self, id: SymbolId, site: Option<InstanceId>) {
        if let Some((_, instances)) = self.found.iter_mut().find(|(symbol, _)| *symbol == id) {
            instances.extend(site);
        } else {
            self.found.push((id, site.into_iter().collect()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_chain_links_need_no_receiver_spelling() {
        let source = "module m; initial $display(make()[0].x); endmodule";
        let tree = iapyx_syntax::parse_systemverilog(source).syntax();
        for kind in [MEMBER_EXPR, SELECT_EXPR] {
            let link = tree.descendant(kind).unwrap();
            assert!(enclosed_chain(link).is_none(), "{kind:?}");
        }
    }
}
