//! The walk that builds the hierarchy: the instances of each body with
//! their parameters, the generate constructs of each body as scopes, and the
//! `defparam` overrides (IEEE 1364-2005 clause 12; IEEE 1800 clause 27).
//! A constant function called where a parameter, a range bound or a
//! generate condition is evaluated runs in `const_fn`.

pub(super) mod const_fn;
mod implicit;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use iapyx_syntax::ast::{self, AstNode, GenerateKind, Item};
use iapyx_syntax::syntax_kind::SyntaxKind::*;
use iapyx_syntax::{SyntaxElement, SyntaxNode, TextRange};

use super::hierarchy::const_fn::ExpressionResult;
use super::param::{self, Declared, Expressions, ParamType, Read, ResolvedType};
use super::value::Value;
use super::{
    loc, render_path, scope_path, ArrayElement, Code, DefinitionKind, Diagnostic,
    GenerateConstruct, IndexRead, Loc, Origin, Parameter, Plan, Scope, ScopeId, ScopeKind,
    ScopeSegment, Section, Specparam, ValueSource,
};
use crate::design::Severity;
use crate::elab::hierarchical::{path_starts, PathStart};
use crate::typing::data_type::{ArrayDimension, DataType};
use crate::typing::{CaseComparison, DontCares, SELF};

/// The most iterations a loop generate construct may take, and the most
/// elements an instance array may have, before elaboration reports it.
pub const MAX_ELEMENTS: usize = 100_000;
/// The most levels of instantiation, after which a recursive instantiation is
/// reported rather than followed.
const MAX_DEPTH: usize = 200;

/// A parameter of one scope while the scope is elaborated.
struct ParamState {
    declared: Declared,
    /// A value given from outside the scope: an override, evaluated where the
    /// instantiation is, or a `defparam` value.
    given: Option<Given>,
    ty: ResolvedType,
    origin: Origin,
    /// The expression the value came from, and its file.
    origin_node: Option<(SyntaxNode, usize)>,
    /// `Some` once the parameter has been evaluated; `Value::Error` marks one
    /// that could not be.
    resolved: Option<Value>,
    /// Set while the parameter's own expression is being evaluated, to see a
    /// cycle (IEEE 1364-2005 §12.2.2).
    resolving: bool,
    /// Calls needed to produce the cached value and type in the first pass.
    ran: HashSet<Loc>,
    /// The parameters its value and type read, as `ran` is the calls.
    reads: Vec<(ScopeId, usize)>,
    /// The subset needed when a defparam reads only the target's type.
    type_calls: Vec<Loc>,
}

impl ParamState {
    fn new(declared: Declared) -> Self {
        Self {
            declared,
            given: None,
            ty: ResolvedType::Inferred(None),
            origin: Origin::Default,
            origin_node: None,
            resolved: None,
            resolving: false,
            ran: HashSet::new(),
            reads: Vec::new(),
            type_calls: Vec::new(),
        }
    }

    /// What gives the parameter of the scope `id` its value.
    fn source(&self, id: ScopeId, defparams: &[Defparam]) -> Option<ValueSource> {
        let (expr, scope, defparam) = match &self.given {
            // A written data type has no timing expression.
            Some(Given::Instance { value, scope }) if value.kind() != DATA_TYPE => {
                (value, *scope, false)
            }
            Some(Given::Instance { .. }) => return None,
            Some(Given::Defparam { index, .. }) => {
                let (expr, _) = self.origin_node.as_ref()?;
                (
                    expr,
                    defparams.get(*index).filter(|dp| !dp.gone)?.scope,
                    true,
                )
            }
            // A typedef writes a data type, which no selection changes.
            None if self.declared.typedef => return None,
            None => (self.declared.default.as_ref()?, id, false),
        };
        Some(ValueSource {
            expr: expr.clone(),
            scope,
            defparam,
        })
    }
}

/// A specparam of one scope while the scope is elaborated.
struct SpecparamState {
    declared: Declared,
    ty: Option<ResolvedType>,
    resolving_type: bool,
    /// `Some` once the specparam has been evaluated; `Value::Error` marks one
    /// that could not be.
    resolved: Option<Value>,
    /// Set while the specparam's own expression is being evaluated, to see a
    /// cycle.
    resolving: bool,
}

impl SpecparamState {
    fn new(declared: Declared) -> Self {
        Self {
            declared,
            ty: None,
            resolving_type: false,
            resolved: None,
            resolving: false,
        }
    }
}

/// The defparam index, value and inferred type, read in its source scope.
type DefparamValue = (usize, Value, Option<DataType>);

/// The target and value a resolution gives the defparam of `index`.
fn defparam_assignment(
    values: &BTreeMap<Vec<ScopeSegment>, BTreeMap<String, DefparamValue>>,
    index: usize,
) -> Option<(&[ScopeSegment], &str, &DefparamValue)> {
    values.iter().find_map(|(path, params)| {
        params.iter().find_map(|(name, value)| {
            (value.0 == index).then_some((path.as_slice(), name.as_str(), value))
        })
    })
}

#[derive(Clone)]
enum Given {
    /// What an instantiation writes for a parameter, read where the
    /// instantiation is: an expression, or the data type a type parameter
    /// takes (IEEE 1800 §23.10.2).
    Instance { value: SyntaxNode, scope: ScopeId },
    /// A `defparam`'s value and the type an untyped parameter takes from it.
    Defparam {
        /// Its index in [`Builder::defparams`].
        index: usize,
        value: Value,
        inferred: Option<DataType>,
        /// The instantiation's override of the same parameter, which the
        /// `defparam` displaces, and where it is read. It gives no value
        /// but still has to be a legal constant expression.
        displaced: Option<(SyntaxNode, ScopeId)>,
    },
}

/// A scope while it is elaborated.
struct ScopeState {
    scope: Scope,
    params: Vec<ParamState>,
    /// The specparams of a module body, for an instance scope.
    specparams: Vec<SpecparamState>,
    /// The number of the last generate construct elaborated directly in this
    /// scope, named or not (IEEE 1800 §27.5, §27.6).
    generate_counter: u32,
    declared_names: HashSet<String>,
    /// The definition of this instance, including a root. Generate
    /// blocks use the lexical parent to find its local headers.
    definition: Option<usize>,
    /// Local definitions explicitly instantiated in this instance or
    /// its active descendants (§23.4).
    explicit_nested: HashSet<usize>,
}

/// A `defparam` assignment as it was first encountered: its target, relative
/// to the scope it stands in or to `$root`, and its value.
struct Defparam {
    /// Calls used by the target indices and the value, retained if applied.
    ran: HashSet<Loc>,
    scope: ScopeId,
    /// Whether the scope it stands in is gone from the hierarchy the last
    /// pass built: while it is, it keeps the target and the value it had.
    gone: bool,
    /// The parameters its value read, by absolute path and name, through the
    /// parameters those read in turn, at the last resolution.
    reads: BTreeSet<(Vec<ScopeSegment>, String)>,
    /// Whether the target starts at `$root` (IEEE 1800 §23.3.1): its first
    /// name is a top-level instance, and no scope is searched upward.
    from_root: bool,
    segments: Vec<ScopeSegment>,
    /// Where each name of the target is written, one for each segment.
    names: Vec<TextRange>,
    expr: SyntaxNode,
    node: SyntaxNode,
    file: usize,
}

impl Defparam {
    /// Where to report the name at `position` of the target: the name itself
    /// for a target from `$root`, so that a name that is not found is an
    /// error there, and the defparam for any other target.
    fn name_loc(&self, position: usize) -> Loc {
        if self.from_root {
            loc(self.file, self.names[position])
        } else {
            loc(self.file, self.node.text_range())
        }
    }

    fn through_nested_program(&self, position: usize) -> Diagnostic {
        Diagnostic::error(
            Code::Unsupported,
            self.name_loc(position),
            "not supported yet: a defparam through an instance of a nested declaration".to_owned(),
        )
        .in_section(Section::Parameters)
    }
}

/// One instantiation to elaborate: a root, or an instance of a definition.
struct Site<'a> {
    segment: ScopeSegment,
    definition: usize,
    declaring_instance: Option<ScopeId>,
    overrides: &'a [Override],
    root: bool,
    node: Option<SyntaxNode>,
    instantiation: Option<ast::Instantiation>,
    element: Option<ArrayElement>,
}

/// Where the plan needs a signed 64-bit instance index.
enum IndexSite<'a> {
    Bound(&'a SyntaxNode),
    Defparam,
}

/// An instance array's extent: its bounds from the smaller to the larger,
/// and the left bound as written, which names the element that takes the
/// most significant bits of an actual split between the elements.
struct Extent {
    low: i128,
    high: i128,
    left: i128,
}

/// What an instantiation names: a definition, or a gate type.
struct Target<'a> {
    definition: Option<usize>,
    declaring_instance: Option<ScopeId>,
    name: String,
    instantiation: &'a ast::Instantiation,
    overrides: Vec<Override>,
}

/// A generate block to elaborate: named or `genblk<number>`.
struct Block {
    name: Option<String>,
    construct: GenerateConstruct,
    node: SyntaxNode,
}

/// A parameter override of an instantiation, `#( ... )`.
struct Override {
    name: Option<String>,
    /// An empty named assignment selects the declared default (§23.10.2).
    value: Option<SyntaxNode>,
    node: SyntaxNode,
}

/// The definitions elaboration starts from: `top` when it is named, else
/// every module no other module instantiates (IEEE 1364-2005 §12.1.3).
pub(super) fn root_definitions(design: &mut super::Plan, top: Option<&str>) -> Vec<usize> {
    let file = design.files.len().saturating_sub(1);
    if let Some(top) = top {
        return match design.definition(top) {
            Some(definition) => vec![definition],
            None => {
                design.diagnostics.push(Diagnostic::error(
                    Code::Definition,
                    loc(
                        file,
                        iapyx_syntax::TextRange::empty(iapyx_syntax::TextSize::new(0)),
                    ),
                    format!("no module named `{top}` to elaborate"),
                ));
                Vec::new()
            }
        };
    }
    let mut instantiated: HashSet<String> = HashSet::new();
    for definition in design
        .definitions
        .iter()
        .filter(|def| def.enclosing.is_none())
    {
        visit_instantiations(definition.items.iter(), |target| {
            if target != definition.name && !definition.nested.contains_key(&target) {
                instantiated.insert(target);
            }
        });
    }
    design
        .definitions
        .iter()
        .enumerate()
        .filter(|(_, definition)| {
            definition.enclosing.is_none()
                && definition.kind == DefinitionKind::Module
                && !instantiated.contains(&definition.name)
        })
        .map(|(index, _)| index)
        .collect()
}

/// Visit instantiation targets visible at the level of this body. A
/// declaration inside a nested body hides an outer name only within that
/// body (§23.4). Use an explicit stack since expressions can nest as
/// deeply as an operator chain is long.
fn visit_instantiations<'a>(items: impl Iterator<Item = &'a Item>, mut visit: impl FnMut(String)) {
    // Keep one set of local names per body on the current path. The depth
    // saved with a node restores the enclosing bodies when the depth-first
    // walk reaches a sibling, without copying any of their names.
    let mut hidden: Vec<HashSet<String>> = Vec::new();
    let mut pending: Vec<(SyntaxNode, usize)> = items
        .map(|item| (item.syntax().clone(), hidden.len()))
        .collect();
    while let Some((node, depth)) = pending.pop() {
        hidden.truncate(depth);
        match node.kind() {
            // A bind instantiates in its target (§23.11). Elaboration
            // skips these directives, including those in nested bodies.
            BIND_DECL => continue,
            INSTANTIATION => {
                let target = instantiation_target(&ast::Instantiation::from_syntax(node.clone()));
                if let Some(target) = target {
                    if !hidden.iter().rev().any(|names| names.contains(&target)) {
                        visit(target);
                    }
                }
            }
            MODULE_DECL | INTERFACE_DECL | PROGRAM_DECL => {
                hidden.push(
                    node.child_nodes(MODULE_ITEM)
                        .filter_map(|item| nested_name(&Item::from_node(item)))
                        .collect(),
                );
            }
            _ => {}
        }
        pending.extend(node.children().map(|child| (child, hidden.len())));
    }
}

/// The identifier key of a nested declaration (IEEE 1800 §23.4, §24.3, §25.3).
fn nested_name(item: &Item) -> Option<String> {
    super::nested_label(item).map(|label| super::simple_name(label.text()))
}

pub(super) fn run(design: &mut super::Plan, roots: &[usize]) {
    let mut builder = Builder {
        scopes: Vec::new(),
        roots: Vec::new(),
        diagnostics: Vec::new(),
        defparams: Vec::new(),
        defparam_values: BTreeMap::new(),
        defparam_sites: BTreeMap::new(),
        defparam_items: Vec::new(),
        active_defparams: Vec::new(),
        collect_level: None,
        pending_defparam: None,
        defparam_targets: HashMap::new(),
        applied: HashSet::new(),
        applying: false,
        depth: 0,
        ran: HashSet::new(),
        reads: Vec::new(),
        suppressed: BTreeSet::new(),
        late_uses: BTreeSet::new(),
        string_counts: BTreeSet::new(),
        awaited_counts: Vec::new(),
    };
    builder.pass(design, roots);
    if !builder.defparams.is_empty() {
        // A defparam's value is read in the hierarchy as the defparams of
        // the pass before left it, so a value that reads a parameter another
        // defparam sets is read again once that one is applied, until the
        // values no longer change (IEEE 1364-2005 §12.2.1).
        let mut last_collected_level = 0;
        let mut values = builder.resolve_defparams(design);
        builder.applying = true;
        let mut rounds = 0usize;
        loop {
            builder.pass(design, roots);
            let recursive = builder.recursive_defparams();
            let again = builder.resolve_defparams(design);
            rounds += 1;
            let has_cycle = !recursive.is_empty();
            if !has_cycle {
                if again == values {
                    let Some(level) = builder.pending_defparam else {
                        break;
                    };
                    // Once known values settle, collect the next level of
                    // generate blocks and instance arrays (IEEE 1800 §23.10.4).
                    // The instantiation depth limit bounds hierarchy growth,
                    // and each declaration bounds its generate nesting.
                    // Each level is collected at most once.
                    if level <= last_collected_level {
                        break;
                    }
                    last_collected_level = level;
                    builder.collect_level = Some(level);
                    rounds = 0;
                    continue;
                }
                builder.collect_level = None;
                // Allow one pass per defparam to propagate an acyclic chain
                // and one more to check that its assignments have settled.
                if rounds <= builder.active_defparams.len() {
                    values = again;
                    continue;
                }
            }
            let reported = if has_cycle {
                recursive
            } else {
                (0..builder.defparams.len())
                    .filter(|&index| {
                        defparam_assignment(&values, index) != defparam_assignment(&again, index)
                    })
                    .collect()
            };
            builder.defparam_values = values;
            for index in reported {
                let defparam = &builder.defparams[index];
                let message = if has_cycle {
                    let name = defparam
                        .segments
                        .last()
                        .map_or("", |segment| segment.identifier.as_str());
                    param::recursive_reference(name)
                } else {
                    "the defparam target or value did not settle during elaboration".to_owned()
                };
                builder.diagnostics.push(Diagnostic::error(
                    Code::Parameter,
                    loc(defparam.file, defparam.node.text_range()),
                    message,
                ));
            }
            break;
        }
        let applied = builder.applied.clone();
        let unapplied: Vec<(SyntaxNode, usize, String)> = builder
            .defparam_values
            .values()
            .flat_map(|params| params.values())
            .filter(|(index, _, _)| !applied.contains(index))
            .map(|(index, _, _)| {
                let defparam = &builder.defparams[*index];
                (
                    defparam.node.clone(),
                    defparam.file,
                    render_path(&defparam.segments),
                )
            })
            .collect();
        for (node, file, target) in unapplied {
            builder.diagnostics.push(Diagnostic::error(Code::Parameter, loc(file, node.text_range()), format!(
                    "the defparam target `{target}` is no longer in the design after the defparams were applied"
                )));
        }
    }
    design.scopes = builder
        .scopes
        .into_iter()
        .enumerate()
        .map(|(id, state)| Scope {
            params: state
                .params
                .into_iter()
                .map(|param| {
                    // Both read the declaration, which the plan then takes.
                    let source = param.source(id, &builder.defparams);
                    let value_loc = param
                        .origin_node
                        .as_ref()
                        .map(|(node, file)| super::loc(*file, node.text_range()))
                        .or_else(|| {
                            param
                                .declared
                                .default
                                .as_ref()
                                .map(|node| super::loc(state.scope.file, node.text_range()))
                        });
                    Parameter {
                        source,
                        declared: param.declared,
                        value: param.resolved.unwrap_or(Value::Error),
                        ty: param.ty,
                        origin: param.origin,
                        value_loc,
                    }
                })
                .collect(),
            specparams: state
                .specparams
                .into_iter()
                .map(|specparam| Specparam {
                    value: specparam.resolved.unwrap_or(Value::Error),
                    ty: specparam.ty.unwrap_or(ResolvedType::Error),
                    declared: specparam.declared,
                })
                .collect(),
            declared_names: state.declared_names,
            ..state.scope
        })
        .collect();
    design.roots = builder.roots;
    let errors = design.import_errors();
    design.diagnostics.extend(errors);
    // Instances can evaluate the same literal. After the final defparam pass,
    // report each undefined escape once at its source location.
    let mut reported_escapes = HashSet::new();
    design
        .diagnostics
        .extend(builder.diagnostics.into_iter().filter(|diagnostic| {
            diagnostic.code != Code::Literal || reported_escapes.insert(diagnostic.loc)
        }));
}

/// The name an instantiation names: the last segment of its target.
fn instantiation_target(inst: &ast::Instantiation) -> Option<String> {
    let names: Vec<SyntaxNode> = inst
        .syntax()
        .child_node(PATH_EXPR)?
        .child_nodes(PATH_NAME)
        .collect();
    if names.len() != 1 {
        return None;
    }
    names[0].first_token_text().map(super::simple_name)
}

impl Plan {
    /// The `(` of each port list in file `file` that the parser counted as
    /// the terminals of a primitive instance, under a drive strength, though
    /// the name instantiated is a module, an interface or a program of the
    /// design. One connection is legal there, so the count does not apply,
    /// and `refuse_primitive_parts` reports the strength.
    pub(in crate::elab) fn module_port_lists_under_a_strength(
        &self,
        file: usize,
    ) -> Vec<TextRange> {
        self.files[file]
            .parse
            .syntax()
            .descendants()
            .filter_map(ast::Instantiation::cast)
            .filter(|inst| inst.drive_strength().is_some() && !inst.is_gate())
            .filter(|inst| {
                instantiation_target(inst)
                    .and_then(|target| self.definition(&target))
                    .is_some_and(|found| self.definitions[found].kind != DefinitionKind::Primitive)
            })
            .flat_map(|inst| inst.instances())
            .filter_map(|instance| {
                let list = instance.syntax().child_node(PORT_CONNECTIONS)?;
                Some(list.first_token()?.text_range())
            })
            .collect()
    }
}

/// The simple name of an lvalue that is one identifier, by the key an
/// escaped and a plain spelling of one name share (IEEE 1800-2017 §5.6.1).
fn lvalue_name(node: &SyntaxNode) -> Option<String> {
    let path = node.child_node(PATH_EXPR)?;
    let names: Vec<SyntaxNode> = path.child_nodes(PATH_NAME).collect();
    if names.len() != 1 || path.child_nodes(SELECT).next().is_some() {
        return None;
    }
    names[0].first_token_text().map(super::simple_name)
}

/// What the header of the loop generate construct `node` names as its
/// index: the name, the node it is written at, and whether the header
/// declares it a genvar, `for (genvar i = 0; ...)`. `None` when the
/// initial assignment names no single identifier.
fn loop_index(node: &SyntaxNode) -> Option<(SyntaxNode, String, bool)> {
    let init = ast::GenerateFor::from_syntax(node.clone())
        .spec()?
        .child_node(BLOCKING_ASSIGN)?;
    let lvalue = ast::BlockingAssign::from_syntax(init.clone()).lvalue()?;
    let name = lvalue_name(lvalue.syntax())?;
    let at = lvalue
        .syntax()
        .child_node(PATH_EXPR)
        .and_then(|path| path.child_node(PATH_NAME))?;
    let declares = init
        .descendant_tokens()
        .any(|token| token.kind() == KW_genvar);
    Some((at, name, declares))
}

/// The loop generate constructs nested in the body of a loop over `index`
/// that use it too without declaring a genvar of their own, at the index of
/// each, in the order of the source. Inside a block of a loop its index is
/// an implicit localparam, so "it is not possible to have two nested loop
/// generate constructs that use the same genvar" (IEEE 1800 §27.4). The
/// generate blocks and the conditionals between the two loops do not end
/// the nesting, and a module item ends it.
fn nested_loops_over(body: &SyntaxNode, index: &str) -> Vec<SyntaxNode> {
    fn items(body: &SyntaxNode) -> Vec<ast::GenerateItem> {
        match body.kind() {
            GENERATE_BLOCK => ast::GenerateBlock::from_syntax(body.clone())
                .items()
                .collect(),
            _ => vec![ast::GenerateItem::from_syntax(body.clone())],
        }
    }
    fn visit(item: ast::GenerateItem, index: &str, found: &mut Vec<SyntaxNode>) {
        match item.kind() {
            GenerateKind::Block(block) => {
                for item in block.items() {
                    visit(item, index, found);
                }
            }
            GenerateKind::If(branch) => {
                for item in [branch.then_item(), branch.else_item()]
                    .into_iter()
                    .flatten()
                {
                    visit(item, index, found);
                }
            }
            GenerateKind::Case(branch) => {
                for item in branch
                    .arms()
                    .flat_map(|arm| arm.child_nodes(GENERATE_ITEM))
                    .filter_map(ast::GenerateItem::cast)
                {
                    visit(item, index, found);
                }
            }
            GenerateKind::For(line) => {
                if let Some((at, name, declares)) = loop_index(line.syntax()) {
                    if !declares && name == index {
                        found.push(at);
                    }
                }
                if let Some(body) = line.body() {
                    for item in items(&body) {
                        visit(item, index, found);
                    }
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for item in items(body) {
        visit(item, index, &mut found);
    }
    found
}

struct Context<'a> {
    builder: &'a mut Builder,
    design: &'a super::Plan,
    scope: ScopeId,
    /// Set while the expression of a specparam is evaluated: the one
    /// constant expression of elaboration that reads a specparam, which is
    /// another specparam's (IEEE 1364-2005 §3.12).
    in_specparam: bool,
}

/// The value the loop index takes after the step `lhs op rhs` of a loop
/// generate construct (IEEE 1800-2017 §27.4), a compound assignment: the
/// operation of the compound operator over the two values, read by the
/// typing layer's evaluator as it reads the operands of the operator, each
/// in its own type. An array, a type parameter or a string as an operand is
/// not read. `Value::Error` after a report, or for an operand already
/// reported.
fn compound_step(
    cx: &mut Context<'_>,
    node: &SyntaxNode,
    operator: iapyx_syntax::SyntaxKind,
    lhs: Value,
    rhs: Value,
) -> Value {
    if matches!(lhs, Value::Error) || matches!(rhs, Value::Error) {
        return Value::Error;
    }
    let what = match (&lhs, &rhs) {
        (Value::Type(_) | Value::Array { .. }, _) | (_, Value::Type(_) | Value::Array { .. }) => {
            "an array or a type parameter as an operand of this operator"
        }
        (Value::Str(_), _) | (_, Value::Str(_)) => "a string operand of this operator",
        _ => "",
    };
    if !what.is_empty() {
        cx.unsupported(node, what);
        return Value::Error;
    }
    let (Some(operator), Some(lhs), Some(rhs)) = (
        operator.compound_assignment_operator(),
        const_fn::typed_value(&lhs),
        const_fn::typed_value(&rhs),
    ) else {
        cx.unsupported(node, "this loop generate step");
        return Value::Error;
    };
    let mut diagnostics = crate::typing::Diagnostics::new();
    let next =
        crate::typing::compound_step(&mut diagnostics, operator, &lhs, &rhs, node.text_range());
    for diagnostic in diagnostics.all() {
        cx.report_range(diagnostic.range, diagnostic.message.clone());
    }
    match next {
        Some(crate::typing::Value::Int(bits, sign)) => Value::Int(bits, sign),
        // A real gives no integer index; the step is reported as not constant.
        Some(crate::typing::Value::Real(real)) => Value::Real(real),
        _ => Value::Error,
    }
}

impl Context<'_> {
    /// Records what a read through the typing layer reported: its
    /// diagnostics in the builder, and the functions it checked as read.
    fn record(&mut self, read: ExpressionResult) -> Read {
        self.builder.diagnostics.extend(read.diagnostics);
        self.builder.ran.extend(read.ran);
        Read {
            value: read.value,
            ty: read.ty,
        }
    }

    /// The truth of an `if` generate condition (IEEE 1364-2005 §12.3.4;
    /// IEEE 1800 §27.3): `None` when a bit of it is unknown. A type
    /// parameter or an unpacked array cannot be a condition, which is an
    /// error at it; so is a condition whose value could not be read, whose
    /// own report stands.
    fn condition(&mut self, node: &SyntaxNode) -> Result<Option<bool>, TextRange> {
        let value = self.expression(node, None).value;
        match value {
            Value::Type(_) => {
                self.report(
                    node,
                    "a type parameter cannot be used as a condition".to_owned(),
                );
                Err(node.text_range())
            }
            Value::Array { .. } => {
                self.report(
                    node,
                    "an unpacked array cannot be used as a condition".to_owned(),
                );
                Err(node.text_range())
            }
            Value::Error => Err(node.text_range()),
            value => Ok(value.truth()),
        }
    }

    /// The value of an expression of a generate `case`, read in the context
    /// `comparison` gives it.
    fn compared(
        &mut self,
        node: &SyntaxNode,
        comparison: CaseComparison,
    ) -> Result<crate::typing::Value, TextRange> {
        let read = const_fn::expression(self, node, None, comparison.context());
        match self.record(read).value {
            Value::Error => Err(node.text_range()),
            Value::Type(ty) => Err(self.uncompared(node, format!("`{ty}` is a type, not a value"))),
            value => const_fn::typed_value(&value).ok_or_else(|| {
                self.uncompared(
                    node,
                    "an unpacked array cannot be compared in a `case`".to_owned(),
                )
            }),
        }
    }

    /// Reports an expression of a generate `case` that no comparison reads,
    /// with the rule it breaks, and gives its place.
    fn uncompared(&mut self, node: &SyntaxNode, rule: String) -> TextRange {
        self.report(node, rule);
        node.text_range()
    }

    /// Reports an error of a constant expression at `range`.
    fn report_range(&mut self, range: TextRange, message: String) {
        let file = self.builder.file(self.scope);
        self.builder.diagnostics.push(Diagnostic::error(
            Code::Parameter,
            loc(file, range),
            message,
        ));
    }

    /// Reports a construct a constant expression holds that elaboration
    /// does not read yet.
    fn unsupported(&mut self, node: &SyntaxNode, what: &str) {
        let file = self.builder.scopes[self.scope].scope.file;
        self.builder.unsupported(
            node,
            file,
            Section::Typing,
            &format!("not supported yet in a constant expression: {what}"),
        );
    }
}

impl Expressions for Context<'_> {
    fn expression(&mut self, node: &SyntaxNode, target: Option<&DataType>) -> Read {
        let read = const_fn::expression(self, node, target, SELF);
        self.record(read)
    }

    fn written_type(&mut self, node: &SyntaxNode) -> Option<DataType> {
        let read = const_fn::type_in_building(self, node, |evaluator| {
            const_fn::written_type(evaluator, node)
        });
        self.builder.diagnostics.extend(read.diagnostics);
        self.builder.ran.extend(read.ran);
        read.found
    }

    fn unpacked_dimension(&mut self, node: &SyntaxNode) -> Option<ArrayDimension> {
        let read = const_fn::type_in_building(self, node, |evaluator| {
            const_fn::written_dimension(evaluator, node)
        });
        self.builder.diagnostics.extend(read.diagnostics);
        self.builder.ran.extend(read.ran);
        read.found
    }

    fn expression_in_width(&mut self, node: &SyntaxNode, width: Option<u32>) -> Read {
        let read = const_fn::expression_in_width(self, node, width);
        self.record(read)
    }

    fn lookup_at(&mut self, name: &str, at: &SyntaxNode) -> Option<Value> {
        const_fn::lookup_at(self, name, at).unwrap_or_else(|diagnostic| {
            self.builder.diagnostics.push(diagnostic);
            Some(Value::Error)
        })
    }

    fn report(&mut self, node: &SyntaxNode, message: String) {
        self.report_range(node.text_range(), message);
    }

    fn unsupported_type(&mut self, node: &SyntaxNode, what: &str) {
        let file = self.builder.scopes[self.scope].scope.file;
        self.builder.unsupported(
            node,
            file,
            Section::Parameters,
            &format!("not supported yet: {what}"),
        );
    }

    fn unsupported_typedef(&mut self, node: &SyntaxNode, what: &str) {
        let file = self.builder.scopes[self.scope].scope.file;
        self.builder.unsupported(
            node,
            file,
            Section::AggregateTypes,
            &format!("not supported yet: {what}"),
        );
    }
}

/// Each instantiation or generate declaration on the way to the root,
/// with its array or loop index. Alternatives with the same name have
/// distinct locations, even when they instantiate the same module.
type ScopeSites = Vec<(Loc, Vec<i128>)>;

struct CollectedDefparam {
    scope_sites: ScopeSites,
    /// An item whose index could not be read is already at a collected
    /// level, but still needs to bind in the next hierarchy.
    assignment: Option<usize>,
    diagnostics: Vec<Diagnostic>,
}

/// Hierarchical string replications, keyed by instance path and source site.
type StringCounts = BTreeSet<(Vec<ScopeSegment>, Loc)>;

struct Builder {
    scopes: Vec<ScopeState>,
    roots: Vec<ScopeId>,
    diagnostics: Vec<Diagnostic>,
    defparams: Vec<Defparam>,
    /// The defparam values by absolute target, `top.u0.P`: the last in
    /// source order wins (IEEE 1364-2005 §12.2.1).
    defparam_values: BTreeMap<Vec<ScopeSegment>, BTreeMap<String, DefparamValue>>,
    /// Stable assignment indices, including for scopes that leave and return.
    defparam_sites: BTreeMap<(Vec<ScopeSegment>, Loc), CollectedDefparam>,
    /// Assignments in traversal order, waiting for the implicit nets that
    /// their target indices may read.
    defparam_items: Vec<(ScopeId, SyntaxNode)>,
    /// The current hierarchy's traversal order determines override precedence.
    active_defparams: Vec<usize>,
    /// After the initial walk, collect new statements only at a settled level.
    collect_level: Option<usize>,
    /// The level of the shallowest uncollected statement in the current
    /// hierarchy.
    pending_defparam: Option<usize>,
    /// Declarations along the last resolved target path. A replacement
    /// under the same path does not inherit a discarded scope's override.
    defparam_targets: HashMap<usize, ScopeSites>,
    applied: HashSet<usize>,
    /// Whether this pass applies the overrides resolved by the previous pass.
    applying: bool,
    depth: usize,
    /// The functions checked by a constant expression, so that elaboration reads
    /// a function declaration it called and reports one it did not.
    ran: HashSet<Loc>,
    /// The parameters read while the hierarchy is built, by scope and index.
    reads: Vec<(ScopeId, usize)>,
    /// The preceding build's late uses of portless modules and those
    /// discovered in this build, by declaring instance and definition.
    suppressed: BTreeSet<(Vec<ScopeSegment>, usize)>,
    late_uses: BTreeSet<(Vec<ScopeSegment>, usize)>,
    /// The preceding build's string operands. A defparam can change the
    /// repeated type, so each defparam pass starts with an empty set.
    string_counts: StringCounts,
    /// The replications of this pass whose repeated value holds a
    /// hierarchical name, each with the scope of its connection.
    awaited_counts: Vec<(ScopeId, SyntaxNode)>,
}

impl Builder {
    fn declaration(
        &self,
        design: &super::Plan,
        scope: ScopeId,
        name: &str,
        reference: Option<Loc>,
    ) -> (Option<const_fn::Located>, Option<const_fn::Located>) {
        const_fn::find_declaration(design, scope, name, reference, |id| {
            self.named(id, name, reference)
        })
    }

    /// A scope, and the parameter, the typedef or the specparam it declares
    /// under `name`.
    fn named(
        &self,
        id: ScopeId,
        name: &str,
        reference: Option<Loc>,
    ) -> (&Scope, Option<const_fn::Declaration>) {
        let state = &self.scopes[id];
        let constant = const_fn::named_constant(
            name,
            state.scope.file,
            reference,
            state.params.iter().map(|p| &p.declared),
            state.specparams.iter().map(|p| &p.declared),
        );
        (&state.scope, constant)
    }

    /// Whether a package supplies `name` where `at` reads it in `scope`.
    fn reads_package(&self, design: &Plan, scope: ScopeId, name: &str, at: Loc) -> bool {
        design.package_definitions().next().is_some()
            && self
                .declaration(design, scope, name, Some(at))
                .0
                .is_some_and(|(owner, _)| {
                    matches!(self.scopes[owner].scope.kind, ScopeKind::Package { .. })
                })
    }

    /// Builds the scope of each package before the instances that read it,
    /// so that the scope of a package is its position among the packages.
    fn build_packages(&mut self, design: &Plan) {
        for definition in design.package_definitions() {
            let package = &design.definitions[definition];
            let id = self.push_scope(Scope {
                items: super::body_items(&package.items).collect(),
                node: Some(package.node.clone()),
                ..Scope::new(
                    ScopeSegment::new(package.name.clone(), []),
                    ScopeKind::Package { definition },
                    None,
                    package.file,
                )
            });
            self.scopes[id].definition = Some(definition);
            self.scopes[id].params = package
                .params
                .iter()
                .cloned()
                .map(ParamState::new)
                .collect();
        }
        for id in 0..self.scopes.len() {
            self.resolve_all(design, id);
        }
    }

    /// A rebuild reads the counts of hierarchical strings at their source
    /// positions, including any nested replication in a count. Check the
    /// whole set again, since a newly built scope or net can hide a string.
    fn pass(&mut self, design: &super::Plan, roots: &[usize]) {
        self.string_counts.clear();
        let mut retractions = BTreeSet::new();
        let mut cyclic = StringCounts::new();
        loop {
            self.build(design, roots);
            let previous = std::mem::take(&mut self.string_counts);
            self.settle_string_counts(design, &cyclic);
            if previous == self.string_counts {
                break;
            }
            // Growth alone is bounded by the number of replication sites.
            // Seeing the same set lose a count twice means it depends on
            // its own declaration. Leave that count out and settle the rest.
            if !previous.is_subset(&self.string_counts) && !retractions.insert(previous.clone()) {
                cyclic.extend(previous.difference(&self.string_counts).cloned());
                retractions.clear();
            }
        }
        for (_, at) in cyclic {
            self.diagnostics.push(Diagnostic::error(
                Code::Parameter,
                at,
                "the type of the repeated value depends on the implicit net of its count",
            ));
        }
        // Bind a new site's indices only in the settled hierarchy. A
        // provisional build can lack a count net and would cache a failed
        // index for all subsequent passes. Earlier bindings stay fixed.
        self.active_defparams.clear();
        self.pending_defparam = None;
        for defparam in &mut self.defparams {
            defparam.gone = true;
        }
        for (scope, item) in std::mem::take(&mut self.defparam_items) {
            self.defparam(design, scope, &item);
        }
    }

    /// A later implicit sibling may instantiate an earlier one, even
    /// through several other modules (§23.4). Rebuild only when an active
    /// use changes an earlier decision. Discard provisional diagnostics,
    /// connections and defparams together with their scopes.
    fn build(&mut self, design: &Plan, roots: &[usize]) {
        self.late_uses.clear();
        let mut seen = BTreeSet::new();
        loop {
            self.suppressed = std::mem::take(&mut self.late_uses);
            self.build_once(design, roots);
            let Some(&(_, changed)) = self.suppressed.symmetric_difference(&self.late_uses).next()
            else {
                break;
            };
            if !seen.insert(std::mem::take(&mut self.suppressed)) {
                // An implicit child that causes its own suppression has
                // no stable hierarchy. Keep an existing recursion report.
                if !self.diagnostics.iter().any(|d| d.code == Code::Recursion) {
                    let module = &design.definitions[changed];
                    self.diagnostics.push(Diagnostic::error(
                        Code::Recursion,
                        loc(module.file, module.node.text_range()),
                        format!(
                            "implicit instantiation of `{}` depends on itself",
                            module.name
                        ),
                    ));
                }
                break;
            }
        }
    }

    fn build_once(&mut self, design: &Plan, roots: &[usize]) {
        self.scopes.clear();
        self.roots.clear();
        self.diagnostics.clear();
        self.ran.clear();
        self.reads.clear();
        self.applied.clear();
        self.defparam_items.clear();
        self.awaited_counts.clear();
        self.build_packages(design);
        for &definition in roots {
            let name = design.definitions[definition].name.clone();
            self.instantiate(
                design,
                None,
                Site {
                    segment: ScopeSegment::new(name, []),
                    definition,
                    declaring_instance: None,
                    overrides: &[],
                    root: true,
                    node: None,
                    instantiation: None,
                    element: None,
                },
            );
        }
    }

    fn push_scope(&mut self, scope: Scope) -> ScopeId {
        let id = self.scopes.len();
        if let Some(parent) = scope.parent {
            self.scopes[parent].scope.children.push(id);
        }
        self.scopes.push(ScopeState {
            scope,
            params: Vec::new(),
            specparams: Vec::new(),
            generate_counter: 0,
            declared_names: HashSet::new(),
            definition: None,
            explicit_nested: HashSet::new(),
        });
        id
    }

    fn pop_scope(&mut self, id: ScopeId) {
        if let Some(parent) = self.scopes[id].scope.parent {
            self.scopes[parent]
                .scope
                .children
                .retain(|child| *child != id);
        }
        self.scopes.pop();
    }

    fn scope_path(&self, scope: ScopeId) -> Vec<&ScopeSegment> {
        scope_path(scope, |id| &self.scopes[id].scope)
    }

    fn scope_key(&self, scope: ScopeId) -> Vec<ScopeSegment> {
        self.scope_path(scope).into_iter().cloned().collect()
    }

    /// The instantiation or generate declaration for each step up to the root.
    fn scope_sites(&self, scope: ScopeId) -> ScopeSites {
        std::iter::successors(Some(scope), |&id| self.scopes[id].scope.parent)
            .filter_map(|id| {
                let scope = &self.scopes[id].scope;
                let at = loc(self.file(scope.parent?), scope.node.as_ref()?.text_range());
                Some((at, scope.indices().to_vec()))
            })
            .collect()
    }

    fn path(&self, scope: ScopeId) -> String {
        render_path(self.scope_path(scope))
    }

    fn report(&mut self, node: &SyntaxNode, file: usize, message: String) {
        self.diagnostics.push(Diagnostic::error(
            Code::Parameter,
            loc(file, node.text_range()),
            message,
        ));
    }

    fn unsupported(&mut self, node: &SyntaxNode, file: usize, section: Section, message: &str) {
        self.diagnostics.push(
            Diagnostic::error(Code::Unsupported, loc(file, node.text_range()), message)
                .in_section(section),
        );
    }

    fn file(&self, scope: ScopeId) -> usize {
        self.scopes[scope].scope.file
    }

    /// Isolate calls made by one computation, including its parameter reads.
    fn collect_calls<T>(&mut self, evaluate: impl FnOnce(&mut Self) -> T) -> (T, HashSet<Loc>) {
        let outer = std::mem::take(&mut self.ran);
        let result = evaluate(self);
        (result, std::mem::replace(&mut self.ran, outer))
    }

    /// Isolate the parameters one computation reads, as [`Self::collect_calls`]
    /// isolates its calls.
    fn collect_reads<T>(
        &mut self,
        evaluate: impl FnOnce(&mut Self) -> T,
    ) -> (T, Vec<(ScopeId, usize)>) {
        let outer = std::mem::take(&mut self.reads);
        let result = evaluate(self);
        (result, std::mem::replace(&mut self.reads, outer))
    }

    fn resolve(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        index: usize,
        at: Option<&SyntaxNode>,
    ) {
        if self.scopes[scope].params[index].resolved.is_none() {
            let (_, reads) = self.collect_reads(|builder| {
                if builder.applying {
                    builder.resolve_parameter(design, scope, index, at);
                } else {
                    let (_, ran) = builder.collect_calls(|builder| {
                        builder.resolve_parameter(design, scope, index, at)
                    });
                    builder.scopes[scope].params[index].ran = ran;
                }
            });
            self.scopes[scope].params[index].reads = reads;
        }
        self.ran.extend(&self.scopes[scope].params[index].ran);
        self.reads.push((scope, index));
    }

    fn resolve_parameter(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        index: usize,
        at: Option<&SyntaxNode>,
    ) {
        let name = self.scopes[scope].params[index].declared.name.clone();
        if self.scopes[scope].params[index].resolving {
            let at = at
                .cloned()
                .unwrap_or_else(|| self.scopes[scope].params[index].declared.decl.clone());
            self.report(
                &at,
                self.file(scope),
                format!("`{name}` is used in its own definition"),
            );
            self.scopes[scope].params[index].resolved = Some(Value::Error);
            return;
        }
        self.scopes[scope].params[index].resolving = true;
        let param = &self.scopes[scope].params[index];
        let given = param.given.clone();
        let default = param.declared.default.clone();
        let ty = param.declared.ty.clone();
        let decl = param.declared.decl.clone();
        // A message for a value names the module that declares the
        // parameter; one for a missing value names the instance.
        let module = match self.scopes[scope].scope.kind {
            ScopeKind::Instance { definition } => design.definitions[definition].name.clone(),
            _ => self.scopes[scope].scope.name.clone(),
        };
        let instance = self.scopes[scope].scope.name.clone();
        let mut cx = Context {
            builder: self,
            design,
            scope,
            in_specparam: false,
        };
        let ty = param::resolve_param_type(&mut cx, &ty, &decl);
        if !cx.builder.applying {
            // resolve() isolated this parameter's calls. Only its type has been read so far.
            cx.builder.scopes[scope].params[index]
                .type_calls
                .extend(&cx.builder.ran);
        }
        let of = (name.as_str(), module.as_str());

        // An override is read where the instantiation is, a default where the
        // parameter stands. Convert a stored defparam using the type resolved
        // here, since another defparam can change its bounds.
        let value = match given {
            Some(Given::Defparam {
                value,
                inferred,
                displaced,
                ..
            }) => {
                if let Some((displaced, scope)) = displaced {
                    // Check the displaced override for errors and constant
                    // calls. Its reads cannot affect the defparam's value.
                    cx.builder.collect_reads(|builder| {
                        let mut cx = Context {
                            builder,
                            design,
                            scope,
                            in_specparam: false,
                        };
                        param::evaluate(&mut cx, &displaced, &ty, of);
                    });
                }
                let value = param::convert(&mut cx, value, &ty, &decl);
                Some((value, inferred))
            }
            Some(Given::Instance { value, scope }) => {
                let mut cx = Context {
                    builder: self,
                    design,
                    scope,
                    in_specparam: false,
                };
                Some(param::evaluate(&mut cx, &value, &ty, of))
            }
            None => default.map(|node| {
                if matches!(ty, ResolvedType::Error) {
                    return (Value::Error, None);
                }
                let mut cx = Context {
                    builder: self,
                    design,
                    scope,
                    in_specparam: false,
                };
                match node.kind() {
                    DATA_TYPE => (param::data_type(&mut cx, &node), None),
                    TYPEDEF_DECL => (param::typedef_type(&mut cx, &node), None),
                    _ => param::evaluate(&mut cx, &node, &ty, of),
                }
            }),
        };
        let (value, inferred) = match value {
            None => {
                let state = &self.scopes[scope];
                let at = state.scope.node.clone().unwrap_or_else(|| decl.clone());
                let file = if state.scope.node.is_some() {
                    state
                        .scope
                        .parent
                        .map_or(state.scope.file, |parent| self.file(parent))
                } else {
                    self.file(scope)
                };
                self.report(
                    &at,
                    file,
                    format!("parameter `{name}` has no value: `{instance}` gives no override and the declaration has no default"),
                );
                (Value::Error, None)
            }
            Some(found) => found,
        };
        let ty = ty.with_value(inferred);
        let param = &mut self.scopes[scope].params[index];
        param.resolving = false;
        param.ty = ty;
        param.resolved = Some(value);
    }

    fn resolve_all(&mut self, design: &super::Plan, scope: ScopeId) {
        for index in 0..self.scopes[scope].params.len() {
            self.resolve(design, scope, index, None);
        }
        for index in 0..self.scopes[scope].specparams.len() {
            self.resolve_specparam(design, scope, index, None);
        }
    }

    /// Resolve a declared range before the initializer so a fixed-size
    /// query can use the type without depending on the specparam's value.
    fn resolve_specparam_type(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        index: usize,
    ) -> ResolvedType {
        let specparam = &mut self.scopes[scope].specparams[index];
        if let Some(ty) = &specparam.ty {
            return ty.clone();
        }
        let declared = specparam.declared.clone();
        if specparam.resolving_type {
            self.report(
                &declared.decl,
                self.file(scope),
                format!("`{}` is used in its own type", declared.name),
            );
            return ResolvedType::Error;
        }
        specparam.resolving_type = true;
        let ty = param::resolve_param_type(
            &mut Context {
                builder: self,
                design,
                scope,
                in_specparam: false,
            },
            &declared.ty,
            &declared.decl,
        );
        let specparam = &mut self.scopes[scope].specparams[index];
        specparam.resolving_type = false;
        specparam.ty = Some(ty.clone());
        ty
    }

    /// Evaluates a specparam where it is declared (IEEE 1364-2005 §3.12):
    /// its range, then its expression. The expression may read the
    /// parameters of the scope and the other specparams of it; where any
    /// other constant expression reads the specparam, the reader reports it.
    /// `at` is where the specparam was read, for the report of a cycle.
    fn resolve_specparam(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        index: usize,
        at: Option<&SyntaxNode>,
    ) {
        if self.scopes[scope].specparams[index].resolved.is_some() {
            return;
        }
        let name = self.scopes[scope].specparams[index].declared.name.clone();
        if self.scopes[scope].specparams[index].resolving {
            let at = at
                .cloned()
                .unwrap_or_else(|| self.scopes[scope].specparams[index].declared.decl.clone());
            self.report(
                &at,
                self.file(scope),
                format!("`{name}` is used in its own definition"),
            );
            self.scopes[scope].specparams[index].resolved = Some(Value::Error);
            return;
        }
        self.scopes[scope].specparams[index].resolving = true;
        let declared = self.scopes[scope].specparams[index].declared.clone();
        let module = match self.scopes[scope].scope.kind {
            ScopeKind::Instance { definition } => design.definitions[definition].name.clone(),
            _ => self.scopes[scope].scope.name.clone(),
        };
        let ty = self.resolve_specparam_type(design, scope, index);
        let mut cx = Context {
            builder: self,
            design,
            scope,
            in_specparam: true,
        };
        let value = match declared.default {
            // A range that could not be read was reported where it stands.
            Some(node) if !matches!(ty, ResolvedType::Error) => Some(param::evaluate(
                &mut cx,
                &node,
                &ty,
                (name.as_str(), module.as_str()),
            )),
            Some(_) => Some((Value::Error, None)),
            None => None,
        };
        let value = value.unwrap_or_else(|| {
            self.report(
                &declared.decl,
                self.file(scope),
                format!("the specparam `{name}` has no value"),
            );
            (Value::Error, None)
        });
        // A specparam with no written type takes the type of its value.
        let ty = ty.with_value(value.1);
        let specparam = &mut self.scopes[scope].specparams[index];
        specparam.resolving = false;
        specparam.ty = Some(ty);
        specparam.resolved = Some(value.0);
    }

    fn instantiate(&mut self, design: &super::Plan, parent: Option<ScopeId>, site: Site<'_>) {
        let Site {
            segment,
            definition,
            declaring_instance,
            overrides,
            root,
            node,
            instantiation,
            element,
        } = site;
        let module = &design.definitions[definition];
        if module.params.is_empty() {
            let mut ancestor = parent;
            while let Some(id) = ancestor {
                let scope = &self.scopes[id].scope;
                // Even without parameters of its own, a nested module can
                // select different branches in another declaring instance.
                if self.scopes[id].definition == Some(definition)
                    && scope.declaring_instance == declaring_instance
                {
                    let file = self.file(parent.expect("recursive instance has a parent"));
                    let location = node
                        .as_ref()
                        .expect("recursive instance has a source node")
                        .child_node(NAME)
                        .map_or_else(
                            || node.as_ref().unwrap().text_range(),
                            |name| name.text_range(),
                        );
                    self.diagnostics.push(Diagnostic::error(
                        Code::Recursion,
                        loc(file, location),
                        format!("the module `{}` instantiates itself", module.name),
                    ));
                    return;
                }
                ancestor = scope.parent;
            }
        }
        if self.depth >= MAX_DEPTH {
            let file = parent.map_or(design.definitions[definition].file, |parent| {
                self.file(parent)
            });
            let node = node.unwrap_or_else(|| design.files[file].parse.syntax());
            self.diagnostics.push(Diagnostic::error(
                Code::Recursion,
                loc(file, node.text_range()),
                format!("`{segment}` instantiates a module more than {MAX_DEPTH} levels deep"),
            ));

            return;
        }
        let kind = if root {
            ScopeKind::Top
        } else {
            ScopeKind::Instance { definition }
        };
        let id = self.push_scope(Scope {
            instantiation,
            node,
            element,
            declaring_instance,
            ..Scope::new(segment, kind, parent, design.definitions[definition].file)
        });
        if root {
            self.roots.push(id);
        }
        self.scopes[id].definition = Some(definition);
        if module.is_nested_program() {
            return;
        }
        self.scopes[id].params = design.definitions[definition]
            .params
            .iter()
            .cloned()
            .map(ParamState::new)
            .collect();
        self.scopes[id].specparams = design.definitions[definition]
            .specparams
            .iter()
            .cloned()
            .map(SpecparamState::new)
            .collect();
        if !overrides.is_empty() {
            debug_assert!(parent.is_some());
            if let Some(parent) = parent {
                self.apply_overrides(id, parent, overrides, &design.definitions[definition]);
            }
        }
        if self.applying {
            self.apply_defparams(id);
        }
        let definition = &design.definitions[definition];
        self.scopes[id]
            .declared_names
            .extend(definition.port_names.iter().cloned());
        // An unnamed generate block must avoid every local name (§27.6),
        // even one declared later.
        self.scopes[id]
            .declared_names
            .extend(definition.nested.keys().cloned());
        let items = super::body_items(&definition.items).collect::<Vec<_>>();
        self.depth += 1;
        self.elab_items(design, id, &items);
        if !definition.implicit_candidates.is_empty() {
            self.implicit_children(design, id, &definition.implicit_candidates);
            // Lower connections and declarations in source order.
            let mut children = std::mem::take(&mut self.scopes[id].scope.children);
            children.sort_by_key(|&child| {
                self.scopes[child]
                    .scope
                    .node
                    .as_ref()
                    .map(|n| n.text_range().start)
            });
            self.scopes[id].scope.children = children;
        }
        self.depth -= 1;
    }

    fn implicit_children(&mut self, design: &Plan, owner: ScopeId, candidates: &[usize]) {
        let mut considered = Vec::new();
        for &child in candidates {
            if self.scopes[owner].explicit_nested.contains(&child) {
                continue;
            }
            considered.push(child);
            if !self.suppressed.is_empty()
                && self.suppressed.contains(&(self.scope_key(owner), child))
            {
                continue;
            }
            let local = &design.definitions[child];
            self.instantiate(
                design,
                Some(owner),
                Site {
                    segment: ScopeSegment::new(&local.name, []),
                    definition: child,
                    declaring_instance: Some(owner),
                    overrides: &[],
                    root: false,
                    node: Some(local.node.clone()),
                    instantiation: None,
                    element: None,
                },
            );
        }
        // Removing one provisional child can also remove its uses of
        // other siblings. Retain only uses still active in this build.
        for child in considered {
            if self.scopes[owner].explicit_nested.contains(&child) {
                self.late_uses.insert((self.scope_key(owner), child));
            }
        }
    }

    fn apply_overrides(
        &mut self,
        id: ScopeId,
        parent: ScopeId,
        overrides: &[Override],
        definition: &super::Definition,
    ) {
        let module = &definition.name;
        let file = self.file(parent);
        let positional_params: Vec<_> = self.scopes[id]
            .params
            .iter()
            .enumerate()
            .filter(|(_, param)| {
                !param.declared.local && (!definition.has_parameter_ports || param.declared.header)
            })
            .map(|(index, _)| index)
            .collect();
        let count = positional_params.len();
        let mut positional = positional_params.into_iter();
        let mut seen = HashSet::new();
        for override_value in overrides {
            let found = match &override_value.name {
                None => positional.next(),
                // A typedef is no parameter (IEEE 1800-2017 §6.18, §23.10).
                Some(name) => self.scopes[id]
                    .params
                    .iter()
                    .position(|param| !param.declared.typedef && param.declared.name == *name),
            };
            let Some(index) = found else {
                let message = match &override_value.name {
                    None => {
                        format!("too many parameter overrides: `{module}` takes at most {count}")
                    }
                    Some(name) => format!("no parameter named `{name}` in `{module}`"),
                };
                self.report(&override_value.node, file, message);
                continue;
            };
            let param = &mut self.scopes[id].params[index];
            let name = param.declared.name.clone();
            if param.declared.local {
                self.report(
                    &override_value.node,
                    file,
                    format!("`{name}` is a localparam of `{module}` and cannot be overridden"),
                );
            } else if !seen.insert(index) {
                self.report(
                    &override_value.node,
                    file,
                    format!("the parameter `{name}` is overridden twice"),
                );
            } else if let Some(value) = &override_value.value {
                param.given = Some(Given::Instance {
                    value: value.clone(),
                    scope: parent,
                });
                param.origin = if override_value.name.is_some() {
                    Origin::Named
                } else {
                    Origin::Positional
                };
                param.origin_node = Some((value.clone(), file));
            }
        }
    }

    fn apply_defparams(&mut self, id: ScopeId) {
        let Some(values) = self.defparam_values.get(&self.scope_key(id)) else {
            return;
        };
        let sites = self.scope_sites(id);
        for param in &mut self.scopes[id].params {
            if let Some((index, value, inferred)) = values.get(&param.declared.name) {
                if self.defparam_targets.get(index) != Some(&sites) {
                    continue;
                }
                self.applied.insert(*index);
                let displaced = match param.given.take() {
                    Some(Given::Instance { value, scope }) => Some((value, scope)),
                    _ => None,
                };
                param.given = Some(Given::Defparam {
                    index: *index,
                    value: value.clone(),
                    inferred: inferred.clone(),
                    displaced,
                });
                param.origin = Origin::Defparam;
                let defparam = &self.defparams[*index];
                self.ran.extend(&defparam.ran);
                param.origin_node = Some((defparam.expr.clone(), defparam.file));
            }
        }
    }

    fn elab_items(&mut self, design: &super::Plan, scope: ScopeId, items: &[GenerateKind]) {
        let file = self.file(scope);
        self.scopes[scope].scope.items = items.to_vec();
        // Local definitions, instance names and generate labels share
        // the enclosing body's namespace (§3.13).
        let mut scope_names = self.scopes[scope]
            .definition
            .map(|id| design.definitions[id].nested.keys().cloned().collect())
            .unwrap_or_default();
        let mut duplicates = HashSet::new();
        let specparam_names: HashMap<_, _> = self.scopes[scope]
            .specparams
            .iter()
            .rev()
            .map(|state| (state.declared.name.clone(), state.declared.decl.clone()))
            .collect();
        for item in items {
            if let Some(node) = generate_construct(item) {
                // Alternatives of a single conditional may use the same name.
                let mut names = BTreeMap::new();
                visit_generate_names(node, &mut |name, block| {
                    names
                        .entry(super::simple_name(name))
                        .or_insert_with(|| block.clone());
                });
                for (name, block) in names {
                    let collision =
                        self.specparam_name_collision(scope, &specparam_names, &name, &block);
                    if !self.reserve_scope_name(scope, &mut scope_names, &name, node) || collision {
                        duplicates.insert(node.text_range());
                    }
                }
                continue;
            }
            if let GenerateKind::Item(item) = item {
                self.check_specparam_names(scope, &specparam_names, item);
            }
            let state = &mut self.scopes[scope];
            match item {
                GenerateKind::CheckerItem(_) => {}
                GenerateKind::Item(item) => match item {
                    Item::Param(decl) if matches!(state.scope.kind, ScopeKind::Generate { .. }) => {
                        for declared in param::collect(decl, false) {
                            if self.scopes[scope]
                                .params
                                .iter()
                                .any(|param| param.declared.name == declared.name)
                            {
                                self.report(
                                    &declared.decl,
                                    file,
                                    format!(
                                        "the parameter `{}` is declared twice in this scope",
                                        declared.name,
                                    ),
                                );
                            } else {
                                self.scopes[scope].params.push(ParamState::new(declared));
                            }
                        }
                    }
                    Item::Typedef(decl)
                        if matches!(state.scope.kind, ScopeKind::Generate { .. }) =>
                    {
                        if let Some(declared) = param::collect_typedef(decl) {
                            if self.scopes[scope]
                                .params
                                .iter()
                                .any(|param| param.declared.name == declared.name)
                            {
                                self.report(
                                    &param::declared_at(&declared),
                                    file,
                                    format!("`{}` is declared twice in this scope", declared.name,),
                                );
                            } else {
                                self.scopes[scope].params.push(ParamState::new(declared));
                            }
                        }
                    }
                    Item::Genvar(node) => {
                        for name in node
                            .child_nodes(DECL_ITEM)
                            .filter_map(|item| item.first_token_text().map(super::simple_name))
                        {
                            state.declared_names.insert(name.clone());
                            state.scope.genvars.push(name);
                        }
                    }
                    Item::Process(node) => {
                        state.declared_names.extend(
                            super::block_names(node).iter().filter_map(|label| {
                                label.first_token_text().map(super::simple_name)
                            }),
                        );
                        state.scope.processes.push(node.clone());
                    }
                    Item::Instantiation(inst) => {
                        for instance in inst.instances() {
                            if let Some(name) = instance.name() {
                                let node = instance.syntax();
                                let collision = self.specparam_name_collision(
                                    scope,
                                    &specparam_names,
                                    name,
                                    node,
                                );
                                if !self.reserve_scope_name(scope, &mut scope_names, name, node)
                                    || collision
                                {
                                    duplicates.insert(node.text_range());
                                }
                            }
                        }
                    }
                    _ => {
                        let node = item.syntax();
                        state.declared_names.extend(
                            node.child_nodes(DECL_ITEM)
                                .filter_map(ast::DeclItem::cast)
                                .filter_map(|decl| decl.name().map(super::simple_name)),
                        );
                        if let Some(name) = node.child_text(NAME) {
                            state.declared_names.insert(super::simple_name(name));
                        }
                    }
                },
                _ => unreachable!("generate constructs were handled above"),
            }
        }
        let state = &mut self.scopes[scope];
        state
            .declared_names
            .extend(state.params.iter().map(|param| param.declared.name.clone()));
        state.declared_names.extend(specparam_names.into_keys());
        if let ScopeKind::Generate {
            genvar: Some((name, _)),
            ..
        } = &state.scope.kind
        {
            state.declared_names.insert(name.clone());
        }
        // Type queries in parameters and generate controls already need
        // the nets that preceding assignments and connections declare.
        Context {
            builder: self,
            design,
            scope,
            in_specparam: false,
        }
        .collect_implicit_nets(items);
        self.resolve_all(design, scope);
        for item in items {
            if generate_construct(item).is_some_and(|node| duplicates.contains(&node.text_range()))
            {
                self.scopes[scope].generate_counter += 1;
                continue;
            }
            match item {
                GenerateKind::Item(Item::GenerateConstruct(node)) => {
                    self.generate(design, scope, node.clone(), None)
                }
                GenerateKind::Item(Item::Instantiation(inst)) => {
                    self.instantiation(design, scope, inst, &duplicates)
                }
                GenerateKind::Item(Item::Defparam(dp)) => {
                    self.defparam_items
                        .extend(dp.items().map(|item| (scope, item)));
                }
                GenerateKind::Item(Item::Bind(node)) => self.unsupported(
                    node,
                    file,
                    Section::Bind,
                    "not supported yet: a bind directive",
                ),
                GenerateKind::Item(_) => {}
                nested => self.generate_kind(
                    design,
                    scope,
                    nested.clone(),
                    None,
                    GenerateConstruct::Block,
                ),
            }
        }
    }

    /// Object redeclarations are diagnosed when lowering objects. These names
    /// occupy the same module namespace but do not become objects.
    fn check_specparam_names(
        &mut self,
        scope: ScopeId,
        specparams: &HashMap<String, SyntaxNode>,
        item: &Item,
    ) {
        if specparams.is_empty() {
            return;
        }
        if let Item::Process(process) = item {
            // Keep the plan's diagnostic as well as the lowering pass's
            // namespace check. Lowering supplies its own duplicate note.
            for label in super::block_names(process) {
                let Some(name) = label.first_token_text().map(super::simple_name) else {
                    continue;
                };
                let Some(specparam) = specparams.get(&name) else {
                    continue;
                };
                let file = self.file(scope);
                let [first, later] = {
                    let mut locations = [
                        loc(file, label.text_range()),
                        loc(
                            file,
                            specparam
                                .child_node(NAME)
                                .unwrap_or_else(|| specparam.clone())
                                .text_range(),
                        ),
                    ];
                    locations.sort();
                    locations
                };
                self.diagnostics.push(
                    Diagnostic::error(
                        Code::Duplicate,
                        later,
                        format!("`{name}` is declared twice in one scope"),
                    )
                    .with_note(first, "it was declared here"),
                );
            }
            return;
        }
        let mut check = |node: &SyntaxNode| {
            if let Some(name) = node.first_token_text() {
                self.specparam_name_collision(scope, specparams, name, node);
            }
        };
        match item {
            Item::Genvar(node) => {
                for decl in node.child_nodes(DECL_ITEM) {
                    check(&decl.child_node(NAME).unwrap_or(decl));
                }
            }
            Item::Process(_)
            | Item::Param(_)
            | Item::Specparam(_)
            | Item::Net(_)
            | Item::Var(_)
            | Item::Port(_)
            | Item::Event(_)
            | Item::Instantiation(_) => {}
            _ => {
                if let Some(name) = item.syntax().child_node(NAME) {
                    check(&name);
                }
            }
        }
    }

    fn specparam_name_collision(
        &mut self,
        scope: ScopeId,
        specparams: &HashMap<String, SyntaxNode>,
        name: &str,
        declaration: &SyntaxNode,
    ) -> bool {
        let name = super::simple_name(name);
        let Some(specparam) = specparams.get(&name) else {
            return false;
        };
        let later = if declaration.text_range().start < specparam.text_range().start {
            specparam
        } else {
            declaration
        };
        let at = later.child_node(NAME).unwrap_or_else(|| later.clone());
        self.report(
            &at,
            self.file(scope),
            format!(
                "`{name}` is declared twice in the scope `{}`",
                self.path(scope)
            ),
        );
        true
    }

    fn reserve_scope_name(
        &mut self,
        scope: ScopeId,
        scope_names: &mut HashSet<String>,
        name: &str,
        node: &SyntaxNode,
    ) -> bool {
        let key = super::simple_name(name);
        if scope_names.insert(key.clone()) {
            self.scopes[scope].declared_names.insert(key);
            true
        } else {
            self.report(
                node,
                self.file(scope),
                format!(
                    "`{name}` is declared twice in the scope `{}`",
                    self.path(scope),
                ),
            );
            false
        }
    }

    fn implicit_generate_name(&self, scope: ScopeId, number: u32) -> String {
        // An implicit net occupies its name as a declared one does (§27.6).
        let state = &self.scopes[scope];
        let taken = |name: &str| {
            state.declared_names.contains(name) || state.scope.implicit_nets.contains_key(name)
        };
        let mut digits = number.to_string();
        while taken(&format!("genblk{digits}")) {
            digits.insert(0, '0');
        }
        format!("genblk{digits}")
    }

    /// An X/Z condition takes the false arm. An unevaluable expression leaves
    /// the hierarchy incomplete and carries the location of the condition.
    fn generate_truth(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        node: &SyntaxNode,
    ) -> Result<bool, TextRange> {
        let mut cx = Context {
            builder: self,
            design,
            scope,
            in_specparam: false,
        };
        cx.condition(node).map(|truth| truth.unwrap_or(false))
    }

    fn generate(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        node: SyntaxNode,
        number: Option<u32>,
    ) {
        let number = number.unwrap_or_else(|| {
            self.scopes[scope].generate_counter += 1;
            self.scopes[scope].generate_counter
        });
        if let Err(range) = self.select_generate(design, scope, &node, number) {
            self.scopes[scope].scope.incomplete_generates.push(range);
        }
    }

    fn select_generate(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        node: &SyntaxNode,
        number: u32,
    ) -> Result<(), TextRange> {
        let file = self.file(scope);
        match node.kind() {
            GENERATE_IF => {
                let generate = ast::GenerateIf::from_syntax(node.clone());
                // An ambiguous condition takes the else branch, as a false one does.
                let condition = generate.condition().ok_or(node.text_range())?;
                let active = self
                    .generate_truth(design, scope, &condition)
                    .unwrap_or_else(|range| {
                        self.scopes[scope].scope.incomplete_generates.push(range);
                        false
                    });
                let chosen = if active {
                    generate.then_item()
                } else {
                    generate.else_item()
                };
                if let Some(item) = chosen {
                    self.generate_item(design, scope, item, Some(number), GenerateConstruct::If);
                }
            }
            GENERATE_CASE => {
                let generate = ast::GenerateCase::from_syntax(node.clone());
                let selector_node = generate.selector().ok_or(node.text_range())?;
                let mut cx = Context {
                    builder: self,
                    design,
                    scope,
                    in_specparam: false,
                };
                let mut default = None;
                let mut items = Vec::new();
                for arm in generate.arms() {
                    let item = arm.child_node(GENERATE_ITEM);
                    if arm.kind() == CASE_DEFAULT {
                        default = item;
                        continue;
                    }
                    for pattern in ast::CaseItem::from_syntax(arm).patterns() {
                        items.push((pattern, item.clone()));
                    }
                }
                let expressions: Vec<_> = std::iter::once(&selector_node)
                    .chain(items.iter().map(|(pattern, _)| pattern))
                    .collect();
                // The items after the first that matches are not read.
                let mut chosen = None;
                if let Some(selected) = const_fn::case_of_types(&mut cx, &expressions) {
                    chosen = selected?.map(|index| items[index].1.clone());
                } else {
                    let types = const_fn::case_types(&mut cx, &expressions);
                    let comparison = CaseComparison::of(&types).map_err(|index| {
                        cx.uncompared(expressions[index], CaseComparison::refused(&types, index))
                    })?;
                    let selector = cx.compared(&selector_node, comparison)?;
                    for (pattern, item) in &items {
                        let value = cx.compared(pattern, comparison)?;
                        if comparison
                            .matches(&selector, &value, DontCares::None)
                            .ok_or_else(|| {
                                cx.uncompared(
                                    pattern,
                                    "an arm of a generate `case` cannot be compared with its selector"
                                        .to_owned(),
                                )
                            })?
                        {
                            chosen = Some(item.clone());
                            break;
                        }
                    }
                }
                if let Some(item) = chosen.unwrap_or(default) {
                    self.generate_item(
                        design,
                        scope,
                        ast::GenerateItem::from_syntax(item),
                        Some(number),
                        GenerateConstruct::Case,
                    );
                }
            }
            GENERATE_FOR => self.generate_for(design, scope, node, number)?,
            _ => self.report(node, file, "this generate construct is not read".to_owned()),
        }
        Ok(())
    }

    fn generate_for(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        node: &SyntaxNode,
        number: u32,
    ) -> Result<(), TextRange> {
        let file = self.file(scope);
        let generate = ast::GenerateFor::from_syntax(node.clone());
        let spec = generate.spec().ok_or(node.text_range())?;
        let mut parts = spec.children().filter(|part| part.kind() != ERROR);
        let (Some(init), Some(condition), Some(step)) = (parts.next(), parts.next(), parts.next())
        else {
            self.report(
                node,
                file,
                "an incomplete loop generate construct".to_owned(),
            );
            return Err(spec.text_range());
        };
        let init = ast::BlockingAssign::from_syntax(init);
        let (Some(init_lvalue), Some(init_value)) = (init.lvalue(), init.value()) else {
            return Err(spec.text_range());
        };
        let Some(variable) = lvalue_name(init_lvalue.syntax()) else {
            self.report(
                &init_lvalue.syntax().clone(),
                file,
                "the initial assignment of the loop generate construct names no variable"
                    .to_owned(),
            );
            return Err(spec.text_range());
        };
        let step = ast::BlockingAssign::from_syntax(step);
        if step
            .lvalue()
            .and_then(|lvalue| lvalue_name(lvalue.syntax()))
            .as_deref()
            != Some(variable.as_str())
        {
            self.report(
                step.syntax(),
                file,
                format!("the step of the loop generate construct shall assign `{variable}`"),
            );
            return Err(spec.text_range());
        }
        if parts.next().is_some() {
            self.report(
                &spec,
                file,
                "a loop generate construct takes one assignment in its initialization and one in \
                 its step (IEEE 1364-2005 §12.4.1; IEEE 1800 §27.4)"
                    .to_owned(),
            );
            return Err(spec.text_range());
        }
        let Some(operator) = step
            .syntax()
            .children_with_tokens()
            .filter_map(SyntaxElement::into_token)
            .find(|token| !token.is_trivia())
            .map(|token| token.kind())
        else {
            self.report(
                step.syntax(),
                file,
                "a loop generate step without an operator".to_owned(),
            );
            return Err(spec.text_range());
        };
        // The index is a genvar, declared in the initialization or before (IEEE 1364-2005 §12.4.1).
        let declared = init
            .syntax()
            .descendant_tokens()
            .any(|token| token.kind() == KW_genvar)
            || self.is_genvar(scope, &variable);
        if !declared {
            self.report(
                node,
                file,
                format!("`{variable}` is not a genvar: the index of a loop generate construct shall be one"),
            );
            return Err(spec.text_range());
        }
        // The index is an implicit localparam inside each block of the loop,
        // so a loop nested in the body cannot use it too, whatever the
        // number of iterations: the nesting is a property of the source
        // (IEEE 1800 §27.4).
        let reused = generate
            .body()
            .map(|body| nested_loops_over(&body, &variable))
            .unwrap_or_default();
        if !reused.is_empty() {
            for at in reused {
                self.report(
                    &at,
                    file,
                    format!(
                        "`{variable}` is the index of an enclosing loop generate construct: two \
                         nested loop generate constructs cannot use the same genvar (IEEE 1800 \
                         §27.4)"
                    ),
                );
            }
            return Err(spec.text_range());
        }
        let start = {
            let mut cx = Context {
                builder: self,
                design,
                scope,
                in_specparam: false,
            };
            cx.expression(&init_value, None).value
        };
        let Some(mut current) = start.to_i128() else {
            if !matches!(start, Value::Error) {
                self.report(
                    &init_value,
                    file,
                    "the initial value of the loop index is not a constant integer".to_owned(),
                );
            }
            return Err(spec.text_range());
        };
        let (block_name, items) = match generate.body() {
            Some(body) if body.kind() == GENERATE_BLOCK => {
                let block = ast::GenerateBlock::from_syntax(body.clone());
                (
                    block.name().map(str::to_owned),
                    block.items().map(|item| item.kind()).collect::<Vec<_>>(),
                )
            }
            Some(body) => (None, vec![ast::GenerateItem::from_syntax(body).kind()]),
            None => (None, Vec::new()),
        };
        // The loop index is an implicit localparam of each iteration
        // (§27.4). Check the body's own typedefs here, before a dependent
        // constant can read the index in place of the type (§3.13).
        for item in &items {
            let GenerateKind::Item(Item::Typedef(decl)) = item else {
                continue;
            };
            if decl
                .name()
                .is_some_and(|name| crate::typing::scope::identifier_key(name) == variable)
            {
                let at = decl
                    .syntax()
                    .child_node(NAME)
                    .unwrap_or_else(|| decl.syntax().clone());
                self.report(
                    &at,
                    file,
                    format!("`{variable}` is declared twice in this scope"),
                );
                return Err(at.text_range());
            }
        }
        let named = block_name.is_some();
        let block_name = block_name.unwrap_or_else(|| self.implicit_generate_name(scope, number));
        let step_value = step.value();
        for _ in 0..MAX_ELEMENTS {
            let segment = ScopeSegment::new(block_name.as_str(), Some(current));
            let kind = ScopeKind::Generate {
                construct: GenerateConstruct::For,
                named,
                genvar: Some((variable.clone(), current)),
            };
            let id = self.push_scope(Scope {
                node: Some(node.clone()),
                ..Scope::new(segment, kind, Some(scope), file)
            });
            let active = self.generate_truth(design, id, &condition);
            if active != Ok(true) {
                self.pop_scope(id);
                return active.map(|_| ());
            }
            self.elab_items(design, id, &items);
            // The step reads the enclosing declarations and the genvar, not the
            // body's own (IEEE 1800 §27.4): set the body's parameters aside.
            let body_params = std::mem::take(&mut self.scopes[id].params);
            let body_items = std::mem::take(&mut self.scopes[id].scope.items);
            let next = self.loop_step(
                design,
                id,
                &step,
                operator,
                step_value.as_ref(),
                current,
                file,
            );
            self.scopes[id].params = body_params;
            self.scopes[id].scope.items = body_items;
            current = next.ok_or_else(|| step.syntax().text_range())?;
        }
        self.report(
            node,
            file,
            format!("the loop generate construct takes more than {MAX_ELEMENTS} iterations"),
        );
        Err(spec.text_range())
    }

    /// The value the loop index takes after one iteration; `None` after a
    /// report, or for a value that is already reported.
    #[allow(clippy::too_many_arguments)]
    fn loop_step(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        step: &ast::BlockingAssign,
        operator: iapyx_syntax::SyntaxKind,
        step_value: Option<&SyntaxNode>,
        current: i128,
        file: usize,
    ) -> Option<i128> {
        let next = match operator {
            PLUS2 => current.checked_add(1),
            DASH2 => current.checked_sub(1),
            _ => {
                let mut cx = Context {
                    builder: self,
                    design,
                    scope,
                    in_specparam: false,
                };
                let value = step_value.map(|value| cx.expression(value, None).value);
                let value = match value {
                    Some(value) if operator != EQ => compound_step(
                        &mut cx,
                        step.syntax(),
                        operator,
                        Value::integer(current),
                        value,
                    ),
                    Some(value) => value,
                    None => {
                        cx.report_range(
                            step.syntax().text_range(),
                            "a loop generate step without a value".to_owned(),
                        );
                        return None;
                    }
                };
                if matches!(value, Value::Error) {
                    return None;
                }
                value.to_i128()
            }
        };
        if next.is_none() {
            self.report(
                step.syntax(),
                file,
                "the step of the loop generate construct is not a constant integer".to_owned(),
            );
        }
        next
    }

    /// Whether this scope or a lexical parent declares this genvar.
    fn is_genvar(&self, scope: ScopeId, name: &str) -> bool {
        let mut current = Some(scope);
        while let Some(id) = current {
            if self.scopes[id]
                .scope
                .genvars
                .iter()
                .any(|declared| declared == name)
            {
                return true;
            }
            current = self.scopes[id].scope.lexical_parent();
        }
        false
    }

    fn generate_item(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        item: ast::GenerateItem,
        number: Option<u32>,
        construct: GenerateConstruct,
    ) {
        self.generate_kind(design, scope, item.kind(), number, construct);
    }

    /// What one generate item is: a construct, a block, or a single module
    /// item that forms an unnamed block of its own.
    fn generate_kind(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        kind: GenerateKind,
        number: Option<u32>,
        construct: GenerateConstruct,
    ) {
        match kind {
            // A construct directly inside another's branch is the same
            // statement and keeps its number (IEEE 1800 §27.5, §27.6).
            GenerateKind::If(inner) => self.generate(design, scope, inner.syntax().clone(), number),
            GenerateKind::Case(inner) => {
                self.generate(design, scope, inner.syntax().clone(), number)
            }
            // A loop is not a conditional: standing alone as the branch of
            // one, it takes the branch's implicit block (IEEE 1800 §27.5).
            GenerateKind::For(inner)
                if matches!(construct, GenerateConstruct::If | GenerateConstruct::Case) =>
            {
                let spec = Block {
                    name: None,
                    construct,
                    node: inner.syntax().clone(),
                };
                self.generate_scope(design, scope, spec, number, &[GenerateKind::For(inner)]);
            }
            GenerateKind::For(inner) => {
                self.generate(design, scope, inner.syntax().clone(), number)
            }
            GenerateKind::Block(block) => {
                let spec = Block {
                    name: block.name().map(str::to_owned),
                    construct,
                    node: block.syntax().clone(),
                };
                let items = block.items().map(|item| item.kind()).collect::<Vec<_>>();
                self.generate_scope(design, scope, spec, number, &items);
            }
            GenerateKind::Item(item) => {
                let spec = Block {
                    name: None,
                    construct,
                    node: item.syntax().clone(),
                };
                self.generate_scope(design, scope, spec, number, &[GenerateKind::Item(item)]);
            }
            GenerateKind::CheckerItem(item) => {
                let node = item.syntax().clone();
                let file = self.file(scope);
                self.unsupported(
                    &node,
                    file,
                    Section::Checkers,
                    "not supported yet: a checker item in a generate block",
                );
            }
        }
    }

    /// The scope of a generate block: a `begin : name` block, or the block an
    /// unnamed construct takes, `genblk<n>` (IEEE 1364-2005 §12.4; IEEE 1800
    /// §27.5, §27.6).
    fn generate_scope(
        &mut self,
        design: &super::Plan,
        parent: ScopeId,
        block: Block,
        number: Option<u32>,
        items: &[GenerateKind],
    ) {
        let Block {
            name,
            construct,
            node,
        } = block;
        let number = number.unwrap_or_else(|| {
            self.scopes[parent].generate_counter += 1;
            self.scopes[parent].generate_counter
        });
        let named = name.is_some();
        let segment = ScopeSegment::new(
            name.unwrap_or_else(|| self.implicit_generate_name(parent, number)),
            None,
        );
        let kind = ScopeKind::Generate {
            construct,
            named,
            genvar: None,
        };
        let id = self.push_scope(Scope {
            node: Some(node),
            ..Scope::new(segment, kind, Some(parent), self.file(parent))
        });
        self.elab_items(design, id, items);
    }

    /// Resolve a target in the lexical chain before trying the global
    /// namespace (§3.13, §23.4, §24.3, §25.3). Connections use the same header.
    fn target(
        &self,
        design: &Plan,
        scope: ScopeId,
        name: &str,
    ) -> Option<(usize, Option<ScopeId>)> {
        for id in std::iter::successors(Some(scope), |&id| self.scopes[id].scope.lexical_parent()) {
            if let Some(owner) = self.scopes[id].definition {
                if let Some(&local) = design.definitions[owner].nested.get(name) {
                    return Some((local, Some(id)));
                }
            }
        }
        Some((design.definition(name)?, None))
    }

    fn instantiation(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        inst: &ast::Instantiation,
        duplicates: &HashSet<TextRange>,
    ) {
        let file = self.file(scope);
        let target = if inst.is_gate() {
            inst.target().map(str::to_owned)
        } else {
            instantiation_target(inst)
        };
        let Some(target) = target else {
            let node = inst
                .syntax()
                .child_node(PATH_EXPR)
                .unwrap_or_else(|| inst.syntax().clone());
            self.unsupported(
                &node,
                file,
                Section::Hierarchy,
                "not supported yet: an instantiation through a scoped name",
            );
            return;
        };
        let (definition, declaring_instance) = if inst.is_gate() {
            (None, None)
        } else if let Some((definition, owner)) = self.target(design, scope, &target) {
            if let Some(owner) = owner {
                self.scopes[owner].explicit_nested.insert(definition);
            }
            (Some(definition), owner)
        } else {
            self.diagnostics.push(Diagnostic::error(
                Code::Definition,
                loc(file, inst.syntax().text_range()),
                format!("the design defines no module `{target}`"),
            ));
            return;
        };
        // A gate and a primitive take a delay where a module, an interface
        // and a program take their parameter values, so only the latter's
        // bare `#value` is one.
        let takes_delay = inst.is_gate()
            || definition.is_some_and(|definition| {
                design.definitions[definition].kind == DefinitionKind::Primitive
            });
        if definition.is_some() && !takes_delay {
            self.refuse_primitive_parts(file, inst, &target);
        }
        // What a primitive writes in `#( ... )` is its delay, which the
        // lowering reads.
        let values = if takes_delay {
            Vec::new()
        } else {
            inst.param_values(takes_delay)
        };
        let overrides = self.parse_overrides(scope, &values);
        let target = Target {
            definition,
            declaring_instance,
            name: target,
            instantiation: inst,
            overrides,
        };
        for instance in inst.instances() {
            if !duplicates.contains(&instance.syntax().text_range()) {
                self.instance_array(design, scope, &instance, &target);
            }
        }
    }

    /// Reports what an instance of `target` writes that only the instance
    /// of a primitive may, and what neither reference reads as a parameter
    /// value. The parser reads a drive strength and a delay for a primitive
    /// without knowing what the name is. A drive strength is no part of the
    /// instance of a module. The `#( ... )` of the delay holds a
    /// `min:typ:max`, which IEEE 1800-2017 also derives as an ordered value
    /// of a module (A.4.1.1, A.10 `param_expression`) and which Icarus
    /// Verilog 13.0 and Verilator 5.054 refuse in both languages. Of the
    /// bare `#value` a number alone is read as the first ordered value, as
    /// both references read it, in IEEE 1364-2005 and in IEEE 1800 alike,
    /// on a module, an interface and a program; a name and a time literal,
    /// which Icarus Verilog 13.0 refuses and Verilator 5.054 reads, and a
    /// `ps_identifier`, which both refuse, are not. Dropping any of them
    /// would leave the parameter at its default without a word.
    fn refuse_primitive_parts(&mut self, file: usize, inst: &ast::Instantiation, target: &str) {
        if let Some(strength) = inst.drive_strength() {
            self.diagnostics.push(Diagnostic::error(
                Code::Definition,
                loc(file, strength.text_range()),
                format!("`{target}` is not a primitive: its instance takes no drive strength"),
            ));
        } else if let Some(delay) = inst.delay().filter(|delay| delay.parenthesized()) {
            self.report(
                delay.syntax(),
                file,
                "a `min:typ:max` is not read as the parameter value of an instance: \
                 Icarus Verilog and Verilator refuse it"
                    .to_owned(),
            );
        } else if let Some(bare) = inst.bare_delay().filter(|delay| !delay.is_number()) {
            let value = ast::exprs(bare.syntax())
                .next()
                .map_or_else(String::new, |expr| expr.text().to_owned());
            self.report(
                bare.syntax(),
                file,
                format!(
                    "`#{value}` is not read as the parameter value of an instance \
                     (IEEE 1364-2005 A.4.1.1; IEEE 1800-2017 A.4.1.1): without parentheses \
                     a number alone is read, `#5`; write `#({value})`"
                ),
            );
        }
    }

    /// The overrides an instantiation writes: the values its nodes hold
    /// ([`ast::Instantiation::param_values`]), the `PARAM_VALUE`s of its
    /// `#( ... )` or the bare `#value`, a number, that stands for the first
    /// ordered one. A list nested in one of them, the `#(8)` of `.T(C#(8))`
    /// or of `.W(C#(8)::P)`, holds the values of the class it specializes
    /// (IEEE 1800-2017 §8.25) and no override of the instance.
    fn parse_overrides(&mut self, scope: ScopeId, values: &[SyntaxNode]) -> Vec<Override> {
        let file = self.file(scope);
        let mut overrides = Vec::new();
        for value in values {
            let named = value.first_token().is_some_and(|token| token.kind() == DOT);
            let name = if named {
                value.child_text(NAME).map(super::simple_name)
            } else {
                None
            };
            // A data type stands where the expression of a type parameter
            // goes: `#(int)` or `#(.T(int))`.
            let data_type = value.child_node(DATA_TYPE).or_else(|| {
                let argument = value.child_node(ARG_LIST)?.child_node(ARG)?;
                let data_type = argument.child_node(DATA_TYPE)?;
                ast::exprs(&argument).next().is_none().then_some(data_type)
            });
            let found = data_type.or_else(|| value.descendants().find(ast::is_expr));
            if found.is_some() || name.is_some() {
                overrides.push(Override {
                    name,
                    value: found,
                    node: value.clone(),
                });
            } else {
                self.report(
                    value,
                    file,
                    "a parameter override without a value".to_owned(),
                );
            }
        }
        overrides
    }

    fn instance_array(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        instance: &ast::Instance,
        target: &Target<'_>,
    ) {
        let file = self.file(scope);
        let name = instance.name().unwrap_or_default();
        if let Some(definition) = target.definition {
            if name.is_empty() && design.definitions[definition].kind != DefinitionKind::Primitive {
                self.diagnostics.push(Diagnostic::error(
                    Code::Definition,
                    loc(file, instance.syntax().text_range()),
                    format!("an instance of `{}` without a name", target.name),
                ));
                return;
            }
        }
        let Some(array) = instance.array() else {
            self.one_instance(
                design,
                scope,
                ScopeSegment::new(name, []),
                target,
                instance.syntax().clone(),
                None,
            );
            return;
        };
        // IEEE 1800 §23.3.2 writes any number of unpacked dimensions after
        // the name; the Verilog-2005 grammar takes one range.
        let arrays: Vec<SyntaxNode> = instance.syntax().child_nodes(DIMENSION).collect();
        let mut extents = Vec::with_capacity(arrays.len());
        for array in &arrays {
            let Some(extent) = self.instance_extent(design, scope, array) else {
                return;
            };
            extents.push(extent);
        }
        let count = extents.iter().try_fold(1usize, |count, extent| {
            let span = extent.high.checked_sub(extent.low)?;
            let span = usize::try_from(span).ok()?.checked_add(1)?;
            count
                .checked_mul(span)
                .filter(|&count| count <= MAX_ELEMENTS)
        });
        let Some(count) = count else {
            self.report(
                &array,
                file,
                format!("an instance array with more than {MAX_ELEMENTS} elements"),
            );
            return;
        };
        // No dimension is longer than the count of elements, so each span
        // fits.
        let spans: std::sync::Arc<[usize]> = extents
            .iter()
            .map(|extent| (extent.high - extent.low) as usize + 1)
            .collect();
        // The elements in the order of their indices, the rightmost varying
        // fastest.
        let mut indices: Vec<i128> = extents.iter().map(|extent| extent.low).collect();
        loop {
            // The left bound as written names the first element, whichever
            // bound is the larger, and the rightmost dimension varies most
            // rapidly (IEEE 1800 §23.3.3.5).
            let ordinal = extents.iter().zip(spans.iter()).zip(&indices).fold(
                0,
                |ordinal, ((extent, &span), &index)| {
                    let place = if extent.left == extent.high {
                        extent.high - index
                    } else {
                        index - extent.low
                    };
                    ordinal * span + place as usize
                },
            );
            self.one_instance(
                design,
                scope,
                ScopeSegment::new(name, indices.iter().copied()),
                target,
                instance.syntax().clone(),
                Some(ArrayElement {
                    count,
                    ordinal,
                    spans: spans.clone(),
                }),
            );
            // Step the indices on, from the rightmost dimension.
            let Some(at) = indices
                .iter()
                .zip(&extents)
                .rposition(|(&index, extent)| index < extent.high)
            else {
                break;
            };
            indices[at] += 1;
            for (index, extent) in indices.iter_mut().zip(&extents).skip(at + 1) {
                *index = extent.low;
            }
        }
    }

    /// The bounds of one dimension of an instance array, or `None` once
    /// they are reported.
    fn instance_extent(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        array: &SyntaxNode,
    ) -> Option<Extent> {
        let file = self.file(scope);
        // IEEE 1800-2017 §7.4.2: a dimension written as a size starts
        // at zero. A range instead uses its two explicit bounds.
        let mut bounds = ast::exprs(array);
        let (first, second) = match (bounds.next(), bounds.next()) {
            (Some(first), second) if second.is_some() || array.language().is_systemverilog() => {
                (first, second)
            }
            _ => {
                self.report(
                    array,
                    file,
                    "an instance array without both its bounds".to_owned(),
                );
                return None;
            }
        };
        let first = self.index_value(design, scope, &first, IndexSite::Bound(array))?;
        let (left, right) = if let Some(second) = second {
            let right = self.index_value(design, scope, &second, IndexSite::Bound(array))?;
            (first, right)
        } else if first > 0 {
            (0, first - 1)
        } else {
            self.report(
                array,
                file,
                "an instance array whose size is not positive".to_owned(),
            );
            return None;
        };
        Some(Extent {
            low: i128::from(left.min(right)),
            high: i128::from(left.max(right)),
            left: i128::from(left),
        })
    }

    /// A declaration and a defparam must name an element by the same
    /// index as a hierarchical reference. Reject a bad index before
    /// creating a scope or adding a segment to an override path.
    fn index_value(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        expr: &SyntaxNode,
        site: IndexSite<'_>,
    ) -> Option<i64> {
        let before = self.diagnostics.len();
        let mut cx = Context {
            builder: self,
            design,
            scope,
            in_specparam: false,
        };
        let value = cx.expression(expr, None).value;
        let file = self.file(scope);
        let number = match super::element_index(expr, &value) {
            IndexRead::Index(index) => return Some(index),
            IndexRead::Unaddressable(number) => number.to_string(),
            IndexRead::Overflow => expr.text().to_string(),
            IndexRead::Unknown => {
                // Reading a parameter already in error may give no new
                // diagnostic. Still account for the unbound override.
                if !matches!(value, Value::Error)
                    || (matches!(site, IndexSite::Defparam) && self.diagnostics.len() == before)
                {
                    let (at, message) = match site {
                        IndexSite::Bound(array) => (
                            array,
                            "an instance array whose bounds are not constant integers",
                        ),
                        IndexSite::Defparam => (
                            expr,
                            "an index of a defparam target that is not a constant integer",
                        ),
                    };
                    self.report(at, file, message.to_owned());
                }
                return None;
            }
        };
        let what = match site {
            IndexSite::Bound(_) => format!("an instance array whose bound {number} is"),
            IndexSite::Defparam => format!("an index {number} of a defparam target that is"),
        };
        self.report(
            expr,
            file,
            format!(
                "{what} outside the indices of an elaborated design, which are the signed 64-bit integers"
            ),
        );
        None
    }

    fn one_instance(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        segment: ScopeSegment,
        target: &Target<'_>,
        node: SyntaxNode,
        element: Option<ArrayElement>,
    ) {
        match target.definition {
            Some(definition) => self.instantiate(
                design,
                Some(scope),
                Site {
                    segment,
                    definition,
                    declaring_instance: target.declaring_instance,
                    overrides: &target.overrides,
                    root: false,
                    node: Some(node),
                    instantiation: Some(target.instantiation.clone()),
                    element,
                },
            ),
            None => {
                let kind = ScopeKind::Gate {
                    kind: target.name.clone(),
                };
                self.push_scope(Scope {
                    instantiation: Some(target.instantiation.clone()),
                    node: Some(node),
                    element,
                    ..Scope::new(segment, kind, Some(scope), self.file(scope))
                });
            }
        }
    }

    /// The segments of a hierarchical name, each with the selects written
    /// after it and where its name is written. A constant index is evaluated
    /// where the name is written (IEEE 1364-2005 §12.2.1), so `u[N]` names
    /// the element `u[1]`.
    fn defparam_segments(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        path: &SyntaxNode,
    ) -> Option<(Vec<ScopeSegment>, Vec<TextRange>)> {
        let file = self.file(scope);
        let mut segments = Vec::new();
        let mut names = Vec::new();
        for child in path.children() {
            match child.kind() {
                PATH_NAME => {
                    segments.push(ScopeSegment::new(child.first_token_text()?, []));
                    names.push(child.text_range());
                }
                SELECT => {
                    let current = segments.last_mut()?;
                    let indexes: Vec<SyntaxNode> = ast::exprs(&child).collect();
                    let [index] = indexes.as_slice() else {
                        self.diagnostics.push(
                            Diagnostic::error(
                                Code::Unsupported,
                                loc(file, child.text_range()),
                                "not supported yet: a part select in a defparam target".to_owned(),
                            )
                            .in_section(Section::Parameters),
                        );
                        return None;
                    };
                    let index = self.index_value(design, scope, index, IndexSite::Defparam)?;
                    current.indices.push(i128::from(index));
                }
                _ => {}
            }
        }
        Some((segments, names))
    }

    /// Each item binds independently. A failed index can become readable
    /// after another override selects a string, even when an earlier item
    /// of this statement has already bound its target.
    fn defparam(&mut self, design: &super::Plan, scope: ScopeId, item: &SyntaxNode) {
        let at = loc(self.file(scope), item.text_range());
        let site = (self.scope_key(scope), at);
        let scope_sites = self.scope_sites(scope);
        let previous = self
            .defparam_sites
            .get(&site)
            .filter(|collected| collected.scope_sites == scope_sites);
        let collected = if let Some(bound) = previous.filter(|site| site.assignment.is_some()) {
            bound
        } else {
            if previous.is_none() && self.defer_new_defparam(scope) {
                return;
            }
            let before = self.diagnostics.len();
            let assignment = self.read_defparam(design, scope, item).map(|assignment| {
                let index = self.defparams.len();
                self.defparams.push(assignment);
                index
            });
            // The same item in a replacement instance gets fresh target
            // indices. Its old binding no longer contributes an assignment.
            self.defparam_sites
                .entry(site)
                .insert_entry(CollectedDefparam {
                    scope_sites,
                    assignment,
                    diagnostics: self.diagnostics.split_off(before),
                })
                .into_mut()
        };
        self.diagnostics.extend_from_slice(&collected.diagnostics);
        if let Some(index) = collected.assignment {
            self.defparams[index].scope = scope;
            self.defparams[index].gone = false;
            self.active_defparams.push(index);
        }
    }

    /// During value propagation, remember the first level that still has
    /// statements to collect. Ordinary module instances do not raise the level.
    fn defer_new_defparam(&mut self, scope: ScopeId) -> bool {
        if !self.applying {
            return false;
        }
        let level = self.generate_and_array_scopes(scope).count();
        if self.collect_level == Some(level) {
            return false;
        }
        if self.pending_defparam.is_none_or(|pending| level < pending) {
            self.pending_defparam = Some(level);
        }
        true
    }

    /// The generate block instances and instance array elements `scope` is
    /// or stands under, the nearest first.
    fn generate_and_array_scopes(&self, scope: ScopeId) -> impl Iterator<Item = ScopeId> + '_ {
        std::iter::successors(Some(scope), |&id| self.scopes[id].scope.parent).filter(|&id| {
            let scope = &self.scopes[id].scope;
            matches!(scope.kind, ScopeKind::Generate { .. }) || scope.element.is_some()
        })
    }

    /// The nearest enclosing generate block or array element, if the target
    /// falls outside it (IEEE 1364-2005 §12.2.1, IEEE 1800-2017 §23.10.1).
    fn crossed_defparam_boundary(&self, scope: ScopeId, target: ScopeId) -> Option<ScopeId> {
        self.generate_and_array_scopes(scope)
            .next()
            .filter(|&boundary| {
                !std::iter::successors(Some(target), |&id| self.scopes[id].scope.parent)
                    .any(|id| id == boundary)
            })
    }

    fn read_defparam(
        &mut self,
        design: &super::Plan,
        scope: ScopeId,
        item: &SyntaxNode,
    ) -> Option<Defparam> {
        let file = self.file(scope);
        let Some(path) = item
            .child_node(LVALUE)
            .and_then(|lvalue| lvalue.child_node(PATH_EXPR))
        else {
            self.report(
                item,
                file,
                "a defparam whose target is not a hierarchical name".to_owned(),
            );
            return None;
        };
        // A target from `$root` (IEEE 1800 §23.3.1) is told by the parsed
        // path: an instance written with an escaped name is not the root.
        let from_root =
            ast::PathExpr::cast(path.clone()).is_some_and(|path| path.name() == Some("$root"));
        let expr = ast::exprs(item).next()?;
        let (segments, ran) =
            self.collect_calls(|builder| builder.defparam_segments(design, scope, &path));
        let (segments, names) = segments?;
        Some(Defparam {
            ran,
            scope,
            gone: false,
            reads: BTreeSet::new(),
            from_root,
            segments,
            names,
            expr,
            node: item.clone(),
            file,
        })
    }

    /// The top-level instance named `segment`, if the design has one.
    fn top_named(&self, segment: &ScopeSegment) -> Option<ScopeId> {
        self.roots
            .iter()
            .copied()
            .find(|&root| self.scopes[root].scope.segment.matches(segment))
    }

    fn children_named(&self, scope: ScopeId, segment: &ScopeSegment) -> Option<ScopeId> {
        self.scopes[scope]
            .scope
            .children
            .iter()
            .copied()
            .find(|child| self.scopes[*child].scope.segment.matches(segment))
    }

    fn path_starts(
        &self,
        scope: ScopeId,
        from_root: bool,
    ) -> impl Iterator<Item = PathStart<ScopeId>> + '_ {
        path_starts(
            scope,
            from_root,
            |id| self.scopes[id].scope.lexical_parent(),
            |id| self.scopes[id].scope.block_parent(),
            |id| self.scopes[id].scope.parent,
        )
    }

    /// A relative target can start at a declared instance or block, or at
    /// the module of an enclosing instance (IEEE 1800 §23.8). Only the
    /// first component is searched upward.
    fn defparam_target_scope(
        &self,
        design: &Plan,
        defparam: &Defparam,
        parents: &[ScopeSegment],
    ) -> Result<ScopeId, Diagnostic> {
        let Some(first) = parents.get(usize::from(defparam.from_root)) else {
            return Ok(defparam.scope);
        };
        let descend = |head| self.descend_defparam(design, defparam, parents, head);
        let name = crate::typing::scope::identifier_key(&first.identifier);
        let mut external = None;
        let mut nearest_error = None;
        for start in self.path_starts(defparam.scope, defparam.from_root) {
            let local = start.is_local();
            let candidate = match start {
                PathStart::Local(id) | PathStart::Enclosing(id) => {
                    let state = &self.scopes[id];
                    let instance_name = state.scope.segment.matches(first);
                    let Some(child) = self.children_named(id, first) else {
                        // A local declaration can also make this path invalid:
                        // for example, an array requires an element index.
                        if local && !instance_name && state.declared_names.contains(name) {
                            return descend(None);
                        }
                        continue;
                    };
                    // An instance declared here takes precedence. A generate
                    // block sharing its enclosing instance's name still
                    // permits an override of that instance's parameter.
                    if instance_name
                        && !matches!(self.scopes[child].scope.kind, ScopeKind::Instance { .. })
                    {
                        match descend(Some(id)) {
                            Err(error) if error.code != Code::Unsupported => {
                                nearest_error.get_or_insert(error);
                            }
                            result => return result,
                        }
                    }
                    child
                }
                PathStart::Nested { instance: id, .. } | PathStart::Module(id) => {
                    let scope = &self.scopes[id].scope;
                    // Only the module name belongs to the lexical search.
                    // The instance name belongs to the instantiation site.
                    let instance_name = !local && scope.segment.matches(first);
                    let module_name = first.indices.is_empty()
                        && matches!(scope.kind, ScopeKind::Instance { definition }
                            if design.definitions[definition].name == name);
                    if !instance_name && !module_name {
                        continue;
                    }
                    id
                }
                PathStart::Root => match self.top_named(first) {
                    Some(root) => root,
                    None => break,
                },
            };
            if self.scopes[candidate].scope.is_unnamed_generate() {
                external.get_or_insert(candidate);
                continue;
            }
            match descend(Some(candidate)) {
                Ok(target) => return Ok(target),
                // Reaching a nested program is a match, even when an
                // earlier upward candidate had an incomplete path.
                Err(error) if local || error.code == Code::Unsupported => return Err(error),
                Err(error) => {
                    nearest_error.get_or_insert(error);
                }
            }
        }
        // An external generate name cannot hide a declaration. Report it at
        // the identifier if it was the only match.
        nearest_error.map_or_else(|| descend(external), Err)
    }

    fn descend_defparam(
        &self,
        design: &Plan,
        defparam: &Defparam,
        parents: &[ScopeSegment],
        head: Option<ScopeId>,
    ) -> Result<ScopeId, Diagnostic> {
        let start = usize::from(defparam.from_root);
        let mut target = defparam.scope;
        for (position, segment) in parents.iter().enumerate().skip(start) {
            let candidate = if position == start {
                head
            } else {
                self.children_named(target, segment)
            };
            let Some(id) = candidate else {
                let message = if defparam.from_root && position == start {
                    format!("`$root` has no top-level instance `{segment}`")
                } else {
                    let scope = if defparam.from_root {
                        render_path(&parents[start..position])
                    } else {
                        self.path(defparam.scope)
                    };
                    format!(
                        "no instance named `{}` in the scope `{scope}`",
                        render_path(&defparam.segments)
                    )
                };
                return Err(Diagnostic::error(
                    Code::Parameter,
                    defparam.name_loc(position),
                    message,
                ));
            };
            if self.scopes[id]
                .definition
                .is_some_and(|d| design.definitions[d].is_nested_program())
            {
                return Err(defparam.through_nested_program(position));
            }
            if self.scopes[id].scope.is_unnamed_generate() {
                return Err(Diagnostic::error(
                    Code::Parameter,
                    loc(defparam.file, defparam.names[position]),
                    format!(
                        "a defparam cannot use the external name `{}` of an unnamed generate block \
                         (IEEE 1800 §23.6, §27.6)",
                        segment.identifier
                    ),
                ));
            }
            target = id;
        }
        Ok(target)
    }

    /// Finds the scope each defparam names and records its value by absolute
    /// target, read where the defparam stands in the hierarchy as it stands,
    /// and gives the values for the next pass (IEEE 1364-2005 §12.2.1; IEEE
    /// 1800 §23.10.2). A defparam whose scope is gone from the design keeps
    /// the target and the value it had.
    fn resolve_defparams(
        &mut self,
        design: &super::Plan,
    ) -> BTreeMap<Vec<ScopeSegment>, BTreeMap<String, DefparamValue>> {
        let mut found = std::mem::take(&mut self.defparam_values);
        let mut targets = HashMap::new();
        let absent: HashSet<_> = self
            .defparam_sites
            .values()
            .filter_map(|site| site.assignment)
            .filter(|&index| self.defparams[index].gone)
            .collect();
        found.retain(|_, params| {
            params.retain(|_, (index, _, _)| absent.contains(index));
            !params.is_empty()
        });
        targets.extend(
            std::mem::take(&mut self.defparam_targets)
                .into_iter()
                .filter(|(index, _)| absent.contains(index)),
        );
        let mut diagnostics = Vec::new();
        let mut defparams = std::mem::take(&mut self.defparams);
        for position in 0..self.active_defparams.len() {
            let index = self.active_defparams[position];
            let defparam = &mut defparams[index];
            let Some((parameter, parents)) = defparam.segments.split_last() else {
                continue;
            };
            if !parameter.indices.is_empty() {
                diagnostics.push(Diagnostic::error(
                    Code::Parameter,
                    loc(defparam.file, defparam.node.text_range()),
                    "a defparam shall target a whole parameter".to_owned(),
                ));
                continue;
            }
            let last = &parameter.identifier;
            if defparam.from_root && parents.len() == 1 {
                // `$root` alone (IEEE 1800 §23.3.1) is the top-level scope,
                // which is no module instance.
                diagnostics.push(Diagnostic::error(
                    Code::Parameter,
                    loc(defparam.file, defparam.node.text_range()),
                    format!(
                        "`{}` is not a module instance: a defparam shall name a parameter of one",
                        render_path(&defparam.segments)
                    ),
                ));
                continue;
            }
            let target = match self.defparam_target_scope(design, defparam, parents) {
                Ok(target) => target,
                Err(error) => {
                    diagnostics.push(error);
                    continue;
                }
            };
            let scope = &self.scopes[target].scope;
            let definition = match scope.kind {
                ScopeKind::Instance { definition } => Some(definition),
                ScopeKind::Top => design.definition(&scope.name),
                _ => None,
            };
            let Some(definition) = definition else {
                diagnostics.push(Diagnostic::error(
                    Code::Parameter,
                    loc(defparam.file, defparam.node.text_range()),
                    format!(
                        "`{}` is not a module instance: a defparam shall name a parameter of one",
                        render_path(&defparam.segments)
                    ),
                ));
                continue;
            };
            let module = &design.definitions[definition];
            // A typedef is no parameter a defparam may name.
            let Some(param) = module
                .params
                .iter()
                .find(|param| !param.typedef && param.name == *last)
            else {
                diagnostics.push(Diagnostic::error(
                    Code::Parameter,
                    defparam.name_loc(defparam.names.len() - 1),
                    format!("no parameter named `{last}` in `{}`", module.name),
                ));
                continue;
            };
            if param.local {
                diagnostics.push(Diagnostic::error(
                    Code::Parameter,
                    loc(defparam.file, defparam.node.text_range()),
                    format!(
                        "`{last}` is a localparam of `{}` and cannot be overridden by a defparam",
                        module.name
                    ),
                ));
                continue;
            }
            // A defparam gives a value; a type parameter takes a data type.
            if matches!(param.ty, ParamType::Type) {
                diagnostics.push(Diagnostic::error(
                    Code::Parameter,
                    loc(defparam.file, defparam.node.text_range()),
                    format!(
                        "a defparam shall not override the type parameter `{last}` of `{}`",
                        module.name
                    ),
                ));
                continue;
            }
            // The value is read in the type the target has in this hierarchy,
            // which another defparam may have changed.
            let (ty, target_reads) = self.scopes[target]
                .params
                .iter()
                .find(|param| param.declared.name == *last)
                .map(|param| {
                    defparam.ran.extend(&param.type_calls);
                    (Some(param.ty.clone()), param.reads.clone())
                })
                .unwrap_or((None, Vec::new()));
            let before = self.diagnostics.len();
            let (((value, inferred), mut reads), ran) = self.collect_calls(|builder| {
                builder.collect_reads(|builder| {
                    let mut cx = Context {
                        builder,
                        design,
                        scope: defparam.scope,
                        in_specparam: false,
                    };
                    match ty {
                        Some(ty) => param::evaluate_defparam(
                            &mut cx,
                            &defparam.expr,
                            &ty,
                            (last.as_str(), module.name.as_str()),
                        ),
                        None => (cx.expression_in_width(&defparam.expr, None).value, None),
                    }
                })
            });
            defparam.ran.extend(ran);
            // A value read in the target's type depends on what that type
            // reads, the `W` of `[W-1:0]`.
            reads.extend(target_reads);
            defparam.reads = self.parameters_read(reads);
            diagnostics.extend(self.diagnostics.drain(before..));
            if let Some(boundary) = self.crossed_defparam_boundary(defparam.scope, target) {
                let mut message = format!(
                    "ignoring defparam target `{}` outside the hierarchy of `{}`",
                    render_path(&defparam.segments),
                    self.path(boundary),
                );
                // Instances below one boundary share the statement, so name
                // the writer to keep their warnings distinct.
                if defparam.scope != boundary {
                    message.push_str(&format!(" from `{}`", self.path(defparam.scope)));
                }
                let mut ignored = Diagnostic::error(
                    Code::Parameter,
                    loc(defparam.file, defparam.node.text_range()),
                    message,
                );
                ignored.severity = Severity::Warning;
                diagnostics.push(ignored);
            } else if !matches!(value, Value::Error) {
                targets.insert(index, self.scope_sites(target));
                found
                    .entry(self.scope_key(target))
                    .or_default()
                    .insert(last.clone(), (index, value, inferred));
            }
        }
        self.defparam_values = found;
        self.diagnostics.extend(diagnostics);
        self.defparam_targets = targets;
        self.defparams = defparams;
        self.defparam_values.clone()
    }

    /// The parameters a computation read, by the absolute path of the scope
    /// that declares each and its name, through the parameters those read in
    /// turn.
    fn parameters_read(
        &self,
        reads: Vec<(ScopeId, usize)>,
    ) -> BTreeSet<(Vec<ScopeSegment>, String)> {
        let mut pending = reads;
        let mut seen = HashSet::new();
        let mut names = BTreeSet::new();
        while let Some((scope, index)) = pending.pop() {
            if !seen.insert((scope, index)) {
                continue;
            }
            let param = &self.scopes[scope].params[index];
            names.insert((self.scope_key(scope), param.declared.name.clone()));
            pending.extend(param.reads.iter().copied());
        }
        names
    }

    /// The defparams of a cycle: each reads, through the parameters of its
    /// scope, a parameter the next one sets, a recursive parameter reference
    /// (IEEE 1364-2005 §12.2.2), as `P` and `Q` are in
    /// `defparam P = Q + 1; defparam Q = P + 1;`.
    fn recursive_defparams(&self) -> Vec<usize> {
        let setters_of: Vec<Vec<usize>> = self
            .defparams
            .iter()
            .map(|defparam| {
                defparam
                    .reads
                    .iter()
                    .filter_map(|(path, name)| {
                        self.defparam_values
                            .get(path)?
                            .get(name)
                            .map(|value| value.0)
                    })
                    .collect()
            })
            .collect();
        let mut acyclic = vec![false; setters_of.len()];
        (0..self.defparams.len())
            .filter(|&index| {
                let mut reached = HashSet::new();
                let mut pending = setters_of[index].clone();
                while let Some(setter) = pending.pop() {
                    if setter == index {
                        return true;
                    }
                    // A checked assignment outside any cycle cannot be on a
                    // path that returns to this one.
                    if !acyclic[setter] && reached.insert(setter) {
                        pending.extend(setters_of[setter].iter().copied());
                    }
                }
                acyclic[index] = true;
                false
            })
            .collect()
    }
}

pub(super) fn generate_construct(item: &GenerateKind) -> Option<&SyntaxNode> {
    match item {
        GenerateKind::Block(block) => Some(block.syntax()),
        GenerateKind::If(item) => Some(item.syntax()),
        GenerateKind::Case(item) => Some(item.syntax()),
        GenerateKind::For(item) => Some(item.syntax()),
        GenerateKind::Item(Item::GenerateConstruct(node)) => Some(node),
        _ => None,
    }
}

// Explicit block names are reserved even when their branch is not selected.
// Stop at the block boundary because declarations beyond it have another scope.
pub(super) fn visit_generate_names(node: &SyntaxNode, visit: &mut impl FnMut(&str, &SyntaxNode)) {
    match node.kind() {
        GENERATE_BLOCK => {
            if let Some(name) = ast::GenerateBlock::from_syntax(node.clone()).name() {
                visit(name, node);
            }
        }
        GENERATE_FOR => {
            if let Some(block) = node.child_node(GENERATE_BLOCK) {
                visit_generate_names(&block, visit);
            }
        }
        GENERATE_IF | GENERATE_CASE | GENERATE_ITEM | CASE_ITEM | CASE_DEFAULT => {
            // A loop directly under a conditional belongs to an implicit block.
            for child in node.children().filter(|child| child.kind() != GENERATE_FOR) {
                visit_generate_names(&child, visit);
            }
        }
        _ => {}
    }
}
