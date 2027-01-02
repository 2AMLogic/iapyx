//! Packages and what imports them (IEEE 1800-2017 clause 26).
//!
//! A package is instantiated nowhere, so the plan holds one scope for each,
//! outside the instance tree and before it: the scope of the package at
//! position `n` of [`Packages::order`] is scope `n`. Its parameters, which
//! are localparams (§6.20.4), and its typedefs are resolved there once, in
//! the names of the package, and every instance that reads one reads that.
//!
//! A name after `pkg::` is looked up in the package alone (§26.3). A name
//! without one is looked up, in each scope around it, among the declarations
//! of the scope, then among its explicit imports, then among the packages it
//! imports by wildcard, before the search goes on outwards (§26.3).

use std::collections::{HashMap, HashSet};

use iapyx_syntax::ast::{self, AstNode, GenerateKind, Item};
use iapyx_syntax::{SyntaxKind, SyntaxNode};

use super::hierarchy::const_fn::{generate_item_declaration, package_item, Declaration, Located};
use super::{loc, Definition, Plan, Scope, ScopeId, ScopeKind};
use crate::design::{Code, Diagnostic, Loc};
use crate::elab::packages::PackageName;
use crate::typing::scope::{identifier_key, qualified};

/// The packages of the design.
#[derive(Clone, Default)]
pub(super) struct Packages {
    /// The definition of each package by its name.
    pub(super) names: HashMap<String, usize>,
    /// The definitions of the packages in source order.
    pub(super) order: Vec<usize>,
    /// The imports written outside every definition, by file.
    unit_imports: Vec<Vec<ast::ImportItem>>,
}

/// What a scope imports under a name.
pub(super) enum Imported {
    Found(Located),
    /// More than one wildcard import supplies the name, from the packages
    /// named here (§26.3).
    Ambiguous(Vec<String>),
}

fn package_name(declaration: &Declaration) -> PackageName {
    match declaration {
        Declaration::Parameter { .. } => PackageName::Constant,
        Declaration::Function { .. } => PackageName::Subroutine,
        _ => PackageName::Unread,
    }
}

/// Gives a scope and, when it declares `name` as a parameter or a typedef,
/// that declaration.
type Read<'r, 'a> = &'r dyn Fn(ScopeId) -> (&'a Scope, Option<Declaration>);

impl Plan {
    /// What an import supplies under `name`, an identifier key, where `at`
    /// reads it in the scope `id`. `None` where a declaration of the plan
    /// hides the import, or none supplies the name.
    pub(in crate::elab) fn imported_name(
        &self,
        id: ScopeId,
        name: &str,
        at: Loc,
    ) -> Option<PackageName> {
        if self.packages.order.is_empty() {
            return None;
        }
        let (scope, declaration) = self.declaration_at(id, name, Some(at))?;
        if matches!(declaration, Declaration::Ambiguous(_)) {
            return Some(PackageName::Constant);
        }
        // A package reads its own names without an import.
        self.is_package_scope(scope)
            .then(|| package_name(&declaration))
    }

    /// Whether the scope is that of a package: those come first.
    pub(super) fn is_package_scope(&self, id: ScopeId) -> bool {
        id < self.packages.order.len()
    }

    /// What `package::name` names where `at` reads it, an error of the name
    /// included. `None` where the design declares no such package.
    pub(in crate::elab) fn qualified_name(
        &self,
        package: &str,
        name: &str,
        at: Loc,
    ) -> Option<PackageName> {
        if !self.declares_package(package) {
            return None;
        }
        let found = self.package_scope(package, Some(at)).and_then(|scope| {
            let key = identifier_key(name);
            self.package_declaration(scope, key, &|id| self.named(id, key, None))
        });
        Some(found.map_or(PackageName::Constant, |(_, found)| package_name(&found)))
    }

    /// Whether the path names a typedef of a package where `at` reads it.
    pub(in crate::elab) fn names_type(&self, id: ScopeId, path: &SyntaxNode, at: Loc) -> bool {
        let found = match qualified(path) {
            Some((package, name)) => self.package_scope(package, Some(at)).and_then(|scope| {
                let key = identifier_key(name);
                self.package_declaration(scope, key, &|id| self.named(id, key, None))
            }),
            None => path
                .child_text(SyntaxKind::PATH_NAME)
                .and_then(|name| self.declaration_at(id, identifier_key(name), Some(at))),
        };
        matches!(
            found,
            Some((
                _,
                Declaration::Parameter {
                    typedef: Some(_),
                    ..
                }
            ))
        )
    }

    pub(super) fn collect_unit_imports(&mut self) {
        self.packages.unit_imports = self
            .files
            .iter()
            .map(|source| {
                source
                    .parse
                    .syntax()
                    .child_nodes(SyntaxKind::MODULE_ITEM)
                    .filter_map(|node| match Item::from_node(node) {
                        Item::Import(import) => Some(import),
                        _ => None,
                    })
                    .flat_map(|import| import.items())
                    .collect()
            })
            .collect();
    }

    /// The definition of each package in source order.
    pub(super) fn package_definitions(&self) -> impl Iterator<Item = usize> + '_ {
        self.packages.order.iter().copied()
    }

    fn package_of(&self, scope: ScopeId) -> Option<&Definition> {
        self.packages
            .order
            .get(scope)
            .map(|&definition| &self.definitions[definition])
    }

    /// The scope of the package `name` where `at` can read it: a package is
    /// compiled before what reads it (§26.3), so it stands before in its
    /// file, or in a file before.
    pub(super) fn package_scope(&self, name: &str, at: Option<Loc>) -> Option<ScopeId> {
        let definition = *self.packages.names.get(identifier_key(name))?;
        let scope = self
            .packages
            .order
            .iter()
            .position(|&id| id == definition)?;
        let package = &self.definitions[definition];
        let declared = loc(package.file, package.node.text_range());
        at.is_none_or(|at| (declared.unit, declared.start) < (at.unit, at.start))
            .then_some(scope)
    }

    /// Whether a package of this name is declared anywhere in the design.
    pub(in crate::elab) fn declares_package(&self, name: &str) -> bool {
        self.packages.names.contains_key(identifier_key(name))
    }

    /// Why `package::name`, read at `at`, names nothing of a package.
    /// `None` where the design declares no such package: the qualifier can
    /// be a class, which elaboration does not read, and where the name is
    /// that of an enumeration of the package, which it does not read either.
    pub(in crate::elab) fn package_error(
        &self,
        package: &str,
        name: &str,
        at: Loc,
    ) -> Option<String> {
        if !self.declares_package(package) {
            return None;
        }
        let Some(scope) = self.package_scope(package, Some(at)) else {
            return Some(format!(
                "the package `{package}` is declared after this use (IEEE 1800 §26.3)"
            ));
        };
        let definition = &self.definitions[self.packages.order[scope]];
        let enumerated = definition.node.descendants().any(|node| {
            node.kind() == SyntaxKind::ENUM_NAME
                && node
                    .first_token_text()
                    .is_some_and(|text| identifier_key(text) == identifier_key(name))
        });
        (!enumerated).then(|| {
            format!("the package `{package}` declares no `{name}` a name can refer to (IEEE 1800 §26.3)")
        })
    }

    /// What `name` is in the package whose scope is `package`: its own
    /// declaration, or one it imports and exports again (§26.6).
    pub(super) fn package_declaration(
        &self,
        package: ScopeId,
        name: &str,
        read: Read<'_, '_>,
    ) -> Option<Located> {
        self.exported(package, name, read, &mut HashSet::new())
    }

    fn exported(
        &self,
        package: ScopeId,
        name: &str,
        read: Read<'_, '_>,
        seen: &mut HashSet<ScopeId>,
    ) -> Option<Located> {
        if !seen.insert(package) {
            return None;
        }
        if let Some(found) = self.own_declaration(package, name, read) {
            return Some(found);
        }
        let definition = self.package_of(package)?;
        for export in exports(definition) {
            let item = export.as_ref().and_then(ast::ImportItem::item);
            if item.is_some_and(|item| identifier_key(item) != name) {
                continue;
            }
            let source = export
                .as_ref()
                .and_then(ast::ImportItem::package)
                .map(|name| self.package_scope(name, None));
            let imported = definition.imports.iter().find_map(|import| {
                let from =
                    self.package_scope(import.package()?, Some(item_loc(definition, import)))?;
                // `export *::*` exports what the package imports from any.
                if source.is_some_and(|source| source != Some(from)) {
                    return None;
                }
                let named = import
                    .item()
                    .map_or(import.is_wildcard(), |item| identifier_key(item) == name);
                // A wildcard import makes a name importable. Only a name the
                // package refers to, or exports by name, is imported.
                let used = !import.is_wildcard() || item.is_some();
                (named && (used || refers_to(definition, name)))
                    .then(|| self.exported(from, name, read, seen))
                    .flatten()
            });
            if imported.is_some() {
                return imported;
            }
        }
        None
    }

    fn own_declaration(&self, package: ScopeId, name: &str, read: Read<'_, '_>) -> Option<Located> {
        let declaration = match read(package).1 {
            Some(declaration) => declaration,
            None => self
                .package_of(package)?
                .items
                .iter()
                .find_map(|item| package_item(item, name))?,
        };
        Some((package, declaration))
    }

    /// What the scope `id` imports under `name`, where `at` reads it. An
    /// import counts from where it stands. `outermost` adds the imports
    /// written before the definition and outside all of them.
    pub(super) fn imported(
        &self,
        id: ScopeId,
        name: &str,
        at: Option<Loc>,
        outermost: bool,
        read: Read<'_, '_>,
    ) -> Option<Imported> {
        if self.packages.order.is_empty() {
            return None;
        }
        let scope = read(id).0;
        let definition = super::hierarchy::const_fn::definition(self, scope)
            .map(|definition| &self.definitions[definition]);
        let in_block;
        let imports: &[ast::ImportItem] = match definition {
            Some(definition) => &definition.imports,
            None => {
                in_block = scope
                    .items
                    .iter()
                    .filter_map(|item| match item {
                        GenerateKind::Item(Item::Import(import)) => Some(import.items()),
                        _ => None,
                    })
                    .flatten()
                    .collect::<Vec<_>>();
                &in_block
            }
        };
        let precedes = |import: &&ast::ImportItem| {
            let stands = loc(scope.file, import.syntax().text_range());
            at.is_none_or(|at| at.unit != stands.unit || stands.start < at.start)
        };
        let local = self.import_named(
            &imports.iter().filter(precedes).collect::<Vec<_>>(),
            scope.file,
            name,
            read,
        );
        if local.is_some() || !outermost {
            return local;
        }
        let definition = definition?;
        let start = definition.node.text_range().start;
        let unit = self.packages.unit_imports[definition.file]
            .iter()
            .filter(|import| import.syntax().text_range().start < start)
            .collect::<Vec<_>>();
        self.import_named(&unit, definition.file, name, read)
    }

    fn import_named(
        &self,
        imports: &[&ast::ImportItem],
        file: usize,
        name: &str,
        read: Read<'_, '_>,
    ) -> Option<Imported> {
        let found = |import: &ast::ImportItem| {
            let at = loc(file, import.syntax().text_range());
            self.package_declaration(self.package_scope(import.package()?, Some(at))?, name, read)
        };
        let explicit = imports
            .iter()
            .filter(|import| {
                import
                    .item()
                    .is_some_and(|item| identifier_key(item) == name)
            })
            .find_map(|import| found(import));
        if let Some(located) = explicit {
            return Some(Imported::Found(located));
        }
        let mut candidates: Vec<Located> = Vec::new();
        for import in imports.iter().filter(|import| import.is_wildcard()) {
            if let Some(located) = found(import) {
                // Two paths to one declaration are no conflict (§26.6).
                if candidates.iter().all(|(package, _)| *package != located.0) {
                    candidates.push(located);
                }
            }
        }
        if candidates.len() > 1 {
            return Some(Imported::Ambiguous(
                candidates
                    .iter()
                    .filter_map(|(package, _)| Some(self.package_of(*package)?.name.clone()))
                    .collect(),
            ));
        }
        candidates.pop().map(Imported::Found)
    }

    /// The package that declares `function`, and its scope.
    pub(super) fn package_of_function(
        &self,
        function: &ast::FunctionDecl,
    ) -> Option<(ScopeId, &Definition)> {
        if self.packages.order.is_empty() {
            return None;
        }
        let range = function.syntax().text_range();
        self.packages
            .order
            .iter()
            .map(|&definition| &self.definitions[definition])
            .enumerate()
            .filter(|(_, package)| package.node.text_range().contains_range(range))
            .find(|(_, package)| {
                package
                    .items
                    .iter()
                    .any(|item| matches!(item, Item::Function(declared) if declared == function))
            })
    }

    /// The scopes of the packages that declare a function, in source order.
    pub(super) fn packages_with_functions(&self) -> impl Iterator<Item = ScopeId> + '_ {
        self.packages
            .order
            .iter()
            .enumerate()
            .filter(|(_, &definition)| {
                self.definitions[definition]
                    .items
                    .iter()
                    .any(|item| matches!(item, Item::Function(_)))
            })
            .map(|(scope, _)| scope)
    }

    /// The imports that name no package before them, the explicit ones that
    /// name nothing of theirs or a name the scope has (§26.3), and the
    /// exports of a name the package does not import (§26.6).
    pub(super) fn import_errors(&self) -> Vec<Diagnostic> {
        let unit = self.packages.unit_imports.iter().enumerate();
        let bodies = self.definitions.iter();
        let mut errors = Vec::new();
        let mut conflicts = Vec::new();
        let mut check = |file: usize, import: &ast::ImportItem| {
            let Some(package) = import.package() else {
                return;
            };
            let at = loc(file, import.syntax().text_range());
            let message = match self.package_scope(package, Some(at)) {
                None => Some(
                    self.package_error(package, "", at)
                        .unwrap_or_else(|| format!("the design declares no package `{package}`")),
                ),
                Some(scope) => import.item().and_then(|item| {
                    let key = identifier_key(item);
                    self.package_declaration(scope, key, &|id| self.named(id, key, None))
                        .is_none()
                        .then(|| self.package_error(package, item, at))
                        .flatten()
                }),
            };
            errors.extend(message.map(|message| Diagnostic::error(Code::Undeclared, at, message)));
        };
        for (&definition, scope) in self.packages.order.iter().zip(0..) {
            let definition = &self.definitions[definition];
            for export in exports(definition).into_iter().flatten() {
                let (Some(package), Some(item)) = (export.package(), export.item()) else {
                    continue;
                };
                let key = identifier_key(item);
                let found = self.package_declaration(scope, key, &|id| self.named(id, key, None));
                if found.is_none_or(|(owner, _)| owner == scope) {
                    conflicts.push(Diagnostic::error(
                        Code::Undeclared,
                        item_loc(definition, &export),
                        format!(
                            "cannot export `{package}::{item}`: the package imports no such name \
                             from there (IEEE 1800 §26.6)"
                        ),
                    ));
                }
            }
        }
        for definition in &self.definitions {
            let items = super::body_items(&definition.items).collect::<Vec<_>>();
            self.import_conflicts(
                definition.file,
                &definition.imports,
                &mut conflicts,
                |name| {
                    definition.params.iter().any(|param| param.name == name)
                        || definition.port_names.iter().any(|port| port == name)
                        || declares(&items, name)
                },
            );
            self.late_declarations(definition.file, &definition.imports, &items, &mut conflicts);
        }
        for (file, imports) in unit {
            imports.iter().for_each(|import| check(file, import));
        }
        for definition in bodies {
            definition
                .imports
                .iter()
                .for_each(|import| check(definition.file, import));
        }
        for scope in &self.scopes {
            if !matches!(scope.kind, ScopeKind::Generate { .. }) {
                continue;
            }
            let imports = scope
                .items
                .iter()
                .filter_map(|item| match item {
                    GenerateKind::Item(Item::Import(import)) => Some(import.items()),
                    _ => None,
                })
                .flatten()
                .collect::<Vec<_>>();
            imports.iter().for_each(|import| check(scope.file, import));
            self.import_conflicts(scope.file, &imports, &mut conflicts, |name| {
                scope.params.iter().any(|param| param.name() == name)
                    || declares(&scope.items, name)
            });
            self.late_declarations(scope.file, &imports, &scope.items, &mut conflicts);
        }
        errors.extend(conflicts);
        errors
    }

    /// A read of a name a wildcard import supplies imports the name, so a
    /// declaration of it in the scope after that is a second (§26.3). Only
    /// the reads of the declarations and the continuous assignments of the
    /// scope are looked at: a name in a block, a process or a subroutine can
    /// be one the inner scope declares.
    fn late_declarations(
        &self,
        file: usize,
        imports: &[ast::ImportItem],
        items: &[GenerateKind],
        errors: &mut Vec<Diagnostic>,
    ) {
        let wildcards = imports
            .iter()
            .filter(|import| import.item().is_none())
            .collect::<Vec<_>>();
        if wildcards.is_empty() {
            return;
        }
        let supplier = |name: &str, read: Loc| {
            wildcards.iter().find_map(|import| {
                let at = loc(file, import.syntax().text_range());
                let scope = self.package_scope(import.package()?, Some(at))?;
                (at.start < read.start
                    && self
                        .package_declaration(scope, name, &|id| self.named(id, name, None))
                        .is_some())
                .then(|| import.package())
                .flatten()
            })
        };
        let mut read = HashMap::new();
        for item in items {
            let GenerateKind::Item(item) = item else {
                continue;
            };
            let node = item.syntax();
            let names = node
                .descendants()
                .filter(|node| node.kind() == SyntaxKind::NAME);
            for name in names {
                let written = name.text();
                let key = identifier_key(written.trim());
                let Some(package) = read.get(key).and_then(|at| supplier(key, *at)) else {
                    continue;
                };
                // The plan keeps the parameters of a scope apart from its items.
                if !matches!(item, Item::Param(_))
                    && !declares(&[GenerateKind::Item(item.clone())], key)
                {
                    continue;
                }
                errors.push(Diagnostic::error(
                    Code::Undeclared,
                    loc(file, name.text_range()),
                    format!(
                        "`{key}` is declared after a use of it imported the name from the package \
                         `{package}` (IEEE 1800 §26.3)"
                    ),
                ));
            }
            if matches!(
                item,
                Item::Param(_) | Item::Net(_) | Item::Var(_) | Item::Typedef(_) | Item::Assign(_)
            ) {
                let paths = node.descendants().filter(|node| {
                    node.kind() == SyntaxKind::PATH_EXPR && qualified(node).is_none()
                });
                for path in paths {
                    if let Some(name) = path.child_text(SyntaxKind::PATH_NAME) {
                        read.entry(identifier_key(name).to_owned())
                            .or_insert_with(|| loc(file, path.text_range()));
                    }
                }
            }
        }
    }

    /// An explicit import declares its name in the scope: a declaration of
    /// it there, or an import of another one, is a second (§26.3).
    fn import_conflicts(
        &self,
        file: usize,
        imports: &[ast::ImportItem],
        errors: &mut Vec<Diagnostic>,
        declares: impl Fn(&str) -> bool,
    ) {
        let origin = |import: &ast::ImportItem, name: &str| {
            let scope = self.package_scope(import.package()?, None)?;
            self.package_declaration(scope, name, &|id| self.named(id, name, None))
                .map(|(owner, _)| owner)
        };
        for (index, import) in imports.iter().enumerate() {
            let (Some(package), Some(item)) = (import.package(), import.item()) else {
                continue;
            };
            let name = identifier_key(item);
            let Some(owner) = origin(import, name) else {
                continue;
            };
            let imported_twice = imports[..index].iter().any(|other| {
                other
                    .item()
                    .is_some_and(|item| identifier_key(item) == name)
                    && origin(other, name).is_some_and(|other| other != owner)
            });
            let what = if declares(name) {
                "declares the name as well"
            } else if imported_twice {
                "imports the name from another package as well"
            } else {
                continue;
            };
            errors.push(Diagnostic::error(
                Code::Undeclared,
                loc(file, import.syntax().text_range()),
                format!(
                    "`{package}::{item}` is imported into a scope that {what} (IEEE 1800 §26.3)"
                ),
            ));
        }
    }
}

/// What a package exports, `None` for `export *::*`, which exports
/// everything the package imports (§26.6).
fn exports(definition: &Definition) -> Vec<Option<ast::ImportItem>> {
    let mut found = Vec::new();
    for item in &definition.items {
        let Item::Export(export) = item else { continue };
        let before = found.len();
        found.extend(
            export
                .child_nodes(SyntaxKind::IMPORT_ITEM)
                .filter_map(ast::ImportItem::cast)
                .map(Some),
        );
        if found.len() == before {
            found.push(None);
        }
    }
    found
}

fn declares(items: &[GenerateKind], name: &str) -> bool {
    items
        .iter()
        .any(|item| generate_item_declaration(item, name, false).is_some())
}

fn item_loc(definition: &Definition, item: &ast::ImportItem) -> Loc {
    loc(definition.file, item.syntax().text_range())
}

/// Whether the body of a package writes `name` as a name of its own, which
/// is what makes a wildcard import import it (§26.3).
fn refers_to(definition: &Definition, name: &str) -> bool {
    definition.node.descendants().any(|node| {
        node.kind() == SyntaxKind::PATH_EXPR
            && qualified(&node).is_none()
            && node
                .child_text(SyntaxKind::PATH_NAME)
                .is_some_and(|text| identifier_key(text) == name)
    })
}
