//! What elaboration reports: a message at a location, with the section of
//! the language it is about.

use std::fmt;

use super::source::{Loc, Sources};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Why a diagnostic was reported, as a token a tool can match on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Code {
    /// A parser diagnostic, or a compiler directive that is malformed or
    /// written where it cannot be used.
    Syntax,
    /// A construct elaboration does not read yet.
    Unsupported,
    /// A name that nothing declares.
    Undeclared,
    /// A name declared twice in one scope.
    Duplicate,
    /// A port without a direction, or declared outside the port list.
    Port,
    /// An instance connected to the wrong number of ports, to a port it
    /// does not have, or to something that cannot take a value.
    Connection,
    /// An assignment or driver targets a read-only object.
    Assignment,
    /// An edge in an event control has a non-integral operand, an event
    /// trigger names what is no single named event, or an event of a
    /// `wait_order` is none.
    EventControl,
    /// A `break` or a `continue` outside a loop, or inside a fork-join
    /// block to control a loop outside the block.
    Jump,
    /// A `foreach` header that names more loop variables than its array
    /// has dimensions, or a loop variable with the name of its array.
    Loop,
    /// A delay control, an event control, a cycle delay, a `wait` or a
    /// `wait_order` that is a statement of the body of a function, or a
    /// `fork ... join` or a `fork ... join_any` block of one.
    Timing,
    /// A call that does not match the task or the function it names: a
    /// wrong number of arguments, an argument it does not have, an actual
    /// of an argument that shall be an lvalue or a variable, a task, a
    /// system task or a `void` function called in an expression, or a task
    /// called in a function.
    Call,
    /// A module missing, defined twice, or no top-level module.
    Definition,
    /// An instance tree that loops back on itself.
    Recursion,
    /// A literal that cannot be read as written.
    Literal,
    /// A range whose bounds could not be evaluated or represented.
    Range,
    /// A parameter declaration or constant evaluation that failed.
    Parameter,
    /// A gate or switch with invalid terminals or the wrong number of terminals.
    Gate,
    /// A time scale that cannot be read.
    TimeScale,
    /// A module path of a specify block that breaks a rule of the
    /// language: an end that is not a port of the right direction, a
    /// parallel connection of ends of different sizes, a delay that is no
    /// constant, or a number of delays the language gives no meaning. The
    /// pulse limits and the pulse styles of the paths too: a `PATHPULSE$`
    /// specparam that names no path, an error limit below the reject limit,
    /// or a pulse style declared after a path to its output.
    Path,
    /// A system timing check of a specify block that breaks a rule of the
    /// language: a name that is no timing check, an argument that is
    /// missing or one too many, an event that is not on a port or lacks the
    /// edge its check needs, a limit that is no constant or is negative
    /// where the check takes none, a notifier that is no variable, or a
    /// check called as a statement outside a specify block.
    TimingCheck,
    /// An immediate assertion that breaks a rule of the language: a
    /// `cover` deferred by `#0` or by `final`.
    Assertion,
    /// A `randcase` that breaks a rule of the language: a statement with
    /// no item, an item written with `default` where the grammar gives
    /// `weight : statement` alone, or a weight that is no integral value.
    Randomize,
    /// A clocking block that breaks a rule of the language: a signal
    /// declared twice in one block, a second default clocking block, a
    /// `default clocking` that names no block, a skew written with another
    /// unit than `1step`, or a cycle delay in a module with no default
    /// clocking block.
    Clocking,
    /// A user-defined primitive that breaks a rule of the language: an
    /// output that is not the first port or a second one, a port declared
    /// twice or not at all, a row with another number of symbols than the
    /// primitive has inputs or of the other kind than its output declares,
    /// an edge in the row of a combinational primitive or two in one row,
    /// a symbol a table does not have, an initial value that is not a bit,
    /// or an instance with another number of terminals than the primitive
    /// has ports.
    Udp,
}

impl Code {
    pub fn token(self) -> &'static str {
        match self {
            Code::Syntax => "syntax",
            Code::Unsupported => "unsupported",
            Code::Undeclared => "undeclared",
            Code::Duplicate => "duplicate",
            Code::Port => "port",
            Code::Connection => "connection",
            Code::Assignment => "assignment",
            Code::EventControl => "event_control",
            Code::Jump => "jump",
            Code::Loop => "loop",
            Code::Timing => "timing",
            Code::Call => "call",
            Code::Definition => "definition",
            Code::Recursion => "recursion",
            Code::Literal => "literal",
            Code::Range => "range",
            Code::Parameter => "parameter",
            Code::Gate => "gate",
            Code::TimeScale => "time_scale",
            Code::Path => "path",
            Code::TimingCheck => "timing_check",
            Code::Clocking => "clocking",
            Code::Udp => "udp",
            Code::Assertion => "assertion",
            Code::Randomize => "randomize",
        }
    }
}

/// A section of the language, by the clauses of the standards that
/// define it. Every unsupported construct is reported under its section,
/// so the gaps of elaboration can be counted by section.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Section {
    Literals,
    Expressions,
    Typing,
    SystemCalls,
    Nets,
    Variables,
    Arrays,
    DynamicArrays,
    AggregateTypes,
    ImplicitNets,
    Hierarchy,
    InstanceArrays,
    Ports,
    Parameters,
    Generate,
    Names,
    ContinuousAssign,
    ProceduralAssign,
    SvAssignments,
    Processes,
    Statements,
    LocalDeclarations,
    SvStatements,
    TasksFunctions,
    Gates,
    Udps,
    Specify,
    TimeScales,
    Packages,
    Interfaces,
    Programs,
    Classes,
    Checkers,
    Assertions,
    Clocking,
    Coverage,
    Constraints,
    Config,
    Bind,
    Dpi,
    SvExpressions,
    Macros,
    Attributes,
}

impl Section {
    /// Every section, in the order of the coverage table.
    pub const ALL: &[Section] = &[
        Section::Literals,
        Section::Expressions,
        Section::Typing,
        Section::SystemCalls,
        Section::Nets,
        Section::Variables,
        Section::Arrays,
        Section::DynamicArrays,
        Section::AggregateTypes,
        Section::ImplicitNets,
        Section::Hierarchy,
        Section::InstanceArrays,
        Section::Ports,
        Section::Parameters,
        Section::Generate,
        Section::Names,
        Section::ContinuousAssign,
        Section::ProceduralAssign,
        Section::SvAssignments,
        Section::Processes,
        Section::Statements,
        Section::LocalDeclarations,
        Section::SvStatements,
        Section::TasksFunctions,
        Section::Gates,
        Section::Udps,
        Section::Specify,
        Section::TimeScales,
        Section::Packages,
        Section::Interfaces,
        Section::Programs,
        Section::Classes,
        Section::Checkers,
        Section::Assertions,
        Section::Clocking,
        Section::Coverage,
        Section::Constraints,
        Section::Config,
        Section::Bind,
        Section::Dpi,
        Section::SvExpressions,
        Section::Macros,
        Section::Attributes,
    ];

    /// The key the coverage table names the section by.
    pub fn id(self) -> &'static str {
        match self {
            Section::Literals => "literals",
            Section::Expressions => "expressions",
            Section::Typing => "typing",
            Section::SystemCalls => "system_calls",
            Section::Nets => "nets",
            Section::Variables => "variables",
            Section::Arrays => "arrays",
            Section::DynamicArrays => "dynamic_arrays",
            Section::AggregateTypes => "aggregate_types",
            Section::ImplicitNets => "implicit_nets",
            Section::Hierarchy => "hierarchy",
            Section::InstanceArrays => "instance_arrays",
            Section::Ports => "ports",
            Section::Parameters => "parameters",
            Section::Generate => "generate",
            Section::Names => "names",
            Section::ContinuousAssign => "continuous_assign",
            Section::ProceduralAssign => "procedural_assign",
            Section::SvAssignments => "sv_assignments",
            Section::Processes => "processes",
            Section::Statements => "statements",
            Section::LocalDeclarations => "local_declarations",
            Section::SvStatements => "sv_statements",
            Section::TasksFunctions => "tasks_functions",
            Section::Gates => "gates",
            Section::Udps => "udps",
            Section::Specify => "specify",
            Section::TimeScales => "time_scales",
            Section::Packages => "packages",
            Section::Interfaces => "interfaces",
            Section::Programs => "programs",
            Section::Classes => "classes",
            Section::Checkers => "checkers",
            Section::Assertions => "assertions",
            Section::Clocking => "clocking",
            Section::Coverage => "coverage",
            Section::Constraints => "constraints",
            Section::Config => "config",
            Section::Bind => "bind",
            Section::Dpi => "dpi",
            Section::SvExpressions => "sv_expressions",
            Section::Macros => "macros",
            Section::Attributes => "attributes",
        }
    }

    /// What the section holds.
    pub fn label(self) -> &'static str {
        match self {
            Section::Literals => "Integer, real, string and time literals",
            Section::Expressions => {
                "Operators, concatenation, replication, and bit- and part-selects"
            }
            Section::Typing => "Expression width, signedness and constant evaluation",
            Section::SystemCalls => "System tasks and functions",
            Section::Nets => "Net types, strengths and delays",
            Section::Variables => "Variable declarations and initialization",
            Section::Arrays => "Packed and unpacked array dimensions",
            Section::DynamicArrays => "Dynamic arrays, queues and associative arrays",
            Section::AggregateTypes => {
                "Structures, unions, enumerations, typedefs, and the `const`, `rand` and lifetime qualifiers"
            }
            Section::ImplicitNets => "Implicit nets and `default_nettype`",
            Section::Hierarchy => "Modules, instances and the top-level modules",
            Section::InstanceArrays => "Instance arrays of modules, gates and user-defined primitives",
            Section::Ports => "Port declarations and connections",
            Section::Parameters => "Parameters, localparams, overrides and defparam",
            Section::Generate => "Generate constructs and genvars",
            Section::Names => "Hierarchical names and references",
            Section::ContinuousAssign => "Continuous assignments and net declaration assignments",
            Section::ProceduralAssign => {
                "Blocking and nonblocking assignments, procedural continuous assignments"
            }
            Section::SvAssignments => "Operator assignment and increment and decrement",
            Section::Processes => {
                "`initial`, `always`, `always_comb`, `always_ff`, `always_latch` and `final`"
            }
            Section::Statements => {
                "The statements of Verilog-2005: `if`, `case`, loops, timing controls, `wait`, `disable`, event triggers, blocks"
            }
            Section::LocalDeclarations => "Declarations in named blocks and loop headers",
            Section::SvStatements => {
                "`foreach`, `break`, `continue`, `return`, `wait_order`, cycle delays, immediate assertions, `randcase`, `randsequence`, clocking block statements"
            }
            Section::TasksFunctions => "Tasks and functions",
            Section::Gates => "Gate and switch instantiation",
            Section::Udps => "User-defined primitives",
            Section::Specify => "Specify blocks, specparams, paths and timing checks",
            Section::TimeScales => "`timescale`, `timeunit` and `timeprecision`",
            Section::Packages => "Packages and imports",
            Section::Interfaces => "Interfaces and modports",
            Section::Programs => "Program blocks",
            Section::Classes => "Classes",
            Section::Checkers => "Checkers",
            Section::Assertions => "Assertions, properties and sequences",
            Section::Clocking => "Clocking blocks",
            Section::Coverage => "Covergroups",
            Section::Constraints => "Constraint blocks and randomization",
            Section::Config => "Configurations",
            Section::Bind => "Bind directives",
            Section::Dpi => "Direct programming interface declarations",
            Section::SvExpressions => {
                "Casts, `inside`, `matches`, patterns, streaming concatenation, `new`, tagged unions, postfix and `dist`"
            }
            Section::Macros => "Text macros left unexpanded",
            Section::Attributes => "Attribute instances",
        }
    }

    /// The clauses of the standards that define the section.
    pub fn citation(self) -> &'static str {
        match self {
            Section::Literals => "IEEE 1364-2005 §2.5, §2.6; IEEE 1800 §5.7, §5.8, §5.9",
            Section::Expressions => "IEEE 1364-2005 §5.1, §5.2; IEEE 1800 clause 11",
            Section::Typing => "IEEE 1364-2005 §5.4; IEEE 1800 clause 11",
            Section::SystemCalls => "IEEE 1364-2005 clause 17; IEEE 1800 clause 20, clause 21",
            Section::Nets => "IEEE 1364-2005 clause 3, §7.10; IEEE 1800 clause 6",
            Section::Variables => "IEEE 1364-2005 clause 3; IEEE 1800 §6.3",
            Section::Arrays => "IEEE 1364-2005 clause 3; IEEE 1800 §6.7",
            Section::DynamicArrays => "IEEE 1800 §6.7",
            Section::AggregateTypes => "IEEE 1800 clause 6",
            Section::ImplicitNets => "IEEE 1364-2005 clause 3; IEEE 1800 §6.10",
            Section::Hierarchy => "IEEE 1364-2005 §12.1; IEEE 1800 clause 23",
            Section::InstanceArrays => {
                "IEEE 1364-2005 clauses 7, 8, §12.1; IEEE 1800 clauses 23, 28, 29"
            }
            Section::Ports => "IEEE 1364-2005 §12.3; IEEE 1800 clause 23",
            Section::Parameters => "IEEE 1364-2005 §12.2; IEEE 1800 §6.7, §6.20, §23.10",
            Section::Generate => "IEEE 1364-2005 §12.4; IEEE 1800 clause 27",
            Section::Names => "IEEE 1364-2005 §12.5; IEEE 1800 clause 23",
            Section::ContinuousAssign => "IEEE 1364-2005 §6.1; IEEE 1800 clause 10",
            Section::ProceduralAssign => "IEEE 1364-2005 §6.2, §6.3; IEEE 1800 clause 10",
            Section::SvAssignments => "IEEE 1800 clause 10, §11.4.1",
            Section::Processes => "IEEE 1364-2005 clause 9; IEEE 1800 §9.2",
            Section::Statements => {
                "IEEE 1364-2005 clause 9, clause 11; IEEE 1800 clause 12, clause 15"
            }
            Section::LocalDeclarations => "IEEE 1364-2005 §9.8.1; IEEE 1800 §9.8.1",
            Section::SvStatements => {
                "IEEE 1800 §9.4.2, clause 12, clause 14, clause 15, clause 16, clause 18"
            }
            Section::TasksFunctions => "IEEE 1364-2005 clause 10; IEEE 1800 clause 13",
            Section::Gates => "IEEE 1364-2005 clause 7; IEEE 1800 clause 28",
            Section::Udps => "IEEE 1364-2005 clause 8; IEEE 1800 clause 29",
            Section::Specify => "IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5, clause 30, clause 31",
            Section::TimeScales => "IEEE 1364-2005 clause 19; IEEE 1800 §3.14.2",
            Section::Packages => "IEEE 1800 clause 26",
            Section::Interfaces => "IEEE 1800 clause 25",
            Section::Programs => "IEEE 1800 clause 24",
            Section::Classes => "IEEE 1800 clause 8",
            Section::Checkers => "IEEE 1800 clause 17",
            Section::Assertions => "IEEE 1800 clause 16",
            Section::Clocking => "IEEE 1800 clause 14",
            Section::Coverage => "IEEE 1800 clause 19",
            Section::Constraints => "IEEE 1800 clause 18",
            Section::Config => "IEEE 1364-2005 Annex A.1.5; IEEE 1800 Annex A.1.5",
            Section::Bind => "IEEE 1800 clause 23",
            Section::Dpi => "IEEE 1800 clause 35",
            Section::SvExpressions => "IEEE 1800 clause 11, clause 16",
            Section::Macros => "IEEE 1364-2005 §19.3.1",
            Section::Attributes => "IEEE 1364-2005 §5.1; IEEE 1800 §5.12",
        }
    }
}

impl fmt::Display for Section {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

impl Section {
    /// The section an unsupported construct was named by, when the name
    /// is one of the table's keys.
    pub fn from_id(id: &str) -> Option<Section> {
        Section::ALL
            .iter()
            .copied()
            .find(|section| section.id() == id)
    }
}

/// A second position a diagnostic points at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub loc: Loc,
    pub message: String,
}

/// One problem elaboration found.
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: Code,
    /// The section of the language the problem is about; every
    /// unsupported construct has one.
    pub section: Option<Section>,
    pub message: String,
    /// Where the problem is, when it is at one place.
    pub loc: Option<Loc>,
    pub notes: Vec<Note>,
}

impl Diagnostic {
    pub fn error(code: Code, loc: impl Into<Option<Loc>>, message: impl Into<String>) -> Self {
        Diagnostic {
            severity: Severity::Error,
            code,
            section: None,
            message: message.into(),
            loc: loc.into(),
            notes: Vec::new(),
        }
    }

    /// A construct elaboration does not read yet, under its section.
    pub fn unsupported(section: Section, loc: Loc, what: &str) -> Self {
        Diagnostic {
            severity: Severity::Error,
            code: Code::Unsupported,
            section: Some(section),
            message: format!("{what} ({}) is not elaborated yet", section.citation()),
            loc: Some(loc),
            notes: Vec::new(),
        }
    }

    /// The same diagnostic about a section, for a problem that is not an
    /// unsupported construct.
    pub fn in_section(mut self, section: Section) -> Self {
        self.section = Some(section);
        self
    }

    pub fn with_note(mut self, loc: Loc, message: impl Into<String>) -> Self {
        self.notes.push(Note {
            loc,
            message: message.into(),
        });
        self
    }

    /// The diagnostic as a compiler prints it: `file:line:column: error:
    /// message`, a `note` line for every macro expansion around the
    /// location, innermost first, and a `note` line per note.
    pub fn render(&self, sources: &Sources) -> String {
        let mut out = String::new();
        let place = self.loc.and_then(|loc| sources.place(loc));
        match &place {
            Some(place) => {
                out.push_str(&format!(
                    "{}: {}: {}\n",
                    place.position, self.severity, self.message
                ));
                for expansion in &place.expansions {
                    out.push_str(&format!(
                        "{}: note: in this expansion of macro `{}`\n",
                        expansion.use_site, expansion.name
                    ));
                    out.push_str(&format!(
                        "{}: note: macro `{}` defined here\n",
                        expansion.definition, expansion.name
                    ));
                }
            }
            None => out.push_str(&format!("<design>: {}: {}\n", self.severity, self.message)),
        }
        for note in &self.notes {
            match sources.position(note.loc) {
                Some(position) => out.push_str(&format!("{position}: note: {}\n", note.message)),
                None => out.push_str(&format!("<design>: note: {}\n", note.message)),
            }
        }
        out
    }
}

/// Every diagnostic rendered, sorted by position and in the order found
/// for those at one position.
pub fn render_all(diagnostics: &[Diagnostic], sources: &Sources) -> String {
    let mut order: Vec<usize> = (0..diagnostics.len()).collect();
    order.sort_by_key(|&index| {
        let loc = diagnostics[index].loc;
        loc.map(|loc| (loc.unit, loc.start, loc.end))
            .unwrap_or((u32::MAX, u32::MAX, u32::MAX))
    });
    let mut out = String::new();
    for index in order {
        out.push_str(&diagnostics[index].render(sources));
    }
    out
}
