//! A constant function called where a parameter, a range bound or a
//! generate condition is evaluated (IEEE 1364-2005 §10.3.5; IEEE 1800
//! §13.4).
//!
//! The function runs through the typing layer's evaluator. Its arguments
//! are read in the scope the call is written in, and the names of its body
//! in the scope the function was declared in, each for the instance at
//! hand: a parameter the body reads is resolved when it is read, so it
//! takes the value this instance gives it, and a cycle through the call is
//! reported as one.
//!
//! A method or an index of a string (IEEE 1800-2017 §6.16) is read the
//! same way, through the typing layer's evaluator over the scope.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::string::Undefined;
use iapyx_syntax::SyntaxKind::{self, PATH_EXPR, PATH_NAME};
use iapyx_syntax::{SyntaxNode, SyntaxToken, TextRange};
use iapyx_value::Sign;

use super::eval::{Conditional, ConditionalRead, OperatorRead};
use super::{Builder, Context, GenerateKind, Item, Scope, ScopeId, ScopeKind};
use crate::design::{Code, Diagnostic, Element, Loc, Section, Type};
use crate::elab::decl::inherits_port_type;
use crate::elab::interface_port;
use crate::elab::plan::param::{recursive_reference, Declared, ResolvedType};
use crate::elab::plan::{block_names, loc, simple_name, Parameter, Plan, Value};
use crate::typing::data_type::{
    ArrayDimension, ArrayType, DataType, ElementType, Range, VectorType,
};
use crate::typing::scope::{Binding, ConstantName, Resolver};
use crate::typing::system::is_array_query;
use crate::typing::time::{Measure, TimeScale, TimeUnit};
use crate::typing::{Diagnostics, Evaluated, Evaluator, LookupSite, Value as Typed, SELF};

const GENERATED_FUNCTION: &str =
    "a constant function may not be declared inside a generate block (IEEE 1800 §13.4.3)";

pub(in crate::elab) enum Declaration {
    Index(i128),
    Parameter(usize),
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
    /// A parameter of a block at the call site, already read in the caller:
    /// it hides a parameter of an enclosing scope of the same name.
    LoweredConstant {
        ty: DataType,
        value: Value,
    },
    /// A named event or a genvar outside its loop iteration.
    Nonconstant,
    /// A name the site declares that is no value to read here: a block, a
    /// generate block, an instance, or a parameter of a block whose value the
    /// lowered design does not hold. The string is the error of reading it.
    NoValue(String),
    Other,
}

impl Declaration {
    pub(in crate::elab::plan) fn is_value_name(&self) -> bool {
        !matches!(self, Self::Other | Self::NoValue(_))
    }
}

fn definition(plan: &Plan, scope: &Scope) -> Option<usize> {
    match scope.kind {
        ScopeKind::Top => plan.definition(&scope.name),
        ScopeKind::Instance { definition } => Some(definition),
        _ => None,
    }
}

fn named_declarator(node: &SyntaxNode, name: &str) -> Option<ast::DeclItem> {
    node.child_nodes(SyntaxKind::DECL_ITEM)
        .filter_map(ast::DeclItem::cast)
        .find(|item| item.name().is_some_and(|text| simple_name(text) == name))
}

fn item_declaration(item: &Item, name: &str, in_generate: bool) -> Option<Declaration> {
    let named = |declared: &str| simple_name(declared) == name;
    let node = item.syntax();
    // A specparam the hierarchy pass did not read, one inside a generate
    // block, names nothing a constant expression may read.
    if let Item::Specparam(decl) = item {
        return decl
            .assignments()
            .any(|assign| assign.name().is_some_and(named))
            .then_some(Declaration::Other);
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
            Item::Event(_) | Item::Genvar(_) => Declaration::Nonconstant,
            _ => Declaration::Other,
        });
    }
    let is_named = node
        .child_node(SyntaxKind::NAME)
        .and_then(|node| node.first_token_text().map(simple_name))
        .is_some_and(|declared| declared == name)
        || matches!(item, Item::Process(process) if block_names(process).iter().any(|node| node.first_token_text().is_some_and(named)))
        || matches!(item, Item::Instantiation(inst) if inst.instances().any(|i| i.name().is_some_and(named)));
    is_named.then_some(Declaration::Other)
}

fn header_declaration(ports: &ast::PortList, name: &str) -> Option<Declaration> {
    let mut previous: Option<SyntaxNode> = None;
    for node in ports.ports() {
        if let Some(port) = ast::PortDecl::cast(node.clone()) {
            let declarator = named_declarator(&node, name);
            if interface_port(&port) {
                if declarator.is_some() {
                    return Some(Declaration::Other);
                }
                continue;
            }
            let base = if inherits_port_type(&node) {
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

fn generate_item_declaration(
    item: &GenerateKind,
    name: &str,
    in_generate: bool,
) -> Option<Declaration> {
    if let Some(node) = super::generate_construct(item) {
        let mut found = false;
        super::visit_generate_names(node, &mut |block, _| found |= simple_name(block) == name);
        return found.then_some(Declaration::Other);
    }
    match item {
        GenerateKind::Item(item) => item_declaration(item, name, in_generate),
        _ => None,
    }
}

pub(super) fn named_constant<'a>(
    name: &str,
    file: usize,
    mut params: impl Iterator<Item = &'a Declared>,
    specparams: impl Iterator<Item = &'a Declared>,
) -> Option<Declaration> {
    if let Some(index) = params.position(|param| param.name == name) {
        return Some(Declaration::Parameter(index));
    }
    let (index, param) = specparams
        .enumerate()
        .find(|(_, param)| param.name == name)?;
    Some(Declaration::Specparam {
        index,
        declared: (!param.in_specify).then(|| loc(file, param.decl.text_range())),
    })
}

/// Finds the nearest declaration before deciding how a name can be used.
/// An instance is a lexical boundary even when it is inside a generate block.
pub(super) fn find_declaration<'a>(
    plan: &Plan,
    mut id: ScopeId,
    name: &str,
    reference: Option<Loc>,
    scope_and_constant: impl Fn(ScopeId) -> (&'a Scope, Option<Declaration>),
) -> Option<(ScopeId, Declaration)> {
    loop {
        let (scope, constant) = scope_and_constant(id);
        let visible = |declaration: &Declaration| match (declaration, reference) {
            (Declaration::Object { declarator, .. }, Some(at)) => {
                at.unit != scope.file as u32
                    || declarator.syntax().text_range().start.as_usize() <= at.start as usize
            }
            _ => true,
        };
        if let Some(index) = scope.loop_index(name) {
            return Some((id, Declaration::Index(index)));
        }
        if let Some(constant) = constant {
            return Some((id, constant));
        }
        if let Some(definition) = definition(plan, scope) {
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
            return data
                .or(declared)
                .filter(|declaration| port || visible(declaration))
                .or(header)
                .or_else(|| port.then_some(Declaration::Other))
                .map(|declared| (id, declared));
        }
        if let Some(declared) = scope
            .items
            .iter()
            .find_map(|item| generate_item_declaration(item, name, true).filter(visible))
        {
            return Some((id, declared));
        }
        id = scope.lexical_parent()?;
    }
}

impl Plan {
    pub(in crate::elab::plan) fn declaration(
        &self,
        id: ScopeId,
        name: &str,
    ) -> Option<(ScopeId, Declaration)> {
        self.declaration_at(id, name, None)
    }

    pub(in crate::elab::plan) fn declaration_at(
        &self,
        id: ScopeId,
        name: &str,
        reference: Option<Loc>,
    ) -> Option<(ScopeId, Declaration)> {
        find_declaration(self, id, name, reference, |id| {
            let scope = &self.scopes[id];
            let constant = named_constant(
                name,
                scope.file,
                scope.params.iter().map(|p| &p.declared),
                scope.specparams.iter().map(|p| &p.declared),
            );
            // An unnamed generate block has no label in the syntax. After
            // hierarchy construction its assigned name also hides outer names.
            let implicit_block = || {
                (name.starts_with("genblk")
                    && scope.children.iter().any(|&child| {
                        let child = &self.scopes[child];
                        matches!(child.kind, ScopeKind::Generate { named: false, .. })
                            && child.identifier() == name
                    }))
                .then_some(Declaration::Other)
            };
            (scope, constant.or_else(implicit_block))
        })
    }
}

/// Parameter values are resolved lazily during hierarchy construction and
/// are already available when lowering declaration bounds.
#[derive(Clone, Copy)]
struct Scopes<'a, 'b> {
    plan: &'a Plan,
    building: Option<&'a RefCell<&'b mut Builder>>,
    /// Procedural declarations visible at the call site. Declaration
    /// scopes resolve names through the hierarchy alone.
    site_declaration: &'a dyn Fn(&str) -> Option<Declaration>,
    /// Source order is enforced at procedural call and range sites only.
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

    /// Functions visible to this resolver in a constant expression belong
    /// to the enclosing module instance. Their arguments and type-query
    /// operands can also read names local to a generate block at the site.
    fn with_evaluator<T>(
        self,
        id: ScopeId,
        evaluation: &Evaluation,
        diagnostics: &mut Diagnostics,
        evaluate: impl FnOnce(&mut Evaluator<'_>) -> T,
    ) -> T {
        let mut module = id;
        while let Some(parent) = self.with_scope(module, Scope::lexical_parent) {
            module = parent;
        }
        let time_scale = self.with_scope(module, |scope| {
            definition(self.plan, scope)
                .and_then(|definition| self.plan.definitions[definition].time_scale)
                .map(|scale| {
                    let measure = |scale: crate::design::Scale| Measure {
                        magnitude: u32::from(scale.magnitude),
                        unit: TimeUnit::from_design(scale.unit),
                    };
                    TimeScale {
                        unit: measure(scale.unit),
                        precision: measure(scale.precision),
                    }
                })
                .unwrap_or(TimeScale::DEFAULT)
        });
        let declared = ScopeView {
            scopes: Self {
                allow_specparam_values: false,
                site_declaration: &|_| None,
                reference: None,
                read_at: None,
                ..self
            },
            id: module,
            file: self.with_scope(module, |scope| scope.file),
            time_scale,
            evaluation,
            declared_in: None,
        };
        let site = ScopeView {
            scopes: self,
            id,
            declared_in: Some(&declared),
            ..declared
        };
        site.with_evaluator(diagnostics, evaluate)
    }

    /// The value a name denotes in the scope `id`, by the resolver alone:
    /// nothing is evaluated and nothing is reported. A type parameter gives
    /// its data type as elaboration holds it; a parameter, a loop index or a
    /// specparam read where its value is given gives its value; and a
    /// parameter whose value could not be evaluated gives `Value::Error`,
    /// whose own diagnostic stands. Any other name gives `None`. The
    /// functions the declared type of a net or a variable calls are recorded
    /// in `evaluation`.
    fn resolve(self, id: ScopeId, name: &str, evaluation: &Evaluation) -> Option<Value> {
        let name = simple_name(name);
        let declared = self.declaration(id, &name);
        let binding = self
            .alone(id, evaluation)
            .lookup(std::slice::from_ref(&name.as_str()));
        let value = match binding? {
            Binding::Type(_) => {
                self.named_type(declared.as_ref().map(|(id, declared)| (*id, declared)))
            }
            Binding::Value {
                ty,
                value: Some(value),
            } => value_of(&ty, value).ok(),
            Binding::Value { value: None, .. } | Binding::Function(_) => None,
        };
        value.or_else(|| {
            self.names_no_value(declared.as_ref().map(|(id, declared)| (*id, declared)))
                .then_some(Value::Error)
        })
    }

    fn declaration(&self, id: ScopeId, name: &str) -> Option<(ScopeId, Declaration)> {
        if let Some(declaration) = (self.site_declaration)(name) {
            return Some((id, declaration));
        }
        if let Some(builder) = self.building {
            builder.borrow().declaration(self.plan, id, name)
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
            if !self.allow_specparam_values && !matches!(ty, ResolvedType::Inferred { .. }) {
                return binding_of(&Value::Error, &ty);
            }
            builder.resolve_specparam(self.plan, id, index, self.read_at);
            let specparam = &builder.scopes[id].specparams[index];
            binding_of(specparam.resolved.as_ref()?, &ty)
        } else {
            let specparam = &self.plan.scopes[id].specparams[index];
            binding_of(&specparam.value, &specparam.ty)
        }
    }
}

#[derive(Default)]
struct Evaluation {
    lookup_site: RefCell<Option<LookupSite>>,
    ran: RefCell<HashSet<Loc>>,
    typing_declarations: RefCell<Vec<(ScopeId, String)>>,
    /// A function may read the same literal on every iteration of a loop.
    undefined_escapes: RefCell<BTreeMap<Loc, Undefined>>,
}

impl Evaluation {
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
    evaluation: &'a Evaluation,
    declared_in: Option<&'a ScopeView<'a, 'b>>,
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
        evaluator.on_undefined_escape = Some(&report);
        evaluator.lookup_site = Some(&self.evaluation.lookup_site);
        evaluate(&mut evaluator)
    }

    fn object_type(
        &self,
        id: ScopeId,
        name: String,
        base: &SyntaxNode,
        declarator: &ast::DeclItem,
    ) -> DataType {
        let key = (id, name);
        if self.evaluation.typing_declarations.borrow().contains(&key) {
            return DataType::Error;
        }
        self.evaluation.typing_declarations.borrow_mut().push(key);
        // Both packed and unpacked bounds are lexical to the declaration.
        let owner = ScopeView {
            scopes: Scopes {
                site_declaration: &|_| None,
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
        self.evaluation.typing_declarations.borrow_mut().pop();
        ty
    }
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
        building: None,
        site_declaration: &|name| site_declaration(name, at.get()),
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

impl Resolver for ScopeView<'_, '_> {
    fn reference_error(&self, name: &str, at: TextRange) -> Option<String> {
        let name = simple_name(name);
        match self.scopes.declaration(self.id, &name)?.1 {
            Declaration::DefiningParameter => Some(recursive_reference(&name)),
            Declaration::Specparam { declared, .. } => {
                crate::elab::plan::specparam_order_error(&name, declared, loc(self.file, at))
            }
            Declaration::NoValue(error) => Some(error),
            _ => None,
        }
    }

    fn constant_name(&self, name: &str) -> ConstantName {
        match self.scopes.declaration(self.id, &simple_name(name)) {
            Some((
                _,
                Declaration::Parameter(_)
                | Declaration::DefiningParameter
                | Declaration::Index(_)
                | Declaration::LoweredConstant { .. },
            )) => ConstantName::ConstantOrType,
            Some((_, Declaration::Specparam { .. })) if self.scopes.allow_specparam_values => {
                ConstantName::ConstantOrType
            }
            Some((_, Declaration::Specparam { .. })) => ConstantName::Specparam,
            Some((_, Declaration::Object { .. } | Declaration::LoweredVariable(_))) => {
                ConstantName::Variable
            }
            _ => ConstantName::Other,
        }
    }

    /// The first name of a path tells a hierarchical name from a member
    /// select (IEEE 1800-2017 §23.7), as `eval::joined_name` reads it in an
    /// operand: a name that is no value of the scope, an instance or a
    /// block, or one the scope does not know, is read through the hierarchy.
    fn is_hierarchical_receiver(&self, name: &str) -> bool {
        self.scopes
            .declaration(self.id, &simple_name(name))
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
        let [name] = path else {
            return None;
        };
        let name = simple_name(name);
        let (id, declared) = self.scopes.declaration(self.id, &name)?;
        let site = self
            .evaluation
            .lookup_site
            .borrow()
            .as_ref()
            .map(|site| site.name.clone());
        let scopes = Scopes {
            read_at: site.as_ref().or(self.scopes.read_at),
            ..self.scopes
        };
        let binding = match declared {
            Declaration::Index(value) => index_binding(value),
            Declaration::Parameter(index) => scopes.parameter(id, index),
            Declaration::Specparam { index, .. } => scopes.specparam(id, index),
            Declaration::Function { function, .. } => Some(Binding::Function(function)),
            Declaration::LoweredVariable(ty) => Some(Binding::variable(ty)),
            Declaration::LoweredConstant { ty, value } => match value {
                Value::Type(ty) => Some(Binding::Type(data_type(&ty))),
                value => typed_value(&value).map(|value| Binding::constant(ty, value)),
            },
            Declaration::Object { base, declarator } => {
                let ty = self.object_type(id, name, &base, &declarator);
                Some(Binding::variable(ty))
            }
            Declaration::DefiningParameter | Declaration::NoValue(_) => {
                Some(Binding::variable(DataType::Error))
            }
            // A declaration outside the value/type namespace has no binding.
            // No diagnostic has been reported for this use yet, so leave the
            // lookup site undiagnosed even when only its type is needed.
            Declaration::Nonconstant | Declaration::Other => return None,
        };
        if binding.is_none() {
            if let Some(site) = self.evaluation.lookup_site.borrow_mut().as_mut() {
                site.diagnosed = true;
            }
        }
        binding
    }

    fn function(&self, path: &[&str]) -> Option<ast::FunctionDecl> {
        let [name] = path else {
            return None;
        };
        match self.scopes.declaration(self.id, &simple_name(name))? {
            (_, Declaration::Function { function, .. }) => Some(function),
            _ => None,
        }
    }

    fn declaring_scope(&self) -> Option<&dyn Resolver> {
        self.declared_in.map(|scope| scope as &dyn Resolver)
    }

    fn enter_constant_function(&self, function: &ast::FunctionDecl) -> Result<(), &'static str> {
        if function.name().is_some_and(|name| {
            matches!(
                self.scopes.declaration(self.id, &simple_name(name)),
                Some((
                    _,
                    Declaration::Function {
                        in_generate: true,
                        ..
                    }
                ))
            )
        }) {
            return Err(GENERATED_FUNCTION);
        }
        self.evaluation
            .ran
            .borrow_mut()
            .insert(loc(self.file, function.syntax().text_range()));
        Ok(())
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

/// The type a parameter took in the instance, as typing reads it.
fn parameter_type(value: &Value, ty: &ResolvedType) -> Option<DataType> {
    Some(match ty {
        ResolvedType::Integral {
            sign,
            range,
            element,
            ..
        } => DataType::Vector(VectorType {
            element: element_of(*element),
            sign: *sign,
            dims: range
                .iter()
                .map(|&(left, right)| Range::new(left, right))
                .collect(),
        }),
        ResolvedType::Signing(sign) => match value {
            Value::Int(bits, _) => DataType::vector(bits.width(), *sign),
            _ => return None,
        },
        ResolvedType::Real => DataType::real(),
        ResolvedType::String => DataType::String,
        ResolvedType::Array {
            left,
            right,
            element,
        } => {
            let Value::Array { elements, .. } = value else {
                return None;
            };
            DataType::Array(ArrayType {
                element: Box::new(parameter_type(elements.first()?, element)?),
                dims: vec![ArrayDimension::Fixed(Range::new(*left, *right))],
            })
        }
        ResolvedType::Inferred { two_state } => match value {
            Value::Int(bits, sign) => DataType::vector_of(bits.width(), *sign, *two_state),
            Value::Real(_) => DataType::real(),
            Value::Str(_) => DataType::String,
            Value::Array { .. } | Value::Type(_) | Value::Error => return None,
        },
        ResolvedType::Type | ResolvedType::Error => return None,
    })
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
            let construct = scope
                .lexical_parent()
                .and(scope.node.as_ref())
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
            .filter_map(|p| Some((p.name.as_str(), p.binding()?)))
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
        Typed::Assoc(_) => Err("an associative array a constant function gave"),
    }
}

/// Look at item types before comparing a generate case. Only the value pass
/// reports an unread item, and only if the first-match search reaches it.
pub(super) fn has_real_case_item(cx: &mut Context<'_>, generate: &ast::GenerateCase) -> bool {
    let builder = RefCell::new(&mut *cx.builder);
    let scopes = Scopes {
        plan: cx.design,
        building: Some(&builder),
        site_declaration: &|_| None,
        reference: None,
        allow_specparam_values: cx.in_specparam,
        read_at: None,
    };
    scopes.with_evaluator(
        cx.scope,
        &Evaluation::default(),
        &mut Diagnostics::new(),
        |evaluator| {
            generate
                .arms()
                .filter_map(ast::CaseItem::cast)
                .flat_map(|arm| arm.patterns())
                .any(
                    |item| match ast::Number::cast(super::eval::unwrapped(&item)) {
                        Some(number) => number.is_real(),
                        None => evaluator.type_of(&item).is_real(),
                    },
                )
        },
    )
}

/// The width of the type of the operand of `$bits` in the scopes being
/// built, when the operand names a specparam, a net or a variable.
pub(super) fn operand_bits(
    cx: &mut Context<'_>,
    node: &SyntaxNode,
) -> Option<Result<u32, iapyx_syntax::Diagnostic>> {
    let builder = RefCell::new(&mut *cx.builder);
    bits(
        Scopes {
            plan: cx.design,
            building: Some(&builder),
            site_declaration: &|_| None,
            reference: None,
            allow_specparam_values: cx.in_specparam,
            read_at: None,
        },
        cx.scope,
        node,
        |diagnostic| builder.borrow_mut().diagnostics.push(diagnostic),
    )
}

/// [`operand_bits`] in a finished plan.
pub(in crate::elab) fn operand_bits_resolved(
    plan: &Plan,
    scope: ScopeId,
    node: &SyntaxNode,
    reference: Option<Loc>,
    site_declaration: &dyn Fn(&str) -> Option<Declaration>,
    allow_specparam_values: bool,
    report: impl FnMut(Diagnostic),
) -> Option<Result<u32, iapyx_syntax::Diagnostic>> {
    bits(
        Scopes {
            plan,
            building: None,
            site_declaration,
            reference,
            allow_specparam_values,
            read_at: None,
        },
        scope,
        node,
        report,
    )
}

/// The width of the type of a `$bits` operand that names a declaration
/// whose value a constant expression does not read and whose type the
/// typing layer resolves: a specparam, a net or a variable (IEEE 1800-2017
/// §11.2.1, §20.6.2). `None` for an operand that names none of them, which
/// the constant evaluator reads by value.
fn bits(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    report: impl FnMut(Diagnostic),
) -> Option<Result<u32, iapyx_syntax::Diagnostic>> {
    let mut names = std::iter::once(node.clone())
        .chain(node.descendants())
        .filter(|path| path.kind() == PATH_EXPR)
        .filter_map(|path| {
            let mut names = path.child_nodes(PATH_NAME);
            let name = names.next()?;
            names
                .next()
                .is_none()
                .then(|| name.first_token_text().map(simple_name))
                .flatten()
        });
    if !names.any(|name| {
        scopes.declaration(id, &name).is_some_and(|(_, declared)| {
            matches!(
                declared,
                Declaration::Specparam { .. }
                    | Declaration::Object { .. }
                    | Declaration::LoweredVariable(_)
            )
        })
    }) {
        return None;
    }
    let mut diagnostics = Diagnostics::new();
    let evaluation = Evaluation::default();
    let ty = scopes.with_evaluator(id, &evaluation, &mut diagnostics, |evaluator| {
        evaluator.type_of(node)
    });
    evaluation.take_literal_diagnostics().for_each(report);
    if let Some(error) = diagnostics.errors().first() {
        return Some(Err(error.clone()));
    }
    Some(crate::typing::bits_of(&ty).ok_or_else(|| {
        iapyx_syntax::Diagnostic::error(
            node.text_range(),
            "`$bits` requires a fixed-size bit-stream type at elaboration",
        )
    }))
}

impl<'a, 'b> Scopes<'a, 'b> {
    /// The scope `id` on its own, for a reader that asks what a name
    /// denotes without evaluating an expression: no function is called from
    /// it, so no declaring scope and no scale of time are bound.
    fn alone<'e>(self, id: ScopeId, evaluation: &'e Evaluation) -> ScopeView<'e, 'b>
    where
        'a: 'e,
    {
        ScopeView {
            scopes: self,
            id,
            file: self.with_scope(id, |scope| scope.file),
            time_scale: TimeScale::DEFAULT,
            evaluation,
            declared_in: None,
        }
    }
}

/// A name as the typing layer's evaluator read it in a scope of the
/// hierarchy: the constant it denotes and its type, with the diagnostics of
/// the read. A name that denotes no value gives `Value::Error`.
pub(in crate::elab) struct Named {
    pub value: Value,
    pub ty: DataType,
    pub diagnostics: Vec<Diagnostic>,
    /// The functions the read checked, as the declared type of a net or a
    /// variable calls one in its bounds.
    pub ran: HashSet<Loc>,
}

impl Named {
    /// The constant the name denotes, as a constant expression holds it;
    /// `None` when it denotes no value.
    pub(in crate::elab) fn constant(&self) -> Option<super::super::eval::Constant> {
        (!matches!(self.value, Value::Error))
            .then(|| super::super::eval::Constant::of_type(&self.ty, self.value.clone()))
    }
}

/// The first name of a path, as a simple identifier.
fn first_name(path: &SyntaxNode) -> Option<String> {
    let name = path.child_nodes(PATH_NAME).next()?;
    Some(simple_name(name.first_token_text()?))
}

impl Scopes<'_, '_> {
    /// The data type a name denotes, as elaboration holds it: what the type
    /// parameter or the lowered constant it names resolved to.
    fn named_type(&self, declared: Option<(ScopeId, &Declaration)>) -> Option<Value> {
        let (id, declared) = declared?;
        match declared {
            Declaration::Parameter(index) => self.parameter_value(id, *index),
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
            Some((scope, Declaration::Parameter(index))) => self.parameter(scope, *index).is_none(),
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

/// Reads the name a path starts with through the typing layer's evaluator:
/// the constant it denotes in the scope `id` and its type. The read stops
/// before `before`, a select of the path or the name a method call writes
/// after its receiver.
fn read_name(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    path: &SyntaxNode,
    before: Option<&SyntaxNode>,
) -> Named {
    let file = scopes.with_scope(id, |scope| scope.file);
    let name = first_name(path);
    let declared = name
        .as_deref()
        .and_then(|name| scopes.declaration(id, name));
    let evaluation = Evaluation::default();
    let mut diagnostics = Diagnostics::new();
    let evaluated = scopes.with_evaluator(id, &evaluation, &mut diagnostics, |evaluator| {
        evaluator.path_name(path, before)
    });
    let mut reported = reports(file, &evaluation, &diagnostics);
    let value = if evaluated.is_type {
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
        if let Some((_, Declaration::Nonconstant | Declaration::Other)) = declared {
            // An instance, a generate block, an event or a genvar outside
            // its loop is no value to read at all. The resolver leaves it
            // without a binding; report what a read of its value requires.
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
        } else if scopes.names_no_value(declared.as_ref().map(|(id, declared)| (*id, declared))) {
            reported.retain(|diagnostic| diagnostic.code == Code::Unsupported);
        }
    }
    Named {
        value,
        ty: evaluated.ty,
        diagnostics: reported,
        ran: evaluation.ran.into_inner(),
    }
}

/// The name a path starts with, read in the scopes being built, with its
/// diagnostics and the functions it checked recorded in the builder.
pub(super) fn name(cx: &mut Context<'_>, path: &SyntaxNode, before: Option<&SyntaxNode>) -> Named {
    let builder = RefCell::new(&mut *cx.builder);
    let named = read_name(
        Scopes {
            plan: cx.design,
            building: Some(&builder),
            site_declaration: &|_| None,
            reference: None,
            allow_specparam_values: cx.in_specparam,
            read_at: Some(path),
        },
        cx.scope,
        path,
        before,
    );
    let builder = builder.into_inner();
    let mut diagnostics = named.diagnostics.clone();
    builder.diagnostics.append(&mut diagnostics);
    builder.ran.extend(named.ran.iter().cloned());
    named
}

/// [`name`] in a finished plan. `reference` is where the name stands, where
/// source order binds; `site_declaration` answers for the blocks around it;
/// and a specparam gives its value only where `in_specparam` is set, as a
/// `$display` probe reads them.
pub(in crate::elab) fn name_resolved(
    plan: &Plan,
    scope: ScopeId,
    path: &SyntaxNode,
    before: Option<&SyntaxNode>,
    reference: Option<Loc>,
    site_declaration: &dyn Fn(&str) -> Option<Declaration>,
    in_specparam: bool,
) -> Named {
    read_name(
        Scopes {
            plan,
            building: None,
            site_declaration,
            reference,
            allow_specparam_values: in_specparam,
            read_at: Some(path),
        },
        scope,
        path,
        before,
    )
}

/// The value a name denotes in the scopes being built, by the resolver
/// alone ([`Scopes::resolve`]): for the data type a type parameter names
/// (IEEE 1800 §6.20.3) and for the type a cast names (§6.24.1).
pub(super) fn lookup(cx: &mut Context<'_>, name: &str) -> Option<Value> {
    let builder = RefCell::new(&mut *cx.builder);
    let evaluation = Evaluation::default();
    let value = Scopes {
        plan: cx.design,
        building: Some(&builder),
        site_declaration: &|_| None,
        reference: None,
        allow_specparam_values: cx.in_specparam,
        read_at: None,
    }
    .resolve(cx.scope, name, &evaluation);
    builder.into_inner().ran.extend(evaluation.ran.into_inner());
    value
}

/// [`lookup`] in a finished plan, with the arguments of [`name_resolved`] and
/// `report` for each function the read checked.
pub(in crate::elab) fn lookup_resolved(
    plan: &Plan,
    scope: ScopeId,
    name: &str,
    reference: Option<Loc>,
    site_declaration: &dyn Fn(&str) -> Option<Declaration>,
    in_specparam: bool,
    report: impl FnMut(Loc),
) -> Option<Value> {
    let evaluation = Evaluation::default();
    let value = Scopes {
        plan,
        building: None,
        site_declaration,
        reference,
        allow_specparam_values: in_specparam,
        read_at: None,
    }
    .resolve(scope, name, &evaluation);
    evaluation.ran.into_inner().into_iter().for_each(report);
    value
}

/// A conditional expression read through the typing layer's evaluator, with
/// any diagnostics and the declarations it checked.
pub(in crate::elab) struct ConditionalResult {
    pub read: Conditional,
    pub diagnostics: Vec<Diagnostic>,
    pub ran: HashSet<Loc>,
}

/// [`read_conditional`] in the scopes being built, its diagnostics and the
/// declarations it checked recorded in the builder.
pub(super) fn conditional(
    cx: &mut Context<'_>,
    node: &SyntaxNode,
    read: ConditionalRead,
) -> Conditional {
    let builder = RefCell::new(&mut *cx.builder);
    let scopes = Scopes {
        plan: cx.design,
        building: Some(&builder),
        site_declaration: &|_| None,
        reference: None,
        allow_specparam_values: cx.in_specparam,
        read_at: Some(node),
    };
    let result = read_conditional(scopes, cx.scope, node, read);
    let builder = builder.into_inner();
    builder.diagnostics.extend(result.diagnostics);
    builder.ran.extend(result.ran);
    result.read
}

/// [`read_conditional`] in a finished plan.
pub(in crate::elab) fn conditional_resolved(
    plan: &Plan,
    scope: ScopeId,
    node: &SyntaxNode,
    read: ConditionalRead,
    site: Site<'_>,
) -> ConditionalResult {
    read_conditional(Scopes::resolved(plan, &site), scope, node, read)
}

/// `c ? a : b`, read through the typing layer's evaluator with the resolver
/// over the elaboration scope (IEEE 1364-2005 §5.1.9; IEEE 1800-2017
/// §11.4.11): its type, with each arm typed and none run, or its value in
/// the context asked for.
fn read_conditional(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    read: ConditionalRead,
) -> ConditionalResult {
    let file = scopes.with_scope(id, |scope| scope.file);
    let location = loc(file, node.text_range());
    let evaluation = Evaluation::default();
    let mut diagnostics = Diagnostics::new();
    let evaluated = scopes.with_evaluator(id, &evaluation, &mut diagnostics, |evaluator| {
        read.evaluate(evaluator, node)
    });
    let mut reported = reports(file, &evaluation, &diagnostics);
    let operand_two_state = evaluated.operand_two_state();
    let (ty, value) = (evaluated.ty, evaluated.value);
    // A value beside a report stands for nothing: its diagnostic says why.
    let value = if diagnostics.has_errors() {
        None
    } else {
        value.map(|value| {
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
    };
    ConditionalResult {
        read: Conditional {
            ty,
            value,
            operand_two_state,
        },
        diagnostics: reported,
        ran: evaluation.ran.into_inner(),
    }
}

/// A unary or a binary operator read through the typing layer's evaluator
/// in the scopes being built, its diagnostics and the declarations it
/// checked recorded in the builder.
pub(super) fn operator(
    cx: &mut Context<'_>,
    node: &SyntaxNode,
    read: OperatorRead,
) -> super::TypedExpression {
    let builder = RefCell::new(&mut *cx.builder);
    let scopes = Scopes {
        plan: cx.design,
        building: Some(&builder),
        site_declaration: &|_| None,
        reference: None,
        allow_specparam_values: cx.in_specparam,
        read_at: Some(node),
    };
    let result = read_operator(scopes, cx.scope, node, read);
    let builder = builder.into_inner();
    builder.diagnostics.extend(result.diagnostics);
    builder.ran.extend(result.ran);
    super::TypedExpression {
        value: result.value,
        two_state: result.two_state,
    }
}

/// [`operator`] in a finished plan, where the operator stands in `site`.
pub(in crate::elab) fn operator_resolved(
    plan: &Plan,
    scope: ScopeId,
    node: &SyntaxNode,
    read: OperatorRead,
    site: Site<'_>,
) -> ExpressionResult {
    read_operator(Scopes::resolved(plan, &site), scope, node, read)
}

/// A unary or a binary operator, `node`, read whole by the typing layer's
/// evaluator over the scope `id` (IEEE 1364-2005 §5.1; IEEE 1800-2017 §11.4.2
/// to §11.4.10), with the resolver over the elaboration scope: each operand
/// of it, in the context `read` asks for. Its value, whether a two-state type
/// gives the operator, its diagnostics and the declarations it checked.
fn read_operator(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    read: OperatorRead,
) -> ExpressionResult {
    let file = scopes.with_scope(id, |scope| scope.file);
    let location = loc(file, node.text_range());
    let evaluation = Evaluation::default();
    let mut diagnostics = Diagnostics::new();
    let evaluated = scopes.with_evaluator(id, &evaluation, &mut diagnostics, |evaluator| {
        read.evaluate(evaluator, node)
    });
    let mut reported = reports(file, &evaluation, &diagnostics);
    let ty = evaluated.ty;
    let read_value = match read {
        // An operator no value is asked for gives the initial value of its type.
        OperatorRead::Type => Typed::initial(&ty),
        OperatorRead::Value { .. } => evaluated.value,
    };
    // A value beside a report stands for nothing: its diagnostic says why.
    let value = if ty == DataType::Error || diagnostics.has_errors() {
        Value::Error
    } else {
        match read_value.map(|value| value_of(&ty, value)) {
            Some(Ok(value)) => value,
            Some(Err(what)) => {
                reported.push(
                    Diagnostic::error(
                        Code::Unsupported,
                        location,
                        format!("not supported yet in a constant expression: {what}"),
                    )
                    .in_section(Section::Typing),
                );
                Value::Error
            }
            None => Value::Error,
        }
    };
    ExpressionResult {
        value,
        two_state: ty.is_integral() && ty.is_two_state(),
        diagnostics: reported,
        ran: evaluation.ran.into_inner(),
    }
}

/// The value of a call of a constant function, a string method or a string
/// index, with any diagnostics, the declarations it checked, and whether
/// the result type is two-state. A conditional read uses [`ConditionalResult`]
/// to carry the full type for context sizing and dimension queries.
pub(in crate::elab) struct CallResult {
    pub value: Value,
    pub two_state: Option<bool>,
    /// The fixed dimensions of the declared return type of a call.
    pub dimensions: Option<super::super::eval::Dimensions>,
    pub diagnostics: Vec<Diagnostic>,
    pub ran: HashSet<Loc>,
}

/// [`run`] in the scopes being built: the value of the call and whether the
/// function's return type is two-state, with its diagnostics and the
/// declarations it checked recorded in the builder.
pub(super) fn call(
    cx: &mut Context<'_>,
    node: &SyntaxNode,
    call: &ast::Call,
    name: &str,
    want_value: bool,
) -> super::Called {
    let builder = RefCell::new(&mut *cx.builder);
    let scopes = Scopes {
        plan: cx.design,
        building: Some(&builder),
        site_declaration: &|_| None,
        reference: None,
        allow_specparam_values: cx.in_specparam,
        read_at: None,
    };
    let result = run(scopes, cx.scope, node, call, name, want_value);
    let builder = builder.into_inner();
    builder.diagnostics.extend(result.diagnostics);
    builder.ran.extend(result.ran);
    super::Called {
        value: result.value,
        two_state: result.two_state,
        dimensions: result.dimensions,
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::elab) fn call_resolved(
    plan: &Plan,
    scope: ScopeId,
    call: &ast::Call,
    name: &str,
    want_value: bool,
    reference: Option<Loc>,
    site_declaration: &dyn Fn(&str) -> Option<Declaration>,
    allow_specparam_values: bool,
) -> CallResult {
    run(
        Scopes {
            plan,
            building: None,
            site_declaration,
            reference,
            allow_specparam_values,
            read_at: None,
        },
        scope,
        call.syntax(),
        call,
        name,
        want_value,
    )
}

/// The diagnostics of one read through the typing layer, as elaboration
/// reports them: an error of the language under `Code::Parameter`, an
/// escape a string literal writes that no standard defines under
/// `Code::Literal`, and a construct iapyx does not read yet under
/// `Code::Unsupported`.
fn reports(file: usize, evaluation: &Evaluation, diagnostics: &Diagnostics) -> Vec<Diagnostic> {
    let mut reported: Vec<_> = diagnostics
        .errors()
        .iter()
        .map(|diagnostic| {
            Diagnostic::error(
                Code::Parameter,
                loc(file, diagnostic.range),
                diagnostic.message.clone(),
            )
        })
        .collect();
    reported.extend(evaluation.take_literal_diagnostics());
    reported.extend(
        diagnostics
            .unsupported_constructs()
            .iter()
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

/// A literal read through the typing layer's evaluator in a scope of the
/// hierarchy: its value, and the diagnostics of the read.
pub(in crate::elab) struct LiteralResult {
    pub value: Value,
    pub diagnostics: Vec<Diagnostic>,
}

/// A number literal's node or a string literal's token in the scopes being
/// built, read as [`read_literal`] reads one, with its diagnostics recorded
/// in the builder.
pub(super) fn evaluate_literal(
    cx: &mut Context<'_>,
    node: &SyntaxNode,
    string: Option<&SyntaxToken>,
    target: Option<&DataType>,
) -> Value {
    let builder = RefCell::new(&mut *cx.builder);
    let result = read_literal(
        Scopes {
            plan: cx.design,
            building: Some(&builder),
            site_declaration: &|_| None,
            reference: None,
            allow_specparam_values: cx.in_specparam,
            read_at: None,
        },
        cx.scope,
        node,
        string,
        target,
    );
    builder.into_inner().diagnostics.extend(result.diagnostics);
    result.value
}

/// [`evaluate_literal`] in a finished plan.
pub(in crate::elab) fn evaluate_literal_resolved(
    plan: &Plan,
    scope: ScopeId,
    node: &SyntaxNode,
    string: Option<&SyntaxToken>,
    target: Option<&DataType>,
) -> LiteralResult {
    read_literal(
        Scopes {
            plan,
            building: None,
            site_declaration: &|_| None,
            reference: None,
            allow_specparam_values: false,
            read_at: None,
        },
        scope,
        node,
        string,
        target,
    )
}

/// Read a literal with the typing evaluator configured for its scope.
pub(in crate::elab::plan) fn literal_value(
    evaluator: &mut Evaluator<'_>,
    node: &SyntaxNode,
    string: Option<&SyntaxToken>,
    target: Option<&DataType>,
) -> Option<Value> {
    let value = match string {
        Some(token) => evaluator.evaluate_token(token, target),
        None => evaluator.evaluate(node, target),
    }?;
    match value {
        Typed::Int(bits, sign) => Some(Value::Int(bits, sign)),
        Typed::Real(real) => Some(Value::Real(real)),
        Typed::Str(bytes) => Some(Value::Str(bytes)),
        Typed::Array(_) | Typed::Struct(_) | Typed::Assoc(_) => {
            unreachable!("a literal is no aggregate")
        }
    }
}

/// A literal of the number, string and unbased family, read by the typing
/// layer's evaluator over the scope `id`: the one reader of a literal
/// (IEEE 1364-2005 §2.5, §2.6; IEEE 1800-2017 §5.7, §5.8, §5.9). With a
/// `target`, the literal is converted to it as an assignment converts a
/// value: an unbased literal takes the target's width (§5.7.1), and a string
/// literal is the string it writes. A time literal is scaled to the module's
/// scale of time (§5.8). An escape a string literal writes that neither
/// standard defines is reported once an occurrence (IEEE 1364-2005 §2.6.1;
/// IEEE 1800-2017 §5.9.2).
fn read_literal(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    string: Option<&SyntaxToken>,
    target: Option<&DataType>,
) -> LiteralResult {
    let file = scopes.with_scope(id, |scope| scope.file);
    let evaluation = Evaluation::default();
    let mut diagnostics = Diagnostics::new();
    let read = scopes.with_evaluator(id, &evaluation, &mut diagnostics, |evaluator| {
        literal_value(evaluator, node, string, target)
    });
    let mut reported = reports(file, &evaluation, &diagnostics);
    if read.is_none() && reported.is_empty() {
        let range = string.map_or_else(|| node.text_range(), SyntaxToken::text_range);
        reported.push(Diagnostic::error(
            Code::Parameter,
            loc(file, range),
            "the literal cannot be read in a constant expression".to_owned(),
        ));
    }
    LiteralResult {
        value: read.unwrap_or(Value::Error),
        diagnostics: reported,
    }
}

/// An expression read through the typing layer over the elaboration scope:
/// its value, whether a two-state type gives the expression, or the target
/// it was read in, and its diagnostics and the declarations it checked.
pub(in crate::elab) struct ExpressionResult {
    pub value: Value,
    pub two_state: bool,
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
    pub declaration: &'a dyn Fn(&str) -> Option<Declaration>,
}

impl<'a, 'b> Scopes<'a, 'b> {
    /// The scopes of a finished plan, as a constant expression stands in
    /// `site`.
    fn resolved(plan: &'a Plan, site: &Site<'a>) -> Self {
        Self {
            plan,
            building: None,
            site_declaration: site.declaration,
            reference: site.reference,
            allow_specparam_values: site.in_specparam,
            read_at: None,
        }
    }
}

/// A delegated constant expression in the scope being built.
pub(super) fn expression(
    cx: &mut Context<'_>,
    node: &SyntaxNode,
    target: Option<&DataType>,
    want_value: bool,
) -> Option<super::TypedExpression> {
    let builder = RefCell::new(&mut *cx.builder);
    let scopes = Scopes {
        plan: cx.design,
        building: Some(&builder),
        site_declaration: &|_| None,
        reference: None,
        allow_specparam_values: cx.in_specparam,
        read_at: None,
    };
    let result = read(scopes, cx.scope, node, target, want_value)?;
    let builder = builder.into_inner();
    builder.diagnostics.extend(result.diagnostics);
    builder.ran.extend(result.ran);
    Some(super::TypedExpression {
        value: result.value,
        two_state: result.two_state,
    })
}

/// [`expression`] in a finished plan, where the expression stands in
/// `site`: a specparam gives its value only where `in_specparam` is set.
pub(in crate::elab) fn expression_resolved(
    plan: &Plan,
    scope: ScopeId,
    node: &SyntaxNode,
    target: Option<&DataType>,
    want_value: bool,
    site: Site<'_>,
) -> Option<ExpressionResult> {
    read(
        Scopes::resolved(plan, &site),
        scope,
        node,
        target,
        want_value,
    )
}

fn array_query_call(node: &SyntaxNode) -> Option<ast::Call> {
    let call = ast::Call::cast(node.clone())?;
    let callee = call.callee()?;
    let name = callee.name()?.strip_prefix('$')?;
    (callee.is_system() && is_array_query(name)).then_some(call)
}

/// A delegated constant expression evaluated by the typing layer over the scope `id`.
/// With a `target`, the type of the parameter the expression initializes,
/// the value is converted to it as an assignment
/// converts it (§6.20.2), and a string it cannot take is an error there.
/// Without one, the type of the expression is read first, without its
/// value: a parameter with no written type takes that type from the
/// expression (§6.20.2), where the state its evaluation gives it is
/// another. Where `want_value` is clear, the expression stands in a branch
/// a known condition leaves (§11.4.11): it is typed and not evaluated, the
/// constant functions it calls are checked without running, it gives the
/// initial value of its type, and that walk's reports are kept. Otherwise a
/// second walk reads the value; it reports what the first did again, so the
/// first walk's reports are not kept.
fn read(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    target: Option<&DataType>,
    want_value: bool,
) -> Option<ExpressionResult> {
    if let Some(call) = array_query_call(node) {
        // Leave the other array queries to the existing elaboration reader.
        // The typing evaluator can read the type of a net or a variable
        // without requiring a value for the name.
        let expression = call.args()?.args().next()?.expr()?;
        let operand = expression.node()?;
        let names_object = std::iter::once(operand.clone())
            .chain(operand.descendants())
            .filter(|path| path.kind() == PATH_EXPR)
            .filter_map(|path| first_name(&path))
            .any(|name| {
                matches!(
                    scopes.declaration(id, &name),
                    Some((
                        _,
                        Declaration::Object { .. } | Declaration::LoweredVariable(_)
                    ))
                )
            });
        if !names_object {
            return None;
        }
    }
    let file = scopes.with_scope(id, |scope| scope.file);
    let location = loc(file, node.text_range());
    let evaluation = Evaluation::default();
    let evaluate = |diagnostics: &mut Diagnostics, target: Option<&DataType>| {
        scopes.with_evaluator(id, &evaluation, diagnostics, |evaluator| {
            let value = match target {
                Some(_) => evaluator.evaluate(node, target),
                None => evaluator.evaluate_with_type(node, true).value,
            };
            if value.is_some() && !evaluator.check_constant_expression(node) {
                return None;
            }
            value
        })
    };
    let mut diagnostics = Diagnostics::new();
    let (ty, value) = match target {
        // The value stands in the type of the target.
        Some(target) => (target.clone(), evaluate(&mut diagnostics, Some(target))),
        None if !want_value => {
            let ty = scopes.with_evaluator(id, &evaluation, &mut diagnostics, |evaluator| {
                evaluator.type_of_untaken(node).ty
            });
            let value = Typed::initial(&ty);
            (ty, value)
        }
        None => {
            let ty = scopes.with_evaluator(id, &evaluation, &mut Diagnostics::new(), |evaluator| {
                evaluator.type_of(node)
            });
            (ty, evaluate(&mut diagnostics, None))
        }
    };
    let mut reported = reports(file, &evaluation, &diagnostics);
    let value = match value {
        Some(value) => value_of(&ty, value).unwrap_or_else(|what| {
            reported.push(
                Diagnostic::error(
                    Code::Unsupported,
                    location,
                    format!("not supported yet in a constant expression: {what}"),
                )
                .in_section(Section::Typing),
            );
            Value::Error
        }),
        None => {
            if !diagnostics.has_errors() {
                reported.push(Diagnostic::error(
                    Code::Parameter,
                    location,
                    format!("`{}` gave no value", node.text()),
                ));
            }
            Value::Error
        }
    };
    Some(ExpressionResult {
        value,
        two_state: ty.is_integral() && ty.is_two_state(),
        diagnostics: reported,
        ran: evaluation.ran.into_inner(),
    })
}

/// A select of a named constant, read in the scopes being built through the
/// typing layer: what the constant evaluator asks of the scope
/// (`Constants::selection`). The diagnostics and the functions it checked
/// are the caller's to record.
pub(super) fn selection(
    cx: &mut Context<'_>,
    select: &SyntaxNode,
    path: &SyntaxNode,
    want_value: bool,
) -> ExpressionResult {
    let builder = RefCell::new(&mut *cx.builder);
    let scopes = Scopes {
        plan: cx.design,
        building: Some(&builder),
        site_declaration: &|_| None,
        reference: None,
        allow_specparam_values: cx.in_specparam,
        read_at: None,
    };
    read_selection(scopes, cx.scope, select, path, want_value)
}

/// [`selection`] in a finished plan, where the select stands in `site`.
pub(in crate::elab) fn selection_resolved(
    plan: &Plan,
    scope: ScopeId,
    select: &SyntaxNode,
    path: &SyntaxNode,
    want_value: bool,
    site: Site<'_>,
) -> ExpressionResult {
    read_selection(
        Scopes::resolved(plan, &site),
        scope,
        select,
        path,
        want_value,
    )
}

/// Reads the select `select` of the path `path` by the typing layer's
/// evaluator over the scope `id` (IEEE 1364-2005 §5.2; IEEE 1800-2017
/// §11.5.1). The path is read whole: the [`Resolver`] resolves its name and
/// the evaluator applies each select of it.
fn read_selection(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    select: &SyntaxNode,
    path: &SyntaxNode,
    want_value: bool,
) -> ExpressionResult {
    let file = scopes.with_scope(id, |scope| scope.file);
    let evaluation = Evaluation::default();
    let mut diagnostics = Diagnostics::new();
    let evaluated = scopes.with_evaluator(id, &evaluation, &mut diagnostics, |evaluator| {
        evaluator.constant_selection(path, want_value)
    });
    let mut reported = reports(file, &evaluation, &diagnostics);
    let value = if evaluated.ty == DataType::Error {
        Value::Error
    } else {
        match evaluated.value.map(|value| value_of(&evaluated.ty, value)) {
            Some(Ok(value)) => value,
            Some(Err(what)) => {
                reported.push(
                    Diagnostic::error(
                        Code::Unsupported,
                        loc(file, select.text_range()),
                        format!("not supported yet in a constant expression: {what}"),
                    )
                    .in_section(Section::Typing),
                );
                Value::Error
            }
            // A value the evaluator gave none of is a type, which it reported.
            None => Value::Error,
        }
    };
    ExpressionResult {
        two_state: !matches!(value, Value::Error)
            && evaluated.ty.is_integral()
            && evaluated.ty.is_two_state(),
        value,
        diagnostics: reported,
        ran: evaluation.ran.into_inner(),
    }
}

fn run(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    call: &ast::Call,
    name: &str,
    want_value: bool,
) -> CallResult {
    let name = simple_name(name);
    let file = scopes.with_scope(id, |scope| scope.file);
    let location = loc(file, node.text_range());
    let error = |message| CallResult {
        value: Value::Error,
        two_state: None,
        dimensions: None,
        diagnostics: vec![Diagnostic::error(Code::Parameter, location, message)],
        ran: HashSet::new(),
    };
    let function = match scopes.declaration(id, &name) {
        Some((
            _,
            Declaration::Function {
                function,
                in_generate: false,
            },
        )) => function,
        Some((
            _,
            Declaration::Function {
                in_generate: true, ..
            },
        )) => {
            return error("a constant function may not be declared inside a generate block (IEEE 1800 §13.4.3)".to_owned());
        }
        Some(_) => {
            return error(format!(
                "`{name}` names a declaration that is not a function"
            ))
        }
        None => {
            return error(format!(
                "`{name}` does not name a function declared in this scope"
            ))
        }
    };
    read_call(
        scopes,
        id,
        node,
        want_value,
        &format!("the call of `{name}`"),
        |evaluator| {
            if want_value {
                evaluator.call_function(call, &function, true)
            } else {
                evaluator.type_of_untaken(call.syntax())
            }
        },
    )
}

/// What the typing evaluator reads of the expression `node` in the scope
/// `id`: its value in the words of elaboration, with the state of its type
/// where it is read; the diagnostics it reported, an error under the
/// parameters and an unread construct in the words of elaboration; and the
/// constant functions it ran. An arm a conditional does not take takes the
/// initial value of the type for the shape of the result. `subject` names
/// the expression in the report of one that gives no value and reports
/// nothing.
fn read_call(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    want_value: bool,
    subject: &str,
    evaluate: impl FnOnce(&mut Evaluator<'_>) -> Evaluated,
) -> CallResult {
    let file = scopes.with_scope(id, |scope| scope.file);
    let location = loc(file, node.text_range());
    let evaluation = Evaluation::default();
    let mut diagnostics = Diagnostics::new();
    let evaluated = scopes.with_evaluator(id, &evaluation, &mut diagnostics, evaluate);
    let mut reported = reports(file, &evaluation, &diagnostics);
    // Preparation needs the shape of the result for an untaken arm. The
    // default of its type supplies that shape without reading a value.
    let value = if want_value || diagnostics.has_errors() {
        evaluated.value
    } else {
        Typed::initial(&evaluated.ty)
    };
    let two_state = value
        .as_ref()
        .map(|_| evaluated.ty.is_integral() && evaluated.ty.is_two_state());
    let value = match value {
        Some(value) => value_of(&evaluated.ty, value).unwrap_or_else(|kind| {
            reported.push(
                Diagnostic::error(
                    Code::Unsupported,
                    location,
                    format!("not supported yet in a constant expression: {kind}"),
                )
                .in_section(Section::Typing),
            );
            Value::Error
        }),
        None => {
            if !diagnostics.has_errors() {
                reported.push(Diagnostic::error(
                    Code::Parameter,
                    location,
                    format!("{subject} gave no value"),
                ));
            }
            Value::Error
        }
    };
    let dimensions = crate::typing::system::fixed_dimensions(&evaluated.ty)
        .filter(|_| !matches!(value, Value::Error))
        .map(|(ranges, unpacked)| super::super::eval::Dimensions { ranges, unpacked });
    CallResult {
        dimensions,
        two_state: two_state.filter(|_| !matches!(value, Value::Error)),
        value,
        diagnostics: reported,
        ran: evaluation.ran.into_inner(),
    }
}

/// The value of an index of a string, `S[i]`, in the scopes being built:
/// read through the typing layer's evaluator, with its diagnostics and the
/// functions it checked recorded in the builder.
pub(super) fn string_index(
    cx: &mut Context<'_>,
    node: &SyntaxNode,
    want_value: bool,
) -> super::Called {
    let builder = RefCell::new(&mut *cx.builder);
    let result = read_string_index(
        Scopes {
            plan: cx.design,
            building: Some(&builder),
            site_declaration: &|_| None,
            reference: None,
            allow_specparam_values: cx.in_specparam,
            read_at: Some(node),
        },
        cx.scope,
        node,
        want_value,
    );
    let builder = builder.into_inner();
    builder.diagnostics.extend(result.diagnostics);
    builder.ran.extend(result.ran);
    super::Called {
        value: result.value,
        two_state: result.two_state,
        dimensions: None,
    }
}

/// [`string_index`] in a finished plan.
pub(in crate::elab) fn string_index_resolved(
    plan: &Plan,
    scope: ScopeId,
    node: &SyntaxNode,
    reference: Option<Loc>,
    site_declaration: &dyn Fn(&str) -> Option<Declaration>,
    allow_specparam_values: bool,
    want_value: bool,
) -> CallResult {
    read_string_index(
        Scopes {
            plan,
            building: None,
            site_declaration,
            reference,
            allow_specparam_values,
            read_at: Some(node),
        },
        scope,
        node,
        want_value,
    )
}

/// Elaboration does not read the index of a string itself. `S[i]` is
/// `S.getc(i)` (IEEE 1800-2017 §6.16, Table 6-9), whose argument is an
/// `int` (§6.16.3) and whose result is a signed `byte` (§6.11.1): the
/// typing layer reads the whole of it, the name through the resolver of the
/// scope, so the index is cut to 32 signed bits and an unbased literal
/// takes the width of that `int` there alone (§5.7.1; §11.6.1).
fn read_string_index(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    want_value: bool,
) -> CallResult {
    read_call(
        scopes,
        id,
        node,
        want_value,
        "the index of the string",
        |evaluator| evaluator.evaluate_with_type(node, want_value),
    )
}

/// How [`read_call`] names an expression that gives no value.
fn subject(node: &SyntaxNode) -> String {
    let text: String = node.text().split_whitespace().collect();
    format!("the call of `{text}`")
}

/// A method of a string value of the scopes being built, read by the typing
/// evaluator (IEEE 1800-2017 §6.16): `node` is the call, or the path the
/// method ends when its argument list is omitted (Annex A.8.2).
pub(super) fn string_method(
    cx: &mut Context<'_>,
    node: &SyntaxNode,
    want_value: bool,
) -> super::Called {
    let builder = RefCell::new(&mut *cx.builder);
    let result = read_call(
        Scopes {
            plan: cx.design,
            building: Some(&builder),
            site_declaration: &|_| None,
            reference: None,
            allow_specparam_values: cx.in_specparam,
            read_at: Some(node),
        },
        cx.scope,
        node,
        want_value,
        &subject(node),
        |evaluator| evaluator.eval(node, SELF, want_value),
    );
    let builder = builder.into_inner();
    builder.diagnostics.extend(result.diagnostics);
    builder.ran.extend(result.ran);
    super::Called {
        value: result.value,
        two_state: result.two_state,
        dimensions: result.dimensions,
    }
}

/// [`string_method`] in a finished plan. `in_specparam` is whether the
/// caller reads the value of a specparam, as a process does and a
/// declaration range does not (IEEE 1800-2017 §6.20.5).
pub(in crate::elab) fn string_method_resolved(
    plan: &Plan,
    scope: ScopeId,
    node: &SyntaxNode,
    want_value: bool,
    reference: Option<Loc>,
    site_declaration: &dyn Fn(&str) -> Option<Declaration>,
    in_specparam: bool,
) -> CallResult {
    read_call(
        Scopes {
            plan,
            building: None,
            site_declaration,
            reference,
            allow_specparam_values: in_specparam,
            read_at: None,
        },
        scope,
        node,
        want_value,
        &subject(node),
        |evaluator| evaluator.eval(node, SELF, want_value),
    )
}
