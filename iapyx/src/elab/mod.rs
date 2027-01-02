//! Elaboration: from a syntax tree to a [`Design`](crate::design::Design)
//! (IEEE 1364-2005 clause 12; IEEE 1800 clause 23).
//!
//! What elaboration reads is tracked by language section in
//! `docs/elaboration-coverage.md`. A construct it does not read is
//! reported where it stands, under its section, and the design it is in
//! is not complete ([`Design::is_complete`](crate::design::Design::is_complete));
//! nothing is dropped silently.
//!
//! The hierarchy pass resolves instances, parameter values and generate
//! scopes. For each resulting scope, the lowering pass records declared
//! objects before reading connections and processes. Locations refer back
//! to the parsed units through [`Loc`](crate::design::Loc).

mod array;
mod clocking;
pub mod decl;
pub mod expr;
mod hierarchical;
pub mod items;
mod packages;
mod pattern_target;
mod pulse;
pub(crate) mod reevaluate;
mod select;
mod specify;
pub mod stmt;
pub(crate) mod subroutine;
mod timing_check;
mod udp;

pub(crate) mod plan;

pub use crate::design::ParameterOrigin as Origin;
pub use plan::param::{Declared, ParamType};
pub use plan::value::Value;
pub use plan::{param, value};
pub use reevaluate::{elaborate_for_sdf, SdfElaboration};

use std::collections::{BTreeMap, HashMap, HashSet};

use iapyx_syntax::ast::{self, AstNode, Item, ModuleDecl};
use iapyx_syntax::{
    Parse,
    SyntaxKind::{self, *},
    SyntaxNode, SyntaxToken, TextRange,
};

use crate::design::{
    Builder, Code, Const, Def, DefId, DefKind, Diagnostic, Dim, Direction, Element, ExprId,
    ExprKind, GateKind, Instance, InstanceId, Loc, NetType, ObjKind, Object, ObjectId, Param,
    ParameterOrigin, Port, Scope, ScopeId, ScopeKind, Section, Select, Severity, SourceUnit,
    Sources, StmtId, SubroutineId, Type, TypeId,
};
use crate::directives::NetTypeHistory;
use crate::typing::scope::{identifier_key, DelayCorner};
use clocking::DefaultClaim;
use hierarchical::{HierarchicalNames, References};

/// One parsed compilation unit and the information needed to locate its text.
#[derive(Clone)]
pub struct SourceFile {
    pub name: String,
    pub parse: Parse,
    source: Option<SourceUnit>,
}

impl SourceFile {
    pub fn new(name: impl Into<String>, parse: Parse) -> Self {
        Self {
            name: name.into(),
            parse,
            source: None,
        }
    }

    /// Retains the preprocessor's source map when the parse used expanded text.
    pub fn with_source(parse: Parse, source: SourceUnit) -> Self {
        Self {
            name: source.name().to_owned(),
            parse,
            source: Some(source),
        }
    }

    fn source(&self) -> SourceUnit {
        self.source
            .clone()
            .unwrap_or_else(|| SourceUnit::file(&self.name, self.parse.source().into()))
    }

    /// A write to a call result, even inside a concatenation, gives a parser
    /// error at the start of the target without an error node. Planning and
    /// lowering must both skip that target.
    fn rejects_assignment_target(&self, target: &SyntaxNode) -> bool {
        let start = target.text_range().start;
        self.parse.diagnostics().iter().any(|diagnostic| {
            diagnostic.severity == iapyx_syntax::Severity::Error && diagnostic.range.start == start
        })
    }
}

impl Diagnostic {
    /// Carries a parser diagnostic into the design with its byte range in `unit`.
    pub fn from_syntax(unit: u32, found: &iapyx_syntax::Diagnostic) -> Self {
        let (start, end) = found.range.as_usize();
        let mut diagnostic = Self::error(
            Code::Syntax,
            Loc::new(unit, start, end),
            found.message.clone(),
        );
        diagnostic.severity = match found.severity {
            iapyx_syntax::Severity::Error => Severity::Error,
            iapyx_syntax::Severity::Warning => Severity::Warning,
        };
        diagnostic
    }
}

/// A design and everything elaboration found about it.
#[derive(Debug)]
pub struct Elaborated {
    pub design: crate::design::Design,
    /// Every diagnostic, in the order found.
    pub diagnostics: Vec<Diagnostic>,
}

impl Elaborated {
    /// Whether elaboration found an error. A design with an error is not
    /// run.
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
    }

    /// The sections with a construct elaboration did not read.
    pub fn unsupported(&self) -> impl Iterator<Item = Section> + '_ {
        self.diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == Code::Unsupported)
            .filter_map(|diagnostic| diagnostic.section)
    }

    /// Every diagnostic rendered, sorted by position.
    pub fn render(&self) -> String {
        crate::design::render_all(&self.diagnostics, &self.design.sources)
    }
}

/// A scope names are resolved in: an instance's own, or a named block's
/// inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ctx {
    pub instance: InstanceId,
    pub scope: ScopeId,
    plan_scope: plan::ScopeId,
    /// Resolve variable references at their source position throughout a process.
    in_process: bool,
    /// Read select operands and replication counts for an instance-array actual.
    array_actual: bool,
    /// Fold select operands in connections and continuous assignment targets.
    fold_selects: bool,
    /// Which undeclared names can introduce nets in this expression.
    implicit_nets: ImplicitNets,
    /// The expression is the left-hand side of an assignment, or an operand
    /// of the concatenation that is one. The bounds of its selects are no
    /// operands of a value any rule reads, so each is typed as one.
    destination: bool,
    /// The enclosing subroutine while lowering a declaration initializer.
    initializer: Option<SubroutineId>,
    /// The function whose body is being lowered: its result variable hides
    /// its own name there, and a call of it still names the function.
    function: Option<SubroutineId>,
    /// What a hierarchical name of the expression being lowered stands for.
    names: HierarchicalNames,
    /// The body whose call restrictions apply here. Detached fork branches
    /// run as processes of their own (IEEE 1800 §13.4.4).
    body: crate::body_rules::Body,
}

/// Where a bare identifier can declare a net (IEEE 1364-2005 §4.5,
/// IEEE 1800 §6.10). A constant operand always takes the ordinary rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImplicitNets {
    None,
    /// Any value operand of an input connection.
    Input,
    /// A continuous assignment or a driven connection can declare the
    /// destination itself and the destinations in a concatenation.
    Target,
}

#[derive(Clone, Copy)]
enum LexicalDeclaration {
    Object(ObjectId),
    NonValue(NonValueName),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NonValueName {
    Block(Loc),
    GenerateBlock(Loc),
    /// An instance of a module, a gate or a primitive.
    Instance(Loc),
    LocalDefinition(Loc),
    Genvar(Loc),
    /// Keep the location and type of the same declaration together (IEEE
    /// 1800-2017 §6.18). An unsupported typedef is known by name alone.
    Typedef {
        read: Option<(Loc, TypeId)>,
    },
    /// A task or a function of the scope.
    Subroutine(SubroutineId),
    /// A clocking block of the scope, where its name is written.
    Clocking(Loc),
}

impl Elaborator<'_> {
    /// Where a declaration stands, for the uses it has to precede. An
    /// unsupported typedef is known by name alone.
    fn declared_loc(&self, declaration: LexicalDeclaration) -> Option<Loc> {
        match declaration {
            LexicalDeclaration::Object(id) => Some(self.design().object(id).loc),
            LexicalDeclaration::NonValue(kind) => match kind {
                NonValueName::Block(loc)
                | NonValueName::GenerateBlock(loc)
                | NonValueName::Instance(loc)
                | NonValueName::LocalDefinition(loc)
                | NonValueName::Genvar(loc)
                | NonValueName::Clocking(loc) => Some(loc),
                NonValueName::Typedef { read } => read.map(|(loc, _)| loc),
                NonValueName::Subroutine(id) => Some(self.design().subroutine(id).loc),
            },
        }
    }

    /// Why a name that is no value cannot be used as one.
    fn value_error(&self, kind: NonValueName, name: &str) -> String {
        let the = match kind {
            NonValueName::Block(_) => return block_value_error(name),
            NonValueName::GenerateBlock(_) => "a generate block".to_owned(),
            NonValueName::Instance(_) => "an instance".to_owned(),
            NonValueName::LocalDefinition(_) => "a local definition".to_owned(),
            NonValueName::Genvar(_) => return genvar_value_error(name),
            NonValueName::Typedef { .. } => "a type".to_owned(),
            NonValueName::Clocking(_) => "a clocking block".to_owned(),
            NonValueName::Subroutine(id) => match self.design().subroutine(id).kind {
                crate::design::SubroutineKind::Task => "a task".to_owned(),
                crate::design::SubroutineKind::Function { .. } => "a function".to_owned(),
            },
        };
        format!("`{name}` names {the} and cannot be used as a value")
    }
}

fn block_value_error(name: &str) -> String {
    format!("`{name}` names a block and cannot be used as a value")
}

/// Why a genvar read as a value is refused, in a process and in a constant
/// expression (IEEE 1800-2017 §27.4).
pub(crate) fn genvar_value_error(name: &str) -> String {
    format!("`{name}` names a genvar outside its generate loop and cannot be used as a value")
}

pub(crate) struct Elaborator<'a> {
    hierarchy: &'a plan::Plan,
    specify_sites: Option<&'a mut reevaluate::SpecifySites>,
    builder: Builder,
    /// The unit every location of this text is in.
    unit: u32,
    diagnostics: Vec<Diagnostic>,
    /// Compilation-unit definitions and built-in gates, by name.
    defs: HashMap<String, DefId>,
    /// Local declarations can share a spelling. Use the plan's identity.
    nested_defs: HashMap<usize, DefId>,
    /// The module declaration of each definition, by definition index.
    modules: Vec<Option<ModuleDecl>>,
    /// What an `input`, `output` or `inout` declaration of a body says
    /// about a port, by instance and name.
    port_views: HashMap<(InstanceId, String), decl::View>,
    /// What a net or variable declaration of a body says about a port, by
    /// instance and name.
    port_data: HashMap<(InstanceId, String), decl::View>,
    /// The ports of an instance whose net or variable declarations
    /// disagree, by instance and name: a concatenation port that has one
    /// as a reference binds nothing.
    port_conflicts: std::collections::HashSet<(InstanceId, String)>,
    /// What the port expression of a non-ANSI header writes beside a
    /// plain name (IEEE 1364-2005 §12.3.2), by definition and by the index
    /// of the port among the definition's ports.
    port_selects: HashMap<(DefId, usize), PortExpression>,
    /// The ports of ANSI-style headers written `input .EXT(sig)` (IEEE 1800
    /// §23.2.2.2), by their place. Each binds an object the body declares
    /// as any other, without a direction of its own.
    explicit_ports: HashSet<Loc>,
    /// Nonliteral select operands and replication counts folded in their
    /// original scope. A connection keeps its expression for later checks.
    folded_operands: HashMap<ExprId, i128>,
    /// Self-determined types of array operands whose layout is not in the
    /// design: operators, system functions and selects beyond a single vector.
    array_types: HashMap<ExprId, crate::typing::DataType>,
    /// The packed replications with a count of zero, which a concatenation
    /// ignores beside an operand of a positive size.
    zero_replications: std::collections::HashSet<ExprId>,
    /// The concatenations that hold replications alone, until each count is
    /// known: their operands and their place.
    replications_alone: Vec<(Vec<ExprId>, Loc)>,
    /// The replications that are operands of a concatenation, by place.
    concatenated: std::collections::HashSet<Loc>,
    /// The actual of an instance array that calls a function, by the scope
    /// the array is written in and the place of the connection, so that
    /// every element connects the one expression.
    array_calls: HashMap<(ScopeId, Loc), ExprId>,
    /// The written expression of an input connection and the scope it was
    /// lowered in, by the lowered expression: typed once the port's type is
    /// known, when the instance's ports are bound.
    input_sites: HashMap<ExprId, (SyntaxNode, Ctx)>,
    /// How many operands of operator expressions are being lowered, one
    /// within another: an instance array types its actual, not an operand
    /// within an operator of it.
    operator_operands: usize,
    /// Validated fixed-array slices in the current initializer or connection.
    fixed_slices: Vec<(SyntaxNode, crate::typing::DataType)>,
    /// The named blocks a statement is in, innermost last.
    blocks: Vec<(Loc, StmtId)>,
    /// What the statements of the process or of the body of a subroutine
    /// being lowered refuse by syntax alone: a `break` and a `continue`
    /// outside a loop, a `return` the subroutine does not return, a timing
    /// control in a function and the loop variables of a `foreach`, read
    /// once before the statements are lowered and reported where each
    /// stands as lowering meets it.
    refusals: Option<crate::body_rules::Refusals>,
    /// The loop variables of the `foreach` loops: each is read-only in the
    /// statement of its loop (IEEE 1800 §12.7.3).
    loop_variables: std::collections::HashSet<ObjectId>,
    /// The formal arguments of subroutines declared `const ref`.
    const_ref_formals: std::collections::HashSet<ObjectId>,
    /// The formal arguments of subroutines passed by reference.
    ref_formals: std::collections::HashSet<ObjectId>,
    /// The uses of those formals already reported in a detached fork.
    detached_references: std::collections::HashSet<ExprId>,
    /// The statements of the branches of the `if` statements being lowered
    /// that a constant condition of the instance leaves, innermost last:
    /// what the last of them holds cannot run, and a part select there is
    /// read whatever the order of its bounds.
    untaken: Vec<TextRange>,
    /// Block labels and hierarchy declarations indexed in their declaring scope.
    non_value_names: HashMap<ScopeId, HashMap<String, NonValueName>>,
    procedural_blocks: ProceduralBlocks,
    /// The diagnostics already reported, by severity, code, position and
    /// message.
    reported: std::collections::HashSet<(Severity, Code, Option<Loc>, String)>,
    /// Where each error reported begins, by unit.
    errors_at: std::collections::HashSet<(u32, u32)>,
    /// Where lowering refused a reversed part select
    /// ([`Self::refuse_reversed_part_select`]): the typing layer finds the
    /// same error in the value of an assignment, and it stands to the
    /// typing query neither as one to report again nor as one to hold back
    /// the rest of what the layer found.
    reversed_part_selects: std::collections::HashSet<Loc>,
    /// Where the typing layer found an error in an expression read as a
    /// value, apart from what lowering reports itself.
    typed_errors: std::collections::HashSet<Loc>,
    /// Where lowering refused a call or the operand of a void cast
    /// ([`Self::refuse_call`]): it is one error, from the constant
    /// evaluator, which can report the name alone, or from the lowering,
    /// whichever reads the call first.
    refused_calls: std::collections::HashSet<(u32, u32)>,
    /// The tasks and functions whose bodies are being lowered, innermost
    /// last: the subroutine a `return` stands in.
    bodies: Vec<SubroutineId>,
    /// Result types of explicit clockvar bindings queried in their declaring scope.
    clocking_types: HashMap<ExprId, crate::typing::DataType>,
    /// The explicit clockvar bindings, queried again once the hierarchical
    /// names they hold resolve.
    clocking_bindings: Vec<clocking::Binding>,
    /// The claims to be the default clocking block of an instance (IEEE
    /// 1800 §14.11), in the order the bodies write them, resolved once
    /// every scope is lowered ([`Self::finish_clocking`]).
    clocking_defaults: Vec<(InstanceId, Loc, DefaultClaim)>,
    /// Where each cycle delay stands, with its instance, for the default
    /// clocking block it waits for.
    cycle_delays: Vec<(InstanceId, Loc)>,
    /// The tasks and functions no call reached when their scope was
    /// lowered, kept for a call through a hierarchy that reaches them
    /// once every scope is lowered.
    unreached: BTreeMap<SubroutineId, subroutine::Unreached>,
    /// The statement of each named block, by the scope it opens, for a
    /// `disable` through a hierarchy.
    block_statements: HashMap<ScopeId, StmtId>,
    /// The subroutines a call the design lowers names: their bodies run,
    /// so they are lowered; a subroutine no call reaches keeps its body
    /// out of the design.
    called: std::collections::HashSet<SubroutineId>,
    /// The diagnostics of the declarations of the subroutines, reported
    /// only if a call the design lowers reaches them: a default value of an
    /// argument, an automatic initializer, or a type it does not read.
    /// Static initializer diagnostics are reported during elaboration
    /// independently of calls, and so is a name declared twice.
    deferred: HashMap<SubroutineId, Vec<Diagnostic>>,
    /// The diagnostics of a subroutine declaration or automatic initializer,
    /// held back until a call reaches it.
    deferring: Option<Vec<Diagnostic>>,
    /// The calls of [`Self::report`], held, repeated or published, so a
    /// caller can tell whether lowering an expression reported anything.
    report_attempts: usize,
    /// The calls of [`Self::report`] with an error, as `report_attempts`
    /// counts every one: a caller that lowers a construct to hold it whole
    /// can tell whether an error was reported for it, in this instance or
    /// in an earlier one of the same module.
    error_attempts: usize,
    /// The syntax node each task and function was read from.
    subroutine_nodes: HashMap<SubroutineId, SyntaxNode>,
    /// The scope of the plan each instance and generate block of the design
    /// was lowered from.
    plan_scopes: HashMap<ScopeId, plan::ScopeId>,
    /// Where each name declared twice was reported, by unit and start.
    declared_twice: std::collections::HashSet<(u32, u32)>,
    /// What the typing layer reported of a constant function, a name it
    /// declares twice. The lowering declares the ports, the parameters and
    /// the variables of a subroutine itself, with a note at the first
    /// declaration, so each word is held until every scope is lowered and
    /// is reported only where the lowering reported none.
    held_duplicates: Vec<Diagnostic>,
    /// The hierarchical names of the expressions lowered so far, resolved
    /// when every scope has declared what it holds.
    references: References,
}

/// Elaborates parsed compilation units into a syntax-free design.
/// With no named top, starts from the modules that no other module instantiates.
/// Use [`elaborate_for_sdf`] to retain the inputs for SDF annotation.
pub fn elaborate(files: Vec<SourceFile>, top: Option<&str>) -> Elaborated {
    lower(&plan::build(files, top), None).0
}

#[derive(Default)]
struct ProceduralBlock {
    /// Absent inside a statement visited only by syntax-based probes.
    scope: Option<ScopeId>,
    /// The anonymous path segment for this block or its objects, if needed.
    segment: Option<usize>,
}

type ProceduralBlocks = HashMap<(plan::ScopeId, TextRange), ProceduralBlock>;

fn lower(
    hierarchy: &plan::Plan,
    specify_sites: Option<&mut reevaluate::SpecifySites>,
) -> (Elaborated, ProceduralBlocks) {
    let mut sources = Sources::new();
    for file in &hierarchy.files {
        sources.add(file.source());
    }
    let mut elaborator = Elaborator {
        hierarchy,
        specify_sites,
        builder: Builder::new(sources),
        unit: 0,
        diagnostics: Vec::new(),
        defs: HashMap::new(),
        nested_defs: HashMap::new(),
        modules: Vec::new(),
        port_views: HashMap::new(),
        port_data: HashMap::new(),
        port_conflicts: std::collections::HashSet::new(),
        port_selects: HashMap::new(),
        explicit_ports: HashSet::new(),
        folded_operands: HashMap::new(),
        array_types: HashMap::new(),
        zero_replications: std::collections::HashSet::new(),
        replications_alone: Vec::new(),
        concatenated: std::collections::HashSet::new(),
        array_calls: HashMap::new(),
        input_sites: HashMap::new(),
        operator_operands: 0,
        fixed_slices: Vec::new(),
        blocks: Vec::new(),
        refusals: None,
        loop_variables: std::collections::HashSet::new(),
        const_ref_formals: std::collections::HashSet::new(),
        ref_formals: std::collections::HashSet::new(),
        detached_references: std::collections::HashSet::new(),
        untaken: Vec::new(),
        non_value_names: HashMap::new(),
        procedural_blocks: HashMap::new(),
        reported: std::collections::HashSet::new(),
        errors_at: std::collections::HashSet::new(),
        reversed_part_selects: std::collections::HashSet::new(),
        typed_errors: std::collections::HashSet::new(),
        refused_calls: std::collections::HashSet::new(),
        bodies: Vec::new(),
        unreached: BTreeMap::new(),
        block_statements: HashMap::new(),
        called: std::collections::HashSet::new(),
        deferred: HashMap::new(),
        deferring: None,
        report_attempts: 0,
        error_attempts: 0,
        subroutine_nodes: HashMap::new(),
        plan_scopes: HashMap::new(),
        declared_twice: std::collections::HashSet::new(),
        held_duplicates: Vec::new(),
        clocking_types: HashMap::new(),
        clocking_bindings: Vec::new(),
        clocking_defaults: Vec::new(),
        cycle_delays: Vec::new(),
        references: References::default(),
    };
    for &precision in &hierarchy.time_precisions {
        elaborator.builder.declare_time_precision(precision);
    }
    elaborator.run();
    (
        Elaborated {
            design: elaborator.builder.finish(),
            diagnostics: elaborator.diagnostics,
        },
        elaborator.procedural_blocks,
    )
}

/// Renders the hierarchy differential tests' display probes.
pub mod probe {
    use super::{plan, SourceFile};
    use crate::design::Severity;

    pub fn lines(files: Vec<SourceFile>, top: Option<&str>) -> Result<Vec<String>, String> {
        let hierarchy = plan::build(files, top);
        if hierarchy
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
        {
            Err(hierarchy.render_diagnostics())
        } else {
            hierarchy.probe_lines()
        }
    }
}

impl Elaborator<'_> {
    fn run(&mut self) {
        let hierarchy = self.hierarchy;
        self.add_gates();
        for (unit, file) in hierarchy.files.iter().enumerate() {
            self.unit = unit as u32;
            let root = file.parse.syntax();
            let mut not_counted = Vec::new();
            if !file.parse.diagnostics().is_empty() {
                not_counted = hierarchy.module_port_lists_under_a_strength(unit);
            }
            for found in file.parse.diagnostics() {
                // The parser does not know what an instantiated name is. Matched
                // by range: no other diagnostic is made at that `(` today.
                if not_counted.contains(&found.range) {
                    continue;
                }
                self.report(Diagnostic::from_syntax(self.unit, found));
            }
            self.check_design_declarations(&root);
            self.collect_definitions(&root);
        }
        for (id, definition) in hierarchy.definitions.iter().enumerate() {
            if definition.enclosing.is_some() {
                self.unit = definition.file as u32;
                self.add_module_definition(id);
            }
        }
        for diagnostic in &hierarchy.diagnostics {
            self.hierarchy_diagnostic(diagnostic);
        }
        if hierarchy.roots.is_empty()
            && !self
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == Code::Definition)
        {
            let message = if self.modules.iter().any(Option::is_some) {
                "every module is instantiated, so the design has no top-level module"
            } else {
                "the design declares no module"
            };
            self.report(Diagnostic::error(
                Code::Definition,
                None,
                message.to_owned(),
            ));
        }
        for &root in &hierarchy.roots {
            self.lower_scope(hierarchy, root, None);
        }
        self.resolve_hierarchical_calls();
        self.resolve_references();
        self.check_automatic_operands();
        self.finish_clocking();
        self.report_held_duplicates();
    }

    fn hierarchy_diagnostic(&mut self, diagnostic: &Diagnostic) {
        if diagnostic.code == Code::Duplicate {
            if diagnostic.section == Some(Section::Typing) {
                // The typing layer's word on a constant function, which
                // the lowering may report itself.
                self.held_duplicates.push(diagnostic.clone());
            }
            // Lowering reports duplicate definitions and block labels with
            // a note at the earlier declaration.
            return;
        }
        match (diagnostic.code, diagnostic.section, diagnostic.loc) {
            // The syntax lowering pass reports these items.
            (
                Code::Unsupported,
                Some(Section::Config | Section::Bind | Section::Clocking | Section::Specify),
                _,
            ) => {}
            (Code::Unsupported, Some(section), Some(loc)) => {
                let what = diagnostic
                    .message
                    .split_once(": ")
                    .map_or(diagnostic.message.as_str(), |(_, what)| what);
                self.unsupported(section, loc, what);
            }
            (Code::Definition, _, Some(loc)) if loc.is_empty() => {
                let mut diagnostic = diagnostic.clone();
                diagnostic.loc = None;
                self.report(diagnostic);
            }
            _ => {
                self.report(diagnostic.clone());
            }
        }
    }

    // ---- positions and diagnostics --------------------------------------

    /// Runs `run` on what the source unit `unit` holds: a node carries no
    /// unit of its own, and [`Self::loc`] reads the one being lowered.
    pub(crate) fn in_unit<T>(&mut self, unit: u32, run: impl FnOnce(&mut Self) -> T) -> T {
        let outer = std::mem::replace(&mut self.unit, unit);
        let result = run(self);
        self.unit = outer;
        result
    }

    /// The source unit the scope of `ctx` is written in.
    pub(crate) fn unit_of(&self, ctx: Ctx) -> u32 {
        self.hierarchy.scopes[ctx.plan_scope].file as u32
    }

    /// Where a node was written.
    pub(crate) fn loc(&self, node: &SyntaxNode) -> Loc {
        self.range(node.text_range())
    }

    /// Where a token was written.
    pub(crate) fn token_loc(&self, token: &SyntaxToken) -> Loc {
        self.range(token.text_range())
    }

    /// The location of the first `NAME` a node holds, or of the node.
    pub(crate) fn name_loc(&self, node: &SyntaxNode) -> Loc {
        node.child_node(NAME)
            .map_or_else(|| self.loc(node), |name| self.loc(&name))
    }

    pub(crate) fn range(&self, range: TextRange) -> Loc {
        Loc::new(self.unit, range.start.as_usize(), range.end.as_usize())
    }

    /// The first `name` token of a node as its own location.
    pub(crate) fn word_loc(&self, node: &SyntaxNode) -> Loc {
        node.first_token()
            .map_or_else(|| self.loc(node), |token| self.token_loc(&token))
    }

    pub(crate) fn error(&mut self, code: Code, loc: Loc, message: String) {
        self.report(Diagnostic::error(code, loc, message));
    }

    /// Reports an invalid call or operand of a void cast once. A
    /// constant expression that reads the same call, in a parameter or in
    /// the body of a function both a parameter and a process call, can
    /// report it as well, before or after.
    pub(crate) fn refuse_call(&mut self, loc: Loc, message: String) {
        self.refused_calls.insert((loc.unit, loc.start));
        self.error(Code::Call, loc, message);
    }

    /// An invalid select or call already diagnosed while lowering an
    /// actual needs no further error about the actual as a whole.
    pub(crate) fn actual_error(&mut self, actual: ExprId, code: Code, message: String) {
        let loc = self.design().expr(actual).loc;
        if !self.reported_in_apart_from_selects(loc) && !self.calls_a_system_task(actual) {
            self.error(code, loc, message);
        }
    }

    /// A construct elaboration does not read yet.
    pub(crate) fn unsupported(&mut self, section: Section, loc: Loc, what: &str) {
        self.report(Diagnostic::unsupported(section, loc, what));
    }

    /// What the statements being lowered refuse where `loc` stands, read
    /// from the syntax of the process or of the body before its statements
    /// are lowered.
    fn refused(&self, loc: Loc) -> &[crate::body_rules::Refusal] {
        self.refusals.as_ref().map_or(&[], |refusals| {
            refusals.at(TextRange::new(
                iapyx_syntax::TextSize::new(loc.start),
                iapyx_syntax::TextSize::new(loc.end),
            ))
        })
    }

    /// Reports a diagnostic. A module elaborated for several instances
    /// reports each of its constructs once. Returns true on the first report.
    pub(crate) fn report(&mut self, diagnostic: Diagnostic) -> bool {
        self.report_attempts += 1;
        if diagnostic.severity == Severity::Error {
            self.error_attempts += 1;
        }
        // Deferred diagnostics report only if a call reaches the subroutine.
        if let Some(deferred) = &mut self.deferring {
            // Reported once when a call reaches the subroutine.
            deferred.push(diagnostic);
            return true;
        }
        if let (Severity::Error, Some(loc)) = (diagnostic.severity, diagnostic.loc) {
            let at = (loc.unit, loc.start);
            if !self.errors_at.insert(at) && self.refused_calls.contains(&at) {
                return false;
            }
        }
        let key = (
            diagnostic.severity,
            diagnostic.code,
            diagnostic.loc,
            diagnostic.message.clone(),
        );
        if !self.reported.insert(key) {
            return false;
        }
        if let (Code::Duplicate, Some(loc)) = (diagnostic.code, diagnostic.loc) {
            self.declared_twice.insert((loc.unit, loc.start));
        }
        if let (Code::Unsupported, Some(loc)) = (diagnostic.code, diagnostic.loc) {
            self.builder.add_unread(loc);
        }
        self.diagnostics.push(diagnostic);
        true
    }

    /// Holds what the typing layer reported of a constant function, a name
    /// it declares twice ([`Self::report_held_duplicates`]).
    pub(crate) fn hold_duplicate(&mut self, diagnostic: &Diagnostic) {
        self.held_duplicates.push(diagnostic.clone());
    }

    /// Reports the names declared twice that the typing layer found in a
    /// constant function, each unless the lowering reported a name declared
    /// twice at the same place: the lowering declares the ports, the
    /// parameters and the variables of a subroutine itself, and its word
    /// stands where it has one, with a note at the first declaration. The
    /// statements of a body are lowered for a call that runs alone, so a
    /// name two of them declare twice is the typing layer's report where
    /// only a constant expression calls the function.
    fn report_held_duplicates(&mut self) {
        for diagnostic in std::mem::take(&mut self.held_duplicates) {
            let reported = diagnostic
                .loc
                .is_some_and(|loc| self.declared_twice.contains(&(loc.unit, loc.start)));
            if !reported {
                self.report(diagnostic);
            }
        }
    }

    fn design(&self) -> &crate::design::Design {
        self.builder.design()
    }

    /// What lowering holds of a procedural expression the typing layer is
    /// asked about.
    fn lowered(&self) -> plan::Lowered<'static> {
        plan::Lowered {
            untaken: self.untaken_branch(),
            ..plan::Lowered::default()
        }
    }

    /// The statement of the branch of an `if` that a constant condition
    /// leaves, while a statement it holds is being lowered.
    fn untaken_branch(&self) -> Option<TextRange> {
        self.untaken.last().copied()
    }

    /// Whether `node` stands in the branch of an `if` that a constant
    /// condition of the instance leaves, which cannot run. Lowering reads a
    /// part select there whatever the order of its bounds, as the typing
    /// layer does of one it is asked about.
    pub(super) fn in_untaken_branch(&self, node: &SyntaxNode) -> bool {
        self.untaken_branch()
            .is_some_and(|branch| branch.contains_range(node.text_range()))
    }

    fn default_nettype_at(&self, offset: u32) -> Option<NetType> {
        self.hierarchy
            .default_nettype_at(self.unit as usize, offset)
    }
}

/// Read once, before hierarchy construction. Planning and lowering need
/// the same port directions and the same default net type at each use.
struct DeclarationReader<'a> {
    file: usize,
    diagnostics: &'a mut Vec<Diagnostic>,
}

impl DeclarationReader<'_> {
    fn loc(&self, node: &SyntaxNode) -> Loc {
        plan::loc(self.file, node.text_range())
    }

    fn error(&mut self, code: Code, loc: Loc, message: String) {
        self.diagnostics.push(Diagnostic::error(code, loc, message));
    }

    fn unsupported(&mut self, section: Section, loc: Loc, what: &str) {
        self.diagnostics
            .push(Diagnostic::unsupported(section, loc, what));
    }

    /// Records `` `default_nettype `` and `` `resetall `` by position (IEEE 1364-2005 clause 19).
    fn collect_default_nettypes(&mut self, root: &SyntaxNode) -> NetTypeHistory {
        let file = self.file;
        NetTypeHistory::read(root, None, |token, message| {
            self.diagnostics.push(
                Diagnostic::error(Code::Syntax, plan::loc(file, token.text_range()), message)
                    .in_section(Section::ImplicitNets),
            );
        })
    }
}

impl Elaborator<'_> {
    // ---- definitions ----------------------------------------------------

    /// Lists what the text defines: its modules, and every other
    /// description and compilation-unit item, which it reports.
    fn add_gates(&mut self) {
        for &kind in GateKind::ALL {
            let name = kind.name().to_owned();
            let def = self.builder.add_def(Def {
                name: name.clone(),
                kind: DefKind::Gate(kind),
                loc: None,
                ports: Vec::new(),
                params: Vec::new(),
            });
            self.defs.insert(name, def);
            self.modules.push(None);
        }
    }

    fn collect_definitions(&mut self, root: &SyntaxNode) {
        for node in root.children() {
            match node.kind() {
                _ if ast::extern_header_keyword(&node).is_some() => continue,
                MODULE_DECL => self.add_module(node),
                UDP_DECL => self.add_primitive(node),
                CONFIG_DECL => {
                    let loc = self.loc(&node);
                    self.unsupported(Section::Config, loc, "a configuration");
                }
                INTERFACE_DECL => self.add_module(node),
                PACKAGE_DECL => self.package(&node),
                PROGRAM_DECL => {
                    let loc = self.loc(&node);
                    self.unsupported(Section::Programs, loc, "the scheduling of a program block");
                    self.add_module(node);
                }
                CLASS_DECL => {
                    let loc = self.loc(&node);
                    self.unsupported(Section::Classes, loc, "a class declaration");
                }
                CHECKER_DECL => {
                    let loc = self.loc(&node);
                    self.unsupported(Section::Checkers, loc, "a checker declaration");
                }
                MODULE_ITEM => self.unit_item(Item::from_node(node)),
                _ => {}
            }
        }
    }

    /// A module: a definition with the ports and the parameters its header
    /// lists.
    fn add_module(&mut self, node: SyntaxNode) {
        let module = ModuleDecl::from_syntax(node.clone());
        let Some(name) = module.name() else {
            return;
        };
        let name = plan::simple_name(name);
        let name_loc = self.name_loc(&node);
        if self.defs.contains_key(&name) {
            let previous = self
                .defs
                .get(&name)
                .and_then(|def| self.design().def(*def).loc);
            let mut diagnostic = Diagnostic::error(
                Code::Definition,
                name_loc,
                format!("the module `{name}` is defined twice"),
            );
            if let Some(previous) = previous {
                diagnostic = diagnostic.with_note(previous, "it was defined here".to_owned());
            }
            self.report(diagnostic);
            return;
        }
        let Some(index) = self.hierarchy.definition(&name) else {
            return;
        };
        self.add_module_definition(index);
    }

    fn add_module_definition(&mut self, index: usize) {
        let definition = &self.hierarchy.definitions[index];
        let node = &definition.node;
        let module = ModuleDecl::from_syntax(node.clone());
        if definition.is_nested_program() {
            self.unsupported(
                Section::Programs,
                self.word_loc(node),
                &format!("the nested program `{}`", definition.name),
            );
        } else if node.kind() == INTERFACE_DECL {
            self.unsupported(
                Section::Interfaces,
                self.loc(node),
                "the full semantics of an interface declaration",
            );
        }
        let (ports, written) = definition.header_ports.clone();
        for diagnostic in &definition.port_diagnostics {
            self.report(diagnostic.clone());
        }
        let params = self.header_params(&module);
        let kind = match node.kind() {
            INTERFACE_DECL => DefKind::Interface,
            PROGRAM_DECL => DefKind::Program,
            _ if module.keyword() == Some("macromodule") => DefKind::Macromodule,
            _ => DefKind::Module,
        };
        let def = self.builder.add_def(Def {
            name: definition.name.clone(),
            kind,
            loc: Some(self.loc(node)),
            ports,
            params,
        });
        if definition.enclosing.is_some() {
            self.nested_defs.insert(index, def);
        } else {
            self.defs.insert(definition.name.clone(), def);
        }
        if let Some(list) = module.header().and_then(|header| header.ports()) {
            let explicit = list
                .ports()
                .filter(|port| {
                    ast::PortDecl::cast(port.clone()).is_some_and(|port| port.is_explicit_port())
                })
                .map(|port| self.loc(&port))
                .collect::<Vec<_>>();
            self.explicit_ports.extend(explicit);
        }
        self.modules.push(Some(module));
        self.port_selects.extend(
            written
                .into_iter()
                .map(|(index, written)| ((def, index), written)),
        );
    }

    /// Report external headers and check where each specparam and each
    /// specify block of a written definition stands, in source order: in a
    /// branch no instance takes and in a definition no instance reaches
    /// too, not only where the block is elaborated. The walk carries the
    /// place around each node, `None` in the body of a module and outside
    /// a definition, where the rule has nothing to report; the items of a
    /// generate region are the body's own. A misplaced specify block is
    /// reported at its keyword and not entered, so the specparams it holds
    /// are not reported too. Lowering skips a misplaced item
    /// ([`Self::no_place_for_specparams`]) and reports none again. Where
    /// each task and function declares its ports is checked in the same
    /// walk, in a package, a checker and a class too, whose other items it
    /// does not read: a default value written after a port of the body is
    /// refused there too. The walk also refuses the defaults and the
    /// initializers Verilog-2005 does not give a task, a function or a
    /// block, and a declaration in a block without a name. The stack is
    /// explicit: it passes through expressions, which nest as deep as an
    /// operator chain is long.
    fn check_design_declarations(&mut self, root: &SyntaxNode) {
        let mut pending = vec![(root.clone(), None)];
        while let Some((node, place)) = pending.pop() {
            let place = match node.kind() {
                kind @ (MODULE_DECL | INTERFACE_DECL | PROGRAM_DECL) => {
                    if let Some(keyword) = ast::extern_header_keyword(&node) {
                        let section = match kind {
                            INTERFACE_DECL => Section::Interfaces,
                            PROGRAM_DECL => Section::Programs,
                            _ => Section::Hierarchy,
                        };
                        self.unsupported(
                            section,
                            self.loc(&node),
                            &format!("an `extern {keyword}` header"),
                        );
                        continue;
                    }
                    match kind {
                        INTERFACE_DECL => Some(Place::OutsideModule("an interface")),
                        PROGRAM_DECL => Some(Place::OutsideModule("a program")),
                        _ => None,
                    }
                }
                // Not elaborated yet, and reported whole: the placement rule
                // is not applied in one, and the grammar of a task or of a
                // function still is. Verilog-2005 has none of the three, so
                // the checks of what it refuses have nothing to read here.
                PACKAGE_DECL | CHECKER_DECL | CLASS_DECL => {
                    for inner in node.descendants() {
                        if matches!(inner.kind(), FUNCTION_DECL | TASK_DECL) {
                            self.refuse_body_ports_beside_a_list(&inner);
                            self.refuse_body_port_defaults(&inner);
                        }
                    }
                    continue;
                }
                FUNCTION_DECL | TASK_DECL => {
                    self.refuse_body_ports_beside_a_list(&node);
                    self.refuse_body_port_defaults(&node);
                    self.refuse_verilog_2005_defaults(&node);
                    self.refuse_verilog_2005_initializers(&node);
                    place
                }
                SEQ_BLOCK | PAR_BLOCK => {
                    self.refuse_verilog_2005_unnamed_block_declarations(&node);
                    self.refuse_verilog_2005_initializers(&node);
                    place
                }
                GENERATE_IF | GENERATE_CASE | GENERATE_FOR | GENERATE_BLOCK => {
                    Some(Place::GenerateBlock)
                }
                SPECIFY_BLOCK => {
                    if let Some(place) = place {
                        self.report(
                            Diagnostic::error(
                                Code::Parameter,
                                self.word_loc(&node),
                                place.specify_message(),
                            )
                            .in_section(Section::Specify),
                        );
                    }
                    continue;
                }
                SPECPARAM_DECL => {
                    if let Some(place) = place {
                        for assign in ast::SpecparamDecl::from_syntax(node.clone()).assignments() {
                            self.report(
                                Diagnostic::error(
                                    Code::Parameter,
                                    self.loc(assign.syntax()),
                                    place.specparam_message(),
                                )
                                .in_section(Section::Specify),
                            );
                        }
                    }
                    continue;
                }
                _ => place,
            };
            // The stack visits the last child pushed first, so the children
            // are pushed in reverse.
            let before = pending.len();
            pending.extend(node.children().map(|child| (child, place)));
            pending[before..].reverse();
        }
    }

    /// Whether the scope an instance's items are lowered in is no place
    /// for a specparam or for a specify block: a generate block, an
    /// interface or a program, which the definition reported
    /// ([`Self::check_design_declarations`]). Lowering only skips the item
    /// there: the paths of a misplaced specify block are not lowered, and
    /// a `PATHPULSE$` specparam there is not reported a second time.
    fn no_place_for_specparams(&self, ctx: Ctx) -> bool {
        let scope = &self.hierarchy.scopes[ctx.plan_scope];
        let definition = match &scope.kind {
            plan::ScopeKind::Generate { .. } => return true,
            plan::ScopeKind::Instance { definition } => *definition,
            plan::ScopeKind::Top => match self.hierarchy.definition(&scope.name) {
                Some(definition) => definition,
                None => return false,
            },
            _ => return false,
        };
        matches!(
            self.hierarchy.definitions[definition].kind,
            plan::DefinitionKind::Interface | plan::DefinitionKind::Program
        )
    }
}

impl DeclarationReader<'_> {
    /// The ports a module's header lists, in order, and, for each port a
    /// non-ANSI header binds to part of its object or to a concatenation
    /// of its objects, what it writes besides the name (IEEE 1364-2005
    /// §12.3.2), by the index of the port. A port of a list of port
    /// declarations has its direction there; a port of a list of names has
    /// the direction its declaration in the body gives it.
    fn header_ports(&mut self, module: &ModuleDecl) -> (Vec<Port>, Vec<(usize, PortExpression)>) {
        let mut ports: Vec<Port> = Vec::new();
        let mut written: Vec<(usize, PortExpression)> = Vec::new();
        let Some(list) = module.header().and_then(|header| header.ports()) else {
            return (ports, written);
        };
        let mut directions: HashMap<String, Vec<Direction>> = HashMap::new();
        for item in module.items() {
            let Item::Port(decl) = item else { continue };
            let Some(direction) = decl.direction().and_then(direction_of) else {
                continue;
            };
            for item in decl.names() {
                if let Some(name) = item.name() {
                    directions
                        .entry(identifier_key(name).to_owned())
                        .or_default()
                        .push(direction);
                }
            }
        }
        let nodes: Vec<SyntaxNode> = list.ports().collect();
        // A header of port declarations may list several names for one
        // declaration, `input a, b`. Read as Verilog-2005, the parser
        // gives the second a node of its own, which takes the direction of
        // the declaration before it.
        let ansi = nodes.iter().any(|node| node.kind() == PORT_DECL);
        let mut direction = Some(Direction::Inout);
        for node in &nodes {
            match node.kind() {
                PORT_DECL => {
                    let decl = ast::PortDecl::from_syntax(node.clone());
                    // An interface port has no direction; elaboration
                    // reports it (IEEE 1800 clause 25).
                    if interface_port(&decl) {
                        continue;
                    }
                    direction = decl.direction().and_then(direction_of).or(direction);
                    if decl.is_explicit_port() {
                        // `direction .name(expr)` names the port apart from
                        // the object it binds (IEEE 1800 §23.2.2.1/2). The
                        // body declares the object, and the port alone has
                        // the direction.
                        let name = node.child_text(NAME).unwrap_or_default().to_owned();
                        let mut port = Port {
                            name,
                            object: None,
                            members: Vec::new(),
                            direction,
                            default: false,
                            loc: self.loc(node),
                        };
                        // Every reference takes the direction of the port.
                        let taken = match port_object(node) {
                            PortObject::Concatenation(concat) => concat
                                .children()
                                .filter_map(|operand| selected_path(&operand))
                                .filter_map(|(name, _)| {
                                    Some((identifier_key(&name).to_owned(), vec![direction?]))
                                })
                                .collect(),
                            _ => HashMap::new(),
                        };
                        if let Some(expression) = self.explicit_port_object(node, &mut port, &taken)
                        {
                            written.push((ports.len(), expression));
                        }
                        // The port is no object of the module, even where
                        // the object has its name.
                        if port.object.is_none() && port.members.is_empty() {
                            port.object = Some(port.name.clone());
                        }
                        ports.push(port);
                        continue;
                    }
                    for item in decl.names() {
                        let Some(name) = item.name() else {
                            continue;
                        };
                        ports.push(Port {
                            name: name.to_owned(),
                            object: None,
                            members: Vec::new(),
                            direction,
                            default: direction == Some(Direction::Input) && item.value().is_some(),
                            loc: item
                                .syntax()
                                .child_node(NAME)
                                .map_or_else(|| self.loc(item.syntax()), |name| self.loc(&name)),
                        });
                    }
                }
                PORT if ansi => {
                    // A header of port declarations takes, where a port
                    // stands, a name that inherits the declaration before
                    // it, and nothing else (IEEE 1800 §23.2.2, A.2.1.2). A
                    // concatenation, a select and `.EXT(sig)` are ports of a
                    // header of names; here each is reported where it
                    // stands and the design is incomplete.
                    let path = node.child_node(PATH_EXPR);
                    let at = self.loc(node);
                    let mut name = path
                        .as_ref()
                        .and_then(|path| path.child_text(PATH_NAME))
                        .unwrap_or_default()
                        .to_owned();
                    let mut direction = direction;
                    match header_port(node) {
                        HeaderPort::Name | HeaderPort::Empty => {}
                        HeaderPort::Select => self.unsupported(
                            Section::Ports,
                            at,
                            "a bit or part select in a port of the header",
                        ),
                        HeaderPort::Concatenation => {
                            self.unsupported(Section::Ports, at, "a concatenated port expression");
                        }
                        HeaderPort::Explicit => {
                            // The port keeps the name an instance connects.
                            name = node.child_text(NAME).unwrap_or_default().to_owned();
                            direction = None;
                            self.unsupported(
                                Section::Ports,
                                at,
                                &format!(
                                    "the port `.{name}( ... )` with a name apart from its object"
                                ),
                            );
                        }
                        HeaderPort::Other => self.unsupported(
                            Section::Ports,
                            at,
                            "a port expression in a header of port declarations",
                        ),
                    }
                    ports.push(Port {
                        name,
                        object: None,
                        members: Vec::new(),
                        direction,
                        default: false,
                        loc: path.map_or(at, |path| self.loc(&path)),
                    });
                }
                PORT if node.children_with_tokens().any(|part| part.kind() == DOT) => {
                    // `.external(internal)` names the port apart from the
                    // object it binds (IEEE 1364-2005 §12.3.2): an instance
                    // connects the port as `external`, and the object is
                    // the one the body declares as `internal`. A select or
                    // a concatenation in the parentheses is read as it is
                    // in a port that is a plain name.
                    let loc = self.loc(node);
                    let name = node.child_text(NAME).unwrap_or_default().to_owned();
                    let mut port = Port {
                        name,
                        object: None,
                        members: Vec::new(),
                        direction: None,
                        default: false,
                        loc,
                    };
                    if let Some(expression) =
                        self.explicit_port_object(node, &mut port, &directions)
                    {
                        written.push((ports.len(), expression));
                    }
                    ports.push(port);
                }
                PORT => {
                    // `bus` is a port for the object, and `bus[1]` a port
                    // for that bit of it (IEEE 1364-2005 §12.3.2). A select
                    // gives the port no name, so an instance connects it by
                    // position, as Icarus Verilog reads it. `{b, c}` is one
                    // port for the concatenation of its references, without
                    // a name: an instance connects it by position alone.
                    let at = self.loc(node);
                    match (selected_path(node), node.child_node(CONCAT)) {
                        (Some((name, path)), _) => {
                            let path_selects = path.child_nodes(SELECT).collect::<Vec<_>>();
                            if path_selects.is_empty() {
                                ports.push(Port {
                                    name,
                                    object: None,
                                    members: Vec::new(),
                                    direction: None,
                                    default: false,
                                    loc: at,
                                });
                            } else {
                                written.push((ports.len(), PortExpression::Select(path_selects)));
                                ports.push(Port {
                                    name: String::new(),
                                    object: Some(name),
                                    members: Vec::new(),
                                    direction: None,
                                    default: false,
                                    loc: at,
                                });
                            }
                        }
                        (None, Some(concat)) => {
                            let mut port = Port {
                                name: String::new(),
                                object: None,
                                members: Vec::new(),
                                direction: None,
                                default: false,
                                loc: at,
                            };
                            let expression =
                                self.concatenation_port(&mut port, &concat, &directions);
                            written.push((ports.len(), expression));
                            ports.push(port);
                        }
                        (None, None) => {
                            if node.first_token().is_some() {
                                self.error(
                                    Code::Port,
                                    at,
                                    "a port reference must be a simple name with an optional bit or part select".to_owned(),
                                );
                            }
                            ports.push(Port {
                                name: String::new(),
                                object: None,
                                members: Vec::new(),
                                direction: None,
                                default: false,
                                loc: at,
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        // A non-ANSI list has one node per slot. Repeating a plain
        // reference ties the slots to one object (§23.2.2.1, example 6).
        // An explicit name or an ANSI declaration defines a new port.
        let mut external = HashMap::new();
        for (slot, port) in ports.iter_mut().enumerate() {
            if !port.name.is_empty() {
                let implicit = !ansi && matches!(header_port(&nodes[slot]), HeaderPort::Name);
                if let Some(&(first, was_implicit)) = external.get(identifier_key(&port.name)) {
                    if !(implicit && was_implicit) {
                        self.diagnostics
                            .push(duplicate_declaration(&port.name, port.loc, first));
                        // Keep the local binding and position for recovery.
                        // Only the first definition is reachable by name.
                        if port.object.is_none() && port.members.is_empty() {
                            port.object = Some(port.name.clone());
                        }
                        port.name.clear();
                    }
                } else {
                    external.insert(identifier_key(&port.name), (port.loc, implicit));
                }
            }
            // Only a header of names takes directions from the body.
            // Instance connections already use these directions before
            // the body declarations of the child are checked.
            if ansi {
                continue;
            }
            if let Some(direction) = directions
                .get(identifier_key(port.object_name()))
                .and_then(|declarations| declarations.last())
            {
                port.direction = Some(*direction);
            }
        }
        (ports, written)
    }

    /// Reads what the parentheses of a port written `.external(expression)`
    /// bind it to, in a header of names (IEEE 1364-2005 §12.3.2) and in an
    /// ANSI-style one (IEEE 1800 §23.2.2.2) alike. Gives what the
    /// expression writes beside a plain name.
    fn explicit_port_object(
        &mut self,
        node: &SyntaxNode,
        port: &mut Port,
        directions: &HashMap<String, Vec<Direction>>,
    ) -> Option<PortExpression> {
        let object = match port_object(node) {
            // The parentheses of an ANSI-style port take an expression, so
            // an operand that is no port reference is unread and no error.
            PortObject::Concatenation(concat)
                if node.kind() == PORT_DECL
                    && concat
                        .children()
                        .any(|operand| selected_path(&operand).is_none()) =>
            {
                PortObject::Other
            }
            object => object,
        };
        match object {
            PortObject::Name(object) => {
                if identifier_key(&object) != identifier_key(&port.name) {
                    port.object = Some(object);
                }
                None
            }
            // `.SEL(bus[1])` binds that bit of `bus`.
            PortObject::Select { name: object, path } => {
                port.object = Some(object);
                Some(PortExpression::Select(path.child_nodes(SELECT).collect()))
            }
            // `.CX({b, c})` binds the concatenation of its references, and
            // connects by `CX`.
            PortObject::Concatenation(concat) => {
                Some(self.concatenation_port(port, &concat, directions))
            }
            // `.E()` connects to nothing inside the module.
            PortObject::Empty => {
                port.object = Some(String::new());
                Some(PortExpression::Empty)
            }
            PortObject::Other => {
                port.object = Some(String::new());
                self.unsupported(
                    Section::Ports,
                    port.loc,
                    &format!("the port `.{}` bound to an expression", port.name),
                );
                None
            }
        }
    }

    /// Retains each reference and its own direction so every instance can
    /// declare the member even when the port as a whole cannot bind.
    fn concatenation_port(
        &mut self,
        port: &mut Port,
        concat: &SyntaxNode,
        directions: &HashMap<String, Vec<Direction>>,
    ) -> PortExpression {
        let mut references = Vec::new();
        let mut bindable = true;
        let mut mixed = false;
        if concat.children().next().is_none() {
            self.error(
                Code::Port,
                self.loc(concat),
                "a concatenation in a port must contain at least one port reference".to_owned(),
            );
            bindable = false;
        }
        for operand in concat.children() {
            if operand.kind() == SELECT {
                self.error(
                    Code::Port,
                    self.loc(&operand),
                    "a select on a concatenation is not a port reference".to_owned(),
                );
                bindable = false;
                continue;
            }
            let Some((name, path)) = selected_path(&operand) else {
                self.error(
                    Code::Port,
                    self.loc(&operand),
                    "a port reference must be a simple name with an optional bit or part select"
                        .to_owned(),
                );
                bindable = false;
                continue;
            };
            let declared = directions
                .get(identifier_key(&name))
                .map(Vec::as_slice)
                .unwrap_or_default();
            let direction = declared.first().copied();
            if let Some(direction) = direction {
                mixed |= *port.direction.get_or_insert(direction) != direction;
            }
            bindable &= declared.len() == 1;
            port.members.push(name);
            references.push(PortReference { path, direction });
        }
        if mixed {
            let called = concatenation_called(port);
            self.unsupported(
                Section::Ports,
                port.loc,
                &format!("the concatenation port `{called}` whose references are declared with different directions"),
            );
            port.direction = None;
            bindable = false;
        }
        if !bindable {
            port.object = Some(String::new());
        }
        PortExpression::Concatenation {
            references,
            bindable,
        }
    }
}

impl Elaborator<'_> {
    /// The parameters a module header's `#( ... )` lists, in order.
    fn header_params(&self, module: &ModuleDecl) -> Vec<Param> {
        let Some(decl) = module.header().and_then(|header| header.params()) else {
            return Vec::new();
        };
        decl.assignments()
            .filter_map(|assign| {
                let name = assign.name()?.to_owned();
                let loc = self.name_loc(assign.syntax());
                Some(Param { name, loc })
            })
            .collect()
    }

    /// An item of the compilation unit, outside every description.
    fn unit_item(&mut self, item: Item) {
        let loc = self.loc(item.syntax());
        match item {
            // The plan reads what the definitions after an import name.
            Item::Import(_) | Item::Timeunit(_) | Item::Error(_) => {}
            _ => self.unread_item(item, loc),
        }
    }

    // ---- the instance tree ----------------------------------------------

    /// Lowers one resolved hierarchy scope, then its children. Declarations
    /// precede processes and port connections so they can reference any object.
    fn lower_scope(&mut self, hierarchy: &plan::Plan, id: plan::ScopeId, parent: Option<Ctx>) {
        let scope = &hierarchy.scopes[id];
        let site = scope.node.as_ref();
        let (ctx, def) = match &scope.kind {
            plan::ScopeKind::Generate { .. } => {
                let parent = parent.expect("generate scope has a parent");
                self.unit = scope.file as u32;
                let loc = self.loc(site.expect("generate scope has a source node"));
                let block = self.builder.add_scope(Scope {
                    kind: ScopeKind::Generate,
                    name: scope.name.clone(),
                    parent: Some(parent.scope),
                    instance: parent.instance,
                    objects: Vec::new(),
                    loc,
                });
                (Ctx::new(parent.instance, block, id), None)
            }
            plan::ScopeKind::Gate { kind } => {
                let parent = parent.expect("gate has an enclosing scope");
                let instantiation = scope.instantiation.as_ref().expect("gate instantiation");
                if let Some(kind) = GateKind::from_name(kind) {
                    self.lower_gate(
                        parent,
                        instantiation,
                        site.expect("gate instance"),
                        &scope.name,
                        kind,
                        scope.element.as_ref(),
                    );
                }
                return;
            }
            kind => {
                let index = match kind {
                    plan::ScopeKind::Top => {
                        hierarchy.definition(&scope.name).expect("root definition")
                    }
                    plan::ScopeKind::Instance { definition } => *definition,
                    _ => unreachable!(),
                };
                let definition = &hierarchy.definitions[index];
                let def = if definition.enclosing.is_some() {
                    self.nested_defs.get(&index)
                } else {
                    self.defs.get(&definition.name)
                };
                let Some(&def) = def else {
                    return;
                };
                let module = self.modules[def.index()].clone();
                let loc = match site {
                    Some(node) => self.name_loc(node),
                    None => {
                        self.unit = scope.file as u32;
                        if let Some(header) = module.as_ref().and_then(ModuleDecl::header) {
                            self.name_loc(header.syntax())
                        } else {
                            self.design().def(def).loc.expect("definition location")
                        }
                    }
                };
                let (connections, delay) = match (parent, site, &scope.instantiation) {
                    (Some(parent), Some(node), Some(instantiation)) => self.instance_inputs(
                        parent,
                        def,
                        node,
                        instantiation,
                        scope.element.is_some(),
                    ),
                    _ => (Vec::new(), None),
                };
                // The connection can declare nets in the parent even
                // though nested programs have no design instance (§24.3).
                if definition.is_nested_program() {
                    return;
                }
                let instance = self.builder.add_instance(Instance {
                    def,
                    name: scope.name.clone(),
                    parent: parent.map(|parent| parent.instance),
                    parent_scope: parent.map(|parent| parent.scope),
                    children: Vec::new(),
                    scope: None,
                    processes: Vec::new(),
                    paths: Vec::new(),
                    pulse_styles: Vec::new(),
                    timing_checks: Vec::new(),
                    clocking_blocks: Vec::new(),
                    default_clocking: None,
                    connections,
                    delay,
                    time_scale: None,
                    loc,
                });
                if let Some(parent) = parent {
                    if self.design().def(def).kind == DefKind::Udp {
                        self.bind_terminals(parent, instance, scope.element.as_ref());
                    }
                } else {
                    self.builder.add_root(instance);
                }
                let Some(module) = module else { return };
                self.unit = scope.file as u32;
                let own_scope = self.builder.add_scope(Scope {
                    kind: ScopeKind::Instance,
                    name: scope.name.clone(),
                    parent: None,
                    instance,
                    objects: Vec::new(),
                    loc: self.loc(module.syntax()),
                });
                let ctx = Ctx::new(instance, own_scope, id);
                self.builder.set_scope(instance, own_scope);
                self.builder.set_time_scale(instance, definition.time_scale);
                for diagnostic in &definition.time_diagnostics {
                    self.report(diagnostic.clone());
                }
                (ctx, Some(def))
            }
        };
        let unit = self.unit;
        self.plan_scopes.insert(ctx.scope, id);
        self.non_value_names
            .insert(ctx.scope, hierarchy.hierarchy_names(id));
        for process in &scope.processes {
            self.declare_block_names(ctx.scope, process);
        }
        if let plan::ScopeKind::Generate {
            genvar: Some((name, value)),
            ..
        } = &scope.kind
        {
            let loc = self.design().scope(ctx.scope).loc;
            self.declare_parameter(
                Object {
                    name: name.clone(),
                    scope: ctx.scope,
                    ty: 0.into(),
                    kind: ObjKind::Param {
                        local: true,
                        default: None,
                        value: None,
                        origin: ParameterOrigin::Default,
                        value_loc: None,
                    },
                    port: None,
                    implicit: false,
                    automatic: false,
                    net: None,
                    loc,
                },
                &plan::Value::integer(*value),
                &plan::param::ResolvedType::Inferred(None),
            );
        }
        // The parameters and the specparams are declared as they are written,
        // so a name the scope declares twice is reported at its second
        // declaration.
        let mut constants: Vec<(Loc, usize, bool)> = scope
            .params
            .iter()
            .enumerate()
            .map(|(index, param)| (self.name_loc(&param.declared.decl), index, false))
            .chain(
                scope
                    .specparams
                    .iter()
                    .enumerate()
                    .map(|(index, specparam)| {
                        (self.name_loc(&specparam.declared.decl), index, true)
                    }),
            )
            .collect();
        constants.sort_by_key(|(loc, _, _)| (loc.unit, loc.start));
        let mut specparams = Vec::new();
        for (_, index, is_specparam) in constants {
            if is_specparam {
                let specparam = &scope.specparams[index];
                let loc = self.name_loc(&specparam.declared.decl);
                let (value, ty) = self.constant_object(&specparam.value, &specparam.ty, loc);
                specparams.push((index, &specparam.declared));
                let object = self.declare(Object {
                    name: specparam.declared.name.clone(),
                    scope: ctx.scope,
                    ty,
                    kind: ObjKind::Specparam {
                        value,
                        ordered: !specparam.declared.in_specify,
                    },
                    port: None,
                    implicit: false,
                    automatic: false,
                    net: None,
                    loc,
                });
                if let (Some(sites), Some(object)) = (&mut self.specify_sites, object) {
                    sites.specparams.insert(object, (ctx.plan_scope, index));
                }
                continue;
            }
            let param = &scope.params[index];
            // Bind the whole scope before reading any use, including the
            // header. An inner typedef hides an outer name even at a use
            // that precedes the inner declaration (IEEE 1800-2017 §6.18).
            let loc = self.name_loc(&param.declared.decl);
            if param.declared.typedef {
                let (_, ty) = self.constant_object(&param.value, &param.ty, loc);
                let decl = ast::TypedefDecl::from_syntax(param.declared.decl.clone());
                self.declare_typedef_name(ctx, &decl, Some(ty));
                continue;
            }
            let default = param.declared.default.as_ref().map(|node| self.loc(node));
            self.declare_parameter(
                Object {
                    name: param.declared.name.clone(),
                    scope: ctx.scope,
                    ty: 0.into(),
                    kind: ObjKind::Param {
                        local: param.declared.local,
                        default,
                        value: None,
                        origin: param.origin,
                        value_loc: param.value_loc,
                    },
                    port: None,
                    implicit: false,
                    automatic: false,
                    net: None,
                    loc,
                },
                &param.value,
                &param.ty,
            );
        }
        self.record_specparam_reads(ctx, &specparams);
        if let Some(def) = def {
            if let Some(module) = self.modules[def.index()].clone() {
                self.declare_header(ctx, &module);
            }
        }
        for item in &scope.items {
            if let ast::GenerateKind::Item(item) = item {
                self.declare_item(ctx, def, item.clone());
            }
        }
        if let Some(def) = def {
            self.finish_ports(ctx, def);
        } else {
            self.builder.sort_scope(ctx.scope);
        }
        self.hierarchy_names_of_objects(ctx, scope);
        // An instance can precede an implicit net that the nested body
        // reads. Give each net its planned first-use location before
        // lowering children. Lookup checks that location against the
        // reference in the body (§6.10, §23.4).
        for (name, at) in hierarchy.implicit_nets(id) {
            self.implicit_net(ctx, name, at);
        }
        // The tasks and functions are declared before the processes, which
        // call them wherever they stand; the bodies the calls reach are
        // lowered after.
        let mut pending = self
            .declare_subroutines(ctx, &scope.items)
            .into_iter()
            .peekable();
        let mut subroutines = Vec::new();
        let mut path_declarations = specify::PathDeclarations::default();
        let mut children = scope.children.iter().copied().peekable();
        for item in &scope.items {
            if let ast::GenerateKind::Item(item) = item {
                let start = item.syntax().text_range().start;
                while let Some(child) = children.next_if(|&child| {
                    hierarchy.scopes[child]
                        .node
                        .as_ref()
                        .is_some_and(|node| node.text_range().start < start)
                }) {
                    self.lower_scope(hierarchy, child, Some(ctx));
                    self.unit = unit;
                }
                // An initializer of a subroutine names what a statement
                // here would, so it is lowered in its place among the items.
                if let Some(declared) = pending.next_if(|next| next.node == *item.syntax()) {
                    subroutines.push(self.lower_subroutine_initializers(ctx, declared));
                }
                self.elaborate_item(ctx, item.clone(), &mut path_declarations);
            }
        }
        self.give_pulse_limits(path_declarations);
        for child in children {
            self.lower_scope(hierarchy, child, Some(ctx));
            self.unit = unit;
        }
        let bodies = self.lower_subroutine_bodies(ctx, subroutines);
        if !scope.processes.is_empty() || bodies > 0 {
            self.assign_block_segments(ctx);
        }
    }

    /// Number the anonymous procedural blocks lowered so far in a design
    /// scope, for its paths and for the display probes.
    fn assign_block_segments(&mut self, ctx: Ctx) {
        // Port connections and continuous assignments can have introduced
        // implicit nets. Reserve their names along with explicit declarations.
        let design = self.design();
        let objects = design
            .scope(ctx.scope)
            .objects
            .iter()
            .map(|&id| design.object(id).name.as_str());
        let segments = self.hierarchy.block_segments(ctx.plan_scope, objects);
        for (range, n) in segments {
            let block = self
                .procedural_blocks
                .entry((ctx.plan_scope, range))
                .or_default();
            block.segment = Some(n);
            if let Some(scope) = block.scope {
                self.builder.set_block_segment(scope, n);
            }
        }
    }

    /// Local definitions and generate labels are names of their enclosing
    /// scope (IEEE 1800-2017 §27.5, §23.9), the name space of the objects
    /// and of the genvars of that scope (§3.13). A label that spells a net,
    /// a variable, an event, a parameter, a port or a genvar of the scope is
    /// declared twice, at the later of the two with a note at the earlier,
    /// whether or not the block is selected. Each block of a loop declares
    /// the loop index as an implicit localparam (§27.4), so a label in the
    /// loop's block that spells the index is declared twice as well. A label
    /// that spells another generate block, an instance or a specparam the
    /// plan reports, and a block of a process or a subroutine reports the
    /// shared name where it is declared.
    fn hierarchy_names_of_objects(&mut self, ctx: Ctx, scope: &plan::Scope) {
        let labels = scope.hierarchy_labels();
        if labels.is_empty() {
            return;
        }
        let genvars: HashMap<String, SyntaxNode> = scope.genvar_declarations().collect();
        for (name, label) in labels {
            let label = self.loc(&label);
            let object = self
                .design()
                .lookup(ctx.scope, &name)
                .map(|id| self.design().object(id))
                .filter(|object| !matches!(object.kind, ObjKind::Specparam { .. }))
                .map(|object| object.loc);
            let genvar = genvars.get(&name).map(|node| self.loc(node));
            if let Some(first) = object.or(genvar) {
                let (later, first) = if first.start < label.start {
                    (label, first)
                } else {
                    (first, label)
                };
                self.duplicate_object(&name, later, first);
            }
        }
    }

    /// Declares a parameter with its value. The object's type is the type
    /// the parameter took: a type parameter's object names the type it
    /// stands for, an array parameter's its dimensions. The value and the
    /// type come from [`Self::constant_object`], which a specparam shares.
    fn declare_parameter(
        &mut self,
        mut object: Object,
        value: &plan::Value,
        ty: &plan::param::ResolvedType,
    ) {
        let loc = object.loc;
        let (value, ty) = self.constant_object(value, ty, loc);
        object.ty = ty;
        if let ObjKind::Param { value: slot, .. } = &mut object.kind {
            *slot = value;
        }
        self.declare(object);
    }

    /// The value a parameter or a specparam takes as the design holds it,
    /// and the type it took: a type parameter's object names the type it
    /// stands for, an array parameter's its dimensions.
    fn constant_object(
        &mut self,
        value: &plan::Value,
        ty: &plan::param::ResolvedType,
        loc: Loc,
    ) -> (Option<Const>, TypeId) {
        use iapyx_value::Sign;
        use plan::param::ResolvedType;
        let (value, ty) = match value {
            plan::Value::Int(bits, sign) => {
                let signed = *sign == Sign::Signed;
                let mut ty = match ty {
                    ResolvedType::Integral { .. } | ResolvedType::Inferred(Some(_)) => {
                        self.parameter_type(ty, loc)
                    }
                    _ => Type::logic(vec![Dim::new(i64::from(bits.width()) - 1, 0)], signed),
                };
                if !ty.is_error() {
                    ty.signed = signed;
                }
                (
                    Some(Const::Int {
                        value: bits.clone(),
                        signed,
                    }),
                    self.builder.add_type(ty),
                )
            }
            plan::Value::Real(real) => {
                let ty = match ty {
                    ResolvedType::Real(_) | ResolvedType::Inferred(Some(_)) => {
                        self.parameter_type(ty, loc)
                    }
                    _ => Type::of(Element::Real),
                };
                (Some(Const::Real(*real)), self.builder.add_type(ty))
            }
            plan::Value::Str(bytes) => (
                Some(Const::Str(bytes.clone())),
                self.builder.add_type(Type::of(Element::String)),
            ),
            plan::Value::Type(ty) => {
                // The parameter's object is of the type it names.
                let id = self.builder.add_type(ty.clone());
                (Some(Const::Type(id)), id)
            }
            plan::Value::Array { .. } => {
                let ty = self.parameter_type(ty, loc);
                (constant(value), self.builder.add_type(ty))
            }
            plan::Value::Error => (None, self.builder.add_type(Type::ERROR)),
        };
        (value, ty)
    }

    /// The type of a design object that has a parameter's type: its
    /// element, its packed range, and for an array a dimension per
    /// unpacked one, the first written outermost.
    fn parameter_type(&mut self, ty: &plan::param::ResolvedType, loc: Loc) -> Type {
        use plan::param::ResolvedType;
        match ty {
            ResolvedType::Integral { .. }
            | ResolvedType::Real(_)
            | ResolvedType::String
            | ResolvedType::Array { .. } => plan::declared_parameter_type(ty)
                .as_ref()
                .and_then(plan::elaborated_type)
                .unwrap_or_else(|| {
                    self.unsupported(
                        Section::Parameters,
                        loc,
                        "a parameter index outside 64 bits",
                    );
                    Type::ERROR
                }),
            ResolvedType::Inferred(Some(ty)) => {
                let Some(mut ty) = plan::elaborated_type(ty) else {
                    self.unsupported(Section::Parameters, loc, "the inferred parameter type");
                    return Type::ERROR;
                };
                // Even one bit of an implicit parameter is selectable (§6.20.2).
                if ty.unpacked.is_empty() && ty.is_vector() && ty.select_range().is_none() {
                    ty.packed.push(Dim::new(0, 0));
                }
                ty
            }
            ResolvedType::Type
            | ResolvedType::Error
            | ResolvedType::Inferred(None)
            | ResolvedType::Signing(_) => Type::ERROR,
        }
    }

    // ---- names ----------------------------------------------------------

    /// A local body sees the instance that declares it (§23.4). Skip
    /// intervening instantiation sites, whose names are not in scope.
    fn lexical_parent(&self, scope: ScopeId) -> Option<ScopeId> {
        let design = self.design();
        let here = design.scope(scope);
        if let Some(parent) = here.parent {
            return Some(parent);
        }
        let planned = *self.plan_scopes.get(&scope)?;
        let owner = self.hierarchy.scopes[planned].declaring_instance?;
        let mut instance = here.instance;
        loop {
            instance = design.instance(instance).parent?;
            let scope = design.instance(instance).scope?;
            if self.plan_scopes.get(&scope) == Some(&owner) {
                return Some(scope);
            }
        }
    }

    /// Objects, block labels and hierarchy names share a namespace. Resolve
    /// the nearest declaration before checking its use.
    fn declarations_named<'s>(
        &'s self,
        ctx: Ctx,
        name: &'s str,
    ) -> impl Iterator<Item = (ScopeId, LexicalDeclaration)> + 's {
        let design = self.design();
        let key = identifier_key(name);
        std::iter::successors(Some(ctx.scope), |&scope| self.lexical_parent(scope)).filter_map(
            move |scope| {
                design
                    .lookup(scope, name)
                    .map(LexicalDeclaration::Object)
                    .or_else(|| {
                        self.non_value_names
                            .get(&scope)?
                            .get(key)
                            .copied()
                            .map(LexicalDeclaration::NonValue)
                    })
                    .map(|declaration| (scope, declaration))
            },
        )
    }

    pub(crate) fn lookup(&self, ctx: Ctx, name: &str) -> Option<ObjectId> {
        match self.declarations_named(ctx, name).next()? {
            (_, LexicalDeclaration::Object(id)) => Some(id),
            (_, LexicalDeclaration::NonValue(_)) => None,
        }
    }

    fn referenced_object(
        &mut self,
        declaration: LexicalDeclaration,
        name: &str,
        loc: Loc,
    ) -> Option<ObjectId> {
        match declaration {
            LexicalDeclaration::Object(id) => self.check_reference_order(id, loc).then_some(id),
            LexicalDeclaration::NonValue(kind) => {
                let mut diagnostic =
                    Diagnostic::error(Code::Undeclared, loc, self.value_error(kind, name));
                if let NonValueName::Block(declared) = kind {
                    diagnostic = diagnostic.with_note(declared, "block declared here");
                }
                self.report(diagnostic);
                None
            }
        }
    }

    /// Whether a declaration stands after the use at `loc`.
    fn follows(&self, declaration: LexicalDeclaration, loc: Loc) -> bool {
        // A specparam in a specify block has no order constraint (§6.20.5).
        if let LexicalDeclaration::Object(id) = declaration {
            if let ObjKind::Specparam { ordered: false, .. } = self.design().object(id).kind {
                return false;
            }
        }
        self.declared_loc(declaration)
            .is_some_and(|declared| declared.unit == loc.unit && declared.start > loc.start)
    }

    /// Search outwards past objects declared after the use (IEEE 1800
    /// §23.9). Connections and procedural reads see the same declaration.
    /// Keep the nearest skipped object for a diagnostic if none is visible.
    /// A block, an instance or a subroutine is found in either order, as
    /// the name of a scope or of a call can precede it.
    fn visible_declaration(
        &self,
        ctx: Ctx,
        name: &str,
        loc: Loc,
    ) -> (Option<LexicalDeclaration>, Option<ObjectId>) {
        let mut later = None;
        let visible = self
            .declarations_named(ctx, name)
            .map(|(_, declaration)| declaration)
            .find(|&declaration| match declaration {
                LexicalDeclaration::Object(id) if self.follows(declaration, loc) => {
                    later.get_or_insert(id);
                    false
                }
                _ => true,
            });
        (visible, later)
    }

    /// [`Self::visible_declaration`] for a name used as a value. In a
    /// connection or on the left of a continuous assignment no later
    /// declaration of any kind is a previous one: an instance or a block
    /// named further on leaves the name to an earlier enclosing declaration
    /// or to an implicit net (IEEE 1800 §6.10), and the planner declares its
    /// implicit nets by the same order. Any other read of a name a later
    /// block or instance of the scope takes is an error. The nearest
    /// declaration skipped comes second, with the scope that holds it.
    fn visible_value(
        &self,
        ctx: Ctx,
        name: &str,
        loc: Loc,
    ) -> (
        Option<LexicalDeclaration>,
        Option<(ScopeId, LexicalDeclaration)>,
    ) {
        let mut later = None;
        let visible = self
            .declarations_named(ctx, name)
            .find(|&(scope, declaration)| {
                let ordered =
                    ctx.fold_selects || matches!(declaration, LexicalDeclaration::Object(_));
                let follows = ordered && self.follows(declaration, loc);
                if follows {
                    later.get_or_insert((scope, declaration));
                }
                !follows
            })
            .map(|(_, declaration)| declaration);
        (visible, later)
    }

    /// Whether a connection or a continuous assignment target reads `id`, a
    /// parameter its own scope declares after it, as name resolution does.
    /// It is no net the use could declare, and both references accept the
    /// connection.
    fn reads_later_parameter(&self, ctx: Ctx, id: ObjectId) -> bool {
        let object = self.design().object(id);
        ctx.fold_selects
            && object.scope == ctx.scope
            && matches!(object.kind, ObjKind::Param { .. })
    }

    fn expression_object(
        &mut self,
        ctx: Ctx,
        name: &str,
        loc: Loc,
        implicit: bool,
    ) -> Option<ObjectId> {
        let (visible, later) = self.visible_value(ctx, name, loc);
        if let Some(declaration) = visible {
            return self.referenced_object(declaration, name, loc);
        }
        // A later declaration in this scope would collide with an
        // implicit net. Report the earlier use at its source position. A
        // parameter alone is read there, as name resolution reads it.
        match later {
            Some((_, LexicalDeclaration::Object(id))) if self.reads_later_parameter(ctx, id) => {
                Some(id)
            }
            Some((scope, _)) if scope == ctx.scope => self.missing_object(ctx, name, loc, later),
            _ if implicit => self.implicit_net(ctx, name, loc),
            _ => self.missing_object(ctx, name, loc, later),
        }
    }

    fn missing_object(
        &mut self,
        ctx: Ctx,
        name: &str,
        loc: Loc,
        later: Option<(ScopeId, LexicalDeclaration)>,
    ) -> Option<ObjectId> {
        let later = later.map(|(_, declaration)| declaration);
        if let Some(declaration @ LexicalDeclaration::NonValue(_)) = later {
            return self.referenced_object(declaration, name, loc);
        }
        if let Some(LexicalDeclaration::Object(id)) = later {
            // A specparam has its own declaration-order diagnostic.
            if !self.check_reference_order(id, loc) {
                return None;
            }
            self.report(
                Diagnostic::error(
                    Code::Undeclared,
                    loc,
                    format!("`{name}` is used before its declaration"),
                )
                .with_note(self.design().object(id).loc, "declared here"),
            );
        } else if self.is_module_scope(ctx, name) {
            self.error(
                Code::Undeclared,
                loc,
                format!("`{name}` names an instance and cannot be used as a value"),
            );
        } else {
            self.error(Code::Undeclared, loc, format!("nothing declares `{name}`"));
        }
        None
    }

    /// Whether a bare name denotes a module scope in the instance hierarchy.
    fn is_module_scope(&self, ctx: Ctx, name: &str) -> bool {
        let mut scope = Some(ctx.scope);
        while let Some(id) = scope {
            let found = self.design().scope(id);
            let instance = self.design().instance(found.instance);
            if instance.name == name
                || self.design().def(instance.def).name == name
                || matches!(
                    self.non_value_names
                        .get(&id)
                        .and_then(|names| names.get(identifier_key(name))),
                    Some(NonValueName::Instance(_))
                )
            {
                return true;
            }
            scope = found.parent.or(instance.parent_scope);
        }
        false
    }

    /// Resolves a name, or reports that nothing declares it.
    pub(crate) fn resolve(&mut self, ctx: Ctx, name: &str, loc: Loc) -> Option<ObjectId> {
        self.expression_object(ctx, name, loc, false)
    }

    fn check_reference_order(&mut self, id: ObjectId, loc: Loc) -> bool {
        let object = self.design().object(id);
        if let ObjKind::Specparam { ordered, .. } = object.kind {
            if let Some(message) =
                plan::specparam_order_error(&object.name, ordered.then_some(object.loc), loc)
            {
                self.error(Code::Parameter, loc, message);
                return false;
            }
        }
        true
    }

    /// Declares an object, or reports a name declared twice and keeps the
    /// first.
    pub(crate) fn declare(&mut self, object: Object) -> Option<ObjectId> {
        let (scope, loc, name) = (object.scope, object.loc, object.name.clone());
        if let Some(previous) = self.design().lookup(scope, &name) {
            let previous = self.design().object(previous);
            // Specparams are lowered early, and non-ANSI subroutine ports reserve
            // their names before the interleaved body declarations are read.
            let (loc, first) = if (matches!(previous.kind, ObjKind::Specparam { .. })
                || previous.port.is_some())
                && previous.loc.unit == loc.unit
                && previous.loc.start > loc.start
            {
                (previous.loc, loc)
            } else {
                (loc, previous.loc)
            };
            self.duplicate_object(&name, loc, first);
            return None;
        }
        // Typedefs are lowered before objects in either source order.
        if let Some(NonValueName::Typedef {
            read: Some((previous, _)),
        }) = self
            .non_value_names
            .get(&scope)
            .and_then(|names| names.get(identifier_key(&name)))
            .copied()
        {
            let (later, first) = subroutine::later_of(loc, previous);
            self.duplicate_object(&name, later, first);
            return None;
        }
        Some(self.builder.add_object(object))
    }

    fn duplicate_object(&mut self, name: &str, loc: Loc, first: Loc) {
        self.report(duplicate_declaration(name, loc, first));
    }

    /// The object an undeclared name stands for in a port connection or
    /// on the left of a continuous assignment: an implicit net (IEEE
    /// 1364-2005 §4.5; IEEE 1800 §6.10), of the default net type in force
    /// where the name is written.
    fn implicit_net(&mut self, ctx: Ctx, name: &str, loc: Loc) -> Option<ObjectId> {
        let Some(net) = self.default_nettype_at(loc.start) else {
            self.error(
                Code::Undeclared,
                loc,
                format!(
                    "`{name}` is not declared, and `default_nettype none` forbids an implicit net"
                ),
            );
            return None;
        };
        let ty = self.builder.add_type(Type::logic(Vec::new(), false));
        self.declare(Object {
            name: name.to_owned(),
            scope: ctx.scope,
            kind: ObjKind::Net(net),
            ty,
            port: None,
            implicit: true,
            automatic: false,
            net: None,
            loc,
        })
    }

    /// A scalar of an element.
    pub(crate) fn scalar(&mut self, element: Element) -> TypeId {
        self.builder.add_type(Type::of(element))
    }

    /// The left-hand side of an assignment as an expression of the design.
    pub(crate) fn lower_destination(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprId {
        let ctx = Ctx {
            destination: true,
            ..ctx
        };
        self.lower_expr(ctx, node)
    }

    pub(crate) fn assignment_target(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprId {
        let loc = self.loc(node);
        if ctx.implicit_nets == ImplicitNets::Target
            && self.hierarchy.files[self.unit as usize].rejects_assignment_target(node)
        {
            return self.unread_expr(loc);
        }
        let expr = self.lower_destination(ctx, node);
        self.check_writable_target(expr);
        self.check_select_dimensions(expr);
        self.check_concatenation_target(ctx, expr);
        // The parser also reads value expressions such as a replication
        // here. Check the whole target even when every operand resolved.
        if ctx.implicit_nets == ImplicitNets::Target
            && !self.is_lvalue(expr)
            && !self.reported_in_apart_from_selects(loc)
        {
            self.error(
                Code::Assignment,
                loc,
                "a continuous assignment requires an lvalue".to_owned(),
            );
        }
        expr
    }

    fn is_scalar_object(&self, object: ObjectId) -> bool {
        let ty = self.design().r#type(self.design().object(object).ty);
        ty.unpacked.is_empty() && ty.is_vector() && ty.select_range().is_none()
    }

    /// Refuses an expression that applies more selects than its object has
    /// dimensions for (IEEE 1800-2017 §11.5.1): each index consumes one, an
    /// unpacked one first and a packed one next, then the bits of an integer
    /// atom (§7.4.1), or the byte of a `string` (§6.16) and then the bits of
    /// that byte. A hierarchical name is checked where
    /// it resolves, and unread types already have a diagnostic.
    fn check_select_dimensions(&mut self, expr: ExprId) {
        match &self.design().expr(expr).kind {
            ExprKind::Concat(parts) => {
                let parts = parts.to_vec();
                for part in parts {
                    self.check_select_dimensions(part);
                }
            }
            ExprKind::Select { base, .. } => {
                let mut object = *base;
                let mut indices = 1;
                while let ExprKind::Select { base, .. } = self.design().expr(object).kind {
                    indices += 1;
                    object = base;
                }
                let ExprKind::Ref(id) = self.design().expr(object).kind else {
                    return;
                };
                let ty = self.design().r#type(self.design().object(id).ty);
                let Some(selectable) = Self::value_select_dimensions(ty) else {
                    return;
                };
                if indices <= selectable {
                    return;
                }
                let loc = self.design().expr(expr).loc;
                // An invalid index, such as a system task used as a value,
                // has already been diagnosed while lowering the select.
                if self.reported_in_apart_from_selects(loc) {
                    return;
                }
                // Quoted from the source, as written. A target written
                // over several lines is joined into one.
                let object = self.design().object(id);
                let target = self.design().sources().text(loc).unwrap_or(&object.name);
                let message = format!(
                    "`{}` selects {indices} dimension{} of `{}`, which allows {selectable}",
                    target.replace(['\r', '\n'], " "),
                    if indices == 1 { "" } else { "s" },
                    object.name,
                );
                self.error(Code::Assignment, loc, message);
            }
            _ => {}
        }
    }

    /// Checks the written objects of a target. Select operands may still read constants.
    fn check_writable_target(&mut self, expr: ExprId) -> bool {
        let mut pending = vec![expr];
        let mut writable = true;
        while let Some(id) = pending.pop() {
            let expr = self.design().expr(id);
            match &expr.kind {
                ExprKind::Ref(id) => {
                    let object = self.design().object(*id);
                    let kind = match object.kind {
                        ObjKind::Param { local: true, .. } => "localparam",
                        ObjKind::Param { .. } => "parameter",
                        ObjKind::Specparam { .. } => "specparam",
                        _ if self.loop_variables.contains(id) => "loop variable of a `foreach`",
                        _ if self.const_ref_formals.contains(id) => "`const ref` argument",
                        _ => continue,
                    };
                    let message = format!("`{}` is a {kind} and cannot be written", object.name);
                    self.error(Code::Assignment, expr.loc, message);
                    writable = false;
                }
                ExprKind::Select { base, .. } => pending.push(*base),
                ExprKind::Concat(parts) => pending.extend(parts.iter().rev().copied()),
                // A parameter of a package is read as its value. A name can
                // be nothing else here.
                ExprKind::Const(_) => {
                    let (loc, name) = (expr.loc, self.design().sources().text(expr.loc));
                    let name = name.unwrap_or_default();
                    if name
                        .starts_with(|first: char| first.is_alphabetic() || "_\\".contains(first))
                    {
                        let message =
                            format!("`{name}` is a parameter of a package and cannot be written");
                        self.error(Code::Assignment, loc, message);
                        writable = false;
                    }
                }
                // Checked when its object is known.
                _ => self.write_reference(id),
            }
        }
        writable
    }

    /// Follow the bases of nested selects, leaving their index expressions alone.
    fn select_base(&self, mut expr: ExprId) -> ExprId {
        while let ExprKind::Select { base, .. } = self.design().expr(expr).kind {
            expr = base;
        }
        expr
    }

    /// The trailing bit selects of an expression, `a[i][j]`: the expression
    /// the first of them is written after, and how many there are, none for
    /// an expression that is no bit select. A part select ends the walk as
    /// any other expression does, where `select_base` goes through it. A
    /// chain is followed without a frame or an allocation per index.
    fn trailing_indices(&self, mut expr: ExprId) -> (ExprId, usize) {
        let mut indices = 0;
        while let ExprKind::Select {
            base,
            select: Select::Bit(_),
        } = &self.design().expr(expr).kind
        {
            indices += 1;
            expr = *base;
        }
        (expr, indices)
    }

    /// Whether an expression can take a value: a name, a select of one,
    /// or a concatenation of those.
    pub(crate) fn is_lvalue(&self, expr: ExprId) -> bool {
        match &self.design().expr(expr).kind {
            ExprKind::Concat(parts) => parts.iter().all(|part| self.is_lvalue(*part)),
            ExprKind::Select { base, select } => {
                // Each preceding index must leave a dimension for this
                // select. Only the outermost select may be a part-select.
                let (object, indices) = self.trailing_indices(*base);
                match self.design().expr(object).kind {
                    ExprKind::Select { .. } => false,
                    ExprKind::Ref(id) => self
                        .destination_select_error(id, indices, matches!(select, Select::Bit(_)))
                        .is_none(),
                    _ => self.is_name_reference(object),
                }
            }
            _ => self.names_object(expr),
        }
    }

    fn destination_select_error(
        &self,
        object: ObjectId,
        indices: usize,
        single: bool,
    ) -> Option<&'static str> {
        let ty = self.design().r#type(self.design().object(object).ty);
        // A range can select bits of one byte, but cannot span bytes of
        // the string itself (IEEE 1800 §6.16).
        if ty.element == Element::String && indices == ty.unpacked.len() && !single {
            return Some("a string requires a single byte index");
        }
        (indices >= Self::value_select_dimensions(ty)?)
            .then_some("no dimension left to select in the destination")
    }

    /// Each bit or element index consumes a dimension. An integer atom
    /// has one implicit packed dimension after any declared ranges (§7.4.1).
    /// A string allows a byte index and a select of its bits (§6.16).
    fn value_select_dimensions(ty: &Type) -> Option<usize> {
        if ty.is_error() {
            return None;
        }
        let implicit = match ty.element {
            Element::String => 2,
            element => usize::from(element.bits().is_some_and(|bits| bits > 1)),
        };
        Some(ty.unpacked.len() + ty.packed.len() + implicit)
    }

    /// Whether an expression is the name of an object, a hierarchical one
    /// included.
    pub(crate) fn names_object(&self, expr: ExprId) -> bool {
        matches!(self.design().expr(expr).kind, ExprKind::Ref(_)) || self.is_name_reference(expr)
    }

    // ---- items ----------------------------------------------------------

    /// The first pass over an instance's body: what it declares.
    fn declare_item(&mut self, ctx: Ctx, def: Option<DefId>, item: Item) {
        match item {
            Item::Net(node) => self.declare_net(ctx, def, node.syntax()),
            Item::Var(node) => self.declare_var(ctx, def, node.syntax(), false),
            Item::Event(node) => self.declare_event(ctx, def, &node, false),
            Item::Port(node) => {
                if let Some(def) = def {
                    self.record_port(ctx, def, node.syntax());
                }
            }
            Item::Clocking(decl) => self.declare_clocking_name(ctx, &decl),
            Item::Typedef(decl) if !plan::param::reads_typedef(&decl) => {
                self.declare_typedef_name(ctx, &decl, None);
            }
            _ => {}
        }
    }

    /// The second pass over an instance's body: its processes and its
    /// child instances.
    fn elaborate_item(&mut self, ctx: Ctx, item: Item, paths: &mut specify::PathDeclarations) {
        let loc = self.loc(item.syntax());
        match item {
            Item::Assign(node) => self.continuous_assign(ctx, node.syntax()),
            Item::Process(node) => self.process(ctx, node),
            Item::Net(node) => self.declaration_assignments(ctx, node.syntax(), false),
            Item::Var(node) => self.declaration_assignments(ctx, node.syntax(), true),
            Item::Port(node) => self.port_initializers(ctx, node.syntax()),
            Item::Param(_)
            | Item::Defparam(_)
            | Item::Instantiation(_)
            | Item::Function(_)
            | Item::Task(_)
            | Item::Event(_)
            | Item::Timeunit(_)
            | Item::Import(_)
            | Item::Generate(_)
            | Item::GenerateConstruct(_)
            | Item::Genvar(_) => {}
            Item::Specify(block) => self.specify_block(ctx, &block, paths),
            Item::Specparam(decl) => self.specparam_declaration(ctx, &decl, paths),
            Item::Clocking(decl) => self.clocking_declaration(ctx, &decl),
            Item::Macro(_) => {
                self.unsupported(Section::Macros, loc, "a text macro left unexpanded")
            }
            Item::ExternHeader(_) | Item::Error(_) => {}
            // Their instance sites are among the children of the plan.
            Item::Module(_) | Item::Interface(_) | Item::Program(_) => {}
            // The plan read the type a typedef names, in each instance.
            Item::Typedef(decl) if plan::param::reads_typedef(&decl) => {}
            _ => self.unread_item(item, loc),
        }
    }

    /// The initializers of a port declaration in the body of a module whose
    /// header lists names (IEEE 1364-2005 §12.3.3). The declaration lists
    /// names alone, except that an output variable takes an initializer, the
    /// declaration assignment of a variable, which runs as one in a header
    /// (IEEE 1364-2005 A.2.1.2). An initializer of an input, of an inout or
    /// of an output net is an error at the initializer, in a port an instance
    /// leaves unconnected as in one it connects; the non-ANSI
    /// `input_declaration` has none in IEEE 1800 either (A.2.1.2). Verilator
    /// 5.054 reads each as a default port value and drives it, which
    /// `elaboration-coverage.md` records.
    fn port_initializers(&mut self, ctx: Ctx, node: &SyntaxNode) {
        let decl = ast::PortDecl::from_syntax(node.clone());
        let mut initializers = decl
            .names()
            .into_iter()
            .filter_map(|item| Some((item.value()?, item)))
            .peekable();
        if initializers.peek().is_none() {
            return;
        }
        let written = decl.direction();
        let direction = written.and_then(direction_of);
        let variable = direction == Some(Direction::Output)
            && self.port_view(ctx, node, direction).net.is_none();
        for (value, item) in initializers {
            if variable {
                // Verilog-2005 requires a constant expression for an output
                // variable's initializer (A.2.1.2, list_of_variable_port_identifiers).
                if !node.language().is_systemverilog()
                    && matches!(
                        self.declaration_constant(
                            ctx,
                            &value,
                            decl::ConstantSite::OutputInitializer
                        ),
                        Value::Error
                    )
                {
                    continue;
                }
                self.declaration_assignment(ctx, item.syntax(), &value, true);
            } else if let Some(name) = item.name() {
                self.error(
                    Code::Port,
                    self.initializer_loc(item.syntax(), &value),
                    port_initializer_message(direction, written, name),
                );
            }
        }
    }

    /// Keeps the value of a specparam under each of the `min`, `typ` and
    /// `max` selections, where it has one: each in the type of the
    /// declaration, as an expression that names the specparam reads it.
    fn record_specparam_values(
        &mut self,
        ctx: Ctx,
        object: ObjectId,
        index: usize,
        declaration: &SyntaxNode,
    ) {
        let ObjKind::Specparam {
            value: Some(typical),
            ..
        } = &self.design().object(object).kind
        else {
            return;
        };
        let typical = typical.clone();
        let [min, max] = [DelayCorner::Min, DelayCorner::Max]
            .map(|corner| constant(&self.specparam_constant(ctx, declaration, index, corner)));
        let facts = self.builder.specify_facts();
        facts
            .specparam_values
            .insert(object, [min, Some(typical), max]);
    }

    /// Records which specparams of the scope the value of each one names,
    /// for an annotator that changes one (IEEE 1364-2001 §16.2.3).
    fn record_specparam_reads(&mut self, ctx: Ctx, specparams: &[(usize, &Declared)]) {
        for (index, declared) in specparams {
            let declaration = &declared.decl;
            let Some(reader) = self.design().lookup(ctx.scope, &declared.name) else {
                continue;
            };
            self.record_specparam_values(ctx, reader, *index, declaration);
            let read: Vec<ObjectId> = declaration
                .descendant_tokens()
                .filter(|token| !token.is_trivia())
                .filter_map(|token| self.design().lookup(ctx.scope, token.text()))
                .filter(|object| {
                    *object != reader
                        && matches!(
                            self.design().object(*object).kind,
                            ObjKind::Specparam { .. }
                        )
                })
                .collect();
            if !read.is_empty() {
                let facts = self.builder.specify_facts();
                facts.specparam_reads.insert(reader, read);
            }
        }
    }

    /// Where an initializer was written: from its `=` to the end of its value.
    fn initializer_loc(&self, item: &SyntaxNode, value: &SyntaxNode) -> Loc {
        let start = item
            .children_with_tokens()
            .find(|part| part.kind() == EQ)
            .map_or(value.text_range().start, |equals| equals.text_range().start);
        self.range(TextRange::new(start, value.text_range().end))
    }

    /// A specparam declaration. An assignment the hierarchy pass read is
    /// declared with its value before the body is lowered. One it did not
    /// read is reported where it stands. A specparam is declared in the
    /// body of a module or in a specify block (IEEE 1364-2005 §3.12; IEEE
    /// 1800 §6.20.5); one inside a generate block, in an interface or in a
    /// program was reported with its definition and is skipped. Icarus
    /// also accepts one in a program, where we follow Verilator. A
    /// `PATHPULSE$` specparam is one the hierarchy pass leaves out: it gives
    /// pulse limits to module paths ([`Self::pulse_specparam`]).
    fn specparam_declaration(
        &mut self,
        ctx: Ctx,
        decl: &ast::SpecparamDecl,
        paths: &mut specify::PathDeclarations,
    ) {
        if self.no_place_for_specparams(ctx) {
            return;
        }
        let hierarchy = self.hierarchy;
        let scope = &hierarchy.scopes[ctx.plan_scope];
        for assign in decl.assignments() {
            let read = scope
                .specparams
                .iter()
                .any(|specparam| specparam.declared.decl == *assign.syntax());
            if read || !assign.is_pulse_limit() {
                continue;
            }
            self.pulse_specparam(ctx, decl, &assign, paths);
        }
    }

    /// A specify block (IEEE 1364-2005 clause 14; IEEE 1800 clause 30 and
    /// clause 31). A specparam it declares is one of the instance, as a
    /// specparam of the body is (IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5),
    /// and a path it declares is a module path of the instance
    /// ([`Self::path_declaration`]). A system timing check it holds is one of
    /// the instance ([`Self::timing_check`]), and so is a pulse style or a
    /// showcancelled declaration ([`Self::pulse_style_declaration`]).
    /// Inside a generate block, in an interface and in a program the block
    /// is an error of the design, which the definition reported at its
    /// keyword; nothing it holds is lowered or reported again.
    fn specify_block(
        &mut self,
        ctx: Ctx,
        block: &ast::SpecifyBlock,
        paths: &mut specify::PathDeclarations,
    ) {
        if self.no_place_for_specparams(ctx) {
            return;
        }
        for item in block.items() {
            match item.kind() {
                ast::SpecifyKind::Specparam(decl) => self.specparam_declaration(ctx, &decl, paths),
                ast::SpecifyKind::Path(decl) => self.path_declaration(ctx, &item, &decl, paths),
                ast::SpecifyKind::Pulse(decl) => self.pulse_style_declaration(ctx, &decl, paths),
                ast::SpecifyKind::Check(check) => self.timing_check(ctx, &check),
                ast::SpecifyKind::Error(_) => {}
            }
        }
    }

    /// An item elaboration does not read, under its section.
    fn unread_item(&mut self, item: Item, loc: Loc) {
        let (section, what) = match item {
            // The forms the plan does not read of a typedef of a body, and
            // every typedef of the compilation unit.
            Item::Typedef(decl) if decl.is_forward() => {
                (Section::AggregateTypes, "a forward typedef")
            }
            Item::Typedef(_) => (Section::AggregateTypes, "a typedef"),
            Item::Export(_) => (Section::Packages, "an export declaration"),
            Item::Nettype(_) => (Section::Nets, "a nettype declaration"),
            Item::Let(_) => (Section::SvExpressions, "a let declaration"),
            Item::Bind(_) => (Section::Bind, "a bind directive"),
            Item::Class(_) => (Section::Classes, "a class declaration"),
            Item::DefaultDisable(_) => (Section::Assertions, "a default disable iff declaration"),
            Item::Property(_) => (Section::Assertions, "a property declaration"),
            Item::Sequence(_) => (Section::Assertions, "a sequence declaration"),
            Item::Constraint(_) => (Section::Constraints, "a constraint declaration"),
            Item::Covergroup(_) => (Section::Coverage, "a covergroup declaration"),
            Item::Checker(_) => (Section::Checkers, "a checker declaration"),
            // An immediate assertion is a statement alone (A.6.5), and no
            // item of a module is one (A.1.4): both references refuse it
            // with a syntax error.
            Item::Assertion(node) if node.kind() == IMMEDIATE_ASSERTION => {
                self.error(
                    Code::Assertion,
                    loc,
                    "an immediate assertion is a statement of a process, of a task or of a \
                     function, and no item of a module (IEEE 1800 A.1.4, A.6.5)"
                        .to_owned(),
                );
                return;
            }
            Item::Assertion(_) => (Section::Assertions, "a concurrent assertion"),
            Item::Dpi(_) => (Section::Dpi, "a direct programming interface declaration"),
            Item::Modport(_) => (Section::Interfaces, "a modport declaration"),
            _ => (Section::SvExpressions, "an item of IEEE 1800"),
        };
        self.unsupported(section, loc, what);
    }
}

/// A parameter's value as the design holds it; `None` for one elaboration
/// could not evaluate.
fn constant(value: &plan::Value) -> Option<Const> {
    match value {
        plan::Value::Int(bits, sign) => Some(Const::Int {
            value: bits.clone(),
            signed: *sign == iapyx_value::Sign::Signed,
        }),
        plan::Value::Real(real) => Some(Const::Real(*real)),
        plan::Value::Str(bytes) => Some(Const::Str(bytes.clone())),
        plan::Value::Array { elements, .. } => Some(Const::Array(
            elements.iter().map(constant).collect::<Option<_>>()?,
        )),
        plan::Value::Type(_) | plan::Value::Error => None,
    }
}

const SPECPARAM_IN_GENERATE_BLOCK: &str =
    "a specparam may not be declared inside a generate block: \
                                           a specparam is declared in the body of a module or in a \
                                           specify block (IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5)";

const SPECIFY_IN_GENERATE_BLOCK: &str =
    "a specify block may not be declared inside a generate block: a specify block is an item \
     of a module (IEEE 1364-2005 A.1.4, A.4.2; IEEE 1800 A.1.4, A.4.2)";

/// The rule a specify block declared in an interface or in a program breaks:
/// a specify block is an item of a module (IEEE 1364-2005 A.1.4; IEEE 1800
/// A.1.4), and Annex A.1.6 and A.1.7 give no item of an interface or of a
/// program one.
fn specify_block_outside_a_module_message(outside: &str) -> String {
    format!(
        "a specify block may not be declared in {outside}: a specify block is an item of a \
         module (IEEE 1800 A.1.4, A.1.6, A.1.7)"
    )
}

/// The rule a specparam declared in an interface or in a program breaks:
/// IEEE 1800 §6.20.5 and its Table 6-11 declare a specparam in the body of
/// a module or in a specify block, and Annex A.1.6 and A.1.7 give no item of
/// an interface or of a program a specparam declaration.
fn specparam_outside_a_module_message(outside: &str) -> String {
    format!(
        "a specparam may not be declared in {outside}: a specparam is declared in the body of \
         a module or in a specify block (IEEE 1800 §6.20.5)"
    )
}

/// A place a specparam and a specify block may not be declared in. A
/// specparam is declared in the body of a module or in a specify block
/// (IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5), and a specify block is an item
/// of a module (IEEE 1364-2005 A.1.4; IEEE 1800 A.1.4).
#[derive(Clone, Copy)]
enum Place {
    /// Inside a generate construct or a generate block, in any branch or
    /// item of it: no item of a generate block is one (IEEE 1364-2005 A.1.4,
    /// A.4.2; IEEE 1800 A.1.4, A.4.2).
    GenerateBlock,
    /// The body of an interface or of a program: no item of either is a
    /// specparam or a specify block (IEEE 1800 A.1.6, A.1.7). The text names
    /// the definition, `an interface` or `a program`.
    OutsideModule(&'static str),
}

impl Place {
    /// The rule a specparam declared here breaks.
    fn specparam_message(self) -> String {
        match self {
            Place::GenerateBlock => SPECPARAM_IN_GENERATE_BLOCK.to_owned(),
            Place::OutsideModule(outside) => specparam_outside_a_module_message(outside),
        }
    }

    /// The rule a specify block declared here breaks.
    fn specify_message(self) -> String {
        match self {
            Place::GenerateBlock => SPECIFY_IN_GENERATE_BLOCK.to_owned(),
            Place::OutsideModule(outside) => specify_block_outside_a_module_message(outside),
        }
    }
}

/// The rule an initializer of a port declared in the body of a module breaks.
/// IEEE 1364-2005 A.2.1.2 lists names alone for an `input`, an `inout` and an
/// `output` net, and gives an initializer to an output variable alone; IEEE
/// 1800-2017 A.2.1.2 lists names alone for the non-ANSI `input_declaration`
/// and for an interface port, and gives a `ref` port no declaration there.
fn port_initializer_message(
    direction: Option<Direction>,
    written: Option<&str>,
    name: &str,
) -> String {
    match direction {
        Some(Direction::Input) => format!(
            "the non-ANSI `input` port `{name}` takes no initializer \
             (IEEE 1364-2005 A.2.1.2; IEEE 1800 A.2.1.2)"
        ),
        Some(Direction::Output) => format!(
            "the non-ANSI `output` port `{name}` is a net and takes no initializer: \
             only an output variable takes one (IEEE 1364-2005 A.2.1.2)"
        ),
        Some(Direction::Inout) => format!(
            "the non-ANSI `inout` port `{name}` takes no initializer (IEEE 1364-2005 A.2.1.2)"
        ),
        _ => match written {
            Some(keyword) => format!(
                "the non-ANSI `{keyword}` port `{name}` takes no initializer (IEEE 1800 A.2.1.2)"
            ),
            None => format!("the non-ANSI port `{name}` takes no initializer (IEEE 1800 A.2.1.2)"),
        },
    }
}

/// What a port of a module header writes where it is not a declaration
/// (IEEE 1800-2017 §23.2.2, A.2.1.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeaderPort {
    /// A plain name, the `b` of `input a, b`.
    Name,
    /// An empty slot, which the parser reports in a header of declarations.
    Empty,
    /// A name with a bit or a part select, `bus[1]`.
    Select,
    /// A concatenation, `{b, c}`.
    Concatenation,
    /// `.EXT(sig)`, which names the port apart from its object.
    Explicit,
    /// Another expression, a hierarchical name or a call.
    Other,
}

/// What the port node of a header writes.
fn header_port(port: &SyntaxNode) -> HeaderPort {
    if port.first_token().is_none() {
        HeaderPort::Empty
    } else if port.children_with_tokens().any(|part| part.kind() == DOT) {
        HeaderPort::Explicit
    } else if port.child_node(CONCAT).is_some() {
        HeaderPort::Concatenation
    } else {
        let mut parts = port
            .child_node(PATH_EXPR)
            .into_iter()
            .flat_map(|path| path.children());
        match parts.next().as_ref().map(SyntaxNode::kind) {
            Some(PATH_NAME) => match parts.next().as_ref().map(SyntaxNode::kind) {
                None => HeaderPort::Name,
                Some(SELECT) if parts.all(|part| part.kind() == SELECT) => HeaderPort::Select,
                _ => HeaderPort::Other,
            },
            _ => HeaderPort::Other,
        }
    }
}

/// Interface ports name an interface or modport before the declaration item.
fn interface_port(decl: &ast::PortDecl) -> bool {
    let node = decl.syntax();
    decl.direction().is_none()
        && (node.first_token_text() == Some("interface")
            || node.child_node(NAME).is_some()
            || node
                .child_node(DATA_TYPE)
                .is_some_and(|ty| ty.child_node(PATH_EXPR).is_some()))
}

fn duplicate_declaration(name: &str, loc: Loc, first: Loc) -> Diagnostic {
    Diagnostic::error(
        Code::Duplicate,
        loc,
        format!("`{name}` is declared twice in one scope"),
    )
    .with_note(first, "it was declared here")
}

/// How a diagnostic names a port bound to a concatenation: its name,
/// `CX` of `.CX({b, c})`, or, for a port of the list, the references it
/// joins, `{b, c}`.
fn concatenation_called(port: &Port) -> String {
    if port.name.is_empty() {
        format!("{{{}}}", port.members.join(", "))
    } else {
        port.name.clone()
    }
}

/// What a port expression writes beside a plain name (IEEE 1364-2005
/// §12.3.2; IEEE 1800 §23.2.2.1, §23.2.2.2).
#[derive(Clone, Debug)]
enum PortExpression {
    /// A bit or part select of the object, `bus[1]` or `bus[3:0]`.
    Select(Vec<SyntaxNode>),
    /// The source references survive a rejected binding.
    Concatenation {
        references: Vec<PortReference>,
        bindable: bool,
    },
    /// Nothing, `.E()`: the port connects to nothing inside the module.
    Empty,
}

#[derive(Clone, Debug)]
struct PortReference {
    path: SyntaxNode,
    direction: Option<Direction>,
}

/// What the parentheses of a port hold, `.EXT(sig)` of a non-ANSI header
/// (IEEE 1364-2005 §12.3.2) or `input .EXT(sig)` (IEEE 1800 §23.2.2.2).
enum PortObject {
    /// A plain identifier, which names the object the port binds.
    Name(String),
    /// A bit or part select of a plain identifier: the identifier, and the
    /// path the select follows.
    Select { name: String, path: SyntaxNode },
    /// The complete concatenation, including any trailing select.
    Concatenation(SyntaxNode),
    /// Nothing, `.EXT()`.
    Empty,
    /// Any other expression.
    Other,
}

/// The object a port written `.external(expression)` names, by the form of its expression.
fn port_object(port: &SyntaxNode) -> PortObject {
    let Some(list) = port.child_node(ARG_LIST) else {
        return PortObject::Empty;
    };
    let mut arguments = list.child_nodes(ARG);
    let argument = match (arguments.next(), arguments.next()) {
        (Some(argument), None) => argument,
        (None, _) => return PortObject::Empty,
        (Some(_), Some(_)) => return PortObject::Other,
    };
    let mut expressions = ast::exprs(&argument);
    let (Some(written), None) = (expressions.next(), expressions.next()) else {
        return PortObject::Other;
    };
    if let Some(ast::ExprKind::Concat(concat)) = ast::expr_kind(written.clone()) {
        return PortObject::Concatenation(concat.syntax().clone());
    }
    match selected_path(&written) {
        Some((name, path)) if path.child_nodes(SELECT).next().is_some() => {
            PortObject::Select { name, path }
        }
        Some((name, _)) => PortObject::Name(name),
        None => PortObject::Other,
    }
}

/// The identifier a port expression names and the path it begins, `sig`
/// or `bus[3:0]`: one identifier that selects alone may follow. `None` for
/// any other expression.
fn selected_path(written: &SyntaxNode) -> Option<(String, SyntaxNode)> {
    let mut children = written.children();
    let (Some(path), None) = (children.next(), children.next()) else {
        return None;
    };
    if path.kind() != PATH_EXPR {
        return None;
    }
    let mut parts = path.children();
    if parts.next()?.kind() != PATH_NAME {
        return None;
    }
    let name = path.child_text(PATH_NAME)?.to_owned();
    if parts.any(|part| part.kind() != SELECT) {
        return None;
    }
    Some((name, path))
}

/// A direction keyword.
pub(crate) fn direction_of(word: &str) -> Option<Direction> {
    match word {
        "input" => Some(Direction::Input),
        "output" => Some(Direction::Output),
        "inout" => Some(Direction::Inout),
        "ref" => Some(Direction::Ref),
        _ => None,
    }
}

/// An element its keyword names.
pub(crate) fn element_of(kind: SyntaxKind) -> Option<Element> {
    Some(match kind {
        KW_reg | KW_logic => Element::Logic,
        KW_bit => Element::Bit,
        KW_integer => Element::Integer,
        KW_time => Element::Time,
        KW_byte => Element::Byte,
        KW_shortint => Element::ShortInt,
        KW_int => Element::Int,
        KW_longint => Element::LongInt,
        KW_real => Element::Real,
        KW_shortreal => Element::ShortReal,
        KW_realtime => Element::RealTime,
        KW_string => Element::String,
        _ => return None,
    })
}
