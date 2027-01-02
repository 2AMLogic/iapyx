//! Resolve instance and generate scopes before lowering them into the design tables.

pub mod param;
pub(super) mod probe;
pub mod value;

mod blocks;
mod hierarchy;
mod packages;
mod timing;

pub(super) use crate::typing::scope::qualified;
pub(super) use blocks::block_names;
pub(super) use hierarchy::const_fn::{
    argument_types, data_type, declared_parameter_type, elaborated_type, expression_annotated,
    expression_at_corner, expression_resolved, expression_type_resolved, in_width_resolved,
    inspect_expression_resolved, lookup_resolved, query_expression_resolved, specparam_annotated,
    specparam_at_corner, token_resolved, type_resolved, written_dimension, written_type,
    Declaration, ExpressionResult, Formals, Lowered, Site,
};

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;

use iapyx_syntax::ast::{self, AstNode, Item};
use iapyx_syntax::SyntaxKind::{ARG_LIST, CONCAT, DECL_ITEM, PORT};
use iapyx_syntax::TextRange;

use super::SourceFile;
use param::Declared;
pub(super) use value::Value;

#[cfg(test)]
mod tests;

use crate::design::{Code, Diagnostic, Loc, Scale, Section, Severity, TimeScale};

#[cfg(test)]
use crate::design::{path_segments, PathSegment};

/// How an instance index compares with the design's signed 64-bit indices
/// and the resolver's wider range arithmetic. Only an unknown operand
/// leaves an endpoint unchecked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IndexRead {
    /// An index an elaborated element can answer to.
    Index(i64),
    /// A known integer outside the indices an elaborated design gives its
    /// elements, which are the signed 64-bit integers.
    Unaddressable(i128),
    /// An integer or computed endpoint outside the signed 128-bit range.
    Overflow,
    /// No constant integer.
    Unknown,
}

impl From<i128> for IndexRead {
    fn from(number: i128) -> Self {
        match i64::try_from(number) {
            Ok(index) => Self::Index(index),
            Err(_) => Self::Unaddressable(number),
        }
    }
}

impl IndexRead {
    /// An integer's value determines whether it fits, even if its declared
    /// width exceeds 128 bits. Keep X and Z distinct from numeric overflow.
    pub(crate) fn from_bits(bits: &iapyx_value::Vec4, sign: iapyx_value::Sign) -> Self {
        match crate::typing::index_number(bits, sign) {
            Ok(Some(number)) => Self::from(number),
            Ok(None) => Self::Unknown,
            Err(_) => Self::Overflow,
        }
    }

    /// The exact integer when available for range arithmetic. A select
    /// must check for overflow separately before comparing its endpoints.
    pub(crate) fn value(self) -> Option<i128> {
        match self {
            Self::Index(index) => Some(i128::from(index)),
            Self::Unaddressable(number) => Some(number),
            Self::Overflow | Self::Unknown => None,
        }
    }
}

/// How a bound of an instance array, an index of a `defparam` target or an
/// index in a hierarchical name reads `expr`, where `evaluated` is the
/// value ordinary expression sizing gives it. Every path that names an
/// element of an instance array uses this one rule, so that one index names
/// one element: a directly written wide decimal keeps its magnitude
/// ([`crate::typing::literal::decimal_magnitude`]), and an elaborated design
/// gives an element only an index of the signed 64-bit range that a range
/// bound and a hierarchical select read (IEEE 1800 §23.3.2, §23.6).
pub(super) fn element_index(expr: &iapyx_syntax::SyntaxNode, evaluated: &Value) -> IndexRead {
    match crate::typing::literal::decimal_magnitude(expr) {
        Some(Ok(number)) => IndexRead::from(number),
        Some(Err(_)) => IndexRead::Overflow,
        None => match evaluated {
            Value::Int(bits, sign) => IndexRead::from_bits(bits, *sign),
            _ => IndexRead::Unknown,
        },
    }
}

/// Which kind of definition a scope is an instance of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefinitionKind {
    Module,
    Interface,
    Program,
    /// A user-defined primitive (IEEE 1364-2005 clause 8).
    Primitive,
    /// A package (IEEE 1800-2017 clause 26). It is instantiated nowhere:
    /// the plan holds one scope for each, outside the instance tree.
    Package,
}

/// A module, interface, program or primitive the design declares.
#[derive(Clone, Debug)]
pub struct Definition {
    pub kind: DefinitionKind,
    pub name: String,
    /// The file the definition is in.
    pub file: usize,
    /// The parameters an instantiation may override and the localparams, the
    /// header's first, in the order they are declared. A parameter declared
    /// inside a generate block belongs to the block's scopes instead.
    pub params: Vec<Declared>,
    /// The specparams of the body of a module and of its specify blocks, in
    /// the order they are declared (IEEE 1364-2005 §3.12; IEEE 1800
    /// §6.20.5). No instantiation overrides them. A specparam anywhere else
    /// is an error of the design,
    /// which the definitions report: a generate block, an interface and a
    /// program are no place to declare one.
    pub specparams: Vec<Declared>,
    has_parameter_ports: bool,
    /// Identifier keys for the objects visible from the port list.
    port_names: Vec<String>,
    ports: Option<ast::PortList>,
    pub(super) header_ports: (
        Vec<crate::design::Port>,
        Vec<(usize, super::PortExpression)>,
    ),
    pub(super) port_diagnostics: Vec<Diagnostic>,
    /// The items of the body, in order.
    pub items: Vec<Item>,
    /// What the header and the body import from packages.
    imports: Vec<ast::ImportItem>,
    pub(crate) node: iapyx_syntax::SyntaxNode,
    /// Local definitions belong to the declaring body, outside the
    /// compilation-unit definitions namespace (§3.13, §23.4, §24.3, §25.3).
    pub(crate) enclosing: Option<usize>,
    nested: HashMap<String, usize>,
    /// Portless modules and programs in declaration order (§23.4, §24.3).
    implicit_candidates: Vec<usize>,
    pub(super) time_scale: Option<TimeScale>,
    pub(super) time_diagnostics: Vec<Diagnostic>,
}

impl Definition {
    /// The plan keeps a nested program's header and instance sites for
    /// name resolution and connections, but does not elaborate its body.
    pub(super) fn is_nested_program(&self) -> bool {
        self.enclosing.is_some() && self.kind == DefinitionKind::Program
    }
}

/// The generate construct a block was taken from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenerateConstruct {
    If,
    Case,
    For,
    /// A `begin : name` block that stands in a generate region or a body,
    /// taken by no construct.
    Block,
}

/// What a scope of the hierarchy is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScopeKind {
    /// A root: a module nobody instantiates, or the top the caller named.
    Top,
    /// An instance of a definition, one element of an instance array included.
    Instance { definition: usize },
    /// A package, which stands outside the instance tree.
    Package { definition: usize },
    /// A gate, switch or pull instance (IEEE 1364-2005 §7).
    Gate { kind: String },
    /// A generate block: named, or `genblk<n>` when it is not. A block of a
    /// loop carries its genvar and the value the iteration gives it.
    Generate {
        construct: GenerateConstruct,
        named: bool,
        genvar: Option<(String, i128)>,
    },
}

use crate::design::ParameterOrigin as Origin;

/// A parameter with its value in one scope.
#[derive(Clone, Debug)]
pub struct Parameter {
    pub value: Value,
    /// The parameter's type once its dimensions are read, which names the
    /// type of an array and of a type parameter.
    pub(super) ty: param::ResolvedType,
    /// The declaration, which holds the name and says whether the parameter
    /// is a `localparam`.
    pub(super) declared: Declared,
    pub origin: Origin,
    pub value_loc: Option<crate::design::Loc>,
    /// What gives the value, for a read under another selection of a
    /// `min:typ:max` than the typical one `value` is of. `None` for a type
    /// parameter given a type and for a parameter without a value.
    pub(super) source: Option<ValueSource>,
}

impl Parameter {
    /// The name as the declaration spells it.
    pub(crate) fn name(&self) -> &str {
        &self.declared.name
    }
}

/// The expression a parameter takes its value from, and the scope the
/// expression is read in: the parameter's own for its default, and the one
/// the instantiation or the `defparam` stands in for an override.
#[derive(Clone, Debug)]
pub(super) struct ValueSource {
    pub(super) expr: iapyx_syntax::SyntaxNode,
    pub(super) scope: ScopeId,
    /// A `defparam`, whose value is converted to the type of the parameter
    /// after it is read.
    pub(super) defparam: bool,
}

/// A specparam with its value in one scope (IEEE 1364-2005 §3.12; IEEE 1800
/// §6.20.5). It gives a delay or a timing check its value; a constant
/// expression, which gives a parameter, a range bound or a generate
/// condition a value, does not read it.
#[derive(Clone, Debug)]
pub struct Specparam {
    pub value: Value,
    /// The specparam's type once its range is read.
    pub(super) ty: param::ResolvedType,
    /// The declaration, which holds the name.
    pub(super) declared: Declared,
}

/// The element of an instance array a scope is (IEEE 1364-2005 clause 7,
/// §12.1; IEEE 1800 §23.3.3, §28.3.6): how many elements the array has and
/// which one this is, counted from the left bound of the range as written.
/// A port or a terminal of each element takes the bits its actual gives it:
/// all of them when the actual is as wide as the port, else the part that
/// is the element's share of an actual as wide as the whole array.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArrayElement {
    /// The elements of the array.
    pub count: usize,
    /// The element's position from the left bound of the range as written:
    /// 0 for the element of the left bound, which takes the most
    /// significant bits.
    pub ordinal: usize,
    /// The elements of each dimension of the array, the leftmost first.
    pub spans: std::sync::Arc<[usize]>,
}

impl ArrayElement {
    /// The element's position in each dimension, from the left bound of
    /// that dimension as written: [`ArrayElement::ordinal`] with the
    /// rightmost dimension varying fastest.
    pub(crate) fn places(&self) -> Vec<usize> {
        let mut rest = self.ordinal;
        let mut places = vec![0; self.spans.len()];
        for (place, &span) in places.iter_mut().zip(self.spans.iter()).rev() {
            *place = rest % span;
            rest /= span;
        }
        places
    }
}

/// One scope of the hierarchy: a root, an instance, a gate or a generate
/// block.
#[derive(Clone, Debug)]
pub struct Scope {
    /// The scope's own name: `top`, `u0`, `u[2]`, `blk` or `genblk3`.
    pub name: String,
    segment: ScopeSegment,
    pub kind: ScopeKind,
    /// The element of an instance or gate array, if any.
    pub element: Option<ArrayElement>,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// Controls in this scope whose active generate blocks could not be determined.
    pub incomplete_generates: Vec<TextRange>,
    /// The file the scope's definition or construct is in.
    pub file: usize,
    /// The parameters and localparams in effect here. An instance holds its
    /// own; a generate block holds those declared inside it.
    pub params: Vec<Parameter>,
    /// The specparams declared in the scope: those of the module body an
    /// instance is of.
    pub specparams: Vec<Specparam>,
    /// The genvars declared directly in this scope.
    pub genvars: Vec<String>,
    /// Names declared directly in this scope, stored by their identifier keys.
    pub declared_names: HashSet<String>,
    /// For a local definition, the instance that declares it. The
    /// instantiation site can be in a generate block or a sibling body.
    pub(super) declaring_instance: Option<ScopeId>,
    /// First use declaring each implicit scalar in this scope.
    implicit_nets: BTreeMap<String, Loc>,
    /// The replications in this scope's connections that repeat a string a
    /// hierarchical name holds, by where each is written. The built
    /// hierarchy gives that type, which lowering has not resolved yet where
    /// it reads the count (IEEE 1800-2017 §6.16).
    string_counts: BTreeSet<Loc>,
    /// The processes (`initial`, `always`, `final`) declared directly in
    /// this scope, their nodes.
    pub processes: Vec<iapyx_syntax::SyntaxNode>,
    pub(super) items: Vec<ast::GenerateKind>,
    pub(super) instantiation: Option<ast::Instantiation>,
    /// The instance or construct the scope comes from.
    pub node: Option<iapyx_syntax::SyntaxNode>,
}

impl Scope {
    fn new(segment: ScopeSegment, kind: ScopeKind, parent: Option<ScopeId>, file: usize) -> Self {
        Self {
            name: segment.local_name(),
            segment,
            kind,
            element: None,
            parent,
            children: Vec::new(),
            incomplete_generates: Vec::new(),
            file,
            params: Vec::new(),
            specparams: Vec::new(),
            genvars: Vec::new(),
            declared_names: HashSet::new(),
            declaring_instance: None,
            implicit_nets: BTreeMap::new(),
            string_counts: BTreeSet::new(),
            processes: Vec::new(),
            items: Vec::new(),
            instantiation: None,
            node: None,
        }
    }

    /// The identifier of the scope before any array or loop index.
    pub(crate) fn identifier(&self) -> &str {
        &self.segment.identifier
    }

    /// The generated label of an unnamed block is for external interfaces
    /// (IEEE 1364-2005 §12.4, IEEE 1800 §27.6).
    pub(super) fn is_unnamed_generate(&self) -> bool {
        matches!(self.kind, ScopeKind::Generate { named: false, .. })
    }

    fn block_parent(&self) -> Option<ScopeId> {
        match self.kind {
            ScopeKind::Generate { .. } => self.parent,
            _ => None,
        }
    }

    fn lexical_parent(&self) -> Option<ScopeId> {
        self.block_parent().or(self.declaring_instance)
    }

    /// Whether the replication written at `at` in a connection of this
    /// scope repeats a string that a hierarchical name holds. Its count is
    /// then a runtime operand, which can declare an implicit net (IEEE
    /// 1800-2017 §6.10, §6.16).
    pub(super) fn repeats_hierarchical_string(&self, at: Loc) -> bool {
        self.string_counts.contains(&at)
    }

    fn loop_index(&self, name: &str) -> Option<i128> {
        match &self.kind {
            ScopeKind::Generate {
                genvar: Some((variable, value)),
                ..
            } if variable == name => Some(*value),
            _ => None,
        }
    }

    /// The index of the scope in the array of instances or of generate
    /// blocks it is an element of (IEEE 1800 §23.6, §27.4); the first
    /// index of an instance array of several dimensions.
    pub(crate) fn index(&self) -> Option<i128> {
        self.segment.indices.first().copied()
    }

    /// Every index of the scope, one per dimension of its array.
    pub(crate) fn indices(&self) -> &[i128] {
        &self.segment.indices
    }
}

/// One component of a path. An index is distinct from brackets in an escaped
/// identifier, and a dot in an escaped identifier is part of that component.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ScopeSegment {
    identifier: String,
    indices: Vec<i128>,
}

impl ScopeSegment {
    fn new(identifier: impl Into<String>, indices: impl IntoIterator<Item = i128>) -> Self {
        Self {
            identifier: identifier.into(),
            indices: indices.into_iter().collect(),
        }
    }

    /// Match a written scope name without treating brackets in an escaped
    /// identifier as an array index (IEEE 1364-2005 §2.7.1).
    fn matches(&self, written: &Self) -> bool {
        use crate::typing::scope::identifier_key;
        self.indices == written.indices
            && identifier_key(&self.identifier) == identifier_key(&written.identifier)
    }

    fn local_name(&self) -> String {
        if self.indices.is_empty() {
            self.identifier.clone()
        } else {
            self.to_string()
        }
    }
}

impl fmt::Display for ScopeSegment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.identifier)?;
        if self.identifier.starts_with('\\') {
            f.write_str(" ")?;
        }
        for index in &self.indices {
            write!(f, "[{index}]")?;
        }
        Ok(())
    }
}

fn render_path(segments: impl IntoIterator<Item = impl fmt::Display>) -> String {
    segments
        .into_iter()
        .map(|segment| segment.to_string())
        .collect::<Vec<_>>()
        .join(".")
}

pub type ScopeId = usize;

/// The path of a scope from its root to it, borrowing the segments of the
/// scopes `record` gives by ID. The builder and the finished plan keep the
/// same scope record, so every path consumer reads one root-to-leaf order.
fn scope_path<'a>(scope: ScopeId, record: impl Fn(ScopeId) -> &'a Scope) -> Vec<&'a ScopeSegment> {
    let mut segments = Vec::new();
    let mut current = Some(scope);
    while let Some(id) = current {
        let scope = record(id);
        segments.push(&scope.segment);
        current = scope.parent;
    }
    segments.reverse();
    segments
}

/// The elaborated design.
#[derive(Clone)]
pub struct Plan {
    pub files: Vec<SourceFile>,
    pub definitions: Vec<Definition>,
    globals: HashMap<String, usize>,
    pub scopes: Vec<Scope>,
    pub roots: Vec<ScopeId>,
    pub diagnostics: Vec<Diagnostic>,
    /// The time precisions the sources declare.
    pub time_precisions: Vec<Scale>,
    default_nettypes: Vec<super::NetTypeHistory>,
    packages: packages::Packages,
}

/// Parses nothing and elaborates everything: the definitions of `files`, and
/// the hierarchy from `top` when it is named, else from every module no
/// other module instantiates (IEEE 1364-2005 §12.1.3).
pub(super) fn build(files: Vec<SourceFile>, top: Option<&str>) -> Plan {
    let mut plan = Plan::collect(files);
    let roots = hierarchy::root_definitions(&mut plan, top);
    plan.resolve_roots(&roots)
}

impl Plan {
    /// First uses in source order. The identifier key may have lost the
    /// backslash of an escaped name, so keep the spelling at the use.
    pub(super) fn implicit_nets(&self, id: ScopeId) -> impl Iterator<Item = (&str, Loc)> {
        let scope = &self.scopes[id];
        let source = self.files[scope.file].parse.source();
        let mut sites: Vec<_> = scope.implicit_nets.values().copied().collect();
        sites.sort_unstable();
        sites.into_iter().map(move |at| {
            let name = &source[at.start as usize..at.end as usize];
            (name, at)
        })
    }

    /// The default net type at an offset, initially wire in each unit.
    pub(super) fn default_nettype_at(
        &self,
        file: usize,
        offset: u32,
    ) -> Option<crate::design::NetType> {
        self.default_nettypes[file].at(offset)
    }

    /// Builds the hierarchy from the caller's selected root definitions.
    pub(crate) fn resolve_roots(mut self, roots: &[usize]) -> Self {
        hierarchy::run(&mut self, roots);
        self
    }

    /// Collects the definitions of `files` without building the hierarchy.
    pub(crate) fn collect(files: Vec<SourceFile>) -> Plan {
        let mut design = Plan {
            files,
            definitions: Vec::new(),
            globals: HashMap::new(),
            scopes: Vec::new(),
            roots: Vec::new(),
            diagnostics: Vec::new(),
            time_precisions: Vec::new(),
            default_nettypes: Vec::new(),
            packages: packages::Packages::default(),
        };
        let timing: Vec<_> = design
            .files
            .iter()
            .enumerate()
            .map(|(file, source)| {
                let changes = super::DeclarationReader {
                    file,
                    diagnostics: &mut design.diagnostics,
                }
                .collect_default_nettypes(&source.parse.syntax());
                design.default_nettypes.push(changes);
                timing::UnitTiming::collect(
                    &source.parse.syntax(),
                    file,
                    &mut design.diagnostics,
                    &mut design.time_precisions,
                )
            })
            .collect();
        let mut unsupported: Vec<(usize, TextRange, String)> = Vec::new();
        let mut entries: VecDeque<_> = design
            .files
            .iter()
            .enumerate()
            .flat_map(|(file, source)| {
                let root = source.parse.syntax();
                ast::SourceFile::from_syntax(root)
                    .definitions()
                    .filter_map(|description| {
                        let (kind, node) = match &description {
                            ast::Description::Module(module) => {
                                (DefinitionKind::Module, module.syntax())
                            }
                            ast::Description::Interface(interface) => {
                                (DefinitionKind::Interface, interface.syntax())
                            }
                            ast::Description::Program(program) => {
                                (DefinitionKind::Program, program.syntax())
                            }
                            ast::Description::Udp(udp) => (DefinitionKind::Primitive, udp.syntax()),
                            ast::Description::Config(config) => {
                                unsupported.push((
                                    file,
                                    config.syntax().text_range(),
                                    "not supported yet: a configuration and its library mapping"
                                        .to_owned(),
                                ));
                                return None;
                            }
                            ast::Description::Package(package) => {
                                (DefinitionKind::Package, package.syntax())
                            }
                            ast::Description::Class(_) | ast::Description::Checker(_) => {
                                return None
                            }
                        };
                        Some((
                            file,
                            simple_name(description.name()?),
                            kind,
                            node.clone(),
                            None::<usize>,
                        ))
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        for (file, range, message) in unsupported {
            design.diagnostics.push(
                Diagnostic::error(Code::Unsupported, loc(file, range), message)
                    .in_section(Section::Config),
            );
        }
        // Queue local bodies after their parents. All definitions go
        // through the same header, parameter and item readers.
        while let Some((file, name, kind, node, enclosing)) = entries.pop_front() {
            let id = design.definitions.len();
            // Packages have a name space of their own (§3.13).
            let namespace = match enclosing {
                Some(owner) => &mut design.definitions[owner].nested,
                None if kind == DefinitionKind::Package => &mut design.packages.names,
                None => &mut design.globals,
            };
            if let Some(&first) = namespace.get(&name) {
                design.diagnostics.push(Diagnostic::error(
                    if enclosing.is_some() {
                        Code::Definition
                    } else {
                        Code::Duplicate
                    },
                    loc(file, node.text_range()),
                    format!(
                        "the {} `{name}` is declared twice; the first declaration is in {}",
                        kind_name(kind),
                        design.files[design.definitions[first].file].name
                    ),
                ));
                continue;
            }
            namespace.insert(name.clone(), id);
            let mut definition = Definition {
                kind,
                name,
                file,
                params: Vec::new(),
                specparams: Vec::new(),
                has_parameter_ports: false,
                port_names: Vec::new(),
                ports: None,
                header_ports: Default::default(),
                port_diagnostics: Vec::new(),
                items: Vec::new(),
                imports: Vec::new(),
                node: node.clone(),
                enclosing,
                nested: HashMap::new(),
                implicit_candidates: Default::default(),
                time_scale: None,
                time_diagnostics: Vec::new(),
            };
            if kind == DefinitionKind::Primitive {
                definition.header_ports.0 =
                    super::udp::planned_ports(&ast::UdpDecl::from_syntax(node), file);
            } else {
                definition.header_ports = super::DeclarationReader {
                    file,
                    diagnostics: &mut definition.port_diagnostics,
                }
                .header_ports(&ast::ModuleDecl::from_syntax(node.clone()));
                definition.time_scale = timing[file].module(
                    &ast::ModuleDecl::from_syntax(node.clone()),
                    file,
                    enclosing.and_then(|owner| design.definitions[owner].time_scale),
                    &mut definition.time_diagnostics,
                );
                let items: Vec<Item> = match kind {
                    DefinitionKind::Program if enclosing.is_some() => Vec::new(),
                    DefinitionKind::Interface => ast::InterfaceDecl::from_syntax(node.clone())
                        .items()
                        .collect(),
                    DefinitionKind::Package => {
                        design.packages.order.push(id);
                        ast::PackageDecl::from_syntax(node.clone())
                            .items()
                            .collect()
                    }
                    _ => ast::ModuleDecl::from_syntax(node.clone()).items().collect(),
                };
                let header = match kind {
                    DefinitionKind::Interface => ast::InterfaceDecl::from_syntax(node).header(),
                    _ => ast::ModuleDecl::from_syntax(node).header(),
                };
                if let Some(header) = header {
                    definition
                        .imports
                        .extend(header.imports().flat_map(|import| import.items()));
                    if let Some(params) = header.params() {
                        definition.has_parameter_ports = true;
                        for declared in param::collect(&params, true) {
                            push_param(&mut design.diagnostics, &mut definition, declared, file);
                        }
                    }
                    definition.ports = header.ports();
                    if let Some(ports) = &definition.ports {
                        for port in ports.ports() {
                            if port.kind() == PORT {
                                // Only the internal names are in module scope:
                                // `sig` of `.EXT(sig)`, and the references of
                                // a concatenation, `{b, c}` or `.CX({b, c})`;
                                // the name `CX` is not.
                                let concat = if let Some(concat) = port.child_node(CONCAT) {
                                    Some(concat)
                                } else if port.child_node(ARG_LIST).is_some() {
                                    match super::port_object(&port) {
                                        super::PortObject::Name(name)
                                        | super::PortObject::Select { name, .. } => {
                                            definition.port_names.push(simple_name(&name));
                                            None
                                        }
                                        super::PortObject::Concatenation(concat) => Some(concat),
                                        super::PortObject::Empty | super::PortObject::Other => None,
                                    }
                                } else {
                                    if let Some((name, _)) = super::selected_path(&port) {
                                        definition.port_names.push(simple_name(&name));
                                    }
                                    None
                                };
                                definition.port_names.extend(
                                    concat
                                        .iter()
                                        .flat_map(ast::exprs)
                                        .filter_map(|operand| super::selected_path(&operand))
                                        .map(|(name, _)| simple_name(&name)),
                                );
                            }
                            definition.port_names.extend(
                                port.child_nodes(DECL_ITEM)
                                    .filter_map(ast::DeclItem::cast)
                                    .filter_map(|decl| decl.name().map(simple_name)),
                            );
                        }
                    }
                }
                for item in body_items(&items) {
                    match item {
                        ast::GenerateKind::Item(Item::Param(decl)) => {
                            for mut declared in param::collect(&decl, false) {
                                // With a parameter port list, a parameter of the body is a
                                // localparam, and so is every parameter of a package
                                // (IEEE 1800 §6.20.4).
                                declared.local |= definition.has_parameter_ports
                                    || kind == DefinitionKind::Package;
                                push_param(
                                    &mut design.diagnostics,
                                    &mut definition,
                                    declared,
                                    file,
                                );
                            }
                        }
                        ast::GenerateKind::Item(Item::Import(import)) => {
                            definition.imports.extend(import.items());
                        }
                        // A typedef names its type in each instance, as a
                        // localparam type does (IEEE 1800-2017 §6.18).
                        ast::GenerateKind::Item(Item::Typedef(decl)) => {
                            if let Some(declared) = param::collect_typedef(&decl) {
                                push_param(
                                    &mut design.diagnostics,
                                    &mut definition,
                                    declared,
                                    file,
                                );
                            }
                        }
                        // A specparam is read in the body of a module (IEEE
                        // 1364-2005 §3.12; IEEE 1800 §6.20.5). In an
                        // interface or a program it is an error of the
                        // design, which the definitions report.
                        ast::GenerateKind::Item(Item::Specparam(decl))
                            if kind == DefinitionKind::Module =>
                        {
                            definition
                                .specparams
                                .extend(param::collect_specparam(&decl, false));
                        }
                        // The specparams a specify block declares are the
                        // module's too, where the standard places them.
                        ast::GenerateKind::Item(Item::Specify(block))
                            if kind == DefinitionKind::Module =>
                        {
                            definition.specparams.extend(
                                block
                                    .items()
                                    .filter_map(|item| match item.kind() {
                                        ast::SpecifyKind::Specparam(decl) => {
                                            Some(param::collect_specparam(&decl, true))
                                        }
                                        _ => None,
                                    })
                                    .flatten(),
                            );
                        }
                        _ => {}
                    }
                }
                // With a missing endmodule the rest of the file can
                // look nested. Leave such bodies to the parser's report.
                let closed = |node: &iapyx_syntax::SyntaxNode| {
                    use iapyx_syntax::SyntaxKind::*;
                    design.files[file].parse.is_ok()
                        || node.children_with_tokens().any(|part| {
                            matches!(part.kind(), KW_endmodule | KW_endinterface | KW_endprogram)
                        })
                };
                if closed(&definition.node) {
                    for item in &items {
                        let (kind, name) = match item {
                            Item::Module(module) => (DefinitionKind::Module, module.name()),
                            Item::Program(program) => (DefinitionKind::Program, program.name()),
                            Item::Interface(interface) => {
                                (DefinitionKind::Interface, interface.name())
                            }
                            _ => continue,
                        };
                        if let Some(name) = name.filter(|_| closed(item.syntax())) {
                            entries.push_back((
                                file,
                                simple_name(name),
                                kind,
                                item.syntax().clone(),
                                Some(id),
                            ));
                        }
                    }
                }
                definition.items = items;
            }
            if let Some(owner) = enclosing {
                // Check the syntax, since the port reader can reject a port.
                if matches!(kind, DefinitionKind::Module | DefinitionKind::Program)
                    && definition
                        .ports
                        .as_ref()
                        .is_none_or(|list| list.ports().next().is_none())
                {
                    design.definitions[owner].implicit_candidates.push(id);
                }
            }
            design.definitions.push(definition);
        }
        design.collect_unit_imports();
        design
    }

    /// Only a compilation-unit definition can be selected as a root.
    pub fn definition(&self, name: &str) -> Option<usize> {
        self.globals.get(name).copied()
    }

    /// The hierarchical name of a scope, `top.u0.blk[2].x`. An escaped
    /// identifier keeps its backslash and ends at the space that terminates
    /// it (IEEE 1364-2005 §2.7.1), so a dot inside it is not a separator.
    pub fn path(&self, scope: ScopeId) -> String {
        render_path(self.scope_path(scope))
    }

    fn scope_path(&self, scope: ScopeId) -> Vec<&ScopeSegment> {
        scope_path(scope, |id| &self.scopes[id])
    }

    /// The scope a hierarchical name names, when the design has one.
    #[cfg(test)]
    pub fn find(&self, path: &str) -> Option<ScopeId> {
        let mut at: Option<ScopeId> = None;
        for PathSegment {
            identifier,
            indices,
        } in path_segments(path)?
        {
            let segment = ScopeSegment::new(identifier, indices);
            let candidates = match at {
                Some(parent) => &self.scopes[parent].children,
                None => &self.roots,
            };
            at = Some(
                *candidates
                    .iter()
                    .find(|&&candidate| self.scopes[candidate].segment == segment)?,
            );
        }
        at
    }

    /// The value of the parameter `name` in `scope`, or in the generate
    /// blocks that enclose it up to its module instance.
    #[cfg(test)]
    pub fn parameter(&self, scope: ScopeId, name: &str) -> Option<&Parameter> {
        let mut current = Some(scope);
        while let Some(id) = current {
            if let Some(parameter) = self.scopes[id].params.iter().find(|p| p.name() == name) {
                return Some(parameter);
            }
            match self.scopes[id].kind {
                ScopeKind::Generate { .. } => current = self.scopes[id].parent,
                _ => return None,
            }
        }
        None
    }

    /// The specparam `name` of `scope`, or of the generate blocks that
    /// enclose it up to its module instance.
    #[cfg(test)]
    pub fn specparam(&self, scope: ScopeId, name: &str) -> Option<&Specparam> {
        let mut current = Some(scope);
        while let Some(id) = current {
            if let Some(specparam) = self.scopes[id]
                .specparams
                .iter()
                .find(|s| s.declared.name == name)
            {
                return Some(specparam);
            }
            match self.scopes[id].kind {
                ScopeKind::Generate { .. } => current = self.scopes[id].parent,
                _ => return None,
            }
        }
        None
    }

    /// Every scope, roots first, each before its children.
    pub fn scopes(&self) -> impl Iterator<Item = ScopeId> {
        let mut order = Vec::with_capacity(self.scopes.len());
        let mut stack: Vec<ScopeId> = self.roots.clone();
        stack.reverse();
        while let Some(id) = stack.pop() {
            order.push(id);
            stack.extend(self.scopes[id].children.iter().rev().copied());
        }
        order.into_iter()
    }

    /// The diagnostics, each as `file:line:column: severity: message`, sorted by
    /// position.
    pub fn render_diagnostics(&self) -> String {
        let mut out = String::new();
        for (file, source) in self.files.iter().enumerate() {
            let mine: Vec<iapyx_syntax::Diagnostic> = self
                .diagnostics
                .iter()
                .filter_map(|diagnostic| {
                    let loc = diagnostic.loc?;
                    (loc.unit as usize == file).then(|| {
                        let range = TextRange::new(
                            iapyx_syntax::TextSize::new(loc.start),
                            iapyx_syntax::TextSize::new(loc.end),
                        );
                        iapyx_syntax::Diagnostic {
                            severity: match diagnostic.severity {
                                Severity::Error => iapyx_syntax::Severity::Error,
                                Severity::Warning => iapyx_syntax::Severity::Warning,
                            },
                            range,
                            message: diagnostic.message.clone(),
                        }
                    })
                })
                .collect();
            if !mine.is_empty() {
                out.push_str(&iapyx_syntax::diagnostics::render_all(
                    &mine,
                    &source.name,
                    source.parse.source(),
                    source.parse.line_index(),
                ));
            }
        }
        out
    }
}

impl fmt::Debug for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Plan")
            .field(
                "definitions",
                &self.definitions.iter().map(|d| &d.name).collect::<Vec<_>>(),
            )
            .field("diagnostics", &self.diagnostics)
            .finish()
    }
}

/// Adds a declared parameter to a definition, reporting a name that the
/// definition's header or body already declares.
fn push_param(
    diagnostics: &mut Vec<Diagnostic>,
    definition: &mut Definition,
    declared: Declared,
    file: usize,
) {
    if let Some(existing) = definition
        .params
        .iter()
        .find(|existing| existing.name == declared.name)
    {
        // A typedef and a parameter share the names of the scope (IEEE
        // 1800-2017 §3.13).
        let what = if declared.typedef || existing.typedef {
            "name"
        } else {
            "parameter"
        };
        diagnostics.push(Diagnostic::error(
            Code::Parameter,
            loc(file, param::declared_at(&declared).text_range()),
            format!(
                "the {what} `{}` is declared twice in `{}`",
                declared.name, definition.name
            ),
        ));
    } else {
        definition.params.push(declared);
    }
}

fn kind_name(kind: DefinitionKind) -> &'static str {
    match kind {
        DefinitionKind::Module => "module",
        DefinitionKind::Interface => "interface",
        DefinitionKind::Program => "program",
        DefinitionKind::Primitive => "primitive",
        DefinitionKind::Package => "package",
    }
}

// A generate region contributes its items directly to the enclosing scope.
fn body_items(items: &[Item]) -> impl Iterator<Item = ast::GenerateKind> + '_ {
    items.iter().flat_map(|item| match item {
        Item::Generate(region) => region.items().map(|item| item.kind()).collect(),
        item => vec![ast::GenerateKind::Item(item.clone())],
    })
}

/// A local declaration has its identifier in its header. A direct
/// NAME child, when present, is the closing label.
fn nested_label(item: &Item) -> Option<iapyx_syntax::SyntaxNode> {
    use iapyx_syntax::SyntaxKind::{MODULE_HEADER, NAME};
    match item {
        Item::Module(_) | Item::Interface(_) | Item::Program(_) => {
            item.syntax().child_node(MODULE_HEADER)?.child_node(NAME)
        }
        _ => None,
    }
}

/// The lookup key for an identifier in the hierarchy.
pub(crate) fn simple_name(text: &str) -> String {
    crate::typing::scope::identifier_key(text).to_owned()
}

/// IEEE 1800 §6.20.5 requires a module-body specparam to precede its references.
/// `declared` is `None` for a specparam a specify block declares, which no
/// order binds.
pub(super) fn specparam_order_error(
    name: &str,
    declared: Option<Loc>,
    used: Loc,
) -> Option<String> {
    let declared = declared?;
    (used.unit == declared.unit && used.start < declared.start)
        .then(|| format!("`{name}` is used before its specparam declaration"))
}

pub(super) fn loc(file: usize, range: TextRange) -> Loc {
    Loc::new(file as u32, range.start.as_usize(), range.end.as_usize())
}
