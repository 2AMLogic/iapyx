//! What lowering reads of a package (IEEE 1800-2017 clause 26). The plan
//! holds the scope of each package ([`super::plan`]); a parameter of one is
//! no object of the instance that reads it, so a process expression holds
//! its value.

use iapyx_syntax::ast::{self, AstNode, Item};
use iapyx_syntax::SyntaxKind::DATA_TYPE;
use iapyx_syntax::SyntaxNode;

use super::{plan, Ctx, Elaborator, LexicalDeclaration};
use crate::design::{Code, Expr, ExprId, ExprKind, Loc, ScopeKind, Section};
use crate::typing::scope::identifier_key;

/// What a name that leads to a package refers to there.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PackageName {
    /// A parameter, a typedef or an error of the name, which the typing
    /// layer reads.
    Constant,
    Subroutine,
    /// A variable, a task or another declaration elaboration does not read.
    Unread,
}

impl Elaborator<'_> {
    /// The items of a package elaboration does not read, each where it
    /// stands. The plan read its parameters, its typedefs, its imports and
    /// its exports, and a constant expression runs its functions.
    pub(super) fn package(&mut self, node: &SyntaxNode) {
        for item in ast::PackageDecl::from_syntax(node.clone()).items() {
            let loc = self.loc(item.syntax());
            match item {
                Item::Param(_)
                | Item::Import(_)
                | Item::Export(_)
                | Item::Function(_)
                | Item::Timeunit(_)
                | Item::Error(_) => {}
                Item::Typedef(ref decl) if plan::param::reads_typedef(decl) => {}
                Item::Var(_) | Item::Net(_) | Item::Event(_) => {
                    self.unsupported(Section::Packages, loc, "a variable of a package");
                }
                Item::Task(_) => {
                    self.unsupported(Section::Packages, loc, "a task of a package");
                }
                _ => self.unread_item(item, loc),
            }
        }
    }

    /// What a package supplies under `name` where `loc` reads it in `ctx`,
    /// through an import. `None` where a declaration around the use hides
    /// the import, or none supplies the name.
    pub(super) fn imported(&self, ctx: Ctx, name: &str, loc: Loc) -> Option<PackageName> {
        let found = self
            .hierarchy
            .imported_name(ctx.plan_scope, identifier_key(name), loc)?;
        // The plan holds the declarations of every scope but those of a
        // block and of a subroutine, which stand inside all of them.
        let local = self.declarations_named(ctx, name).any(|(scope, found)| {
            matches!(
                self.design().scope(scope).kind,
                ScopeKind::Block | ScopeKind::Subroutine
            ) && !(matches!(found, LexicalDeclaration::Object(_)) && self.follows(found, loc))
        });
        (!local).then_some(found)
    }

    /// What the path `node` names in a package, by `pkg::name` or through
    /// an import.
    pub(super) fn package_name(&self, ctx: Ctx, node: &SyntaxNode) -> Option<PackageName> {
        let loc = self.loc(node);
        match plan::qualified(node) {
            Some((package, name)) => self.hierarchy.qualified_name(package, name, loc),
            None => {
                let path = ast::PathExpr::cast(node.clone())?;
                if path.is_system() {
                    return None;
                }
                self.imported(ctx, path.name()?, loc)
            }
        }
    }

    /// A name of a package with its selects, read as the constant it is.
    pub(super) fn package_constant(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        loc: Loc,
    ) -> Option<ExprId> {
        if self.package_name(ctx, node)? == PackageName::Unread {
            self.unsupported(
                Section::Packages,
                loc,
                "a name of a package that is no parameter, type or function",
            );
            return Some(self.unread_expr(loc));
        }
        let read = self.with_expression_site(ctx, loc, |site| {
            plan::expression_resolved(self.hierarchy, ctx.plan_scope, node, site)
        });
        if read.needs_runtime_value {
            self.unsupported(
                Section::Packages,
                loc,
                "a select of a parameter of a package by an index that is not constant",
            );
            return Some(self.unread_expr(loc));
        }
        let failed = !read.diagnostics.is_empty();
        for mut diagnostic in read.diagnostics {
            if diagnostic.code == Code::Parameter {
                diagnostic.code = Code::Undeclared;
            }
            self.hierarchy_diagnostic(&diagnostic);
        }
        Some(match read.value {
            plan::Value::Array { .. } => {
                self.unsupported(
                    Section::Packages,
                    loc,
                    "an array parameter of a package in an expression of a process",
                );
                self.unread_expr(loc)
            }
            plan::Value::Type(_) if !failed => {
                self.error(
                    Code::Undeclared,
                    loc,
                    format!(
                        "`{}` names a type and cannot be used as a value",
                        node.text()
                    ),
                );
                self.unread_expr(loc)
            }
            value => match super::constant(&value) {
                Some(value) => self.builder.add_expr(Expr {
                    kind: ExprKind::Const(value),
                    loc,
                }),
                None => self.unread_expr(loc),
            },
        })
    }

    /// Whether `path` names a typedef of a package, alone or with packed
    /// dimensions after it.
    pub(super) fn names_package_type(&self, ctx: Ctx, path: &SyntaxNode) -> bool {
        self.package_name(ctx, path) == Some(PackageName::Constant)
            && self
                .hierarchy
                .names_type(ctx.plan_scope, path, self.loc(path))
    }

    /// Whether the data type `named` is a name of a package.
    pub(super) fn is_package_type(&self, ctx: Ctx, named: &SyntaxNode) -> bool {
        named.kind() == DATA_TYPE
            && named
                .child_node(iapyx_syntax::SyntaxKind::PATH_EXPR)
                .is_some_and(|path| self.package_name(ctx, &path).is_some())
    }
}
