//! The names an interface class inherits from the interface classes it
//! extends (IEEE 1800 §8.26.3, §8.26.6). A parameter or type name inherited
//! from two different interface classes shall be overridden by a declaration
//! of the inheriting class (§8.26.6.2). One interface class reached in more
//! than one way is inherited once, unless the ways give it different
//! specializations (§8.26.6.3): two actuals tell the specializations apart
//! where the resolver knows them unequal, a built-in type, a constant, a
//! typedef or a class with what it is given (§6.18, §8.25.1).

use super::specialization::{ClassUses, TypeRelation};
use super::{
    Builder, ClassArgument, ClassBindings, ElementId, Substitution, SymbolId, SymbolKind, TypeRef,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

/// One declaration an interface class holds under a name.
#[derive(Clone)]
struct Origin {
    /// The declaration.
    symbol: SymbolId,
    /// The interface class that declares it.
    class: ElementId,
    /// What that class is specialized with, its parameters in the order of
    /// its header.
    specialization: Rc<ClassBindings>,
}

impl Origin {
    fn compare(&self, builder: &Builder, other: &Self) -> TypeRelation {
        if self.symbol != other.symbol {
            return TypeRelation::Different;
        }
        builder.compare_specializations(self.class, &self.specialization, &other.specialization, 0)
    }
}

/// The names of an interface class, its own and the ones it inherits.
type Members = BTreeMap<String, Vec<Origin>>;

/// The members of each specialization of an interface class already read.
type Read = HashMap<ElementId, Vec<(ClassBindings, Rc<Members>)>>;

#[derive(Default)]
pub(super) struct InterfaceChecks {
    /// Diagnostics collected across declarations, instances, and used types.
    conflicts: BTreeMap<ElementId, BTreeSet<String>>,
    /// Interface classes with an inherited name whose origins an unresolved
    /// argument might still distinguish (§8.26.6.3).
    pub(super) conditional: BTreeSet<ElementId>,
}

fn unbound(parameter: SymbolId) -> (SymbolId, ClassArgument) {
    (parameter, ClassArgument::Type(TypeRef::unknown()))
}

impl Builder {
    /// Collect each parameter or type name an interface class inherits from
    /// two different declarations and does not override (§8.26.6.2). A
    /// generic class is read for what every specialization of it inherits,
    /// and the parameters of the element it is declared in are given
    /// nothing; what one specialization, or one instantiation, alone
    /// inherits is read where the design uses it, in
    /// `check_used_interface_names`.
    pub(super) fn check_interface_names(&mut self) -> InterfaceChecks {
        let mut read = Read::new();
        let mut checks = InterfaceChecks::default();
        for element in 0..self.elements.len() {
            if !self.elements[element].interface_class {
                continue;
            }
            // A generic class is checked for what every specialization of
            // it inherits, so its own parameters are given nothing: a
            // default would tell apart bases that an override makes one. So
            // is a parameter of the element the class is declared in,
            // which each instantiation of that element gives (§6.20.3).
            let outer = self.interface_outer(element, &[]);
            let mut bindings = outer.to_vec();
            bindings.extend(
                self.overridable_parameters(element)
                    .into_iter()
                    .map(unbound),
            );
            self.interface_members(
                element,
                &bindings,
                &outer,
                &mut read,
                &mut Vec::new(),
                &mut checks,
            );
        }
        checks
    }

    /// Collect, in each interface class, the names one specialization of it
    /// alone inherits from two declarations or two specializations, and does
    /// not override (§8.26.6.2, §8.26.6.3). The declaration of a generic
    /// class does not say which specializations the design uses, so those
    /// are read here, once the design's receivers are known: each
    /// specialization selected by a type use or a class header is in
    /// `found`. Each instance also supplies the parameters of locally
    /// declared interface classes (§6.20.3).
    pub(super) fn check_used_interface_names(
        &self,
        found: &ClassUses,
        checks: &mut InterfaceChecks,
    ) {
        let mut read = Read::new();
        self.read_interface_uses(found, &mut read, checks);
        for element in 0..self.elements.len() {
            if !checks.conditional.contains(&element) {
                continue;
            }
            // The body of a parameterized module is elaborated in
            // each of its instantiations (§6.20.3, §23.3.2.1), so the class
            // is read with what each gives the parameters. An instantiation
            // that gives the same as one read needs no second reading.
            let own: ClassBindings = self
                .overridable_parameters(element)
                .into_iter()
                .map(unbound)
                .collect();
            for mut bindings in self.distinct_instance_bindings(self.elements[element].scope) {
                if bindings.is_empty() {
                    continue;
                }
                bindings.extend(own.iter().cloned());
                self.read_used_interface(element, &bindings, &mut read, checks);
            }
        }
    }

    /// Check the unfinished part of a recursive use with its varying
    /// bindings unknown. Only a comparison that still needs one of those
    /// arguments can leave an inherited name unchecked.
    pub(super) fn has_unfinished_interface_check(&self, uses: &ClassUses) -> bool {
        let mut pending = InterfaceChecks::default();
        self.read_interface_uses(uses, &mut Read::new(), &mut pending);
        !pending.conditional.is_empty()
    }

    fn read_interface_uses(
        &self,
        found: &ClassUses,
        read: &mut Read,
        checks: &mut InterfaceChecks,
    ) {
        for (class, uses) in found {
            if !self.elements[*class].interface_class {
                continue;
            }
            for bindings in uses {
                self.read_used_interface(*class, bindings, read, checks);
            }
        }
    }

    /// Read the interface class `class` specialized with `bindings`,
    /// recording what that specialization fails to override.
    fn read_used_interface(
        &self,
        class: ElementId,
        bindings: &[(SymbolId, ClassArgument)],
        read: &mut Read,
        checks: &mut InterfaceChecks,
    ) {
        let outer = self.interface_outer(class, bindings);
        self.interface_members(class, bindings, &outer, read, &mut Vec::new(), checks);
    }

    /// Report each collision at the name of the interface class it arises in.
    pub(super) fn report_interface_conflicts(&mut self, checks: InterfaceChecks) {
        for (element, messages) in checks.conflicts {
            let file = self.elements[element].file;
            let site = self.class_name_site(element);
            for message in messages {
                self.error(file, site, message);
            }
        }
    }

    /// What the parameters of the module, the interface or the program
    /// the class `element` is declared in are given (IEEE 1800 §6.20.3):
    /// what `bindings` gives them, else nothing, as each instantiation of
    /// the element gives them and the class is read before any does.
    fn interface_outer(
        &self,
        element: ElementId,
        bindings: &[(SymbolId, ClassArgument)],
    ) -> ClassBindings {
        let mut outer = Vec::new();
        self.capture_outer_class_bindings(element, &mut outer, bindings);
        let owner = self.scopes[self.elements[element].scope]
            .parent
            .and_then(|scope| self.element_of(scope))
            .filter(|&id| self.elements[id].kind.is_instantiated());
        if let Some(owner) = owner {
            for &parameter in self.scopes[self.elements[owner].scope].symbols.values() {
                if matches!(
                    self.symbols[parameter].kind,
                    SymbolKind::TypeParam { local: false } | SymbolKind::Param { local: false }
                ) && !outer.iter().any(|(id, _)| *id == parameter)
                {
                    outer.push(unbound(parameter));
                }
            }
        }
        outer
    }

    /// The members of the interface class `class` specialized with
    /// `bindings`, recording in `checks` what `class` itself fails to
    /// override in that specialization: a collision that arises in one
    /// specialization of a generic class alone is read where a class that
    /// extends the specialization is. `outer` carries the enclosing instance's
    /// bindings through every base, including intermediate classes. A name in
    /// conflict is handed on once, so a class that extends `class` is not
    /// reported for it again.
    fn interface_members(
        &self,
        class: ElementId,
        bindings: &[(SymbolId, ClassArgument)],
        outer: &[(SymbolId, ClassArgument)],
        read: &mut Read,
        path: &mut Vec<ElementId>,
        checks: &mut InterfaceChecks,
    ) -> Rc<Members> {
        // The class being checked is read again, for its conflicts.
        if !path.is_empty() {
            let known = read.get(&class).into_iter().flatten();
            if let Some((_, members)) = known.into_iter().find(|(given, _)| given == bindings) {
                return Rc::clone(members);
            }
        }
        path.push(class);
        let mut members = Members::new();
        let mut unresolved = BTreeSet::new();
        let element = &self.elements[class];
        let first = element.base.map(|base| (base, &element.base_arguments));
        let further = element
            .further_bases
            .iter()
            .map(|(base, arguments)| (*base, arguments));
        for (base, arguments) in first.into_iter().chain(further) {
            // A cycle of base classes is reported where it closes.
            if path.contains(&base) || !self.elements[base].interface_class {
                continue;
            }
            let given = self.substitute_bindings(arguments, bindings, 0, Substitution::Concrete);
            let mut specialization = outer.to_vec();
            self.bind_parameters(base, &given, outer, &mut specialization);
            let inherited =
                self.interface_members(base, &specialization, outer, read, path, checks);
            for (name, origins) in inherited.iter() {
                let held = members.entry(name.clone()).or_default();
                for origin in origins {
                    match held.iter().map(|other| other.compare(self, origin)).min() {
                        Some(TypeRelation::Same) => {}
                        Some(TypeRelation::Unresolved) => {
                            unresolved.insert(name.clone());
                        }
                        _ => held.push(origin.clone()),
                    }
                }
            }
        }
        path.pop();

        let specialization: Rc<ClassBindings> = Rc::new(
            self.class_parameters(class)
                .into_iter()
                .filter_map(|parameter| bindings.iter().find(|(id, _)| *id == parameter).cloned())
                .collect(),
        );
        let scope = self.elements[class].scope;
        let own: BTreeMap<_, _> = self.scopes[scope]
            .symbols
            .iter()
            .map(|(name, &symbol)| (name.clone(), symbol))
            .collect();
        for (name, origins) in &mut members {
            if origins.iter().all(|origin| self.is_method(origin.symbol)) {
                continue;
            }
            // Only a parameter or type declaration overrides the collision.
            if own.get(name).is_none_or(|&symbol| self.is_method(symbol)) {
                if unresolved.contains(name) {
                    checks.conditional.insert(class);
                }
                if origins.len() > 1 {
                    checks
                        .conflicts
                        .entry(class)
                        .or_default()
                        .insert(self.collision_message(class, name, origins));
                }
            }
            origins.truncate(1);
        }
        for (name, symbol) in own {
            members.insert(
                name,
                vec![Origin {
                    symbol,
                    class,
                    specialization: specialization.clone(),
                }],
            );
        }
        let members = Rc::new(members);
        read.entry(class)
            .or_default()
            .push((bindings.to_vec(), Rc::clone(&members)));
        members
    }

    fn is_method(&self, symbol: SymbolId) -> bool {
        matches!(
            self.symbols[symbol].kind,
            SymbolKind::Function | SymbolKind::Task
        )
    }

    fn collision_message(&self, class: ElementId, name: &str, origins: &[Origin]) -> String {
        let class = &self.elements[class].name;
        let first = &self.elements[origins[0].class].name;
        let second = &self.elements[origins[1].class].name;
        let (from, clauses) = if origins[0].symbol == origins[1].symbol {
            (
                format!("two specializations of interface class `{first}`"),
                "§8.26.6.2, §8.26.6.3",
            )
        } else {
            (
                format!("interface class `{first}` and from interface class `{second}`"),
                "§8.26.6.2",
            )
        };
        format!(
            "interface class `{class}` inherits `{name}` from {from}, and declares no parameter or type `{name}` to override them ({clauses})"
        )
    }
}
