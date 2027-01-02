//! What expression typing and constant evaluation need from name resolution.
//!
//! They resolve nothing themselves. A [`Resolver`] answers, for a path of
//! names, what the path names here: a type, a value and its type (a
//! parameter's value is a constant; a variable's is not), or a function. The
//! scope tree that answers for a design is the work of name resolution; a
//! [`MapScope`] answers from a table of names, which the tests use and which
//! a flat scope, a constant function's locals or a package's items, is.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::Mutex;

use iapyx_syntax::ast::{AstNode, FunctionDecl};
use iapyx_syntax::{SyntaxKind, SyntaxNode, TextRange};

use super::expr::undetermined_parameter_read;
use crate::design::TimeScale;
use crate::typing::data_type::DataType;
use crate::typing::diagnostics::Diagnostics;
use crate::typing::value::Value;

/// The `pkg` and the `name` of a path that starts `pkg::name`.
pub(crate) fn qualified(path: &SyntaxNode) -> Option<(&str, &str)> {
    let mut parts = path.children_with_tokens().filter(|part| !part.is_trivia());
    let first = parts
        .next()
        .filter(|part| part.kind() == SyntaxKind::PATH_NAME)?;
    parts
        .next()
        .filter(|part| part.kind() == SyntaxKind::COLON2)?;
    let second = parts
        .next()
        .filter(|part| part.kind() == SyntaxKind::PATH_NAME)?;
    Some((
        path.text_at(first.text_range()),
        path.text_at(second.text_range()),
    ))
}

/// A dot after a name with no value binding crosses a scope boundary
/// (§23.7). Keep the complete path, including selects, in the diagnostic.
pub(crate) fn hierarchical_name_error(
    path: &SyntaxNode,
    is_hierarchical_receiver: impl FnOnce(&str) -> bool,
) -> Option<String> {
    // After `pkg::name` a dot selects a member of what the package declares.
    let separator = path
        .children_with_tokens()
        .find(|child| matches!(child.kind(), SyntaxKind::DOT | SyntaxKind::COLON2));
    if separator.is_none_or(|first| first.kind() != SyntaxKind::DOT)
        || !is_hierarchical_receiver(identifier_key(path.child_text(SyntaxKind::PATH_NAME)?))
    {
        return None;
    }
    let name: String = path.text().split_whitespace().collect();
    Some(format!(
        "`{name}` is a hierarchical name: a constant expression reads none \
         (IEEE 1800-2017 §6.20.2, §11.2.1)"
    ))
}

/// The name an identifier is compared by. An escaped identifier whose
/// characters are those of a simple identifier is that identifier (IEEE
/// 1364-2005 §2.7.1), so `\leaf ` names `leaf`; any other escaped identifier
/// keeps its backslash.
pub(crate) fn identifier_key(text: &str) -> &str {
    let Some(rest) = text.strip_prefix('\\') else {
        return text;
    };
    let rest = rest.trim_end();
    let mut chars = rest.chars();
    let simple = chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if simple {
        rest
    } else {
        text
    }
}

/// What a path names.
#[derive(Clone, Debug, PartialEq)]
pub enum Binding {
    /// A type: a typedef, or a type parameter after its substitution.
    Type(DataType),
    /// A value and its type: a parameter, a localparam, a specparam, a
    /// genvar or an enum member has a constant value; a variable, a net or
    /// a port has none here.
    Value { ty: DataType, value: Option<Value> },
    /// A function or a task.
    Function(FunctionDecl),
}

impl Binding {
    /// A constant of a type.
    pub fn constant(ty: DataType, value: Value) -> Binding {
        Binding::Value {
            ty,
            value: Some(value),
        }
    }

    /// A variable of a type, whose value is not a constant.
    pub fn variable(ty: DataType) -> Binding {
        Binding::Value { ty, value: None }
    }

    /// The type of the value, when the path names one.
    pub fn ty(&self) -> Option<&DataType> {
        match self {
            Binding::Type(_) | Binding::Function(_) => None,
            Binding::Value { ty, .. } => Some(ty),
        }
    }

    /// The constant value, when the path names a constant.
    pub fn value(&self) -> Option<&Value> {
        match self {
            Binding::Type(_) | Binding::Function(_) => None,
            Binding::Value { value, .. } => value.as_ref(),
        }
    }

    /// The function, when the path names one.
    pub fn function(&self) -> Option<&FunctionDecl> {
        match self {
            Binding::Function(function) => Some(function),
            Binding::Type(_) | Binding::Value { .. } => None,
        }
    }
}

/// What `index` of the iterator of an array method gives (IEEE 1800-2017
/// §7.12.4).
#[derive(Clone, Debug, PartialEq)]
pub struct IteratorIndex {
    /// The index of the element in the first dimension of the array, in the
    /// type that dimension is indexed by. `None` for the wildcard index type
    /// `*`, whose keys have no one type.
    pub binding: Option<Binding>,
    /// How many unpacked dimensions the array has.
    pub dimensions: usize,
}

/// The element the iterator of an array method stands for (IEEE 1800-2017
/// §7.12): a copy of its own, which a method called in the `with` clause
/// writes, as a pop of a queue and a key iterator do. A later read of the
/// iterator in the same clause sees the write, and the array does not. The
/// standard leaves what such a side effect gives open, and the copy is what
/// the pinned Verilator gives.
#[derive(Debug)]
pub struct IteratorElement {
    binding: RefCell<Binding>,
    /// Set while the frame of a constant function holds the copy as a
    /// variable of its own, for a method to write it.
    lent: Cell<bool>,
}

impl IteratorElement {
    fn new(binding: Binding) -> Self {
        Self {
            binding: RefCell::new(binding),
            lent: Cell::new(false),
        }
    }

    /// The element as the clause left it so far, with its type.
    pub(super) fn binding(&self) -> Binding {
        self.binding.borrow().clone()
    }

    /// Gives the copy what a method made of it.
    pub(super) fn set(&self, binding: Binding) {
        *self.binding.borrow_mut() = binding;
    }

    /// Marks the copy as held by a frame. `true` when one holds it already:
    /// a select of the path a method writes through has written it too.
    pub(super) fn lend(&self) -> bool {
        self.lent.replace(true)
    }

    pub(super) fn give_back(&self) {
        self.lent.set(false);
    }

    fn has_value(&self) -> bool {
        self.binding.borrow().value().is_some()
    }
}

/// How a name in the declaring scope may be used by a constant function.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ConstantName {
    /// A constant or a type can supply a value or a member.
    ConstantOrType,
    /// A net, variable or port has a type, but its value is unavailable.
    Variable,
    /// A specify parameter whose type is visible but whose value is unavailable.
    Specparam,
    /// An unknown name or a declaration outside the value/type namespace.
    Other,
}

/// Anonymous return types belong to their function declaration in its scope.
#[derive(Debug, Default)]
pub struct FunctionReturnTypes {
    by_range: Mutex<HashMap<TextRange, Vec<(FunctionDecl, DataType)>>>,
}

impl Clone for FunctionReturnTypes {
    fn clone(&self) -> Self {
        Self {
            by_range: Mutex::new(self.by_range.lock().unwrap().clone()),
        }
    }
}

impl FunctionReturnTypes {
    pub(super) fn bind(&self, function: &FunctionDecl, ty: DataType) -> DataType {
        let mut types = self.by_range.lock().unwrap();
        let declarations = types.entry(function.syntax().text_range()).or_default();
        // The same range in two separately parsed sources is two declarations.
        for (decl, bound) in declarations.iter() {
            if decl == function && *bound == ty {
                return bound.clone();
            }
        }
        declarations.push((function.clone(), ty.clone()));
        ty
    }
}

/// The selected value of a min:typ:max expression (IEEE 1800 §11.11).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DelayCorner {
    Min,
    #[default]
    Typ,
    Max,
}

impl DelayCorner {
    pub(super) fn select<T>(self, values: &[T]) -> Option<&T> {
        let index = match self {
            Self::Min => 0,
            Self::Typ => 1,
            Self::Max => 2,
        };
        values.get(index).or_else(|| values.first())
    }
}

/// What a path names in a scope.
pub trait Resolver {
    /// What `path` names, its segments outermost first: `top.u1.P` is
    /// `["top", "u1", "P"]` and `pkg::T` is `["pkg", "T"]`. `None` when the
    /// scope does not know the path. Segments use their source spelling.
    /// In each scope, equivalent escaped and plain identifiers name the
    /// same binding before lookup continues in the parent.
    fn lookup(&self, path: &[&str]) -> Option<Binding>;

    /// The scope this one adds names above, such as the scope around a
    /// constant function's locals. A method below that depends on no name is
    /// answered by that scope, unless this one answers it itself. A method
    /// that takes a name is not passed on: this scope may hide the name, so
    /// it has to look among its own names first.
    fn enclosing(&self) -> Option<&dyn Resolver> {
        None
    }

    /// Reports a reference that is invalid at this use, such as a cyclic or out-of-order read.
    fn reference_error(&self, _name: &str, _at: TextRange) -> Option<String> {
        None
    }

    /// Looks up a binding for a type-only expression. Lazy resolvers can
    /// leave initializers unevaluated when the declaration supplies a type.
    fn lookup_type(&self, path: &[&str]) -> Option<Binding> {
        self.lookup(path)
    }

    /// Classifies a free name without requiring its parameter value. A lazy
    /// resolver can validate an untaken branch without evaluating that branch.
    fn constant_name(&self, name: &str) -> ConstantName {
        match self.lookup(&[name]) {
            Some(Binding::Value { value: None, .. }) => ConstantName::Variable,
            Some(Binding::Value { .. } | Binding::Type(_)) => ConstantName::ConstantOrType,
            _ => ConstantName::Other,
        }
    }

    /// [`Self::constant_name`] of the name read at `at`. A resolver that
    /// knows where its declarations stand skips those after the read.
    fn constant_name_at(&self, name: &str, _at: TextRange) -> ConstantName {
        self.constant_name(name)
    }

    /// The error of reading `name` as a value where the scope declares
    /// something that is no value to read, as a genvar outside its loop is
    /// (IEEE 1800-2017 §27.4). `None` for every other name, one the scope
    /// does not declare included.
    fn non_value_error(&self, _name: &str) -> Option<String> {
        None
    }

    /// Whether this scope or one around it declares `name`, whatever it
    /// names: a value, a type, a function, or a name that is no value to read.
    fn declares(&self, name: &str) -> bool {
        self.lookup(&[name]).is_some()
            || self.function(&[name]).is_some()
            || self.constant_name(name) != ConstantName::Other
    }

    /// Whether a dot after this identifier crosses a scope boundary (§23.7).
    /// The caller normalizes equivalent escaped and plain names. Elaboration
    /// distinguishes instance and block names from local value bindings.
    /// Flat scopes leave dotted names to ordinary lookup.
    fn is_hierarchical_receiver(&self, _name: &str) -> bool {
        false
    }

    /// Whether the design declares a package `name`, so that a path of two
    /// names that starts with it is looked up in the package (§26.3). A flat
    /// scope knows no package.
    fn is_package(&self, name: &str) -> bool {
        self.enclosing().is_some_and(|outer| outer.is_package(name))
    }

    /// The error of a name qualified with `::` that no lookup found, where
    /// the scope knows what the qualifier is. `None` for a qualifier it does
    /// not know.
    fn qualified_name_error(&self, path: &SyntaxNode) -> Option<String> {
        self.enclosing()?.qualified_name_error(path)
    }

    /// The function `path` names. A scope where a value shadows a function's
    /// name, as a constant function's own name does inside its body,
    /// answers with the function rather than the value.
    fn function(&self, path: &[&str]) -> Option<FunctionDecl> {
        self.lookup(path)
            .and_then(|binding| binding.function().cloned())
    }

    /// The function types owned by this declaring scope. Without persistent
    /// storage, an evaluator keeps the types for the duration of its calls.
    fn function_return_types(&self) -> Option<&FunctionReturnTypes> {
        self.enclosing()?.function_return_types()
    }

    /// Records a function whose body is being checked for a constant call, or rejects a function
    /// the scope disallows in a constant expression.
    fn enter_constant_function(&self, function: &FunctionDecl) -> Result<(), &'static str> {
        self.enclosing()
            .map_or(Ok(()), |outer| outer.enter_constant_function(function))
    }

    /// Records a function named in the operand of a type query. The query
    /// reads the type the function returns and runs nothing (IEEE 1800-2017
    /// §20.6.2), so the function is not called as a constant function and the
    /// scope asks none of the rules of one.
    fn enter_queried_function(&self, function: &FunctionDecl) {
        if let Some(outer) = self.enclosing() {
            outer.enter_queried_function(function);
        }
    }

    /// Whether this is the scope of a constant function's body, where a
    /// name in another scope is not allowed (IEEE 1364-2005 §10.3.5).
    fn is_constant_function(&self) -> bool {
        self.enclosing()
            .is_some_and(|outer| outer.is_constant_function())
    }

    /// Whether local variables may supply values while evaluating a constant
    /// function body. A declaration-time constant only sees their types.
    fn permits_function_local_reads(&self) -> bool {
        self.enclosing()
            .is_some_and(|outer| outer.permits_function_local_reads())
    }

    /// Whether the local variable is declared const.
    fn is_const_variable(&self, _name: &str) -> bool {
        false
    }

    /// Whether `name` is a variable or an argument of a function whose call
    /// or body is typed here with no value for it. An expression that needs
    /// its value waits for a call that binds one.
    fn is_unvalued_local(&self, _name: &str) -> bool {
        false
    }

    /// The index of the element `name` stands for, where it is the iterator
    /// of an array method whose `with` clause is being read (IEEE 1800-2017
    /// §7.12.4). `None` for every other name.
    fn iterator_index(&self, _name: &str) -> Option<&IteratorIndex> {
        None
    }

    /// The copy of an element `name` holds, where it is the iterator of an
    /// array method whose `with` clause is being read (IEEE 1800-2017
    /// §7.12). `None` for every other name.
    fn iterator_element(&self, _name: &str) -> Option<&IteratorElement> {
        None
    }

    /// Whether the local name is declared as a net, which no procedural
    /// write or iterator argument can drive.
    fn is_net(&self, _name: &str) -> bool {
        false
    }

    /// The timing corner used when evaluating expressions in this scope.
    fn delay_corner(&self) -> DelayCorner {
        self.enclosing()
            .map_or(DelayCorner::Typ, |outer| outer.delay_corner())
    }

    /// The hierarchical name of the scope, what `%m` writes. `None` where
    /// the scope is part of no hierarchy.
    fn scope_name(&self) -> Option<String> {
        self.enclosing()?.scope_name()
    }

    /// The scale of time of the scope: what a time literal is measured in.
    fn time_scale(&self) -> TimeScale {
        self.enclosing()
            .map_or(TimeScale::DEFAULT, |outer| outer.time_scale())
    }

    /// Declarations visible at this function when the module is still being
    /// built (for example, during evaluation of a port header).
    fn bindings_at_function(&self, function: &FunctionDecl) -> Option<Rc<MapScope>> {
        self.enclosing()?.bindings_at_function(function)
    }

    /// The scope a function called from here was declared in, when this
    /// scope adds names above another, as the body of a constant function
    /// does: a callee reads its free names there, never among the names
    /// added here (IEEE 1800-2017 §13.4.1). `None` for a scope that is
    /// itself a declaring scope.
    fn declaring_scope(&self) -> Option<&dyn Resolver> {
        let outer = self.enclosing()?;
        Some(outer.declaring_scope().unwrap_or(outer))
    }

    /// The scope `function` was declared in, where its signature and its
    /// body read their free names. [`Self::declaring_scope`] for a resolver
    /// with one scope for every function. A resolver over nested scopes
    /// answers with the scope of the declaration, as a function a generate
    /// block declares reads the parameters of the block (IEEE 1800-2017
    /// §27.2). `None` for a scope that is itself where it was declared.
    fn declaring_scope_of(&self, function: &FunctionDecl) -> Option<&dyn Resolver> {
        match self.enclosing() {
            Some(outer) => Some(outer.declaring_scope_of(function).unwrap_or(outer)),
            None => self.declaring_scope(),
        }
    }
}

/// The module supplies forward function declarations. While reading its
/// header, ordinary names come from the bindings at each callee instead.
pub(super) struct FunctionScope<'a> {
    module: &'a dyn Resolver,
    lexical: Option<FunctionBindings<'a>>,
}

struct FunctionBindings<'a> {
    module: &'a dyn Resolver,
    names: Rc<MapScope>,
}

impl<'a> FunctionScope<'a> {
    pub(super) fn new(site: &'a dyn Resolver, function: &FunctionDecl) -> Self {
        let module = site.declaring_scope_of(function).unwrap_or(site);
        let lexical = module
            .bindings_at_function(function)
            .map(|names| FunctionBindings { module, names });
        Self { module, lexical }
    }

    /// Where to resolve callees after leaving this function's own bindings.
    pub(super) fn declaring_scope(&self) -> &'a dyn Resolver {
        self.module
    }

    pub(super) fn resolver(&self) -> &dyn Resolver {
        match &self.lexical {
            Some(bindings) => bindings,
            None => self.module,
        }
    }
}

impl Resolver for FunctionBindings<'_> {
    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        self.names
            .lookup(path)
            .or_else(|| self.module.function(path).map(Binding::Function))
    }

    fn reference_error(&self, name: &str, at: TextRange) -> Option<String> {
        self.names
            .reference_error(name, at)
            .or_else(|| self.module.reference_error(name, at))
    }

    fn non_value_error(&self, name: &str) -> Option<String> {
        self.names
            .get(name)
            .is_none()
            .then(|| self.module.non_value_error(name))
            .flatten()
    }

    fn is_net(&self, name: &str) -> bool {
        self.names.is_net(name)
    }

    fn is_const_variable(&self, name: &str) -> bool {
        self.names.is_const_variable(name)
    }

    fn qualified_name_error(&self, path: &SyntaxNode) -> Option<String> {
        self.module.qualified_name_error(path)
    }

    fn delay_corner(&self) -> DelayCorner {
        self.module.delay_corner()
    }

    fn scope_name(&self) -> Option<String> {
        self.module.scope_name()
    }

    fn time_scale(&self) -> TimeScale {
        self.names.time_scale()
    }

    fn declaring_scope(&self) -> Option<&dyn Resolver> {
        Some(self.module)
    }

    fn declaring_scope_of(&self, function: &FunctionDecl) -> Option<&dyn Resolver> {
        Some(
            self.module
                .declaring_scope_of(function)
                .unwrap_or(self.module),
        )
    }
}

/// Names an expression declares for a part of itself, in the order bound: the
/// variables of the patterns of a predicate (IEEE 1800-2017 §12.6.3), each
/// with its value where its pattern matched a constant, or the iterator of an
/// array method (§7.12).
#[derive(Default)]
pub(super) struct LocalNames(Vec<LocalName>);

struct LocalName {
    name: String,
    /// What the name stands for. A method writes the copy of an iterator.
    element: IteratorElement,
    /// What `index` of the name gives, for an iterator alone.
    index: Option<IteratorIndex>,
}

impl LocalNames {
    /// The iterator `name` of an array method, which stands for an element.
    pub(super) fn iterator(name: &str, element: Binding, index: IteratorIndex) -> Self {
        Self(vec![LocalName {
            name: identifier_key(name).to_owned(),
            element: IteratorElement::new(element),
            index: Some(index),
        }])
    }

    pub(super) fn bind(&mut self, name: &str, ty: DataType, value: Option<Value>) {
        self.0.push(LocalName {
            name: identifier_key(name).to_owned(),
            element: IteratorElement::new(Binding::Value { ty, value }),
            index: None,
        });
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// [`LocalNames`] above the scope of the expression they stand in.
pub(super) struct LocalScope<'a> {
    pub(super) parent: &'a dyn Resolver,
    pub(super) names: &'a LocalNames,
    /// A constant expression sees the names and their types, and no value.
    pub(super) values: bool,
}

impl LocalScope<'_> {
    /// The latest binding of a name: a later one shadows an earlier one.
    fn local(&self, name: &str) -> Option<&LocalName> {
        let key = identifier_key(name);
        self.names.0.iter().rev().find(|local| local.name == key)
    }
}

impl Resolver for LocalScope<'_> {
    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        let (name, rest) = path.split_first()?;
        let Some(local) = self.local(name) else {
            return self.parent.lookup(path);
        };
        if !rest.is_empty() {
            return None;
        }
        let binding = local.element.binding();
        if self.values {
            Some(binding)
        } else {
            binding.ty().cloned().map(Binding::variable)
        }
    }

    fn lookup_type(&self, path: &[&str]) -> Option<Binding> {
        match path.first().and_then(|name| self.local(name)) {
            Some(_) => self.lookup(path),
            None => self.parent.lookup_type(path),
        }
    }

    fn enclosing(&self) -> Option<&dyn Resolver> {
        Some(self.parent)
    }

    fn reference_error(&self, name: &str, at: TextRange) -> Option<String> {
        match self.local(name) {
            Some(_) => None,
            None => self.parent.reference_error(name, at),
        }
    }

    fn constant_name(&self, name: &str) -> ConstantName {
        match self.local(name) {
            // A skipped operand is checked from inside the projection,
            // after the reduction has bound the current element.
            Some(local) if self.values && local.index.is_some() && local.element.has_value() => {
                ConstantName::ConstantOrType
            }
            Some(_) => ConstantName::Variable,
            None => self.parent.constant_name(name),
        }
    }

    fn constant_name_at(&self, name: &str, at: TextRange) -> ConstantName {
        match self.local(name) {
            Some(_) => self.constant_name(name),
            None => self.parent.constant_name_at(name, at),
        }
    }

    fn non_value_error(&self, name: &str) -> Option<String> {
        match self.local(name) {
            Some(_) => None,
            None => self.parent.non_value_error(name),
        }
    }

    fn is_hierarchical_receiver(&self, name: &str) -> bool {
        self.local(name).is_none() && self.parent.is_hierarchical_receiver(name)
    }

    fn function(&self, path: &[&str]) -> Option<FunctionDecl> {
        match path.first().and_then(|name| self.local(name)) {
            Some(_) => None,
            None => self.parent.function(path),
        }
    }

    fn is_const_variable(&self, name: &str) -> bool {
        self.local(name).is_none() && self.parent.is_const_variable(name)
    }

    fn is_unvalued_local(&self, name: &str) -> bool {
        match self.local(name) {
            Some(local) => !self.values || !local.element.has_value(),
            None => self.parent.is_unvalued_local(name),
        }
    }

    fn iterator_index(&self, name: &str) -> Option<&IteratorIndex> {
        match self.local(name) {
            Some(local) => local.index.as_ref(),
            None => self.parent.iterator_index(name),
        }
    }

    fn iterator_element(&self, name: &str) -> Option<&IteratorElement> {
        match self.local(name) {
            Some(local) => local.index.as_ref().map(|_| &local.element),
            None => self.parent.iterator_element(name),
        }
    }

    fn is_net(&self, name: &str) -> bool {
        self.local(name).is_none() && self.parent.is_net(name)
    }

    fn declaring_scope(&self) -> Option<&dyn Resolver> {
        self.parent.declaring_scope()
    }

    /// A function the expression calls sees none of the names.
    fn declaring_scope_of(&self, function: &FunctionDecl) -> Option<&dyn Resolver> {
        Some(
            self.parent
                .declaring_scope_of(function)
                .unwrap_or(self.parent),
        )
    }
}

/// A scope that answers from a table of single names.
#[derive(Clone, Debug, Default)]
pub struct MapScope {
    names: BTreeMap<String, Binding>,
    const_variables: BTreeSet<String>,
    nets: BTreeSet<String>,
    undetermined: BTreeSet<String>,
    function_returns: FunctionReturnTypes,
    time_scale: Option<TimeScale>,
}

impl PartialEq for MapScope {
    fn eq(&self, other: &Self) -> bool {
        self.names == other.names
            && self.const_variables == other.const_variables
            && self.nets == other.nets
            && self.undetermined == other.undetermined
            && self.time_scale == other.time_scale
    }
}

impl MapScope {
    pub fn new() -> Self {
        Self::default()
    }

    /// Binds a name, and returns what it named before.
    pub fn insert(&mut self, name: &str, binding: Binding) -> Option<Binding> {
        let key = identifier_key(name);
        self.const_variables.remove(key);
        self.nets.remove(key);
        self.undetermined.remove(key);
        self.names.insert(key.to_owned(), binding)
    }

    /// Whether the scope declares `name` already, reported at `at` when it
    /// does: a name is declared once in a scope, and a second declaration
    /// of it is an error where it is written that leaves the first in place.
    pub(super) fn declared_twice(
        &self,
        name: &str,
        at: TextRange,
        diags: &mut Diagnostics,
    ) -> bool {
        if self.get(name).is_none() {
            return false;
        }
        diags.error(
            at,
            format!("`{}` is declared twice in this scope", identifier_key(name)),
        );
        true
    }

    /// Binds what a declaration declares under `name`, unless the scope
    /// declares the name already.
    pub(super) fn declare(
        &mut self,
        name: &str,
        binding: Binding,
        at: TextRange,
        diags: &mut Diagnostics,
    ) {
        self.declare_with(name, binding, at, diags, false);
    }

    /// [`Self::declare`] where `undetermined` says the name is a parameter
    /// port with neither a type nor a default value: the scope then reports
    /// each read of it, of its type as of its value, at the name.
    pub(super) fn declare_with(
        &mut self,
        name: &str,
        binding: Binding,
        at: TextRange,
        diags: &mut Diagnostics,
        undetermined: bool,
    ) {
        if self.declared_twice(name, at, diags) {
            return;
        }
        if undetermined {
            self.insert_undetermined(name, binding);
        } else {
            self.insert(name, binding);
        }
    }

    /// A parameter port with neither a type nor a default value.
    pub(super) fn insert_undetermined(&mut self, name: &str, binding: Binding) {
        self.insert(name, binding);
        self.undetermined.insert(identifier_key(name).to_owned());
    }

    /// Whether the name is such a parameter port.
    pub(super) fn is_undetermined(&self, name: &str) -> bool {
        self.undetermined.contains(identifier_key(name))
    }

    /// A runtime variable declared const has no elaboration-time value,
    /// but its type-only uses must still respect its read-only declaration.
    pub(super) fn insert_const_variable(&mut self, name: &str, ty: DataType) {
        self.insert(name, Binding::variable(ty));
        self.const_variables.insert(identifier_key(name).to_owned());
    }

    /// A net has no stored value at elaboration time either, but no
    /// procedural write or iterator argument may name it.
    pub(super) fn insert_net(&mut self, name: &str, ty: DataType) {
        self.insert(name, Binding::variable(ty));
        self.nets.insert(identifier_key(name).to_owned());
    }

    /// What a single name names.
    pub fn get(&self, name: &str) -> Option<&Binding> {
        self.names.get(identifier_key(name))
    }

    /// Every binding, by name.
    pub fn bindings(&self) -> impl Iterator<Item = (&String, &Binding)> {
        self.names.iter()
    }

    /// Sets the scale of time of the scope.
    pub fn set_time_scale(&mut self, scale: TimeScale) {
        self.time_scale = Some(scale);
    }

    /// The scale of time the scope declares, when it declares one.
    pub fn declared_time_scale(&self) -> Option<TimeScale> {
        self.time_scale
    }
}

impl Resolver for MapScope {
    fn is_const_variable(&self, name: &str) -> bool {
        self.const_variables.contains(identifier_key(name))
    }

    fn is_net(&self, name: &str) -> bool {
        self.nets.contains(identifier_key(name))
    }

    /// A parameter port with neither a type nor a default value has no type
    /// and no value until an instance overrides it (IEEE 1800-2017 §A.1.3.1,
    /// §6.20.1): the flat scope sees no instance, so a read of it is an
    /// error at the name, a read of its type as of its value.
    fn reference_error(&self, name: &str, _at: TextRange) -> Option<String> {
        self.undetermined
            .contains(identifier_key(name))
            .then(|| undetermined_parameter_read(name))
    }

    /// A flat scope resolves one name; a path of several names names
    /// something in another scope.
    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        let [name] = path else {
            return None;
        };
        self.get(name).cloned()
    }

    fn function_return_types(&self) -> Option<&FunctionReturnTypes> {
        Some(&self.function_returns)
    }

    fn time_scale(&self) -> TimeScale {
        self.time_scale
            .map_or(TimeScale::DEFAULT, TimeScale::coherent)
    }
}

#[cfg(test)]
mod tests {
    use iapyx_value::Sign;

    use super::{Binding, MapScope, Resolver};
    use crate::design::{Scale, TimeScale, TimeUnit};
    use crate::typing::data_type::DataType;
    use crate::typing::value::Value;

    #[test]
    fn a_table_of_names_resolves_single_names() {
        let mut scope = MapScope::new();
        assert!(scope.lookup(&["x"]).is_none());
        scope.insert(
            "W",
            Binding::constant(DataType::integer(), Value::int(8, 32, Sign::Signed)),
        );
        scope.insert("r", Binding::variable(DataType::real()));
        let found = scope.lookup(&["W"]).expect("W");
        assert_eq!(found.ty(), Some(&DataType::integer()));
        assert_eq!(found.value().map(|v| v.to_i128()), Some(Some(8)));
        assert!(found.function().is_none());
        let variable = scope.lookup(&["r"]).expect("r");
        assert_eq!(variable.ty(), Some(&DataType::real()));
        assert_eq!(variable.value(), None);
        assert!(scope.lookup(&["W", "x"]).is_none());
        assert_eq!(scope.bindings().count(), 2);
        assert_eq!(scope.time_scale(), TimeScale::DEFAULT);
        scope.set_time_scale(TimeScale {
            unit: Scale::parse("10ns").unwrap(),
            precision: Scale::parse("1ns").unwrap(),
        });
        assert_eq!(scope.time_scale().precision.unit, TimeUnit::Ns);
        assert_eq!(scope.time_scale().unit.magnitude, 10);
        assert_eq!(
            TimeScale::DEFAULT.unit,
            Scale {
                magnitude: 1,
                unit: TimeUnit::Ns
            }
        );
        assert!(Binding::Type(DataType::logic()).value().is_none());
        assert!(Binding::Type(DataType::logic()).function().is_none());
        assert!(Binding::Type(DataType::logic()).ty().is_none());
        let dynamic: &dyn Resolver = &scope;
        assert!(dynamic.lookup(&["W"]).is_some());
    }
}
