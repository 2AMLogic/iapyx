//! Class member visibility and the implicit object of an instance-member
//! access depend on the selected specialization (§8.10, §8.18, §8.25). The method
//! body is resolved once. Its handles can be declared later or in another file.

use super::interface_names::InterfaceChecks;
use super::{
    lookup, path, ArrayShape, Builder, Callees, ClassArgument, ClassBindings, Cursor, ElementId,
    FileId, HeldArgument, HeldAssignments, InstanceId, Miss, ResultReceiver, ResultTail, ScopeId,
    ScopeKind, Site, Substitution, SymbolId, SymbolKind, SyntaxNode, Tables, Target, TextRange,
    TypeActual, TypeName, TypeRef, Use,
};
use crate::design::TimeScale;
use crate::names::build::{PackedDimension, UnpackedDimension};
use crate::names::ElementKind;
use crate::typing::scope::{identifier_key, DelayCorner};
use crate::typing::{ArrayDimension, Binding, DataType, Diagnostics, Evaluator, Resolver};
use iapyx_syntax::ast::{AstNode, ParamAssign, TypedefDecl};
use iapyx_syntax::text::TextSize;
use iapyx_syntax::SyntaxKind::*;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

// Recursive qualifiers can produce an unbounded sequence of distinct classes.
// Independent uses and acyclic forwarding chains do not consume this budget.
const MAX_RECURSIVE_SPECIALIZATIONS: usize = 256;
// `C#(Wrap#(T)) next` in `C` gives each revisit a larger type argument, and
// each comparison and substitution walks all of it. Stop once a revisit's
// arguments grow past this many types, well before the count above would.
const MAX_RECURSIVE_TYPE_ARGUMENTS: usize = 64;

pub(super) type ClassUses = BTreeMap<ElementId, Vec<ClassBindings>>;

/// A concrete use is checked normally. At the recursion limit, continue
/// from that particular use with the varying arguments unknown. Keep those
/// contexts separate: they describe which checks are still outstanding.
#[derive(Clone, Copy)]
enum Discovery {
    Concrete(usize),
    AfterLimit(ElementId),
}

#[derive(Default)]
struct ReceiverSpecializations {
    uses: ClassUses,
    after_limit: BTreeMap<ElementId, ClassUses>,
    member_reads: BTreeSet<ElementId>,
    /// Classes cut off because their type arguments kept growing.
    growing: BTreeSet<ElementId>,
}

/// How many types the arguments of a specialization name, nested ones and
/// associative index types included.
fn type_arguments(bindings: &[(SymbolId, ClassArgument)]) -> usize {
    fn types(reference: &TypeRef) -> usize {
        let indices = reference
            .shape
            .unpacked
            .iter()
            .map(|dimension| match dimension {
                UnpackedDimension::IndexType(index) => types(index),
                _ => 1,
            });
        1 + indices.sum::<usize>() + type_arguments(&reference.arguments)
    }
    bindings
        .iter()
        .filter_map(|(_, argument)| argument.as_type())
        .map(types)
        .sum()
}

impl ReceiverSpecializations {
    fn for_member_check(&mut self, class: ElementId) -> Option<&[ClassBindings]> {
        let uses = self.uses.get(&class)?;
        if !self.after_limit.is_empty() {
            self.member_reads.insert(class);
        }
        Some(uses)
    }
}

/// Keep bindings shared by successive visits to a recursive class. A type
/// can keep its declaration while an argument inside it changes, as in
/// `Wrapper#(C#(N))`. Each revisit can only forget more of the prior type.
fn common_bindings(
    previous: &[(SymbolId, ClassArgument)],
    next: &[(SymbolId, ClassArgument)],
) -> ClassBindings {
    let mut common: ClassBindings = previous
        .iter()
        .map(|(id, before)| {
            let after = next
                .iter()
                .find(|(other, _)| other == id)
                .map(|(_, arg)| arg);
            let common = match (before, after) {
                (_, Some(after)) if before == after => before.clone(),
                (ClassArgument::Type(a), Some(ClassArgument::Type(b)))
                    if a.name == b.name && a.shape == b.shape =>
                {
                    ClassArgument::Type(TypeRef {
                        name: a.name.clone(),
                        shape: a.shape.clone(),
                        arguments: common_bindings(&a.arguments, &b.arguments),
                    })
                }
                _ => ClassArgument::Type(TypeRef::unknown()),
            };
            (*id, common)
        })
        .collect();
    // A missing binding on either path cannot select a declaration default
    // on behalf of both paths.
    for (id, _) in next {
        if !previous.iter().any(|(other, _)| other == id) {
            common.push((*id, ClassArgument::Type(TypeRef::unknown())));
        }
    }
    common
}

/// Relation between specialization arguments (§8.25.1). Across a parameter
/// list one known difference decides, otherwise an unresolved argument keeps
/// the comparison open.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum TypeRelation {
    Same,
    Unresolved,
    Different,
}

impl TypeRelation {
    fn from_equal(equal: bool) -> Self {
        if equal {
            Self::Same
        } else {
            Self::Different
        }
    }
}

/// The packed dimensions of a type already evaluated by elaboration.
fn resolved_packed_dimensions(mut ty: &DataType) -> Vec<PackedDimension> {
    let mut ranges = Vec::new();
    while let DataType::PackedArray(array) = ty {
        ranges.extend_from_slice(&array.dims);
        ty = &array.element;
    }
    ranges.extend_from_slice(ty.packed_dims());
    ranges
        .into_iter()
        .rev()
        .map(PackedDimension::Known)
        .collect()
}

impl TypeRef {
    fn resolved(ty: DataType) -> Self {
        let mut unpacked = Vec::new();
        let mut element = &ty;
        while let DataType::Array(array) = element {
            unpacked.extend(array.dims.iter().cloned().map(UnpackedDimension::from));
            element = &array.element;
        }
        unpacked.reverse();
        Self {
            shape: ArrayShape {
                packed: resolved_packed_dimensions(element),
                unpacked,
            },
            name: TypeName::Resolved(Box::new(ty)),
            arguments: Vec::new(),
        }
    }
}

impl From<ArrayDimension> for UnpackedDimension {
    fn from(dimension: ArrayDimension) -> Self {
        match dimension {
            ArrayDimension::Associative(key) => Self::IndexType(TypeRef::resolved(*key)),
            other => Self::Evaluated(other),
        }
    }
}

/// Whether two elaborated sites agree on a parameter. Class value arguments
/// distinguish specializations (§8.25). An inline aggregate can capture the
/// surrounding genvar without changing the declaration it names (§27.4).
fn same_given(left: &ClassArgument, right: &ClassArgument) -> bool {
    match (left, right) {
        (ClassArgument::Type(left), ClassArgument::Type(right)) => {
            type_named(left) == type_named(right)
        }
        _ => left == right,
    }
}

/// Drop ambient constants captured by inline types, including nested type actuals.
fn type_named(reference: &TypeRef) -> TypeRef {
    fn without(named: &TypeRef, depth: usize) -> TypeRef {
        if depth > 32 {
            return named.clone();
        }
        let mut named = named.clone();
        if matches!(named.name, TypeName::Inline { .. }) {
            named
                .arguments
                .retain(|(_, argument)| !matches!(argument, ClassArgument::Constant(_)));
        }
        for (_, argument) in &mut named.arguments {
            if let ClassArgument::Type(inner) = argument {
                *inner = without(inner, depth + 1);
            }
        }
        named
    }
    without(reference, 0)
}

/// Declarations whose types select a member, starting at the first handle's qualifier.
#[derive(Clone, Default, PartialEq)]
pub(super) struct HandlePath {
    pub(super) handles: Vec<SymbolId>,
    pub(super) arguments: ClassBindings,
}

/// Arguments written on a type qualifier, with the scope of their actuals.
struct TypeArgumentScope<'a> {
    bindings: &'a [(SymbolId, ClassArgument)],
    outer: Option<&'a Self>,
}

pub(super) enum MemberPrefix {
    Class(ElementId, ClassBindings),
    Handles(HandlePath),
}

pub(in crate::names) struct ScopedMember {
    pub(super) range: TextRange,
    pub(super) receiver: ElementId,
    pub(super) qualifier: MemberPrefix,
    pub(super) visibility: Option<&'static str>,
    pub(super) symbol: SymbolId,
    pub(super) path: String,
}

/// A member read through a value whose declared type a type parameter of a
/// generic class enclosing the read gives (IEEE 1800 §8.25). Which class has
/// the member, and which classes may read it, is known once the
/// specializations of that class the design uses are.
pub(in crate::names) struct DependentMember {
    pub(super) range: TextRange,
    pub(super) scope: ScopeId,
    pub(super) file: FileId,
    /// The member's name.
    pub(super) node: SyntaxNode,
    /// The value it is read through.
    pub(super) handle: SymbolId,
    /// A cast uses the named type itself in each specialization.
    pub(super) cast_type: Option<TypeRef>,
    pub(super) qualifier: Option<HandlePath>,
    pub(super) name: String,
    pub(super) owner: String,
    pub(super) what: String,
    pub(super) call: bool,
    /// The selects written on the receiver before the member.
    pub(super) selects: super::ReceiverSelects,
    /// Named arguments must bind to the method selected by each specialization.
    pub(super) arguments: Option<SyntaxNode>,
    /// Selections after this member, to read against each concrete target.
    pub(super) tail: Option<ResultTail>,
    pub(super) text: String,
    /// The type parameters the declared type is read through.
    pub(super) parameters: Vec<SymbolId>,
    /// A name of an inline constraint read as a member of the object before
    /// the scope of the call is searched (§18.7): the whole path and its
    /// use, to read there where the class of a specialization has no member
    /// of the name. `None` for any other member.
    pub(super) constraint: Option<(SyntaxNode, super::PathUse)>,
}

pub(super) struct ConstructorTarget {
    pub(super) declared: SymbolId,
    pub(super) bindings: ClassBindings,
    /// Scope whose used specializations supply the implicit class parameters.
    pub(super) reader: ScopeId,
}

/// A `new` whose constructed class or access to its constructor depends
/// on a class specialization (IEEE 1800 §8.7, §8.18, §8.25).
pub(in crate::names) struct DependentNew {
    pub(super) range: TextRange,
    pub(super) scope: ScopeId,
    pub(super) file: FileId,
    pub(super) allocated: SyntaxNode,
    pub(super) targets: Vec<ConstructorTarget>,
    pub(super) text: String,
}

/// A path that names a type parameter that a specialization or an
/// instantiation gives its type, `T::new` and `T::P` (IEEE 1800 §8.25,
/// §6.20.3), or names it after the receiver class, `Box::T::new` in `Box`
/// (§8.25.1). Which class the names after `::` are read in is known once
/// the specializations used by the design are.
#[derive(Clone)]
pub(in crate::names) struct DependentScope {
    /// The name of the type parameter.
    pub(super) range: TextRange,
    /// The segment to resume from once its type is known.
    pub(super) start: usize,
    pub(super) scope: ScopeId,
    pub(super) file: FileId,
    pub(super) node: SyntaxNode,
    pub(super) parsed: super::Path,
    pub(super) usage: super::PathUse,
    /// The parameter itself or the first class qualifier with forwarded arguments.
    pub(super) prefix: SymbolId,
    /// The typedef of the parameter the path names before `::`, when it
    /// does not name the parameter itself (§6.18).
    pub(super) alias: Option<SymbolId>,
    pub(super) bindings: ClassBindings,
    pub(super) text: String,
    /// The argument list of a call, whose named arguments name the formals
    /// of the method each specialization selects.
    pub(super) arguments: Option<SyntaxNode>,
    /// The members read after the value a call returns, `T::make().x`, read
    /// once the method each specialization selects is known.
    pub(super) tail: Option<ResultTail>,
    /// The path names an aggregate field's declared type (§7.2, §7.3).
    pub(super) field_type: bool,
    /// The instances of the element the path is read in, when the
    /// instantiation of a `bind` directive that names target instances
    /// writes it: the path is read in those alone (§23.11).
    pub(super) sites: Option<Vec<InstanceId>>,
}

/// An `extends` clause of the class `element` that names the type parameter
/// `parameter` of the header of that class, `extends T` (IEEE 1800 §8.25,
/// §8.13). Whether what a specialization gives the parameter is a class is
/// known once the specializations of the class the design uses are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::names) struct DependentBase {
    pub(super) element: ElementId,
    /// The type parameter the clause names.
    pub(super) parameter: SymbolId,
    pub(super) file: FileId,
    /// The name of the parameter in the clause, where a report is made.
    pub(super) range: TextRange,
}

impl Builder {
    pub(super) fn in_generic_class(&self, scope: ScopeId) -> bool {
        self.lexical_classes(scope)
            .any(|class| !self.class_parameters(class).is_empty())
    }

    /// Whether `scope` is written in a class, a method of one or a class
    /// nested in one: a generic base class included, a module excluded.
    pub(super) fn in_class(&self, scope: ScopeId) -> bool {
        self.lexical_classes(scope).next().is_some()
    }

    fn lexical_classes(&self, scope: ScopeId) -> impl Iterator<Item = ElementId> + '_ {
        std::iter::successors(Some(scope), |&id| self.scopes[id].parent)
            .filter(|&id| self.scopes[id].kind == super::ScopeKind::Class)
            .filter_map(|id| self.scopes[id].element)
    }

    pub(super) fn check_specialized_receivers(&mut self, interface_checks: &mut InterfaceChecks) {
        let members = std::mem::take(&mut self.scoped_members);
        let check_interfaces = !interface_checks.conditional.is_empty();
        if members.is_empty()
            && self.dependent_members.is_empty()
            && self.dependent_news.is_empty()
            && self.dependent_scopes.is_empty()
            && self.dependent_bases.is_empty()
            && !check_interfaces
        {
            return;
        }
        let mut discovered = self.receiver_specializations();
        let interface_limits: BTreeSet<_> = discovered
            .after_limit
            .iter()
            .filter(|(_, uses)| check_interfaces && self.has_unfinished_interface_check(uses))
            .map(|(&class, _)| class)
            .collect();
        for (at, member) in members {
            let mismatched = if !self.in_generic_class(self.elements[member.receiver].scope) {
                self.concrete_class_bindings(member.receiver)
                    .any(|(_, args)| self.selects_other(&member, &args))
            } else {
                discovered
                    .for_member_check(member.receiver)
                    .is_some_and(|uses| uses.iter().any(|args| self.selects_other(&member, args)))
            };
            if mismatched {
                discovered.after_limit.remove(&member.receiver);
                self.report_other_specialization(at, member);
            }
        }
        self.check_dependent_uses(&mut discovered);
        self.check_dependent_bases(&mut discovered);
        let member_limits: BTreeSet<_> = discovered
            .after_limit
            .iter()
            .filter(|(_, uses)| {
                uses.keys()
                    .any(|class| discovered.member_reads.contains(class))
            })
            .map(|(&class, _)| class)
            .collect();
        if check_interfaces {
            self.check_used_interface_names(&discovered.uses, interface_checks);
        }
        for &class in member_limits.union(&interface_limits) {
            let check = if member_limits.contains(&class) {
                "member access"
            } else {
                "inherited interface names"
            };
            let declaration = &self.elements[class];
            let limit = if discovered.growing.contains(&class) {
                format!("give type arguments that grow past {MAX_RECURSIVE_TYPE_ARGUMENTS} types")
            } else {
                format!("exceed {MAX_RECURSIVE_SPECIALIZATIONS} distinct specializations")
            };
            self.error(
                declaration.file,
                declaration.node.text_range(),
                format!(
                    "cannot finish checking {check} in class `{}`: recursive class references {limit}",
                    declaration.name
                ),
            );
        }
    }

    /// Whether `member` is selected in a specialization other than the one
    /// of the object it is read from.
    fn selects_other(&self, member: &ScopedMember, object: &[(SymbolId, ClassArgument)]) -> bool {
        let owner = self.scopes[self.symbols[member.symbol].scope]
            .element
            .unwrap();
        self.selected_specialization(&member.qualifier, object)
            .is_some_and(|requested| self.different_specializations(owner, object, &requested))
    }

    fn report_other_specialization(&mut self, at: Use, member: ScopedMember) {
        let owner = self.scopes[self.symbols[member.symbol].scope]
            .element
            .unwrap();
        let name = &self.symbols[member.symbol].name;
        let class = &self.elements[owner].name;
        let path = member.path;
        let message = match member.visibility {
            Some(visibility) => format!(
                "`{name}` is `{visibility}` in the class `{class}`, and this access selects a different specialization ({path})"
            ),
            None => format!(
                "the implicit object belongs to a different specialization of class `{class}` than the one selected for `{name}` ({path})"
            ),
        };
        self.error(at.file, member.range, message);
    }

    /// The type parameters declared or inherited by the classes enclosing
    /// `scope`, or declared by the instantiated element enclosing it, that
    /// decide what members a value of the type `reference` has: a type
    /// parameter that `bindings` gives no type, possibly reached through
    /// a typedef or another parameter's default (IEEE 1800 §6.20.3, §8.25).
    /// A class has the same members in each specialization.
    pub(super) fn type_parameters_read(
        &self,
        reference: &TypeRef,
        bindings: &[(SymbolId, ClassArgument)],
        scope: ScopeId,
    ) -> Vec<SymbolId> {
        self.type_parameter_read(reference, bindings, None, scope, 0)
            .into_iter()
            .collect()
    }

    fn type_parameter_read(
        &self,
        reference: &TypeRef,
        bindings: &[(SymbolId, ClassArgument)],
        qualifier: Option<&TypeArgumentScope<'_>>,
        scope: ScopeId,
        depth: usize,
    ) -> Option<SymbolId> {
        if depth > 32 {
            return None;
        }
        let named = reference.symbol()?;
        let written = TypeArgumentScope {
            bindings: &reference.arguments,
            outer: qualifier,
        };
        let qualifier = (!written.bindings.is_empty())
            .then_some(&written)
            .or(qualifier);
        match &self.symbols[named].kind {
            SymbolKind::TypeParam { .. } => {
                // Defaults see the arguments on the qualifier. An explicit
                // actual is read outside that qualifier, so Box#(T)::V
                // (V=T) can forward the lexical T even inside Box.
                for written in std::iter::successors(qualifier, |args| args.outer) {
                    if let Some((_, arg)) = written.bindings.iter().find(|(id, _)| *id == named) {
                        return self.type_parameter_read(
                            arg.as_type()?,
                            bindings,
                            written.outer,
                            scope,
                            depth + 1,
                        );
                    }
                }
                if bindings.iter().any(|(parameter, _)| *parameter == named) {
                    return None;
                }
                let declared = &self.scopes[self.symbols[named].scope];
                let enclosing = match declared.kind {
                    ScopeKind::Class => declared.element.is_some_and(|owner| {
                        self.lexical_classes(scope)
                            .any(|class| self.derives_from(class, owner))
                    }),
                    // The body of a module, an interface or a program is
                    // elaborated in each of its instantiations, with the
                    // arguments its own instantiation gives (§23.3.2.1).
                    _ => declared.element.is_some_and(|element| {
                        self.modules_with_type_parameters.contains(&element)
                            && self.written_within(scope, self.symbols[named].scope)
                    }),
                };
                if enclosing {
                    return Some(named);
                }
            }
            SymbolKind::Typedef { .. } => {}
            _ => return None,
        }
        let declared = self.named_types.get(&named)?;
        self.type_parameter_read(declared, bindings, qualifier, scope, depth + 1)
    }

    /// Whether `scope` is `within` or a scope nested in it.
    fn written_within(&self, scope: ScopeId, within: ScopeId) -> bool {
        std::iter::successors(Some(scope), |&id| self.scopes[id].parent).any(|id| id == within)
    }

    /// A non-generic class already selects its bases, even without a handle.
    /// Its base arguments can depend on the surrounding module instance.
    fn concrete_class_bindings(
        &self,
        class: ElementId,
    ) -> impl Iterator<Item = (Option<InstanceId>, ClassBindings)> + '_ {
        self.instance_parameter_bindings(self.elements[class].scope)
            .into_iter()
            .map(move |(site, enclosing)| {
                (site, self.specialization_bindings(class, &[], &enclosing))
            })
    }

    /// The specializations in which to read the body at `scope`. A generic
    /// class waits for its callers. A concrete class has its own bindings.
    /// The body of a module, an interface or a program having a type
    /// parameter is elaborated in each of its instantiations (IEEE 1800
    /// §6.20.3, §23.3.2.1).
    fn used_specializations(
        &self,
        scope: ScopeId,
        found: &mut ReceiverSpecializations,
        mut read: impl FnMut(Option<InstanceId>, &ClassBindings),
    ) {
        if !self.in_generic_class(scope) {
            if let Some(class) = self.lexical_classes(scope).next() {
                for (site, bindings) in self.concrete_class_bindings(class) {
                    read(site, &bindings);
                }
                return;
            }
            if self
                .element_of(scope)
                .is_some_and(|element| self.modules_with_type_parameters.contains(&element))
            {
                for (site, bindings) in self.instance_parameter_bindings(scope) {
                    read(site, &bindings);
                }
                return;
            }
        }
        // A nested class can be read in an enclosing specialization without
        // a handle of its own. Apply each intervening extends clause from
        // the outside in, where its type arguments are bound.
        let mut derived = Vec::new();
        for class in self.lexical_classes(scope) {
            if let Some(uses) = found.for_member_check(class) {
                for bindings in uses {
                    if derived.is_empty() {
                        read(None, bindings);
                    } else {
                        let mut bindings = bindings.clone();
                        for &inner in derived.iter().rev() {
                            self.bind_class_bases(
                                inner,
                                &mut bindings,
                                0,
                                true,
                                Substitution::Concrete,
                            );
                        }
                        read(None, &bindings);
                    }
                }
                return;
            }
            if self.elements[class].base.is_some() {
                derived.push(class);
            }
        }
    }

    /// Read each member whose type a type parameter gives, and each `new`
    /// constructing one, in every specialization of the generic class it is
    /// written in that the design uses. A specialization whose type lacks
    /// the member or hides it is reported, once for each distinct report; a
    /// class no specialization of which is used is not read.
    fn check_dependent_uses(&mut self, found: &mut ReceiverSpecializations) {
        let mut targets = BTreeMap::new();
        for (at, member) in std::mem::take(&mut self.dependent_members) {
            let mut reported = BTreeSet::new();
            let mut target = None;
            let mut sites = Vec::new();
            let mut callees = Callees::default();
            let mut receivers = Vec::new();
            let mut classes = Vec::new();
            // What each specialization read: the instance, the target and
            // the problem, in the order of the instance tree.
            let mut reads = Vec::new();
            self.used_specializations(member.scope, found, |instance, enclosing| {
                let (value, bindings, problem, class) =
                    self.dependent_member_resolution(&member, enclosing);
                let resolved = value.as_ref().and_then(super::result_target);
                let site = instance.map(|instance| Site {
                    instance,
                    target: resolved,
                    descended: None,
                });
                if let Some(super::Cursor::Member(symbol)) = value {
                    callees.add(symbol, instance);
                }
                // The arguments of a `randomize` held at a type parameter
                // name variables of the class each specialization gives it
                // (§18.11).
                if member.name == "randomize" {
                    classes.extend(class);
                }
                if member.tail.is_some() {
                    receivers.push(ResultReceiver {
                        value,
                        bindings,
                        site,
                        enclosing: Some(enclosing.clone()),
                        previous: Some(super::Segment {
                            text: identifier_key(member.node.text()).to_owned(),
                            node: member.node.clone(),
                            system: false,
                            keyword: None,
                            selects: Vec::new(),
                            assignment: None,
                        }),
                        ..ResultReceiver::default()
                    });
                }
                reads.push((instance, resolved, problem));
            });
            // A name of an inline constraint that the class of the object
            // lacks in a specialization is read where the call is written
            // (§18.7), as it is at once where the class is known there.
            let lacks = |read: &(Option<InstanceId>, Option<Target>, Option<String>)| {
                read.1.is_none() && read.2.is_some()
            };
            let fallen = member
                .constraint
                .as_ref()
                .filter(|_| reads.iter().any(lacks))
                .map(|(node, usage)| {
                    let parsed = path::parse(node);
                    self.resolve_parsed(member.scope, member.file, node, &parsed, *usage, None)
                });
            let all_fallen = fallen.is_some() && reads.iter().all(lacks);
            for (instance, resolved, problem) in reads {
                let (resolved, problem) = match (&fallen, resolved, problem) {
                    (Some(fallback), None, Some(_)) => (fallback.target, None),
                    (_, resolved, problem) => (resolved, problem),
                };
                sites.extend(instance.map(|instance| Site {
                    instance,
                    target: resolved,
                    descended: None,
                }));
                target = target.or(resolved);
                if let Some(problem) = problem {
                    reported.insert(problem);
                }
            }
            let instance_sites = sites.first().copied().map(|first| {
                target = first.target;
                super::compact_lexical_sites(&mut sites, target);
                sites
            });
            targets.insert(at, (target, instance_sites));
            if all_fallen {
                // The whole path is read where the call is written, so its
                // last name denotes what that read found.
                let names: Vec<SyntaxNode> = member
                    .constraint
                    .as_ref()
                    .map(|(node, _)| node.child_nodes(PATH_NAME).collect())
                    .unwrap_or_default();
                if let Some(last) = names.len().checked_sub(1).filter(|&last| last > 0) {
                    targets.insert(Use::at(member.file, &names[last]), (target, None));
                }
            }
            for problem in reported {
                self.error(member.file, member.range, problem);
            }
            if let Some(arguments) = &member.arguments {
                if member.name == "randomize" {
                    let text = format!("{}{}", member.text, super::compact(arguments));
                    for class in classes {
                        self.object_randomize_arguments(
                            member.scope,
                            member.file,
                            arguments,
                            class,
                            &text,
                            true,
                        );
                    }
                }
                self.named_arguments(member.scope, member.file, arguments, &callees);
            }
            // Nothing follows the held member where every specialization
            // read the path where the call is written instead.
            let predicate = member
                .tail
                .as_ref()
                .filter(|_| all_fallen)
                .and_then(|tail| tail.steps.last())
                .and_then(|step| step.filter.clone());
            let tail = member.tail.filter(|_| !all_fallen);
            if let Some(predicate) = predicate {
                // An array method whose path is read there keeps its
                // predicate, which the read after the member held there
                // walks in each specialization.
                let after = member
                    .constraint
                    .as_ref()
                    .and_then(|(node, _)| node.child_nodes(PATH_NAME).last())
                    .map(|last| Use::at(member.file, &last))
                    .and_then(|last| self.held_ending_at(&last))
                    .and_then(|at| self.dependent_members.get_mut(&at))
                    .and_then(|member| member.tail.as_mut())
                    .and_then(|tail| tail.steps.last_mut());
                if let Some(step) = after {
                    step.filter = Some(predicate);
                }
            }
            if let Some(tail) = tail {
                // The names a dotted path holds are read after the member
                // in each specialization; the path is the one reference the
                // ordinary walk recorded, so it resolves to what its last
                // name denotes in the first of them that resolves. A chain
                // that follows the path is read on from there, as a chain
                // after a call is.
                let dotted = tail.dotted.min(tail.steps.len());
                let (path, chain): (Option<ResultTail>, Option<ResultTail>) = if dotted == 0 {
                    (None, Some(tail))
                } else if dotted == tail.steps.len() {
                    (Some(tail), None)
                } else {
                    let (path, chain) = tail.steps.split_at(dotted);
                    (
                        Some(ResultTail {
                            text: tail.text.clone(),
                            steps: path.to_vec(),
                            path_node: None,
                            dotted,
                        }),
                        Some(ResultTail {
                            text: tail.text,
                            steps: chain.to_vec(),
                            path_node: None,
                            dotted: 0,
                        }),
                    )
                };
                let before = self.diagnostics.len();
                let receivers = match path {
                    Some(path) => {
                        let last = path
                            .steps
                            .last()
                            .map(|step| Use::at(member.file, &step.segment.node));
                        let (resolved, receivers) =
                            self.read_result_steps(member.scope, member.file, receivers, path);
                        if let Some(last) = last {
                            let sites = receivers
                                .iter()
                                .filter_map(|receiver| receiver.site)
                                .collect();
                            targets.insert(last, (resolved, Some(sites)));
                            // A `new` assigned through the path constructs
                            // the class the type of its last name names in
                            // each specialization (§8.7).
                            let seen = self.member_bindings.entry(last).or_default();
                            for receiver in &receivers {
                                if let Some(Cursor::Member(symbol)) = receiver.value {
                                    let target = (symbol, receiver.bindings.clone());
                                    if !seen.contains(&target) {
                                        seen.push(target);
                                    }
                                }
                            }
                            for receiver in &receivers {
                                if let (Some(Cursor::Member(symbol)), Some(site)) =
                                    (&receiver.value, receiver.site)
                                {
                                    self.bind_in_instance(
                                        last,
                                        site.instance,
                                        *symbol,
                                        &receiver.bindings,
                                    );
                                }
                            }
                        }
                        receivers
                    }
                    None => receivers,
                };
                if let Some(chain) = chain {
                    self.read_result_steps(member.scope, member.file, receivers, chain);
                }
                // Each specialization the names of the path are read in
                // reports the same member it lacks: the report is made once.
                if dotted > 0 {
                    let mut seen: Vec<crate::names::Diagnostic> = Vec::new();
                    let reported: Vec<_> = self.diagnostics.drain(before..).collect();
                    self.diagnostics
                        .extend(reported.into_iter().filter(|diagnostic| {
                            let first = !seen.contains(diagnostic);
                            if first {
                                seen.push(diagnostic.clone());
                            }
                            first
                        }));
                }
            }
        }
        // A `new` assigned through a held path is read once that path
        // names a declaration in each specialization.
        for (scope, file, context) in std::mem::take(&mut self.held_news) {
            self.check_new(scope, file, &context);
        }
        if !targets.is_empty() {
            for reference in &mut self.references {
                // A member read after a call, `make().x`, is its own reference.
                let last = match reference.node.kind() {
                    PATH_EXPR => reference.node.child_nodes(PATH_NAME).last(),
                    PATH_NAME => Some(reference.node.clone()),
                    _ => continue,
                };
                if let Some((target, sites)) =
                    last.and_then(|last| targets.get(&Use::at(reference.file, &last)))
                {
                    reference.target = *target;
                    if let Some(sites) = sites {
                        reference.instance = sites.first().and_then(|site| site.descended);
                        reference.sites.clone_from(sites);
                    }
                }
            }
        }
        for new in std::mem::take(&mut self.dependent_news).into_values() {
            let mut reported = BTreeSet::new();
            for target in &new.targets {
                self.used_specializations(target.reader, found, |_, enclosing| {
                    if let Some(problem) = self.dependent_new_problem(&new, target, enclosing) {
                        reported.insert(problem);
                    }
                });
            }
            for problem in reported {
                self.error(new.file, new.range, problem);
            }
        }
        self.check_dependent_scopes(found);
        // A name of an inline constraint read where the call is written can
        // hold a member there in turn (§8.25), which is read the same way.
        if !self.dependent_members.is_empty() {
            self.check_dependent_uses(found);
        }
    }

    /// Whether the type parameter `symbol` is declared where nothing gives
    /// it another type, in a package or at the compilation unit, which are
    /// instantiated nowhere (§6.20.1, A.1.1): a path held at it is read
    /// from the default it declares.
    fn keeps_its_default(&self, symbol: SymbolId) -> bool {
        let scope = self.symbols[symbol].scope;
        scope == self.unit
            || self.scopes[scope]
                .element
                .is_some_and(|element| self.elements[element].kind == ElementKind::Package)
    }

    /// Read each path held at a type parameter in every specialization of
    /// the generic class, or instantiation of the element, it is written in
    /// that the design uses: from the class the parameter is given there
    /// (§8.25, §6.20.3), as the path is read from a class named by its
    /// name. A report is made once for each distinct diagnostic, as the
    /// specializations that give the same class say the same; a type that
    /// is no scope is reported at the parameter. A path the instantiation of
    /// a `bind` directive writes for the target instances it names is read
    /// in those instances alone (§23.11). The path an override gives a type
    /// parameter of an instantiation is checked to name a type there, and
    /// what is not a type is no target of it. A generic class's path keeps
    /// the first successful target. A module's path keeps the first
    /// instance's target and records each site when targets differ. A path
    /// one `bind` directive writes for target instances of several
    /// definitions is read for each of them, against the type parameter of
    /// that definition in its own instances: the reference in the scope of
    /// each has what the path names there, and what two of them report
    /// alike is said once.
    fn check_dependent_scopes(&mut self, found: &mut ReceiverSpecializations) {
        let mut targets = HashMap::new();
        // What the scopes read before this one reported of the path written
        // at the same place.
        let mut written = None;
        let mut said: Vec<crate::names::Diagnostic> = Vec::new();
        for ((path, read_in), held) in std::mem::take(&mut self.dependent_scopes) {
            if written.replace(path) != Some(path) {
                said.clear();
            }
            let first = self.diagnostics.len();
            let mut reported: Vec<crate::names::Diagnostic> = Vec::new();
            let mut target = None;
            let mut sites = Vec::new();
            let mut readings = Vec::new();
            self.used_specializations(held.scope, found, |instance, enclosing| {
                readings.push((instance, enclosing.clone()));
            });
            // The instantiation of a directive that names target instances
            // is in no other instance of the element (§23.11): what another
            // instantiation gives the parameter is not read.
            if let Some(bound) = &held.sites {
                readings.retain(|(instance, _)| {
                    instance.is_some_and(|instance| bound.contains(&instance))
                });
            }
            // A package and the compilation unit have no instance or
            // specialization, and a type parameter declared in one cannot
            // be overridden (§6.20.1): read its default.
            let prefix_symbol = &self.symbols[held.prefix];
            if readings.is_empty()
                && matches!(prefix_symbol.kind, SymbolKind::TypeParam { .. })
                && self.keeps_its_default(held.prefix)
            {
                readings.push((None, ClassBindings::new()));
            }
            // The dimensions an override writes around this path and what
            // the parameter assignments on its names give, when it is the
            // type the override gives a type parameter of an instantiation
            // (§6.20.3).
            let type_actual = self
                .module_type_actuals
                .iter()
                .find_map(|((_, scope), actual)| match actual {
                    TypeActual::Held {
                        path: held,
                        shape,
                        assignments,
                    } if *scope == read_in && super::source_loc(held.file, &held.node) == path => {
                        Some((shape.clone(), assignments.clone()))
                    }
                    _ => None,
                });
            let requires_type = type_actual.is_some() || held.field_type;
            let mut callees = Callees::default();
            let mut receivers = Vec::new();
            let prefix = TypeRef {
                shape: Default::default(),
                name: TypeName::Symbol(held.prefix),
                arguments: held.bindings.clone(),
            };
            for (instance, enclosing) in &readings {
                let before = self.diagnostics.len();
                // Type substitution retains the dimensions on typedefs.
                // The scope of an array's element cannot qualify the path.
                let actual = self.substituted(&prefix, enclosing, 0);
                let array = !actual.shape.unpacked.is_empty() || !actual.shape.packed.is_empty();
                let scope = (!array).then(|| self.denoted(&actual, &[])).flatten();
                let (resolved, descended) = if let Some((members, bindings)) = scope {
                    let cursor = super::Cursor::Scope(members, None);
                    let resolved = self.follow_from(
                        held.start + 1,
                        (cursor, None),
                        &held.parsed,
                        &held.node,
                        held.file,
                        &held.text,
                        held.usage,
                        super::ReadIn {
                            scope: held.scope,
                            sites: instance.as_slice(),
                            iterations: &[],
                            trace: None,
                        },
                        bindings,
                        Some(enclosing),
                    );
                    // Members selected through the parameter are checked
                    // here, where both specializations are known.
                    for (at, member) in std::mem::take(&mut self.scoped_members) {
                        if self.selects_other(&member, enclosing) {
                            self.report_other_specialization(at, member);
                        }
                    }
                    for mut receiver in self.module_result_receivers(resolved.calls, held.scope) {
                        if let Some(Cursor::Member(symbol)) = receiver.value {
                            callees.add(symbol, *instance);
                        }
                        receiver.enclosing = Some(enclosing.clone());
                        if self.in_generic_class(held.scope) {
                            receiver.qualifier.get_or_insert_with(HandlePath::default);
                        }
                        receiver.site = instance.map(|instance| Site {
                            instance,
                            target: resolved.target,
                            descended: resolved.instance,
                        });
                        receivers.push(receiver);
                    }
                    // An override or field type can resolve to a different
                    // declaration in each target. Preserve any diagnostic
                    // from the path lookup itself.
                    let mut named = resolved.target;
                    if requires_type {
                        if self.diagnostics.len() == before {
                            self.check_held_type(
                                &held,
                                named,
                                &resolved.scope_arguments,
                                type_actual.as_ref(),
                                enclosing,
                            );
                        }
                        named = named.filter(|&target| self.require_type(target).is_ok());
                    }
                    (named, resolved.instance)
                } else {
                    if let Some(message) =
                        self.not_a_scope(held.prefix, held.alias, &actual, &held.text)
                    {
                        self.error(held.file, held.range, message);
                    }
                    (None, None)
                };
                target = target.or(resolved);
                sites.extend(instance.map(|instance| Site {
                    instance,
                    target: resolved,
                    descended,
                }));
                // Each specialization that reads the path says the same of a
                // class it shares with another: the report is made once.
                for diagnostic in self.diagnostics.drain(before..) {
                    if !reported.contains(&diagnostic) {
                        reported.push(diagnostic);
                    }
                }
            }
            self.diagnostics.append(&mut reported);
            // What the call writes is one reference each, however many
            // specializations read it.
            if let Some(arguments) = &held.arguments {
                self.held_named_arguments(held.scope, held.file, arguments, &callees);
            }
            if let Some(tail) = held.tail {
                self.read_result_steps(held.scope, held.file, receivers, tail);
            }
            let instance = sites.first().copied().and_then(|first| {
                target = first.target;
                super::compact_lexical_sites(&mut sites, target);
                first.descended
            });
            // Publish the specialized type even when the declaration walk
            // already recorded a reference for its syntax node.
            let publish = requires_type || !self.typed.contains(&held.node);
            if publish {
                targets.insert((path, read_in), (held.node, target, instance, sites));
            }
            // One directive read in the scopes of several definitions says
            // the same of its path once, as where its instantiation is read
            // (§23.11): what an earlier scope reported is not said again.
            let earlier = said.len();
            for diagnostic in self.diagnostics.split_off(first) {
                if !said[..earlier].contains(&diagnostic) {
                    said.push(diagnostic.clone());
                    self.diagnostics.push(diagnostic);
                }
            }
        }
        if !targets.is_empty() {
            for reference in &mut self.references {
                let at = (
                    super::source_loc(reference.file, &reference.node),
                    reference.scope,
                );
                if let Some((node, target, instance, sites)) = targets.get(&at) {
                    if &reference.node == node {
                        reference.target = *target;
                        reference.instance = *instance;
                        reference.sites.clone_from(sites);
                    }
                }
            }
        }
    }

    /// Read each `extends` clause that names a type parameter of the header
    /// of its own class, `extends T`, in every specialization of the generic
    /// class that the design uses: the clause takes a class type (§8.13,
    /// §8.26.2, A.1.2). A specialization that gives the parameter an
    /// interface class or a non-class type, including an array of class
    /// handles (§7.4), is reported at the parameter. Each distinct
    /// diagnostic is reported once. Unused specializations are not checked.
    fn check_dependent_bases(&mut self, found: &mut ReceiverSpecializations) {
        for base in std::mem::take(&mut self.dependent_bases) {
            let mut readings = Vec::new();
            self.used_specializations(self.elements[base.element].scope, found, |_, enclosing| {
                readings.push(enclosing.clone());
            });
            let mut said = Vec::new();
            for enclosing in &readings {
                let given = TypeRef {
                    shape: Default::default(),
                    name: TypeName::Symbol(base.parameter),
                    arguments: Vec::new(),
                };
                let actual = self.substituted(&given, enclosing, 0);
                let Some(problem) = self.invalid_specialized_base(base.parameter, &actual) else {
                    continue;
                };
                if !said.contains(&problem) {
                    said.push(problem.clone());
                    self.error(base.file, base.range, problem);
                }
            }
        }
    }

    /// Diagnose `extends T` when the specialization gives `T` a type that
    /// cannot be extended (IEEE 1800 §8.13, §8.26.2). Return `None` for
    /// a legal base or a type that is still unresolved.
    fn invalid_specialized_base(&self, parameter: SymbolId, actual: &TypeRef) -> Option<String> {
        let name = &self.symbols[parameter].name;
        let given = if !actual.shape.unpacked.is_empty() || !actual.shape.packed.is_empty() {
            "an array type".to_owned()
        } else {
            if let Some(class) = self
                .denoted(actual, &[])
                .and_then(|(scope, _)| self.scopes[scope].element)
                .map(|id| &self.elements[id])
                .filter(|element| element.kind == ElementKind::Class)
            {
                return class.interface_class.then(|| format!(
                    "`{name}` is given interface class `{}`, which a class or virtual class cannot extend (§8.26.2)",
                    class.name
                ));
            }
            match &actual.name {
                TypeName::Symbol(given)
                    if matches!(self.symbols[*given].kind, SymbolKind::TypeParam { .. }) =>
                {
                    return None;
                }
                TypeName::Resolved(ty) if matches!(**ty, DataType::Named(_) | DataType::Error) => {
                    return None;
                }
                _ => format!("`{}`", self.spelled_type(actual)?),
            }
        };
        Some(format!(
            "`{name}` is given {given}, which is not a class and cannot be extended"
        ))
    }

    /// A field declaration (§7.2, §7.3) or a type override (§6.20.3) must
    /// name a type in each specialization. For the override itself, also
    /// check that the plan can supply the type with its written dimensions.
    fn check_held_type(
        &mut self,
        held: &DependentScope,
        target: Option<Target>,
        scope_arguments: &ClassBindings,
        type_actual: Option<&(ArrayShape, HeldAssignments)>,
        enclosing: &ClassBindings,
    ) {
        let Some(target) = target else {
            return;
        };
        let last = held.parsed.segments.last();
        let range = last.map_or(held.range, |segment| segment.node.text_range());
        if let Err(what) = self.require_type(target) {
            self.error(
                held.file,
                range,
                format!("`{}` is {what}, not a type", held.text),
            );
            return;
        }
        let Some((shape, assignments)) = type_actual else {
            return;
        };
        // The ordinary walk has already read the argument names in the
        // caller. Check them against this class's formals, retaining only
        // diagnostics that the lexical read could not give.
        let typed = self.typed.len();
        let references = self.references.len();
        let reported = self.diagnostics.len();
        let read = self.argument_type(
            held.scope,
            held.file,
            &held.node,
            last.and_then(|name| name.assignment.as_ref()),
            target,
            scope_arguments.clone(),
        );
        self.typed.truncate(typed);
        self.references.truncate(references);
        for diagnostic in self.diagnostics.split_off(reported) {
            if !self.diagnostics[..reported].contains(&diagnostic) {
                self.diagnostics.push(diagnostic);
            }
        }
        if read.is_some()
            && self
                .held_type(held, shape, assignments, enclosing)
                .is_none()
        {
            self.error(
                held.file,
                range,
                format!(
                    "a type read through a type parameter is not supported yet ({})",
                    held.text
                ),
            );
        }
    }

    /// The type the path `held` names when the type parameters of the
    /// element it is written in denote what `enclosing` gives (IEEE 1800
    /// §6.20.3), with the dimensions `shape` the override writes around it:
    /// the path is read from the type given its first name, as
    /// [`Self::check_dependent_scopes`] reads it, through the classes its
    /// names select, and is the type its last name selects in the last of
    /// them, read against the specialization of the class that declares it
    /// (§8.25.1). A class a name selects is specialized by the parameter
    /// assignment the name writes, including when the path ends at
    /// `T::Inner#(X)`. The assignments are held by segment and read in this
    /// instantiation, so one that forwards a type parameter of the element
    /// gives what the instantiation gives that parameter. `None` when a
    /// name selects no type or no scope, which that reading reports, or
    /// when a parameter assignment is written on a name that is not a class.
    fn held_type(
        &self,
        held: &DependentScope,
        shape: &ArrayShape,
        assignments: &HeldAssignments,
        enclosing: &ClassBindings,
    ) -> Option<TypeRef> {
        let prefix = TypeRef {
            shape: Default::default(),
            name: TypeName::Symbol(held.prefix),
            arguments: held.bindings.clone(),
        };
        let actual = self.substituted(&prefix, enclosing, 0);
        // Type substitution retains the dimensions on typedefs. The scope of
        // an array's element cannot qualify the path.
        let array = !actual.shape.unpacked.is_empty() || !actual.shape.packed.is_empty();
        let (mut scope, mut arguments) = self.denoted(&actual, &[]).filter(|_| !array)?;
        // The typedef or the type parameter the name before selects.
        let mut selected: Option<SymbolId> = None;
        let names = &held.parsed.segments[held.start + 1..];
        for (index, segment) in names.iter().enumerate() {
            if index > 32 {
                return None;
            }
            if let Some(symbol) = selected.take() {
                // The reading of the path reports an array before `::`.
                if self.array_qualifier(symbol, &arguments) {
                    return None;
                }
                let reference = match &self.symbols[symbol].kind {
                    SymbolKind::Typedef { .. } => self.named_types.get(&symbol).cloned()?,
                    _ => TypeRef {
                        shape: Default::default(),
                        name: TypeName::Symbol(symbol),
                        arguments: Vec::new(),
                    },
                };
                let (class, bindings) = self.denoted(&reference, &arguments)?;
                (scope, arguments) = (class, bindings);
            }
            let class = self.scopes[scope]
                .element
                .filter(|&class| self.elements[class].kind == ElementKind::Class)?;
            let symbol = self.scopes[scope]
                .symbols
                .get(&segment.text)
                .copied()
                .or_else(|| self.tables().class_member(class, &segment.text))?;
            // What the qualifier's own defaults and its bases give the type
            // parameters belongs to the specialization its name is read in.
            self.bind_scope_type_defaults(class, &mut arguments);
            self.bind_class_bases(class, &mut arguments, 0, false, Substitution::Forwarding);
            let last = index + 1 == names.len();
            match self.symbols[symbol].kind {
                SymbolKind::Element(inner) if self.elements[inner].kind == ElementKind::Class => {
                    // A bare class name used before `::` needs a specialization
                    // outside the class. An alias already denotes one (§8.25.1).
                    // The last name is the type the path names, not a qualifier.
                    if !last
                        && segment.assignment.is_none()
                        && !self.class_parameters(inner).is_empty()
                        && !self.written_in_class(held.scope, held.file, &segment.node, inner)
                    {
                        return None;
                    }
                    scope = self.elements[inner].scope;
                    if segment.assignment.is_some() {
                        let written = assignments.get(&(held.start + 1 + index))?;
                        arguments
                            .extend(self.held_assignment(inner, held.scope, written, enclosing)?);
                    }
                }
                SymbolKind::Typedef { .. } | SymbolKind::TypeParam { .. }
                    if segment.assignment.is_none() =>
                {
                    selected = Some(symbol)
                }
                _ => return None,
            }
            if last {
                return Some(TypeRef {
                    shape: shape.clone(),
                    name: TypeName::Symbol(symbol),
                    arguments,
                });
            }
        }
        None
    }

    /// Whether the typedef or the type parameter `symbol`, read in the
    /// specialization `arguments` of the class that declares it, is an array
    /// type. Type substitution retains the dimensions each typedef on the way
    /// declares, and the scope of an array's element cannot qualify a path.
    fn array_qualifier(&self, symbol: SymbolId, arguments: &ClassBindings) -> bool {
        let reference = TypeRef {
            shape: Default::default(),
            name: TypeName::Symbol(symbol),
            arguments: Vec::new(),
        };
        let actual = self.substituted(&reference, arguments, 0);
        !actual.shape.unpacked.is_empty() || !actual.shape.packed.is_empty()
    }

    /// What the parameter assignment `written` on a name of a held path
    /// gives the parameters of `class`, the class the name selects in one
    /// instantiation (IEEE 1800 §8.25), as [`Self::class_assignment`] binds
    /// an assignment where its class is known when it is written: each
    /// argument goes to the parameter it names or the one at its position,
    /// a type parameter taking the type the argument names in `scope`, where
    /// the path is written, and a value parameter its expression, each read
    /// against what `enclosing` gives the type parameters of the element
    /// there. An argument given to no parameter of the class is left to the
    /// reading of the path, which reports it. `None` when the assignment
    /// leaves a parameter that has no default without a value, the name
    /// then being no type, which that reading reports too.
    fn held_assignment(
        &self,
        class: ElementId,
        scope: ScopeId,
        written: &[HeldArgument],
        enclosing: &ClassBindings,
    ) -> Option<ClassBindings> {
        let overridable = self.overridable_parameters(class);
        let mut given = BTreeSet::new();
        let mut arguments = Vec::new();
        for (position, argument) in written.iter().enumerate() {
            let Ok(parameter) =
                self.assigned_parameter(class, &overridable, position, argument.name.as_deref())
            else {
                continue;
            };
            let Some(node) = &argument.argument else {
                continue;
            };
            given.insert(parameter);
            if matches!(self.symbols[parameter].kind, SymbolKind::TypeParam { .. }) {
                let ty = argument.ty.clone().unwrap_or(TypeRef {
                    shape: Default::default(),
                    name: TypeName::Unknown,
                    arguments: Vec::new(),
                });
                arguments.push((parameter, ClassArgument::Type(ty)));
            } else if let Some(expr) = node.child_node(EXPR) {
                arguments.push((parameter, ClassArgument::Value { scope, expr }));
            }
        }
        let complete = self
            .class_parameters(class)
            .into_iter()
            .all(|parameter| self.has_default(parameter) || given.contains(&parameter));
        complete.then(|| self.substituted_bindings(&arguments, enclosing))
    }

    /// The named arguments of a call held at a type parameter. The formal a
    /// name denotes is recorded for each instance when the instances select
    /// different ones.
    fn held_named_arguments(
        &mut self,
        scope: ScopeId,
        file: FileId,
        arguments: &SyntaxNode,
        callees: &Callees,
    ) {
        let before = self.references.len();
        self.named_arguments(scope, file, arguments, callees);
        for index in before..self.references.len() {
            let Some(name) = super::path::identifier(&self.references[index].node) else {
                continue;
            };
            let mut sites = Vec::new();
            for (callee, instances) in &callees.found {
                let formal = self.symbols[*callee]
                    .members
                    .and_then(|formals| self.named_formal(formals, &name))
                    .map(Target::Symbol);
                sites.extend(instances.iter().map(|&instance| Site {
                    instance,
                    target: formal,
                    descended: None,
                }));
            }
            sites.sort_by_key(|site| site.instance);
            if let Some(first) = sites.first().copied() {
                super::compact_lexical_sites(&mut sites, first.target);
                let reference = &mut self.references[index];
                reference.target = first.target;
                reference.sites = sites;
            }
        }
    }

    /// Resolve the member and check its visibility in one used specialization.
    /// The last element is the scope of the class the value is of in that
    /// specialization, when it is one.
    fn dependent_member_resolution(
        &self,
        member: &DependentMember,
        enclosing: &ClassBindings,
    ) -> (
        Option<super::Cursor>,
        ClassBindings,
        Option<String>,
        Option<ScopeId>,
    ) {
        let selected = member
            .qualifier
            .as_ref()
            .and_then(|path| self.handle_specialization(path, enclosing));
        let receiver = selected.as_ref().unwrap_or(enclosing);
        let ty = match &member.cast_type {
            Some(ty) => self.cast_type_members(ty, receiver, member.selects.index_dimension),
            None => self.value_members(
                member.handle,
                receiver,
                member.selects.index_dimension,
                None,
            ),
        };
        let class = ty
            .scope
            .filter(|&scope| self.scopes[scope].kind == ScopeKind::Class);
        // A range select of the bits of the value leaves a vector, which has
        // no member (§11.5.1), whatever the type parameters are given.
        if ty.bits_selected(&member.selects.ranges) {
            let problem = if member.selects.index_dimension.is_some() {
                // The handle declares the array, while the selected bits are the key's.
                self.missing_member(member, receiver, None)
            } else {
                let typed = self.value_type_written(member.handle, ty.scope);
                Self::range_select_problem(
                    &member.selects.written,
                    &typed,
                    &member.name,
                    &member.text,
                )
            };
            return (None, Vec::new(), Some(problem), class);
        }
        match self.value_member(&ty, &member.name, member.call, member.selects.indices) {
            Ok(super::Cursor::Member(symbol)) => {
                let scope = ty.scope.expect("a declared member has a member scope");
                let given = ty.bindings;
                let given = match self.scopes[scope].element {
                    Some(class) => self.specialization_bindings(class, &given, receiver),
                    None => given,
                };
                let problem = self.specialized_visibility(
                    symbol,
                    member.scope,
                    member.file,
                    &member.node,
                    &member.text,
                    &given,
                    enclosing,
                );
                (Some(super::Cursor::Member(symbol)), given, problem, class)
            }
            Ok(cursor) => {
                self.check_virtual_component(
                    &ty,
                    &member.name,
                    member.selects.indices,
                    (member.scope, member.file),
                    &member.node,
                    &member.text,
                );
                (Some(cursor), Vec::new(), None, class)
            }
            Err(members) => (
                None,
                Vec::new(),
                Some(self.missing_member(member, receiver, members)),
                class,
            ),
        }
    }

    /// The diagnostic of a member the type a specialization gives a type
    /// parameter lacks, naming what each parameter the read depends on is
    /// given there.
    fn missing_member(
        &self,
        member: &DependentMember,
        enclosing: &ClassBindings,
        members: Option<ScopeId>,
    ) -> String {
        let given: Vec<_> = member
            .parameters
            .iter()
            .filter_map(|parameter| {
                let (_, argument) = enclosing.iter().find(|(id, _)| id == parameter)?;
                let ClassArgument::Type(reference) = argument else {
                    return None;
                };
                Some(format!(
                    "`{}` is `{}`",
                    self.symbols[*parameter].name,
                    self.specialized_type_name(reference)?
                ))
            })
            .collect();
        let given = if given.is_empty() {
            String::new()
        } else {
            format!(" where {}", given.join(" and "))
        };
        let guidance = members
            .filter(|&id| self.scopes[id].kind == ScopeKind::Enum)
            .map(|id| {
                format!(
                    ": {}",
                    self.enum_literal_guidance(
                        id,
                        &member.name,
                        &member.node,
                        member.file,
                        member.scope
                    )
                )
            })
            .unwrap_or_default();
        if member.selects.index_dimension.is_some() {
            return format!(
                "the iterator index has no member `{}`{given}{guidance} ({})",
                member.name, member.text
            );
        }
        format!(
            "`{}` is {} and has no member `{}`{given}{guidance} ({})",
            member.owner, member.what, member.name, member.text
        )
    }

    /// How a type given to a type parameter is written.
    pub(super) fn spelled_type(&self, reference: &TypeRef) -> Option<String> {
        match &reference.name {
            TypeName::Symbol(named) => Some(self.symbols[*named].name.clone()),
            TypeName::Inline { node, .. } => Some(match node.kind() {
                // An aggregate a typedef names is read in the typedef: name
                // the typedef.
                TYPEDEF_DECL => path::identifier(&node.child_nodes(NAME).last()?)?.to_owned(),
                _ => node.text().split_whitespace().collect::<Vec<_>>().join(" "),
            }),
            TypeName::Resolved(ty) => Some(ty.to_string()),
            TypeName::Unknown => None,
        }
    }

    /// A specialization diagnostic names the actual from its declaring
    /// scope, even when two instantiations use the same short name.
    fn specialized_type_name(&self, reference: &TypeRef) -> Option<String> {
        let name = self.spelled_type(reference)?;
        let (scope, declaration) = match &reference.name {
            TypeName::Symbol(id) => (self.symbols[*id].scope, &self.symbols[*id].node),
            TypeName::Inline { scope, node, .. } if node.kind() == TYPEDEF_DECL => (*scope, node),
            _ => return Some(name),
        };
        let mut qualified = name.clone();
        for id in std::iter::successors(Some(scope), |&s| self.scopes[s].parent)
            .take_while(|&s| s != self.unit)
        {
            let owner = &self.scopes[id];
            let Some(prefix) = owner.name.as_ref().or_else(|| self.generate_names.get(&id)) else {
                // Two unnamed blocks can declare the same typedef.
                let file = &self.files[self.scopes[scope].file];
                let location = file
                    .parse
                    .line_index()
                    .span(file.parse.source(), declaration.text_range().start);
                return Some(format!("{name} ({}:{location})", file.name));
            };
            let separator = if matches!(owner.kind, ScopeKind::Package | ScopeKind::Class) {
                "::"
            } else {
                "."
            };
            qualified = format!("{prefix}{separator}{qualified}");
        }
        Some(qualified)
    }

    /// What §8.18 says of the class member `symbol` read at `node`, when
    /// the class declaring it is the specialization `given` and the
    /// accessing class the specialization `enclosing`: `None` where the name
    /// may read it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn specialized_visibility(
        &self,
        symbol: SymbolId,
        scope: ScopeId,
        file: FileId,
        node: &SyntaxNode,
        text: &str,
        given: &[(SymbolId, ClassArgument)],
        enclosing: &ClassBindings,
    ) -> Option<String> {
        if self.scopes[self.symbols[symbol].scope].kind != ScopeKind::Class {
            return None;
        }
        let qualifier = self
            .member_qualifiers
            .get(&symbol)
            .and_then(|qualifiers| qualifiers.visibility)?;
        let owner = self.scopes[self.symbols[symbol].scope].element?;
        let read_in = self.enclosing_classes(scope, file, node);
        if self.may_read(&read_in, owner, qualifier) {
            // A hidden member of a generic class is read in the accessing
            // specialization alone (§8.25).
            return (self.in_generic_class(self.elements[owner].scope)
                && self.different_specializations(owner, enclosing, given))
            .then(|| {
                format!(
                    "`{}` is `{qualifier}` in the class `{}`, and this access selects a different specialization ({})",
                    self.symbols[symbol].name,
                    self.elements[owner].name,
                    text
                )
            });
        }
        Some(self.hidden_member(symbol, owner, scope, text))
    }

    /// What §8.18 says of a `new` in the specialization `enclosing` of the
    /// generic class it is written in: `None` when the class it constructs
    /// there may be constructed from where the `new` is written.
    fn dependent_new_problem(
        &self,
        new: &DependentNew,
        target: &ConstructorTarget,
        enclosing: &ClassBindings,
    ) -> Option<String> {
        let mut bindings = self.substituted_bindings(&target.bindings, enclosing);
        bindings.extend_from_slice(enclosing);
        // The class the specialization gives shall not be abstract either
        // (§8.21, §8.26.5).
        if let Some(class) = self
            .named_types
            .get(&target.declared)
            .and_then(|reference| self.abstract_class_denoted(reference, &bindings))
        {
            return Some(self.constructed_abstract(class, "new", &new.text, false));
        }
        let (class, qualifier, given) = self.hidden_constructor_of(target.declared, &bindings)?;
        let scope = self.elements[class].scope;
        let read_in = self.enclosing_classes(new.scope, new.file, &new.allocated);
        if self.may_read(&read_in, class, qualifier) {
            let given = self.specialization_bindings(class, &given, enclosing);
            return (self.in_generic_class(scope)
                && self.different_specializations(class, enclosing, &given))
            .then(|| {
                format!(
                    "`new` is `{qualifier}` in the class `{}`, and this access selects a different specialization (new)",
                    self.elements[class].name
                )
            });
        }
        Some(self.hidden_constructor(new.scope, &new.text, class, qualifier))
    }

    /// Start with class uses outside generic classes. A use inside a generic
    /// class only becomes a receiver once the caller supplies its arguments.
    fn receiver_specializations(&self) -> ReceiverSpecializations {
        let declarations = self
            .named_types
            .iter()
            .filter(|(id, _)| !matches!(self.symbols[**id].kind, SymbolKind::TypeParam { .. }))
            .map(|(&id, ty)| (self.symbols[id].scope, ty));
        let type_uses = self
            .class_type_uses
            .values()
            .map(|(scope, ty)| (*scope, ty));
        let mut headers = Vec::new();
        // A concrete nested class belongs to each specialization of its
        // enclosing class (§8.23), even without a handle of its own.
        let mut nested: BTreeMap<ElementId, Vec<ElementId>> = BTreeMap::new();
        for (id, element) in self.elements.iter().enumerate() {
            if element.kind != ElementKind::Class {
                continue;
            }
            let generic = self.in_generic_class(element.scope);
            if generic && self.class_parameters(id).is_empty() {
                if let Some(parent) = self.lexical_classes(element.scope).nth(1) {
                    nested.entry(parent).or_default().push(id);
                }
            }
            // A receiver already carries its first base's bindings. A
            // concrete class also selects that base without a handle.
            let first = element
                .base
                .filter(|_| !generic)
                .map(|base| (base, &element.base_arguments));
            let further = element
                .further_bases
                .iter()
                .map(|(base, args)| (*base, args));
            let implemented = element
                .implemented
                .iter()
                .map(|(interface, args, _)| (*interface, args));
            for (target, arguments) in first.into_iter().chain(further).chain(implemented) {
                if let Some(symbol) = self.class_symbol(self.elements[target].scope) {
                    headers.push((
                        element.scope,
                        TypeRef {
                            shape: Default::default(),
                            name: TypeName::Symbol(symbol),
                            arguments: arguments.clone(),
                        },
                    ));
                }
            }
        }
        // A module's selected type actual is also a concrete use, even
        // when the module declares no value of the type.
        let module_parameters: Vec<_> = self
            .symbols
            .iter()
            .enumerate()
            .filter(|(_, symbol)| {
                matches!(symbol.kind, SymbolKind::TypeParam { .. })
                    && self
                        .element_of(symbol.scope)
                        .is_some_and(|element| self.elements[element].kind.is_instantiated())
            })
            .map(|(symbol, declaration)| {
                (
                    declaration.scope,
                    TypeRef {
                        shape: Default::default(),
                        name: TypeName::Symbol(symbol),
                        arguments: Vec::new(),
                    },
                )
            })
            .collect();
        let mut roots: BTreeMap<ScopeId, Vec<&TypeRef>> = BTreeMap::new();
        let mut dependent: BTreeMap<ElementId, Vec<&TypeRef>> = BTreeMap::new();
        for (scope, ty) in declarations.chain(type_uses).chain(
            headers
                .iter()
                .chain(&module_parameters)
                .map(|(scope, ty)| (*scope, ty)),
        ) {
            if ty.symbol().is_none() {
                continue;
            }
            if let Some(caller) = self
                .lexical_classes(scope)
                .next()
                .filter(|_| self.in_generic_class(scope))
            {
                dependent.entry(caller).or_default().push(ty);
            } else {
                roots.entry(scope).or_default().push(ty);
            }
        }

        let mut pending = VecDeque::new();
        for (scope, uses) in roots {
            // Class discovery needs each specialization only once, even if
            // many instances supply the same arguments.
            let class = self.lexical_classes(scope).next();
            for mut enclosing in self.distinct_instance_bindings(scope) {
                if let Some(class) = class {
                    enclosing = self.specialization_bindings(class, &[], &enclosing);
                }
                for ty in &uses {
                    if let Some(receiver) = self.concrete_receiver(ty, &enclosing) {
                        pending.push_back((
                            receiver,
                            Discovery::Concrete(pending.len()),
                            Vec::new(),
                        ));
                    }
                }
            }
        }
        let mut found = ReceiverSpecializations::default();
        let mut recursive_expansions = BTreeMap::new();
        // Finish the concrete queue first so a use supplied by a different
        // root can also discharge work reachable from a cutoff.
        let mut cutoffs = VecDeque::new();
        while let Some(((class, mut bindings), discovery, path)) =
            pending.pop_front().or_else(|| cutoffs.pop_front())
        {
            let previous: Option<usize> = path
                .iter()
                .rev()
                .find(|(caller, _)| *caller == class)
                .map(|&(_, index)| index);
            let contexts = match discovery {
                Discovery::Concrete(root) => {
                    let contexts = found.uses.entry(class).or_default();
                    if contexts.contains(&bindings) {
                        continue;
                    }
                    if let Some(index) = previous {
                        let count = recursive_expansions.entry((root, class)).or_insert(0);
                        let size = type_arguments(&bindings);
                        let growing = size > MAX_RECURSIVE_TYPE_ARGUMENTS
                            && size > type_arguments(&contexts[index]);
                        if growing || *count >= MAX_RECURSIVE_SPECIALIZATIONS {
                            if growing {
                                found.growing.insert(class);
                            }
                            let remaining = common_bindings(&contexts[index], &bindings);
                            contexts.push(bindings);
                            cutoffs.push_back((
                                (class, remaining),
                                Discovery::AfterLimit(class),
                                Vec::new(),
                            ));
                            continue;
                        }
                        *count += 1;
                    }
                    contexts
                }
                Discovery::AfterLimit(cutoff) => {
                    if let Some(index) = previous {
                        bindings =
                            common_bindings(&found.after_limit[&cutoff][&class][index], &bindings);
                    }
                    if found
                        .uses
                        .get(&class)
                        .is_some_and(|uses| uses.contains(&bindings))
                    {
                        continue;
                    }
                    let contexts = found
                        .after_limit
                        .entry(cutoff)
                        .or_default()
                        .entry(class)
                        .or_default();
                    if contexts.contains(&bindings) {
                        continue;
                    }
                    contexts
                }
            };
            let mut path = path;
            path.push((class, contexts.len()));
            contexts.push(bindings.clone());

            // Inherited bodies see the bindings supplied by extends.
            if let Some(base) = self.elements[class].base {
                pending.push_back(((base, bindings.clone()), discovery, path.clone()));
            }
            for &inner in nested.get(&class).into_iter().flatten() {
                let mut enclosing = bindings.clone();
                self.bind_class_bases(inner, &mut enclosing, 0, true, Substitution::Concrete);
                pending.push_back(((inner, enclosing), discovery, path.clone()));
            }
            // Type actuals themselves select specializations, including
            // defaults and the actuals of an implemented interface.
            let actuals = bindings.iter().filter_map(|(_, arg)| arg.as_type());
            let uses = dependent.get(&class).into_iter().flatten().copied();
            for ty in uses.chain(actuals) {
                if let Some(receiver) = self.concrete_receiver(ty, &bindings) {
                    pending.push_back((receiver, discovery, path.clone()));
                }
            }
        }
        found
    }

    fn concrete_receiver(
        &self,
        reference: &TypeRef,
        enclosing: &[(SymbolId, ClassArgument)],
    ) -> Option<(ElementId, ClassBindings)> {
        let (scope, args) = self.denoted(reference, enclosing)?;
        let class = self.scopes[scope].element?;
        Some((class, self.specialization_bindings(class, &args, enclosing)))
    }

    /// A receiver declared in a module reads its type parameters in the
    /// instance reached by the path. Keep the reader’s site for diagnostics.
    pub(super) fn module_result_receivers(
        &self,
        receivers: Vec<ResultReceiver>,
        scope: ScopeId,
    ) -> Vec<ResultReceiver> {
        let mut results = Vec::new();
        let mut cache = HashMap::new();
        for receiver in receivers {
            let symbol = match receiver.value {
                Some(Cursor::Member(id) | Cursor::Symbol(id)) => id,
                _ => {
                    results.push(receiver);
                    continue;
                }
            };
            let declared = self.scope_outside_classes(self.symbols[symbol].scope);
            let plan = self.plan.as_ref().filter(|_| {
                self.element_of(declared)
                    .is_some_and(|el| self.modules_with_type_parameters.contains(&el))
            });
            // A pattern that matched an upward name or an interface can
            // vary by instance even in a module without type parameters.
            if plan.is_none() && !self.pattern_varies_by_instance(symbol) {
                results.push(receiver);
                continue;
            }
            let reading = receiver.site.map(|site| site.instance);
            let owner = receiver.callee_instance;
            for &instance in self.reference_sites(scope, &reading) {
                let mut contexts = plan.map_or_else(Vec::new, |plan| {
                    self.site_parameter_bindings(
                        plan,
                        declared,
                        owner.unwrap_or(instance),
                        &mut cache,
                    )
                });
                // A bound instance can lack an elaboration plan. Keep its
                // receiver so the source declaration still supplies defaults.
                if contexts.is_empty() {
                    contexts.push(Vec::new());
                }
                for bindings in contexts {
                    let mut result = receiver.clone();
                    result.bindings.extend(bindings);
                    result.site = Some(Site {
                        instance,
                        descended: owner,
                        target: Some(Target::Symbol(symbol)),
                    });
                    results.push(result);
                }
            }
        }
        results
    }

    pub(super) fn scope_outside_classes(&self, scope: ScopeId) -> ScopeId {
        self.lexical_classes(scope)
            .last()
            .and_then(|class| self.scopes[self.elements[class].scope].parent)
            .unwrap_or(scope)
    }

    /// Specialization discovery and inherited-name checks depend on the
    /// module's parameter values, independently of which instance supplied them.
    pub(super) fn distinct_instance_bindings(&self, scope: ScopeId) -> Vec<ClassBindings> {
        let mut distinct = Vec::new();
        for (_, bindings) in self.instance_parameter_bindings(scope) {
            if !distinct.contains(&bindings) {
                distinct.push(bindings);
            }
        }
        distinct
    }

    /// Parameter bindings for each active instance of the enclosing module.
    /// A class outside the instance tree has one lexical context.
    fn instance_parameter_bindings(
        &self,
        scope: ScopeId,
    ) -> Vec<(Option<InstanceId>, ClassBindings)> {
        let scope = self.scope_outside_classes(scope);
        let Some(plan) = &self.plan else {
            return vec![(None, Vec::new())];
        };
        if !self
            .element_of(scope)
            .is_some_and(|id| self.elements[id].kind.is_instantiated())
        {
            return vec![(None, Vec::new())];
        };
        let mut contexts = Vec::new();
        let mut cache = HashMap::new();
        for &site in self.sites(scope) {
            for bindings in self.site_parameter_bindings(plan, scope, site, &mut cache) {
                contexts.push((Some(site), bindings));
            }
        }
        contexts
    }

    /// A static instance can represent several array elements or loop iterations.
    fn site_parameter_bindings(
        &self,
        plan: &crate::elab::plan::Plan,
        scope: ScopeId,
        site: InstanceId,
        cache: &mut HashMap<(ScopeId, crate::elab::plan::ScopeId), ClassBindings>,
    ) -> Vec<ClassBindings> {
        // Bind placement builds the names hierarchy after the elaboration
        // plan. Read its instantiation in each actual parent context (§23.11).
        if self.bound_arguments.contains_key(&site)
            || (self.instance_scopes[site].is_empty() && self.under_bound(site))
        {
            let instance = &self.instances[site];
            let (Some(element), Some(parent)) = (instance.element, instance.parent) else {
                return Vec::new();
            };
            let given = self
                .bound_arguments
                .get(&site)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let held = self
                .bound_held_types
                .get(&site)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let module = &self.elements[element];
            let formals: Vec<_> = plan
                .definition(&module.name)
                .into_iter()
                .flat_map(|id| &plan.definitions[id].params)
                .filter_map(|param| self.scopes[module.scope].symbols.get(&param.name).copied())
                .collect();
            return self
                .site_parameter_bindings(plan, instance.scope, parent, cache)
                .into_iter()
                .map(|enclosing| {
                    // A type named through a type parameter of the target
                    // is the one this instantiation of it names (§6.20.3).
                    // A form that is not read is reported where the path
                    // is checked, and must not stand for the default.
                    let mut given = given.to_vec();
                    given.extend(held.iter().filter_map(|(symbol, actual)| {
                        let TypeActual::Held {
                            path,
                            shape,
                            assignments,
                        } = actual
                        else {
                            return None;
                        };
                        let ty = self
                            .held_type(path, shape, assignments, &enclosing)
                            .unwrap_or_else(TypeRef::unknown);
                        Some((*symbol, ClassArgument::Type(ty)))
                    }));
                    let mut bindings = Vec::new();
                    self.bind_formals(formals.iter().copied(), &given, &enclosing, &mut bindings);
                    bindings
                })
                .collect();
        }
        let mut contexts = Vec::new();
        for id in self.plan_scopes_in(plan, site, scope) {
            let bindings = self.plan_parameter_bindings(plan, scope, id, cache);
            if !contexts.contains(&bindings) {
                contexts.push(bindings);
            }
        }
        contexts
    }

    /// What the parameters of the element of `instance` denote at `scope`,
    /// which the instance or a scope within it is, that every elaborated
    /// site of the instance agrees on. A static instance can stand for
    /// several array elements or loop iterations, and a parameter a loop
    /// index gives another value in each of them names no one thing there.
    /// A path that selected an iteration of a loop generate block reads the
    /// sites of that iteration alone (§23.6, §27.4).
    fn common_parameter_bindings(
        &self,
        instance: InstanceId,
        scope: ScopeId,
        read_in: super::ReadIn<'_>,
    ) -> ClassBindings {
        let Some(plan) = &self.plan else {
            return Vec::new();
        };
        let all = self.plan_scopes_in(plan, instance, scope);
        if read_in.iterations.is_empty() {
            return self.common_among(plan, scope, &all);
        }
        let mut common: Option<ClassBindings> = None;
        let (written, sites) = self.select_sites(read_in);
        for &site in sites {
            for reference in self.plan_scopes_in(plan, site, written) {
                let narrowed = self.in_iterations(plan, &all, site, reference, read_in);
                let bindings = self.common_among(plan, scope, &narrowed);
                common = Some(match common {
                    None => bindings,
                    Some(previous) => Self::agreed(previous, &bindings),
                });
            }
        }
        common.unwrap_or_else(|| self.common_among(plan, scope, &all))
    }

    /// A class has no elaborated scope of its own. Its enclosing module or
    /// generate block provides the instance context for a hierarchical select
    /// when nothing else says which instance reads the name. A reader that
    /// is given is the one the select is read in: the index is a constant
    /// expression of that instance, and is compared with what the name
    /// denotes there (§23.6).
    pub(super) fn select_sites<'a>(
        &'a self,
        read_in: super::ReadIn<'a>,
    ) -> (ScopeId, &'a [InstanceId]) {
        let written = self.scope_outside_classes(read_in.scope);
        let sites = if written != read_in.scope && read_in.sites == [crate::names::ROOT] {
            self.sites(written)
        } else {
            read_in.sites
        };
        (written, sites)
    }

    /// Read an index in its lexical scope (§23.6), with the parameter values
    /// of this elaborated instance. The plan can evaluate the expression itself
    /// when intervening class or procedural scopes do not change its names.
    /// Both evaluators preserve numeric overflow for the endpoint check.
    pub(super) fn select_index(
        &self,
        plan: &crate::elab::plan::Plan,
        reference: crate::elab::plan::ScopeId,
        scope: ScopeId,
        index: &SyntaxNode,
    ) -> super::IndexRead {
        let Some(plan_scope) = std::iter::successors(Some(scope), |&id| self.scopes[id].parent)
            .find(|&id| {
                !matches!(
                    self.scopes[id].kind,
                    ScopeKind::Class | ScopeKind::Block | ScopeKind::Function | ScopeKind::Task
                )
            })
        else {
            return super::IndexRead::Unknown;
        };
        let tables = self.tables();
        let local = scope != plan_scope
            && index
                .descendant_tokens()
                .filter(|token| matches!(token.kind(), IDENT | ESCAPED_IDENT))
                .any(|token| {
                    let name = identifier_key(token.text());
                    let symbol = |scope| lookup(&tables, scope, name, None).ok().map(|(id, _)| id);
                    symbol(scope) != symbol(plan_scope)
                });
        if !local {
            return plan.constant_index(reference, index);
        }
        let bindings =
            self.plan_parameter_bindings(plan, plan_scope, reference, &mut HashMap::new());
        let value = self.read_in(
            scope,
            &bindings,
            &ConstantBindings::default(),
            None,
            |evaluator| evaluator.evaluate(index, None),
        );
        // A local expression contains an identifier, so it cannot be a
        // directly written decimal.
        match value {
            Some(crate::typing::Value::Int(bits, sign)) => super::IndexRead::from_bits(&bits, sign),
            _ => super::IndexRead::Unknown,
        }
    }

    /// The bindings of `previous` that `bindings` gives the same thing.
    fn agreed(previous: ClassBindings, bindings: &ClassBindings) -> ClassBindings {
        previous
            .into_iter()
            .filter(|(parameter, argument)| {
                bindings
                    .iter()
                    .any(|(other, given)| other == parameter && same_given(argument, given))
            })
            .collect()
    }

    /// What the parameters at `scope` denote in each of the plan scopes `ids`
    /// that every one of them agrees on.
    fn common_among(
        &self,
        plan: &crate::elab::plan::Plan,
        scope: ScopeId,
        ids: &[crate::elab::plan::ScopeId],
    ) -> ClassBindings {
        let mut cache = HashMap::new();
        let mut common: Option<ClassBindings> = None;
        for &id in ids {
            let bindings = self.plan_parameter_bindings(plan, scope, id, &mut cache);
            common = Some(match common {
                None => bindings,
                Some(previous) => Self::agreed(previous, &bindings),
            });
        }
        common.unwrap_or_default()
    }

    /// What the type parameters of a value of an instance are given where a
    /// hierarchical name enters it (IEEE 1800 §6.20.3, §23.6): a value of a
    /// module, an interface or a program is declared against the parameters
    /// of its element, and each instance reads the declaration with the
    /// arguments its own instantiation gives them. Nothing for a cursor that
    /// entered no instance, or an element without an overridable type
    /// parameter.
    pub(super) fn entered_bindings(
        &self,
        cursor: &Cursor,
        read_in: super::ReadIn<'_>,
    ) -> ClassBindings {
        let (instance, scope) = match cursor {
            Cursor::Instance(instance) | Cursor::Modport(_, Some(instance)) => {
                let Some(element) = self.instances[*instance].element else {
                    return Vec::new();
                };
                (*instance, self.elements[element].scope)
            }
            Cursor::Scope(scope, Some(instance)) => (*instance, *scope),
            Cursor::Interface {
                port,
                site,
                binding,
            } => {
                // The view is read as the name steps into the interface.
                let view = binding
                    .as_ref()
                    .and_then(|binding| binding.instance.map(|id| (id, binding.interface)))
                    .or_else(|| self.port_instances.get(&(*port, *site)).copied());
                let Some((instance, interface)) = view else {
                    return Vec::new();
                };
                (instance, self.elements[interface].scope)
            }
            _ => return Vec::new(),
        };
        if !self
            .element_of(scope)
            .is_some_and(|element| self.modules_with_type_parameters.contains(&element))
        {
            return Vec::new();
        }
        self.common_parameter_bindings(instance, scope, read_in)
    }

    /// Read the parameters at a particular elaborated site. Class type
    /// actuals are resolved by name in their originating lexical scope;
    /// the constant elaborator has no representation for those types.
    fn plan_parameter_bindings(
        &self,
        plan: &crate::elab::plan::Plan,
        scope: ScopeId,
        id: crate::elab::plan::ScopeId,
        cache: &mut HashMap<(ScopeId, crate::elab::plan::ScopeId), ClassBindings>,
    ) -> ClassBindings {
        if let Some(bindings) = cache.get(&(scope, id)) {
            return bindings.clone();
        }
        let Some(element) = self.element_of(scope) else {
            return Vec::new();
        };
        let module = self.elements[element].scope;
        let generates: HashMap<_, _> =
            std::iter::successors(Some(scope), |&id| self.scopes[id].parent)
                .take_while(|&id| id != module)
                .filter_map(|id| Some((*self.generate_sources.get(&id)?, id)))
                .collect();
        let mut bindings = Vec::new();
        for (construct, name, value) in plan.enclosing_parameters(id) {
            let lexical = match construct {
                Some(range) => match generates.get(&range) {
                    Some(&scope) => scope,
                    None => continue,
                },
                None => module,
            };
            let Ok((symbol, _)) = lookup(&self.tables(), lexical, name, None) else {
                continue;
            };
            let arg = match value {
                Binding::Type(ty) => ClassArgument::Type(TypeRef::resolved(ty)),
                value => ClassArgument::Constant(value),
            };
            bindings.push((symbol, arg));
        }
        // Walk from the module to the innermost generate so a default can
        // read the bindings already supplied to the enclosing scope.
        let mut sites = Vec::new();
        let mut current = id;
        loop {
            let site = &plan.scopes[current];
            if !matches!(site.kind, crate::elab::plan::ScopeKind::Generate { .. }) {
                sites.push((current, module));
                break;
            }
            if let Some(lexical) = site
                .node
                .as_ref()
                .and_then(|node| generates.get(&node.text_range()))
            {
                sites.push((current, *lexical));
            }
            let Some(parent) = site.parent else { break };
            current = parent;
        }
        for (site, lexical) in sites.into_iter().rev() {
            for parameter in &plan.scopes[site].params {
                let Some(&symbol) = self.scopes[lexical].symbols.get(parameter.name()) else {
                    continue;
                };
                if !matches!(self.symbols[symbol].kind, SymbolKind::TypeParam { .. }) {
                    continue;
                }
                let actual = if parameter.origin == crate::design::ParameterOrigin::Default {
                    self.named_types
                        .get(&symbol)
                        .map(|ty| self.substituted(ty, &bindings, 0))
                } else {
                    parameter.value_loc.and_then(|loc| {
                        let ((_, written_in), actual) = self
                            .module_type_actuals
                            .iter()
                            .find(|((actual, _), _)| actual.contains(loc))?;
                        let parent = plan.scopes[site].parent?;
                        let enclosing =
                            self.plan_parameter_bindings(plan, *written_in, parent, cache);
                        Some(match actual {
                            TypeActual::Read(ty) => self.substituted(ty, &enclosing, 0),
                            // A path through a type parameter of that scope
                            // names its type in the instantiation (§6.20.3).
                            TypeActual::Held {
                                path,
                                shape,
                                assignments,
                            } => self.held_type(path, shape, assignments, &enclosing)?,
                        })
                    })
                };
                if let Some(ty) = actual {
                    // Evaluated types carry dimensions and values, but only the
                    // source type identifies the declaration of an aggregate field.
                    if let Some((_, bound)) = bindings.iter_mut().find(|(id, _)| *id == symbol) {
                        if self.denoted(&ty, &[]).is_some() {
                            *bound = ClassArgument::Type(ty);
                        }
                    } else {
                        bindings.push((symbol, ClassArgument::Type(ty)));
                    }
                }
            }
        }
        cache.insert((scope, id), bindings.clone());
        bindings
    }

    /// Evaluate the qualifier in the accessing specialization. Each handle
    /// in `a.b.member` supplies the context for the next declared type.
    fn selected_specialization(
        &self,
        prefix: &MemberPrefix,
        object: &[(SymbolId, ClassArgument)],
    ) -> Option<ClassBindings> {
        match prefix {
            MemberPrefix::Class(class, arguments) => {
                Some(self.specialization_bindings(*class, arguments, object))
            }
            MemberPrefix::Handles(path) => self.handle_specialization(path, object),
        }
    }

    fn handle_specialization(
        &self,
        path: &HandlePath,
        object: &[(SymbolId, ClassArgument)],
    ) -> Option<ClassBindings> {
        let mut enclosing = self.substituted_bindings(&path.arguments, object);
        enclosing.extend_from_slice(object);
        for handle in &path.handles {
            let Some(reference) = self.named_types.get(handle) else {
                // An inline aggregate's fields use its declaring context.
                continue;
            };
            let (scope, args) = self.denoted(reference, &enclosing)?;
            enclosing = match self.scopes[scope].element {
                Some(class) => self.specialization_bindings(class, &args, &enclosing),
                None => args,
            };
        }
        Some(enclosing)
    }

    fn specialization_bindings(
        &self,
        class: ElementId,
        given: &[(SymbolId, ClassArgument)],
        enclosing: &[(SymbolId, ClassArgument)],
    ) -> ClassBindings {
        let mut bindings = Vec::new();
        self.capture_outer_class_bindings(class, &mut bindings, given.iter().chain(enclosing));
        let classes: Vec<_> = self.lexical_classes(self.elements[class].scope).collect();
        for &declared in classes.iter().rev() {
            self.bind_parameters(declared, given, enclosing, &mut bindings);
        }
        self.bind_class_bases(class, &mut bindings, 0, true, Substitution::Concrete);
        bindings
    }

    /// Parameters captured by a class declared inside a module or generate
    /// block. The class's own parameters and those of its bases are read
    /// from the selected class type.
    pub(super) fn capture_outer_class_bindings<'a>(
        &self,
        class: ElementId,
        bindings: &mut ClassBindings,
        enclosing: impl IntoIterator<Item = &'a (SymbolId, ClassArgument)>,
    ) {
        let outer = self.scope_outside_classes(self.elements[class].scope);
        for (id, argument) in enclosing {
            if std::iter::successors(Some(outer), |&scope| self.scopes[scope].parent)
                .any(|scope| scope == self.symbols[*id].scope)
                && !bindings.iter().any(|(bound, _)| bound == id)
            {
                bindings.push((*id, argument.clone()));
            }
        }
    }

    /// An override is read at its use. An omitted parameter takes the
    /// declaration default, which can name an earlier parameter (§8.25).
    pub(super) fn bind_parameters(
        &self,
        class: ElementId,
        given: &[(SymbolId, ClassArgument)],
        enclosing: &[(SymbolId, ClassArgument)],
        bindings: &mut ClassBindings,
    ) {
        self.bind_formals(self.class_parameters(class), given, enclosing, bindings);
    }

    fn bind_formals(
        &self,
        formals: impl IntoIterator<Item = SymbolId>,
        given: &[(SymbolId, ClassArgument)],
        enclosing: &[(SymbolId, ClassArgument)],
        bindings: &mut ClassBindings,
    ) {
        for parameter in formals {
            let declaration = &self.symbols[parameter];
            let actual = if let Some((_, arg)) = given.iter().find(|(id, _)| *id == parameter) {
                self.substituted_argument(parameter, arg, enclosing, 0, Substitution::Concrete)
            } else {
                let default = match &declaration.kind {
                    SymbolKind::TypeParam { .. } => self
                        .named_types
                        .get(&parameter)
                        .cloned()
                        .map(ClassArgument::Type),
                    _ => declaration
                        .node
                        .child_node(EXPR)
                        .map(|expr| ClassArgument::Value {
                            scope: declaration.scope,
                            expr,
                        }),
                };
                let Some(default) = default else { continue };
                self.substituted_argument(parameter, &default, bindings, 0, Substitution::Concrete)
            };
            bindings.push((parameter, actual));
        }
    }

    fn different_specializations(
        &self,
        class: ElementId,
        left: &[(SymbolId, ClassArgument)],
        right: &[(SymbolId, ClassArgument)],
    ) -> bool {
        self.compare_specializations(class, left, right, 0) == TypeRelation::Different
    }

    pub(super) fn compare_specializations(
        &self,
        class: ElementId,
        left: &[(SymbolId, ClassArgument)],
        right: &[(SymbolId, ClassArgument)],
        depth: usize,
    ) -> TypeRelation {
        let mut result = TypeRelation::Same;
        for formal in self
            .lexical_classes(self.elements[class].scope)
            .flat_map(|class| self.class_parameters(class))
        {
            let left = left.iter().find(|(id, _)| *id == formal);
            let right = right.iter().find(|(id, _)| *id == formal);
            let relation = match (left, right) {
                (Some((_, a)), Some((_, b))) => self.compare_arguments(a, b, depth + 1),
                _ => TypeRelation::Unresolved,
            };
            result = result.max(relation);
            if result == TypeRelation::Different {
                break;
            }
        }
        result
    }

    fn compare_arguments(
        &self,
        left: &ClassArgument,
        right: &ClassArgument,
        depth: usize,
    ) -> TypeRelation {
        if depth > 32 {
            return TypeRelation::Unresolved;
        }
        match (left, right) {
            (ClassArgument::Constant(a), ClassArgument::Constant(b)) => {
                TypeRelation::from_equal(a.value() == b.value())
            }
            (ClassArgument::Type(a), ClassArgument::Type(b)) => self.compare_types(a, b, depth),
            _ => TypeRelation::Unresolved,
        }
    }

    fn compare_types(&self, a: &TypeRef, b: &TypeRef, depth: usize) -> TypeRelation {
        if depth > 32 || matches!(a.name, TypeName::Unknown) || matches!(b.name, TypeName::Unknown)
        {
            return TypeRelation::Unresolved;
        }
        let dimensions = self.compare_unpacked(&a.shape, &b.shape, depth);
        if dimensions == TypeRelation::Different {
            return dimensions;
        }
        let element = match (&a.name, &b.name) {
            // Distinct enum and aggregate declarations are distinct types even
            // when evaluating their fields would require more type information.
            (
                TypeName::Inline {
                    members: Some(x), ..
                },
                TypeName::Inline {
                    members: Some(y), ..
                },
            ) if x != y => TypeRelation::Different,
            (TypeName::Symbol(x), TypeName::Symbol(y)) => {
                let (SymbolKind::Element(class), SymbolKind::Element(_)) =
                    (&self.symbols[*x].kind, &self.symbols[*y].kind)
                else {
                    return TypeRelation::Unresolved;
                };
                if x != y {
                    return TypeRelation::Different;
                }
                let left = self.specialization_bindings(*class, &a.arguments, &[]);
                let right = self.specialization_bindings(*class, &b.arguments, &[]);
                self.compare_specializations(*class, &left, &right, depth)
            }
            (
                TypeName::Inline { .. } | TypeName::Resolved(_),
                TypeName::Inline { .. } | TypeName::Resolved(_),
            ) => {
                let (Some(left), Some(right)) = (self.concrete_type(a), self.concrete_type(b))
                else {
                    return TypeRelation::Unresolved;
                };
                // The evaluator creates a fresh enum or struct for every
                // read. An alias of the same declaration keeps its identity.
                if matches!(
                    left,
                    DataType::Enum(_) | DataType::Struct(_) | DataType::PackedArray(_)
                ) && matches!(a.name, TypeName::Inline { .. })
                    && a.name == b.name
                {
                    TypeRelation::from_equal(left == right)
                } else {
                    TypeRelation::from_equal(left.matches_type(&right))
                }
            }
            (TypeName::Symbol(id), TypeName::Inline { .. } | TypeName::Resolved(_))
                if matches!(self.symbols[*id].kind, SymbolKind::Element(_))
                    && self.concrete_type(b).is_some() =>
            {
                TypeRelation::Different
            }
            (TypeName::Inline { .. } | TypeName::Resolved(_), TypeName::Symbol(id))
                if matches!(self.symbols[*id].kind, SymbolKind::Element(_))
                    && self.concrete_type(a).is_some() =>
            {
                TypeRelation::Different
            }
            _ => TypeRelation::Unresolved,
        };
        dimensions.max(element)
    }

    fn compare_unpacked(&self, a: &ArrayShape, b: &ArrayShape, depth: usize) -> TypeRelation {
        use UnpackedDimension::{Evaluated, IndexType, Unknown};
        if a.unpacked.len() != b.unpacked.len() {
            return TypeRelation::Different;
        }
        a.unpacked
            .iter()
            .zip(&b.unpacked)
            .map(|pair| match pair {
                (IndexType(x), IndexType(y)) => self.compare_types(x, y, depth + 1),
                (Evaluated(x), Evaluated(y)) => TypeRelation::from_equal(x.matches_dimension(y)),
                (Unknown, _) | (_, Unknown) => TypeRelation::Unresolved,
                _ => TypeRelation::Different,
            })
            .max()
            .unwrap_or(TypeRelation::Same)
    }

    /// Evaluate in the lexical scope with the enclosing class arguments.
    /// Callers can share successful bindings across readings. Failed lookups
    /// belong to this reading alone, and any diagnostic discards its result.
    fn read_in<T>(
        &self,
        scope: ScopeId,
        enclosing: &[(SymbolId, ClassArgument)],
        constants: &ConstantBindings,
        strict: Option<Strict<'_>>,
        read: impl FnOnce(&mut Evaluator<'_>) -> Option<T>,
    ) -> Option<T> {
        let reader = ArgumentScope {
            builder: self,
            scope,
            enclosing,
            depth: 0,
            constants,
            evaluation: &Evaluation::default(),
            strict,
        };
        let mut diagnostics = Diagnostics::new();
        read(&mut Evaluator::new(&reader, &mut diagnostics)).filter(|_| diagnostics.is_empty())
    }

    /// What `read` evaluates at `used` in `scope` from typedefs and constants
    /// independent of the instantiation (IEEE 1800 §6.18, §6.20.4).
    /// Returns `None` for a diagnostic or a dependency on elaboration,
    /// including an overridable parameter, a name that a specialized base
    /// can declare, the time scale or the delay corner. The scope has no
    /// hierarchical name, so a `%m` conversion also gives a diagnostic.
    pub(super) fn constant_in<T>(
        &self,
        constants: &ConstantBindings,
        scope: ScopeId,
        used: Use,
        shadowed: impl Fn(&str) -> bool,
        read: impl FnOnce(&mut Evaluator<'_>) -> Option<T>,
    ) -> Option<T> {
        let elaborated = Cell::new(false);
        let strict = Strict {
            used,
            shadowed: &shadowed,
            elaborated: &elaborated,
        };
        self.read_in(scope, &[], constants, Some(strict), read)
            .filter(|_| !elaborated.get())
    }

    /// Evaluate the unpacked dimensions where their declaration was written.
    pub(super) fn declared_dimensions(
        &self,
        symbol: SymbolId,
        enclosing: &[(SymbolId, ClassArgument)],
        depth: usize,
    ) -> Vec<UnpackedDimension> {
        let scope = self.symbols[symbol].scope;
        let constants = ConstantBindings::default();
        self.dimensions_of(symbol)
            .iter()
            .rev()
            .map(|node| {
                if let Some(key) = self.dimension_key(symbol, node) {
                    return UnpackedDimension::IndexType(self.substituted(key, enclosing, depth));
                }
                self.read_in(scope, enclosing, &constants, None, |evaluator| {
                    evaluator.array_dimension(node)
                })
                .map_or(UnpackedDimension::Unknown, UnpackedDimension::from)
            })
            .collect()
    }

    /// Read each packed bound in the lexical scope and specialization
    /// where that dimension was written. Keep unresolved bounds for later
    /// substitution rather than guessing an extent.
    pub(super) fn packed_dimensions(
        &self,
        dimensions: &[PackedDimension],
        enclosing: &[(SymbolId, ClassArgument)],
    ) -> Vec<PackedDimension> {
        dimensions
            .iter()
            .map(|dimension| {
                let PackedDimension::Written { scope, node } = dimension else {
                    return dimension.clone();
                };
                self.read_in(
                    *scope,
                    enclosing,
                    &ConstantBindings::default(),
                    None,
                    |evaluator| evaluator.range_of(node),
                )
                .map_or_else(|| dimension.clone(), PackedDimension::Known)
            })
            .collect()
    }

    fn concrete_type(&self, reference: &TypeRef) -> Option<DataType> {
        let scope = match &reference.name {
            TypeName::Inline { scope, .. } => *scope,
            TypeName::Resolved(_) => self.unit,
            _ => return None,
        };
        self.read_in(
            scope,
            &reference.arguments,
            &ConstantBindings::default(),
            None,
            |evaluator| {
                // The underlying type already includes its own dimensions.
                // Apply only the outer dimensions accumulated while following aliases.
                let (ty, rank, range) = match &reference.name {
                    TypeName::Inline { node, .. } => {
                        let rank = node
                            .child_node(DATA_TYPE)
                            .as_ref()
                            .unwrap_or(node)
                            .child_nodes(DIMENSION)
                            .count();
                        (evaluator.type_in(node)?, rank, node.text_range())
                    }
                    TypeName::Resolved(ty) => {
                        let element = ty.array().map_or(ty.as_ref(), |a| a.base_element());
                        let rank = resolved_packed_dimensions(element).len();
                        (
                            element.clone(),
                            rank,
                            TextRange::new(TextSize::from(0), TextSize::from(0)),
                        )
                    }
                    _ => return None,
                };
                let outer = reference.shape.packed.get(rank..)?;
                let ranges = outer
                    .iter()
                    .rev()
                    .map(|dimension| match dimension {
                        PackedDimension::Known(range) => Some(*range),
                        PackedDimension::Written { .. } => None,
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some(evaluator.resign(ty, None, &ranges, range))
            },
        )
        .filter(|ty| !matches!(ty, DataType::Error | DataType::Named(_)))
    }

    /// Read each actual in the specialization that contains the assignment.
    pub(super) fn substituted_bindings(
        &self,
        bindings: &[(SymbolId, ClassArgument)],
        enclosing: &[(SymbolId, ClassArgument)],
    ) -> ClassBindings {
        self.substitute_bindings(bindings, enclosing, 0, Substitution::Concrete)
    }

    pub(super) fn substitute_bindings(
        &self,
        bindings: &[(SymbolId, ClassArgument)],
        enclosing: &[(SymbolId, ClassArgument)],
        depth: usize,
        substitution: Substitution,
    ) -> ClassBindings {
        bindings
            .iter()
            .map(|(id, arg)| {
                (
                    *id,
                    self.substituted_argument(*id, arg, enclosing, depth, substitution),
                )
            })
            .collect()
    }

    fn substituted_argument(
        &self,
        parameter: SymbolId,
        arg: &ClassArgument,
        enclosing: &[(SymbolId, ClassArgument)],
        depth: usize,
        substitution: Substitution,
    ) -> ClassArgument {
        match arg {
            ClassArgument::Type(ty) => {
                ClassArgument::Type(self.substitute_type(ty, enclosing, depth, substitution))
            }
            ClassArgument::Value { scope, expr } => self
                .read_in(
                    *scope,
                    enclosing,
                    &ConstantBindings::default(),
                    None,
                    |evaluator| {
                        let declared = self.parameter_type(parameter, evaluator);
                        let stream = match &declared {
                            None => evaluator.untyped_stream(expr),
                            Some(_) => None,
                        };
                        let (ty, value) = match stream {
                            Some(read) => (read.ty, read.value),
                            None => {
                                let ty = declared.unwrap_or_else(|| evaluator.type_of(expr));
                                let value = evaluator.evaluate(expr, Some(&ty));
                                (ty, value)
                            }
                        };
                        Some(Binding::constant(ty, value?))
                    },
                )
                .map_or_else(|| arg.clone(), ClassArgument::Constant),
            ClassArgument::Constant(_) => arg.clone(),
        }
    }

    /// Header entries can share the preceding entry's written type.
    fn parameter_type(
        &self,
        parameter: SymbolId,
        evaluator: &mut Evaluator<'_>,
    ) -> Option<crate::typing::DataType> {
        let declared = &self.symbols[parameter];
        let class = self.scopes[declared.scope].element?;
        let header = self.elements[class].node.child_node(PARAM_DECL)?;
        let mut ty = None;
        for entry in header.child_nodes(PARAM_DECL) {
            if entry
                .first_token()
                .is_some_and(|t| matches!(t.kind(), KW_parameter | KW_localparam))
            {
                ty = None;
            }
            ty = evaluator.type_in(&entry).or(ty);
            if entry
                .text_range()
                .contains(declared.node.text_range().start)
            {
                return ty;
            }
        }
        None
    }
}

/// Declarations evaluated together. Both headers of a method comparison
/// share these bindings so an enum or packed struct retains its declaration
/// identity through every alias (IEEE 1800 §6.18, §6.22.1).
pub(super) type ConstantBindings = RefCell<BTreeMap<SymbolId, Binding>>;

/// One expression can ask for the same dependency many times, for its
/// type and its value. Keep failures local to this evaluation so a later
/// dimension can retry a dependency with the full depth budget.
#[derive(Default)]
struct Evaluation {
    active: RefCell<BTreeSet<SymbolId>>,
    failed: RefCell<BTreeSet<SymbolId>>,
}

/// Resolve names in a value argument by symbol identity. In particular a
/// method formal that shadows a class parameter cannot borrow its value.
struct ArgumentScope<'a> {
    builder: &'a Builder,
    scope: ScopeId,
    enclosing: &'a [(SymbolId, ClassArgument)],
    depth: usize,
    constants: &'a ConstantBindings,
    evaluation: &'a Evaluation,
    /// A reading of what is constant whatever the instantiation, for
    /// `constant_in`.
    strict: Option<Strict<'a>>,
}

/// How `constant_in` reads: each name as it is declared where it is used,
/// and nothing that elaboration alone gives a scope.
#[derive(Clone, Copy)]
struct Strict<'a> {
    /// Where the expression is written: a declaration that follows it is
    /// not visible to it (IEEE 1800 §6.5, §26.3).
    used: Use,
    /// Only the first, lexical lookup in a header sees the method's
    /// formals. A declaration reached through it sees its own scope.
    shadowed: &'a dyn Fn(&str) -> bool,
    /// Set when the reading asks the scope for its scale of time or its
    /// delay corner. The initializer of a parameter the reading names sets
    /// it too.
    elaborated: &'a Cell<bool>,
}

impl ArgumentScope<'_> {
    fn asks_elaboration(&self) {
        if let Some(strict) = self.strict {
            strict.elaborated.set(true);
        }
    }

    /// What the scope rules read the simple name `name` as: for a strict
    /// reading, as it is declared where it is used. `None` when a strict
    /// reading cannot tell, the search having passed a class with a base
    /// whose members are not read. A specialization can give that base a
    /// member of the name, which hides what is declared further out (IEEE
    /// 1800 §8.15, §8.25).
    fn find(&self, tables: &Tables<'_>, name: &str) -> Option<Result<SymbolId, Miss>> {
        if self.depth == 0 && self.strict.is_some_and(|strict| (strict.shadowed)(name)) {
            return None;
        }
        let used = self.strict.map(|strict| strict.used);
        let found = lookup(tables, self.scope, name, used).map(|(symbol, _)| symbol);
        let scopes = &self.builder.scopes;
        let holds = |scope: ScopeId, symbol: SymbolId| {
            scopes[scope].symbols.get(name) == Some(&symbol)
                || scopes[scope]
                    .element
                    .is_some_and(|class| tables.inherited_class_member(class, name) == Some(symbol))
        };
        let unread = self.strict.is_some()
            && std::iter::successors(Some(self.scope), |&scope| scopes[scope].parent)
                .take_while(|&scope| !found.as_ref().is_ok_and(|&symbol| holds(scope, symbol)))
                .any(|scope| self.builder.unread_base(scope));
        (!unread).then_some(found)
    }

    /// Resolve a constant or type named in a dimension or type declaration.
    /// A method header can qualify the name with `$unit` (§3.12.1), a
    /// package (§26.6) or a class (§8.15, §8.24). The segments alone do
    /// not identify a specialization of a generic class (§8.25).
    fn symbol(&self, path: &[&str]) -> Option<SymbolId> {
        let tables = self.builder.tables();
        let (&first, rest) = path.split_first()?;
        let mut members = rest.iter().map(|name| identifier_key(name));
        let mut symbol = match (first, self.strict) {
            ("$unit", Some(strict)) => {
                lookup(
                    &tables,
                    self.builder.unit,
                    members.next()?,
                    Some(strict.used),
                )
                .ok()?
                .0
            }
            _ => {
                let name = identifier_key(first);
                match self.find(&tables, name)? {
                    Ok(symbol) => symbol,
                    // A prefix the scope rules do not resolve is a package (§23.7.1).
                    Err(Miss::NotFound | Miss::DeclaredLater(_)) if !rest.is_empty() => {
                        *self.builder.packages.get(name)?
                    }
                    Err(_) => return None,
                }
            }
        };
        for name in members {
            // A class alias can qualify a member just as the class itself
            // can (§6.18, §8.15). Bound nested qualifiers in cyclic paths
            // such as `typedef D::K D`; plain alias chains stay iterative.
            if self.strict.is_some()
                && matches!(tables.symbols[symbol].kind, SymbolKind::Typedef { .. })
            {
                if self.depth > 32 {
                    return None;
                }
                symbol = self.follow_aliases(symbol)?;
            }
            let SymbolKind::Element(element) = tables.symbols[symbol].kind else {
                return None;
            };
            let owner = &tables.elements[element];
            symbol = match owner.kind {
                ElementKind::Package => super::exported(&tables, element, name)?,
                ElementKind::Class
                    if self.strict.is_some() && !self.builder.in_generic_class(owner.scope) =>
                {
                    tables.class_member(element, name)?
                }
                _ => return None,
            };
        }
        Some(symbol)
    }

    /// A declaration's type and initializer see its own scope and imports.
    fn at_declaration(&self, symbol: SymbolId) -> Self {
        let declared = &self.builder.symbols[symbol];
        Self {
            depth: self.depth + 1,
            scope: declared.scope,
            strict: self.strict.map(|strict| Strict {
                used: Use::at(declared.file, &declared.node),
                ..strict
            }),
            ..*self
        }
    }

    /// Follow plain aliases (§6.18) without consuming the recursion budget
    /// for expressions. Stop at any declaration that adds dimensions so
    /// the evaluator reads them in that declaration's scope.
    fn follow_aliases(&self, mut symbol: SymbolId) -> Option<SymbolId> {
        let mut seen = BTreeSet::new();
        while matches!(
            self.builder.symbols[symbol].kind,
            SymbolKind::Typedef { .. }
        ) {
            let alias = TypedefDecl::cast(self.builder.symbols[symbol].node.clone())?;
            let Some(ty) = alias.data_type() else {
                return Some(symbol);
            };
            let Some(path) = ty.type_name() else {
                return Some(symbol);
            };
            if ty.syntax().text_range() != path.syntax().text_range()
                || alias.dimensions().next().is_some()
            {
                return Some(symbol);
            }
            if !seen.insert(symbol) {
                return None;
            }
            let segments: Vec<_> = path.segments().collect();
            let names: Vec<_> = segments.iter().map(String::as_str).collect();
            symbol = self.at_declaration(symbol).symbol(&names)?;
        }
        Some(symbol)
    }

    /// Evaluate in the declaration's scope. A failed reading (including
    /// one that ran out of depth) says nothing about a later lookup.
    fn evaluate_binding(&self, symbol: SymbolId) -> Option<Binding> {
        let declared = &self.builder.symbols[symbol];
        let reader = self.at_declaration(symbol);
        let mut diagnostics = Diagnostics::new();
        let mut evaluator = Evaluator::new(&reader, &mut diagnostics);
        let value = if let Some(alias) = TypedefDecl::cast(declared.node.clone()) {
            Binding::Type(super::method_types::typedef(&mut evaluator, &alias)?)
        } else {
            let param = ParamAssign::cast(declared.node.clone())?;
            // The declaration that holds the assignment gives its type.
            let start = declared.node.text_range().start;
            let mut holder = self.builder.files[declared.file].parse.syntax();
            while !(holder.kind() == PARAM_DECL
                && holder
                    .child_nodes(PARAM_ASSIGN)
                    .any(|assign| assign == declared.node))
            {
                holder = holder.child_at(start)?;
            }
            let ty = evaluator.type_in(&holder);
            evaluator.parameter(&param, ty.as_ref(), None, false)?.1
        };
        // Never reuse a value evaluated with the default time scale or
        // delay corner in a later dimension.
        if !diagnostics.is_empty() || self.strict.is_some_and(|strict| strict.elaborated.get()) {
            return None;
        }
        Some(value)
    }
}

impl Resolver for ArgumentScope<'_> {
    fn time_scale(&self) -> TimeScale {
        self.asks_elaboration();
        TimeScale::DEFAULT
    }

    fn delay_corner(&self) -> DelayCorner {
        self.asks_elaboration();
        DelayCorner::Typ
    }

    fn lookup(&self, path: &[&str]) -> Option<Binding> {
        if self.depth > 32 || self.strict.is_some_and(|strict| strict.elaborated.get()) {
            return None;
        }
        let symbol = self.symbol(path)?;
        if let Some((_, arg)) = self.enclosing.iter().find(|(id, _)| *id == symbol) {
            return match arg {
                ClassArgument::Constant(value) => Some(value.clone()),
                _ => None,
            };
        }
        let declared = &self.builder.symbols[symbol];
        let symbol = match declared.kind {
            SymbolKind::Typedef { .. } if self.strict.is_some() => {
                let target = self.follow_aliases(symbol)?;
                matches!(
                    self.builder.symbols[target].kind,
                    SymbolKind::Typedef { .. }
                )
                .then_some(target)?
            }
            SymbolKind::Param { local }
                if local
                    || matches!(
                        self.builder.scopes[declared.scope].kind,
                        ScopeKind::Unit | ScopeKind::Package
                    ) =>
            {
                symbol
            }
            _ => return None,
        };
        if let Some(value) = self.constants.borrow().get(&symbol) {
            return Some(value.clone());
        }
        // A type or initializer can refer back to its own declaration.
        // End the cycle check even when evaluation fails.
        if self.evaluation.failed.borrow().contains(&symbol)
            || !self.evaluation.active.borrow_mut().insert(symbol)
        {
            return None;
        }
        let value = self.evaluate_binding(symbol);
        self.evaluation.active.borrow_mut().remove(&symbol);
        let Some(value) = value else {
            self.evaluation.failed.borrow_mut().insert(symbol);
            return None;
        };
        self.constants.borrow_mut().insert(symbol, value.clone());
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typing::Value;
    use iapyx_value::Sign;

    #[test]
    fn declared_dimensions_share_bindings_but_retry_failed_dependencies() {
        let mut source = String::from("localparam W0 = 4;");
        for i in 1..=33 {
            source.push_str(&format!(" localparam W{i} = W{};", i - 1));
        }
        // Innermost first. W33 runs out of depth at W0. Reading W1 directly
        // can retry it, and the outer W33 can then reuse the binding of W1.
        source.push_str(" int a[W33][W1][W33];");
        let builder = Builder::collect(vec![crate::names::SourceFile::systemverilog(
            "t.sv", source,
        )]);
        let symbol = builder.scopes[builder.unit].symbols["a"];
        let four =
            UnpackedDimension::Evaluated(ArrayDimension::Fixed(crate::typing::Range::new(0, 3)));
        assert_eq!(
            builder.declared_dimensions(symbol, &[], 0),
            [UnpackedDimension::Unknown, four.clone(), four]
        );
    }

    #[test]
    fn common_bindings_distinguish_constant_class_arguments() {
        let specialized = |value| {
            let argument =
                Binding::constant(DataType::integer(), Value::int(value, 32, Sign::Signed));
            ClassArgument::Type(TypeRef {
                name: TypeName::Symbol(1),
                shape: ArrayShape::default(),
                arguments: vec![(2, ClassArgument::Constant(argument))],
            })
        };
        let zero = vec![(0, specialized(0))];
        let one = vec![(0, specialized(1))];
        assert_eq!(Builder::agreed(zero.clone(), &zero), zero);
        assert!(Builder::agreed(zero, &one).is_empty());
    }

    /// The type each instance of the module `element` gives its type
    /// parameter `parameter`, spelled once each typedef and type parameter
    /// it is written through is replaced by what it names, with the
    /// hierarchical name of the instance.
    fn given_types(source: &str, element: &str, parameter: &str) -> Vec<(String, String)> {
        let mut builder = Builder::collect(vec![crate::names::SourceFile::systemverilog(
            "t.sv", source,
        )]);
        builder.resolve();
        assert!(builder.diagnostics.is_empty(), "{:?}", builder.diagnostics);
        let SymbolKind::Element(element) = builder.symbols[builder.definitions[element]].kind
        else {
            panic!("`{element}` is no design element");
        };
        let scope = builder.elements[element].scope;
        let parameter = builder.scopes[scope].symbols[parameter];
        let mut given: Vec<_> = builder
            .instance_parameter_bindings(scope)
            .into_iter()
            .map(|(site, bindings)| {
                let mut path: Vec<_> =
                    std::iter::successors(site, |&id| builder.instances[id].parent)
                        .map(|id| builder.instances[id].name.clone())
                        .collect();
                path.reverse();
                let ty = bindings
                    .iter()
                    .find(|(id, _)| *id == parameter)
                    .and_then(|(_, argument)| argument.as_type())
                    .map(|ty| builder.substituted(ty, &[], 0))
                    .and_then(|ty| builder.spelled_type(&ty));
                (path.join("."), ty.unwrap_or_else(|| "?".to_owned()))
            })
            .collect();
        given.sort();
        given
    }

    #[test]
    fn a_held_override_gives_the_type_its_specialized_qualifier_selects() {
        // `T::Inner#(X)::TD` in an override names `TD` in the specialization
        // of `Inner` the assignment writes (IEEE 1800 §6.20.3, §8.25.1): the
        // type the instance is given is the one the argument names, which a
        // built-in type shows only here, a value of it having no member to
        // read. The empty assignment gives the default, and an argument that
        // forwards a type parameter of the instantiating element gives what
        // each instance of that element gives the parameter.
        let program = |header: &str, body: &str, top: &str| {
            format!(
                "class Outer;\n\
                 class Inner #(type X = int); typedef X TD; endclass\n\
                 endclass\n\
                 module child #(type U = int); U v; endmodule\n\
                 module m #(type T = Outer{header}); {body} endmodule\n\
                 module top; {top} endmodule\n"
            )
        };
        let given = |header: &str, body: &str, top: &str| {
            given_types(&program(header, body, top), "child", "U")
        };
        let named = |path: &str, ty: &str| (path.to_owned(), ty.to_owned());
        assert_eq!(
            given("", "child #(.U(T::Inner#(byte)::TD)) u();", "m a();"),
            [named("$root.top.a.u", "byte")]
        );
        assert_eq!(
            given("", "child #(.U(T::Inner#()::TD)) u();", "m a();"),
            [named("$root.top.a.u", "int")]
        );
        assert_eq!(
            given(
                "",
                "child #(.U(T::Inner#(byte)::TD)) u1(); child #(.U(T::Inner#(int)::TD)) u2();",
                "m a();"
            ),
            [
                named("$root.top.a.u1", "byte"),
                named("$root.top.a.u2", "int")
            ]
        );
        assert_eq!(
            given(
                ", type A = byte",
                "child #(.U(T::Inner#(A)::TD)) u();",
                "m a(); m #(.A(int)) b();"
            ),
            [
                named("$root.top.a.u", "byte"),
                named("$root.top.b.u", "int")
            ]
        );
    }
}
