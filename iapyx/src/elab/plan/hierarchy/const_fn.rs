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
    self, ATTRIBUTE, CALL, CONCAT, EXPR, PAREN_EXPR, PATH_EXPR, PATH_NAME, REPLICATION, SELECT,
};
use iapyx_syntax::{SyntaxElement, SyntaxNode, SyntaxToken, TextRange};
use iapyx_value::Sign;

use super::{Builder, Context, GenerateKind, Item, Scope, ScopeId, ScopeKind};
use crate::design::{Code, Diagnostic, Dim, Element, Loc, Section, TimeScale, Type};
use crate::elab::interface_port;
use crate::elab::plan::param::{recursive_reference, Declared, ResolvedType};
use crate::elab::plan::{block_names, loc, simple_name, Parameter, Plan, Value};
use crate::typing::const_fn::ArgumentType;
use crate::typing::data_type::{
    ArrayDimension, ArrayType, DataType, ElementType, Range, RealType, VectorType,
};
use crate::typing::scope::{Binding, ConstantName, DelayCorner, Resolver};
use crate::typing::{
    Diagnostics, EvaluationContext, Evaluator, Index, LookupSite, Value as Typed, SELF,
};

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
    /// The enclosing function is callable even where its name denotes its result.
    FunctionResult(DataType),
    /// A parameter of a block at the call site, already read in the caller:
    /// it hides a parameter of an enclosing scope of the same name.
    LoweredConstant {
        ty: DataType,
        value: Value,
    },
    /// A named event, which names no value a constant expression reads.
    Event,
    /// A genvar outside its loop iteration (IEEE 1800-2017 §27.4), which
    /// names no value either.
    Genvar,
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
            Item::Event(_) => Declaration::Event,
            Item::Genvar(_) => Declaration::Genvar,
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
                        child.is_unnamed_generate() && child.identifier() == name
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
    path_delay: Option<&'a PathDelay<'a>>,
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
        // The site and the generate blocks around it, innermost first.
        let mut blocks = Vec::new();
        let mut module = id;
        while let Some(parent) = self.with_scope(module, Scope::lexical_parent) {
            blocks.push(module);
            module = parent;
        }
        let time_scale = self.with_scope(module, |scope| {
            definition(self.plan, scope)
                .and_then(|definition| self.plan.definitions[definition].time_scale)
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
        declared.within(&blocks, |declared| {
            let site = ScopeView {
                scopes: self,
                id,
                declared_in: Some(declared),
                ..*declared
            };
            site.with_evaluator(diagnostics, evaluate)
        })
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
            if !self.allow_specparam_values && !matches!(ty, ResolvedType::Inferred { .. }) {
                return binding_of(&Value::Error, &ty);
            }
            builder.resolve_specparam(self.plan, id, index, self.read_at);
            let specparam = &builder.scopes[id].specparams[index];
            binding_of(specparam.resolved.as_ref()?, &ty)
        } else {
            let specparam = &self.plan.scopes[id].specparams[index];
            if let Some(delay) = self.path_delay {
                if self.allow_specparam_values
                    || matches!(specparam.ty, ResolvedType::Inferred { .. })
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
    /// Whether the read met a parameter or a specparam whose value could not
    /// be evaluated: its own diagnostic stands, and the read gives no value
    /// without a report of its own.
    unnamed_value: Cell<bool>,
    ran: RefCell<HashSet<Loc>>,
    typing_declarations: RefCell<Vec<(ScopeId, String)>>,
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
}

impl<'b> ScopeView<'_, 'b> {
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
        evaluator.lowered_formals = self.evaluation.lowered.formals;
        evaluator.untaken = self.evaluation.lowered.untaken;
        evaluator.on_undefined_escape = Some(&report);
        evaluator.lookup_site = Some(&self.evaluation.lookup_site);
        evaluate(&mut evaluator)
    }

    /// In call position the enclosing function is visible through its
    /// return variable. Other procedural declarations still shadow it.
    fn callable_declaration(&self, name: &str) -> Option<Declaration> {
        let name = simple_name(name);
        match self.scopes.declaration(self.id, &name)? {
            (_, Declaration::FunctionResult(_)) => self
                .scopes
                .plan
                .declaration_at(self.id, &name, self.scopes.reference)
                .map(|(_, declaration)| declaration),
            (_, declared) => Some(declared),
        }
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
        path_delay: None,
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
    fn scope_name(&self) -> Option<String> {
        let mut segments = Vec::new();
        let mut current = Some(self.id);
        while let Some(id) = current {
            current = self.scopes.with_scope(id, |scope| {
                segments.push(scope.segment.clone());
                scope.parent
            });
        }
        segments.reverse();
        Some(crate::elab::plan::render_path(&segments))
    }

    fn delay_corner(&self) -> DelayCorner {
        self.scopes
            .path_delay
            .map_or(DelayCorner::Typ, |delay| delay.corner)
    }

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

    /// A genvar of the scope is no value to read (IEEE 1800-2017 §27.4).
    /// The constant-function readers refuse it as what it is, where a
    /// parameter initializer is reported by [`read_name`].
    fn non_value_error(&self, name: &str) -> Option<String> {
        let name = simple_name(name);
        let declared = self
            .scopes
            .declaration(self.id, &name)
            .map(|(_, declared)| declared);
        matches!(declared, Some(Declaration::Genvar))
            .then(|| crate::elab::genvar_value_error(&name))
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
            Some((
                _,
                Declaration::Object { .. }
                | Declaration::LoweredVariable(_)
                | Declaration::FunctionResult(_),
            )) => ConstantName::Variable,
            _ => ConstantName::Other,
        }
    }

    /// Whether the site or a scope around it declares `name`, whatever the
    /// declaration names: a genvar, an event, a block or an instance as well
    /// as a value, a type or a function.
    fn declares(&self, name: &str) -> bool {
        self.scopes
            .declaration(self.id, &simple_name(name))
            .is_some()
    }

    /// The first name of a path tells a hierarchical name from a member
    /// select (IEEE 1800-2017 §23.7), as the evaluator reads it in an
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
            .and_then(|site| site.path.child_node(iapyx_syntax::SyntaxKind::PATH_NAME));
        let scopes = Scopes {
            read_at: site.as_ref().or(self.scopes.read_at),
            ..self.scopes
        };
        let binding = match declared {
            Declaration::Index(value) => index_binding(value),
            Declaration::Parameter(index) => scopes.parameter(id, index),
            Declaration::Specparam { index, .. } => scopes.specparam(id, index),
            Declaration::Function { function, .. } => Some(Binding::Function(function)),
            Declaration::LoweredVariable(ty) | Declaration::FunctionResult(ty) => {
                Some(Binding::variable(ty))
            }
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
            Declaration::Event | Declaration::Genvar | Declaration::Other => return None,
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
        let [name] = path else {
            return None;
        };
        match self.callable_declaration(name)? {
            Declaration::Function { function, .. } => Some(function),
            _ => None,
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
                break;
            }
            scope = outer;
        }
        Some(scope)
    }

    fn enter_constant_function(&self, function: &ast::FunctionDecl) -> Result<(), &'static str> {
        if function.name().is_some_and(|name| {
            matches!(
                self.callable_declaration(name),
                Some(Declaration::Function {
                    in_generate: true,
                    ..
                })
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
        self.evaluation
            .ran
            .borrow_mut()
            .insert(loc(self.file, function.syntax().text_range()));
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
    let mut written = Vec::new();
    dimensions(node, &mut written);
    let ty = evaluator.with_elaboration_constant(|evaluator| evaluator.type_in(node));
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
    let mut reported = reports(file, &evaluation, &diagnostics);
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
            element: match vector.element {
                ElementType::Logic => Element::Logic,
                ElementType::Bit => Element::Bit,
                ElementType::Integer => Element::Integer,
                ElementType::Time => Element::Time,
                ElementType::Byte => Element::Byte,
                ElementType::Shortint => Element::ShortInt,
                ElementType::Int => Element::Int,
                ElementType::Longint => Element::LongInt,
            },
            packed: vector.dims.iter().map(dim).collect::<Option<_>>()?,
            unpacked: Vec::new(),
            signed: vector.sign == Sign::Signed,
        },
        DataType::Real(real) => Type::of(match real {
            RealType::Real => Element::Real,
            RealType::Shortreal => Element::ShortReal,
            RealType::Realtime => Element::RealTime,
        }),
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
pub(in crate::elab::plan) fn declared_parameter_type(ty: &ResolvedType) -> Option<DataType> {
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
        | ResolvedType::Inferred { .. }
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
        ResolvedType::Inferred { two_state } => match value {
            Value::Int(bits, sign) => Some(DataType::vector_of(bits.width(), *sign, *two_state)),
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
    let mut reported = reports(file, &evaluation, &diagnostics);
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

impl<'a, 'b> Scopes<'a, 'b> {
    /// The scope `id` on its own, for a reader that asks what a name
    /// denotes without evaluating an expression: no function is called from
    /// it, so no declaring scope and no scale of time are bound.
    fn alone<'e>(self, id: ScopeId, evaluation: &'e Evaluation<'e>) -> ScopeView<'e, 'b>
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
        if let Some((_, Declaration::Event | Declaration::Genvar | Declaration::Other)) = declared {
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

/// The value a name denotes in the scopes being built, by the resolver
/// alone ([`Scopes::resolve`]): for the data type a type parameter names
/// (IEEE 1800 §6.20.3) and for the type a cast names (§6.24.1).
pub(super) fn lookup(cx: &mut Context<'_>, name: &str) -> Option<Value> {
    let builder = RefCell::new(&mut *cx.builder);
    let evaluation = Evaluation::default();
    let value =
        Scopes::building(cx.design, &builder, cx.in_specparam).resolve(cx.scope, name, &evaluation);
    builder.into_inner().ran.extend(evaluation.ran.into_inner());
    value
}

/// [`lookup`] in a finished plan, with the arguments of [`expression_resolved`] and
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
        path_delay: None,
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

/// The diagnostics of one read through the typing layer, as elaboration
/// reports them: an error of the language under `Code::Parameter`, a name a
/// constant function declares twice under `Code::Duplicate` in the section
/// of the typing layer, which tells it from what the hierarchy reports, an
/// escape a string literal writes that no standard defines under
/// `Code::Literal`, and a construct iapyx does not read yet under
/// `Code::Unsupported`.
fn reports(file: usize, evaluation: &Evaluation, diagnostics: &Diagnostics) -> Vec<Diagnostic> {
    let mut reported: Vec<_> = diagnostics
        .errors()
        .iter()
        .map(|diagnostic| {
            if diagnostics.is_declared_twice(diagnostic) {
                return Diagnostic::error(
                    Code::Duplicate,
                    loc(file, diagnostic.range),
                    diagnostic.message.clone(),
                )
                .in_section(Section::Typing);
            }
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

/// An expression read through the typing layer over the elaboration scope:
/// its value, whether a two-state type gives the expression (IEEE 1800-2017
/// §6.11.2), or the target it was read in, and its diagnostics and the
/// declarations it checked.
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
            site_declaration: &|_| None,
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
    dispatch(scopes, cx.scope, node, |_| {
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
    target: Option<&DataType>,
    site: Site<'_>,
) -> ExpressionResult {
    expression_at_corner(plan, scope, node, target, site, DelayCorner::Typ)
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
        declaration: &|_| None,
    };
    let mut scopes = Scopes::resolved(plan, &site);
    scopes.path_delay = Some(&delay);
    let mut result = read(scopes, scope, node, None);
    result.diagnostics.extend(delay.diagnostics.into_inner());
    result
}

/// The value of the specparam `index` of `scope` under the same reading.
pub(in crate::elab) fn specparam_annotated(
    plan: &Plan,
    scope: ScopeId,
    index: usize,
    annotated: &HashMap<(ScopeId, usize), Value>,
    corner: DelayCorner,
) -> Option<Value> {
    let delay = PathDelay::annotated(corner, annotated);
    let site = Site {
        reference: None,
        in_specparam: true,
        declaration: &|_| None,
    };
    let mut scopes = Scopes::resolved(plan, &site);
    scopes.path_delay = Some(&delay);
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
    let evaluation = Evaluation {
        lowered,
        ..Evaluation::default()
    };
    let mut diagnostics = Diagnostics::new();
    let result =
        Scopes::resolved(plan, &site).with_evaluator(scope, &evaluation, &mut diagnostics, read);
    if diagnostics.has_errors() {
        Err(reports(plan.scopes[scope].file, &evaluation, &diagnostics))
    } else {
        Ok(result)
    }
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
    dispatch(scopes, id, node, |_| {
        read_typed(scopes, id, node, target, SELF)
    })
}

/// [`read`] with the two readings of a construct on its own kept for it:
/// a name by [`read_name`] and a call of a `shortreal` conversion by
/// [`unread_function`], anything else by `typed`, which the two readers of
/// a scope give for the evaluator's own walk.
fn dispatch(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    typed: impl FnOnce(SyntaxNode) -> ExpressionResult,
) -> ExpressionResult {
    match bare(node) {
        Bare::Name(path) => read_name(scopes, id, &path, None).into(),
        Bare::Expression(top) => match shortreal_conversion(&top) {
            Some(name) => unread_function(scopes, id, &top, &name),
            None => typed(top),
        },
    }
}

/// A call, on its own, of a conversion of a `shortreal` (IEEE 1364-2005
/// §17.4; IEEE 1800-2017 §20), by its name as written. A standalone call
/// is reported as unsupported. Calls inside an assignment pattern are read
/// with the whole pattern by the typing evaluator.
fn shortreal_conversion(node: &SyntaxNode) -> Option<String> {
    if node.kind() != CALL {
        return None;
    }
    let callee = ast::Call::from_syntax(node.clone()).callee()?;
    if !callee.is_system() {
        return None;
    }
    let name = callee.name()?;
    let bare = name.strip_prefix('$')?;
    matches!(bare, "shortrealtobits" | "bitstoshortreal").then(|| name.to_owned())
}

/// A call of a system function elaboration does not read, reported where it
/// stands as not elaborated yet.
fn unread_function(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    name: &str,
) -> ExpressionResult {
    let file = scopes.with_scope(id, |scope| scope.file);
    ExpressionResult {
        value: Value::Error,
        two_state: false,
        diagnostics: vec![Diagnostic::error(
            Code::Unsupported,
            loc(file, node.text_range()),
            format!("not supported yet in a constant expression: the system function `{name}`"),
        )
        .in_section(Section::Typing)],
        ran: HashSet::new(),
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
/// expression is read on its own and widened.
fn in_width(
    scopes: Scopes<'_, '_>,
    id: ScopeId,
    node: &SyntaxNode,
    width: Option<u32>,
) -> ExpressionResult {
    let mut result = dispatch(scopes, id, node, |top| match width {
        Some(width) if matches!(top.kind(), CONCAT | REPLICATION) => read_typed(
            scopes,
            id,
            &top,
            Some(&DataType::vector(width, Sign::Unsigned)),
            SELF,
        ),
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
    let file = scopes.with_scope(id, |scope| scope.file);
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
    let mut read = finish(
        scopes,
        id,
        node.text_range(),
        ty,
        value,
        &evaluation,
        &mut diagnostics,
    );
    // A read that gives no value and reports nothing reports it, unless the
    // value it could not read is a parameter's own, whose report stands.
    if matches!(read.value, Value::Error)
        && read.diagnostics.is_empty()
        && !evaluation.unnamed_value.get()
        && !diagnostics.encountered_syntax_error
    {
        read.diagnostics.push(Diagnostic::error(
            Code::Parameter,
            loc(file, node.text_range()),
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
    let mut reported = reports(file, evaluation, diagnostics);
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
        two_state: ty.is_integral() && ty.is_two_state(),
        diagnostics: reported,
        ran: evaluation.ran.borrow().clone(),
    }
}

/// The expression inside any `EXPR` wrapper and grouping parentheses.
enum Bare {
    /// A path of one name and no select.
    Name(SyntaxNode),
    /// Anything else, a call of a constant function included, which the
    /// evaluator reads whole: the node through the wrapper and grouping
    /// parentheses.
    Expression(SyntaxNode),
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

fn bare(node: &SyntaxNode) -> Bare {
    let node = through_paren(node);
    if node.kind() == PATH_EXPR
        && node.child_nodes(PATH_NAME).count() == 1
        && node.child_node(SELECT).is_none()
    {
        Bare::Name(node)
    } else {
        Bare::Expression(node)
    }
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

impl From<Named> for ExpressionResult {
    /// A name gives the state of the type it was read in (IEEE 1800-2017
    /// §6.11.2); a name that denotes no value is of no two-state type.
    fn from(named: Named) -> Self {
        let two_state = !matches!(named.value, Value::Error) && two_state(&named.ty);
        ExpressionResult {
            value: named.value,
            two_state,
            diagnostics: named.diagnostics,
            ran: named.ran,
        }
    }
}
