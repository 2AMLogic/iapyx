//! The recursive-descent parser: tokens to a lossless tree (IEEE 1364-2005,
//! Annex A, and the productions IEEE 1800 adds to Annex A).
//!
//! The parser reads the token stream the lexer produces, keeping trivia in
//! the tree, and builds one node per production of Annex A. It never
//! panics and never fails: when a token is not what a production expects,
//! it records a diagnostic, skips to the next statement or item boundary
//! inside an [`ERROR`] node, and carries on, so one run reports one
//! diagnostic per bad construct. After the first diagnostic inside a
//! construct, further diagnostics for the same construct are suppressed
//! until the next boundary, so a single mistake reports once.
//!
//! A compiler directive is trivia and a text macro substitution is an
//! opaque item, so a file that has not been preprocessed still parses.
//!
//! The productions of Verilog-2005 are in this file; the productions IEEE
//! 1800 adds to its synthesizable half are in `sv` and those of its
//! verification half in `verification`, reached from the places a
//! construct of either language may appear. A production the two
//! languages share, a module header or a continuous assignment, is parsed
//! here for both.

mod sv;
mod verification;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::diagnostics::Diagnostic;
use crate::green::{Event, TreeBuilder};
use crate::lexer::{lex_in, RawToken};
use crate::syntax_kind::SyntaxKind::{self, *};
use crate::text::{TextRange, TextSize};

use crate::{Language, LineIndex, Parse};

pub use crate::parse;

/// The deepest nesting of expressions the parser follows before it stops
/// and reports, so a pathological input cannot overflow the stack.
const MAX_DEPTH: usize = 200;

/// The deepest nesting of statements and generate items the parser follows
/// before it reports the construct and skips it, so that recursion stays off
/// the thread stack (it is separate from `MAX_DEPTH`, which bounds
/// expressions; a parameterised library can nest generate blocks well past
/// 200 levels, so this limit is higher).
const MAX_NEST: usize = 500;

/// A mark the parser opens a node with; `complete` closes it.
type Mark = usize;

/// Parses the text of one file in `language`.
pub fn parse_in(source: &str, language: Language) -> Parse {
    let lexed = lex_in(source, language);
    let mut tokens = lexed.tokens;
    tokens.push(RawToken {
        kind: EOF,
        range: TextRange::empty(TextSize::of(source.len())),
    });
    let diagnostics: Vec<Diagnostic> = lexed
        .errors
        .into_iter()
        .map(|error| Diagnostic::error(error.range, error.message))
        .collect();
    let lines = LineIndex::new(source);
    let mut parser = Parser {
        source,
        groups: token_groups(&tokens),
        tokens,
        pos: 0,
        language,
        events: Vec::new(),
        lexical_diagnostic_count: diagnostics.len(),
        diagnostics,
        suppress: false,
        reported_at: None,
        offered_again: None,
        depth: 0,
        nest: 0,
        cut_at: None,
        body_ends: Vec::new(),
        assertion_context: None,
        in_return_or_call_args: false,
        production: 0,
    };
    parser.source_text();
    let mut builder = TreeBuilder::new();
    for event in &parser.events {
        match *event {
            Event::Start(kind) => builder.start(kind),
            Event::Token(kind, len) => builder.token(kind, len),
            Event::Finish => builder.finish(),
        }
    }
    let green = builder.finish_tree();
    Parse {
        source: Arc::from(source),
        green,
        language,
        diagnostics: parser.diagnostics,
        lines,
    }
}

/// Each `(` and `[` of `tokens` in order, with the index of the token after
/// the group it opens. A `(` that no `)` closes opens a group up to the
/// `EOF`; a `[` that no `]` closes opens none, and its group ends at itself.
/// Parentheses and brackets are paired apart, each without regard to the
/// other, so a lookahead past one kind is not misled by an error in the other.
fn token_groups(tokens: &[RawToken]) -> Vec<(usize, usize)> {
    let mut groups = Vec::new();
    let (mut parens, mut brackets) = (Vec::new(), Vec::new());
    for (index, token) in tokens.iter().enumerate() {
        let closed = match token.kind {
            LPAREN => {
                parens.push(groups.len());
                groups.push((index, tokens.len() - 1));
                None
            }
            LBRACKET => {
                brackets.push(groups.len());
                groups.push((index, index));
                None
            }
            RPAREN => parens.pop(),
            RBRACKET => brackets.pop(),
            _ => None,
        };
        if let Some(group) = closed {
            groups[group].1 = index + 1;
        }
    }
    groups
}

struct Parser<'s> {
    source: &'s str,
    /// Every token, trivia included, ending with a zero-length `EOF`.
    tokens: Vec<RawToken>,
    /// The groups `token_groups` finds, so that a lookahead steps over one
    /// without walking its tokens.
    groups: Vec<(usize, usize)>,
    /// The index into `tokens` of the next token, which may be trivia.
    pos: usize,
    /// The language the text is read as.
    language: Language,
    events: Vec<Event>,
    /// The lexer diagnostics occupy the start of `diagnostics` in source order.
    lexical_diagnostic_count: usize,
    diagnostics: Vec<Diagnostic>,
    /// Whether a diagnostic was already recorded for the construct being
    /// parsed; set by `error`, cleared at each statement or item boundary.
    suppress: bool,
    /// The index in `tokens` of the token the last diagnostic was
    /// recorded at.
    reported_at: Option<usize>,
    /// The token a loop offers to an item again after the item before it
    /// reported that token and stopped there; no diagnostic names it
    /// again. See `begin_item`.
    offered_again: Option<usize>,
    /// Nesting depth of expressions, bounded by `MAX_DEPTH`.
    depth: usize,
    /// Nesting depth of statements and generate items, bounded by `MAX_NEST`.
    nest: usize,
    /// The token at which a construct that lacks its closer was cut short
    /// because a description opens there. A module or an interface that
    /// opens at that token is no item of the bodies around the construct:
    /// see `description`.
    cut_at: Option<usize>,
    /// The keywords that close the module, interface and program bodies
    /// being read, outermost first: see `description`.
    body_ends: Vec<SyntaxKind>,
    /// The assertion grammar in use, if any. Both grammars allow sequence
    /// repetition, but they differ in the operators an operand can contain.
    assertion_context: Option<AssertionContext>,
    /// Whether the current expression is inside a return value or call argument.
    in_return_or_call_args: bool,
    /// How many `randsequence` bodies are being read, where a statement
    /// may be a production of IEEE 1800 §18.17.
    production: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AssertionContext {
    Property,
    Sequence,
}

/// The declaration inherited by the next Verilog-2005 header port (§12.3.3).
#[derive(Clone, Copy, PartialEq, Eq)]
enum VerilogPorts {
    NonAnsi,
    Net,
    OutputVariable,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GenerateContext {
    Module,
    Checker,
}

/// Only a concatenation used as a primary may carry a trailing select (A.8.4).
#[derive(Clone, Copy, PartialEq, Eq)]
enum ConcatContext {
    Primary,
    Bare,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PathStart {
    Name,
    /// A `$unit::` target of an assignment or task name takes ordinary call
    /// arguments.
    UnitScope,
    /// A `$root.` statement target or task name takes ordinary call arguments.
    RootPath,
    /// An expression starting with a system identifier uses system call arguments.
    SystemExpr,
}

/// What a delay without parentheses stands before. An operator after it
/// opens the value of an assignment, `q <= #D -x;`, and nothing else a
/// delay stands before.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DelayBefore {
    /// The value of a procedural assignment.
    Value,
    /// A statement, the target of a `->>`, the names of a net declaration,
    /// a continuous assignment, the instances of a gate or of a user-defined
    /// primitive, or the signals of a clocking item.
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StatementForm {
    Statement,
    StatementOrNull,
    IfElseBranch,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExprContext {
    Normal,
    /// The outermost expression of a SystemVerilog `if` may end in a predicate list.
    IfPredicate,
    /// Leave the next `&&&` or `?` to the predicate containing this term.
    PredicateTerm,
    /// A constant case pattern ends at its arm's guard or colon (§12.6.1).
    CasePattern,
}

impl ExprContext {
    fn right_operand(self) -> Self {
        match self {
            Self::IfPredicate => Self::Normal,
            other => other,
        }
    }
}

// ---- tokens and events ----------------------------------------------------

impl<'s> Parser<'s> {
    /// The index of the first non-trivia token at or after `pos`. A loop
    /// keeps this index before it calls a production and compares it
    /// after, to tell whether the production read a token: `pos` alone
    /// cannot tell, since opening a node emits the white space before a
    /// token and moves it.
    fn raw(&self) -> usize {
        self.skip_trivia(self.pos)
    }

    fn kind(&self) -> SyntaxKind {
        self.tokens[self.raw()].kind
    }

    /// The kind of the `n`-th non-trivia token ahead.
    fn nth(&self, n: usize) -> SyntaxKind {
        self.tokens[self.ahead(n)].kind
    }

    /// The index of the `n`-th non-trivia token ahead, or that of the `EOF`
    /// when the text ends before it. `nth` walks from the current token each
    /// time, so a lookahead of unbounded length keeps an index instead and
    /// moves it with `after`, `after_parens` and `after_brackets`.
    fn ahead(&self, n: usize) -> usize {
        (0..n).fold(self.raw(), |index, _| self.after(index))
    }

    /// The index of the non-trivia token after the one at `index`; the `EOF`
    /// has none after it and stays.
    fn after(&self, index: usize) -> usize {
        if self.tokens[index].kind == EOF {
            return index;
        }
        self.skip_trivia(index + 1)
    }

    /// The index of the first non-trivia token at or after `index`.
    fn skip_trivia(&self, mut index: usize) -> usize {
        while self.tokens[index].kind.is_trivia() {
            index += 1;
        }
        index
    }

    /// The index of the token after the `( ... )` or `[ ... ]` that opens at
    /// `index`, or `index` itself for a `[` that nothing closes.
    fn after_group(&self, index: usize) -> usize {
        match self.groups.binary_search_by_key(&index, |group| group.0) {
            Ok(group) => self.skip_trivia(self.groups[group].1),
            Err(_) => index,
        }
    }

    /// The index of the token after the `( ... )` that starts at `index`, or
    /// `index` itself when none does.
    fn after_parens(&self, index: usize) -> usize {
        if self.tokens[index].kind == LPAREN {
            self.after_group(index)
        } else {
            index
        }
    }

    /// The index of the token after the `[ ... ]` groups that start at
    /// `index`, or `index` itself when none does. A `[` that nothing closes
    /// starts no group, so the index is that of the `[`.
    fn after_brackets(&self, mut index: usize) -> usize {
        while self.tokens[index].kind == LBRACKET {
            let after = self.after_group(index);
            if after == index {
                break;
            }
            index = after;
        }
        index
    }

    /// Whether the text is read as IEEE 1800.
    fn is_sv(&self) -> bool {
        self.language.is_systemverilog()
    }

    fn at(&self, kind: SyntaxKind) -> bool {
        self.kind() == kind
    }

    fn at_any(&self, kinds: &[SyntaxKind]) -> bool {
        kinds.contains(&self.kind())
    }

    /// The range of the current token; the end of the text at `EOF`.
    fn range(&self) -> TextRange {
        self.tokens[self.raw()].range
    }

    fn text(&self) -> &'s str {
        let (start, end) = self.range().as_usize();
        &self.source[start..end]
    }

    /// Emits the trivia before the current token, then the token.
    fn bump(&mut self) {
        self.flush_trivia();
        let token = self.tokens[self.pos];
        if token.kind == EOF {
            return;
        }
        self.events
            .push(Event::Token(token.kind, TextSize::of(token.range.len())));
        self.pos += 1;
    }

    /// Emits the trivia before the current token and leaves the token.
    fn flush_trivia(&mut self) {
        self.emit_trivia(self.raw());
    }

    /// Emits the trivia before the token at `end`, an index no later than
    /// that of the current token.
    fn emit_trivia(&mut self, end: usize) {
        while self.pos < end {
            let token = self.tokens[self.pos];
            self.events
                .push(Event::Token(token.kind, TextSize::of(token.range.len())));
            self.pos += 1;
        }
    }

    /// Opens a node. The trivia before the current token is emitted
    /// first, into the node still open, so a node holds none of the white
    /// space or comments that precede its first token.
    fn start(&mut self, kind: SyntaxKind) -> Mark {
        self.flush_trivia();
        self.events.push(Event::Start(kind));
        self.events.len() - 1
    }

    fn complete(&mut self, _mark: Mark) {
        self.events.push(Event::Finish);
    }

    /// Gives an open node another kind, once a later token says which.
    fn retype(&mut self, mark: Mark, kind: SyntaxKind) {
        self.events[mark] = Event::Start(kind);
    }

    /// Whether the current token is followed by `kind` with no trivia
    /// between.
    fn followed_adjacent(&self, kind: SyntaxKind) -> bool {
        self.tokens
            .get(self.raw() + 1)
            .is_some_and(|next| next.kind == kind)
    }

    /// Whether an attribute instance `(* ... *)` opens here.
    fn at_attribute(&self) -> bool {
        self.at(LPAREN) && self.followed_adjacent(STAR)
    }

    /// Consumes the current token when it is `kind`.
    fn eat(&mut self, kind: SyntaxKind) -> bool {
        if self.at(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    /// Consumes the current token when it is `kind`; otherwise records a
    /// diagnostic and leaves the token. The `(` of an attribute instance
    /// that opens the next description is no `(` of the construct before.
    fn expect(&mut self, kind: SyntaxKind) -> bool {
        let opens_description = self.at_attribute() && self.at_end_of_description();
        if !opens_description && self.eat(kind) {
            return true;
        }
        let expected = if kind.is_keyword() {
            format!("`{}`", kind.name())
        } else {
            kind.name().to_string()
        };
        if is_closer(kind) && self.at_end_of_description() {
            self.cut_at = Some(self.raw());
        }
        self.error(format!("expected {expected}, found {}", self.found()));
        false
    }

    /// The current token as a diagnostic names it.
    fn found(&self) -> String {
        let kind = self.kind();
        if kind == EOF {
            return "the end of the file".into();
        }
        let text: String = self.text().chars().take(24).collect();
        match kind {
            IDENT | ESCAPED_IDENT | SYSTEM_IDENT | INT_NUMBER | REAL_NUMBER | BASED_DIGITS
            | STRING => format!("`{text}`"),
            _ => format!("`{text}`"),
        }
    }

    /// Records a diagnostic for the current token unless this construct
    /// already has one.
    fn error(&mut self, message: impl Into<String>) {
        let range = self.range();
        self.error_at(range, message);
    }

    /// Records a diagnostic for the current token unless this construct
    /// already has one, or the token already has one: a token a loop
    /// offered to an item again, see `begin_item`.
    fn error_at(&mut self, range: TextRange, message: impl Into<String>) {
        if self.suppress || self.offered_again == Some(self.raw()) {
            return;
        }
        self.suppress = true;
        self.reported_at = Some(self.raw());
        self.diagnostics
            .push(Diagnostic::error(range, message.into()));
    }

    fn reset_suppress(&mut self) {
        self.suppress = false;
    }

    fn lexer_reported(&self, start: TextSize) -> bool {
        self.diagnostics[..self.lexical_diagnostic_count]
            .binary_search_by_key(&start, |diagnostic| diagnostic.range.start)
            .is_ok()
    }

    /// Starts an item of a loop over items or statements. The item
    /// before may have stopped at the token now offered after
    /// reporting it, having read symbols before it, as an entry that
    /// lacks its `;` does. The loop cannot tell whether the item reads
    /// the token, so it offers the token once more, and no diagnostic
    /// names it again: the item reads it as the start of the next item,
    /// or leaves it to the loop's recovery, `recover_stuck` or its
    /// like. What the item reports at the tokens after this one is
    /// recorded as usual.
    fn begin_item(&mut self) {
        self.reset_suppress();
        self.offered_again = (self.reported_at == Some(self.raw())).then_some(self.raw());
    }

    /// Enters a nested expression, reporting once at the depth limit.
    fn enter(&mut self) -> bool {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            self.error("expression nested too deeply");
            self.depth -= 1;
            return false;
        }
        true
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }

    /// Enters a nested statement or generate item. At the limit it reports
    /// once, wraps the rest of the construct in an error node (balanced
    /// `begin`/`fork`/`case` groups are skipped whole) and returns `false`.
    fn enter_nest(&mut self) -> bool {
        if self.nest >= MAX_NEST {
            self.error("statements or generate items nested too deeply");
            self.skip_nested_construct();
            return false;
        }
        self.nest += 1;
        true
    }

    fn leave_nest(&mut self) {
        self.nest -= 1;
    }

    /// Skips through the terminating semicolon, leaving the closer of an
    /// enclosing construct or its `else` for the caller.
    fn skip_nested_construct(&mut self) {
        let mark = self.start(ERROR);
        self.skip_to_construct_end();
        self.complete(mark);
    }

    /// Skips to the end of the construct, where `nested_construct_end`
    /// stops, inside the node already open.
    fn skip_to_construct_end(&mut self) {
        let end = self.nested_construct_end();
        while self.raw() < end {
            self.bump();
        }
    }

    /// The raw token index where recovery stops. Semicolons and `else`
    /// inside a delimited group (such as an inline constraint) belong to
    /// that group. If its closer is missing, recover at the first such
    /// boundary so the next statement can still be parsed. No construct
    /// skipped here holds a description, so the scan ends at the next one,
    /// whatever is still open.
    fn nested_construct_end(&self) -> usize {
        let mut blocks = 0usize;
        let mut delimiters = 0usize;
        let mut fallback = None;
        // The first of the attribute instances that end at `index`.
        let mut attributes = None;
        let mut index = self.raw();
        loop {
            if let Some(end) = self.attribute_end(index) {
                attributes.get_or_insert(index);
                index = end;
                continue;
            }
            let attributes = attributes.take();
            let kind = self.tokens[index].kind;
            match kind {
                _ if self.description_keyword_from(index).is_some() => {
                    index = attributes.unwrap_or(index);
                    break;
                }
                kind if kind.is_block_start() || kind.is_case_keyword() => blocks += 1,
                kind if kind.is_block_end() || kind == KW_endcase => {
                    if blocks == 0 {
                        break;
                    }
                    blocks -= 1;
                }
                KW_endfunction | KW_endtask | KW_endgenerate | KW_endmodule | KW_endinterface
                | KW_endpackage | KW_endspecify | KW_endtable | KW_endprimitive | KW_endconfig
                    if blocks == 0 =>
                {
                    break;
                }
                kind if blocks == 0 && kind.is_verification_end() => break,
                LPAREN | LBRACKET | LBRACE => delimiters += 1,
                RBRACE if blocks == 0 && delimiters == 0 => break,
                RPAREN | RBRACKET | RBRACE => {
                    delimiters = delimiters.saturating_sub(1);
                    if delimiters == 0 {
                        fallback = None;
                    }
                }
                SEMI | KW_else if blocks == 0 => {
                    let end = if kind == SEMI { index + 1 } else { index };
                    if delimiters == 0 {
                        return end;
                    }
                    fallback.get_or_insert(end);
                }
                EOF => break,
                _ => {}
            }
            index += 1;
        }
        fallback.unwrap_or(index)
    }

    /// Whether item recovery leaves the current token in place: it may
    /// start a module item (§A.1.4), or an item of a body IEEE 1800
    /// defines, an interface or a package (§A.1.2, §A.1.4); it is a `;`;
    /// or it is the keyword that closes the construct being parsed, a
    /// module, a package, an interface, a generate region or block, a
    /// specify block, a primitive table or a configuration. Recovery never
    /// takes that keyword: the loop that tests for it reads it, so every
    /// keyword a loop of items tests for is listed here. The keywords only
    /// IEEE 1800 reserves never occur in Verilog-2005.
    fn at_item_start(&self) -> bool {
        match self.kind() {
            SEMI | KW_endmodule | KW_endprimitive | KW_endgenerate | KW_endspecify | KW_end
            | KW_endtable | KW_endconfig | KW_module | KW_macromodule | KW_primitive
            | KW_config | KW_always | KW_initial | KW_assign | KW_defparam | KW_parameter
            | KW_localparam | KW_specparam | KW_specify | KW_generate | KW_if | KW_case
            | KW_casez | KW_casex | KW_for | KW_reg | KW_integer | KW_real | KW_time
            | KW_realtime | KW_event | KW_genvar | KW_function | KW_task | IDENT
            | ESCAPED_IDENT | MACRO_CALL | LPAREN | EOF => true,
            KW_endinterface | KW_endpackage | KW_interface | KW_package | KW_always_comb
            | KW_always_ff | KW_always_latch | KW_final | KW_typedef | KW_import | KW_export
            | KW_timeunit | KW_timeprecision | KW_nettype | KW_bind | KW_let | KW_modport
            | KW_var | KW_const | KW_struct | KW_union | KW_enum | KW_void | KW_type
            | KW_default | KW_global => true,
            kind if kind.is_verification_item()
                || kind.is_verification_end()
                || kind.is_lifetime() =>
            {
                true
            }
            // A type or a checker named through the compilation unit.
            SYSTEM_IDENT if self.sv_at_declaration() || self.at_checker_instantiation() => true,
            kind => {
                kind.is_port_direction()
                    || kind.is_net_type()
                    || kind.is_gate_type()
                    || kind.is_data_type_keyword()
            }
        }
    }

    /// Skips to the next item boundary inside an `ERROR` node, eating a
    /// `;` that ends the bad item.
    fn recover_items(&mut self) {
        if self.at_item_start() {
            return;
        }
        let mark = self.start(ERROR);
        while !self.at_item_start() {
            self.bump();
        }
        self.eat(SEMI);
        self.complete(mark);
    }

    /// Whether the current token ends a statement or starts the next one,
    /// or starts the next description, which no statement holds.
    fn at_stmt_boundary(&self) -> bool {
        matches!(
            self.kind(),
            SEMI | KW_end
                | RBRACE
                | KW_join
                | KW_else
                | KW_endcase
                | KW_begin
                | KW_fork
                | KW_if
                | KW_case
                | KW_casez
                | KW_casex
                | KW_for
                | KW_while
                | KW_repeat
                | KW_forever
                | KW_wait
                | KW_disable
                | KW_assign
                | KW_deassign
                | KW_force
                | KW_release
                | HASH
                | AT
                | ARROW
                | KW_endmodule
                | KW_endfunction
                | KW_endtask
                | KW_endgenerate
                | KW_endspecify
                | KW_endtable
                | KW_endprimitive
                | KW_endconfig
                | IDENT
                | ESCAPED_IDENT
                | SYSTEM_IDENT
                | LBRACE
                | LPAREN
                | MACRO_CALL
                | EOF
        ) || (self.is_sv() && self.sv_at_stmt_boundary())
            || self.at_end_of_description()
    }

    /// Skips to the next statement boundary inside an `ERROR` node, eating
    /// a `;` that ends the bad statement. The first token skipped is
    /// reported, unless the construct before it was reported already, the
    /// lexer reported the token, or a loop offered the token again after
    /// the item before reported it (see `begin_item`): a statement that
    /// reads nothing of the token does not report it, so after a good
    /// statement the token would otherwise be skipped in silence. The
    /// report does not set `suppress`, so an independently missing closer
    /// after the skipped tokens is still reported.
    fn recover_stmts(&mut self) {
        if self.at_stmt_boundary() {
            return;
        }
        let range = self.range();
        if !self.suppress
            && self.offered_again != Some(self.raw())
            && !self.lexer_reported(range.start)
        {
            let message = format!("expected a statement, found {}", self.found());
            self.diagnostics.push(Diagnostic::error(range, message));
        }
        let mark = self.start(ERROR);
        while !self.at_stmt_boundary() {
            self.bump();
        }
        self.eat(SEMI);
        self.complete(mark);
    }

    /// Whether a token may start an expression (§A.8.1).
    fn at_expr_start(&self) -> bool {
        match self.kind() {
            IDENT | ESCAPED_IDENT | SYSTEM_IDENT | INT_NUMBER | REAL_NUMBER | STRING | BASE
            | LBRACE | MACRO_CALL | BASED_DIGITS | UNBASED => true,
            LPAREN => !self.at_attribute() || self.nth(1) == STAR && self.nth(2) != RPAREN,
            kind => self.at_unary() || is_unary_keyword(kind) || self.sv_at_expr_start(kind),
        }
    }

    /// Whether an opening parenthesis begins a parenthesised expression
    /// rather than an attribute instance.
    fn at_paren_expr(&self) -> bool {
        self.at(LPAREN) && !self.at_attribute()
    }

    /// Whether the current token is a unary operator (§5.1.1), the prefix
    /// `++` and `--` of IEEE 1800 included. A `*` before `)` closes an
    /// attribute instance and is no operator.
    fn at_unary(&self) -> bool {
        matches!(
            self.kind(),
            PLUS | DASH
                | PLUS2
                | DASH2
                | BANG
                | TILDE
                | AMP
                | PIPE
                | CARET
                | TILDE_AMP
                | TILDE_PIPE
                | TILDE_CARET
                | CARET_TILDE
        )
    }

    /// Whether the next non-trivia token is `)`.
    fn nth_is_rparen(&self) -> bool {
        self.nth(1) == RPAREN
    }

    /// Whether the current token is a binary operator at this point: a
    /// `*` that closes an attribute is not one.
    fn at_binary(&self) -> Option<u8> {
        if self.at(STAR) && self.nth_is_rparen() {
            return None;
        }
        if self.is_sv() && self.at(PIPE) && self.nth(1) == ARROW {
            // `|->` opens a property implication (§A.2.10), not `|` then
            // `->`.
            return None;
        }
        binary_precedence(self.kind())
    }
}

fn is_unary_keyword(kind: SyntaxKind) -> bool {
    matches!(kind, KW_posedge | KW_negedge)
}

/// The alternatives to an identifier in an array method name (§A.8.2).
pub(crate) fn is_array_method_keyword(kind: SyntaxKind) -> bool {
    matches!(kind, KW_unique | KW_and | KW_or | KW_xor)
}

/// Advance past the children of the node whose start was just read.
fn skip_node(events: &mut core::slice::Iter<'_, Event>) {
    let mut depth = 1;
    for event in events {
        match event {
            Event::Start(_) => depth += 1,
            Event::Finish => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            Event::Token(..) => {}
        }
    }
}

/// A select preserves its receiver's status as a variable (§A.8.5). A
/// property of a returned handle can name storage, but a method returns a
/// value. Inspect only the targets, skipping arguments, indices and ranges.
/// [`crate::ast::Lvalue::writes_call_result`] reads the same from the tree.
fn writes_call_result(events: &[Event]) -> bool {
    let mut events = events.iter();
    while let Some(event) = events.next() {
        match event {
            Event::Start(CALL) => return true,
            Event::Start(EXPR | PAREN_EXPR | SELECT_EXPR | CONCAT | STREAM_CONCAT) => {}
            Event::Start(MEMBER_EXPR) => {
                while let Some(child) = events.next() {
                    match child {
                        Event::Start(ARG_LIST | WITH_CLAUSE) => return true,
                        Event::Start(PATH_NAME)
                            if matches!(events.as_slice().first(),
                                Some(Event::Token(name, _)) if is_array_method_keyword(*name)
                            ) =>
                        {
                            return true
                        }
                        Event::Start(_) => skip_node(&mut events),
                        Event::Finish => break,
                        Event::Token(..) => {}
                    }
                }
            }
            Event::Start(_) => skip_node(&mut events),
            _ => {}
        }
    }
    false
}

/// Whether a keyword closes a construct that holds items or statements.
fn is_closer(kind: SyntaxKind) -> bool {
    kind.is_block_end()
        || kind.is_verification_end()
        || matches!(
            kind,
            KW_endfunction
                | KW_endtask
                | KW_endgenerate
                | KW_endspecify
                | KW_endcase
                | KW_endmodule
                | KW_endinterface
                | KW_endpackage
        )
}

/// Whether a token is a compound assignment operator.
fn is_compound_assignment(kind: SyntaxKind) -> bool {
    kind.compound_assignment_operator().is_some()
}

/// Whether a token assigns to what stands before it (§A.6.2): `=`, `<=`,
/// a compound assignment operator, or the postfix `++` and `--` of an
/// `inc_or_dec_expression` (§11.4.1).
fn assigns(kind: SyntaxKind) -> bool {
    kind == EQ || kind == LE || matches!(kind, PLUS2 | DASH2) || is_compound_assignment(kind)
}

/// The precedence of a binary operator: a larger number binds tighter
/// (§5.1, Table 5-4; IEEE 1800 Table 11-5 for `inside` and `matches`).
/// `None` when the token is no binary operator here.
fn binary_precedence(kind: SyntaxKind) -> Option<u8> {
    Some(match kind {
        POW => 12,
        STAR | SLASH | PERCENT => 11,
        PLUS | DASH => 10,
        SHL | SHR | ASHL | ASHR => 9,
        LT | LE | GT | GE | KW_inside | KW_matches => 8,
        EQ2 | NE | EQ3 | NE3 | EQ_QUESTION | NE_QUESTION => 7,
        AMP => 6,
        CARET | CARET_TILDE | TILDE_CARET => 5,
        PIPE => 4,
        AND2 => 3,
        OR2 => 2,
        _ => return None,
    })
}

// ---- source text and descriptions ----------------------------------------

impl<'s> Parser<'s> {
    fn source_text(&mut self) {
        // The root opens before any trivia is emitted, so trailing trivia
        // at the end of the file stays inside it.
        self.events.push(Event::Start(SOURCE_FILE));
        let mark = self.events.len() - 1;
        while !self.at(EOF) {
            let before = self.raw();
            match self.kind_after_attributes() {
                KW_module | KW_macromodule => {
                    self.reset_suppress();
                    self.module_decl();
                }
                KW_primitive => {
                    self.reset_suppress();
                    self.udp_decl();
                }
                KW_config => {
                    self.reset_suppress();
                    self.config_decl();
                }
                _ if self.is_sv() && self.sv_description() => {}
                _ => {
                    self.error(format!(
                        "expected a module, a primitive or a configuration, found {}",
                        self.found()
                    ));
                    let error = self.start(ERROR);
                    self.recover_to_description();
                    self.complete(error);
                }
            }
            if self.raw() == before {
                let error = self.start(ERROR);
                self.bump();
                self.complete(error);
            }
        }
        self.flush_trivia();
        self.complete(mark);
    }

    /// Skips to the next description, or to the end of the file, inside
    /// the node being built.
    fn recover_to_description(&mut self) {
        while !self.at(EOF) && !self.at_end_of_description() {
            self.bump();
        }
    }

    /// The first token after any attribute instances that open a
    /// description, so an attribute before `module` stays inside the
    /// module's node (§12.1.1).
    fn kind_after_attributes(&self) -> SyntaxKind {
        self.tokens[self.index_after_attributes()].kind
    }

    /// The index of the first token after any attribute instances that
    /// open at the current token.
    fn index_after_attributes(&self) -> usize {
        self.index_after_attributes_from(self.raw())
    }

    /// The index of the first token after any attribute instances that
    /// open at the token at `index`; the `EOF` sentinel when one is
    /// unterminated.
    fn index_after_attributes_from(&self, mut index: usize) -> usize {
        while self.attribute_opens_at(index) {
            let Some(end) = self.attribute_end(index) else {
                return self.tokens.len() - 1;
            };
            index = end;
        }
        index
    }

    /// Whether an attribute instance opens at the token at `index`.
    fn attribute_opens_at(&self, index: usize) -> bool {
        self.tokens[index].kind == LPAREN
            && self.tokens.get(index + 1).is_some_and(|t| t.kind == STAR)
    }

    /// The index of the first token after the attribute instance that opens
    /// at the token at `index`; `None` when none opens there or it is
    /// unterminated. An attribute instance holds no other (§5.12 of
    /// IEEE 1800), so the scan for its `*)` ends at the next `(*` too, and
    /// a file of unterminated ones is not scanned to its end at each.
    fn attribute_end(&self, index: usize) -> Option<usize> {
        if !self.attribute_opens_at(index) {
            return None;
        }
        // The last token is the `EOF` sentinel; no scan may step past it.
        let last = self.tokens.len() - 1;
        let mut end = index + 2;
        while end < last && !(self.tokens[end].kind == STAR && self.tokens[end + 1].kind == RPAREN)
        {
            if self.attribute_opens_at(end) {
                return None;
            }
            end += 1;
        }
        // An unterminated attribute instance runs to the end.
        (end < last).then(|| self.after(end + 1))
    }

    /// `attribute_instance* module_keyword [name] [#(params)] [(ports)] ;`
    /// `{ item } endmodule` (§12.1).
    fn module_decl(&mut self) {
        self.description(MODULE_DECL, KW_endmodule);
    }

    /// `module_keyword [lifetime] [name] [import] [#(params)] [(ports)] ;`
    /// `{ item } endmodule [: name]` (§12.1), and an interface, whose
    /// declaration has the same shape (§25.3).
    fn description(&mut self, kind: SyntaxKind, end: SyntaxKind) {
        let mark = self.start(kind);
        self.attributes();
        self.description_header();
        if self.is_sv() {
            self.opt_timeunit_decls();
        }
        // A construct of the body that lacks its closer ends at the next
        // description. Its closer is missing, so the closer of the body
        // is as likely read into it, and a module or an interface that
        // opens there is read as the next description and not as an item
        // of this body, which would take every description after it too.
        // A body declared in another ends at the keyword that closes
        // that one: it lacks its own, and is reported for it there.
        let outer = self.body_ends.len();
        self.body_ends.push(end);
        while !self.at_any(&[end, EOF])
            && !self.at_description_outside(kind)
            && self.cut_at != Some(self.raw())
            && !self.body_ends[..outer].contains(&self.kind())
        {
            self.body_item(kind);
        }
        self.body_ends.truncate(outer);
        self.expect_closing_keyword(end);
        self.complete_definition(mark);
    }

    /// Reads the keyword that closes a design element. When it is missing,
    /// the element is still open at the directives before the current token,
    /// so its node takes them, up to the last one. A directive that has to
    /// stand outside design elements (IEEE 1800 §22.3, §22.8) is then found
    /// inside the element.
    fn expect_closing_keyword(&mut self, end: SyntaxKind) {
        if self.expect(end) {
            return;
        }
        let next = self.raw();
        let directives = self.tokens[self.pos..next]
            .iter()
            .rposition(|token| token.kind == DIRECTIVE)
            .map_or(0, |last| last + 1);
        self.emit_trivia(self.pos + directives);
    }

    /// A definition ends at its closing keyword or optional label. Keep a
    /// trailing semicolon and any directives before it in the enclosing scope
    /// (IEEE 1800 §22.8, IEEE 1364-2005 §19.2).
    fn complete_definition(&mut self, mark: Mark) {
        if self.is_sv() {
            self.end_label();
        }
        self.complete(mark);
        self.eat(SEMI);
    }

    /// The kind of the module or interface declaration that opens at the
    /// current token as an item of a `body`: a module holds modules and
    /// interfaces (§A.1.4 `non_port_module_item` of IEEE 1800, §23.4), an
    /// interface holds interfaces and no module (§A.1.6
    /// `non_port_interface_item`, §25.3). `interface class` opens a class
    /// (§A.1.2). IEEE 1364-2005 nests neither (§A.1.4).
    fn nested_declaration_at(&self, body: SyntaxKind) -> Option<SyntaxKind> {
        if !self.is_sv() {
            return None;
        }
        match (body, self.kind()) {
            (MODULE_DECL, KW_module | KW_macromodule) => Some(MODULE_DECL),
            (MODULE_DECL | INTERFACE_DECL, KW_interface) if self.nth(1) != KW_class => {
                Some(INTERFACE_DECL)
            }
            _ => None,
        }
    }

    /// A module or an interface declared as an item of a body, after the
    /// attribute instances of the item. Declarations nest without a bound
    /// in the grammar, so the depth is counted as it is for statements.
    fn nested_declaration(&mut self, kind: SyntaxKind) {
        if !self.enter_nest() {
            return;
        }
        let end = if kind == INTERFACE_DECL {
            KW_endinterface
        } else {
            KW_endmodule
        };
        self.description(kind, end);
        self.leave_nest();
    }

    /// An external design-unit declaration (§A.1.2 of IEEE 1800). Its
    /// header has the same grammar as the one that precedes a body.
    fn extern_declaration(&mut self, kind: SyntaxKind) {
        let mark = self.start(kind);
        self.attributes();
        self.expect(KW_extern);
        self.attributes();
        self.description_header();
        self.complete(mark);
    }

    fn description_header(&mut self) {
        self.bump(); // module, macromodule, interface or program
        let header = self.start(MODULE_HEADER);
        self.attributes();
        if self.is_sv() {
            self.opt_lifetime();
        }
        if self.at_any(&[IDENT, ESCAPED_IDENT]) {
            self.name();
        } else {
            self.error("expected a module name");
        }
        if self.is_sv() {
            self.opt_import_decls();
        }
        if self.at(HASH) {
            self.param_list_paren();
        }
        if self.at(LPAREN) {
            self.port_list();
        }
        self.expect(SEMI);
        self.complete(header);
    }

    /// Whether a new description starts at the current token.
    fn at_end_of_description(&self) -> bool {
        self.description_keyword().is_some()
    }

    /// The index of the keyword of the description that opens at the
    /// current token.
    fn description_keyword(&self) -> Option<usize> {
        self.description_keyword_from(self.raw())
    }

    /// The index of the keyword of the description that opens at the token
    /// at `index`. The attribute instances before the keyword are part
    /// of the description, and so is the `extern` of a module, interface
    /// or program header (§A.1.2 of IEEE 1800).
    fn description_keyword_from(&self, index: usize) -> Option<usize> {
        let start = self.index_after_attributes_from(index);
        if self.tokens[start].kind == KW_extern {
            return self.extern_header_at(start).map(|(keyword, _)| keyword);
        }
        let opens = match self.tokens[start].kind {
            KW_module | KW_macromodule | KW_primitive | KW_config => true,
            KW_interface | KW_package | KW_program => self.is_sv(),
            _ => false,
        };
        opens.then_some(start)
    }

    /// The keyword and declaration kind of an `extern` design-unit header.
    fn extern_header_at(&self, start: usize) -> Option<(usize, SyntaxKind)> {
        if self.tokens[start].kind != KW_extern {
            return None;
        }
        let keyword = self.index_after_attributes_from(self.after(start));
        let kind = match self.tokens[keyword].kind {
            KW_module | KW_macromodule => MODULE_DECL,
            KW_interface => INTERFACE_DECL,
            KW_program => PROGRAM_DECL,
            _ => return None,
        };
        Some((keyword, kind))
    }

    /// Whether the items of a `body` that lacks its closer end here: at a
    /// description that IEEE 1800 does not nest in the body. Generate
    /// and specify items (§A.4.2, §A.7.1) cannot be descriptions.
    ///
    /// The keyword opens a description when a name follows it, after an
    /// optional lifetime. `interface class` (§A.1.2) and the anonymous
    /// `program ;` of a package (§A.1.11) are items, and a keyword that
    /// stands alone is left to the recovery of the item.
    fn at_description_outside(&self, body: SyntaxKind) -> bool {
        let Some(keyword) = self.description_keyword() else {
            return false;
        };
        let nests = match body {
            // §A.1.4 `non_port_module_item`.
            MODULE_DECL => matches!(
                self.tokens[keyword].kind,
                KW_module | KW_macromodule | KW_interface | KW_program
            ),
            // §A.1.6 `non_port_interface_item`.
            INTERFACE_DECL => matches!(self.tokens[keyword].kind, KW_interface | KW_program),
            _ => false,
        };
        if nests {
            return false;
        }
        let mut name = self.after(keyword);
        while self.tokens[name].kind.is_lifetime() {
            name = self.after(name);
        }
        matches!(self.tokens[name].kind, IDENT | ESCAPED_IDENT)
    }

    /// A name: a simple or an escaped identifier.
    fn name(&mut self) {
        if self.at_any(&[IDENT, ESCAPED_IDENT]) {
            let mark = self.start(NAME);
            self.bump();
            self.complete(mark);
        } else {
            self.error("expected a name");
        }
    }

    /// `#( parameter ... )` of a module header (§12.2.1), and of an
    /// interface, a program and a class. A comma stands between two
    /// elements of the list (A.1.3 `module_parameter_port_list`, IEEE 1800
    /// A.1.3 `parameter_port_list`), so one before the `)` is an error at
    /// the `)`. `#()`, the empty list, is an alternative of IEEE 1800
    /// alone, so Verilog-2005 reports it at the `)`.
    fn param_list_paren(&mut self) {
        let mark = self.start(PARAM_DECL);
        self.expect(HASH);
        let opened = self.expect(LPAREN);
        if opened && !self.is_sv() && self.at(RPAREN) {
            self.error("an empty parameter port list `#()` is not Verilog-2005");
        }
        let mut type_param = false;
        while !self.at_any(&[RPAREN, EOF]) {
            self.param_decl_or_assign(&mut type_param);
            if !self.eat(COMMA) {
                break;
            }
            if self.at(RPAREN) {
                self.error("expected a parameter after `,`");
                break;
            }
        }
        self.expect(RPAREN);
        self.complete(mark);
    }

    /// One element of a module header's parameter list: `parameter A = 1`,
    /// or `B = 2` continuing the previous keyword.
    fn param_decl_or_assign(&mut self, type_param: &mut bool) {
        let mark = self.start(PARAM_DECL);
        self.attributes();
        if self.is_sv() {
            let new_declaration = self.eat(KW_parameter) || self.eat(KW_localparam);
            if new_declaration
                || self.at_any(&[
                    KW_type,
                    KW_signed,
                    KW_unsigned,
                    LBRACKET,
                    IDENT,
                    ESCAPED_IDENT,
                ])
                || self.sv_at_data_type()
            {
                *type_param = self.sv_param_type_assign(*type_param && !new_declaration, true);
            } else {
                self.error("expected a parameter name or `parameter`");
                self.recover_until_comma_or_close();
            }
        } else if self.eat(KW_parameter) {
            self.opt_type();
            self.opt_type_name();
            self.opt_signing();
            self.opt_dimension();
            self.param_assign(true);
        } else if self.at_any(&[IDENT, ESCAPED_IDENT]) {
            self.param_assign(true);
        } else {
            self.error("expected a parameter name or `parameter`");
            self.recover_until_comma_or_close();
        }
        self.complete(mark);
    }

    /// `name = expression`, with the `{ unpacked_dimension }` IEEE 1800
    /// allows after the name.
    fn param_assign(&mut self, in_header: bool) {
        let mark = self.start(PARAM_ASSIGN);
        self.name();
        if self.is_sv() {
            self.unpacked_dimensions();
        }
        if !self.eat(EQ) {
            // A parameter of a header's list may have no default value,
            // `#(int N, int P)` of a class (§A.1.2); elsewhere the value is
            // required.
            if !self.is_sv() || !in_header || !self.at_any(&[COMMA, RPAREN]) {
                self.expect(EQ);
                self.expr();
            }
        } else if self.is_sv() && self.at_type_value() {
            // The suite also uses a standalone built-in type as a value.
            let data_type = self.start(DATA_TYPE);
            self.sv_data_type();
            self.complete(data_type);
        } else {
            self.expr();
        }
        self.complete(mark);
    }

    /// Whether a parameter's value is a data type that is one keyword,
    /// standing alone before the `,` or `;` that ends the assignment.
    fn at_type_value(&self) -> bool {
        // An identifier-led value (`p::N + 1`, `C#(T)`) is read as an
        // expression here: only the `type` branch of a declaration, which
        // knows the parameter is a type, reads a named type as its value.
        self.kind().is_data_type_keyword() && matches!(self.nth(1), COMMA | SEMI | RPAREN)
    }

    /// The optional `integer`, `real`, `time` or `realtime` of a parameter,
    /// of a function's return type or of a port of a task or function
    /// (§A.2.7 `task_port_type`).
    fn opt_type(&mut self) {
        if self.at_any(&[KW_integer, KW_real, KW_time, KW_realtime]) {
            self.bump();
        }
    }

    /// A type named by an identifier in a parameter declaration
    /// (`localparam logic [7:0] x = 1`), which Icarus Verilog reads in its
    /// Verilog-2005 mode. Returns whether it consumed a type name.
    fn opt_type_name(&mut self) -> bool {
        if self.at_any(&[IDENT, ESCAPED_IDENT])
            && matches!(self.nth(1), LBRACKET | KW_signed | IDENT | ESCAPED_IDENT)
        {
            let path = self.start(PATH_EXPR);
            let part = self.start(PATH_NAME);
            self.bump();
            self.complete(part);
            self.complete(path);
            return true;
        }
        false
    }

    /// The optional `signed` or `unsigned` of a declaration.
    fn opt_signing(&mut self) {
        if self.at_any(&[KW_signed, KW_unsigned]) {
            let mark = self.start(SIGNING);
            self.bump();
            self.complete(mark);
        }
    }

    /// The optional `[msb:lsb]` of a declaration, or the several packed
    /// dimensions IEEE 1800 allows after a type.
    fn opt_dimension(&mut self) {
        if self.is_sv() {
            self.packed_dimensions();
        } else if self.at(LBRACKET) {
            self.dimension();
        }
    }

    /// A dimension `[msb:lsb]`.
    fn dimension(&mut self) {
        let mark = self.start(DIMENSION);
        self.expect(LBRACKET);
        self.expr();
        if self.eat(COLON) {
            self.expr();
        }
        self.expect(RBRACKET);
        self.complete(mark);
    }

    /// A select after a name: `[a]`, `[a:b]`, `[a+:b]`, `[a-:b]`.
    fn select(&mut self) {
        let mark = self.start(SELECT);
        self.expect(LBRACKET);
        self.expr();
        if self.at_any(&[COLON, PLUS_COLON, DASH_COLON]) {
            self.bump();
            self.expr();
        }
        self.expect(RBRACKET);
        self.complete(mark);
    }

    /// The `( ... )` of a module header: non-ANSI ports or ANSI
    /// declarations (§12.3).
    fn port_list(&mut self) {
        let mark = self.start(PORT_LIST);
        self.expect(LPAREN);
        let mut sv_ansi = false;
        let mut verilog_ports = VerilogPorts::NonAnsi;
        let mut after_comma = false;
        let mut empty_slot = None;
        while !self.at(EOF) {
            let non_ansi = !sv_ansi && verilog_ports == VerilogPorts::NonAnsi;
            if self.at(RPAREN) && (!after_comma || !non_ansi) {
                break;
            }
            self.reset_suppress();
            if non_ansi && self.at_any(&[COMMA, RPAREN]) {
                empty_slot.get_or_insert(self.range());
                let slot = self.start(PORT);
                self.complete(slot);
            } else if self.is_sv() {
                self.sv_port_or_decl(&mut sv_ansi);
            } else {
                self.port_or_decl(&mut verilog_ports);
            }
            if !self.eat(COMMA) {
                break;
            }
            after_comma = true;
        }
        if let Some(slot) = empty_slot.filter(|_| sv_ansi || verilog_ports != VerilogPorts::NonAnsi)
        {
            self.error_at(slot, "an empty port is only allowed in a non-ANSI header");
        }
        self.expect(RPAREN);
        self.complete(mark);
    }

    /// One Verilog-2005 header port (§A.1.3). An ANSI continuation has its
    /// own declarator and inherits the preceding direction and port kind.
    fn port_or_decl(&mut self, ports: &mut VerilogPorts) {
        self.attributes();
        let has_direction = self.at_any(&[KW_input, KW_output, KW_inout]);
        if has_direction
            || (*ports != VerilogPorts::NonAnsi && self.at_any(&[IDENT, ESCAPED_IDENT]))
        {
            let mark = self.start(PORT_DECL);
            if has_direction {
                *ports = self.verilog_port_header();
            }
            let item = self.start(DECL_ITEM);
            self.name();
            if self.at(LBRACKET) {
                self.select();
            }
            if self.at(EQ) {
                if *ports != VerilogPorts::OutputVariable {
                    self.error(
                        "only an output variable may have a port initializer in Verilog-2005",
                    );
                }
                self.bump();
                self.expr();
            }
            self.complete(item);
            self.complete(mark);
        } else {
            self.non_ansi_port();
        }
    }

    fn non_ansi_port(&mut self) {
        if self.at(DOT) {
            let mark = self.start(PORT);
            self.bump();
            self.port_name_and_value();
            self.complete(mark);
        } else if self.at(LBRACE) {
            let mark = self.start(PORT);
            self.concat(ConcatContext::Bare);
            self.complete(mark);
        } else if self.at_any(&[IDENT, ESCAPED_IDENT]) {
            let mark = self.start(PORT);
            self.path_or_call();
            self.complete(mark);
        } else {
            self.error(format!("expected a port, found {}", self.found()));
            self.recover_until_comma_or_close();
        }
    }

    /// The direction and type before a Verilog-2005 ANSI declarator
    /// (§A.2.1.2). Only a variable output takes an initializer.
    fn verilog_port_header(&mut self) -> VerilogPorts {
        let output = self.at(KW_output);
        self.bump();
        if output && self.at_any(&[KW_integer, KW_time]) {
            self.bump();
            return VerilogPorts::OutputVariable;
        }
        let kind = self.kind();
        if kind == KW_reg || kind.is_net_type() {
            let net = self.start(NET_TYPE);
            self.bump();
            self.complete(net);
        }
        let named_type = self.opt_type_name();
        self.opt_signing();
        self.opt_dimension();
        if output && (kind == KW_reg || (named_type && !kind.is_net_type())) {
            VerilogPorts::OutputVariable
        } else {
            VerilogPorts::Net
        }
    }

    /// `.name ( [expr] )` or `.name`, after the dot.
    fn port_name_and_value(&mut self) {
        self.name();
        if self.at_paren_expr() {
            let args = self.start(ARG_LIST);
            self.bump();
            while !self.at_any(&[RPAREN, EOF]) {
                if self.at(COMMA) {
                    self.error("expected an expression");
                    break;
                }
                let arg = self.start(ARG);
                self.operand_attributes();
                self.expr();
                self.complete(arg);
                if !self.at(COMMA) {
                    break;
                }
                self.error("a named port accepts only one expression");
                self.bump();
            }
            self.expect(RPAREN);
            self.complete(args);
        }
    }

    /// Skips to a `,` or a closing bracket inside an `ERROR` node.
    fn recover_until_comma_or_close(&mut self) {
        if self.at_any(&[COMMA, RPAREN, RBRACKET, RBRACE, SEMI, EOF]) {
            return;
        }
        let mark = self.start(ERROR);
        while !self.at_any(&[COMMA, RPAREN, RBRACKET, RBRACE, SEMI, EOF]) {
            self.bump();
        }
        self.complete(mark);
    }

    /// The attribute instances of an operand, an argument, a declarator or
    /// a structure member. When it is missing, those that open the next
    /// description are left to the description, which they are part of.
    fn operand_attributes(&mut self) {
        if !self.at_end_of_description() {
            self.attributes();
        }
    }

    /// `attribute_instance*`, kept as nodes of the tree.
    fn attributes(&mut self) {
        while self.at_attribute() {
            let mark = self.start(ATTRIBUTE);
            self.bump(); // (
            self.bump(); // *
            while !self.at_any(&[RPAREN, EOF]) && !self.closing_attribute() {
                let assign = self.start(PARAM_ASSIGN);
                self.name();
                if self.eat(EQ) {
                    self.expr();
                }
                self.complete(assign);
                if !self.eat(COMMA) {
                    break;
                }
            }
            self.expect(STAR);
            self.expect(RPAREN);
            self.complete(mark);
        }
    }

    /// Whether `*)` closes the attribute instance being parsed.
    fn closing_attribute(&self) -> bool {
        self.at(STAR) && self.nth_is_rparen()
    }
}

// ---- module items -----------------------------------------------------------

impl<'s> Parser<'s> {
    /// One item of a module body (§A.1.4 `module_item`).
    fn module_item(&mut self, body: SyntaxKind) {
        self.begin_item();
        let mark = self.start(MODULE_ITEM);
        self.attributes();
        match (body, self.extern_header_at(self.raw())) {
            (MODULE_DECL, Some((_, kind)))
            | (INTERFACE_DECL, Some((_, kind @ (INTERFACE_DECL | PROGRAM_DECL)))) => {
                self.extern_declaration(kind);
            }
            _ => match self.nested_declaration_at(body) {
                Some(kind) => self.nested_declaration(kind),
                None => self.item_content(),
            },
        }
        self.complete(mark);
    }

    /// One item of a body, then its recovery. A token that may start an
    /// item, and so is left in place by the recovery, but that no item
    /// reads would stop the body: it is wrapped in an `ERROR` node so the
    /// body goes on. A token no item reads that the recovery skips is
    /// reported first when the item before it reported nothing. Progress
    /// is measured at the next token, not at the position: opening the
    /// item's node emits the white space before that token, which would
    /// otherwise pass for progress, and the item would be reported a
    /// second time on the next pass.
    fn body_item(&mut self, body: SyntaxKind) {
        let before = self.raw();
        self.module_item(body);
        self.report_unread_token("module item");
        self.recover_items();
        if self.raw() == before {
            let error = self.start(ERROR);
            self.bump();
            self.complete(error);
        }
    }

    /// Reports the first token recovery skips after a body item, unless the
    /// item reported an error or the lexer already diagnosed that token.
    fn report_unread_token(&mut self, expected: &str) {
        if self.suppress || self.at_item_start() || self.lexer_reported(self.range().start) {
            return;
        }
        self.error(format!("expected a {expected}, found {}", self.found()));
    }

    /// A `module_or_generate_item` (§A.4.1) after its attributes.
    fn item_content(&mut self) {
        if self.is_sv() && self.sv_item() {
            return;
        }
        match self.kind() {
            kind if kind.is_port_direction() => self.port_decl(),
            kind if kind.is_net_type() => self.net_decl(),
            KW_reg | KW_integer | KW_real | KW_time | KW_realtime => self.var_decl(),
            KW_event => self.simple_decl(EVENT_DECL),
            KW_genvar => self.simple_decl(GENVAR_DECL),
            KW_parameter | KW_localparam => self.param_decl(),
            KW_specparam => self.specparam_decl(),
            KW_assign => self.cont_assign(),
            KW_defparam => self.defparam(),
            KW_always | KW_initial => self.process(),
            KW_function => self.function_decl(),
            KW_task => self.task_decl(),
            KW_generate => self.generate_region(GenerateContext::Module),
            // The generate constructs need no region around them (IEEE
            // 1364-2005 §12.4, A.1.4; IEEE 1800 §27.3, A.1.4).
            KW_if => self.generate_if(GenerateContext::Module),
            kind if kind.is_case_keyword() => self.generate_case(GenerateContext::Module),
            KW_for => self.generate_for(GenerateContext::Module),
            KW_specify => self.specify_block(),
            kind if kind.is_gate_type() => self.gate_instantiation(),
            IDENT | ESCAPED_IDENT if self.at_typed_declaration() => self.typed_decl(),
            IDENT | ESCAPED_IDENT => self.instantiation(),
            MACRO_CALL => self.macro_stmt(),
            _ => {
                self.error(format!("expected a module item, found {}", self.found()));
                self.recover_items();
            }
        }
    }

    /// Whether an identifier opens a declaration whose type is named by an
    /// identifier (`logic a;`), rather than an instantiation (`foo u1();`).
    /// Verilog-2005 names its types by keywords; a later grammar adds
    /// types by name, and Icarus Verilog reads them in its Verilog-2005
    /// mode.
    fn at_typed_declaration(&self) -> bool {
        match self.nth(1) {
            IDENT | ESCAPED_IDENT => {
                // `DFF u[7:0] (...)` is an instance array (A.4.1), while
                // `logic b [3:0];` is a declaration: the token after the
                // balanced ranges tells them apart.
                self.tokens[self.after_brackets(self.ahead(2))].kind != LPAREN
            }
            KW_signed | KW_unsigned | LBRACKET | COMMA | SEMI | EQ => true,
            _ => false,
        }
    }

    /// A declaration whose type is an identifier: `type [signed] [range]
    /// names ;`, laid out like a `reg` declaration.
    fn typed_decl(&mut self) {
        if self.is_sv() {
            self.sv_typed_decl();
            return;
        }
        let mark = self.start(VAR_DECL);
        let path = self.start(PATH_EXPR);
        let part = self.start(PATH_NAME);
        self.bump();
        self.complete(part);
        self.complete(path);
        self.opt_signing();
        self.opt_dimension();
        self.decl_items(Self::expr);
        self.expect(SEMI);
        self.complete(mark);
    }

    /// `input [net_type | reg] [signed] [range] names ;` in a module body,
    /// or an output whose type is `integer` or `time` (§12.3.3, §A.2.1.2
    /// `output output_variable_type list_of_variable_port_identifiers ;`).
    /// The variable type is one keyword with neither signing nor range,
    /// laid out as IEEE 1800 lays it out.
    fn port_decl(&mut self) {
        if self.is_sv() {
            self.sv_port_decl();
            return;
        }
        let mark = self.start(PORT_DECL);
        let output = self.at(KW_output);
        self.bump(); // input, output or inout
        if output && self.at_any(&[KW_integer, KW_time]) {
            self.bump();
            self.name_expression_items();
        } else {
            if self.at(KW_reg) || self.kind().is_net_type() {
                let net = self.start(NET_TYPE);
                self.bump();
                self.complete(net);
            }
            self.opt_signing();
            self.opt_dimension();
            self.decl_items(Self::expr);
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    /// Parses comma-separated `name [= expression]` items for Verilog-2005
    /// variable output ports and SystemVerilog clocking signals.
    fn name_expression_items(&mut self) {
        loop {
            let item = self.start(DECL_ITEM);
            self.name();
            if self.eat(EQ) {
                self.expr();
            }
            self.complete(item);
            if !self.eat(COMMA) {
                break;
            }
        }
    }

    /// A net declaration (§A.2.1.1), with its strength, kind, range and
    /// delay.
    fn net_decl(&mut self) {
        let mark = self.start(NET_DECL);
        let net = self.start(NET_TYPE);
        self.bump();
        self.complete(net);
        while self.at(LPAREN) && self.at_strength_keyword(self.nth(1)) {
            if matches!(self.nth(1), KW_small | KW_medium | KW_large) {
                self.charge_strength();
            } else {
                self.drive_strength();
            }
        }
        if self.at(KW_vectored) || self.at(KW_scalared) {
            let kind = self.start(VECTOR_KIND);
            self.bump();
            self.complete(kind);
        }
        if self.is_sv() {
            self.sv_net_data_type();
        } else {
            self.opt_signing();
            self.opt_dimension();
        }
        if self.at(HASH) {
            self.delay();
        }
        self.decl_items(Self::expr);
        self.expect(SEMI);
        self.complete(mark);
    }

    /// Whether a keyword names a drive strength (§7.10).
    fn at_strength_keyword(&self, kind: SyntaxKind) -> bool {
        matches!(
            kind,
            KW_supply0
                | KW_strong0
                | KW_pull0
                | KW_weak0
                | KW_highz0
                | KW_supply1
                | KW_strong1
                | KW_pull1
                | KW_weak1
                | KW_highz1
                | KW_small
                | KW_medium
                | KW_large
        )
    }

    /// `(strong0, weak1)` (§A.2.1.1... §7.10).
    fn drive_strength(&mut self) {
        self.strength_pair(false);
    }

    /// The strength of a `pullup` or `pulldown`, which may be one strength
    /// alone: `(supply1)` (A.3.1).
    fn strength_pair(&mut self, single_allowed: bool) {
        let mark = self.start(DRIVE_STRENGTH);
        self.expect(LPAREN);
        self.bump();
        if !(single_allowed && self.at(RPAREN)) {
            self.expect(COMMA);
            self.bump();
        }
        self.expect(RPAREN);
        self.complete(mark);
    }

    /// `(small)`, `(medium)` or `(large)` on a net.
    fn charge_strength(&mut self) {
        let mark = self.start(CHARGE_STRENGTH);
        self.expect(LPAREN);
        self.bump();
        self.expect(RPAREN);
        self.complete(mark);
    }

    /// `reg [signed] [range] names ;`, and the `integer`, `real`, `time`
    /// and `realtime` declarations (§A.2.1.2); in IEEE 1800 every type that
    /// is one keyword (§A.2.1.1 `data_declaration`).
    fn var_decl(&mut self) {
        let mark = self.start(VAR_DECL);
        self.bump();
        if self.is_sv() && (self.at(KW_vectored) || self.at(KW_scalared)) {
            let kind = self.start(VECTOR_KIND);
            self.bump();
            self.complete(kind);
        }
        self.opt_signing();
        self.opt_dimension();
        self.decl_items(Self::variable_initializer);
        self.expect(SEMI);
        self.complete(mark);
    }

    /// `event names ;` or `genvar names ;` (§A.2.1.3).
    fn simple_decl(&mut self, kind: SyntaxKind) {
        let mark = self.start(kind);
        self.bump();
        self.decl_items(Self::expr);
        self.expect(SEMI);
        self.complete(mark);
    }

    /// `parameter [type] [signed] [range] name = expr {, ...} ;` (§12.2.1).
    fn param_decl(&mut self) {
        let mark = self.start(PARAM_DECL);
        self.bump();
        if self.is_sv() {
            self.sv_param_assigns();
        } else {
            self.opt_type();
            self.opt_type_name();
            self.opt_signing();
            self.opt_dimension();
            self.param_assigns();
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    /// `name = expression {, name = expression}`.
    fn param_assigns(&mut self) {
        loop {
            self.param_assign(false);
            if !self.eat(COMMA) {
                break;
            }
            if self.at_any(&[SEMI, EOF]) {
                break;
            }
        }
    }

    /// `specparam [range] name = expr {, ...} ;` (§13.2). A name that
    /// begins `PATHPULSE$` followed by `= ( ... )`, with nothing after the
    /// parentheses, is a `pulse_control_specparam` (A.2.4): a reject limit
    /// and an optional error limit.
    fn specparam_decl(&mut self) {
        let mark = self.start(SPECPARAM_DECL);
        self.bump();
        self.opt_dimension();
        loop {
            let assign = self.start(SPECPARAM_ASSIGN);
            let pulse = self.at_pulse_control();
            self.name();
            self.expect(EQ);
            if pulse {
                self.pulse_control();
            } else {
                self.mintypmax();
            }
            self.complete(assign);
            if !self.eat(COMMA) {
                break;
            }
            if self.at_any(&[SEMI, EOF]) {
                break;
            }
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    /// Whether a `pulse_control_specparam` (A.2.4) is assigned here: a
    /// simple identifier beginning `PATHPULSE$`, then `= (`, where the
    /// parentheses hold the limits. Without them the name is that of an
    /// ordinary specparam, which the grammar allows, so the value decides.
    fn at_pulse_control(&self) -> bool {
        self.at(IDENT)
            && self.text().starts_with("PATHPULSE$")
            && self.nth(1) == EQ
            && self.nth(2) == LPAREN
            && self.parentheses_hold_pulse_limits()
    }

    /// Whether the first parentheses ahead are the list of a
    /// `pulse_control_specparam` rather than an operand of one expression,
    /// as those of `(3 + 1) * 2` are: they hold a list, or they are the
    /// whole of the value. Parentheses nothing closes are reported where the
    /// list ends.
    fn parentheses_hold_pulse_limits(&self) -> bool {
        let mut depth = 0usize;
        let mut ahead = self.tokens[self.raw()..]
            .iter()
            .map(|token| token.kind)
            .filter(|kind| !kind.is_trivia())
            .skip_while(|&kind| kind != LPAREN);
        for kind in ahead.by_ref() {
            match kind {
                LPAREN | LBRACKET | LBRACE => depth += 1,
                RPAREN | RBRACKET | RBRACE => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        break;
                    }
                }
                COMMA if depth == 1 => return true,
                SEMI | KW_endspecify | KW_endmodule => return true,
                _ => {}
            }
        }
        matches!(ahead.next(), None | Some(COMMA | SEMI | EOF))
    }

    /// `( reject [, error] )`: the limits of a `PATHPULSE$` specparam
    /// (A.2.4). Each is a `constant_mintypmax_expression`.
    fn pulse_control(&mut self) {
        let mark = self.start(PULSE_CONTROL);
        self.expect(LPAREN);
        self.mintypmax();
        if self.eat(COMMA) {
            self.mintypmax();
        }
        self.expect(RPAREN);
        self.complete(mark);
    }

    /// `name [range] [= expression] {, ...}`: a declaration's name list
    /// (§A.2.1.2 `list_of_variable_identifiers`).
    fn decl_items(&mut self, initializer: fn(&mut Self)) {
        self.decl_items_until(
            |parser, _| {
                parser.name_dimensions();
                if parser.eat(EQ) {
                    initializer(parser);
                }
            },
            Self::at_comma_before_type_keyword,
        );
    }

    /// The dimensions after a name an ordinary declaration declares: the
    /// unpacked dimensions of IEEE 1800, or the ranges of a memory.
    fn name_dimensions(&mut self) {
        if self.is_sv() {
            self.unpacked_dimensions();
        } else {
            while self.at(LBRACKET) {
                self.select();
            }
        }
    }

    /// Whether the comma here is followed by `var` or by a data type that is
    /// one word, which no declared name is: the list of an ordinary
    /// declaration ends before it.
    fn at_comma_before_type_keyword(&mut self) -> bool {
        self.is_sv() && (self.nth(1) == KW_var || self.nth(1).is_data_type_keyword())
    }

    /// The name list of a declaration: `after_name` reads the dimensions and
    /// the initializer of each name, whose range it is given, and the list
    /// ends before a comma that `ends_list` says another declaration
    /// follows. The header of a `for` gives its names no dimensions,
    /// requires their initializers, and tells the next declaration from the
    /// next name by more than a keyword (§A.6.8).
    fn decl_items_until(
        &mut self,
        after_name: impl Fn(&mut Self, TextRange),
        ends_list: fn(&mut Self) -> bool,
    ) {
        loop {
            let item = self.start(DECL_ITEM);
            self.operand_attributes();
            if self.at_any(&[IDENT, ESCAPED_IDENT]) {
                let name = self.range();
                self.name();
                after_name(self, name);
                self.complete(item);
            } else {
                self.error("expected a name");
                self.complete(item);
                break;
            }
            if self.at(COMMA) && ends_list(self) {
                // Another declaration with its own type follows, as in the
                // header of a `for` (§A.6.8).
                break;
            }
            if !self.eat(COMMA) {
                break;
            }
            if self.at(SEMI) {
                self.error("expected a declaration name after `,`");
                break;
            }
        }
    }

    /// `#5`, `#name`, `#(1)`, `#(1,2)`, `#(1,2,3)`, `#(1:2:3)`: the delay of
    /// a net, a continuous assignment, a gate or an instance of a
    /// user-defined primitive (A.2.2.3 `delay3`, `delay2`): a
    /// `delay_value`, or one to three `min:typ:max` values in parentheses.
    fn delay(&mut self) {
        let mark = self.start(DELAY);
        self.expect(HASH);
        if self.at_paren_expr() {
            self.bump();
            while !self.at_any(&[RPAREN, EOF]) {
                self.mintypmax();
                if !self.eat(COMMA) {
                    break;
                }
                if self.at(RPAREN) {
                    break;
                }
            }
            self.expect(RPAREN);
        } else {
            self.delay_value(DelayBefore::Other);
        }
        self.complete(mark);
    }

    /// A delay written without parentheses (A.2.2.3 `delay_value`): an
    /// unsigned number or a real number, in IEEE 1800 with its time unit, an
    /// identifier, in IEEE 1800 with a package scope or `$unit ::` before
    /// it, or a text macro that stands for one. It is complete by itself:
    /// in `q <= #D -x;` the value assigned is `-x`, and in `q <= #8'd5;` it
    /// is `'d5`. The `step` of `#1step` is read by the clocking skew, the
    /// one place that takes it.
    ///
    /// Any other expression is reported and still read as the delay, so
    /// that what follows it is read in its place.
    fn delay_value(&mut self, before: DelayBefore) {
        let (pos, events) = (self.pos, self.events.len());
        if self.opt_delay_value() {
            let goes_on = self.at_binary().is_some()
                || self.at_any(&[QUESTION, COLON, COLON2, DOT, LBRACKET, BASE]);
            if before == DelayBefore::Value || !goes_on {
                return;
            }
        }
        if self.at_expr_start() || self.pos > pos {
            self.error("a delay that is an expression requires parentheses");
        } else {
            self.error(format!("expected a delay, found {}", self.found()));
        }
        self.pos = pos;
        self.events.truncate(events);
        self.mintypmax();
    }

    /// Reads a `delay_value` when one starts here, and returns whether one
    /// did.
    fn opt_delay_value(&mut self) -> bool {
        let unit_scope = self.at_unit_scope();
        if !unit_scope && !self.at_any(&[INT_NUMBER, REAL_NUMBER, IDENT, ESCAPED_IDENT, MACRO_CALL])
        {
            return false;
        }
        let mark = self.start(EXPR);
        match self.kind() {
            INT_NUMBER | REAL_NUMBER => {
                let number = self.start(NUMBER);
                self.bump();
                if self.is_sv() {
                    self.opt_time_unit();
                }
                self.complete(number);
            }
            MACRO_CALL => self.primary(),
            _ => {
                let path = self.start(PATH_EXPR);
                self.path_name(unit_scope);
                if self.is_sv() && self.eat(COLON2) {
                    self.path_name(false);
                }
                self.complete(path);
            }
        }
        self.complete(mark);
        true
    }

    /// `assign [drive_strength] [delay3] lvalue = expr {, ...} ;` (§6.1).
    fn cont_assign(&mut self) {
        let mark = self.start(CONT_ASSIGN);
        self.bump();
        if self.at(LPAREN) && self.at_strength_keyword(self.nth(1)) {
            self.drive_strength();
        }
        if self.at(HASH) {
            self.delay();
        }
        loop {
            let assign = self.start(NET_ASSIGN);
            self.lvalue();
            self.expect(EQ);
            self.expr();
            self.complete(assign);
            if !self.eat(COMMA) {
                break;
            }
            if self.at_any(&[SEMI, EOF]) {
                break;
            }
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    /// A left-hand side: a hierarchical identifier with selects, or a
    /// concatenation (§A.4.2... §5.1). In IEEE 1800 the identifier may
    /// open with the `package_scope` of the compilation unit, `$unit ::`
    /// (§A.1.9, §3.12.1), or start at `$root.` (§A.9.3).
    fn lvalue(&mut self) {
        let start = if self.at_unit_scope() {
            PathStart::UnitScope
        } else if self.at_root_path() {
            PathStart::RootPath
        } else {
            PathStart::Name
        };
        self.lvalue_from(start, true);
    }

    /// A left-hand side whose target the grammar names by an identifier no
    /// `package_scope` precedes: the parameter of a `defparam` (§12.2.1)
    /// and the genvar of a loop generate construct (§A.4.2). `$root .` is
    /// read as in any left-hand side, and `$unit ::` is a syntax error, as
    /// an assignment pattern is, which names neither.
    fn lvalue_without_unit_scope(&mut self) {
        let start = if self.at_root_path() {
            PathStart::RootPath
        } else {
            PathStart::Name
        };
        self.lvalue_from(start, false);
    }

    /// A left-hand side whose hierarchical identifier starts as `start`
    /// says; `patterns` admits an assignment pattern in its place (A.8.5).
    fn lvalue_from(&mut self, start: PathStart, patterns: bool) {
        let target = self.range();
        let mark = self.start(LVALUE);
        self.lvalue_expr(start, patterns);
        self.check_write_target(mark + 1, target);
        self.complete(mark);
    }

    /// `defparam path = expr {, ...} ;` (§12.2.1).
    fn defparam(&mut self) {
        let mark = self.start(DEFPARAM);
        self.bump();
        loop {
            let item = self.start(DEFPARAM_ITEM);
            self.lvalue_without_unit_scope();
            self.expect(EQ);
            self.mintypmax();
            self.complete(item);
            if !self.eat(COMMA) {
                break;
            }
            if self.at_any(&[SEMI, EOF]) {
                break;
            }
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    /// `always statement` or `initial statement` (§9.9), and the
    /// `always_comb`, `always_ff` and `always_latch` of IEEE 1800 (§9.2.2).
    fn process(&mut self) {
        let kind = if self.kind().is_always_keyword() {
            ALWAYS
        } else {
            INITIAL
        };
        let mark = self.start(kind);
        self.bump();
        // `## n` is the cycle delay of the statement that follows, not a
        // delay control of the process (IEEE 1800 §14.13).
        if self.at(AT) || (self.at(HASH) && !(self.is_sv() && self.nth(1) == HASH)) {
            self.delay_or_event_control(DelayBefore::Other);
        }
        self.statement();
        self.complete(mark);
    }

    /// `final statement` (IEEE 1800 §9.2.3).
    fn final_process(&mut self) {
        let mark = self.start(FINAL);
        self.bump();
        self.statement();
        self.complete(mark);
    }

    /// `#delay`, `@event` or `repeat (expr) @event` before a statement or
    /// after `=` (§9.2, §9.7).
    fn delay_or_event_control(&mut self, before: DelayBefore) {
        if self.at(HASH) {
            self.delay_control(before);
        } else if self.at(AT) {
            self.event_control();
        } else if self.at(KW_repeat) {
            let mark = self.start(EVENT_CONTROL);
            self.bump();
            self.expect(LPAREN);
            self.expr();
            self.expect(RPAREN);
            self.event_control();
            self.complete(mark);
        }
    }

    /// `#delay` or `#(min:typ:max)`: a delay control (A.6.5): a
    /// `delay_value`, or an expression in parentheses.
    fn delay_control(&mut self, before: DelayBefore) {
        let mark = self.start(DELAY_CONTROL);
        self.expect(HASH);
        if self.at_paren_expr() {
            self.bump();
            self.mintypmax();
            if self.eat(COMMA) {
                self.mintypmax();
                if self.eat(COMMA) {
                    self.mintypmax();
                }
            }
            self.expect(RPAREN);
        } else {
            self.delay_value(before);
        }
        self.complete(mark);
    }

    /// `@expr`, `@*`, `@(*)` or `@(a or b)`: an event control (§9.4.2).
    fn event_control(&mut self) {
        let mark = self.start(EVENT_CONTROL);
        self.expect(AT);
        if self.at(STAR) {
            self.bump();
        } else if self.at(LPAREN) && self.nth(1) == STAR && self.nth(2) == RPAREN {
            self.bump();
            self.bump();
            self.bump();
        } else if self.at_paren_expr() {
            self.bump();
            self.event_expr(true, false, true);
            self.expect(RPAREN);
        } else {
            self.event_expr(true, false, false);
        }
        self.complete(mark);
    }

    /// `a [or a ...]`, `posedge a`, `negedge a`, `edge a`, `a, b` (IEEE
    /// 1800 §9.4.2). A checker argument reserves commas for the
    /// surrounding list, except inside a parenthesized event group. The
    /// edge keyword, the `iff` qualifier and a list of events belong to
    /// `@(event_expression)` or a checker argument (§9.4.2.3, A.6.5;
    /// IEEE 1364-2005 A.6.5): `qualifiers` is false after an `@` without
    /// parentheses.
    fn event_expr(&mut self, commas: bool, groups: bool, qualifiers: bool) {
        let mark = self.start(EVENT_EXPR);
        loop {
            if self.at_any(&[KW_posedge, KW_negedge]) || self.is_sv() && self.at(KW_edge) {
                if !qualifiers {
                    self.error("an edge keyword in an event control requires parentheses");
                }
                // The `edge [01]` of a timing check (A.7.5.3) is no form of
                // an event control (A.6.5): `[` is left for the error it is.
                self.bump();
            }
            if groups
                && self.at_paren_expr()
                && matches!(
                    self.tokens[self.after_parens(self.ahead(0))].kind,
                    KW_or | KW_iff | COMMA | RPAREN
                )
                && self.enter()
            {
                let group = self.start(PAREN_EXPR);
                self.bump();
                self.event_expr(true, true, true);
                self.expect(RPAREN);
                self.complete(group);
                self.leave();
            } else {
                self.expr();
            }
            if qualifiers && self.is_sv() {
                self.opt_iff();
            }
            if !(self.at(KW_or) || commas && self.at(COMMA)) {
                break;
            }
            // An `@` without parentheses names one event. The list is
            // still read, so that it is reported once.
            if !qualifiers {
                self.error("a list of events in an event control requires parentheses");
            }
            self.bump();
        }
        self.complete(mark);
    }

    /// A text macro substitution in item or statement position: `` `name ``
    /// with optional arguments, and an optional `;`.
    fn macro_stmt(&mut self) {
        let mark = self.start(MACRO_ITEM);
        self.bump();
        if self.at_paren_expr() {
            self.macro_args();
        }
        self.eat(SEMI);
        self.complete(mark);
    }

    /// The `( ... )` after a text macro name: arguments parsed as
    /// expressions, each possibly empty.
    fn macro_args(&mut self) {
        let mark = self.start(MACRO_ARGS);
        self.bump();
        while !self.at_any(&[RPAREN, EOF]) {
            if self.at(COMMA) {
                let arg = self.start(ARG);
                self.complete(arg);
            } else {
                let arg = self.start(ARG);
                self.expr();
                self.complete(arg);
            }
            if !self.eat(COMMA) {
                break;
            }
        }
        self.expect(RPAREN);
        self.complete(mark);
    }

    // ---- instantiations -----------------------------------------------------

    /// `gate_type [drive_strength] [delay] instance {, instance} ;` (§7.1).
    fn gate_instantiation(&mut self) {
        let mark = self.start(INSTANTIATION);
        let pull = self.at_any(&[KW_pullup, KW_pulldown]);
        self.bump();
        if self.at(LPAREN) && self.at_strength_keyword(self.nth(1)) {
            self.strength_pair(pull);
        }
        if self.at(HASH) {
            self.delay();
        }
        self.instances(false);
        self.expect(SEMI);
        self.complete(mark);
    }

    /// `name [drive_strength] [delay2 | #(params)] instance {, instance} ;`
    /// (§A.4.1.1... §12.1.2): a module instance, or an instance of a
    /// user-defined primitive (Annex A `udp_instantiation`), which takes a
    /// drive strength and a `delay2` where a module takes its parameter
    /// values. The parser does not know which the name is, so
    /// `at_instance_delay` decides by what follows. A drive strength is the
    /// one mark a module instance cannot carry, so under one the terminals
    /// of each instance are counted as a primitive's ([`Self::instance`]).
    fn instantiation(&mut self) {
        let mark = self.start(INSTANTIATION);
        self.instantiated_name();
        // A `(` after the name is nothing a module instance holds, and a
        // strength pair is one a primitive's instance may.
        let strength = self.at(LPAREN) && self.at_strength_keyword(self.nth(1));
        if strength {
            self.drive_strength();
        }
        if self.at(HASH) && self.at_instance_delay(strength) {
            self.delay();
        }
        self.instantiation_body(strength);
        self.expect(SEMI);
        self.complete(mark);
    }

    /// The `[#(params)] instance {, instance }` of an instantiation,
    /// without its `;`: what follows the name of a module instance, or of
    /// the `bind_instantiation` of a `bind` directive (§23.11). Each
    /// instance's terminals are counted as a primitive's when
    /// `primitive` is set, which a drive strength before them sets.
    fn instantiation_body(&mut self, primitive: bool) {
        if self.at(HASH) {
            self.param_value_assignment();
        }
        self.instances(primitive);
    }

    /// Whether the `#` ahead opens the `delay2` of a primitive instance
    /// rather than the parameter values of a module one: a drive strength
    /// was read, so the name is a primitive's; the `#` is not followed by
    /// `(` and so is a `delay_value`, which no list of parameter values
    /// is; or the `#( ... )` holds a `min:typ:max`.
    ///
    /// The last is a choice for IEEE 1800, not a rule of the grammar: its
    /// ordered parameter value is a `param_expression`, which may be a
    /// `mintypmax_expression` (A.4.1.1, A.10), so `#(1:2:3)` is also the
    /// text of a module's override. It is read as a delay, and elaboration
    /// reports it when the name is not a primitive's. IEEE 1364-2005 gives
    /// an ordered parameter value an `expression`, which holds none.
    fn at_instance_delay(&self, strength: bool) -> bool {
        strength || self.nth(1) != LPAREN || self.parentheses_hold_a_mintypmax()
    }

    /// Whether the `#( ... )` ahead holds a `min:typ:max` (A.2.2.3
    /// `delay2`): a `:` at the depth of its list that no `?` before it
    /// opened, so the `:` of a conditional is none. A `:` inside
    /// parentheses, brackets or braces is none either.
    fn parentheses_hold_a_mintypmax(&self) -> bool {
        let mut depth = 0usize;
        let mut conditionals = 0usize;
        let mut ahead = self.tokens[self.raw()..]
            .iter()
            .map(|token| token.kind)
            .filter(|kind| !kind.is_trivia())
            .skip_while(|&kind| kind != LPAREN);
        for kind in ahead.by_ref() {
            match kind {
                LPAREN | LBRACKET | LBRACE => depth += 1,
                RPAREN | RBRACKET | RBRACE => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        break;
                    }
                }
                EOF => break,
                QUESTION if depth == 1 => conditionals += 1,
                COLON if depth == 1 => {
                    if conditionals == 0 {
                        return true;
                    }
                    conditionals -= 1;
                }
                _ => {}
            }
        }
        false
    }

    /// The type name of an instance, with any scope qualifiers.
    fn instantiated_name(&mut self) {
        let module = self.start(PATH_EXPR);
        let part = self.start(PATH_NAME);
        self.bump();
        self.complete(part);
        while self.eat(COLON2) {
            let part = self.start(PATH_NAME);
            self.name();
            self.complete(part);
        }
        self.complete(module);
    }

    /// `#( ordered )` or `#( .name(value), ... )` (§12.2.1).
    fn param_value_assignment(&mut self) {
        if !self.enter() {
            self.error("parameter values nested too deeply");
            return;
        }
        let mark = self.start(PARAM_VALUE_ASSIGNMENT);
        let list = self.start(PARAM_VALUE_LIST);
        self.expect(HASH);
        self.expect(LPAREN);
        while !self.at_any(&[RPAREN, EOF]) {
            let value = self.start(PARAM_VALUE);
            if self.at(DOT) {
                self.bump();
                self.name();
                if self.at_paren_expr() {
                    let args = self.start(ARG_LIST);
                    self.bump();
                    if !self.at(RPAREN) {
                        let arg = self.start(ARG);
                        self.param_value();
                        self.complete(arg);
                    }
                    self.expect(RPAREN);
                    self.complete(args);
                }
            } else {
                self.param_value();
            }
            self.complete(value);
            if !self.eat(COMMA) {
                break;
            }
            if self.at(RPAREN) {
                break;
            }
        }
        self.expect(RPAREN);
        self.complete(list);
        self.complete(mark);
        self.leave();
    }

    /// An ordered or named parameter value (§A.4.1.2 `param_expression`).
    fn param_value(&mut self) {
        if self.is_sv() && self.sv_at_parameterized_type_argument() {
            let ty = self.start(DATA_TYPE);
            self.named_type();
            self.complete(ty);
        } else if self.is_sv()
            && ((self.kind().is_data_type_keyword() && self.nth(1) != APOSTROPHE)
                || self.at_any(&[KW_event, KW_struct, KW_union, KW_enum, KW_virtual]))
        {
            let ty = self.start(DATA_TYPE);
            self.sv_data_type();
            self.complete(ty);
        } else {
            // `param_expression` is a `mintypmax_expression`.
            self.mintypmax();
        }
    }

    /// `instance {, instance}`, each `[name [range]] ( connections )`.
    fn instances(&mut self, mut primitive: bool) {
        loop {
            // The first instance with too few terminals is the one report.
            primitive &= !self.instance(Self::expr, primitive);
            if !self.eat(COMMA) {
                break;
            }
            if self.at(SEMI) {
                break;
            }
        }
    }

    /// One instance, `[name [range]] ( connections )`. A `udp_instance`
    /// takes an `output_terminal` and at least one `input_terminal` (A.5.4),
    /// so with `primitive` set fewer than two are reported, at the `(` of
    /// the list: a terminal is an expression, and an empty slot is none.
    /// Returns whether the count was reported. The report leaves `suppress`
    /// alone: elaboration drops it where the name turns out to be a module,
    /// and it must not have hidden a later error of the instantiation.
    fn instance(&mut self, actual: fn(&mut Self), primitive: bool) -> bool {
        let mut reported = false;
        let mark = self.start(INSTANCE);
        self.attributes();
        if self.at_any(&[IDENT, ESCAPED_IDENT]) {
            self.name();
            if self.is_sv() {
                self.packed_dimensions();
            } else if self.at(LBRACKET) {
                self.dimension();
            }
        }
        if self.at_paren_expr() {
            let open = self.range();
            let terminals = self.port_connections(actual);
            if primitive && terminals < 2 && !self.suppress {
                let message = format!(
                    "an instance of a user-defined primitive takes at least 2 terminals, \
                     and has {terminals}"
                );
                self.diagnostics.push(Diagnostic::error(open, message));
                reported = true;
            }
        } else {
            self.error("expected `(` after the instance name");
        }
        self.complete(mark);
        reported
    }

    /// `( [connections] )`: ordered expressions, which may be empty, or
    /// `.name(expr)` (§12.2.2). Gates take terminals only. Returns how many
    /// terminals were read, an expression each.
    fn port_connections(&mut self, actual: fn(&mut Self)) -> usize {
        let mark = self.start(PORT_CONNECTIONS);
        self.expect(LPAREN);
        let mut terminals = 0;
        if !self.at_any(&[RPAREN, EOF]) {
            loop {
                // Keep an empty slot even when the comma is followed by the closing parenthesis.
                let connection = self.start(PORT_CONNECTION);
                self.attributes();
                if self.at(DOT) && self.nth(1) == STAR {
                    self.bump();
                    self.bump();
                } else if self.eat(DOT) {
                    self.name();
                    if self.at_paren_expr() {
                        let args = self.start(ARG_LIST);
                        self.bump();
                        if !self.at(RPAREN) {
                            let arg = self.start(ARG);
                            terminals += 1;
                            actual(self);
                            self.complete(arg);
                        }
                        self.expect(RPAREN);
                        self.complete(args);
                    }
                } else if !self.at_any(&[COMMA, RPAREN]) {
                    terminals += 1;
                    actual(self);
                }
                self.complete(connection);
                if !self.eat(COMMA) || self.at(EOF) {
                    break;
                }
            }
        }
        self.expect(RPAREN);
        self.complete(mark);
        terminals
    }

    // ---- tasks and functions ------------------------------------------------

    /// A function declaration (§A.1.4, §10.2), in IEEE 1800 with its
    /// lifetime, its return type and its label (§A.1.4, §13.4).
    fn function_decl(&mut self) {
        self.function_decl_mode(false);
    }

    /// A function declaration, or a prototype that ends at the `;` of its
    /// header when `prototype` is set (§A.2.3 `function_prototype`); in
    /// IEEE 1800 a constructor is `function new` and a method declared
    /// outside its class is named in its class's scope (§8.7, §8.24).
    fn function_decl_mode(&mut self, prototype: bool) {
        let mark = self.start(FUNCTION_DECL);
        self.bump();
        self.opt_lifetime();
        if self.is_sv() {
            self.function_return_type();
        } else {
            self.opt_type();
            self.opt_type_name();
            self.opt_signing();
            self.opt_dimension();
        }
        self.method_name();
        if self.at_paren_expr() {
            self.tf_header_ports();
        }
        self.expect(SEMI);
        if prototype {
            self.complete(mark);
            return;
        }
        self.tf_items();
        self.block_statements(&[KW_endfunction]);
        self.expect(KW_endfunction);
        if self.is_sv() {
            self.function_end_label();
        }
        self.complete(mark);
    }

    /// A task declaration (§A.1.4, §10.1), in IEEE 1800 with its lifetime,
    /// its port forms and its label (§A.1.4, §13.3).
    fn task_decl(&mut self) {
        self.task_decl_mode(false);
    }

    /// A task declaration, or a prototype that ends at the `;` of its
    /// header when `prototype` is set (§A.2.4 `task_prototype`).
    fn task_decl_mode(&mut self, prototype: bool) {
        let mark = self.start(TASK_DECL);
        self.bump();
        self.opt_lifetime();
        self.method_name();
        if self.at_paren_expr() {
            self.tf_header_ports();
        }
        self.expect(SEMI);
        if prototype {
            self.complete(mark);
            return;
        }
        self.tf_items();
        self.block_statements(&[KW_endtask]);
        self.expect(KW_endtask);
        if self.is_sv() {
            self.end_label();
        }
        self.complete(mark);
    }

    /// The name of a function or a task: a name, in IEEE 1800 the `new` of
    /// a constructor or a name in the scope of its class, `C::m` (§8.7,
    /// §8.24), the class named through `$unit` or its package.
    fn method_name(&mut self) {
        if self.is_sv()
            && (self.at_any(&[IDENT, ESCAPED_IDENT]) || self.at_unit_scope())
            && self.nth(1) == COLON2
        {
            let name = self.start(NAME);
            let path = self.start(PATH_EXPR);
            self.scope_name();
            while self.eat(COLON2) {
                let part = self.start(PATH_NAME);
                if self.at(KW_new) {
                    // `C::new`, the constructor declared outside its class.
                    self.bump();
                } else {
                    self.name();
                }
                self.complete(part);
            }
            self.complete(path);
            self.complete(name);
        } else if self.is_sv() && self.at(KW_new) {
            let name = self.start(NAME);
            self.bump();
            self.complete(name);
        } else {
            self.name();
        }
    }

    /// The `( input a, output reg b, ... )` of a task or function header
    /// (§A.1.4, §10.1).
    fn tf_header_ports(&mut self) {
        let list = self.start(ARG_LIST);
        self.expect(LPAREN);
        while !self.at_any(&[RPAREN, EOF]) {
            self.reset_suppress();
            self.tf_port(true);
            if !self.eat(COMMA) {
                break;
            }
        }
        self.expect(RPAREN);
        self.complete(list);
    }

    /// One port of a task or function: `[input | output | inout] [reg]
    /// [signed] [range] name [= expr]` (§A.2.1.1), the `reg` also a
    /// `task_port_type` (`integer`, `real`, `realtime`, `time`, §A.2.7).
    /// In a header, or after the first name of a declaration in a body,
    /// the direction may be left out to continue the previous one.
    fn tf_port(&mut self, in_header: bool) {
        if self.is_sv() {
            self.sv_tf_port(in_header);
            return;
        }
        let mark = self.start(TF_PORT);
        self.attributes();
        if self.at_any(&[KW_input, KW_output, KW_inout]) {
            self.bump();
        }
        if self.at(KW_reg) || self.kind().is_net_type() {
            let net = self.start(NET_TYPE);
            self.bump();
            self.complete(net);
        }
        self.opt_type();
        self.opt_type_name();
        self.opt_signing();
        self.opt_dimension();
        self.name();
        self.tf_port_default(false);
        self.complete(mark);
    }

    /// Only a SystemVerilog header can supply a default to a call (§13.5.3).
    /// Keep a rejected expression, including a lone literal token, for the
    /// diagnostic at the declaration.
    fn tf_port_default(&mut self, allowed: bool) {
        if self.eat(EQ) {
            let rejected = (!allowed).then(|| self.start(REJECTED_PORT_DEFAULT));
            self.expr();
            if let Some(mark) = rejected {
                self.complete(mark);
            }
        }
    }

    /// Task/function ports and block items may be interleaved before the
    /// first statement (IEEE 1364-2005 clause 10; IEEE 1800 clause 13).
    fn tf_items(&mut self) {
        self.block_declarations(true);
    }

    /// One direction declaration, including the names that inherit its type.
    fn tf_body_ports(&mut self) {
        self.tf_port(false);
        while self.eat(COMMA) {
            self.tf_port(false);
        }
        self.expect(SEMI);
    }

    // ---- generate ------------------------------------------------------------

    /// `generate { generate_item } endgenerate` (§12.4).
    fn generate_region(&mut self, context: GenerateContext) {
        let mark = self.start(GENERATE_REGION);
        self.bump();
        while !self.at_any(&[KW_endgenerate, EOF])
            && !(context == GenerateContext::Checker && self.at_checker_end())
            && !self.at_description_outside(GENERATE_REGION)
        {
            let before = self.raw();
            self.begin_item();
            self.generate_item(context);
            self.recover_stuck(before);
        }
        self.expect(KW_endgenerate);
        self.complete(mark);
    }

    /// One item of a generate region (§A.4.2).
    fn generate_item(&mut self, context: GenerateContext) {
        let mark = self.start(GENERATE_ITEM);
        self.attributes();
        if !self.enter_nest() {
            self.complete(mark);
            return;
        }
        match self.kind() {
            KW_if => self.generate_if(context),
            KW_case | KW_casez | KW_casex => self.generate_case(context),
            KW_for => self.generate_for(context),
            _ if self.at_generate_block() => self.generate_block(context),
            _ if context == GenerateContext::Checker => self.checker_body_item(),
            KW_generate => self.nested_generate_region(context),
            _ => self.item_content(),
        }
        self.leave_nest();
        self.complete(mark);
    }

    /// A generate region where a `generate_item` belongs: in a region, in a
    /// generate block or as a branch. A region is an item of a body, and no
    /// `generate_item` of a module or an interface derives one (A.1.4, A.4.2;
    /// IEEE 1800 A.1.4, A.1.6, A.4.2), so it is reported at its keyword. The
    /// grammar has no rule for the items of a program, where both references
    /// refuse one in a region. It is read whole all the same, so what follows
    /// is reported as if it stood in a body.
    fn nested_generate_region(&mut self, context: GenerateContext) {
        self.error(
            "a generate region may not stand inside another generate region or a generate block",
        );
        self.reset_suppress();
        self.generate_region(context);
    }

    /// `if (expr) generate_item [else generate_item]` (§12.4.3).
    fn generate_if(&mut self, context: GenerateContext) {
        let mark = self.start(GENERATE_IF);
        self.bump();
        self.expect(LPAREN);
        self.expr();
        self.expect(RPAREN);
        self.generate_branch(context);
        if self.eat(KW_else) {
            self.generate_branch(context);
        }
        self.complete(mark);
    }

    /// A branch of a conditional generate construct (A.4.2
    /// `generate_block_or_null`): a generate item, or a lone `;` for none,
    /// read as an item that holds the `;` alone. Verilog-2005 gives the null
    /// one to these branches only, so neither the body of a loop nor an item
    /// of a region or a block comes here. IEEE 1800 reads a `;` wherever it
    /// reads an item, so there the item itself takes it.
    fn generate_branch(&mut self, context: GenerateContext) {
        if self.is_sv() || !self.at(SEMI) {
            self.generate_item(context);
            return;
        }
        let mark = self.start(GENERATE_ITEM);
        self.bump();
        self.complete(mark);
    }

    /// `case (expr) expr : generate_item ... endcase` (§12.4.3). A.4.2
    /// takes `case` alone: `casez` and `casex` are reported and read on.
    fn generate_case(&mut self, context: GenerateContext) {
        let mark = self.start(GENERATE_CASE);
        if self.at_any(&[KW_casez, KW_casex]) {
            self.error(format!("expected `case`, found {}", self.found()));
        }
        self.bump();
        self.expect(LPAREN);
        self.expr();
        self.expect(RPAREN);
        self.case_items(Some(context), false, false);
        self.expect(KW_endcase);
        self.complete(mark);
    }

    /// `for (genvar = expr; expr; genvar = expr) generate_block`
    /// (§12.4.1). The initialization and the step are one assignment each
    /// (A.4.2 `genvar_assignment`, `genvar_initialization`,
    /// `genvar_iteration`).
    fn generate_for(&mut self, context: GenerateContext) {
        let mark = self.start(GENERATE_FOR);
        self.bump();
        self.expect(LPAREN);
        let spec = self.start(GENERATE_FOR_SPEC);
        if self.is_sv() {
            self.generate_init();
        } else {
            self.for_assignment();
        }
        self.skip_assignment_list("the initialization", SEMI);
        self.expect(SEMI);
        self.expr();
        self.expect(SEMI);
        if self.is_sv() {
            self.for_header_assignment(sv::ForClause::Step, Self::lvalue_without_unit_scope);
        } else {
            self.for_assignment();
        }
        self.skip_assignment_list("the step", RPAREN);
        self.complete(spec);
        self.expect(RPAREN);
        self.generate_block(context);
        self.complete(mark);
    }

    /// The rest of a list of assignments after the one a loop generate
    /// construct takes in a clause of its header: reported at the comma and
    /// skipped to the `end` of the clause inside an `ERROR` node. Only a
    /// closing parenthesis outside the skipped expressions ends the step.
    fn skip_assignment_list(&mut self, clause: &str, end: SyntaxKind) {
        if !self.at(COMMA) {
            return;
        }
        self.error(format!(
            "{clause} of a loop generate construct takes one assignment, found {}",
            self.found()
        ));
        let mark = self.start(ERROR);
        let mut depth = 0usize;
        loop {
            match self.kind() {
                EOF => break,
                kind if kind == end && (end != RPAREN || depth == 0) => break,
                LPAREN => depth += 1,
                RPAREN => depth = depth.saturating_sub(1),
                _ => {}
            }
            self.bump();
        }
        self.complete(mark);
    }

    fn at_generate_block(&self) -> bool {
        self.at(KW_begin)
            || (self.is_sv()
                && self.at_any(&[IDENT, ESCAPED_IDENT])
                && self.nth(1) == COLON
                && self.nth(2) == KW_begin)
    }

    /// `[name :] begin [: name] { generate_item } end`, or one generate
    /// item on its own (§A.4.2, §12.4.1).
    fn generate_block(&mut self, context: GenerateContext) {
        if !self.at_generate_block() {
            self.generate_item(context);
            return;
        }
        let mark = self.start(GENERATE_BLOCK);
        let mut named = !self.at(KW_begin);
        if named {
            self.name();
            self.expect(COLON);
        }
        self.expect(KW_begin);
        if self.eat(COLON) {
            named = true;
            self.name();
        }
        while !self.at_any(&[KW_end, EOF])
            && !(context == GenerateContext::Checker && self.at_checker_end())
            && !self.at_description_outside(GENERATE_BLOCK)
        {
            let before = self.raw();
            self.begin_item();
            self.generate_item(context);
            self.recover_stuck(before);
        }
        self.expect(KW_end);
        if self.is_sv() {
            self.optional_name_end_label(named, "generate block");
        }
        self.complete(mark);
    }

    // ---- specify blocks ------------------------------------------------------

    /// `specify { specify_item } endspecify` (§13).
    fn specify_block(&mut self) {
        let mark = self.start(SPECIFY_BLOCK);
        self.bump();
        while !self.at_any(&[KW_endspecify, EOF]) && !self.at_description_outside(SPECIFY_BLOCK) {
            let before = self.raw();
            self.begin_item();
            let item = self.start(SPECIFY_ITEM);
            self.attributes();
            match self.kind() {
                KW_specparam => self.specparam_decl(),
                KW_if | KW_ifnone => self.state_dependent_path(),
                SYSTEM_IDENT => self.timing_check(),
                LPAREN => self.path_decl(),
                KW_pulsestyle_onevent
                | KW_pulsestyle_ondetect
                | KW_showcancelled
                | KW_noshowcancelled => self.pulse_declaration(),
                _ => {
                    self.error(format!("expected a specify item, found {}", self.found()));
                    self.recover_items();
                }
            }
            self.complete(item);
            self.recover_stuck(before);
        }
        self.expect(KW_endspecify);
        self.complete(mark);
    }

    /// `pulsestyle_onevent outputs ;` and the three like it (A.7.1): a
    /// comma-separated list of specify output terminals.
    fn pulse_declaration(&mut self) {
        let mark = self.start(PULSE_DECL);
        self.bump();
        self.path_terminal();
        while self.eat(COMMA) {
            self.path_terminal();
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    /// `if (expr) path = delay ;` or `ifnone path = delay ;` (§13.3.3).
    fn state_dependent_path(&mut self) {
        let condition = self.start(SDP_CONDITION);
        let conditional = self.at(KW_if);
        self.bump(); // if or ifnone
        if conditional && self.at_paren_expr() {
            self.bump();
            self.expr();
            self.expect(RPAREN);
        }
        self.complete(condition);
        self.path_decl();
    }

    /// `(a => b) = delay ;` and `(a, b *> c, d) = delay ;` (§13.3).
    fn path_decl(&mut self) {
        let mark = self.start(PATH_DECL);
        self.path_desc();
        self.expect(EQ);
        self.path_delay_value();
        self.expect(SEMI);
        self.complete(mark);
    }

    /// A path description: its ends, its polarity and its optional edge.
    /// The edge identifier is `posedge` or `negedge`, and `edge` too where
    /// the text is read as IEEE 1800 (A.7.4 `edge_identifier`).
    fn path_desc(&mut self) {
        let mark = self.start(PATH_DESC);
        self.expect(LPAREN);
        if self.at(KW_posedge) || self.at(KW_negedge) || (self.is_sv() && self.at(KW_edge)) {
            let edge = self.start(PATH_EDGE);
            self.bump();
            self.complete(edge);
        }
        self.path_terminal();
        while self.eat(COMMA) {
            self.path_terminal();
        }
        if self.at(PLUS) || self.at(DASH) {
            self.bump();
        }
        let connection = if self.eat(EQ_GT) {
            Some(false)
        } else if self.eat(STAR_GT) {
            Some(true)
        } else {
            self.error("expected `=>` or `*>` in a path description");
            None
        };
        if let Some(full) = connection {
            self.path_output(full);
        }
        self.expect(RPAREN);
        self.complete(mark);
    }

    /// The output end of a path (§13.3): one terminal, or a comma list
    /// for a full connection `*>`. A parenthesis opens the
    /// `( out {, out} [+|-] : source )` of an edge-sensitive path, where
    /// the polarity operator fuses with the colon into the `+:` or `-:`
    /// token (A.7.4, A.8.3). The list of outputs belongs to that form
    /// alone, so it needs the data source.
    fn path_output(&mut self, full: bool) {
        if self.at_paren_expr() {
            self.bump();
            self.path_terminal();
            let listed = self.eat(COMMA);
            if listed {
                self.path_terminal();
                while self.eat(COMMA) {
                    self.path_terminal();
                }
            }
            if matches!(self.kind(), COLON | PLUS_COLON | DASH_COLON) {
                let source = self.start(PATH_DATA_SOURCE);
                self.bump();
                self.expr();
                self.complete(source);
            } else if listed {
                self.error(format!(
                    "expected `:` and a data source, found {}",
                    self.found()
                ));
            }
            self.expect(RPAREN);
        } else {
            self.path_terminal();
            while full && self.eat(COMMA) {
                self.path_terminal();
            }
        }
        // Recover a misplaced source as a direct child so elaboration can
        // diagnose it even when the parenthesized source is present too.
        if self.eat(COLON) {
            self.expr();
        }
    }

    /// One end of a path: a name with an optional select.
    fn path_terminal(&mut self) {
        let mark = self.start(PATH_TERMINAL);
        self.name();
        if self.at(LBRACKET) {
            self.select();
        }
        self.complete(mark);
    }

    /// The delays of a path (A.7.4 `path_delay_value`): a list of values,
    /// each possibly `min:typ:max`, with or without parentheses around the
    /// list, `(1, 2)` or `1, 2`. A parenthesis at the start opens the list
    /// unless it opens the first value alone, `(a + b) * 2` or `(1), 2`.
    fn path_delay_value(&mut self) {
        let mark = self.start(PATH_DELAY_VALUE);
        let listed = self.at_paren_expr() && !self.paren_opens_operand();
        if listed {
            self.bump();
        }
        loop {
            self.mintypmax();
            if !self.eat(COMMA) {
                break;
            }
        }
        if listed {
            self.expect(RPAREN);
        }
        self.complete(mark);
    }

    /// Whether the parenthesis at the current token opens an operand of a
    /// longer value rather than the whole of it: what follows its closing
    /// parenthesis carries the value or its list on, with a binary
    /// operator, a `?`, a `:` or a `,`.
    fn paren_opens_operand(&self) -> bool {
        // The last token is the `EOF` sentinel; no scan may step past it.
        let last = self.tokens.len() - 1;
        let mut depth = 0usize;
        let mut index = self.raw();
        while index < last {
            match self.tokens[index].kind {
                LPAREN | LBRACKET | LBRACE => depth += 1,
                RPAREN | RBRACKET | RBRACE => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        break;
                    }
                }
                // An unclosed parenthesis is reported where the list ends.
                SEMI | KW_endspecify | KW_endmodule => return false,
                _ => {}
            }
            index += 1;
        }
        index = (index + 1).min(last);
        while index < last && self.tokens[index].kind.is_trivia() {
            index += 1;
        }
        let next = self.tokens[index].kind;
        matches!(next, COMMA | COLON | QUESTION) || binary_precedence(next).is_some()
    }

    /// `$setup(...) ;` and the other system timing checks (§13.5).
    fn timing_check(&mut self) {
        let mark = self.start(TIMING_CHECK);
        let name = String::from(self.text());
        // IEEE 1800 A.7.5.1 lists the event arguments first. Only they
        // take a timing condition; the limits can be conditional expressions.
        let event_count = match name.as_str() {
            "$period" | "$width" => 1,
            "$setup" | "$hold" | "$setuphold" | "$recovery" | "$removal" | "$recrem" | "$skew"
            | "$timeskew" | "$fullskew" | "$nochange" => 2,
            _ => 0,
        };
        self.bump();
        let list = self.start(ARG_LIST);
        self.expect(LPAREN);
        for index in 0.. {
            if self.at_any(&[RPAREN, EOF]) {
                break;
            }
            let arg = self.start(ARG);
            if self.at(COMMA) {
                self.complete(arg);
                self.bump();
                continue;
            }
            // A timing check argument may name an edge (§13.5), and an
            // event argument the `edge [ ... ]` list of A.7.5.3, or in
            // SystemVerilog a bare `edge`, which A.7.5.3 lists beside the
            // list. In 1364-2005 a bare `edge` opens no event, and before a
            // limit argument `edge` opens none in either language (A.7.5.1,
            // A.7.5.2): the rest of the check is skipped.
            if self.at(KW_posedge) || self.at(KW_negedge) {
                self.bump();
            } else if index < event_count && self.at(KW_edge) && self.nth(1) == LBRACKET {
                self.edge_control_specifier();
            } else if index < event_count && self.is_sv() && self.at(KW_edge) {
                self.bump();
            } else if self.at(KW_edge) {
                let message = if index < event_count {
                    "`edge` in a timing check takes its edge descriptors in brackets, as `edge [01, 10]`"
                } else if self.nth(1) == LBRACKET {
                    "an `edge [ ... ]` list qualifies an event argument of a timing check alone"
                } else {
                    "`edge` qualifies an event argument of a timing check alone"
                };
                self.error(message);
                self.skip_nested_construct();
                self.complete(arg);
                break;
            }
            if index < event_count {
                self.expr_in(ExprContext::PredicateTerm);
                if self.at(AND3) {
                    let condition = self.start(TIMING_CONDITION);
                    self.bump();
                    self.expr();
                    self.complete(condition);
                }
            } else if let Some(refusal) = Self::timing_check_refuses_triple(&name, index) {
                self.expr();
                if self.at(COLON) {
                    self.error(refusal);
                    let rest = self.start(ERROR);
                    while self.eat(COLON) {
                        self.expr();
                    }
                    self.complete(rest);
                }
            } else {
                self.mintypmax();
            }
            self.complete(arg);
            if !self.eat(COMMA) {
                break;
            }
        }
        self.expect(RPAREN);
        self.complete(list);
        self.expect(SEMI);
        self.complete(mark);
    }

    /// Why the argument of a timing check at `index`, one after its events,
    /// takes no `min:typ:max` without parentheses; `None` for one that does.
    /// A.7.5.2 gives a condition, an offset of `$nochange` and the
    /// remain-active flag a `min:typ:max`, and a limit an expression alone,
    /// where the references read the three values too. The threshold and the
    /// event-based flag are a `constant_expression`, where three values take
    /// parentheses, and the notifier and the delayed signals are names.
    fn timing_check_refuses_triple(name: &str, index: usize) -> Option<String> {
        let what = match (name, index) {
            ("$setup" | "$hold" | "$recovery" | "$removal" | "$skew" | "$timeskew", 2)
            | ("$setuphold" | "$recrem", 2 | 3 | 5 | 6)
            | ("$fullskew", 2 | 3 | 6)
            | ("$timeskew", 5)
            | ("$nochange", 2 | 3)
            | ("$period" | "$width", 1) => return None,
            ("$width", 2) => "threshold",
            ("$timeskew", 4) | ("$fullskew", 5) => "event-based flag",
            ("$setup" | "$hold" | "$recovery" | "$removal" | "$skew" | "$timeskew", 3)
            | ("$setuphold" | "$recrem" | "$fullskew" | "$nochange", 4)
            | ("$period", 2)
            | ("$width", 3) => {
                return Some(format!(
                    "the notifier of `{name}` is the name of a variable and takes no `min:typ:max`"
                ))
            }
            ("$setuphold" | "$recrem", 7 | 8) => {
                return Some(format!(
                    "a delayed signal of `{name}` is the name of a signal and takes no \
                     `min:typ:max`"
                ))
            }
            _ => {
                return Some(format!(
                    "argument {} of `{name}` takes no `min:typ:max`",
                    index + 1
                ))
            }
        };
        Some(format!(
            "the {what} of `{name}` is one expression: a `min:typ:max` there takes parentheses, \
             `(1:2:3)`"
        ))
    }

    /// `edge [ descriptor {, descriptor} ]`, the edge control specifier
    /// before the event of a timing check argument (A.7.5.1, A.7.5.3).
    fn edge_control_specifier(&mut self) {
        let mark = self.start(EDGE_CONTROL_SPECIFIER);
        self.expect(KW_edge);
        self.expect(LBRACKET);
        loop {
            self.edge_descriptor();
            if !self.at_any(&[COMMA, RBRACKET]) {
                self.error(format!(
                    "expected `,` or `]` after an edge descriptor, found {}",
                    self.found()
                ));
                self.recover_until_comma_or_close();
            }
            if !self.eat(COMMA) {
                break;
            }
        }
        self.expect(RBRACKET);
        self.complete(mark);
    }

    /// The number of tokens of the `edge_descriptor` at the current token
    /// (A.7.5.3), when one stands there: `01`, `10`, `x1`, `x0`, `z1` and
    /// `z0` are one token, and `0x`, `1x`, `0z` and `1z` a number and a
    /// name that stand together, with no white space between. The `x` and
    /// `z` are the `z_or_x` of the grammar, `x | X | z | Z`, so `0X`, `X1`,
    /// `1Z` and `Z0` are read as well.
    fn at_edge_descriptor(&self) -> Option<usize> {
        match self.kind() {
            INT_NUMBER if matches!(self.text(), "01" | "10") => Some(1),
            IDENT
                if matches!(
                    self.text(),
                    "x1" | "x0" | "z1" | "z0" | "X1" | "X0" | "Z1" | "Z0"
                ) =>
            {
                Some(1)
            }
            INT_NUMBER if matches!(self.text(), "0" | "1") && self.followed_adjacent(IDENT) => {
                let (start, end) = self.tokens[self.raw() + 1].range.as_usize();
                matches!(&self.source[start..end], "x" | "X" | "z" | "Z").then_some(2)
            }
            _ => None,
        }
    }

    /// One `edge_descriptor` of an edge control specifier. What stands in
    /// its place and is none is reported by its text and skipped to the
    /// `,` or `]` that ends it.
    fn edge_descriptor(&mut self) {
        if let Some(tokens) = self.at_edge_descriptor() {
            let mark = self.start(EDGE_DESCRIPTOR);
            for _ in 0..tokens {
                self.bump();
            }
            self.complete(mark);
            return;
        }
        let expected = "expected an edge descriptor (`01`, `10`, `0x`, `x1`, `1x`, `x0`, `0z`, \
                        `z1`, `1z` or `z0`, with `x` and `z` in either case), found ";
        // The index of the token that ends the place of the descriptor: the
        // `,` or `]` of the list, or what ends the timing check.
        let mut end = self.raw();
        while !matches!(
            self.tokens[end].kind,
            COMMA | RBRACKET | SEMI | RPAREN | EOF
        ) {
            end += 1;
        }
        if end == self.raw() {
            self.error(format!("{expected}{}", self.found()));
            return;
        }
        let range = TextRange::new(self.range().start, self.tokens[end - 1].range.end);
        let (start, stop) = range.as_usize();
        // One line of at most 24 characters: the text may hold a comment.
        let found: String = self.source[start..stop]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(24)
            .collect();
        self.error_at(range, format!("{expected}`{found}`"));
        let mark = self.start(ERROR);
        while self.raw() < end {
            self.bump();
        }
        self.complete(mark);
    }

    // ---- user-defined primitives ---------------------------------------------

    /// `primitive name ( ports ) ; body endprimitive` (§8), with an optional
    /// `: name` in SystemVerilog (IEEE 1800 A.5.1).
    fn udp_decl(&mut self) {
        let mark = self.start(UDP_DECL);
        self.attributes();
        self.bump();
        self.name();
        self.expect(LPAREN);
        if self.at_any(&[IDENT, ESCAPED_IDENT]) {
            // The first alternative of A.5.1: a list of port names, then a
            // declaration of each port's direction.
            loop {
                self.name();
                if !self.eat(COMMA) {
                    break;
                }
            }
            self.expect(RPAREN);
            self.expect(SEMI);
            while matches!(self.kind_after_attributes(), KW_output | KW_input | KW_reg) {
                self.udp_port_statement();
            }
        } else {
            while !self.at_any(&[RPAREN, EOF]) {
                self.reset_suppress();
                self.udp_port_decl();
                if !self.eat(COMMA) {
                    break;
                }
            }
            self.expect(RPAREN);
            self.expect(SEMI);
        }
        let body = self.start(UDP_BODY);
        if self.at(KW_initial) {
            let initial = self.start(UDP_INITIAL);
            self.bump();
            self.name();
            self.expect(EQ);
            self.number_or_symbol();
            self.expect(SEMI);
            self.complete(initial);
        }
        self.udp_table();
        self.complete(body);
        self.expect_closing_keyword(KW_endprimitive);
        self.complete_definition(mark);
    }

    /// `output [reg] name` or `input name` of a primitive (§8.1).
    fn udp_port_decl(&mut self) {
        let mark = self.start(UDP_PORT_DECL);
        self.attributes();
        if self.at(KW_output) || self.at(KW_input) {
            self.bump();
        } else {
            self.error("expected `output` or `input`");
        }
        self.eat(KW_reg);
        self.name();
        self.complete(mark);
    }

    /// `output [reg] name ;`, `input name {, name} ;` or `reg name ;`, a
    /// port declaration after a primitive's list of port names (A.5.2).
    fn udp_port_statement(&mut self) {
        let mark = self.start(UDP_PORT_DECL);
        self.attributes();
        if self.at(KW_output) {
            self.bump();
            self.eat(KW_reg);
        } else {
            self.bump(); // input or reg
        }
        loop {
            self.name();
            if !self.eat(COMMA) {
                break;
            }
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    /// The value of a primitive's initial statement: a number or `x`.
    fn number_or_symbol(&mut self) {
        if self.at_any(&[INT_NUMBER, REAL_NUMBER, BASE]) {
            self.number();
        } else {
            self.name();
        }
    }

    /// `table { entry } endtable` (§8.1.4).
    fn udp_table(&mut self) {
        let mark = self.start(UDP_TABLE);
        self.expect(KW_table);
        while !self.at_any(&[KW_endtable, EOF]) {
            let before = self.raw();
            self.begin_item();
            self.udp_entry();
            self.recover_stuck(before);
        }
        self.expect(KW_endtable);
        self.complete(mark);
    }

    /// One row of a primitive table: symbol groups separated by `:` and
    /// ended by `;` (§8.1.4, §8.2.2).
    fn udp_entry(&mut self) {
        let mark = self.start(UDP_ENTRY);
        let mut group = self.start(UDP_SYMBOLS);
        loop {
            match self.kind() {
                SEMI | EOF | KW_endtable => break,
                COLON => {
                    self.complete(group);
                    self.bump();
                    group = self.start(UDP_SYMBOLS);
                }
                INT_NUMBER | IDENT | QUESTION | STAR | DASH | LPAREN | RPAREN => self.bump(),
                _ => {
                    self.error(format!("expected a table symbol, found {}", self.found()));
                    break;
                }
            }
        }
        self.complete(group);
        self.expect(SEMI);
        self.complete(mark);
    }

    // ---- configurations --------------------------------------------------------

    /// `config name ; { localparam ... ; } design ... ; { rule } endconfig
    /// [: name]` (§13, §A.1.5). The local parameters, which come before the
    /// design statement, and the label are IEEE 1800's.
    fn config_decl(&mut self) {
        let mark = self.start(CONFIG_DECL);
        self.attributes();
        self.bump();
        if self.at_any(&[IDENT, ESCAPED_IDENT]) {
            self.name();
        }
        self.expect(SEMI);
        let mut designed = false;
        while !self.at_any(&[KW_endconfig, EOF]) {
            let before = self.raw();
            self.begin_item();
            match self.kind() {
                KW_design => {
                    designed = true;
                    let item = self.start(CONFIG_DESIGN);
                    self.bump();
                    while self.cell_ref() {
                        if !self.eat(COMMA) {
                            break;
                        }
                    }
                    self.expect(SEMI);
                    self.complete(item);
                }
                KW_default => {
                    let item = self.start(CONFIG_INSTANCE);
                    self.bump();
                    self.config_rule_body();
                    self.expect(SEMI);
                    self.complete(item);
                }
                KW_instance => {
                    let item = self.start(CONFIG_INSTANCE);
                    self.bump();
                    self.cell_ref();
                    self.config_rule_body();
                    self.expect(SEMI);
                    self.complete(item);
                }
                KW_cell => {
                    let item = self.start(CONFIG_CELL);
                    self.bump();
                    self.cell_ref();
                    self.config_rule_body();
                    self.expect(SEMI);
                    self.complete(item);
                }
                KW_localparam if self.is_sv() && !designed => self.param_decl(),
                _ => {
                    self.error(format!(
                        "expected a configuration clause, found {}",
                        self.found()
                    ));
                    self.recover_items();
                }
            }
            self.recover_stuck(before);
        }
        self.expect_closing_keyword(KW_endconfig);
        self.complete_definition(mark);
    }

    /// The `liblist ...` or `use ...` of a configuration rule.
    fn config_rule_body(&mut self) {
        if self.eat(KW_liblist) {
            let list = self.start(CONFIG_LIBLIST);
            while self.at_any(&[IDENT, ESCAPED_IDENT]) {
                self.name();
            }
            self.complete(list);
        } else if self.eat(KW_use) {
            let clause = self.start(CONFIG_USE);
            self.config_use_clause();
            self.complete(clause);
        } else {
            self.error("expected `liblist` or `use`");
        }
    }

    /// What follows `use` (§A.1.5). IEEE 1364-2005 writes
    /// `[library .] cell [: config]` and IEEE 1800
    /// `[library .] cell [named_parameter_assignment { , ... }] [: config]`
    /// or `named_parameter_assignment { , ... } [: config]`.
    fn config_use_clause(&mut self) {
        if self.is_sv() {
            self.config_use_cell();
            self.config_named_params();
        } else {
            self.cell_ref();
        }
        if self.eat(COLON) {
            self.expect(KW_config);
        }
    }

    /// The cell a use clause names, `[library .] cell`, which a `.` that a
    /// named parameter assignment follows does not continue (IEEE 1800
    /// §A.1.5, `use lib.cell.name(value)`).
    fn config_use_cell(&mut self) {
        let mark = self.start(CELL_REF);
        loop {
            if self.at_any(&[IDENT, ESCAPED_IDENT]) {
                self.name();
            } else if self.at(STAR) {
                self.bump();
            } else {
                break;
            }
            if !self.at(DOT) || self.at_named_param() {
                break;
            }
            self.bump();
        }
        self.complete(mark);
    }

    /// The `named_parameter_assignment { , named_parameter_assignment }` of
    /// a use clause (IEEE 1800 §A.1.5): `.name([value])`.
    fn config_named_params(&mut self) {
        if !self.at_named_param() {
            return;
        }
        let list = self.start(CONFIG_PARAM_LIST);
        loop {
            let param = self.start(CONFIG_PARAM);
            if self.eat(DOT) {
                self.name();
                let args = self.start(ARG_LIST);
                self.expect(LPAREN);
                if !self.at(RPAREN) {
                    let arg = self.start(ARG);
                    self.param_value();
                    self.complete(arg);
                }
                self.expect(RPAREN);
                self.complete(args);
            } else {
                // Each entry is a named assignment (§A.1.5): a name alone,
                // as in `use leaf.W(4), X;`, lacks its dot and its value.
                self.error(format!(
                    "expected `.` and a named parameter assignment, found {}",
                    self.found()
                ));
                if self.at_any(&[IDENT, ESCAPED_IDENT]) {
                    self.name();
                }
                self.recover_until_comma_or_close();
            }
            self.complete(param);
            if !self.eat(COMMA) {
                break;
            }
        }
        self.complete(list);
    }

    /// Whether a `.`, an identifier after it and a `(` after that stand at
    /// the current token: a named parameter assignment begins.
    fn at_named_param(&self) -> bool {
        self.at(DOT) && matches!(self.nth(1), IDENT | ESCAPED_IDENT) && self.nth(2) == LPAREN
    }

    /// `[library .] cell` in a configuration, with `*` and `.` as a path.
    /// Each name is a `NAME` node, as the names of a liblist are.
    fn cell_ref(&mut self) -> bool {
        let mark = self.start(CELL_REF);
        let mut any = false;
        loop {
            if self.at_any(&[IDENT, ESCAPED_IDENT]) {
                self.name();
                any = true;
            } else if self.at(STAR) {
                self.bump();
                any = true;
            } else if !any {
                self.complete(mark);
                return false;
            } else {
                break;
            }
            if !self.eat(DOT) {
                break;
            }
        }
        self.complete(mark);
        any
    }
}

// ---- statements -------------------------------------------------------------

impl<'s> Parser<'s> {
    /// A statement, or a lone `;` (§A.6.1).
    fn statement_or_null(&mut self) {
        self.parse_statement(StatementForm::StatementOrNull);
    }

    /// One statement (§9), each construct in a node of its own inside; in
    /// IEEE 1800 with the label before it (§A.6.3).
    fn statement(&mut self) {
        self.parse_statement(StatementForm::Statement);
    }

    fn parse_statement(&mut self, form: StatementForm) {
        if form != StatementForm::Statement && self.at(SEMI) {
            let mark = self.start(NULL_STMT);
            self.bump();
            self.complete(mark);
            return;
        }
        self.reset_suppress();
        let mark = self.start(STMT);
        let label = if self.is_sv() {
            self.opt_statement_label()
        } else {
            None
        };
        if self.at_end_of_description() {
            // The statement is missing, and the attributes here belong to
            // the description.
            self.error(format!("expected a statement, found {}", self.found()));
            self.complete(mark);
            return;
        }
        self.attributes();
        if self.enter_nest() {
            // A qualifier belongs at the start of the entire chain (§12.4.2).
            // A label makes the `if` the body of an implicit named block
            // (§9.3.5), so it starts a chain of its own.
            if form == StatementForm::IfElseBranch
                && label.is_none()
                && self.kind().is_uniqueness_qualifier()
                && self.nth(1) == KW_if
            {
                let keyword = self.text();
                self.error(format!(
                    "a `{keyword}` qualifier is only allowed on the first `if` in an `if`–`else if` chain"
                ));
            }
            self.stmt_content(label);
            self.leave_nest();
        }
        self.complete(mark);
    }

    fn stmt_content(&mut self, label: Option<&'s str>) {
        // A qualifier introduces only an if or case statement (§12.4.2, §12.5.3).
        while self.kind().is_uniqueness_qualifier() {
            match self.nth(1) {
                KW_if => return self.if_stmt(),
                kind if kind.is_case_keyword() => return self.case_stmt(),
                _ => {
                    // Leave the misplaced token in STMT, outside the recovered statement's node.
                    self.bump();
                    self.error(format!(
                        "expected `if`, `case`, `casez` or `casex` after a qualifier, found {}",
                        self.found()
                    ));
                }
            }
        }
        if self.is_sv() && self.sv_statement() {
            return;
        }
        match self.kind() {
            SEMI => {
                let null = self.start(NULL_STMT);
                self.bump();
                self.complete(null);
            }
            KW_begin => self.seq_block(label),
            KW_fork => self.par_block(label),
            KW_if => self.if_stmt(),
            kind if kind.is_case_keyword() => self.case_stmt(),
            KW_for => self.for_stmt(),
            KW_while => {
                let mark = self.start(WHILE_STMT);
                self.bump();
                if self.paren_expr() {
                    self.statement_or_null();
                }
                self.complete(mark);
            }
            KW_repeat => {
                let mark = self.start(REPEAT_STMT);
                self.bump();
                if self.paren_expr() {
                    self.statement_or_null();
                }
                self.complete(mark);
            }
            KW_forever => {
                let mark = self.start(FOREVER_STMT);
                self.bump();
                self.statement();
                self.complete(mark);
            }
            HASH | AT => {
                self.delay_or_event_control(DelayBefore::Other);
                self.statement_or_null();
            }
            KW_wait => {
                let mark = self.start(WAIT_STMT);
                self.bump();
                if self.paren_expr() {
                    self.statement_or_null();
                }
                self.complete(mark);
            }
            KW_disable => {
                let mark = self.start(DISABLE_STMT);
                self.bump();
                self.hier_name();
                self.expect(SEMI);
                self.complete(mark);
            }
            ARROW => {
                let mark = self.start(EVENT_TRIGGER);
                self.bump();
                // `->> event`: the nonblocking event trigger of IEEE 1800
                // (§15.5.1), whose `>` the lexer reads on its own.
                if self.is_sv() && self.eat(GT) {
                    self.delay_or_event_control(DelayBefore::Other);
                }
                self.event_path();
                self.expect(SEMI);
                self.complete(mark);
            }
            KW_assign | KW_force => {
                let mark = self.start(PROCD_ASSIGN);
                self.bump();
                self.lvalue();
                self.expect(EQ);
                self.expr();
                self.expect(SEMI);
                self.complete(mark);
            }
            KW_deassign | KW_release => {
                let mark = self.start(PROCD_ASSIGN);
                self.bump();
                self.lvalue();
                self.expect(SEMI);
                self.complete(mark);
            }
            SYSTEM_IDENT if self.at_unit_scope() => self.assignment_or_enable(PathStart::UnitScope),
            SYSTEM_IDENT if self.at_root_path() => self.assignment_or_enable(PathStart::RootPath),
            SYSTEM_IDENT => self.system_task_enable(),
            MACRO_CALL => self.macro_stmt(),
            IDENT | ESCAPED_IDENT | LBRACE | KW_this | KW_super => {
                self.assignment_or_enable(PathStart::Name)
            }
            // `'{a, b} = c;`, `int'{a, b} = c;` and `type(c)'{a, b} = c;`:
            // an assignment pattern is a `variable_lvalue` (IEEE 1800-2017
            // A.8.5), whose type no name has to open.
            _ if self.at_pattern_lvalue() => self.assignment_or_enable(PathStart::Name),
            LPAREN => self.paren_statement(),
            _ => {
                self.error(format!("expected a statement, found {}", self.found()));
                self.recover_stmts();
            }
        }
    }

    /// A statement that opens with `(`. No production of Annex A gives a
    /// left-hand side as an expression in parentheses: `variable_lvalue`
    /// (A.8.5) is an identifier with its selects, a braced list, an
    /// assignment pattern or a streaming concatenation, so
    /// `(lvalue) = expression` is no `blocking_assignment` (A.6.2), and
    /// neither reference reads one. A method called on the expression in
    /// parentheses is a subroutine call statement (A.6.9), which
    /// `paren_call_statement` reads. The diagnostic names the form by what
    /// follows the parentheses, and the statement to its `;` is one error
    /// node, so the statement after it is parsed on its own.
    fn paren_statement(&mut self) {
        let after = self.tokens[self.after_parens(self.ahead(0))].kind;
        if self.is_sv() && after == DOT {
            self.paren_call_statement();
            return;
        }
        let message = match after {
            kind if assigns(kind) => {
                "a parenthesized expression is not a left-hand side".to_string()
            }
            SEMI => "a parenthesized expression is not a statement".to_string(),
            _ => format!("expected a statement, found {}", self.found()),
        };
        self.error(message);
        self.skip_nested_construct();
    }

    /// A member after the parentheses at the start of a statement, which
    /// Annex A derives only as a subroutine call statement (A.6.9): the
    /// `method_call` of A.8.2 takes any `primary` for its root, the
    /// expression in parentheses (A.8.4) among them, and its argument list
    /// is optional, so `(c).m();` and `(c).m;` are read as a statement that
    /// starts with a name is, a task enable whose call is the member the
    /// parentheses are the receiver of. A member of a parenthesized
    /// expression is no more a `variable_lvalue` (A.8.5) than the
    /// expression in parentheses is, so an assignment to it, `(v).a = 1;`,
    /// is one error node from its `(` to its `;`, as `(lvalue) = 1;` is.
    fn paren_call_statement(&mut self) {
        let mark = self.start(TASK_ENABLE);
        let open = self.range();
        let found = self.found();
        let start = self.events.len();
        let has_member = self.paren_primary();
        if has_member && !assigns(self.kind()) {
            self.end_call_statement(mark, start);
        } else {
            self.retype(mark, ERROR);
            self.flatten_from(start);
            let message = if has_member {
                "a member of a parenthesized expression is not a left-hand side".to_string()
            } else {
                format!("expected a statement, found {found}")
            };
            self.error_at(open, message);
            self.skip_to_construct_end();
        }
        self.complete(mark);
    }

    /// Keeps only the tokens among the events from `start`, which are those
    /// of the constructs read there: the node they are in holds its text
    /// and no node of its own.
    fn flatten_from(&mut self, start: usize) {
        let mut tokens = Vec::new();
        for event in self.events.drain(start..) {
            if matches!(event, Event::Token(..)) {
                tokens.push(event);
            }
        }
        self.events.extend(tokens);
    }

    /// `begin [: name] { declaration } { statement } end [: name]`
    /// (§9.8.1).
    fn seq_block(&mut self, prefix: Option<&'s str>) {
        let mark = self.start(SEQ_BLOCK);
        self.bump();
        let label = self.block_header(prefix);
        self.block_items();
        self.block_statements(&[KW_end]);
        self.expect(KW_end);
        if self.is_sv() {
            self.block_end_label(label);
        }
        self.complete(mark);
    }

    /// `fork [: name] { declaration } { statement } join [: name]`
    /// (§9.8.2), closing with `join_any` or `join_none` in IEEE 1800
    /// (§9.3.2).
    fn par_block(&mut self, prefix: Option<&'s str>) {
        let mark = self.start(PAR_BLOCK);
        self.bump();
        let ends: &[SyntaxKind] = if self.is_sv() {
            &[KW_join, KW_join_any, KW_join_none]
        } else {
            &[KW_join]
        };
        let label = self.block_header(prefix);
        self.block_items();
        self.block_statements(ends);
        // The list may have ended at the next description instead, or at the
        // end of the file, and neither is the block's to read.
        let end = if self.at_any(ends) {
            self.kind()
        } else {
            KW_join
        };
        self.expect(end);
        if self.is_sv() {
            self.block_end_label(label);
        }
        self.complete(mark);
    }

    /// `: name` after `begin` or `fork`.
    fn block_header(&mut self, prefix: Option<&'s str>) -> Option<&'s str> {
        if !self.at(COLON) {
            return prefix;
        }
        if prefix.is_some() {
            self.error("a block cannot have both a statement label and a block name");
        }
        self.bump();
        let name = self.text();
        self.name();
        Some(name)
    }

    /// A closing name confirms the opening name and never declares one.
    fn block_end_label(&mut self, opening: Option<&str>) {
        if !self.at(COLON) {
            return;
        }
        let mark = self.start(BLOCK_END_LABEL);
        self.bump();
        if self.at_any(&[IDENT, ESCAPED_IDENT]) {
            let closing = self.text();
            match opening {
                None => self.error("a closing label requires a named block"),
                Some(name)
                    if name.strip_prefix('\\').unwrap_or(name)
                        != closing.strip_prefix('\\').unwrap_or(closing) =>
                {
                    self.error(format!(
                        "closing label '{closing}' does not match block name '{name}'"
                    ));
                }
                _ => {}
            }
        }
        self.name();
        self.complete(mark);
    }

    /// The declarations at the start of a block (§9.8.1), in IEEE 1800
    /// every block item declaration (§A.6.4). An attribute instance
    /// belongs to the declaration it precedes (A.2.8), which keeps it; one
    /// before the first statement stays with the statement (A.6.4).
    fn block_items(&mut self) {
        self.block_declarations(false);
    }

    fn block_declarations(&mut self, allow_ports: bool) {
        if self.is_sv() {
            self.sv_block_declarations(allow_ports);
            return;
        }
        loop {
            let before = self.raw();
            self.reset_suppress();
            let parse: fn(&mut Self) = match self.kind_after_attributes() {
                KW_input | KW_output | KW_inout if allow_ports => Self::tf_body_ports,
                KW_event => |parser| parser.simple_decl(EVENT_DECL),
                KW_parameter | KW_localparam => Self::param_decl,
                KW_reg | KW_integer | KW_real | KW_time | KW_realtime => Self::var_decl,
                _ => break,
            };
            let item = self.start(BLOCK_ITEM);
            self.attributes();
            parse(self);
            self.complete(item);
            if self.raw() == before {
                break;
            }
        }
    }

    /// The statements of a list, up to one of the tokens of `ends`, which
    /// the caller reads: the body of a block, a function, a task, a
    /// `randsequence` production or a clocking statement. No statement
    /// starts with a keyword that opens a description, so a list that
    /// lacks its closer ends at the next one, not at the end of the file.
    fn block_statements(&mut self, ends: &[SyntaxKind]) {
        while !ends.contains(&self.kind()) && !self.at(EOF) && !self.at_end_of_description() {
            let before = self.raw();
            self.begin_item();
            self.statement();
            self.recover_stmts();
            if self.raw() == before {
                let error = self.start(ERROR);
                let closer = self.kind().takes_end_label();
                self.bump();
                if closer && self.is_sv() {
                    // The closer of a body around the list keeps its name.
                    self.function_end_label();
                }
                self.complete(error);
            }
        }
    }

    /// `[unique | unique0 | priority] if (expr) statement [else
    /// statement]` (§9.4, §12.4.2).
    fn if_stmt(&mut self) {
        let mark = self.start(IF_STMT);
        self.opt_uniqueness_qualifier();
        self.bump();
        if self.paren_predicate() {
            self.statement_or_null();
            if self.eat(KW_else) {
                self.parse_statement(StatementForm::IfElseBranch);
            }
        }
        self.complete(mark);
    }

    /// `[unique | unique0 | priority] case (expr) [inside | matches]
    /// { expr : statement } [default [:] statement] endcase` (§9.5, §12.5,
    /// §12.6).
    fn case_stmt(&mut self) {
        let mark = self.start(CASE_STMT);
        self.opt_uniqueness_qualifier();
        self.bump();
        self.paren_expr();
        let (inside, matches) = if self.is_sv() {
            self.opt_case_kind()
        } else {
            (false, false)
        };
        self.case_items(None, inside, matches);
        self.expect(KW_endcase);
        self.complete(mark);
    }

    /// The arms of a case statement or a generate case (§9.5, §12.4.4);
    /// `inside` lets a range `[low : high]` match, and `matches` makes
    /// each arm a pattern (§12.5.2, §12.6.1).
    fn case_items(&mut self, generate: Option<GenerateContext>, inside: bool, matches: bool) {
        while !self.at_any(&[KW_endcase, EOF])
            && !self.at_end_of_description()
            && !(generate == Some(GenerateContext::Checker) && self.at_checker_end())
        {
            let before = self.raw();
            self.begin_item();
            if self.at(KW_default) {
                let mark = self.start(CASE_DEFAULT);
                self.bump();
                self.eat(COLON);
                self.case_body(generate);
                self.complete(mark);
            } else if self.at_expr_start()
                || (inside && self.at(LBRACKET))
                || (matches && self.at_binding_pattern())
            {
                let mark = self.start(CASE_ITEM);
                loop {
                    if matches {
                        if self.at_any(&[DOT, KW_tagged, APOSTROPHE]) {
                            self.pattern();
                        } else {
                            self.expr_in(ExprContext::CasePattern);
                        }
                        self.opt_pattern_guard();
                    } else if inside {
                        self.case_inside_expr();
                    } else {
                        self.expr();
                    }
                    if matches || !self.eat(COMMA) {
                        break;
                    }
                    if self.at(COLON) {
                        break;
                    }
                }
                self.expect(COLON);
                self.case_body(generate);
                self.complete(mark);
            } else {
                self.error(format!("expected a case item, found {}", self.found()));
                let error = self.start(ERROR);
                self.recover_stmts();
                self.complete(error);
            }
            if self.raw() == before {
                let error = self.start(ERROR);
                self.bump();
                self.complete(error);
            }
        }
    }

    /// What follows a case arm's colon: a statement, or the branch of a
    /// generate case.
    fn case_body(&mut self, generate: Option<GenerateContext>) {
        if let Some(context) = generate {
            self.generate_branch(context);
        } else {
            self.statement_or_null();
        }
    }

    /// `for ( assignment ; expr ; assignment ) statement` (§9.6).
    fn for_stmt(&mut self) {
        let mark = self.start(FOR_STMT);
        self.bump();
        self.expect(LPAREN);
        let spec = self.start(FOR_SPEC);
        if !self.at(SEMI) {
            if self.is_sv() {
                self.for_init();
            } else {
                self.for_clause();
            }
        }
        self.expect(SEMI);
        if !self.at(SEMI) {
            self.expr();
        }
        self.expect(SEMI);
        if !self.at(RPAREN) {
            if self.is_sv() {
                self.for_assignment_list(sv::ForClause::Step);
            } else {
                self.for_clause();
            }
        }
        self.complete(spec);
        self.expect(RPAREN);
        self.statement_or_null();
        self.complete(mark);
    }

    /// After an item that read nothing, skips to the next boundary inside
    /// an `ERROR` node so the loop that called it makes progress. An item
    /// that read something and stopped at the token it reported leaves the
    /// token to the loop's next pass, which `begin_item` keeps from
    /// reporting it again.
    fn recover_stuck(&mut self, before: usize) {
        if self.raw() != before {
            return;
        }
        let error = self.start(ERROR);
        self.recover_items();
        if self.raw() == before {
            self.bump();
        }
        self.complete(error);
    }

    /// The assignments of a `for` header of Verilog-2005,
    /// `name = expr {, name = expr}`.
    fn for_clause(&mut self) {
        loop {
            self.for_assignment();
            if !self.eat(COMMA) {
                break;
            }
        }
    }

    /// One assignment of a `for` header, `name = expr`.
    fn for_assignment(&mut self) {
        let assign = self.start(BLOCKING_ASSIGN);
        self.lvalue();
        self.expect(EQ);
        self.expr();
        self.complete(assign);
    }

    /// `( expression )` as a node of its own, `PAREN_EXPR`: the value of a
    /// named argument, or what a cast applies to (IEEE 1800 §A.8.1).
    fn paren_expr_node(&mut self) {
        let mark = self.start(PAREN_EXPR);
        self.expect(LPAREN);
        self.expr();
        self.expect(RPAREN);
        self.complete(mark);
    }

    /// `( expr )` of a statement header; `false` when the header is
    /// malformed, in which case the statement's body is left to recover.
    fn paren_expr(&mut self) -> bool {
        self.expect(LPAREN);
        self.expr();
        self.expect(RPAREN)
    }

    /// `( predicate )` of an `if`: its terms may be joined by `&&&`
    /// (§12.4).
    fn paren_predicate(&mut self) -> bool {
        self.expect(LPAREN);
        if self.is_sv() {
            self.expr_in(ExprContext::IfPredicate);
        } else {
            self.expr();
        }
        self.expect(RPAREN)
    }

    /// The `hierarchical_identifier` a `disable` statement names a block
    /// or a task by (§A.6.5, A.9.3): `[ $root . ] { identifier
    /// constant_bit_select . } identifier` in IEEE 1800, the same without
    /// `$root` in Verilog-2005. A select stands after a name only where a
    /// `.` follows it, and names one element there: a part-select is
    /// reported at its `[` and kept in the tree. `$unit ::` opens none of
    /// these names. A select after the last name is read into the tree and
    /// reported, so the name is not taken for the block it would name
    /// without the select.
    fn hier_name(&mut self) {
        let mark = self.start(PATH_EXPR);
        if self.at_root_path() {
            let root = self.start(PATH_NAME);
            self.bump();
            self.complete(root);
            self.expect(DOT);
        }
        loop {
            let part = self.start(PATH_NAME);
            if self.at_any(&[IDENT, ESCAPED_IDENT]) {
                self.bump();
            } else {
                self.error("expected a name");
            }
            self.complete(part);
            let select = self.at(LBRACKET).then(|| self.range());
            let mut part_select = None;
            while self.at(LBRACKET) {
                let bracket = self.range();
                let start = self.events.len();
                self.select();
                if part_select.is_none() && self.is_part_select(start) {
                    part_select = Some(bracket);
                }
            }
            if !self.eat(DOT) {
                if let Some(select) = select {
                    self.error_at(
                        select,
                        "the name of a block or a task a `disable` names takes no select after it",
                    );
                }
                break;
            }
            if let Some(bracket) = part_select {
                self.error_at(
                    bracket,
                    "a select before a `.` in the target of a `disable` takes one index, not a \
                     part-select",
                );
            }
        }
        self.complete(mark);
    }

    /// Whether the select read since `start`, an index in the events, is a
    /// part-select: it holds the `:`, `+:` or `-:` of a range itself, and
    /// not inside the expression of its index, as `[c ? 1 : 0]` and
    /// `[q[1:0]]` do not.
    fn is_part_select(&self, start: usize) -> bool {
        let mut depth = 0usize;
        self.events[start..].iter().any(|event| match event {
            Event::Start(_) => {
                depth += 1;
                false
            }
            Event::Finish => {
                depth = depth.saturating_sub(1);
                false
            }
            Event::Token(COLON | PLUS_COLON | DASH_COLON, _) => depth == 1,
            Event::Token(..) => false,
        })
    }

    /// `$task(args) ;` (§A.6.1 `system_task_enable`).
    fn system_task_enable(&mut self) {
        let mark = self.start(TASK_ENABLE);
        let call = self.start(CALL);
        let path = self.start(PATH_EXPR);
        let part = self.start(PATH_NAME);
        self.bump();
        self.complete(part);
        self.complete(path);
        if self.at_paren_expr() {
            self.call_args(true);
        }
        self.complete(call);
        self.expect(SEMI);
        self.complete(mark);
    }

    /// A statement that starts with a name, a `$unit ::` scope or a `{`:
    /// a blocking or a nonblocking assignment, or a call of a task (§9.2).
    fn assignment_or_enable(&mut self, path_start: PathStart) {
        let mark = self.start(TASK_ENABLE);
        self.flush_trivia();
        let start = self.events.len();
        // Neither is the `nonrange_variable_lvalue` that takes a
        // `dynamic_array_new` (A.6.2).
        let pattern = self.at_pattern_lvalue();
        let concatenation = self.at(LBRACE);
        self.lvalue_expr(path_start, true);
        match self.kind() {
            EQ => {
                self.retype(mark, BLOCKING_ASSIGN);
                self.wrap_lvalue(start);
                self.bump();
                if pattern || concatenation || self.at_any(&[HASH, AT, KW_repeat]) {
                    self.delay_or_event_control(DelayBefore::Value);
                    self.expr();
                } else {
                    self.variable_initializer();
                }
                self.expect(SEMI);
            }
            kind if is_compound_assignment(kind) => {
                self.retype(mark, BLOCKING_ASSIGN);
                self.wrap_lvalue(start);
                self.bump();
                self.expr();
                self.expect(SEMI);
            }
            LE => {
                self.retype(mark, NONBLOCKING_ASSIGN);
                self.wrap_lvalue(start);
                self.bump();
                if self.is_sv() && self.at(HASH) && self.nth(1) == HASH {
                    self.statement_cycle_delay();
                } else {
                    self.delay_or_event_control(DelayBefore::Value);
                }
                self.expr();
                self.expect(SEMI);
            }
            PLUS2 | DASH2 => {
                self.retype(mark, INC_DEC_STMT);
                self.wrap_lvalue(start);
                self.bump();
                self.expect(SEMI);
            }
            // A pattern calls nothing: as a statement it is the target of a
            // write or no statement at all (A.6.2, A.6.9).
            _ if pattern => {
                self.retype(mark, ERROR);
                let found = self.found();
                self.error(format!(
                    "expected an assignment to the assignment pattern, found {found}"
                ));
                self.eat(SEMI);
            }
            // A concatenation can be an assignment target (IEEE 1800
            // A.6.2, A.8.5) but cannot stand alone as a call (A.6.9).
            SEMI if concatenation => {
                self.retype(mark, ERROR);
                self.error("a concatenation cannot be a statement");
                self.bump();
            }
            _ => self.end_call_statement(mark, start),
        }
        self.complete(mark);
    }

    /// A select can be the receiver of a method call, but cannot end a call statement.
    fn end_call_statement(&mut self, mark: Mark, start: Mark) {
        if self.at(SEMI) && matches!(self.events.get(start), Some(Event::Start(SELECT_EXPR))) {
            self.retype(mark, ERROR);
            self.error("a select of a call result cannot be a statement");
        }
        self.expect(SEMI);
    }

    /// The expression of a left-hand side: a hierarchical identifier with
    /// selects, or a concatenation (§A.4.2). A `<=` after it is the
    /// nonblocking assignment, never the operator. A task called as a
    /// statement takes an attribute instance before its arguments in
    /// IEEE 1800 only (A.6.9, A.8.2 `tf_call`); IEEE 1364 has none there.
    /// IEEE 1800 adds the streaming concatenation and the assignment
    /// pattern, bare or after its type (A.8.5 `variable_lvalue` and
    /// `net_lvalue`, A.6.7.1 `assignment_pattern_variable_lvalue` and
    /// `assignment_pattern_net_lvalue`, §10.9). The members of a pattern
    /// are read as the entries of any assignment pattern are, so one that
    /// is not a target is told apart where the target is typed. `patterns`
    /// says whether the left-hand side admits one: a `defparam` and a
    /// genvar name an identifier alone.
    fn lvalue_expr(&mut self, path_start: PathStart, patterns: bool) {
        if self.is_sv() && self.at_stream_concat() {
            self.stream_concat();
        } else if patterns && self.at_pattern_lvalue() {
            self.pattern_lvalue();
        } else if self.at(LBRACE) {
            self.concat(ConcatContext::Bare);
        } else {
            self.path_from(path_start, self.is_sv());
        }
    }

    /// Reports a write to the value of a call. Neither language has one among
    /// its targets (IEEE 1364-2005 and IEEE 1800-2017 §A.8.5).
    fn check_write_target(&mut self, start: Mark, at: TextRange) {
        if writes_call_result(&self.events[start..]) {
            self.error_at(at, "a call result is not a variable");
        }
    }

    /// An expression already read becomes the target of a write.
    fn wrap_lvalue(&mut self, start: Mark) {
        self.check_write_target(start, self.range());
        self.wrap_range(start, self.events.len(), LVALUE);
    }

    /// Wraps the events from `start` to `end` in a node of `kind`.
    fn wrap_range(&mut self, start: usize, end: usize, kind: SyntaxKind) {
        self.events.insert(end, Event::Finish);
        self.events.insert(start, Event::Start(kind));
    }

    // ---- expressions ----------------------------------------------------------

    /// An expression (§A.8.1): a conditional, then the logical implication
    /// `->` and equivalence `<->` of IEEE 1800 (§11.4.7, Table 11-5), the
    /// lowest-precedence operators, which group to the right.
    fn expr(&mut self) {
        self.expr_in(ExprContext::Normal);
    }

    fn expr_in(&mut self, context: ExprContext) {
        match self.assertion_context {
            Some(context) => self.assertion_expr(context),
            None => self.boolean_expr_in(context),
        }
    }

    /// A boolean expression: a conditional, then the logical implication
    /// `->` and equivalence `<->` of IEEE 1800 (§11.4.7, Table 11-5), the
    /// lowest-precedence operators, which group to the right.
    fn boolean_expr(&mut self) {
        self.boolean_expr_in(ExprContext::Normal);
    }

    fn boolean_expr_in(&mut self, context: ExprContext) {
        if !self.enter() {
            self.error("expression nested too deeply");
            return;
        }
        self.flush_trivia();
        let start = self.events.len();
        self.cond_expr(context);
        if self.is_sv() && self.at_any(&[ARROW, EQUIV]) {
            self.open_before(start, BINARY_EXPR);
            self.bump();
            self.operand_attributes();
            self.boolean_expr_in(context.right_operand());
            self.complete(start);
        }
        // An implication or conditional can itself be the first term,
        // as in `if (a ? b : c &&& d)`.
        if context == ExprContext::IfPredicate && self.at(AND3) {
            self.open_before(start, COND_PREDICATE);
            self.guard_terms();
            self.complete(start);
        }
        self.leave();
    }

    /// A binary chain, then a conditional (§A.8.1, §5.1.13): an expression
    /// without the implication operators.
    fn cond_expr(&mut self, context: ExprContext) {
        if !self.enter() {
            self.error("expression nested too deeply");
            return;
        }
        let mark = self.start(EXPR);
        self.flush_trivia();
        let first = self.events.len();
        self.expr_bp(0);
        // The terms of a conditional predicate (§12.4): `a &&& b ? x : y`
        // and the header of an `if`.
        if matches!(context, ExprContext::Normal | ExprContext::IfPredicate)
            && self.is_sv()
            && self.at(AND3)
            && (context == ExprContext::IfPredicate || self.predicate_before_question())
        {
            if matches!(self.events.get(first), Some(Event::Start(MATCHES_EXPR))) {
                // Attach the guards to the match only when it is the whole term.
                self.events.pop(); // finish of MATCHES_EXPR
            } else {
                self.wrap_literal(first);
                self.open_before(first, COND_PREDICATE);
            }
            self.guard_terms();
            self.complete(first);
        }
        if context != ExprContext::PredicateTerm && self.at(QUESTION) {
            self.retype(mark, CONDITIONAL_EXPR);
            self.bump();
            self.operand_attributes();
            self.expr();
            self.expect(COLON);
            // Right-associative (§5.1.13): the false branch is itself an
            // expression, so `a ? b : c ? d : e` nests to the right. It
            // stops before `->`, which binds looser than `?:`.
            self.cond_expr(context.right_operand());
        }
        self.complete(mark);
        self.leave();
    }

    /// Whether a `?` follows at this nesting before the expression ends:
    /// what `&&&` joins is then the predicate of a conditional operator.
    fn predicate_before_question(&self) -> bool {
        let mut depth = 0usize;
        for token in &self.tokens[self.pos..] {
            match token.kind {
                QUESTION if depth == 0 => return true,
                LPAREN | LBRACKET | LBRACE => depth += 1,
                RPAREN | RBRACKET | RBRACE => match depth.checked_sub(1) {
                    Some(inner) => depth = inner,
                    None => return false,
                },
                SEMI | EOF => return false,
                COMMA | COLON if depth == 0 => return false,
                _ => {}
            }
        }
        false
    }

    /// The binary operators above `min_bp`, left-associative (§5.1).
    fn expr_bp(&mut self, min_bp: u8) {
        self.flush_trivia();
        let lhs_start = self.events.len();
        self.operand();
        while let Some(bp) = self.at_binary() {
            if bp < min_bp {
                break;
            }
            if self.is_sv() && matches!(self.kind(), KW_inside | KW_matches) {
                self.keyword_binary(lhs_start, self.kind());
            } else {
                self.events.insert(lhs_start, Event::Start(BINARY_EXPR));
                self.bump();
                self.operand_attributes();
                self.expr_bp(bp + 1);
                self.events.push(Event::Finish);
            }
        }
    }

    /// The right side of `inside` and `matches` (§A.8.1, §11.4.13, §12.6.3):
    /// a list in braces, or a pattern. The enclosing predicate reads its guards.
    fn keyword_binary(&mut self, lhs_start: usize, kind: SyntaxKind) {
        if kind == KW_matches {
            self.wrap_literal(lhs_start);
        }
        self.events.insert(
            lhs_start,
            Event::Start(if kind == KW_inside {
                INSIDE_EXPR
            } else {
                MATCHES_EXPR
            }),
        );
        self.bump();
        if kind == KW_inside {
            self.expect(LBRACE);
            loop {
                self.case_inside_expr();
                if !self.eat(COMMA) {
                    break;
                }
            }
            self.expect(RBRACE);
        } else {
            self.pattern();
        }
        self.events.push(Event::Finish);
    }

    /// Give a token-only expression a node where a typed operand or pattern
    /// is read as a SyntaxNode. Compound expressions already have one.
    fn wrap_literal(&mut self, start: Mark) {
        if matches!(&self.events[start..], [Event::Token(..)]) {
            self.open_before(start, EXPR);
            self.complete(start);
        }
    }

    /// A unary operator with its operand, or a primary (§5.1.1). An
    /// attribute instance may stand between a unary operator and its
    /// operand; the binary operator and the `?` of a conditional read
    /// theirs where they stand. Before any other operand `primary` reports
    /// one.
    fn operand(&mut self) {
        if self.at_unary() {
            // A chain of unary operators recurses here without passing
            // through `expr()`, so it carries its own guard.
            if !self.enter() {
                self.error("expression nested too deeply");
                return;
            }
            let mark = self.start(UNARY_EXPR);
            let increment = self.at_any(&[PLUS2, DASH2]).then(|| self.range());
            self.bump();
            self.operand_attributes();
            let operand = self.events.len();
            self.operand();
            if let Some(operator) = increment {
                self.check_write_target(operand, operator);
            }
            self.complete(mark);
            self.leave();
        } else {
            let start = self.events.len();
            self.primary_with_suffixes(start);
            if self.is_sv() && self.at_any(&[PLUS2, DASH2]) {
                self.check_write_target(start, self.range());
                self.open_before(start, POSTFIX_EXPR);
                self.bump();
                self.complete(start);
            }
        }
    }

    /// A primary, including the methods and selects after a parenthesized
    /// expression or cast (IEEE 1800-2017 A.8.1).
    fn primary_with_suffixes(&mut self, start: Mark) {
        self.primary();
        if self.is_sv() {
            self.cast_from(start);
            if self.at(DOT) {
                if let Some(open) = self.opened_at(start, CAST_EXPR) {
                    self.primary_suffixes(open);
                }
            }
        }
    }

    /// The primaries of §A.8.1, and those IEEE 1800 adds.
    fn primary(&mut self) {
        if self.is_sv() && self.sv_primary() {
            return;
        }
        match self.kind() {
            INT_NUMBER | REAL_NUMBER | BASE | BASED_DIGITS | UNBASED => self.number(),
            STRING => self.bump(),
            SYSTEM_IDENT => self.system_call(),
            DOLLAR if self.is_sv() => self.bump(),
            IDENT | ESCAPED_IDENT => self.path_or_call(),
            MACRO_CALL => {
                let mark = self.start(MACRO_ITEM);
                self.bump();
                if self.at_paren_expr() {
                    self.macro_args();
                }
                self.complete(mark);
            }
            LBRACE => self.concat(ConcatContext::Primary),
            // `expression` takes an attribute instance only after an
            // operator (A.8.3).
            LPAREN if self.at_attribute() && !self.at_end_of_description() => {
                self.error(
                    "an attribute instance may stand before an operand only after a unary \
                     operator, a binary operator or the `?` of a conditional",
                );
                self.attributes();
                self.operand();
            }
            LPAREN if self.at_paren_expr() => {
                self.paren_primary();
            }
            _ => {
                self.error(format!("expected an expression, found {}", self.found()));
                self.skip_unexpected();
            }
        }
    }

    /// Consumes an unexpected token into an `ERROR` node, so the parser
    /// always advances; a token that ends a construct is left in place.
    fn skip_unexpected(&mut self) {
        if self.at(EOF)
            || self.at_stmt_boundary()
            || self.at_any(&[RPAREN, RBRACKET, RBRACE, COMMA, COLON, QUESTION])
        {
            return;
        }
        let mark = self.start(ERROR);
        self.bump();
        self.complete(mark);
    }

    /// The index in `events` of the node of `kind` that a primary opened at
    /// or after `start`, past the white space it flushed there; `None` when
    /// the primary opened another node, or none.
    fn opened_at(&self, start: usize, kind: SyntaxKind) -> Option<usize> {
        let index = start
            + self.events[start..]
                .iter()
                .take_while(|event| matches!(event, Event::Token(..)))
                .count();
        matches!(self.events.get(index), Some(Event::Start(opened)) if *opened == kind)
            .then_some(index)
    }

    /// Reads a primary in parentheses and returns whether a member followed
    /// its value (A.8.2). A statement that starts with parentheses can be a
    /// subroutine call only when it has such a member.
    fn paren_primary(&mut self) -> bool {
        let mark = self.start(PAREN_EXPR);
        self.bump();
        self.flush_trivia();
        let inner = self.events.len();
        self.expr();
        let mut value_receiver = matches!(
            self.events.get(inner),
            Some(Event::Start(EXPR | CONDITIONAL_EXPR | BINARY_EXPR))
        );
        if self.assertion_context.is_some() && self.at(COMMA) {
            // The match items mean the parentheses hold a sequence.
            self.sequence_match_items();
            value_receiver = false;
        } else if self.at(COLON) {
            // A min:typ:max primary (A.8.4) can be a receiver when all
            // three arms are expressions, rather than assertion sequences.
            self.open_before(inner, MIN_TYP_MAX);
            for _ in 0..2 {
                self.expect(COLON);
                self.flush_trivia();
                let arm = self.events.len();
                self.expr();
                value_receiver &= matches!(
                    self.events.get(arm),
                    Some(Event::Start(EXPR | CONDITIONAL_EXPR | BINARY_EXPR))
                );
            }
            self.complete(inner);
        } else if self.is_sv() && (self.at(EQ) || is_compound_assignment(self.kind())) {
            // `(lvalue = expression)`: an assignment within an
            // expression, in parentheses (§11.3.6).
            self.wrap_lvalue(inner);
            self.open_before(inner, BLOCKING_ASSIGN);
            self.bump();
            self.expr();
            self.complete(inner);
            value_receiver = false;
        }
        let closed = self.expect(RPAREN);
        self.complete(mark);
        if self.is_sv() && value_receiver && closed && self.at(DOT) {
            self.primary_suffixes(mark);
            return true;
        }
        false
    }

    /// A number: a decimal or real literal, or a based number with its
    /// size (§2.5).
    fn number(&mut self) {
        let mark = self.start(NUMBER);
        if self.at(INT_NUMBER) && self.nth(1) == BASE {
            let size = self.start(NUMBER_SIZE);
            self.bump();
            self.complete(size);
            self.based_value();
        } else if self.at(BASE) {
            self.based_value();
        } else {
            self.bump();
            if self.is_sv() {
                self.opt_time_unit();
            }
        }
        self.complete(mark);
    }

    /// The base and digits of a based number, whose digits may stand
    /// apart from the base (§2.5.1).
    fn based_value(&mut self) {
        self.bump(); // the base
        if self.at(BASED_DIGITS) {
            let value = self.start(NUMBER_VALUE);
            self.bump();
            self.complete(value);
        } else {
            self.error("expected the digits of a based number");
        }
    }

    /// `$name(args)`: a system function call (§A.8.1).
    fn system_call(&mut self) {
        self.path_from(PathStart::SystemExpr, false);
    }

    /// A hierarchical identifier with selects, or a call of it (§4.3,
    /// §10.2); in IEEE 1800 with the scope operator `::` (§6.20.2) and the
    /// `with` clause of a call (§7.12.2). In an expression an attribute
    /// instance may stand between the name and the argument list of a call,
    /// `f (* k *) (b)` (IEEE 1800 §A.8.2).
    fn path_or_call(&mut self) {
        self.path_from(PathStart::Name, true);
    }

    /// A hierarchical identifier with selects, or a call of it. An attribute
    /// instance before the argument list is read when `attribute` is set.
    /// In IEEE 1800 a member, a method call or a select may follow the
    /// argument list of the call; `primary_suffixes` reads them.
    fn path_from(&mut self, path_start: PathStart, attribute: bool) {
        let call = self.start(CALL);
        let mark = self.start(PATH_EXPR);
        let constructs = self.path_segments(path_start != PathStart::Name);
        self.complete(mark);
        if attribute {
            self.attributes_before_args();
        }
        let mut called = false;
        let mut closed = true;
        if self.at_paren_expr() {
            closed = self.call_args(path_start == PathStart::SystemExpr);
            called = true;
        }
        if self.is_sv() && self.call_with_clause() {
            called = true;
        }
        if called {
            self.complete(call);
            // A suffix is read after a list that closed: the `[` an argument
            // left open is not a select of the result.
            if self.is_sv() && closed {
                if constructs && (self.at(DOT) || self.at_select()) {
                    self.constructor_suffix_error();
                }
                self.primary_suffixes(call);
            }
        } else {
            self.events.remove(call);
        }
    }

    /// A typed constructor call is a `class_new` (§A.2.4), which is no
    /// `primary` (§A.8.4) and no `method_call_root` (§A.8.2): no member,
    /// method or select follows it. The suffix is still read, so the parser
    /// goes on to the rest of the file.
    fn constructor_suffix_error(&mut self) {
        let what = if self.at(DOT) { "member" } else { "select" };
        self.diagnostics.push(Diagnostic::error(
            self.range(),
            format!(
                "a {what} cannot follow a class `new`: assign the object to a variable and \
                 read the {what} from it"
            ),
        ));
    }

    /// A member, method call or select on a primary (IEEE 1800-2017
    /// A.8.2, A.8.4). A call or an explicitly typed assignment pattern can
    /// take any of these first. After parentheses or a cast the caller
    /// requires a member first. Each suffix wraps the previous expression.
    fn primary_suffixes(&mut self, primary: Mark) {
        // Each suffix closes as it is read, and the nodes are opened before
        // the primary once, the first suffix read the innermost: inserting a
        // start before the primary for each suffix would move the events of
        // the chain once per suffix.
        let mut kinds = Vec::new();
        while self.at(DOT) || self.at_select() {
            let member = self.at(DOT);
            kinds.push(if member { MEMBER_EXPR } else { SELECT_EXPR });
            let closed = if member {
                self.member_suffix()
            } else {
                self.select();
                true
            };
            self.complete(primary);
            if !closed {
                break;
            }
        }
        let starts = kinds.iter().rev().map(|kind| Event::Start(*kind));
        self.events.splice(primary..primary, starts);
    }

    /// `.name`, with the argument list of a method call and its `with`
    /// clause, after a primary: the member itself, or the method
    /// called on that result. Returns whether the argument list, when there
    /// is one, closed on its `)`.
    fn member_suffix(&mut self) -> bool {
        self.bump(); // the `.`
        self.path_name(is_array_method_keyword(self.kind()));
        self.attributes_before_args();
        let mut closed = true;
        if self.at_paren_expr() {
            closed = self.call_args(false);
        }
        if closed {
            self.call_with_clause();
        }
        closed
    }

    /// An attribute instance that stands between the name of a call and its
    /// argument list, `f (* k *) (b)` (IEEE 1800 §A.8.2).
    fn attributes_before_args(&mut self) {
        if self.at_attribute() && self.tokens[self.index_after_attributes()].kind == LPAREN {
            self.attributes();
        }
    }

    /// One path segment. Its context admits a few special names in
    /// addition to ordinary and escaped identifiers.
    fn path_name(&mut self, special: bool) {
        let part = self.start(PATH_NAME);
        if special || self.at_any(&[IDENT, ESCAPED_IDENT]) {
            self.bump();
        } else {
            self.error("expected a name");
        }
        self.complete(part);
    }

    /// The segments and selects of a path, up to its optional call arguments.
    /// In IEEE 1800 a select before a `.` is read as the slice a method is
    /// called on: a `method_call` takes a `primary` as its root (A.8.2) and
    /// the `select` of a `primary` ends in a part-select range (A.8.4). In
    /// Verilog-2005 a `.` continues a hierarchy alone, whose names but the
    /// last take one index (IEEE 1364-2005 A.9.3): a part-select is
    /// reported at its `[` and kept in the tree.
    ///
    /// Returns whether the path ends in the `new` of a constructor, `C::new`
    /// or `super.new`.
    fn path_segments(&mut self, system: bool) -> bool {
        let mut special = system
            || self.at_any(&[KW_this, KW_super])
            || (self.is_sv() && self.at(KW_local) && self.nth(1) == COLON2);
        loop {
            let segment = self.kind();
            self.path_name(special);
            let mut part_select = None;
            while self.at_select() {
                let bracket = (!self.is_sv()).then(|| self.range());
                let start = self.events.len();
                self.select();
                if part_select.is_none() && bracket.is_some_and(|_| self.is_part_select(start)) {
                    part_select = bracket;
                }
            }
            if self.is_sv()
                && self.at(HASH)
                && self.nth(1) == LPAREN
                && matches!(self.tokens[self.after_parens(self.ahead(1))].kind, COLON2)
            {
                // `C #(T) :: member`: a class scope with its parameter
                // values (§8.25.2).
                self.param_value_assignment();
            }
            let dot = self.eat(DOT);
            if !dot && !(self.is_sv() && self.eat(COLON2)) {
                break;
            }
            if let Some(bracket) = part_select {
                self.error_at(
                    bracket,
                    "read as Verilog-2005, a select before a `.` in a name takes one index, not a \
                     part-select",
                );
            }
            // A built-in array method follows a dot (§7.12). The
            // constructor also has a keyword name in super.new and C::new.
            if self.is_sv()
                && ((dot && is_array_method_keyword(self.kind()))
                    || (self.at(KW_new) && (!dot || segment == KW_super)))
            {
                let constructs = self.at(KW_new);
                self.path_name(true);
                return constructs;
            }
            special = (dot && segment == KW_this && self.at(KW_super))
                || (!dot && segment == KW_local && self.at_any(&[KW_this, KW_super]));
        }
        false
    }

    /// `{a, b}` or `{n{a}}`: a concatenation or a replication (§5.1.10,
    /// §5.1.11), or a streaming concatenation of IEEE 1800 (§11.4.14). In
    /// a primary (IEEE 1800 Annex A.8.4) one select may follow the closing
    /// brace. A replication's inner operand list ends at its own brace.
    fn concat(&mut self, context: ConcatContext) {
        if self.is_sv() && self.at_stream_concat() {
            self.stream_concat();
            return;
        }
        // The replication branch below recurses without passing through
        // `expr()` (which returns having consumed nothing at its limit), so
        // a concatenation carries its own guard.
        if !self.enter() {
            self.error("expression nested too deeply");
            return;
        }
        let mark = self.start(CONCAT);
        self.expect(LBRACE);
        if self.is_sv() && self.at(RBRACE) {
            // The empty concatenation `{}` of IEEE 1800, the empty queue or
            // the empty string (§5.11).
            self.bump();
            self.complete(mark);
            self.leave();
            return;
        }
        self.expr();
        if self.at(LBRACE) {
            self.retype(mark, REPLICATION);
            self.concat(ConcatContext::Bare);
        } else {
            while self.eat(COMMA) {
                self.expr();
            }
        }
        let closed = self.expect(RBRACE);
        // A select of the concatenation: `{b, c}[9:6]`, `{2{b}}[6:3]` (IEEE
        // 1800 Annex A.8.1, A.8.4; §11.4.12). The production takes one, and a
        // second is a syntax error at its bracket.
        if closed && context == ConcatContext::Primary && self.at_concat_select() {
            self.select();
            if self.at_concat_select() {
                self.error("a second select after a concatenation or a replication");
            }
        }
        self.complete(mark);
        self.leave();
    }

    /// Whether a select opens here: a `[` that is not the repetition of a
    /// sequence expression (§A.2.10, §16.9).
    fn at_select(&self) -> bool {
        self.at(LBRACKET) && !(self.assertion_context.is_some() && self.at_sequence_repeat())
    }

    /// Whether a select of a concatenation follows (§A.8.1, A.8.4).
    fn at_concat_select(&self) -> bool {
        self.is_sv() && self.at_select()
    }

    /// The `( args )` of a call; an empty argument is allowed where the
    /// grammar permits one. Returns whether the list closed on its `)`.
    fn call_args(&mut self, system: bool) -> bool {
        let enclosing = core::mem::replace(&mut self.in_return_or_call_args, true);
        let mark = self.start(ARG_LIST);
        self.expect(LPAREN);
        let empty = system || self.is_sv();
        let mut first = true;
        while !self.at_any(&[RPAREN, EOF]) {
            let arg = self.start(ARG);
            self.operand_attributes();
            let system_operand = system && first;
            first = false;
            if empty && self.at(COMMA) {
                self.complete(arg);
                self.bump();
                continue;
            }
            if self.is_sv() && self.call_argument(system_operand) {
                self.complete(arg);
                if !self.eat(COMMA) {
                    break;
                }
                continue;
            }
            self.expr();
            self.complete(arg);
            if !self.eat(COMMA) {
                break;
            }
        }
        let closed = self.expect(RPAREN);
        self.complete(mark);
        self.in_return_or_call_args = enclosing;
        closed
    }

    /// `expr` or `min:typ:max` (§7.12).
    fn mintypmax(&mut self) {
        self.flush_trivia();
        let start = self.events.len();
        self.expr();
        if self.at(COLON) {
            self.open_before(start, MIN_TYP_MAX);
            self.bump();
            self.expr();
            self.expect(COLON);
            self.expr();
            self.complete(start);
        }
    }

    /// Opens a node of `kind` before events already emitted, without
    /// closing it; `complete` closes it later.
    fn open_before(&mut self, start: usize, kind: SyntaxKind) {
        self.events.insert(start, Event::Start(kind));
    }
}
