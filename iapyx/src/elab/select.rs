//! A constant select of a declared vector: the select a non-ANSI header
//! writes in a port (IEEE 1364-2005 §12.3.2), and the one a specify block
//! writes in a terminal of a module path or in a signal of a timing check
//! (IEEE 1800 A.7.3). The operands are constants of the instance, and one
//! rule says what they can be (§11.5.1).

use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::{ast, SyntaxNode};

use super::decl::ConstantSite;
use super::{Ctx, Elaborator};
use crate::design::{Const, Dim, Expr, ExprId, ExprKind, Loc, Select};

/// Where a constant select is written.
#[derive(Clone, Copy)]
pub(super) struct SelectSite {
    /// Where its operands are read, with the code of its diagnostics.
    pub(super) site: ConstantSite,
    /// What is selected from, in a diagnostic: the "terminal" of "a module
    /// path".
    pub(super) terminal: &'static str,
    /// What that belongs to.
    pub(super) owner: &'static str,
}

impl Elaborator<'_> {
    /// A select of `name` whose operands are constants: a bit select, a
    /// part select or an indexed part select whose operands are known
    /// integers. A part select runs as `range`, the range the declaration
    /// gives the object, does, and an indexed one has a positive width
    /// (IEEE 1800 §11.5.1). The select names bits the declaration gives the
    /// object: one outside the range has no net or variable to bind a port
    /// to, or to be an end of a path (§30.4.1), so it is an error here, where
    /// an expression would read `x` for it. With the select, the first and
    /// the last index it names. `None` when it is reported.
    pub(super) fn constant_select(
        &mut self,
        ctx: Ctx,
        name: &str,
        select: &SyntaxNode,
        range: Dim,
        at: SelectSite,
    ) -> Option<(Select, i64, i64)> {
        let SelectSite {
            site,
            terminal,
            owner,
        } = at;
        let code = site.code();
        let index_of = format!("the index of a select in a {terminal} of {owner}");
        let index_of = index_of.as_str();
        let select_loc = self.loc(select);
        let indexed = select
            .children_with_tokens()
            .find(|part| matches!(part.kind(), PLUS_COLON | DASH_COLON))
            .map(|part| part.kind());
        let bounds: Vec<SyntaxNode> = ast::exprs(select).collect();
        let out_of_range = |text: String| {
            format!(
                "the {terminal} `{name}{text}` of {owner} is out of range: `{name}` is \
                 declared `{}:{}`",
                range.left, range.right
            )
        };
        match (bounds.as_slice(), indexed) {
            ([index], None) => {
                let value = self.bound_as(ctx, index, site, index_of)?;
                if !range.range().contains(&value) {
                    self.error(code, select_loc, out_of_range(format!("[{value}]")));
                    return None;
                }
                let index = self.index_expr(value, self.loc(index));
                Some((Select::Bit(index), value, value))
            }
            ([first, last], None) => {
                let (left, right) = (
                    self.bound_as(ctx, first, site, index_of)?,
                    self.bound_as(ctx, last, site, index_of)?,
                );
                if !range.range().contains(&left) || !range.range().contains(&right) {
                    self.error(code, select_loc, out_of_range(format!("[{left}:{right}]")));
                    return None;
                }
                // A part select of one bit, `[1:1]`, runs as either range does.
                if left != right && range.is_ascending() != (left < right) {
                    self.error(
                        code,
                        select_loc,
                        format!(
                            "the {terminal} `{name}[{left}:{right}]` of {owner} is \
                             reversed: `{name}` is declared `{}:{}` (IEEE 1800 §11.5.1)",
                            range.left, range.right
                        ),
                    );
                    return None;
                }
                let select = Select::Part {
                    left: self.index_expr(left, self.loc(first)),
                    right: self.index_expr(right, self.loc(last)),
                };
                Some((select, left, right))
            }
            ([base, width], Some(operator)) => {
                let (start, count) = (
                    self.bound_as(ctx, base, site, index_of)?,
                    self.bound_as(
                        ctx,
                        width,
                        site,
                        &format!("the width of a select in a {terminal} of {owner}"),
                    )?,
                );
                let up = operator == PLUS_COLON;
                let symbol = if up { "+:" } else { "-:" };
                if count < 1 {
                    self.error(
                        code,
                        self.loc(width),
                        format!(
                            "the width of the indexed part select `{name}[{start}{symbol}{count}]` \
                             must be positive (IEEE 1800 §11.5.1)"
                        ),
                    );
                    return None;
                }
                // `[b+:w]` names `b` to `b+w-1` and `[b-:w]` names `b-w+1`
                // to `b`, whichever way the range runs (IEEE 1800 §11.5.1).
                let other = if up {
                    start.checked_add(count - 1)
                } else {
                    start.checked_sub(count - 1)
                };
                let Some(other) = other.filter(|other| {
                    range.range().contains(&start) && range.range().contains(other)
                }) else {
                    self.error(
                        code,
                        select_loc,
                        out_of_range(format!("[{start}{symbol}{count}]")),
                    );
                    return None;
                };
                let (base, width) = (
                    self.index_expr(start, self.loc(base)),
                    self.index_expr(count, self.loc(width)),
                );
                let select = if up {
                    Select::Up { base, width }
                } else {
                    Select::Down { base, width }
                };
                Some((select, start, other))
            }
            // A select without an operand is the parser's to report.
            _ => None,
        }
    }

    /// An operand of a select as a constant expression.
    pub(super) fn index_expr(&mut self, value: i64, loc: Loc) -> ExprId {
        let width = if i32::try_from(value).is_ok() { 32 } else { 64 };
        self.builder.add_expr(Expr {
            kind: ExprKind::Const(Const::int(value as u64, width, true)),
            loc,
        })
    }
}
