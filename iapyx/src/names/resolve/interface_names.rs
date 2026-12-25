//! The names an interface class inherits from the interface classes it
//! extends (IEEE 1800 §8.26.3, §8.26.6). A parameter or type name inherited
//! from two different interface classes shall be overridden by a declaration
//! of the inheriting class (§8.26.6.2). One interface class reached in more
//! than one way is inherited once, unless the ways give it different
//! specializations (§8.26.6.3).

use super::{
    Builder, ClassArgument, ElementId, Substitution, SymbolId, SymbolKind, TypeName, TypeRef,
};
use crate::names::build::ClassBindings;
use iapyx_syntax::syntax::{SyntaxElement, SyntaxNode, SyntaxToken};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// What a parameter of a specialization is given, when that is plain enough
/// to tell two specializations apart.
#[derive(Clone, PartialEq)]
enum Plain {
    /// A built-in type written as one keyword.
    Keyword(String),
    /// The value of an integral constant.
    Integer(i128),
}

/// One declaration an interface class holds under a name.
#[derive(Clone)]
struct Origin {
    /// The declaration.
    symbol: SymbolId,
    /// The interface class that declares it.
    class: ElementId,
    /// What that class is specialized with, one entry for each parameter in
    /// the order of its header; `None` where it is not plain.
    specialization: Vec<Option<Plain>>,
}

impl Origin {
    /// Whether the two are one declaration. Specializations are told apart
    /// only where a parameter is plainly given two different things, so that
    /// no legal diamond is reported.
    fn same(&self, other: &Self) -> bool {
        self.symbol == other.symbol
            && !self
                .specialization
                .iter()
                .zip(&other.specialization)
                .any(|(a, b)| matches!((a, b), (Some(a), Some(b)) if a != b))
    }
}

/// The names of an interface class, its own and the ones it inherits.
type Members = BTreeMap<String, Vec<Origin>>;

/// The members of each specialization of an interface class already read.
type Read = HashMap<ElementId, Vec<(ClassBindings, Rc<Members>)>>;

impl Builder {
    /// Report each parameter or type name an interface class inherits from
    /// two different declarations and does not override (§8.26.6.2).
    pub(super) fn check_interface_names(&mut self) {
        let mut read = Read::new();
        for element in 0..self.elements.len() {
            if !self.elements[element].interface_class {
                continue;
            }
            let mut conflicts = Vec::new();
            // A generic class is checked for what every specialization of
            // it inherits, so its own parameters are given nothing: a
            // default would tell apart bases that an override makes one.
            let unknown: ClassBindings = self
                .overridable_parameters(element)
                .into_iter()
                .map(|parameter| (parameter, ClassArgument::Type(TypeRef::unknown())))
                .collect();
            self.interface_members(
                element,
                &unknown,
                &mut read,
                &mut Vec::new(),
                &mut conflicts,
            );
            let file = self.elements[element].file;
            let site = self.class_name_site(element);
            for message in conflicts {
                self.error(file, site, message);
            }
        }
    }

    /// The members of the interface class `class` specialized with
    /// `bindings`, adding to `conflicts` what `class` itself fails to
    /// override. A name in conflict is handed on once, so a class that
    /// extends `class` is not reported for it again.
    fn interface_members(
        &self,
        class: ElementId,
        bindings: &[(SymbolId, ClassArgument)],
        read: &mut Read,
        path: &mut Vec<ElementId>,
        conflicts: &mut Vec<String>,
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
            let mut specialization = Vec::new();
            self.bind_parameters(base, &given, &[], &mut specialization);
            let inherited =
                self.interface_members(base, &specialization, read, path, &mut Vec::new());
            for (name, origins) in inherited.iter() {
                let held = members.entry(name.clone()).or_default();
                for origin in origins {
                    if !held.iter().any(|other| other.same(origin)) {
                        held.push(origin.clone());
                    }
                }
            }
        }
        path.pop();

        let specialization: Vec<_> = self
            .class_parameters(class)
            .into_iter()
            .map(|parameter| self.plain_argument(parameter, bindings))
            .collect();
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
                conflicts.push(self.collision_message(class, name, origins));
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

    /// What `bindings` gives `parameter`, when it is plain.
    fn plain_argument(
        &self,
        parameter: SymbolId,
        bindings: &[(SymbolId, ClassArgument)],
    ) -> Option<Plain> {
        let (_, argument) = bindings.iter().find(|(id, _)| *id == parameter)?;
        match argument {
            ClassArgument::Type(ty) => {
                let TypeName::Inline { node, .. } = &ty.name else {
                    return None;
                };
                if !ty.shape.packed.is_empty() || !ty.shape.unpacked.is_empty() {
                    return None;
                }
                let keyword = only_token(node)?;
                // `logic` and `reg` are one type, as `real` and `realtime`
                // are (§6.11.2, §6.12).
                let keyword = match keyword.as_str() {
                    "reg" => "logic",
                    "realtime" => "real",
                    "bit" | "logic" | "byte" | "shortint" | "int" | "longint" | "integer"
                    | "time" | "real" | "shortreal" | "string" | "chandle" | "event" => &keyword,
                    _ => return None,
                };
                Some(Plain::Keyword(keyword.to_string()))
            }
            // A constant is already converted to the type of its parameter
            // (§6.20.2).
            ClassArgument::Constant(binding) => binding.value()?.to_i128().map(Plain::Integer),
            ClassArgument::Value { .. } => None,
        }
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

/// The tokens of `node` besides trivia.
fn tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> {
    std::iter::once(node.clone())
        .chain(node.descendants())
        .flat_map(|node| node.children_with_tokens())
        .filter_map(|element| match element {
            SyntaxElement::Token(token) if !token.is_trivia() => Some(token),
            _ => None,
        })
}

/// The text of `node` when it holds one token besides trivia.
fn only_token(node: &SyntaxNode) -> Option<String> {
    let mut tokens = tokens(node);
    let token = tokens.next()?;
    tokens.next().is_none().then(|| token.text().to_string())
}
