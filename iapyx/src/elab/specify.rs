//! Specify blocks: the module paths an instance declares between its
//! ports (IEEE 1364-2005 clause 14; IEEE 1800 clause 30).
//!
//! A path declaration becomes a [`ModulePath`] of the instance: its
//! condition, its edge, its ends as references to the ports of the
//! instance, and its delays as the constant expressions it writes. What a
//! path does to a transition at its destination is the kernel's to run; a
//! path that breaks a rule of clause 30 is reported here and kept out of
//! the design.

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::SyntaxNode;

use crate::typing::scope::DelayCorner;

use super::decl::ConstantSite;
use super::plan::Value;
use super::pulse::PulseControl;
use super::{Ctx, Elaborator};
use crate::design::{
    Code, DataSource, Diagnostic, Dim, Direction, Edge, Element, Expr, ExprId, ExprKind, Loc,
    ModulePath, ObjKind, ObjectId, PathCondition, PathConnection, Polarity, Select,
};

/// What a signal a specify block names is: an end of a module path, or a
/// signal of a system timing check.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum End {
    Source,
    Destination,
    /// The signal of the reference or the data event of a timing check.
    Event,
    /// The delayed reference or the delayed data signal of a timing check.
    Delayed,
    /// An output a pulse style or a showcancelled declaration names.
    Styled,
}

impl End {
    /// What the standard lets the signal be.
    fn rule(self) -> &'static str {
        match self {
            End::Source => {
                "the source of a module path is a net of an input or an inout port \
                 (IEEE 1800 §30.4.1)"
            }
            End::Destination => {
                "the destination of a module path is a net or a variable of an output or an \
                 inout port (IEEE 1800 §30.4.1)"
            }
            End::Event => {
                "an event of a timing check is a transition of an input, an output or an inout \
                 port of the module (IEEE 1800 A.7.5.3, A.7.3)"
            }
            End::Delayed => {
                "a delayed signal of a timing check is a net or a variable (IEEE 1800 §31.9.1)"
            }
            End::Styled => {
                "an output of a pulse style or a showcancelled declaration is a net or a \
                 variable of an output or an inout port (IEEE 1800 §30.7.4, §30.4.1)"
            }
        }
    }

    /// What the types the signal can have are.
    fn shape(self) -> &'static str {
        match self {
            End::Source | End::Destination | End::Styled => {
                "a module path connects scalars and vectors (IEEE 1800 §30.4)"
            }
            End::Event | End::Delayed => {
                "a signal of a timing check is a scalar or a vector (IEEE 1800 §31.8)"
            }
        }
    }

    /// The signal, in a diagnostic of its select.
    fn terminal(self) -> &'static str {
        match self {
            End::Source | End::Destination | End::Styled => "terminal",
            End::Event | End::Delayed => "signal",
        }
    }

    /// What the signal belongs to.
    fn owner(self) -> &'static str {
        match self {
            End::Source | End::Destination => "a module path",
            End::Styled => "a pulse style or a showcancelled declaration",
            End::Event | End::Delayed => "a timing check",
        }
    }

    /// Where the index and the bounds of its select are read.
    fn site(self) -> ConstantSite {
        match self {
            End::Source | End::Destination | End::Styled => ConstantSite::PathTerminal,
            End::Event | End::Delayed => ConstantSite::CheckTerminal,
        }
    }

    fn code(self) -> Code {
        self.site().code()
    }

    /// What the object is, when it is not what the signal can be.
    fn refuses(self, kind: &ObjKind, port: Option<Direction>) -> Option<&'static str> {
        match (kind, port, self) {
            (ObjKind::Param { local: false, .. }, ..) => Some("a parameter"),
            (ObjKind::Param { local: true, .. }, ..) => Some("a localparam"),
            (ObjKind::Specparam { .. }, ..) => Some("a specparam"),
            (ObjKind::Event, ..) => Some("a named event"),
            (_, _, End::Delayed) => None,
            (_, None, _) => Some("no port of the module"),
            (_, Some(Direction::Ref), _) => Some("a ref port"),
            (_, Some(Direction::Output), End::Source) => Some("an output port"),
            (_, Some(Direction::Input), End::Destination | End::Styled) => Some("an input port"),
            (ObjKind::Var, Some(_), End::Source) => Some("a variable"),
            _ => None,
        }
    }
}

/// A signal as a specify block writes it: a name and at most one select.
pub(super) struct Written<'a> {
    pub(super) name: &'a str,
    pub(super) name_loc: Loc,
    pub(super) select: Option<SyntaxNode>,
    pub(super) loc: Loc,
}

/// A constant expression of a specify block: a delay or a pulse limit of a
/// path, or a limit, a threshold, an offset or a flag of a timing check.
#[derive(Clone, Copy)]
pub(super) struct SpecifyConstant<'a> {
    /// What it is, with its article.
    pub(super) what: &'a str,
    /// The clause that makes it a number.
    pub(super) clause: &'a str,
    pub(super) site: fn(DelayCorner) -> ConstantSite,
}

/// The bits of an object a terminal of a module path names: `width` of
/// them from the bit `low` places above the least significant one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Bits {
    object: ObjectId,
    low: u64,
    width: u64,
}

impl Bits {
    pub(super) fn object(self) -> ObjectId {
        self.object
    }

    /// The places of the bits, as signed numbers that take a difference.
    fn span(self) -> (i128, i128) {
        let low = i128::from(self.low);
        (low, low + i128::from(self.width) - 1)
    }

    pub(super) fn overlaps(self, other: Bits) -> bool {
        let (low, high) = self.span();
        let (other_low, other_high) = other.span();
        self.object == other.object && low <= other_high && other_low <= high
    }
}

/// Which of the two kinds of path IEEE 1800 §30.4.4.4 forbids for one
/// module path a declaration is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Standing {
    Ifnone,
    /// A simple path without a condition.
    Unconditional,
}

/// Earlier declarations of this instance, grouped by kind for the overlap
/// check, and what its pulse control reads of them.
#[derive(Default)]
pub(super) struct PathDeclarations {
    ifnone: Vec<PathEnds>,
    unconditional: Vec<PathEnds>,
    pub(super) pulses: PulseControl,
}

/// The source and destination bits of one declaration.
struct PathEnds {
    connection: PathConnection,
    sources: Vec<Bits>,
    destinations: Vec<Bits>,
    /// The first word of the declaration.
    loc: Loc,
}

impl PathEnds {
    /// The objects of a source bit and of a destination bit both paths
    /// connect, when they connect one: the module path they share.
    fn shared(&self, other: &PathEnds) -> Option<(ObjectId, ObjectId)> {
        use PathConnection::{Full, Parallel};
        match (self.connection, other.connection) {
            // Every source bit reaches every destination bit of each.
            (Full, Full) => {
                let source = first_overlap(&self.sources, &other.sources)?;
                let destination = first_overlap(&self.destinations, &other.destinations)?;
                Some((source, destination))
            }
            (Parallel, Full) => self.parallel_shares_full(other),
            (Full, Parallel) => other.parallel_shares_full(self),
            // Bit `i` of each source reaches bit `i` of its destination:
            // the two share a pair when the sources and the destinations
            // are offset alike and the offset leaves a bit in both.
            (Parallel, Parallel) => {
                let (source, destination) = self.parallel_ends()?;
                let (other_source, other_destination) = other.parallel_ends()?;
                if source.object != other_source.object
                    || destination.object != other_destination.object
                {
                    return None;
                }
                let offset = i128::from(source.low) - i128::from(other_source.low);
                if offset != i128::from(destination.low) - i128::from(other_destination.low) {
                    return None;
                }
                let first = offset.max(0);
                let last = (offset + i128::from(source.width)).min(i128::from(other_source.width));
                (first < last).then_some((source.object, destination.object))
            }
        }
    }

    /// The one source and the one destination of a parallel connection.
    fn parallel_ends(&self) -> Option<(Bits, Bits)> {
        Some((*self.sources.first()?, *self.destinations.first()?))
    }

    /// As [`Self::shared`], for a parallel connection and a full one.
    fn parallel_shares_full(&self, full: &PathEnds) -> Option<(ObjectId, ObjectId)> {
        let (source, destination) = self.parallel_ends()?;
        let width = i128::from(source.width);
        for full_source in full
            .sources
            .iter()
            .filter(|bits| bits.object == source.object)
        {
            for full_destination in full
                .destinations
                .iter()
                .filter(|bits| bits.object == destination.object)
            {
                // The bits `i` of the parallel connection whose source the
                // full connection names, and those whose destination it does.
                let (source_low, source_high) = full_source.span();
                let (destination_low, destination_high) = full_destination.span();
                let first = (source_low - i128::from(source.low))
                    .max(destination_low - i128::from(destination.low))
                    .max(0);
                let last = (source_high - i128::from(source.low))
                    .min(destination_high - i128::from(destination.low))
                    .min(width - 1);
                if first <= last {
                    return Some((source.object, destination.object));
                }
            }
        }
        None
    }
}

/// The object of the first terminal of one list that shares a bit with a
/// terminal of the other.
fn first_overlap(ours: &[Bits], theirs: &[Bits]) -> Option<ObjectId> {
    ours.iter()
        .find(|bits| theirs.iter().any(|other| bits.overlaps(*other)))
        .map(|bits| bits.object)
}

impl Elaborator<'_> {
    /// A path declaration of a specify block (IEEE 1364-2005 clause 14;
    /// IEEE 1800 §30.4, §30.5): the module path the instance holds. Its
    /// ends are ports of the instance (§30.4.1), a select of one reads the
    /// constants of the instance, a parallel connection joins one source
    /// and one destination of the same number of bits (§30.4.5), an
    /// `ifnone` stands before a simple path (§30.4.4.4), and its delays are
    /// one, two, three, six or twelve constant expressions (§30.5.1). A
    /// declaration that breaks one of these is reported and gives the
    /// instance no path, and so does one that holds an expression
    /// elaboration does not read.
    pub(super) fn path_declaration(
        &mut self,
        ctx: Ctx,
        item: &ast::SpecifyItem,
        decl: &ast::PathDecl,
        declarations: &mut PathDeclarations,
    ) {
        let loc = self.loc(item.syntax());
        // A declaration without a description, with one the parser could
        // not close or without the `=` before its delays is the parser's
        // to report, and what follows the error is not read as a path.
        let Some(desc) = decl.path() else {
            declarations.pulses.unread_path();
            return;
        };
        let closed = desc
            .syntax()
            .last_token()
            .is_some_and(|token| token.kind() == RPAREN);
        let assigned = decl
            .syntax()
            .children_with_tokens()
            .any(|element| element.kind() == EQ);
        if !closed || !assigned {
            declarations.pulses.unread_path();
            return;
        }
        let desc_loc = self.loc(desc.syntax());
        // Every error from here on is one of this declaration.
        let errors = self.error_attempts;
        let mut whole = true;

        let condition = if item.is_ifnone() {
            PathCondition::Ifnone
        } else if let Some(written) = item.condition() {
            let condition = self.lower_expr(ctx.in_specify_block(), &written);
            whole &= self.is_read(condition);
            PathCondition::If(condition)
        } else {
            // An `if` without its expression is the parser's to report.
            whole &= item.path_condition().is_none();
            PathCondition::Unconditional
        };

        let edge = desc.edge().and_then(|keyword| match keyword {
            "posedge" => Some(Edge::Posedge),
            "negedge" => Some(Edge::Negedge),
            "edge" => Some(Edge::Both),
            _ => None,
        });
        let connection = if desc.is_full() {
            PathConnection::Full
        } else {
            PathConnection::Parallel
        };
        let polarity = desc.polarity().map(|token| match token.kind() {
            PLUS => Polarity::Positive,
            _ => Polarity::Negative,
        });

        let written_sources: Vec<ast::PathTerminal> = desc.inputs().collect();
        let written_destinations: Vec<ast::PathTerminal> = desc.outputs().collect();
        // A description without a source or a destination is the parser's
        // to report.
        whole &= !written_sources.is_empty() && !written_destinations.is_empty();
        let (sources, source_bits) = self.path_terminals(ctx, &written_sources, End::Source);
        let (destinations, destination_bits) =
            self.path_terminals(ctx, &written_destinations, End::Destination);
        let all_read = sources.len() == written_sources.len()
            && destinations.len() == written_destinations.len();
        whole &= all_read;
        // A `PATHPULSE$` specparam names whole ports (IEEE 1800 §30.7.1).
        let mut first_ends = None;
        if let (true, Some(source), Some(destination)) =
            (all_read, source_bits.first(), destination_bits.first())
        {
            let selects = |terminals: &[ast::PathTerminal]| {
                terminals
                    .first()
                    .is_some_and(|terminal| terminal.select().is_some())
            };
            if !selects(&written_sources) && !selects(&written_destinations) {
                first_ends = Some((source.object, destination.object));
            }
        } else {
            declarations.pulses.unread_path();
        }
        declarations
            .pulses
            .path_ends(first_ends, &destination_bits, self.word_loc(item.syntax()));

        if connection == PathConnection::Parallel {
            if written_sources.len() > 1 || written_destinations.len() > 1 {
                self.error(
                    Code::Path,
                    desc_loc,
                    "a parallel connection `=>` joins one source and one destination \
                     (IEEE 1800 §30.4.5); a full connection `*>` joins a list of them"
                        .to_owned(),
                );
                whole = false;
            } else if let ([source], [destination], Some(source_name), Some(destination_name)) = (
                source_bits.as_slice(),
                destination_bits.as_slice(),
                written_sources.first().and_then(ast::PathTerminal::name),
                written_destinations
                    .first()
                    .and_then(ast::PathTerminal::name),
            ) {
                if source.width != destination.width {
                    self.error(
                        Code::Path,
                        desc_loc,
                        format!(
                            "a parallel connection `=>` joins a source and a destination of \
                             the same number of bits (IEEE 1800 §30.4.5): `{source_name}` \
                             gives {} and `{destination_name}` gives {}; a full connection \
                             `*>` joins any",
                            source.width, destination.width
                        ),
                    );
                    whole = false;
                }
            }
        }

        let misplaced = desc.misplaced_data_source();
        if let Some(written) = &misplaced {
            self.error(
                Code::Path,
                self.loc(written),
                "the destination and the data source of an edge-sensitive path are \
                 written in parentheses of their own, `(clk => (q : d))` \
                 (IEEE 1800 §30.4.3)"
                    .to_owned(),
            );
            whole = false;
        }
        let data_source = match desc.data_source() {
            Some(written) => {
                let expr = self.lower_expr(ctx.in_specify_block(), &written);
                whole &= self.is_read(expr);
                Some(DataSource {
                    polarity: match desc.data_source_polarity() {
                        Some("+") => Some(Polarity::Positive),
                        Some("-") => Some(Polarity::Negative),
                        _ => None,
                    },
                    expr,
                })
            }
            None if misplaced.is_some() => None,
            None => {
                // The edge identifier and the parentheses around the
                // destination belong to an edge-sensitive path, which has a
                // data source (IEEE 1800 §30.4.3, A.7.4).
                let stray = desc
                    .edge_node()
                    .map(|node| (self.loc(&node), "the edge of its source"))
                    .or_else(|| {
                        desc.has_parenthesized_destinations()
                            .then_some((desc_loc, "its destination in parentheses"))
                    });
                if let Some((at, what)) = stray {
                    self.error(
                        Code::Path,
                        at,
                        format!(
                            "a module path that names {what} is edge-sensitive and gives the \
                             destination a data source, `(posedge clk => (q : d))` \
                             (IEEE 1800 §30.4.3)"
                        ),
                    );
                    whole = false;
                }
                None
            }
        };

        if condition == PathCondition::Ifnone && (edge.is_some() || data_source.is_some()) {
            self.error(
                Code::Path,
                self.word_loc(item.syntax()),
                "`ifnone` stands before a simple module path, and this one is edge-sensitive \
                 (IEEE 1800 §30.4.4.4)"
                    .to_owned(),
            );
            whole = false;
        }

        let written_delays: Vec<SyntaxNode> = decl.delays().collect();
        let mut delays = Vec::with_capacity(written_delays.len());
        for written in &written_delays {
            match self.path_delay(ctx, written) {
                Some(delay) => delays.push(delay),
                None => whole = false,
            }
        }
        match written_delays.len() {
            // A declaration without a delay is the parser's to report.
            0 => whole = false,
            1 | 2 | 3 | 6 | 12 => {}
            count => {
                let at = decl.delay().map_or(loc, |value| self.loc(&value));
                self.error(
                    Code::Path,
                    at,
                    format!(
                        "a module path takes 1, 2, 3, 6 or 12 delays (IEEE 1800 §30.5.1): \
                         this one gives {count}"
                    ),
                );
                whole = false;
            }
        }

        if !whole || errors != self.error_attempts {
            return;
        }
        let standing = match condition {
            PathCondition::Ifnone => Some(Standing::Ifnone),
            PathCondition::Unconditional if data_source.is_none() => Some(Standing::Unconditional),
            _ => None,
        };
        if let Some(standing) = standing {
            let ends = PathEnds {
                connection,
                sources: source_bits,
                destinations: destination_bits,
                loc: self.word_loc(item.syntax()),
            };
            if !self.check_path_overlap(declarations, standing, ends) {
                return;
            }
        }
        let path = self.builder.add_path(ModulePath {
            instance: ctx.instance,
            scope: ctx.scope,
            condition,
            edge,
            sources: sources.into_boxed_slice(),
            polarity,
            connection,
            destinations: destinations.into_boxed_slice(),
            data_source,
            delays: delays.into_boxed_slice(),
            pulse_limits: None,
            loc,
        });
        declarations.pulses.path(first_ends, path);
    }

    /// The terminals of one end of a path, each with the bits it names.
    /// A terminal that is reported is left out of both.
    fn path_terminals(
        &mut self,
        ctx: Ctx,
        written: &[ast::PathTerminal],
        end: End,
    ) -> (Vec<ExprId>, Vec<Bits>) {
        written
            .iter()
            .filter_map(|terminal| self.path_terminal(ctx, terminal, end))
            .unzip()
    }

    /// A terminal of a module path, `a`, `a[1]` or `a[3:0]` (IEEE 1800
    /// A.7.3): a reference to the port of the instance it names, or a
    /// select of it whose index or bounds are constants of the instance,
    /// with the bits it names. `None` when the terminal is reported.
    pub(super) fn path_terminal(
        &mut self,
        ctx: Ctx,
        terminal: &ast::PathTerminal,
        end: End,
    ) -> Option<(ExprId, Bits)> {
        let written = Written {
            name: terminal.name()?,
            name_loc: self.name_loc(terminal.syntax()),
            select: terminal.select(),
            loc: self.loc(terminal.syntax()),
        };
        self.specify_signal(ctx, &written, end)
    }

    /// The signal a specify block names, for what it is of a path or of a
    /// timing check, with the bits it names. `None` when it is reported.
    pub(super) fn specify_signal(
        &mut self,
        ctx: Ctx,
        written: &Written<'_>,
        end: End,
    ) -> Option<(ExprId, Bits)> {
        let Written {
            name,
            name_loc,
            ref select,
            loc,
        } = *written;
        let object = self.resolve(ctx, name, name_loc)?;
        let width = match self.signal_width(object, name, end) {
            Ok(width) => width,
            Err(fault) => {
                if let Some(message) = fault {
                    self.error(end.code(), name_loc, message);
                }
                return None;
            }
        };
        let found = self.design().object(object);
        let ty = self.design().r#type(found.ty).clone();
        let is_net = matches!(found.kind, ObjKind::Net(_));
        let reference = self.builder.add_expr(Expr {
            kind: ExprKind::Ref(object),
            loc: name_loc,
        });
        let Some(select) = select else {
            let bits = Bits {
                object,
                low: 0,
                width,
            };
            return Some((reference, bits));
        };
        let select_loc = self.loc(select);
        if is_net && self.is_vectored_net(object) {
            self.refuse_vectored_select(name, select_loc);
            return None;
        }
        // The select reads the range the declaration gives the object: its
        // first packed range, or the bits of an atom type.
        let range = ty
            .packed
            .first()
            .copied()
            .or_else(|| match ty.element.bits() {
                Some(bits) if !matches!(ty.element, Element::Logic | Element::Bit) => {
                    Some(Dim::new(i64::from(bits) - 1, 0))
                }
                _ => None,
            });
        let Some(range) = range else {
            self.error(
                end.code(),
                select_loc,
                format!(
                    "the {} of {} selects a bit of `{name}`, which its \
                     declaration gives no range (IEEE 1800 §11.5.1)",
                    end.terminal(),
                    end.owner()
                ),
            );
            return None;
        };
        let (kind, first, last) = self.signal_select(ctx, name, select, range, end)?;
        // The bits of one index of the range: more than one where the
        // object has a second packed dimension.
        let unit = u64::try_from(u128::from(width) / range.size()).ok()?;
        let place = |index: i64| -> u64 {
            if range.is_ascending() {
                range.right.abs_diff(index)
            } else {
                index.abs_diff(range.right)
            }
        };
        let indices = first.abs_diff(last).checked_add(1)?;
        let bits = Bits {
            object,
            low: place(first).min(place(last)).checked_mul(unit)?,
            width: indices.checked_mul(unit)?,
        };
        let expr = self.builder.add_expr(Expr {
            kind: ExprKind::Select {
                base: reference,
                select: kind,
            },
            loc,
        });
        Some((expr, bits))
    }

    /// The bits of an object that can be the signal, or what the object is
    /// instead, as a diagnostic says it: `None` for a type that was not read,
    /// which is reported where it is declared.
    pub(super) fn signal_width(
        &self,
        object: ObjectId,
        name: &str,
        end: End,
    ) -> Result<u64, Option<String>> {
        let found = self.design().object(object);
        let ty = self.design().r#type(found.ty);
        if let Some(wrong) = end.refuses(&found.kind, found.port) {
            return Err(Some(format!("{}: `{name}` is {wrong}", end.rule())));
        }
        if ty.is_error() {
            return Err(None);
        }
        ty.width()
            .filter(|_| ty.unpacked.is_empty())
            .ok_or_else(|| {
                let what = if ty.unpacked.is_empty() {
                    format!("of type `{}`", ty.element.name())
                } else {
                    "an unpacked array".to_owned()
                };
                Some(format!("{}: `{name}` is {what}", end.shape()))
            })
    }

    /// The select of a terminal of a module path or of the signal of a
    /// timing check (IEEE 1800 A.7.3 `constant_range_expression`): a bit select, a part select or an
    /// indexed part select whose operands are known integers. A part
    /// select runs as the range of the declaration does and an indexed one
    /// has a positive width (§11.5.1). The select names bits the
    /// declaration gives the object: one outside its range names no net
    /// connected to a port, which an end of a path is (§30.4.1), so it is
    /// an error here, where an expression would read `x` for it. With the
    /// select, the first and the last index it names. `None` when it is
    /// reported.
    fn signal_select(
        &mut self,
        ctx: Ctx,
        name: &str,
        select: &SyntaxNode,
        range: Dim,
        end: End,
    ) -> Option<(Select, i64, i64)> {
        let (site, code) = (end.site(), end.code());
        let (terminal, owner) = (end.terminal(), end.owner());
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
                let index = self.port_bound_expr(value, index);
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
                    left: self.port_bound_expr(left, first),
                    right: self.port_bound_expr(right, last),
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
                    self.port_bound_expr(start, base),
                    self.port_bound_expr(count, width),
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

    /// A delay of a module path, possibly a `min:typ:max` (IEEE 1800
    /// §30.5). `None` when it is reported. A negative one is read as zero
    /// when the path is used.
    fn path_delay(&mut self, ctx: Ctx, written: &SyntaxNode) -> Option<ExprId> {
        const DELAY: SpecifyConstant<'static> = SpecifyConstant {
            what: "the delay of a module path",
            clause: "IEEE 1800 §30.5",
            site: ConstantSite::PathDelay,
        };
        let (delay, _) = self.specify_constant(ctx, written, DELAY)?;
        Some(delay)
    }

    /// A constant expression of a specify block, possibly a `min:typ:max`:
    /// one of the instance, which may read its parameters and its
    /// specparams, lowered as it is written, and its value under each
    /// selection of the three. `None` when it is reported.
    pub(super) fn specify_constant(
        &mut self,
        ctx: Ctx,
        written: &SyntaxNode,
        constant: SpecifyConstant<'_>,
    ) -> Option<(ExprId, [Value; 3])> {
        let SpecifyConstant { what, clause, site } = constant;
        let loc = self.loc(written);
        // A constant the parser found no expression for is the parser's to
        // report.
        if written.kind() == EXPR && written.children_with_tokens().next().is_none() {
            return None;
        }
        let mut values = [Value::Error, Value::Error, Value::Error];
        // Evaluate the whole expression under each selection: a nested triple
        // can decide which branch of a conditional reads a value.
        let corners = [DelayCorner::Min, DelayCorner::Typ, DelayCorner::Max];
        for (corner, slot) in corners.into_iter().zip(&mut values) {
            let errors = self.error_attempts;
            match self.declaration_constant(ctx, written, site(corner)) {
                value @ (Value::Int(..) | Value::Real(_) | Value::Str(_)) => *slot = value,
                Value::Error => {
                    // The evaluator reports what it could not read; a failing
                    // parameter is reported at its declaration alone.
                    if errors == self.error_attempts {
                        self.error(
                            site(corner).code(),
                            loc,
                            format!("{what} could not be evaluated"),
                        );
                    }
                    return None;
                }
                _ => {
                    self.error(
                        site(corner).code(),
                        loc,
                        format!("{what} is a number ({clause}), and this value is an aggregate"),
                    );
                    return None;
                }
            }
        }
        let lowered = self.lower_expr(ctx, written);
        self.is_read(lowered).then_some((lowered, values))
    }

    /// Whether lowering read the whole of an expression: no part of it is
    /// one elaboration does not read, which the parser or the lowering
    /// reported.
    pub(super) fn is_read(&self, expr: ExprId) -> bool {
        let mut pending = vec![expr];
        while let Some(expr) = pending.pop() {
            let expr = self.design().expr(expr);
            if matches!(expr.kind, ExprKind::Unsupported) {
                return false;
            }
            pending.extend(expr.operands());
        }
        true
    }

    /// Report every earlier declaration that conflicts with this one (IEEE
    /// 1800 §30.4.4.4). Keep its ends for later diagnostics even if the
    /// declaration is excluded from the design.
    fn check_path_overlap(
        &mut self,
        declarations: &mut PathDeclarations,
        standing: Standing,
        later: PathEnds,
    ) -> bool {
        let (same, opposite, this, that) = match standing {
            Standing::Ifnone => (
                &mut declarations.ifnone,
                &declarations.unconditional,
                "an `ifnone` path",
                "an unconditional path",
            ),
            Standing::Unconditional => (
                &mut declarations.unconditional,
                &declarations.ifnone,
                "an unconditional path",
                "an `ifnone` path",
            ),
        };
        let mut valid = true;
        for earlier in opposite {
            let Some((source, destination)) = later.shared(earlier) else {
                continue;
            };
            let (source, destination) = (
                self.design().object(source).name.clone(),
                self.design().object(destination).name.clone(),
            );
            self.report(
                Diagnostic::error(
                    Code::Path,
                    later.loc,
                    format!(
                        "{this} from `{source}` to `{destination}`, which {that} declares \
                         too: a module path takes one or the other (IEEE 1800 §30.4.4.4)"
                    ),
                )
                .with_note(earlier.loc, "the other path is declared here"),
            );
            valid = false;
        }
        same.push(later);
        valid
    }
}
