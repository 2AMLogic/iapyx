//! Pulse control: what a specify block says of a pulse at the output of a
//! module path (IEEE 1364-2005 §14.6; IEEE 1800 §30.7).
//!
//! A `PATHPULSE$` specparam gives its limits to the module paths it names,
//! which may be written after it, so the limits are collected while the
//! items of a module are read and given to the paths at their end. A pulse
//! style and a showcancelled declaration become a [`PulseStyleDeclaration`]
//! of the instance. What a pulse then does is the kernel's to run.

use std::collections::HashMap;

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::SyntaxKind::*;

use super::decl::ConstantSite;
use super::plan::Value;
use super::specify::{Bits, End, PathDeclarations, SpecifyConstant, Written};
use super::{Ctx, Elaborator, NonValueName};
use crate::design::{
    Code, Diagnostic, ExprId, Loc, ObjectId, PathId, PulseLimits, PulseStyle,
    PulseStyleDeclaration, Severity,
};
use crate::typing::scope::identifier_key;

/// The source and the destination of a module path.
type Ends = (ObjectId, ObjectId);

/// What the pulse control of a module reads of its path declarations, and
/// the `PATHPULSE$` specparams it declares, while its items are read.
#[derive(Default)]
pub(super) struct PulseControl {
    /// The output bits the path declarations so far name, by their object,
    /// each with the first word of the declaration.
    outputs: HashMap<ObjectId, Vec<(Bits, Loc)>>,
    /// The paths of the module.
    paths: Vec<PathId>,
    /// The path declarations by their first input and first output terminal,
    /// where neither is a select. One that is reported gives the module no
    /// path, and is still what a specparam names.
    first_ends: HashMap<Ends, Vec<PathId>>,
    /// Whether a path declaration has a first terminal nothing is known of,
    /// because the parser or elaboration reported it.
    has_unread_ends: bool,
    /// Where each `PATHPULSE$` name is declared.
    names: HashMap<String, Loc>,
    specparams: Vec<PulseSpecparam>,
}

/// A `PATHPULSE$` specparam whose limits and names are read.
struct PulseSpecparam {
    name: String,
    loc: Loc,
    /// The ports its name can stand for: `None` for every path of the
    /// module. A `$` in the name of a port can leave more than one reading.
    ends: Option<Vec<Ends>>,
    limits: PulseLimits,
}

impl PulseControl {
    /// A path declaration the parser or elaboration could not read the first
    /// terminals of.
    pub(super) fn unread_path(&mut self) {
        self.has_unread_ends = true;
    }

    /// The ends of a path declaration: the first terminals, when neither is a
    /// select, and the output bits.
    pub(super) fn path_ends(&mut self, first: Option<Ends>, outputs: &[Bits], loc: Loc) {
        if let Some(ends) = first {
            self.first_ends.entry(ends).or_default();
        }
        for bits in outputs {
            self.outputs
                .entry(bits.object())
                .or_default()
                .push((*bits, loc));
        }
    }

    /// The path a declaration gave the module.
    pub(super) fn path(&mut self, first: Option<Ends>, path: PathId) {
        self.paths.push(path);
        if let Some(ends) = first {
            self.first_ends.entry(ends).or_default().push(path);
        }
    }

    /// The first path declaration that names one of these output bits.
    fn earlier_output(&self, bits: Bits) -> Option<Loc> {
        self.outputs
            .get(&bits.object())?
            .iter()
            .find(|(named, _)| named.overlaps(bits))
            .map(|(_, loc)| *loc)
    }
}

impl Elaborator<'_> {
    /// A `PATHPULSE$` specparam (IEEE 1800 A.2.4 `pulse_control_specparam`,
    /// §30.7.1): the reject and the error limit of the module paths it names,
    /// `PATHPULSE$a$y = (2, 9)`, or of every path of the module,
    /// `PATHPULSE$ = 3`. One limit is both. It is no constant of the module,
    /// so nothing is declared under its name, which is declared once as that
    /// of any specparam is. A range before the names of its declaration is
    /// read, and gives no limit its width ([`Self::specparam_range`]).
    pub(super) fn pulse_specparam(
        &mut self,
        ctx: Ctx,
        decl: &ast::SpecparamDecl,
        assign: &ast::SpecparamAssign,
        declarations: &mut PathDeclarations,
    ) {
        // A limit that is missing, one too many or not closed is the
        // parser's to report. One too many ends the list before it, and so
        // does a value that goes on where the parser could not read it.
        let closed = assign.pulse_control().is_none_or(|control| {
            control
                .syntax()
                .last_token()
                .is_some_and(|token| token.kind() == RPAREN)
        });
        let ended = decl
            .syntax()
            .children_with_tokens()
            .skip_while(|element| element.text_range() != assign.syntax().text_range())
            .skip(1)
            .find(|element| !element.is_trivia())
            .is_some_and(|next| matches!(next.kind(), COMMA | SEMI));
        if !closed || !ended || self.has_syntax_error(assign.syntax()) {
            return;
        }
        let Some(name) = assign.name() else { return };
        let written = match assign.pulse_control() {
            Some(control) => control.reject_limit().map(|r| (r, control.error_limit())),
            None => assign.value().map(|value| (value, None)),
        };
        let Some((reject, error)) = written else {
            return;
        };
        let loc = self.name_loc(assign.syntax());
        // A range before the names of the declaration is read as a
        // specparam's is (IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5), and no
        // limit takes its width: the limits are the constant expressions
        // written, delays of the module (IEEE 1800 §30.7.1).
        if let Some(range) = decl.syntax().child_node(DIMENSION) {
            self.specparam_range(ctx, decl.syntax(), &range);
        }
        if let Some(&first) = declarations.pulses.names.get(name) {
            self.duplicate_object(name, loc, first);
            return;
        }
        // The declaration written first keeps the name.
        let (earlier, later): (Vec<Loc>, Vec<Loc>) = self
            .declarations_of_name(ctx, name)
            .into_iter()
            .partition(|declared| declared.start < loc.start);
        if let Some(&first) = earlier.first() {
            self.duplicate_object(name, loc, first);
            return;
        }
        for declared in later {
            self.duplicate_object(name, declared, loc);
        }
        declarations.pulses.names.insert(name.to_owned(), loc);

        let ends = match name.strip_prefix("PATHPULSE$") {
            None | Some("") => Some(None),
            Some(terminals) => self.pulse_ends(ctx, name, terminals, loc).map(Some),
        };
        let limits = self.pulse_limits(ctx, name, &reject, error.as_ref());
        if let (Some(ends), Some(limits)) = (ends, limits) {
            declarations.pulses.specparams.push(PulseSpecparam {
                name: name.to_owned(),
                loc,
                ends,
                limits,
            });
        }
    }

    /// Where the module declares a name as anything but a pulse limit, in
    /// source order: an object, or an instance, a block, a task, a function
    /// or a genvar, which shares the namespace of the objects (IEEE 1800
    /// §3.13).
    fn declarations_of_name(&self, ctx: Ctx, name: &str) -> Vec<Loc> {
        let object = self
            .design()
            .lookup(ctx.scope, name)
            .map(|object| self.design().object(object).loc);
        let block = self
            .non_value_names
            .get(&ctx.scope)
            .and_then(|names| names.get(identifier_key(name)))
            .and_then(|declared| match declared {
                NonValueName::Block(loc) => Some(*loc),
                _ => None,
            });
        let other = self.hierarchy.scopes[ctx.plan_scope]
            .other_declaration(name)
            .map(|declared| self.loc(&declared));
        let mut found: Vec<Loc> = [object, block, other].into_iter().flatten().collect();
        found.sort_by_key(|loc| loc.start);
        found.dedup();
        found
    }

    /// The limits of a `PATHPULSE$` specparam: constant expressions, the
    /// error limit at least as large as the reject limit under each selection
    /// of a `min:typ:max` (IEEE 1800 §30.7). `None` when one is reported. The
    /// standard has no rule for a negative limit of a specparam, which is
    /// held as it is written.
    fn pulse_limits(
        &mut self,
        ctx: Ctx,
        name: &str,
        reject: &iapyx_syntax::SyntaxNode,
        error: Option<&iapyx_syntax::SyntaxNode>,
    ) -> Option<PulseLimits> {
        let mut limit = |which: &str, written| {
            self.specify_constant(
                ctx,
                written,
                SpecifyConstant {
                    what: &format!("the {which} limit of `{name}`"),
                    clause: "IEEE 1800 §30.7.1",
                    site: ConstantSite::PathDelay,
                },
            )
        };
        let low = limit("reject", reject);
        let Some(written) = error else {
            let (reject, _) = low?;
            return Some(PulseLimits {
                reject,
                error: reject,
            });
        };
        let high = limit("error", written);
        let ((reject, least), (error, most)) = (low?, high?);
        if most
            .iter()
            .zip(&least)
            .any(|(most, least): (&Value, &Value)| most.is_below(least))
        {
            self.error(
                Code::Path,
                self.loc(written),
                format!(
                    "the error limit of `{name}` is below its reject limit: it is at least as \
                     large (IEEE 1800 §30.7)"
                ),
            );
            return None;
        }
        Some(PulseLimits { reject, error })
    }

    /// The ports the name of a `PATHPULSE$` specparam gives after its prefix,
    /// `a$y`: each an end of a module path, and neither a select (IEEE 1800
    /// §30.7.1). The name of a port may hold a `$` of its own, so every `$`
    /// may be the one between the two. `None` when no reading gives two such
    /// ports, which is reported.
    fn pulse_ends(&mut self, ctx: Ctx, name: &str, terminals: &str, loc: Loc) -> Option<Vec<Ends>> {
        let splits: Vec<(&str, &str)> = terminals
            .match_indices('$')
            .map(|(at, _)| (&terminals[..at], &terminals[at + 1..]))
            .filter(|(source, destination)| !source.is_empty() && !destination.is_empty())
            .collect();
        let declared: Vec<((&str, &str), Ends)> = splits
            .iter()
            .filter_map(|&(source, destination)| {
                let design = self.design();
                let ends = (
                    design.lookup(ctx.scope, source)?,
                    design.lookup(ctx.scope, destination)?,
                );
                Some(((source, destination), ends))
            })
            .collect();
        let conforming: Vec<Ends> = declared
            .iter()
            .filter(|((from, to), (source, destination))| {
                self.signal_width(*source, from, End::Source, None).is_ok()
                    && self
                        .signal_width(*destination, to, End::Destination, None)
                        .is_ok()
            })
            .map(|(_, ends)| *ends)
            .collect();
        if !conforming.is_empty() {
            return Some(conforming);
        }
        // Two declared names, or the only reading there is, say which name is
        // wrong; the rule of an end of a path reports it.
        let reading = match (declared.first(), splits.as_slice()) {
            (Some((reading, _)), _) => Some(*reading),
            (None, [reading]) => Some(*reading),
            _ => None,
        };
        let Some((source, destination)) = reading else {
            self.error(
                Code::Path,
                loc,
                format!(
                    "`{name}` names no module path: a pulse limit is written \
                     `PATHPULSE$input$output` for one path, or `PATHPULSE$` for every path of \
                     the module (IEEE 1800 §30.7.1)"
                ),
            );
            return None;
        };
        for (port, end) in [(source, End::Source), (destination, End::Destination)] {
            let written = Written {
                name: port,
                name_loc: loc,
                select: None,
                loc,
            };
            self.specify_signal(ctx, &written, end);
        }
        None
    }

    /// Gives the module paths the limits of the `PATHPULSE$` specparams of
    /// the module, once all its items are read (IEEE 1800 §30.7.1): those of
    /// the specparam that names the first input and the first output terminal
    /// of the declaration, or else those of the one that names every path. A
    /// specparam that names anything else is ignored, with a warning.
    pub(super) fn give_pulse_limits(&mut self, declarations: PathDeclarations) {
        let PulseControl {
            paths,
            first_ends,
            has_unread_ends,
            specparams,
            ..
        } = declarations.pulses;
        let (every, named): (Vec<_>, Vec<_>) = specparams
            .into_iter()
            .partition(|specparam| specparam.ends.is_none());
        for specparam in every {
            for path in &paths {
                self.builder.set_pulse_limits(*path, specparam.limits);
            }
        }
        for specparam in named {
            let PulseSpecparam {
                name, loc, limits, ..
            } = &specparam;
            let found: Vec<(&Ends, &Vec<PathId>)> = specparam
                .ends
                .iter()
                .flatten()
                .filter_map(|ends| first_ends.get_key_value(ends))
                .collect();
            match found.as_slice() {
                [(_, paths)] => {
                    for path in *paths {
                        self.builder.set_pulse_limits(*path, *limits);
                    }
                }
                [] if has_unread_ends => {}
                [] => {
                    let mut ignored = Diagnostic::error(
                        Code::Path,
                        *loc,
                        format!(
                            "`{name}` names no module path of the module and is ignored: a pulse \
                             limit names the first input and the first output terminal of a path \
                             declaration (IEEE 1800 §30.7.1)"
                        ),
                    );
                    ignored.severity = Severity::Warning;
                    self.report(ignored);
                }
                several => {
                    let readings: Vec<String> = several
                        .iter()
                        .map(|((source, destination), _)| {
                            let name = |id: ObjectId| &self.design().object(id).name;
                            format!("from `{}` to `{}`", name(*source), name(*destination))
                        })
                        .collect();
                    self.error(
                        Code::Path,
                        *loc,
                        format!(
                            "`{name}` names more than one module path of the module: {} (IEEE \
                             1800 §30.7.1)",
                            readings.join(" and ")
                        ),
                    );
                }
            }
        }
    }

    /// A pulse style or a showcancelled declaration (IEEE 1800 §30.7.4): the
    /// outputs it names behave as it says. Each is an output or an inout port
    /// of the module, or a constant select of one, and no path declaration
    /// before it names the same output (§30.7.4.1, §30.7.4.2). A declaration
    /// that breaks one of these is reported and the instance holds none.
    pub(super) fn pulse_style_declaration(
        &mut self,
        ctx: Ctx,
        decl: &ast::PulseDecl,
        declarations: &PathDeclarations,
    ) {
        // A list the parser could not read is the parser's to report.
        if self.has_syntax_error(decl.syntax()) {
            return;
        }
        let Some(style) = decl.keyword().and_then(PulseStyle::from_keyword) else {
            return;
        };
        let mut whole = true;
        let mut outputs: Vec<ExprId> = Vec::new();
        for terminal in decl.outputs() {
            let Some((output, bits)) = self.path_terminal(ctx, &terminal, End::Styled) else {
                whole = false;
                continue;
            };
            if let Some(path) = declarations.pulses.earlier_output(bits) {
                self.report(
                    Diagnostic::error(
                        Code::Path,
                        self.loc(terminal.syntax()),
                        format!(
                            "`{}` names the output `{}` after a module path declaration does: it \
                             comes before every path to the output (IEEE 1800 {})",
                            style.keyword(),
                            self.design().expr_text(output),
                            style.clause()
                        ),
                    )
                    .with_note(path, "the path is declared here"),
                );
                whole = false;
            }
            outputs.push(output);
        }
        if whole {
            self.builder.add_pulse_style(PulseStyleDeclaration {
                instance: ctx.instance,
                scope: ctx.scope,
                style,
                outputs: outputs.into_boxed_slice(),
                loc: self.loc(decl.syntax()),
            });
        }
    }
}
