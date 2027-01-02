//! A constant expression read where a parameter, a range bound or a
//! generate condition is evaluated (IEEE 1364-2005 §5.4, §10.3.5, §12.2.2;
//! IEEE 1800 §6.20.2, §13.4): through the typing layer's evaluator, over
//! the scope the expression is written in.
//!
//! The function runs through the typing layer's evaluator. Its arguments
//! are read in the scope the call is written in, and the names of its body
//! in the scope the function was declared in, each for the instance at
//! hand: a parameter the body reads is resolved when it is read, so it
//! takes the value this instance gives it, and a cycle through the call is
//! reported as one.
//!
//! [`read`] is the one reader of a constant expression: it gives the
//! evaluator the expression whole, and the evaluator reads each construct
//! of it, a literal, a name, an operator, a conditional, a concatenation, a
//! cast, a call of a constant function, a system function, an `inside`
//! expression or a streaming concatenation, and reports each construct it
//! does not read where it stands. After grouping parentheses are removed,
//! [`read_name`] handles a bare name, including one that names no value; a
//! call of a constant function goes to the evaluator whole.
//!
//! A method or an index of a string (IEEE 1800-2017 §6.16) is read the
//! same way, through the typing layer's evaluator over the scope.

mod path_delay;

use path_delay::PathDelay;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::string::Undefined;
use iapyx_syntax::SyntaxKind::{
    self, ATTRIBUTE, CONCAT, EXPR, PAREN_EXPR, PATH_EXPR, PATH_NAME, REPLICATION, SELECT,
    STREAM_CONCAT,
};
use iapyx_syntax::{SyntaxElement, SyntaxNode, SyntaxToken, TextRange};
use iapyx_value::Sign;

use super::{Builder, Context, GenerateKind, Item, Scope, ScopeId, ScopeKind};
use crate::design::{Code, Diagnostic, Dim, Element, Loc, Section, TimeScale, Type};
use crate::elab::interface_port;
use crate::elab::plan::packages::Imported;
use crate::elab::plan::param::{
    declared_at, design_element, early_typedef, real_element, recursive_reference,
    typedef_order_error, Declared, ResolvedType,
};
use crate::elab::plan::{block_names, loc, qualified, Parameter, Plan, Value};
use crate::typing::const_fn::ArgumentType;
use crate::typing::data_type::{
    ArrayDimension, ArrayType, DataType, ElementType, Range, VectorType,
};
use crate::typing::scope::{identifier_key, Binding, ConstantName, DelayCorner, Resolver};
use crate::typing::TYPE_OPERATOR_RANGE;
use crate::typing::{
    Diagnostics, EvaluationContext, Evaluator, Index, LookupSite, Value as Typed, SELF,
};

const GENERATED_FUNCTION: &str =
    "a constant function may not be declared inside a generate block (IEEE 1800 §13.4.3)";

pub(in crate::elab) enum Declaration {
    Index(i128),
    Parameter {
        index: usize,
        /// Where a typedef declares its name, including in a finished plan.
        typedef: Option<Loc>,
    },
    /// The block parameter whose type or initializer contains the call site.
    DefiningParameter,
    /// A specparam of the module body (IEEE 1364-2005 §3.12). It gives a
    /// delay its value; where a constant expression reads it, it is reported.
    Specparam {
        index: usize,
        /// Where it is declared; `None` in a specify block, where no order binds.
        declared: Option<Loc>,
    },
    Function {
        function: ast::FunctionDecl,
        in_generate: bool,
    },
    Object {
        base: SyntaxNode,
        declarator: ast::DeclItem,
    },
    /// A visible variable whose type was already lowered in the caller.
    LoweredVariable(DataType),
    /// A variable or an argument of the subroutine whose body or default is
    /// typed: a call binds its value, so an expression that needs the value
    /// waits for one, as in the body of a constant function.
    Local(DataType),
    /// The enclosing function is callable even where its name denotes its result.
    FunctionResult(DataType),
    /// A parameter of a block at the call site, already read in the caller:
    /// it hides a parameter of an enclosing scope of the same name.
    LoweredConstant {
        ty: DataType,
        value: Value,
    },
    /// A named event has a type (including any unpacked dimensions),
    /// but no value a constant expression may read.
    Event {
        base: SyntaxNode,
        declarator: ast::DeclItem,
    },
    /// A genvar outside its loop iteration (IEEE 1800-2017 §27.4), which
    /// names no value either.
    Genvar(ast::DeclItem),
    /// A typedef known by name alone at the use site.
    Typedef,
    /// A name the site declares that is no value to read here: a block, a
    /// generate block, an instance, or a parameter of a block whose value the
    /// lowered design does not hold. The string is the error of reading it.
    NoValue(String),
    /// A name several wildcard imports supply, which a use makes an error
    /// (IEEE 1800-2017 §26.3). The string is that error.
    Ambiguous(String),
    /// A name of the scope outside the values and types: a block, an
    /// instance, a task. It holds where the name is declared; `None` for a
    /// name visible throughout the scope.
    Other(Option<TextRange>),
}

impl Declaration {
    /// Whether this is a block, an instance, a genvar, a subroutine or a
    /// typedef declared after `at`. The lookup finds each in either order,
    /// but it is no declaration made "previously" there, so one of an
    /// enclosing scope does not stop an implicit net (IEEE 1800 §6.10).
    pub(super) fn is_later_name(&self, file: usize, at: Loc) -> bool {
        let declared = match self {
            Self::Function { function, .. } => loc(file, function.syntax().text_range()),
            Self::Parameter {
                typedef: Some(declared),
                ..
            } => *declared,
            Self::Genvar(declarator) => loc(file, declarator.syntax().text_range()),
            Self::Other(Some(range)) => loc(file, *range),
            _ => return false,
        };
        at.unit == declared.unit && at.start < declared.start
    }

    pub(in crate::elab::plan) fn is_value_name(&self) -> bool {
        !matches!(
            self,
            Self::Other(_) | Self::NoValue(_) | Self::Ambiguous(_) | Self::Typedef
        )
    }
}

pub(in crate::elab::plan) fn definition(plan: &Plan, scope: &Scope) -> Option<usize> {
    match scope.kind {
        ScopeKind::Top => plan.definition(&scope.name),
        ScopeKind::Instance { definition } | ScopeKind::Package { definition } => Some(definition),
        _ => None,
    }
}

/// What the item of a package declares under `name` besides its parameters
/// and its typedefs.
pub(in crate::elab::plan) fn package_item(item: &Item, name: &str) -> Option<Declaration> {
    if let Item::Task(task) = item {
        return task
            .name()
            .filter(|task| identifier_key(task) == name)
            .map(|_| Declaration::Other(Some(task.syntax().text_range())));
    }
    item_declaration(item, name, false)
}

fn named_declarator(node: &SyntaxNode, name: &str) -> Option<ast::DeclItem> {
    node.child_nodes(SyntaxKind::DECL_ITEM)
        .filter_map(ast::DeclItem::cast)
        .find(|item| item.name().is_some_and(|text| identifier_key(text) == name))
}

fn item_declaration(item: &Item, name: &str, in_generate: bool) -> Option<Declaration> {
    let named = |declared: &str| identifier_key(declared) == name;
    let node = item.syntax();
    // A specparam the hierarchy pass did not read, one inside a generate
    // block, names nothing a constant expression may read.
    if let Item::Specparam(decl) = item {
        return decl
            .assignments()
            .find(|assign| assign.name().is_some_and(named))
            .map(|assign| Declaration::Other(Some(assign.syntax().text_range())));
    }
    if let Item::Function(function) = item {
        return function
            .name()
            .filter(|name| named(name))
            .map(|_| Declaration::Function {
                function: function.clone(),
                in_generate,
            });
    }
    if let Some(declarator) = named_declarator(node, name) {
        return Some(match item {
            Item::Net(_) | Item::Var(_) | Item::Port(_) => Declaration::Object {
                base: node.clone(),
                declarator,
            },
            Item::Event(_) => Declaration::Event {
                base: node.clone(),
                declarator,
            },
            Item::Genvar(_) => Declaration::Genvar(declarator),
            _ => Declaration::Other(Some(declarator.syntax().text_range())),
        });
    }
    if let Some(label) = super::super::nested_label(item) {
        return named(label.text()).then_some(Declaration::Other(Some(label.text_range())));
    }
    let declared = if node.child_text(SyntaxKind::NAME).is_some_and(named) {
        Some(node.text_range())
    } else {
        match item {
            Item::Process(process) => block_names(process)
                .iter()
                .find(|label| label.first_token_text().is_some_and(named))
                .map(SyntaxNode::text_range),
            Item::Instantiation(inst) => inst
                .instances()
                .find(|instance| instance.name().is_some_and(named))
                .map(|instance| instance.syntax().text_range()),
            _ => None,
        }
    };
    declared.map(|range| Declaration::Other(Some(range)))
}

fn header_declaration(ports: &ast::PortList, name: &str) -> Option<Declaration> {
    let mut previous: Option<SyntaxNode> = None;
    for node in ports.ports() {
        if let Some(port) = ast::PortDecl::cast(node.clone()) {
            let declarator = named_declarator(&node, name);
            if interface_port(&port) {
                if declarator.is_some() {
                    return Some(Declaration::Other(None));
                }
                continue;
            }
            let base = if port.inherits_type() {
                previous.unwrap_or(node)
            } else {
                node
            };
            if let Some(declarator) = declarator {
                return Some(Declaration::Object { base, declarator });
            }
            previous = Some(base);
        }
    }
    None
}

pub(in crate::elab::plan) fn generate_item_declaration(
    item: &GenerateKind,
    name: &str,
    in_generate: bool,
) -> Option<Declaration> {
    if let Some(node) = super::generate_construct(item) {
        let mut found = None;
        super::visit_generate_names(node, &mut |label, block| {
            if identifier_key(label) == name {
                found.get_or_insert(block.text_range());
            }
        });
        return found.map(|range| Declaration::Other(Some(range)));
    }
    match item {
        GenerateKind::Item(item) => item_declaration(item, name, in_generate),
        _ => None,
    }
}

pub(super) fn named_constant<'a>(
    name: &str,
    file: usize,
    reference: Option<Loc>,
    params: impl Iterator<Item = &'a Declared>,
    specparams: impl Iterator<Item = &'a Declared>,
) -> Option<Declaration> {
    if let Some((index, param)) = params.enumerate().find(|(_, param)| param.name == name) {
        // Typedefs hide outer names throughout the scope. A later
        // value parameter cannot prevent an earlier implicit declaration.
        let declared = loc(file, declared_at(param).text_range());
        if !param.typedef
            && reference.is_some_and(|at| at.unit == declared.unit && at.start < declared.start)
        {
            return None;
        }
        return Some(Declaration::Parameter {
            index,
            typedef: param.typedef.then_some(declared),
        });
    }
    let (index, param) = specparams
        .enumerate()
        .find(|(_, param)| param.name == name)?;
    Some(Declaration::Specparam {
        index,
        declared: (!param.in_specify).then(|| loc(file, param.decl.text_range())),
    })
}

/// A declaration and the scope that holds it.
pub(in crate::elab::plan) type Located = (ScopeId, Declaration);

/// Finds the nearest declaration before deciding how a name can be used.
/// An instance is a lexical boundary even when it is inside a generate block.
///
/// A declaration after the reference is skipped, as lowering skips it in
/// `visible_value`. The nearest event or specparam skipped comes second: it
/// declares nothing at the reference, and says what is wrong there when no
/// scope around it does. Any other name that is no object is found in either
/// order; [`Declaration::is_later_name`] tells the later ones apart.
pub(super) fn find_declaration<'a>(
    plan: &Plan,
    mut id: ScopeId,
    name: &str,
    reference: Option<Loc>,
    scope_and_constant: impl Fn(ScopeId) -> (&'a Scope, Option<Declaration>),
) -> (Option<Located>, Option<Located>) {
    let mut later = None;
    loop {
        let (scope, constant) = scope_and_constant(id);
        let mut visible = |declaration: Declaration| {
            let declared = match &declaration {
                Declaration::Object { declarator, .. } | Declaration::Event { declarator, .. } => {
                    Some(loc(scope.file, declarator.syntax().text_range()))
                }
                Declaration::Specparam { declared, .. } => *declared,
                _ => None,
            };
            let follows = reference.zip(declared).is_some_and(|(at, declared)| {
                at.unit == declared.unit && at.start < declared.start
            });
            if !follows {
                return Some(declaration);
            }
            if !matches!(declaration, Declaration::Object { .. }) {
                later.get_or_insert((id, declaration));
            }
            None
        };
        if let Some(declared) = scope.implicit_nets.get(name) {
            if reference.is_none_or(|at| at.unit != declared.unit || declared.start <= at.start) {
                let net = Declaration::LoweredVariable(DataType::logic());
                return (Some((id, net)), later);
            }
        }
        if let Some(index) = scope.loop_index(name) {
            return (Some((id, Declaration::Index(index))), later);
        }
        if let Some(constant) = constant {
            // The items of the scope hold this declaration as well.
            if let Some(constant) = visible(constant) {
                return (Some((id, constant)), later);
            }
        } else if let Some(definition) = definition(plan, scope) {
            let definition = &plan.definitions[definition];
            let mut items = super::super::body_items(&definition.items);
            let declared = items.find_map(|item| generate_item_declaration(&item, name, false));
            // A non-ANSI port can have a separate net or variable declaration
            // that supplies its data type, as in `output q; integer q;`.
            let data = match &declared {
                Some(Declaration::Object { base, .. }) if base.kind() == SyntaxKind::PORT_DECL => {
                    items.find_map(|item| match item {
                        GenerateKind::Item(item @ (Item::Net(_) | Item::Var(_))) => {
                            item_declaration(&item, name, false)
                        }
                        _ => None,
                    })
                }
                _ => None,
            };
            let header = definition
                .ports
                .as_ref()
                .and_then(|ports| header_declaration(ports, name));
            // A non-ANSI port is visible from the header, even when a later
            // body declaration supplies its type.
            let port = definition.port_names.iter().any(|port| port == name);
            let declared = data
                .or(declared)
                .and_then(|declared| {
                    if port {
                        Some(declared)
                    } else {
                        visible(declared)
                    }
                })
                .or(header)
                .or_else(|| port.then_some(Declaration::Other(None)));
            if let Some(declared) = declared {
                return (Some((id, declared)), later);
            }
        } else if let Some(declared) = scope
            .items
            .iter()
            .find_map(|item| generate_item_declaration(item, name, true).and_then(&mut visible))
        {
            return (Some((id, declared)), later);
        }
        let parent = scope.lexical_parent();
        // Imports come after the declarations of the scope and before those
        // around it (IEEE 1800-2017 §26.3).
        match plan.imported(id, name, reference, parent.is_none(), &scope_and_constant) {
            Some(Imported::Found(located)) => return (Some(located), later),
            Some(Imported::Ambiguous(packages)) => {
                let error = format!(
                    "`{name}` is ambiguous: wildcard imports of the packages {} supply it \
                     (IEEE 1800 §26.3)",
                    packages
                        .iter()
                        .map(|package| format!("`{package}`"))
                        .collect::<Vec<_>>()
                        .join(" and ")
                );
                return (Some((id, Declaration::Ambiguous(error))), later);
            }
            None => {}
        }
        let Some(parent) = parent else {
            return (None, later);
        };
        id = parent;
    }
}

impl Plan {
    pub(in crate::elab::plan) fn declaration_at(
        &self,
        id: ScopeId,
        name: &str,
        reference: Option<Loc>,
    ) -> Option<(ScopeId, Declaration)> {
        let (visible, later) = find_declaration(self, id, name, reference, |id| {
            let (scope, constant) = self.named(id, name, reference);
            // An unnamed generate block has no label in the syntax. After
            // hierarchy construction its assigned name also hides outer names.
            let implicit_block = || {
                (name.starts_with("genblk")
                    && scope.children.iter().any(|&child| {
                        let child = &self.scopes[child];
                        child.is_unnamed_generate() && child.identifier() == name
                    }))
                .then_some(Declaration::Other(None))
            };
            (scope, constant.or_else(implicit_block))
        });
        visible.or(later)
    }

    /// A scope, and the parameter, the typedef or the specparam it declares
    /// under `name`.
    pub(in crate::elab::plan) fn named(
        &self,
        id: ScopeId,
        name: &str,
        reference: Option<Loc>,
    ) -> (&Scope, Option<Declaration>) {
        let scope = &self.scopes[id];
        let constant = named_constant(
            name,
            scope.file,
            reference,
            scope.params.iter().map(|p| &p.declared),
            scope.specparams.iter().map(|p| &p.declared),
        );
        (scope, constant)
    }
}

/// Parameter values are resolved lazily during hierarchy construction and
/// are already available when lowering declaration bounds.
#[derive(Clone, Copy)]
struct Scopes<'a, 'b> {
    plan: &'a Plan,
    path_delay: Option<&'a PathDelay<'a>>,
    building: Option<&'a RefCell<&'b mut Builder>>,
    /// Procedural declarations visible at the call site. Declaration
    /// scopes resolve names through the hierarchy alone.
    site_declaration: &'a dyn Fn(&str, Option<Loc>) -> Option<Declaration>,
    /// A name within an expression supplies its own position during lookup.
    reference: Option<Loc>,
    /// Whether the expression at the use site may read a specparam's value.
    allow_specparam_values: bool,
    /// The name a read of this scope stands at, where a parameter seen
    /// while it is being resolved is reported as a cycle.
    read_at: Option<&'a SyntaxNode>,
}

impl Scopes<'_, '_> {
    fn with_scope<T>(&self, id: ScopeId, read: impl FnOnce(&Scope) -> T) -> T {
        if let Some(builder) = self.building {
            read(&builder.borrow().scopes[id].scope)
        } else {
            read(&self.plan.scopes[id])
        }
    }

    /// A function a constant expression calls belongs to the enclosing
    /// module instance. One a generate block declares is called where a
    /// value is read at run time, and reads the names of its block (IEEE
    /// 1800-2017 §27.2), so each scope around the site is viewed as a
    /// declaring scope. Arguments and type-query operands can also read
    /// names local to a generate block at the site.
    fn with_evaluator<T>(
        self,
        id: ScopeId,
        evaluation: &Evaluation,
        diagnostics: &mut Diagnostics,
        evaluate: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T {
        // A call can reach an enclosing module's function (§23.4).
        // The time scale is that of the innermost module.
        let mut blocks = Vec::new();
        let mut module = id;
        let mut time_scale = None;
        loop {
            let (parent, def) = self.with_scope(module, |scope| {
                (scope.lexical_parent(), definition(self.plan, scope))
            });
            if let Some(def) = def {
                time_scale.get_or_insert(
                    self.plan.definitions[def]
                        .time_scale
                        .unwrap_or(TimeScale::DEFAULT),
                );
            }
            let Some(parent) = parent else { break };
            blocks.push(module);
            module = parent;
        }
        let time_scale = time_scale.unwrap_or(TimeScale::DEFAULT);
        let declared = ScopeView {
            scopes: Self {
                allow_specparam_values: false,
                site_declaration: &|_, _| None,
                reference: None,
                read_at: None,
                ..self
            },
            id: module,
            file: self.with_scope(module, |scope| scope.file),
            time_scale,
            evaluation,
            declared_in: None,
            packages: None,
        };
        let packages = self.plan.packages_with_functions().collect::<Vec<_>>();
        declared.beside(&packages, |declared| {
            declared.within(&blocks, |declared| {
                let site = ScopeView {
                    scopes: self,
                    id,
                    declared_in: Some(declared),
                    ..*declared
                };
                site.with_evaluator(diagnostics, evaluate)
            })
        })
    }

    /// The declaration a name qualified by a package refers to (IEEE
    /// 1800-2017 §26.3), read at `at`.
    fn package_declaration(&self, package: &str, name: &str, at: Option<Loc>) -> Option<Located> {
        let key = identifier_key(name);
        let scope = self.plan.package_scope(package, at)?;
        if let Some(builder) = self.building {
            let builder = builder.borrow();
            self.plan
                .package_declaration(scope, key, &|id| builder.named(id, key, None))
        } else {
            self.plan
                .package_declaration(scope, key, &|id| self.plan.named(id, key, None))
        }
    }

    /// Resolve a name in a written data type once. Check the declaration
    /// before requesting its value, so an early reference cannot recursively
    /// evaluate a typedef or supply its type to the surrounding expression.
    fn resolve(
        self,
        id: ScopeId,
        name: &str,
        at: &SyntaxNode,
    ) -> Result<Option<Value>, Diagnostic> {
        let name = identifier_key(name);
        let used = loc(self.with_scope(id, |scope| scope.file), at.text_range());
        let found = match qualified(at) {
            Some((package, name)) => {
                let found = self.package_declaration(package, name, Some(used));
                if found.is_none() {
                    if let Some(error) = self.plan.package_error(package, name, used) {
                        return Err(Diagnostic::error(Code::Undeclared, used, error));
                    }
                }
                found
            }
            None => self.declaration(id, name),
        };
        let Some((owner, declared)) = found else {
            return Ok(None);
        };
        Ok(match declared {
            Declaration::Ambiguous(error) => {
                return Err(Diagnostic::error(Code::Undeclared, used, error))
            }
            Declaration::Parameter { index, typedef } => {
                if let Some(declared) = typedef {
                    if let Some(error) = typedef_order_error(name, declared, used) {
                        return Err(early_typedef(used, error));
                    }
                }
                Scopes {
                    read_at: Some(at),
                    ..self
                }
                .parameter_value(owner, index)
            }
            Declaration::LoweredConstant { value, .. } => Some(value),
            Declaration::Index(value) => Some(Value::integer(value)),
            Declaration::Specparam { index, .. } if self.allow_specparam_values => self
                .specparam(owner, index)
                .and_then(|binding| match binding {
                    Binding::Value {
                        ty,
                        value: Some(value),
                    } => value_of(&ty, value).ok(),
                    _ => None,
                }),
            _ => None,
        })
    }

    fn declaration(&self, id: ScopeId, name: &str) -> Option<(ScopeId, Declaration)> {
        if let Some(declaration) = (self.site_declaration)(name, self.reference) {
            return Some((id, declaration));
        }
        if let Some(builder) = self.building {
            let (visible, later) =
                builder
                    .borrow()
                    .declaration(self.plan, id, name, self.reference);
            visible.or(later)
        } else {
            self.plan.declaration_at(id, name, self.reference)
        }
    }

    fn parameter(&self, id: ScopeId, index: usize) -> Option<Binding> {
        if let Some(builder) = self.building {
            let mut builder = builder.borrow_mut();
            builder.resolve(self.plan, id, index, self.read_at);
            let param = &builder.scopes[id].params[index];
            binding(param.resolved.as_ref()?, &param.ty)
        } else if let Some(delay) = self.path_delay {
            delay.parameter(*self, id, index)
        } else {
            self.plan.scopes[id].params[index].binding()
        }
    }

    /// The value a parameter holds, the one [`Self::parameter`] binds: a
    /// data type for a type parameter, as elaboration holds it.
    fn parameter_value(&self, id: ScopeId, index: usize) -> Option<Value> {
        if let Some(builder) = self.building {
            builder
                .borrow_mut()
                .resolve(self.plan, id, index, self.read_at);
            builder.borrow().scopes[id].params[index].resolved.clone()
        } else {
            Some(self.plan.scopes[id].params[index].value.clone())
        }
    }

    /// A specparam's type is visible to queries. Its initializer's value is
    /// needed for an inferred type or for another specparam's expression.
    fn specparam(&self, id: ScopeId, index: usize) -> Option<Binding> {
        let binding_of = |value: &Value, ty: &ResolvedType| {
            if self.allow_specparam_values {
                binding(value, ty)
            } else {
                parameter_type(value, ty).map(Binding::variable)
            }
        };
        if let Some(builder) = self.building {
            let mut builder = builder.borrow_mut();
            let ty = builder.resolve_specparam_type(self.plan, id, index);
            if !self.allow_specparam_values && !matches!(ty, ResolvedType::Inferred(_)) {
                return binding_of(&Value::Error, &ty);
            }
            builder.resolve_specparam(self.plan, id, index, self.read_at);
            let specparam = &builder.scopes[id].specparams[index];
            binding_of(specparam.resolved.as_ref()?, specparam.ty.as_ref()?)
        } else {
            let specparam = &self.plan.scopes[id].specparams[index];
            if let Some(delay) = self.path_delay {
                if self.allow_specparam_values || matches!(specparam.ty, ResolvedType::Inferred(_))
                {
                    let found = delay.specparam(*self, id, index)?;
                    return if self.allow_specparam_values {
                        Some(found)
                    } else {
                        found.ty().cloned().map(Binding::variable)
                    };
                }
            }
            binding_of(&specparam.value, &specparam.ty)
        }
    }
}

#[derive(Default)]
struct Evaluation<'a> {
    lowered: Lowered<'a>,
    lookup_site: RefCell<Option<LookupSite>>,
    /// A function may be checked by both constant evaluation and lowering.
    /// Give a premature type reference the same diagnostic in both passes.
    early_typedefs: RefCell<HashSet<TextRange>>,
    /// Whether a constant or a type was unavailable and its declaration
    /// already accounts for the failed read.
    unnamed_value: Cell<bool>,
    ran: RefCell<HashSet<Loc>>,
    /// Resolve the name at each use before sharing its declaration's type.
    /// A pending entry breaks cycles. A completed one includes the bounds
    /// in this instance and the specparam visibility of the read.
    object_types: RefCell<HashMap<(ScopeId, TextRange, bool), DataType>>,
    #[cfg(test)]
    object_reads: Cell<usize>,
    /// A function may read the same literal on every iteration of a loop.
    undefined_escapes: RefCell<BTreeMap<Loc, Undefined>>,
}

impl Evaluation<'_> {
    fn take_literal_diagnostics(&self) -> impl Iterator<Item = Diagnostic> {
        self.undefined_escapes
            .take()
            .into_iter()
            .map(|(at, escape)| Diagnostic::error(Code::Literal, at, escape.message()))
    }
}

/// Reads a scope of the hierarchy through the typing layer's resolver.
struct ScopeView<'a, 'b> {
    scopes: Scopes<'a, 'b>,
    id: ScopeId,
    file: usize,
    time_scale: TimeScale,
    evaluation: &'a Evaluation<'a>,
    /// The scopes a function visible here may be declared in, innermost
    /// first: this scope without what the site adds to it, then each scope
    /// around it, out to the module, which has `None`.
    declared_in: Option<&'a ScopeView<'a, 'b>>,
    /// The last package that declares a function, which holds the one before
    /// it: a function called from here may be one of theirs (§26.3).
    packages: Option<&'a ScopeView<'a, 'b>>,
}

impl<'b> ScopeView<'_, 'b> {
    /// Reads under this scope with the scopes of `packages` beside it. Each
    /// sees those before it, which are the ones it can name.
    fn beside<T>(&self, packages: &[ScopeId], read: impl FnOnce(&ScopeView<'_, 'b>) -> T) -> T {
        let Some((&id, packages)) = packages.split_first() else {
            return read(self);
        };
        let plan = self.scopes.plan;
        let (file, time_scale) = self
            .scopes
            .with_scope(id, |scope| (scope.file, definition(plan, scope)));
        let package = ScopeView {
            id,
            file,
            time_scale: time_scale
                .and_then(|package| plan.definitions[package].time_scale)
                .unwrap_or(TimeScale::DEFAULT),
            declared_in: None,
            ..*self
        };
        ScopeView {
            packages: Some(&package),
            ..*self
        }
        .beside(packages, read)
    }

    /// Reads under this declaring scope and those of `blocks`, the generate
    /// blocks inside it, innermost first: `read` is given the innermost.
    fn within<T>(&self, blocks: &[ScopeId], read: impl FnOnce(&ScopeView<'_, 'b>) -> T) -> T {
        let Some((&id, blocks)) = blocks.split_last() else {
            return read(self);
        };
        ScopeView {
            id,
            declared_in: Some(self),
            ..*self
        }
        .within(blocks, read)
    }
}

impl ScopeView<'_, '_> {
    fn with_evaluator<T>(
        &self,
        diagnostics: &mut Diagnostics,
        evaluate: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T {
        let report = |range, escape: Undefined| {
            let mut at = loc(self.file, range);
            at.start += escape.offset;
            self.evaluation
                .undefined_escapes
                .borrow_mut()
                .insert(at, escape);
        };
        let mut evaluator = Evaluator::new(self, diagnostics);
        evaluator.fixed_slices = self.evaluation.lowered.fixed_slices;
        evaluator.hierarchical = self.evaluation.lowered.hierarchical;
        evaluator.lowered_formals = self.evaluation.lowered.formals;
        evaluator.untaken = self.evaluation.lowered.untaken;
        evaluator.on_undefined_escape = Some(&report);
        evaluator.lookup_site = Some(&self.evaluation.lookup_site);
        evaluate(&mut evaluator)
    }

    /// In call position the enclosing function is visible through its
    /// return variable. Other procedural declarations still shadow it.
    fn callable_declaration(&self, name: &str) -> Option<Declaration> {
        let name = identifier_key(name);
        match self.scopes.declaration(self.id, name)? {
            (_, Declaration::FunctionResult(_)) => self
                .scopes
                .plan
                .declaration_at(self.id, name, self.scopes.reference)
                .map(|(_, declaration)| declaration),
            (_, declared) => Some(declared),
        }
    }

    fn object_type(&self, id: ScopeId, base: &SyntaxNode, declarator: &ast::DeclItem) -> DataType {
        let key = (
            id,
            declarator.syntax().text_range(),
            self.scopes.allow_specparam_values,
        );
        let types = &self.evaluation.object_types;
        if let Some(ty) = types.borrow().get(&key) {
            return ty.clone();
        }
        // A recursive lookup sees the error type until the read finishes.
        types.borrow_mut().insert(key, DataType::Error);
        #[cfg(test)]
        self.evaluation
            .object_reads
            .set(self.evaluation.object_reads.get() + 1);
        // Both packed and unpacked bounds are lexical to the declaration.
        let owner = ScopeView {
            scopes: Scopes {
                site_declaration: &|_, _| None,
                reference: None,
                read_at: None,
                ..self.scopes
            },
            id,
            ..*self
        };
        let ty = owner.with_evaluator(&mut Diagnostics::new(), |evaluator| {
            let ty = evaluator.type_in(base).unwrap_or_else(DataType::logic);
            evaluator.with_dimensions(&ty, declarator)
        });
        types.borrow_mut().insert(key, ty.clone());
        ty
    }
}

/// Each declaration depends on the preceding one twice. Count the actual
/// type reads in a single resolution independently of machine speed.
#[test]
fn repeated_type_operands_read_each_declaration_once() {
    use crate::elab::{plan, SourceFile};
    use iapyx_syntax::parse_systemverilog;

    let mut source = String::from("module top; logic [3:0] x0;");
    for i in 0..10 {
        source.push_str(&format!("var type(x{i} + x{i}) x{};", i + 1));
    }
    source.push_str("endmodule");
    let file = SourceFile::new("top.sv", parse_systemverilog(&source));
    let plan = plan::build(vec![file], None);
    let site = Site {
        reference: None,
        in_specparam: false,
        declaration: &|_, _| None,
    };
    let evaluation = Evaluation::default();
    let binding = Scopes::resolved(&plan, &site).with_evaluator(
        plan.roots[0],
        &evaluation,
        &mut Diagnostics::new(),
        |evaluator| evaluator.scope.lookup(&["x10"]).unwrap(),
    );
    assert_eq!(binding.ty().unwrap().bit_width(), Some(4));
    assert_eq!(evaluation.object_reads.get(), 11);
}

/// A probe can visit a block that statement lowering skipped. Resolve the
/// variable's type at its declaration in that block.
pub(in crate::elab::plan) fn probe_variable_type(
    plan: &Plan,
    scope: ScopeId,
    decl: &SyntaxNode,
    item: &ast::DeclItem,
    site_declaration: &dyn Fn(&str, usize) -> Option<Declaration>,
) -> DataType {
    let at = std::cell::Cell::new(decl.text_range().start.as_usize());
    let scopes = Scopes {
        plan,
        path_delay: None,
        building: None,
        site_declaration: &|name, _| site_declaration(name, at.get()),
        reference: Some(loc(plan.scopes[scope].file, decl.text_range())),
        allow_specparam_values: false,
        read_at: None,
    };
    scopes.with_evaluator(
        scope,
        &Evaluation::default(),
        &mut Diagnostics::new(),
        |evaluator| {
            let ty = evaluator.type_in(decl).unwrap_or_else(DataType::logic);
            at.set(item.syntax().text_range().start.as_usize());
            evaluator.with_dimensions(&ty, item)
        },
    )
}

impl ScopeView<'_, '_> {
    /// The declaration a name read at `reference` denotes.
    fn declaration_read_at(
        &self,
        name: &str,
        reference: Option<Loc>,
    ) -> Option<(ScopeId, Declaration)> {
        let scopes = Scopes {
            reference,
            ..self.scopes
        };
        scopes.declaration(self.id, name).or_else(|| {
            // Declaration bounds and parameter queries can refer forward
            // to an explicit type. Never look ahead for an implicit net, nor
            // for an import, which supplies its names from where it stands on
            // (IEEE 1800-2017 §26.3).
            if self.scopes.reference.is_some() || reference.is_none() {
                return None;
            }
            self.scopes
                .declaration(self.id, name)
                .filter(|(owner, declaration)| {
                    (*owner == self.id || !self.scopes.plan.is_package_scope(*owner))
                        && matches!(
                            declaration,
                            Declaration::Object { .. } | Declaration::Parameter { .. }
                        )
                })
        })
    }

    fn name_class(&self, declared: Option<(ScopeId, Declaration)>) -> ConstantName {
        match declared {
            Some((
                _,
                Declaration::Parameter { .. }
                | Declaration::DefiningParameter
                | Declaration::Index(_)
                | Declaration::LoweredConstant { .. },
            )) => ConstantName::ConstantOrType,
            Some((_, Declaration::Specparam { .. })) if self.scopes.allow_specparam_values => {
                ConstantName::ConstantOrType
            }
            Some((_, Declaration::Specparam { .. })) => ConstantName::Specparam,
            Some((
                _,
                Declaration::Object { .. }
                | Declaration::LoweredVariable(_)
                | Declaration::Local(_)
                | Declaration::FunctionResult(_),
            )) => ConstantName::Variable,
            _ => ConstantName::Other,
        }
    }
}

impl Resolver for ScopeView<'_, '_> {
    /// An argument or a variable of the subroutine whose body or default is
    /// typed has its value from a call, as in the body of a constant
    /// function: a dimension that needs it waits for the call.
    fn is_unvalued_local(&self, name: &str) -> bool {
        matches!(
            self.scopes
                .declaration(self.id, identifier_key(name))
                .map(|(_, declaration)| declaration),
            Some(Declaration::Local(_) | Declaration::FunctionResult(_))
        )
    }

    fn scope_name(&self) -> Option<String> {
        Some(match self.scopes.building {
            Some(builder) => builder.borrow().path(self.id),
            None => self.scopes.plan.path(self.id),
        })
    }

    fn delay_corner(&self) -> DelayCorner {
        self.scopes
            .path_delay
            .map_or(DelayCorner::Typ, |delay| delay.corner)
    }

    fn reference_error(&self, name: &str, at: TextRange) -> Option<String> {
        let name = identifier_key(name);
        // Read the declaration at the name's own position: an operand can
        // itself declare a net, as the lookup of the name does.
        let scopes = Scopes {
            reference: Some(loc(self.file, at)),
            ..self.scopes
        };
        match scopes.declaration(self.id, name)?.1 {
            Declaration::DefiningParameter => Some(recursive_reference(name)),
            Declaration::Parameter {
                typedef: Some(declared),
                ..
            } => {
                let message = typedef_order_error(name, declared, loc(self.file, at))?;
                self.evaluation.early_typedefs.borrow_mut().insert(at);
                // A query of an object's type can encounter this before
                // lowering reports it at the object's declaration.
                self.evaluation.unnamed_value.set(true);
                Some(message)
            }
            Declaration::Specparam { declared, .. } => {
                crate::elab::plan::specparam_order_error(name, declared, loc(self.file, at))
            }
            Declaration::NoValue(error) | Declaration::Ambiguous(error) => Some(error),
            _ => None,
        }
    }

    /// A genvar of the scope is no value to read (IEEE 1800-2017 §27.4).
    /// The constant-function readers refuse it as what it is, where a
    /// parameter initializer is reported by [`read_name`].
    fn non_value_error(&self, name: &str) -> Option<String> {
        let name = identifier_key(name);
        let declared = self
            .scopes
            .declaration(self.id, name)
            .map(|(_, declared)| declared);
        matches!(declared, Some(Declaration::Genvar(_)))
            .then(|| crate::elab::genvar_value_error(name))
    }

    fn constant_name(&self, name: &str) -> ConstantName {
        self.name_class(self.scopes.declaration(self.id, identifier_key(name)))
    }

    fn constant_name_at(&self, name: &str, at: TextRange) -> ConstantName {
        self.name_class(self.declaration_read_at(identifier_key(name), Some(loc(self.file, at))))
    }

    /// Whether the site or a scope around it declares `name`, whatever the
    /// declaration names: a genvar, an event, a block or an instance as well
    /// as a value, a type or a function.
    fn declares(&self, name: &str) -> bool {
        self.scopes
            .declaration(self.id, identifier_key(name))
            .is_some()
    }

    /// The first name of a path tells a hierarchical name from a member
    /// select (IEEE 1800-2017 §23.7), as the evaluator reads it in an
    /// operand: a name that is no value of the scope, an instance or a
    /// block, or one the scope does not know, is read through the hierarchy.
    fn is_hierarchical_receiver(&self, name: &str) -> bool {
        self.scopes
            .declaration(self.id, identifier_key(name))
            .is_none_or(|(_, declared)| !declared.is_value_name())
    }

    fn lookup_type(&self, path: &[&str]) -> Option<Binding> {
        Self {
            scopes: Scopes {
                allow_specparam_values: false,
                ..self.scopes
            },
            ..*self
        }
        .lookup(path)
    }

    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        let (package, name) = match *path {
            [name] => (None, name),
            [package, name] => (Some(package), name),
            _ => return None,
        };
        let name = identifier_key(name);
        let (site, type_reference, dotted) = self
            .evaluation
            .lookup_site
            .borrow()
            .as_ref()
            .map(|site| {
                (
                    site.path.child_node(PATH_NAME),
                    site.type_reference,
                    // The site can be a path around this one, as `v` is where
                    // the type of `v` names `pkg::T`.
                    package.is_some()
                        && site.path.child_text(PATH_NAME) == package
                        && qualified(&site.path).is_none(),
                )
            })
            .unwrap_or_default();
        // An operand can itself declare a net. Resolve it at its own
        // position even when typing a larger expression such as {~x, x}.
        let scopes = Scopes {
            reference: site
                .as_ref()
                .map(|node| loc(self.file, node.text_range()))
                .or(self.scopes.reference),
            read_at: site.as_ref().or(self.scopes.read_at),
            ..self.scopes
        };
        let (id, declared) = match package {
            // `a.b` is a name of the hierarchy, and no name of a package.
            Some(_) if dotted => return None,
            Some(package) => self
                .scopes
                .package_declaration(package, name, scopes.reference)?,
            None => self.declaration_read_at(name, scopes.reference)?,
        };
        let binding = match declared {
            Declaration::Index(value) => index_binding(value),
            Declaration::Parameter { index, .. } => scopes.parameter(id, index),
            Declaration::Specparam { index, .. } => scopes.specparam(id, index),
            Declaration::Function { function, .. } => Some(Binding::Function(function)),
            Declaration::Typedef => Some(Binding::Type(DataType::Named(vec![name.to_owned()]))),
            Declaration::LoweredVariable(ty) | Declaration::Local(ty) => {
                Some(Binding::variable(ty))
            }
            Declaration::FunctionResult(ty) => Some(Binding::variable(ty)),
            Declaration::LoweredConstant { ty, value } => match value {
                Value::Type(ty) => Some(Binding::Type(data_type(&ty))),
                value => typed_value(&value).map(|value| Binding::constant(ty, value)),
            },
            // A named event supplies a type to `type(...)` (§6.23), but
            // remains unavailable as a constant, even in a skipped operand.
            Declaration::Event { .. } if !type_reference => return None,
            Declaration::Object { base, declarator } | Declaration::Event { base, declarator } => {
                let ty = self.object_type(id, &base, &declarator);
                Some(Binding::variable(ty))
            }
            Declaration::DefiningParameter
            | Declaration::NoValue(_)
            | Declaration::Ambiguous(_) => Some(Binding::variable(DataType::Error)),
            // A declaration outside the value/type namespace has no binding.
            // No diagnostic has been reported for this use yet, so leave the
            // lookup site undiagnosed even when only its type is needed.
            Declaration::Genvar(_) | Declaration::Other(_) => return None,
        };
        if binding.is_none() {
            self.evaluation.unnamed_value.set(true);
            if let Some(site) = self.evaluation.lookup_site.borrow_mut().as_mut() {
                site.diagnosed = true;
            }
        }
        binding
    }

    fn function(&self, path: &[&str]) -> Option<ast::FunctionDecl> {
        let declared = match *path {
            [name] => self.callable_declaration(name)?,
            // The caller has refused a name that is separated by a dot.
            [package, name] => {
                let found =
                    self.scopes
                        .package_declaration(package, name, self.scopes.reference)?;
                found.1
            }
            _ => return None,
        };
        match declared {
            Declaration::Function { function, .. } => Some(function),
            _ => None,
        }
    }

    fn is_package(&self, name: &str) -> bool {
        self.scopes.plan.declares_package(name)
    }

    fn qualified_name_error(&self, path: &SyntaxNode) -> Option<String> {
        let (package, name) = qualified(path)?;
        let at = loc(self.file, path.text_range());
        match self.scopes.package_declaration(package, name, Some(at)) {
            Some((_, Declaration::Ambiguous(error))) => Some(error),
            Some((_, Declaration::Other(_))) => Some(format!(
                "`{package}::{name}` does not name a parameter, a type or a function"
            )),
            Some(_) => None,
            None => self.scopes.plan.package_error(package, name, at),
        }
    }

    /// The module, the outermost of the scopes around this one.
    fn declaring_scope(&self) -> Option<&dyn Resolver> {
        let mut module = self.declared_in?;
        while let Some(outer) = module.declared_in {
            module = outer;
        }
        Some(module)
    }

    /// The scope whose items declare `function`: the module, or a generate
    /// block at or around the site.
    fn declaring_scope_of(&self, function: &ast::FunctionDecl) -> Option<&dyn Resolver> {
        // Use the declaration itself. A body reached through another function
        // can be checked from a query site that shadows its name (§23.9).
        let is_function = |item: &GenerateKind| match item {
            GenerateKind::Item(Item::Function(declared)) => declared == function,
            // Elaboration reads the ports of a task as those of a function.
            GenerateKind::Item(Item::Task(declared)) => declared.syntax() == function.syntax(),
            _ => false,
        };
        // The call site and its first declaration view share a hierarchy ID.
        // Only the latter leaves out procedural names local to the call.
        let mut scope = self
            .declared_in
            .filter(|outer| outer.id == self.id)
            .unwrap_or(self);
        while let Some(outer) = scope.declared_in {
            if scope
                .scopes
                .with_scope(scope.id, |block| block.items.iter().any(is_function))
            {
                return Some(scope);
            }
            scope = outer;
        }
        // Outside the blocks the function is the module's or a package's.
        if let Some((package, _)) = self.scopes.plan.package_of_function(function) {
            let mut packages = self.packages;
            while let Some(view) = packages {
                if view.id == package {
                    return Some(view);
                }
                packages = view.packages;
            }
        }
        Some(scope)
    }

    fn enter_constant_function(&self, function: &ast::FunctionDecl) -> Result<(), &'static str> {
        if function.name().is_some_and(|name| {
            matches!(
                self.callable_declaration(name),
                Some(Declaration::Function {
                    in_generate: true,
                    function: declared,
                }) if declared == *function
            )
        }) {
            return Err(GENERATED_FUNCTION);
        }
        self.enter_queried_function(function);
        Ok(())
    }

    /// A type query calls nothing, so it may name a function a generate
    /// block declares: §13.4.3 rules the functions a constant expression
    /// calls. Elaboration reads the declaration either way.
    fn enter_queried_function(&self, function: &ast::FunctionDecl) {
        let file = self
            .scopes
            .plan
            .package_of_function(function)
            .map_or(self.file, |(_, package)| package.file);
        self.evaluation
            .ran
            .borrow_mut()
            .insert(loc(file, function.syntax().text_range()));
    }

    fn time_scale(&self) -> TimeScale {
        self.time_scale
    }
}

/// The element of an integral type of the design.
fn element_of(element: Element) -> ElementType {
    match element {
        Element::Logic => ElementType::Logic,
        Element::Bit => ElementType::Bit,
        Element::Integer => ElementType::Integer,
        Element::Time => ElementType::Time,
        Element::Byte => ElementType::Byte,
        Element::ShortInt => ElementType::Shortint,
        Element::Int => ElementType::Int,
        Element::LongInt => ElementType::Longint,
        Element::Real
        | Element::ShortReal
        | Element::RealTime
        | Element::String
        | Element::Event
        | Element::Error => {
            unreachable!("an integral element")
        }
    }
}

fn range_of(left: i64, right: i64) -> Range {
    Range::new(i128::from(left), i128::from(right))
}

/// A lowered declaration type as the typing evaluator reads it.
pub(in crate::elab) fn data_type(ty: &Type) -> DataType {
    let base = match ty.element {
        Element::Real => DataType::real(),
        Element::ShortReal => DataType::shortreal(),
        Element::RealTime => DataType::realtime(),
        Element::String => DataType::String,
        Element::Event => DataType::Event,
        Element::Error => DataType::Error,
        element => DataType::Vector(VectorType {
            element: element_of(element),
            sign: if ty.signed {
                Sign::Signed
            } else {
                Sign::Unsigned
            },
            dims: ty
                .packed
                .iter()
                .map(|dim| range_of(dim.left, dim.right))
                .collect(),
        }),
    };
    if ty.unpacked.is_empty() {
        base
    } else {
        DataType::Array(ArrayType {
            element: Box::new(base),
            dims: ty
                .unpacked
                .iter()
                .map(|dim| ArrayDimension::Fixed(range_of(dim.left, dim.right)))
                .collect(),
        })
    }
}

/// The data type `node` writes, read whole by the typing layer: the bounds
/// of its packed dimensions are constant expressions (IEEE 1800-2017 §7.4.1).
/// A `PATH_EXPR` is a type named where an expression may stand, the value an
/// instance gives a type parameter, and its selects are the dimensions of a
/// packed array of the type.
pub(in crate::elab) fn written_type(
    evaluator: &mut Evaluator<'_>,
    node: &SyntaxNode,
) -> Result<DataType, Option<SyntaxNode>> {
    fn dimensions(node: &SyntaxNode, found: &mut Vec<SyntaxNode>) {
        found.extend(node.child_nodes(SyntaxKind::DIMENSION));
        if let Some(inner) = node.child_node(SyntaxKind::DATA_TYPE) {
            dimensions(&inner, found);
        }
    }
    let path = ast::PathExpr::cast(node.clone());
    let mut written = Vec::new();
    match &path {
        Some(_) => written.extend(node.child_nodes(SyntaxKind::SELECT)),
        None => dimensions(node, &mut written),
    }
    let ty = evaluator.with_elaboration_constant(|evaluator| match &path {
        Some(path) => evaluator.type_named_with_range(path),
        None => evaluator.type_in(node),
    });
    match ty {
        Some(ty) if ty != DataType::Error => constant_bounds(evaluator, &written)
            .then_some(ty)
            .ok_or(None),
        _ => Err(unread_bound(evaluator, &written)),
    }
}

/// One dimension after a declared name, as [`written_type`] reads a type.
pub(in crate::elab) fn written_dimension(
    evaluator: &mut Evaluator<'_>,
    node: &SyntaxNode,
) -> Result<ArrayDimension, Option<SyntaxNode>> {
    let written = std::slice::from_ref(node);
    let dimension =
        evaluator.with_elaboration_constant(|evaluator| evaluator.array_dimension(node));
    match dimension {
        Some(dimension) => constant_bounds(evaluator, written)
            .then_some(dimension)
            .ok_or(None),
        None => Err(unread_bound(evaluator, written)),
    }
}

fn constant_bounds(evaluator: &mut Evaluator<'_>, dimensions: &[SyntaxNode]) -> bool {
    dimensions
        .iter()
        .flat_map(ast::exprs)
        .all(|bound| evaluator.check_constant_expression(&bound))
}

/// The first bound of `dimensions` that gives no index, for the report of a
/// read that failed and said nothing of why.
fn unread_bound(evaluator: &mut Evaluator<'_>, dimensions: &[SyntaxNode]) -> Option<SyntaxNode> {
    if evaluator.diags.has_errors() {
        return None;
    }
    dimensions
        .iter()
        .flat_map(ast::exprs)
        .find(|bound| matches!(evaluator.index(bound), Index::Broken))
}

/// A part of a declared type read through the typing layer over a scope of
/// elaboration, with its diagnostics and the functions it checked.
pub(in crate::elab) struct TypeRead<T> {
    pub found: Option<T>,
    pub diagnostics: Vec<Diagnostic>,
    pub ran: HashSet<Loc>,
}

fn type_read<T>(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    read: impl FnOnce(&mut Evaluator<'_>) -> Result<T, Option<SyntaxNode>>,
) -> TypeRead<T> {
    let file = scopes.with_scope(id, |scope| scope.file);
    let evaluation = Evaluation::default();
    let mut diagnostics = Diagnostics::new();
    let found = scopes.with_evaluator(id, &evaluation, &mut diagnostics, read);
    let mut reported = reports(file, node.text_range(), &evaluation, &diagnostics);
    // As a value does, a type that is not read reports why, unless the
    // report of a parameter it reads already stands.
    if found.is_err() && reported.is_empty() && !evaluation.unnamed_value.get() {
        let (at, what) = match &found {
            Err(Some(bound)) => (bound, "value"),
            _ => (node, "type"),
        };
        reported.push(Diagnostic::error(
            Code::Parameter,
            loc(file, at.text_range()),
            format!("`{}` gave no {what}", at.text()),
        ));
    }
    TypeRead {
        found: found.ok(),
        diagnostics: reported,
        ran: evaluation.ran.into_inner(),
    }
}

/// The types of the arguments of the task or function `declaration`, which
/// the scope `scope` declares, as the typing layer reads them for a constant
/// call ([`Evaluator::argument_types`]).
pub(in crate::elab) fn argument_types(
    plan: &Plan,
    scope: ScopeId,
    declaration: &SyntaxNode,
    site: Site<'_>,
) -> TypeRead<Vec<ArgumentType>> {
    type_read(
        Scopes::resolved(plan, &site),
        scope,
        declaration,
        |evaluator| Ok(evaluator.argument_types(declaration)),
    )
}

/// A type of the typing layer as the design holds it, the reverse of
/// [`data_type`]; `None` for one it does not hold.
pub(in crate::elab) fn elaborated_type(ty: &DataType) -> Option<Type> {
    let dim = |range: &Range| {
        Some(Dim::new(
            i64::try_from(range.left).ok()?,
            i64::try_from(range.right).ok()?,
        ))
    };
    Some(match ty {
        DataType::Vector(vector) => Type {
            element: design_element(vector.element),
            packed: vector.dims.iter().map(dim).collect::<Option<_>>()?,
            unpacked: Vec::new(),
            signed: vector.sign == Sign::Signed,
        },
        DataType::Real(real) => Type::of(real_element(*real)),
        DataType::String => Type::of(Element::String),
        DataType::Event => Type::of(Element::Event),
        DataType::Array(array) => {
            let mut element = elaborated_type(&array.element)?;
            let mut unpacked = array
                .dims
                .iter()
                .map(|dimension| match dimension {
                    ArrayDimension::Fixed(range) => dim(range),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            unpacked.append(&mut element.unpacked);
            Type {
                unpacked,
                ..element
            }
        }
        _ => return None,
    })
}

/// [`type_read`] in the scopes being built, where the declaration stands in
/// the scope `cx`.
pub(super) fn type_in_building<T>(
    cx: &mut Context<'_>,
    node: &SyntaxNode,
    read: impl FnOnce(&mut Evaluator<'_>) -> Result<T, Option<SyntaxNode>>,
) -> TypeRead<T> {
    let builder = RefCell::new(&mut *cx.builder);
    let scopes = Scopes::building(cx.design, &builder, cx.in_specparam);
    type_read(scopes, cx.scope, node, read)
}

/// What the evaluator reads in the scopes being built, where the expression
/// stands in the scope `cx` and `hierarchical` gives the types of the
/// hierarchical names in it. What it reports is dropped: the read asks what
/// an expression is, and lowering reports what is wrong with it.
pub(super) fn inspect_in_building<T>(
    cx: &mut Context<'_>,
    hierarchical: &[(SyntaxNode, DataType)],
    read: impl FnOnce(&mut Evaluator<'_>) -> T,
) -> T {
    let builder = RefCell::new(&mut *cx.builder);
    let scopes = Scopes::building(cx.design, &builder, cx.in_specparam);
    let evaluation = Evaluation {
        lowered: Lowered {
            hierarchical,
            ..Lowered::default()
        },
        ..Evaluation::default()
    };
    scopes.with_evaluator(cx.scope, &evaluation, &mut Diagnostics::new(), read)
}

/// [`type_read`] in a finished plan, where the declaration stands in `site`.
pub(in crate::elab) fn type_resolved<T>(
    plan: &Plan,
    scope: ScopeId,
    node: &SyntaxNode,
    site: Site<'_>,
    read: impl FnOnce(&mut Evaluator<'_>) -> Result<T, Option<SyntaxNode>>,
) -> TypeRead<T> {
    type_read(Scopes::resolved(plan, &site), scope, node, read)
}

/// The assignment context supplied by a parameter declaration, before its
/// initializer has a value (IEEE 1800-2017 §6.20.2, §10.9).
pub(in crate::elab) fn declared_parameter_type(ty: &ResolvedType) -> Option<DataType> {
    Some(match ty {
        ResolvedType::Integral { vector, .. } => DataType::Vector(vector.clone()),
        ResolvedType::Real(element) => data_type(&Type::of(*element)),
        ResolvedType::String => DataType::String,
        ResolvedType::Array {
            left,
            right,
            element,
        } => DataType::Array(ArrayType {
            element: Box::new(declared_parameter_type(element)?),
            dims: vec![ArrayDimension::Fixed(Range::new(*left, *right))],
        }),
        ResolvedType::Signing(_)
        | ResolvedType::Inferred(_)
        | ResolvedType::Type
        | ResolvedType::Error => return None,
    })
}

/// The type a parameter took in the instance, as typing reads it.
fn parameter_type(value: &Value, ty: &ResolvedType) -> Option<DataType> {
    match ty {
        ResolvedType::Signing(sign) => match value {
            Value::Int(bits, _) => Some(DataType::vector(bits.width(), *sign)),
            _ => None,
        },
        ResolvedType::Inferred(Some(ty)) => Some(ty.clone()),
        ResolvedType::Inferred(None) => match value {
            Value::Int(bits, sign) => Some(DataType::vector(bits.width(), *sign)),
            Value::Real(_) => Some(DataType::real()),
            Value::Str(_) => Some(DataType::String),
            Value::Array { .. } | Value::Type(_) | Value::Error => None,
        },
        _ => declared_parameter_type(ty),
    }
}

/// A value of elaboration as typing holds it.
pub(in crate::elab::plan) fn typed_value(value: &Value) -> Option<Typed> {
    match value {
        Value::Int(bits, sign) => Some(Typed::Int(bits.clone(), *sign)),
        Value::Real(real) => Some(Typed::Real(*real)),
        Value::Str(bytes) => Some(Typed::Str(bytes.clone())),
        Value::Array { elements, .. } => Some(Typed::Array(
            elements.iter().map(typed_value).collect::<Option<_>>()?,
        )),
        Value::Type(_) | Value::Error => None,
    }
}

impl Plan {
    /// Bindings at an active site, from its innermost generate to its module.
    /// A generated binding carries the source range of its owning construct.
    pub(crate) fn enclosing_parameters(
        &self,
        site: ScopeId,
    ) -> impl Iterator<Item = (Option<TextRange>, &str, Binding)> {
        std::iter::successors(Some(site), |&id| self.scopes[id].lexical_parent()).flat_map(|id| {
            let scope = &self.scopes[id];
            let construct = matches!(scope.kind, ScopeKind::Generate { .. })
                .then_some(scope.node.as_ref())
                .flatten()
                .map(SyntaxNode::text_range);
            scope
                .parameter_bindings()
                .map(move |(name, binding)| (construct, name, binding))
        })
    }
}

impl Scope {
    /// Include the implicit local parameter holding a generate loop's index (§27.4).
    fn parameter_bindings(&self) -> impl Iterator<Item = (&str, Binding)> {
        let index = match &self.kind {
            ScopeKind::Generate {
                genvar: Some((name, value)),
                ..
            } => index_binding(*value).map(|binding| (name.as_str(), binding)),
            _ => None,
        };
        self.params
            .iter()
            .filter_map(|p| Some((p.name(), p.binding()?)))
            .chain(index)
    }
}

fn index_binding(value: i128) -> Option<Binding> {
    let Value::Int(bits, sign) = Value::integer(value) else {
        return None;
    };
    Some(Binding::constant(
        DataType::vector(bits.width(), sign),
        Typed::Int(bits, sign),
    ))
}

impl Parameter {
    fn binding(&self) -> Option<Binding> {
        binding(&self.value, &self.ty)
    }
}

/// A parameter of the instance as typing reads it. `None` for one whose
/// value could not be evaluated: its own diagnostic stands.
fn binding(value: &Value, ty: &ResolvedType) -> Option<Binding> {
    if let Value::Type(ty) = value {
        return Some(Binding::Type(data_type(ty)));
    }
    Some(Binding::constant(
        parameter_type(value, ty)?,
        typed_value(value)?,
    ))
}

/// A value typing computed as elaboration holds it.
pub(in crate::elab::plan) fn value_of(ty: &DataType, value: Typed) -> Result<Value, &'static str> {
    match value {
        Typed::Int(bits, sign) => Ok(Value::Int(bits, sign)),
        Typed::Real(real) => Ok(Value::Real(real)),
        Typed::Str(bytes) => Ok(Value::Str(bytes)),
        Typed::Array(parts) => {
            let DataType::Array(array) = ty else {
                return Err("an array a constant function gave without an array type");
            };
            let [ArrayDimension::Fixed(range), rest @ ..] = array.dims.as_slice() else {
                return Err("a dynamic array a constant function gave");
            };
            let element = if rest.is_empty() {
                (*array.element).clone()
            } else {
                DataType::Array(ArrayType {
                    element: array.element.clone(),
                    dims: rest.to_vec(),
                })
            };
            let elements = parts
                .into_iter()
                .map(|part| value_of(&element, part))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Value::Array {
                left: range.left,
                right: range.right,
                elements,
            })
        }
        Typed::Struct(_) => Err("a struct a constant function gave"),
        Typed::Tagged(..) => Err("an unpacked tagged union a constant function gave"),
        Typed::Assoc(..) => Err("an associative array a constant function gave"),
    }
}

/// The self-determined types of the expressions of a generate case, which
/// determine how it compares them. An expression that cannot be typed gives
/// [`DataType::Error`] and no report: the read of its value reports it, if
/// the first-match search reaches it.
pub(super) fn case_types(cx: &mut Context<'_>, expressions: &[&SyntaxNode]) -> Vec<DataType> {
    let builder = RefCell::new(&mut *cx.builder);
    let scopes = Scopes::building(cx.design, &builder, cx.in_specparam);
    scopes.with_evaluator(
        cx.scope,
        &Evaluation::default(),
        &mut Diagnostics::new(),
        |evaluator| {
            expressions
                .iter()
                .map(|node| evaluator.type_of(node))
                .collect()
        },
    )
}

/// The item a generate `case` over type references selects (IEEE 1800-2017
/// §6.23, §27.5), where `expressions` are the selector and then every item:
/// its index, or none for the default ([`Evaluator::case_of_types`]). The
/// types after the match are not read. `None` when the `case` compares
/// values. What the read reported and the functions it checked are recorded
/// in the builder, and `Err` gives the place of the selector.
pub(super) fn case_of_types(
    cx: &mut Context<'_>,
    expressions: &[&SyntaxNode],
) -> Option<Result<Option<usize>, TextRange>> {
    let selector = expressions.first()?;
    let evaluation = Evaluation::default();
    let mut diagnostics = Diagnostics::new();
    let selected = {
        let builder = RefCell::new(&mut *cx.builder);
        let scopes = Scopes::building(cx.design, &builder, cx.in_specparam);
        scopes.with_evaluator(cx.scope, &evaluation, &mut diagnostics, |evaluator| {
            let selected = evaluator.with_elaboration_constant(|evaluator| {
                evaluator.case_of_types(expressions, false)
            })?;
            Some(selected.and_then(|item| {
                let read = item.map_or(expressions.len(), |item| item + 2);
                expressions[..read]
                    .iter()
                    .all(|node| evaluator.check_constant_expression(node))
                    .then_some(item)
                    .ok_or(())
            }))
        })?
    };
    let file = cx.builder.file(cx.scope);
    let case = expressions
        .iter()
        .map(|expression| expression.text_range())
        .fold(selector.text_range(), |range, next| {
            TextRange::new(range.start, next.end)
        });
    let mut reported = reports(file, case, &evaluation, &diagnostics);
    // A read that gives no type and reports nothing reports it, unless the
    // value it could not read is a parameter's own, whose report stands.
    if selected.is_err()
        && reported.is_empty()
        && !evaluation.unnamed_value.get()
        && !diagnostics.encountered_syntax_error
    {
        reported.push(Diagnostic::error(
            Code::Parameter,
            loc(file, selector.text_range()),
            format!("`{}` gave no type to compare", selector.text()),
        ));
    }
    cx.builder.diagnostics.extend(reported);
    cx.builder.ran.extend(evaluation.ran.into_inner());
    Some(selected.map_err(|()| selector.text_range()))
}

impl Scopes<'_, '_> {
    /// The data type a name denotes, as elaboration holds it: what the type
    /// parameter or the lowered constant it names resolved to.
    fn named_type(&self, declared: Option<(ScopeId, &Declaration)>) -> Option<Value> {
        let (id, declared) = declared?;
        match declared {
            Declaration::Parameter { index, .. } => self.parameter_value(id, *index),
            Declaration::LoweredConstant { value, .. } => Some(value.clone()),
            _ => None,
        }
    }

    /// Whether a declaration names a parameter, a type parameter or a
    /// specparam whose value could not be evaluated. Its own diagnostic
    /// stands; the evaluator's word that the name names nothing is not
    /// added to it.
    fn names_no_value(&self, declared: Option<(ScopeId, &Declaration)>) -> bool {
        match declared {
            Some((scope, Declaration::Parameter { index, .. })) => {
                self.parameter(scope, *index).is_none()
            }
            Some((scope, Declaration::Specparam { index, .. })) => {
                self.allow_specparam_values && self.specparam(scope, *index).is_none()
            }
            Some((_, Declaration::LoweredConstant { value, .. })) => {
                matches!(value, Value::Error)
            }
            _ => false,
        }
    }
}

/// A type can stand alone as a type parameter override. The initializer
/// of a value parameter always needs a value, even without a target width.
#[derive(Clone, Copy)]
enum NameUse {
    TypeOrValue,
    Value,
}

/// Reads a bare name whole through the typing layer's evaluator: the
/// constant it denotes in the scope `id`, and whether its type is two-state
/// (IEEE 1800-2017 §6.11.2). A name that denotes no value is of no two-state
/// type.
fn read_name(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    path: &SyntaxNode,
    usage: NameUse,
) -> ExpressionResult {
    let file = scopes.with_scope(id, |scope| scope.file);
    let name = path.child_text(PATH_NAME).map(identifier_key);
    let declared = name.and_then(|name| scopes.declaration(id, name));
    let evaluation = Evaluation::default();
    let mut diagnostics = Diagnostics::new();
    let evaluated = scopes.with_evaluator(id, &evaluation, &mut diagnostics, |evaluator| {
        evaluator.path_name(path)
    });
    let mut reported = reports(file, path.text_range(), &evaluation, &diagnostics);
    let typedef = matches!(
        declared,
        Some((
            _,
            Declaration::Parameter {
                typedef: Some(_),
                ..
            }
        ))
    );
    let value = if evaluated.is_type && typedef && matches!(usage, NameUse::Value) {
        reported.push(Diagnostic::error(
            Code::Parameter,
            loc(file, path.text_range()),
            format!(
                "`{}` names a type and cannot be used as a value",
                path.text()
            ),
        ));
        Value::Error
    } else if evaluated.is_type {
        scopes
            .named_type(declared.as_ref().map(|(id, declared)| (*id, declared)))
            .unwrap_or(Value::Error)
    } else {
        evaluated
            .value
            .and_then(|value| match value_of(&evaluated.ty, value) {
                Ok(value) => Some(value),
                Err(what) => {
                    reported.push(
                        Diagnostic::error(
                            Code::Unsupported,
                            loc(file, path.text_range()),
                            format!("not supported yet in a constant expression: {what}"),
                        )
                        .in_section(Section::Typing),
                    );
                    None
                }
            })
            .unwrap_or(Value::Error)
    };
    if matches!(value, Value::Error) && !evaluated.is_type {
        if let Some((
            _,
            Declaration::Event { .. } | Declaration::Genvar(_) | Declaration::Other(_),
        )) = declared
        {
            // An instance, a generate block, an event or a genvar outside
            // its loop supplies no constant value, even when a type query
            // can read its type.
            let at = reported.first().and_then(|diagnostic| diagnostic.loc);
            reported.retain(|diagnostic| diagnostic.code == Code::Unsupported);
            if let (Some(at), Some(name)) = (at, name) {
                reported.push(Diagnostic::error(
                    Code::Parameter,
                    at,
                    format!(
                        "`{name}` does not name a parameter or a loop index variable in this scope"
                    ),
                ));
            }
        } else if !typedef
            && scopes.names_no_value(declared.as_ref().map(|(id, declared)| (*id, declared)))
        {
            reported.retain(|diagnostic| diagnostic.code == Code::Unsupported);
        }
    }
    ExpressionResult {
        value,
        ty: evaluated.ty,
        needs_runtime_value: diagnostics.needs_runtime_value(),
        diagnostics: reported,
        ran: evaluation.ran.into_inner(),
    }
}

/// Resolve a name in a written type while building the hierarchy.
pub(super) fn lookup_at(
    cx: &mut Context<'_>,
    name: &str,
    at: &SyntaxNode,
) -> Result<Option<Value>, Diagnostic> {
    let builder = RefCell::new(&mut *cx.builder);
    Scopes::building(cx.design, &builder, cx.in_specparam).resolve(cx.scope, name, at)
}

/// The same lookup in a finished plan.
pub(in crate::elab) fn lookup_resolved(
    plan: &Plan,
    scope: ScopeId,
    name: &str,
    at: &SyntaxNode,
    site: Site<'_>,
) -> Result<Option<Value>, Diagnostic> {
    Scopes::resolved(plan, &site).resolve(scope, name, at)
}

/// The diagnostics of one read through the typing layer, as elaboration
/// reports them: an error of the language under `Code::Parameter`, a name a
/// constant function declares twice under `Code::Duplicate` in the section
/// of the typing layer, which tells it from what the hierarchy reports, a
/// range after the type operator under `Code::Syntax`, an
/// escape a string literal writes that no standard defines under
/// `Code::Literal`, and a construct iapyx does not read yet under
/// `Code::Unsupported`.
fn reports(
    file: usize,
    at: TextRange,
    evaluation: &Evaluation,
    diagnostics: &Diagnostics,
) -> Vec<Diagnostic> {
    // A function of a package can stand in another file than the expression
    // at `at` that calls it. A range outside the expression is then one of
    // the function's.
    let ran = evaluation.ran.borrow();
    let loc = |file: usize, range: TextRange| {
        let found = loc(file, range);
        if at.contains_range(range) {
            return found;
        }
        ran.iter()
            .find(|function| {
                function.unit != found.unit
                    && function.start <= found.start
                    && found.end <= function.end
            })
            .map_or(found, |function| Loc {
                unit: function.unit,
                ..found
            })
    };
    let mut reported: Vec<_> = diagnostics
        .errors()
        .iter()
        .map(|diagnostic| {
            if evaluation
                .early_typedefs
                .borrow()
                .contains(&diagnostic.range)
            {
                return early_typedef(loc(file, diagnostic.range), diagnostic.message.clone());
            }
            if diagnostics.is_declared_twice(diagnostic) {
                return Diagnostic::error(
                    Code::Duplicate,
                    loc(file, diagnostic.range),
                    diagnostic.message.clone(),
                )
                .in_section(Section::Typing);
            }
            // The code elaboration gives the same error, so that one of the
            // two is reported.
            let code = if diagnostic.message == TYPE_OPERATOR_RANGE {
                Code::Syntax
            } else {
                Code::Parameter
            };
            Diagnostic::error(
                code,
                loc(file, diagnostic.range),
                diagnostic.message.clone(),
            )
        })
        .collect();
    reported.extend(evaluation.take_literal_diagnostics());
    // A value that an error of the source kept from being read is no gap of
    // its own: the error is what the expression reports.
    let source_error = !diagnostics.errors().is_empty();
    reported.extend(
        diagnostics
            .unsupported_constructs()
            .iter()
            .filter(|diagnostic| !(source_error && diagnostics.is_unread_value(diagnostic)))
            .map(|diagnostic| {
                let what = diagnostic
                    .message
                    .strip_suffix(" is not supported yet")
                    .unwrap_or(&diagnostic.message);
                Diagnostic::error(
                    Code::Unsupported,
                    loc(file, diagnostic.range),
                    format!("not supported yet in a constant expression: {what}"),
                )
                .in_section(Section::Typing)
            }),
    );
    reported
}

/// An expression read through the typing layer over the elaboration scope:
/// its value, its type or the target it was read in, its diagnostics and
/// the declarations it checked.
pub(in crate::elab) struct ExpressionResult {
    pub value: Value,
    pub ty: DataType,
    /// A runtime read prevented evaluation. An unsupported construct or
    /// a parameter with no value can also yield `Value::Error` without one.
    pub needs_runtime_value: bool,
    pub diagnostics: Vec<Diagnostic>,
    pub ran: HashSet<Loc>,
}

/// Where a constant expression of a finished plan stands.
pub(in crate::elab) struct Site<'a> {
    /// The position of the expression, where source order is enforced.
    pub reference: Option<Loc>,
    /// Whether the expression reads the value of a specparam, as the
    /// expression of another specparam of its scope does (IEEE 1364-2005
    /// §3.12) and a `$display` probe does.
    pub in_specparam: bool,
    /// A declaration of a procedural scope that the hierarchy does not hold.
    pub declaration: &'a dyn Fn(&str, Option<Loc>) -> Option<Declaration>,
}

impl<'a, 'b> Scopes<'a, 'b> {
    /// The scopes of a finished plan, as a constant expression stands in
    /// `site`.
    fn resolved(plan: &'a Plan, site: &Site<'a>) -> Self {
        Self {
            plan,
            path_delay: None,
            building: None,
            site_declaration: site.declaration,
            reference: site.reference,
            allow_specparam_values: site.in_specparam,
            read_at: None,
        }
    }

    /// The scopes of a plan under construction, read through `builder`: a
    /// parameter is resolved as a read names it, and a specparam gives its
    /// value only where `in_specparam` is set.
    fn building(plan: &'a Plan, builder: &'a RefCell<&'b mut Builder>, in_specparam: bool) -> Self {
        Self {
            plan,
            path_delay: None,
            building: Some(builder),
            site_declaration: &|_, _| None,
            reference: None,
            allow_specparam_values: in_specparam,
            read_at: None,
        }
    }
}

/// A constant expression in the scopes being built ([`read_typed`]), where
/// the expression stands in the scope `cx`. Its diagnostics and the
/// functions it checked are the caller's to record.
pub(super) fn expression(
    cx: &mut Context<'_>,
    node: &SyntaxNode,
    target: Option<&DataType>,
    context: EvaluationContext,
) -> ExpressionResult {
    let builder = RefCell::new(&mut *cx.builder);
    let scopes = Scopes::building(cx.design, &builder, cx.in_specparam);
    dispatch(scopes, cx.scope, node, NameUse::TypeOrValue, |_| {
        read_typed(scopes, cx.scope, node, target, context)
    })
}

/// [`in_width`] in the scopes being built.
pub(super) fn expression_in_width(
    cx: &mut Context<'_>,
    node: &SyntaxNode,
    width: Option<u32>,
) -> ExpressionResult {
    let builder = RefCell::new(&mut *cx.builder);
    let scopes = Scopes::building(cx.design, &builder, cx.in_specparam);
    in_width(scopes, cx.scope, node, width)
}

/// [`expression`] in a finished plan, where the expression stands in
/// `site`: a specparam gives its value only where `in_specparam` is set.
pub(in crate::elab) fn expression_resolved(
    plan: &Plan,
    scope: ScopeId,
    node: &SyntaxNode,
    site: Site<'_>,
) -> ExpressionResult {
    expression_at_corner(plan, scope, node, None, site, DelayCorner::Typ)
}

/// Read the complete expression at one delay corner, including nested triples.
pub(in crate::elab) fn expression_at_corner(
    plan: &Plan,
    scope: ScopeId,
    node: &SyntaxNode,
    target: Option<&DataType>,
    site: Site<'_>,
    corner: DelayCorner,
) -> ExpressionResult {
    let mut scopes = Scopes::resolved(plan, &site);
    if corner == DelayCorner::Typ {
        return read(scopes, scope, node, target);
    }
    let delay = PathDelay::new(corner);
    scopes.path_delay = Some(&delay);
    let mut result = read(scopes, scope, node, target);
    result.diagnostics.extend(delay.diagnostics.into_inner());
    result
}

/// The value of a constant of a specify block at `corner`, as
/// [`expression_at_corner`] reads it, with the specparams of `annotated` in
/// place of their declared values (IEEE 1364-2001 §16.2.3).
pub(in crate::elab) fn expression_annotated(
    plan: &Plan,
    scope: ScopeId,
    node: &SyntaxNode,
    annotated: &HashMap<(ScopeId, usize), Value>,
    corner: DelayCorner,
) -> ExpressionResult {
    let delay = PathDelay::annotated(corner, annotated);
    let site = Site {
        reference: None,
        in_specparam: true,
        declaration: &|_, _| None,
    };
    let mut scopes = Scopes::resolved(plan, &site);
    scopes.path_delay = Some(&delay);
    let mut result = read(scopes, scope, node, None);
    result.diagnostics.extend(delay.diagnostics.into_inner());
    result
}

/// The value of the specparam `index` of `scope` at one delay corner, in the
/// type of its declaration, as a path delay that names it reads it there.
/// The value is [`Value::Error`] when it has none.
pub(in crate::elab) fn specparam_at_corner(
    plan: &Plan,
    scope: ScopeId,
    index: usize,
    corner: DelayCorner,
) -> (Value, Vec<Diagnostic>) {
    let delay = PathDelay::new(corner);
    let value = specparam_read(plan, scope, index, &delay).unwrap_or(Value::Error);
    (value, delay.diagnostics.into_inner())
}

/// The value of the specparam `index` of `scope` with the annotated values.
pub(in crate::elab) fn specparam_annotated(
    plan: &Plan,
    scope: ScopeId,
    index: usize,
    annotated: &HashMap<(ScopeId, usize), Value>,
    corner: DelayCorner,
) -> Option<Value> {
    specparam_read(plan, scope, index, &PathDelay::annotated(corner, annotated))
}

/// The value `delay` gives the specparam `index` of `scope`; `None` when a
/// diagnostic was reported.
fn specparam_read(
    plan: &Plan,
    scope: ScopeId,
    index: usize,
    delay: &PathDelay<'_>,
) -> Option<Value> {
    let site = Site {
        reference: None,
        in_specparam: true,
        declaration: &|_, _| None,
    };
    let mut scopes = Scopes::resolved(plan, &site);
    scopes.path_delay = Some(delay);
    let binding = delay.specparam(scopes, scope, index)?;
    if !delay.diagnostics.borrow().is_empty() {
        return None;
    }
    value_of(binding.ty()?, binding.value()?.clone()).ok()
}

/// [`in_width`] in a finished plan, where the expression stands in `site`.
pub(in crate::elab) fn in_width_resolved(
    plan: &Plan,
    scope: ScopeId,
    node: &SyntaxNode,
    width: Option<u32>,
    site: Site<'_>,
) -> ExpressionResult {
    in_width(Scopes::resolved(plan, &site), scope, node, width)
}

/// The self-determined type of a process expression in the finished plan,
/// with what lowering holds of it. Unlike a constant-expression read, its
/// operands may be runtime variables.
pub(in crate::elab) fn expression_type_resolved(
    plan: &Plan,
    scope: ScopeId,
    node: &SyntaxNode,
    site: Site<'_>,
    lowered: Lowered<'_>,
) -> Result<DataType, Vec<Diagnostic>> {
    query_expression_resolved(plan, scope, site, lowered, |evaluator| {
        evaluator.type_of(node)
    })
}

/// The types of the arguments of a function, by the key of each name, with
/// the declaration they were elaborated from.
pub(in crate::elab) type Formals = (SyntaxNode, BTreeMap<String, DataType>);

/// What lowering already holds of the expression a query reads.
#[derive(Clone, Copy, Default)]
pub(in crate::elab) struct Lowered<'a> {
    /// The fixed-size slices already checked in this instance.
    pub fixed_slices: &'a [(SyntaxNode, DataType)],
    /// Types of resolved paths and the formal types of supplied inputs,
    /// keyed by the path and the written argument respectively.
    pub hierarchical: &'a [(SyntaxNode, DataType)],
    /// The arguments of the functions the expression calls.
    pub formals: &'a [Formals],
    /// The statement of the branch of an `if` that a constant condition of
    /// the instance leaves, where the expression stands, which cannot run;
    /// `None` where it can.
    pub untaken: Option<TextRange>,
}

/// Run a procedural expression query with what lowering holds of it. The
/// enclosing operator or formal gets the unpacked type of a checked slice
/// through the ordinary expression checker, and a call checks its actuals
/// against the arguments its function elaborated to.
pub(in crate::elab) fn query_expression_resolved<T>(
    plan: &Plan,
    scope: ScopeId,
    site: Site<'_>,
    lowered: Lowered<'_>,
    read: impl FnOnce(&mut Evaluator<'_>) -> T,
) -> Result<T, Vec<Diagnostic>> {
    let (result, diagnostics) = inspect_expression_resolved(plan, scope, site, lowered, read);
    if diagnostics.is_empty() {
        Ok(result)
    } else {
        Err(diagnostics)
    }
}

/// Keep both results for callers that can use a known type even after an
/// operand reports a diagnostic.
pub(in crate::elab) fn inspect_expression_resolved<T>(
    plan: &Plan,
    scope: ScopeId,
    site: Site<'_>,
    lowered: Lowered<'_>,
    read: impl FnOnce(&mut Evaluator<'_>) -> T,
) -> (T, Vec<Diagnostic>) {
    let evaluation = Evaluation {
        lowered,
        ..Evaluation::default()
    };
    let mut diagnostics = Diagnostics::new();
    let result = Scopes::resolved(plan, &site).with_evaluator(
        scope,
        &evaluation,
        &mut diagnostics,
        |evaluator| {
            evaluator.at_run_time = true;
            read(evaluator)
        },
    );
    let found = if diagnostics.has_errors() {
        let file = plan.scopes[scope].file;
        let at = site.reference.map_or_else(
            || plan.files[file].parse.syntax().text_range(),
            |at| {
                TextRange::new(
                    iapyx_syntax::TextSize::new(at.start),
                    iapyx_syntax::TextSize::new(at.end),
                )
            },
        );
        reports(file, at, &evaluation, &diagnostics)
    } else {
        Vec::new()
    };
    (result, found)
}

/// A constant expression evaluated by the typing layer over the scope `id`
/// (IEEE 1364-2005 §5.4; IEEE 1800-2017 clause 11): the evaluator reads the
/// expression whole, each construct of it. With a `target`, the type of the
/// parameter the expression initializes, the value is converted to it as an
/// assignment converts it (§6.20.2), and a string it cannot take is an
/// error there. Without one, the type of the expression is read first,
/// without its value: a parameter with no written type takes that type from
/// the expression (§6.20.2), where the state its evaluation gives it is
/// another; a second walk then reads the value, and reports what the first
/// did again. A branch a known condition leaves is typed and not run inside
/// the walk (§11.4.11), the constant functions it calls checked without
/// running.
///
/// After grouping parentheses are removed, a bare name goes to [`read_name`].
/// A call of a constant function goes to the evaluator whole, as a
/// `min:typ:max` does, including when its typical arm is a bare name.
fn read(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    target: Option<&DataType>,
) -> ExpressionResult {
    dispatch(scopes, id, node, NameUse::TypeOrValue, |_| {
        read_typed(scopes, id, node, target, SELF)
    })
}

/// [`read`] with the reading of a bare name kept for it: a name goes to
/// [`read_name`], anything else to `typed`, which the two readers of a
/// scope give for the evaluator's own walk.
fn dispatch(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    usage: NameUse,
    typed: impl FnOnce(SyntaxNode) -> ExpressionResult,
) -> ExpressionResult {
    let top = through_paren(node);
    // A path of one name and no select is a bare name.
    if top.kind() == PATH_EXPR
        && top.child_nodes(PATH_NAME).count() == 1
        && top.child_node(SELECT).is_none()
    {
        read_name(scopes, id, &top, usage)
    } else {
        typed(top)
    }
}

/// [`read`] in a context of `width` bits: the value a typed parameter takes
/// from its initializer, in the width of its type (IEEE 1800-2017 §6.20.2).
/// An integral value is at least that wide, extended by its own sign
/// (§11.6.2), and an operand the width is context for, an unbased literal,
/// an operator or a conditional, is read in it (§5.7.1, §11.8.2). A
/// concatenation or a replication at the top of the expression is read in
/// the type of that width, as the typing layer converts an assignment to
/// it (§6.20.2), so a string it cannot take is an error; any other
/// expression is read on its own and widened. Without a width, a streaming
/// concatenation is read whole: its value gives its type (§11.4.14).
fn in_width(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    width: Option<u32>,
) -> ExpressionResult {
    let mut result = dispatch(scopes, id, node, NameUse::Value, |top| match width {
        Some(width) if matches!(top.kind(), CONCAT | REPLICATION | STREAM_CONCAT) => read_typed(
            scopes,
            id,
            &top,
            Some(&DataType::vector(width, Sign::Unsigned)),
            SELF,
        ),
        None if top.kind() == STREAM_CONCAT => read_untyped_stream(scopes, id, &top),
        _ => read_typed(
            scopes,
            id,
            node,
            None,
            EvaluationContext {
                width,
                sign: None,
                ..SELF
            },
        ),
    });
    if let Value::Int(bits, sign) = &result.value {
        if let Some(width) = width.filter(|width| *width > bits.width()) {
            result.value = Value::Int(bits.resized(width, *sign), *sign);
        }
    }
    result
}

/// [`read`] where the evaluator reads `node` whole: in the type of
/// `target`, as an assignment to it converts the value (IEEE 1800-2017
/// §6.20.2), or in the width and the signedness `context` gives it.
fn read_typed(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    target: Option<&DataType>,
    context: EvaluationContext,
) -> ExpressionResult {
    let evaluation = Evaluation::default();
    let evaluate = |diagnostics: &mut Diagnostics| {
        scopes.with_evaluator(id, &evaluation, diagnostics, |evaluator| {
            // A read in the type of the target is a constant expression of
            // elaboration too: it records the functions its type queries name.
            let value = match target {
                Some(target) => evaluator.evaluate_parameter(node, target),
                None => {
                    evaluator
                        .with_elaboration_constant(|evaluator| {
                            evaluator
                                .pattern_or_new(node, None, true)
                                .unwrap_or_else(|| evaluator.eval(node, context, true))
                        })
                        .value
                }
            };
            if value.is_some() && !evaluator.check_constant_expression(node) {
                return None;
            }
            value
        })
    };
    let mut diagnostics = Diagnostics::new();
    let (ty, value) = match target {
        // A failed parameter type accounts for the missing value. Keep
        // independent diagnostics from the initializer without adding a
        // second error that it gave no value.
        Some(DataType::Error) => {
            evaluation.unnamed_value.set(true);
            (DataType::Error, evaluate(&mut diagnostics))
        }
        // The value stands in the type of the target.
        Some(target) => (target.clone(), evaluate(&mut diagnostics)),
        None => {
            // Parameter inference in typing uses this type-only reading.
            let ty = scopes.with_evaluator(id, &evaluation, &mut Diagnostics::new(), |evaluator| {
                evaluator.eval(node, SELF, false).ty
            });
            (ty, evaluate(&mut diagnostics))
        }
    };
    reported(scopes, id, node, ty, value, &evaluation, &mut diagnostics)
}

/// The streaming concatenation `node` that initializes a parameter whose
/// declaration gives no width. Its type is that of its value (IEEE 1800-2017
/// §6.20.2, §11.4.14), so the two come from one reading.
fn read_untyped_stream(scopes: Scopes<'_, '_>, id: ScopeId, node: &SyntaxNode) -> ExpressionResult {
    let evaluation = Evaluation::default();
    let mut diagnostics = Diagnostics::new();
    let (ty, value) = scopes.with_evaluator(id, &evaluation, &mut diagnostics, |evaluator| {
        let Some(read) =
            evaluator.with_elaboration_constant(|evaluator| evaluator.untyped_stream(node))
        else {
            return (DataType::Error, None);
        };
        let value = read
            .value
            .filter(|_| evaluator.check_constant_expression(node));
        (read.ty, value)
    });
    reported(scopes, id, node, ty, value, &evaluation, &mut diagnostics)
}

/// What the evaluator read of `node` as [`finish`] gives it. A read that
/// gives no value and reports nothing reports it, unless the value it could
/// not read is a parameter's own, whose report stands.
fn reported(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    ty: DataType,
    value: Option<crate::typing::Value>,
    evaluation: &Evaluation<'_>,
    diagnostics: &mut Diagnostics,
) -> ExpressionResult {
    let mut read = finish(
        scopes,
        id,
        node.text_range(),
        ty,
        value,
        evaluation,
        diagnostics,
    );
    if matches!(read.value, Value::Error)
        && read.diagnostics.is_empty()
        && !evaluation.unnamed_value.get()
        && !diagnostics.encountered_syntax_error
    {
        read.diagnostics.push(Diagnostic::error(
            Code::Parameter,
            loc(scopes.with_scope(id, |scope| scope.file), node.text_range()),
            format!("`{}` gave no value", node.text()),
        ));
    }
    read
}

/// A string literal that stands as a token of its own, as an argument of a
/// `$display` does: the packed constant of its characters, or the string it
/// writes (IEEE 1800-2017 §5.9), read by the typing layer in the scope `id`.
pub(in crate::elab) fn token_resolved(
    plan: &Plan,
    scope: ScopeId,
    token: &SyntaxToken,
    site: Site<'_>,
) -> ExpressionResult {
    let scopes = Scopes::resolved(plan, &site);
    let evaluation = Evaluation::default();
    let mut diagnostics = Diagnostics::new();
    let evaluated = scopes.with_evaluator(scope, &evaluation, &mut diagnostics, |evaluator| {
        evaluator.eval_element(&SyntaxElement::Token(token.clone()), SELF, true)
    });
    let mut read = finish(
        scopes,
        scope,
        token.text_range(),
        evaluated.ty,
        evaluated.value,
        &evaluation,
        &mut diagnostics,
    );
    if matches!(read.value, Value::Error) && read.diagnostics.is_empty() {
        read.diagnostics.push(Diagnostic::error(
            Code::Parameter,
            loc(
                scopes.with_scope(scope, |scope| scope.file),
                token.text_range(),
            ),
            "the literal cannot be read in a constant expression".to_owned(),
        ));
    }
    read
}

/// What the typing evaluator read of `node`, in the words of elaboration:
/// the value, a value elaboration does not hold reported as not supported
/// yet, and an error where the evaluator gave none.
fn finish(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    at: TextRange,
    ty: DataType,
    value: Option<Typed>,
    evaluation: &Evaluation,
    diagnostics: &mut Diagnostics,
) -> ExpressionResult {
    let file = scopes.with_scope(id, |scope| scope.file);
    let location = loc(file, at);
    let mut reported = reports(file, at, evaluation, diagnostics);
    let value = value
        .map(|value| {
            value_of(&ty, value).unwrap_or_else(|what| {
                reported.push(
                    Diagnostic::error(
                        Code::Unsupported,
                        location,
                        format!("not supported yet in a constant expression: {what}"),
                    )
                    .in_section(Section::Typing),
                );
                Value::Error
            })
        })
        .unwrap_or(Value::Error);
    ExpressionResult {
        value,
        ty,
        needs_runtime_value: diagnostics.needs_runtime_value(),
        diagnostics: reported,
        ran: evaluation.ran.borrow().clone(),
    }
}

/// The node an expression stands for through the `EXPR` wrapper and the
/// parentheses. An attribute instance the parser attached to the wrapper
/// stands before the operand, which it reports; the operand is what
/// remains.
pub(in crate::elab::plan) fn through_paren(node: &SyntaxNode) -> SyntaxNode {
    let mut node = node.clone();
    loop {
        match node.kind() {
            EXPR => {
                let Some(inner) = node
                    .children_with_tokens()
                    .find(|element| !element.is_trivia() && element.kind() != ATTRIBUTE)
                    .and_then(|element| match element {
                        SyntaxElement::Node(inner) => Some(inner),
                        SyntaxElement::Token(_) => None,
                    })
                else {
                    return node;
                };
                node = inner;
            }
            PAREN_EXPR => {
                let Some(inner) = ast::ParenExpr::from_syntax(node.clone()).inner() else {
                    return node;
                };
                node = inner;
            }
            _ => return node,
        }
    }
}
