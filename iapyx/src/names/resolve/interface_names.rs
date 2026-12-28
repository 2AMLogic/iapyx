//! The names an interface class inherits from the interface classes it
//! extends (IEEE 1800 §8.26.3, §8.26.6). A parameter or type name inherited
//! from two different interface classes shall be overridden by a declaration
//! of the inheriting class (§8.26.6.2). One interface class reached in more
//! than one way is inherited once, unless the ways give it different
//! specializations (§8.26.6.3): two actuals tell the specializations apart
//! where the resolver knows them unequal, a built-in type, a constant, a
//! typedef or a class with what it is given (§6.18, §8.25.1).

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
    /// Whether the two are one declaration. Specializations are told apart
    /// only by a pair of known, unequal actuals (§8.26.6.3), so that no legal
    /// diamond is reported.
    fn same(&self, builder: &Builder, other: &Self) -> bool {
        self.symbol == other.symbol
            && !builder.different_specializations(
                self.class,
                &self.specialization,
                &other.specialization,
                0,
            )
    }
}

/// The names of an interface class, its own and the ones it inherits.
type Members = BTreeMap<String, Vec<Origin>>;

/// The members of each specialization of an interface class already read.
type Read = HashMap<ElementId, Vec<(ClassBindings, Rc<Members>)>>;

/// The collisions each interface class fails to override, each once.
pub(in crate::names) type Conflicts = BTreeMap<ElementId, BTreeSet<String>>;

impl Builder {
    /// Report each parameter or type name an interface class inherits from
    /// two different declarations and does not override (§8.26.6.2). A
    /// generic class is read for what every specialization of it inherits,
    /// and the type parameters of the element it is declared in are given
    /// nothing; what one specialization, or one instantiation, alone
    /// inherits is read where the design uses it, in
    /// `check_used_interface_names`.
    pub(super) fn check_interface_names(&mut self) {
        let mut read = Read::new();
        let mut conflicts = Conflicts::new();
        for element in 0..self.elements.len() {
            if !self.elements[element].interface_class {
                continue;
            }
            // A generic class is checked for what every specialization of
            // it inherits, so its own parameters are given nothing: a
            // default would tell apart bases that an override makes one. So
            // is a type parameter of the element the class is declared in,
            // which each instantiation of that element gives (§6.20.3).
            let nothing =
                |parameter: SymbolId| (parameter, ClassArgument::Type(TypeRef::unknown()));
            let outer = self.interface_outer(element, &[]);
            let mut bindings = outer.to_vec();
            bindings.extend(
                self.overridable_parameters(element)
                    .into_iter()
                    .map(nothing),
            );
            self.interface_members(
                element,
                &bindings,
                &outer,
                &mut read,
                &mut Vec::new(),
                &mut conflicts,
            );
        }
        self.report_interface_conflicts(&conflicts);
        self.interface_conflicts = conflicts;
    }

    /// Report, in each interface class, the names one specialization of it
    /// alone inherits from two declarations or two specializations, and does
    /// not override (§8.26.6.2, §8.26.6.3). The declaration of a generic
    /// class does not say which specializations the design uses, so those
    /// are read here, once the design's receivers are known: each
    /// specialization of the class the design uses, as a handle, a typedef,
    /// a typed constructor call, an actual or the base of a class names it
    /// (`found`); each one an `implements` clause names, in every
    /// specialization of the class that writes the clause; and each one the
    /// instantiation of the element the class is declared in gives its type
    /// parameters (§6.20.3). What the first reading reported is not
    /// reported again.
    pub(super) fn check_used_interface_names(
        &mut self,
        found: &BTreeMap<ElementId, Vec<ClassBindings>>,
    ) {
        let mut read = Read::new();
        let mut conflicts = Conflicts::new();
        for (class, uses) in found {
            if !self.elements[*class].interface_class {
                continue;
            }
            for bindings in uses {
                self.read_used_interface(*class, bindings.clone(), &mut read, &mut conflicts);
            }
        }
        for element in 0..self.elements.len() {
            if !self.elements[element].interface_class
                || self.enclosing_type_parameters(element).is_empty()
            {
                continue;
            }
            // The body of a module with a type parameter is elaborated in
            // each of its instantiations (§6.20.3, §23.3.2.1), so the class
            // is read with what each gives the parameters. An instantiation
            // that gives the same as one read needs no second reading.
            let nothing =
                |parameter: SymbolId| (parameter, ClassArgument::Type(TypeRef::unknown()));
            let own: ClassBindings = self
                .overridable_parameters(element)
                .into_iter()
                .map(nothing)
                .collect();
            let mut seen: Vec<ClassBindings> = Vec::new();
            for (_, given) in self.instance_parameter_bindings(self.elements[element].scope) {
                if seen.contains(&given) {
                    continue;
                }
                let mut bindings = given;
                bindings.extend(own.iter().cloned());
                seen.push(bindings.clone());
                self.read_used_interface(element, bindings, &mut read, &mut conflicts);
            }
        }
        for element in 0..self.elements.len() {
            let scope = self.elements[element].scope;
            let implemented = &self.elements[element].implemented;
            if implemented.is_empty() {
                continue;
            }
            for &(interface, ref arguments, _) in implemented {
                self.used_specializations(scope, found, |_, enclosing| {
                    let bindings = self.specialization_bindings(interface, arguments, enclosing);
                    self.read_used_interface(interface, bindings, &mut read, &mut conflicts);
                });
            }
        }
        // What the first reading reported is not reported again.
        let reported = &self.interface_conflicts;
        let fresh = conflicts
            .into_iter()
            .map(|(class, messages)| {
                let known = reported.get(&class);
                let messages = messages
                    .into_iter()
                    .filter(|message| !known.is_some_and(|known| known.contains(message)))
                    .collect();
                (class, messages)
            })
            .filter(|(_, messages): &(ElementId, BTreeSet<String>)| !messages.is_empty())
            .collect();
        self.report_interface_conflicts(&fresh);
    }

    /// Read the interface class `class` specialized with `bindings`,
    /// recording what that specialization fails to override.
    fn read_used_interface(
        &self,
        class: ElementId,
        bindings: ClassBindings,
        read: &mut Read,
        conflicts: &mut Conflicts,
    ) {
        let outer = self.interface_outer(class, &bindings);
        self.interface_members(class, &bindings, &outer, read, &mut Vec::new(), conflicts);
    }

    /// Report each collision at the name of the interface class it arises in.
    fn report_interface_conflicts(&mut self, conflicts: &Conflicts) {
        for (element, messages) in conflicts {
            let file = self.elements[*element].file;
            let site = self.class_name_site(*element);
            for message in messages {
                self.error(file, site, message.clone());
            }
        }
    }

    /// What the type parameters of the module, the interface or the program
    /// the class `element` is declared in are given (IEEE 1800 §6.20.3):
    /// what `bindings` gives them, else nothing, as each instantiation of
    /// the element gives them and the class is read before any does.
    fn interface_outer(
        &self,
        element: ElementId,
        bindings: &[(SymbolId, ClassArgument)],
    ) -> ClassBindings {
        self.enclosing_type_parameters(element)
            .into_iter()
            .map(|parameter| {
                bindings.iter().find(|(id, _)| *id == parameter).map_or(
                    (parameter, ClassArgument::Type(TypeRef::unknown())),
                    |(_, given)| (parameter, given.clone()),
                )
            })
            .collect()
    }

    /// The members of the interface class `class` specialized with
    /// `bindings`, recording in `conflicts` what `class` itself fails to
    /// override in that specialization: a collision that arises in one
    /// specialization of a generic class alone is read where a class that
    /// extends the specialization is. `outer` gives nothing to each type
    /// parameter of the element the class checked is declared in. A name in
    /// conflict is handed on once, so a class that extends `class` is not
    /// reported for it again.
    fn interface_members(
        &self,
        class: ElementId,
        bindings: &[(SymbolId, ClassArgument)],
        outer: &[(SymbolId, ClassArgument)],
        read: &mut Read,
        path: &mut Vec<ElementId>,
        conflicts: &mut Conflicts,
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
                self.interface_members(base, &specialization, outer, read, path, conflicts);
            for (name, origins) in inherited.iter() {
                let held = members.entry(name.clone()).or_default();
                for origin in origins {
                    if !held.iter().any(|other| other.same(self, origin)) {
                        held.push(origin.clone());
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
            if origins.len() < 2 || origins.iter().all(|origin| self.is_method(origin.symbol)) {
                continue;
            }
            // Only a parameter or type declaration overrides the collision.
            if own.get(name).is_none_or(|&symbol| self.is_method(symbol)) {
                conflicts
                    .entry(class)
                    .or_default()
                    .insert(self.collision_message(class, name, origins));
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

    /// The type parameters of the module, the interface or the program the
    /// class `element` is declared in (IEEE 1800 §6.20.3).
    fn enclosing_type_parameters(&self, element: ElementId) -> Vec<SymbolId> {
        let mut scope = self.scopes[self.elements[element].scope].parent;
        while let Some(current) = scope {
            match self.scopes[current].element {
                Some(outer) if self.elements[outer].kind.is_instantiated() => {
                    return self.scopes[current]
                        .symbols
                        .values()
                        .copied()
                        .filter(|&symbol| {
                            matches!(
                                self.symbols[symbol].kind,
                                SymbolKind::TypeParam { local: false }
                            )
                        })
                        .collect();
                }
                Some(_) => return Vec::new(),
                None => scope = self.scopes[current].parent,
            }
        }
        Vec::new()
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
