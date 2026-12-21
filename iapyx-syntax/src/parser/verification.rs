//! The productions of the verification half of IEEE 1800: program blocks
//! (§24), classes (§8), constraints and randomization (§18), assertions,
//! properties and sequences (§16), clocking blocks (§14), checkers (§17),
//! covergroups (§19) and the direct programming interface (§35).
//!
//! Like [`super::sv`], every function here is reached from the shared
//! productions in the parent module, at the place a construct may appear.
//! What a construct means is the work of later stages: this file reads each
//! production into a node of its own kind.
//!
//! A property or sequence expression is read by layers over the boolean
//! expression: the sequence operators (`##`, `throughout`, `within`,
//! `intersect`, `and`, `or`) bind tighter than the property operators
//! (`|->`, `|=>`, the `until` family, `implies`, `iff`). Prefix operators
//! may open a property operand. In particular, `not` binds tighter than
//! `and` and `or` (§16.12). While one is being read the parser
//! preserves the assertion grammar inside parentheses: sequences admit
//! sequence operators, and properties also admit property operators. A
//! `[` after an operand may open a repetition rather than a select.

use alloc::format;

use crate::green::Event;
use crate::syntax_kind::SyntaxKind::{self, *};

use super::{is_compound_assignment, AssertionContext, ExprContext, GenerateContext, Parser};

impl<'s> Parser<'s> {
    // ---- program blocks ------------------------------------------------------

    /// `program name [ ( ports ) ] ; { item } endprogram [: name]` (§A.1.4,
    /// §24.3), laid out like a module.
    pub(super) fn program_decl(&mut self) {
        self.description(PROGRAM_DECL, KW_endprogram);
    }

    /// `extern program name [ ( ports ) ] ;` (§A.1.2, §24.3): the header
    /// of a program declared elsewhere, ended by its semicolon. The
    /// definition that follows is a node of its own.
    pub(super) fn extern_program_decl(&mut self) {
        let mark = self.start(PROGRAM_DECL);
        self.attributes();
        self.bump(); // extern
        self.bump(); // program
        let header = self.start(MODULE_HEADER);
        self.attributes();
        self.opt_lifetime();
        self.name();
        self.opt_import_decls();
        if self.at(HASH) {
            self.param_list_paren();
        }
        if self.at(LPAREN) {
            self.port_list();
        }
        self.expect(SEMI);
        self.complete(header);
        self.complete(mark);
    }

    // ---- classes -------------------------------------------------------------

    /// `class_declaration` (§A.1.2, §8.1): `[virtual] class [lifetime] name
    /// [#( parameters )] [extends class_type [ ( arguments )]]
    /// [implements class_type {, class_type}] ; { class_item } endclass
    /// [: name]`, and an `interface class` (§8.26), whose `extends` clause
    /// may name several.
    pub(super) fn class_decl(&mut self) {
        let mark = self.start(CLASS_DECL);
        self.attributes();
        if !self.enter_nest() {
            self.complete(mark);
            return;
        }
        if self.eat(KW_interface) {
            self.expect(KW_class);
        } else {
            self.eat(KW_virtual);
            self.expect(KW_class);
            self.opt_lifetime();
        }
        self.name();
        if self.at(HASH) {
            self.param_list_paren();
        }
        if self.eat(KW_extends) {
            self.class_type_list();
            // The constructor arguments a base class takes, as the
            // references read them: `class C extends B (5);`.
            if self.at_paren_expr() {
                self.call_args(false);
            }
        }
        if self.eat(KW_implements) {
            self.class_type_list();
        }
        self.expect(SEMI);
        while !self.at_any(&[KW_endclass, EOF]) {
            let before = self.raw();
            self.begin_item();
            let item = self.start(CLASS_ITEM);
            self.attributes();
            self.class_item();
            self.complete(item);
            self.report_unread_token("class item");
            self.recover_items();
            if self.raw() == before {
                let error = self.start(ERROR);
                self.bump();
                self.complete(error);
            }
        }
        self.expect(KW_endclass);
        self.end_label();
        self.leave_nest();
        self.complete(mark);
    }

    /// `{ class_type {, class_type} }`: the `extends` and `implements`
    /// clauses of a class (§A.1.2).
    fn class_type_list(&mut self) {
        loop {
            self.class_type();
            if !self.eat(COMMA) {
                break;
            }
        }
    }

    /// `[package_scope | class_scope] name [#( values )]` (§A.2.2.1
    /// `class_type`).
    pub(super) fn class_type(&mut self) {
        let mark = self.start(CLASS_TYPE);
        self.class_type_name();
        if self.at(HASH) && self.nth(1) == LPAREN {
            self.param_value_assignment();
        }
        self.complete(mark);
    }

    /// The scoped name of a class type, including parameter values on
    /// qualifying segments: `pkg::C`, `outer#(T)::inner`, `$unit::C`.
    pub(super) fn class_type_name(&mut self) {
        let path = self.start(PATH_EXPR);
        self.scope_name();
        loop {
            if self.at(HASH)
                && self.nth(1) == LPAREN
                && self.nth(self.after_balanced_parens(1)) == COLON2
            {
                self.param_value_assignment();
            }
            if !self.eat(COLON2) {
                break;
            }
            let part = self.start(PATH_NAME);
            self.name();
            self.complete(part);
        }
        self.complete(path);
    }

    /// One `class_item` (§A.1.2): a property, a method, a constraint, a
    /// nested class, a covergroup, a parameter, a typedef or an import.
    fn class_item(&mut self) {
        match self.kind() {
            SEMI => self.bump(),
            KW_typedef => self.typedef_decl(),
            KW_parameter | KW_localparam => self.param_decl(),
            KW_import => self.import_decl(),
            KW_export => self.export_decl(),
            KW_covergroup => self.covergroup_decl(),
            KW_function | KW_task => {
                let method = self.start(CLASS_METHOD);
                self.method_decl(false);
                self.complete(method);
            }
            _ if self.at_constraint_decl() => self.constraint_decl(),
            KW_class => self.class_decl(),
            KW_interface if self.nth(1) == KW_class => self.class_decl(),
            KW_virtual
                if self.nth(1) == KW_class
                    || (self.nth(1) == KW_interface && self.nth(2) == KW_class) =>
            {
                self.class_decl()
            }
            KW_extern | KW_pure | KW_static | KW_protected | KW_local | KW_virtual | KW_rand
            | KW_randc => {
                let qualifiers = self.start(CLASS_METHOD);
                let mut prototype = false;
                while self.at_any(&[
                    KW_extern,
                    KW_pure,
                    KW_static,
                    KW_protected,
                    KW_local,
                    KW_virtual,
                    KW_rand,
                    KW_randc,
                ]) && !self.at_virtual_interface_type()
                {
                    prototype |= self.at_any(&[KW_extern, KW_pure]);
                    self.bump();
                }
                if self.at_any(&[KW_function, KW_task]) {
                    self.method_decl(prototype);
                    self.complete(qualifiers);
                } else {
                    // A property with its qualifiers: `local int a;`,
                    // `static rand int b;`. The node is the declaration's.
                    self.retype(qualifiers, VAR_DECL);
                    self.sv_data_declaration_body(true);
                    self.expect(SEMI);
                    self.complete(qualifiers);
                }
            }
            _ => self.item_content(),
        }
    }

    /// Whether a `virtual` here opens the type of a virtual interface,
    /// `virtual interface bus vif;` or `virtual bus.rd vif;` (§25.9), and is
    /// not the qualifier of a method or a class.
    fn at_virtual_interface_type(&self) -> bool {
        // Let the interface-name parser diagnose a system identifier here.
        // Consuming `virtual` as a qualifier would accept `$unit::bus vif`.
        self.at(KW_virtual)
            && matches!(
                self.nth(1),
                KW_interface | IDENT | ESCAPED_IDENT | SYSTEM_IDENT
            )
    }

    /// A method (§A.1.2 `class_method`, §8.24): a function or a task with
    /// its body, or a prototype that ends at the `;` of its header when
    /// `prototype` is set (an `extern` or `pure virtual` method).
    /// The name may be scoped, `C::m` for a method declared
    /// outside its class, and a constructor is `function new`.
    fn method_decl(&mut self, prototype: bool) {
        if self.at(KW_function) {
            self.function_decl_mode(prototype);
        } else {
            self.task_decl_mode(prototype);
        }
    }

    // ---- constraints and randomization -----------------------------------------

    /// Whether a constraint declaration or prototype opens here: any of
    /// `static`, `pure` and `extern`, then `constraint` (§18.5.1,
    /// §18.5.2, §18.5.11). The qualifiers belong to its node.
    pub(super) fn at_constraint_decl(&self) -> bool {
        let mut n = 0;
        while matches!(self.nth(n), KW_static | KW_pure | KW_extern) {
            n += 1;
        }
        self.nth(n) == KW_constraint
    }

    /// `constraint_declaration` (§A.1.2, §18.5.1): `[static] constraint
    /// [class_scope ::] name { ... }`, or a prototype
    /// `[pure | extern] [static] constraint name ;`.
    pub(super) fn constraint_decl(&mut self) {
        let mark = self.start(CONSTRAINT_DECL);
        let prototype = self.eat(KW_pure) || self.eat(KW_extern);
        self.eat(KW_static);
        while self.at_any(&[KW_static, KW_pure, KW_extern]) {
            self.error("expected `constraint` after its qualifiers");
            self.bump();
        }
        self.expect(KW_constraint);
        let scoped =
            (self.at_any(&[IDENT, ESCAPED_IDENT]) || self.at_unit_scope()) && self.nth(1) == COLON2;
        if scoped {
            if prototype {
                self.error("expected an unqualified constraint prototype name");
            }
            self.scoped_name();
        } else {
            self.name();
        }
        if self.at(LBRACE) {
            if prototype {
                self.error("expected `;` after the constraint prototype");
            }
            self.constraint_block();
        } else {
            if scoped {
                self.error("expected a block for the out-of-class constraint");
            }
            self.expect(SEMI);
        }
        self.complete(mark);
    }

    /// `{ { constraint_expression } }` (§A.2.4 `constraint_block`), the
    /// body of a constraint and of a `with` clause (§18.7).
    pub(super) fn constraint_block(&mut self) {
        let mark = self.start(CONSTRAINT_BLOCK);
        self.expect(LBRACE);
        while !self.at_any(&[RBRACE, EOF]) {
            let before = self.raw();
            self.begin_item();
            self.constraint_item();
            if self.raw() == before {
                break;
            }
        }
        self.expect(RBRACE);
        self.complete(mark);
    }

    fn constraint_item(&mut self) {
        if !self.enter() {
            self.error("constraints nested too deeply");
            return;
        }
        let item = self.start(CONSTRAINT_ITEM);
        self.constraint_expression();
        self.complete(item);
        self.leave();
    }

    /// One `constraint_expression` (§A.2.4, §18.5): an expression, with an
    /// optional `dist` list, an implication into a constraint set, a
    /// `solve ... before`, an `if`, a `foreach`, a `unique` or `disable
    /// soft`.
    fn constraint_expression(&mut self) {
        match self.kind() {
            KW_solve => {
                let solve = self.start(SOLVE_BEFORE);
                self.bump();
                self.constraint_variables();
                self.expect(KW_before);
                self.constraint_variables();
                self.expect(SEMI);
                self.complete(solve);
            }
            KW_unique => {
                self.bump();
                self.expect(LBRACE);
                loop {
                    self.value_range_or_expr();
                    if !self.eat(COMMA) {
                        break;
                    }
                }
                self.expect(RBRACE);
                self.expect(SEMI);
            }
            KW_disable if self.nth(1) == KW_soft => {
                self.bump();
                self.bump();
                self.lvalue();
                self.expect(SEMI);
            }
            KW_if => {
                let conditional = self.start(PROPERTY_IF);
                self.bump();
                if self.constraint_condition() {
                    self.constraint_set();
                    if self.eat(KW_else) {
                        self.constraint_set();
                    }
                }
                self.complete(conditional);
            }
            KW_foreach => {
                let conditional = self.start(PROPERTY_IF);
                self.foreach_header();
                self.constraint_set();
                self.complete(conditional);
            }
            _ => {
                self.eat(KW_soft);
                // `->` here introduces a constraint set, not an operand.
                self.constraint_head_in(false);
                if self.eat(ARROW) {
                    self.constraint_set();
                } else {
                    self.expect(SEMI);
                }
            }
        }
    }

    /// A `constraint_set` (§A.2.4): one constraint, or a block of them.
    fn constraint_set(&mut self) {
        if self.at(LBRACE) {
            let block = self.start(CONSTRAINT_BLOCK);
            self.bump();
            while !self.at_any(&[RBRACE, EOF]) {
                let before = self.raw();
                self.begin_item();
                self.constraint_item();
                if self.raw() == before {
                    break;
                }
            }
            self.expect(RBRACE);
            self.complete(block);
        } else {
            self.constraint_item();
        }
    }

    /// The `solve` and `before` variable lists: names separated by blanks
    /// or commas, as tools read them.
    fn constraint_variables(&mut self) {
        loop {
            let var = self.start(LVALUE);
            let path = self.start(PATH_EXPR);
            self.class_handle_prefix();
            if self.at_any(&[IDENT, ESCAPED_IDENT]) {
                self.path_segments(false);
            } else {
                self.error("expected a constraint variable");
            }
            self.complete(path);
            self.complete(var);
            if !self.eat(COMMA) && !self.at_any(&[IDENT, ESCAPED_IDENT, KW_this, KW_super]) {
                break;
            }
        }
    }

    /// The `( expression_or_dist )` of a constraint's `if`; `false` when
    /// the header is malformed.
    fn constraint_condition(&mut self) -> bool {
        self.expect(LPAREN);
        // Inside the parentheses `->` is the logical implication
        // operator (§11.4.7).
        self.constraint_head_in(true);
        self.expect(RPAREN)
    }

    /// `expression_or_dist` below the implication `->` (§A.2.5): a
    /// conditional expression, with an optional `dist` list.
    fn constraint_head(&mut self) {
        self.constraint_head_in(false);
    }

    /// `expression_or_dist` (§A.2.5). The equivalence `<->` is an operator
    /// of the expression (§11.4.7); `->` is one only when `implication` is
    /// set, since after a constraint's head it introduces a constraint set
    /// (§18.5.6).
    fn constraint_head_in(&mut self, implication: bool) {
        self.flush_trivia();
        let start = self.events.len();
        self.cond_expr(ExprContext::Normal);
        if self.is_sv() && (self.at(EQUIV) || (implication && self.at(ARROW))) {
            self.open_before(start, BINARY_EXPR);
            self.bump();
            self.attributes();
            self.boolean_expr();
            self.complete(start);
        }
        self.dist_from(start);
    }

    /// The `dist { dist_item }` after an expression, wrapped with it into a
    /// [`DIST_EXPR`] (§A.2.5, §18.5.4).
    fn dist_from(&mut self, start: usize) {
        if !self.at(KW_dist) {
            return;
        }
        self.open_before(start, DIST_EXPR);
        self.bump();
        self.expect(LBRACE);
        while !self.at_any(&[RBRACE, EOF]) {
            let item = self.start(DIST_ITEM);
            self.value_range_or_expr();
            if self.at(COLON) && matches!(self.nth(1), EQ | SLASH) {
                self.bump();
                self.bump();
                self.expr();
            }
            self.complete(item);
            if !self.eat(COMMA) {
                break;
            }
        }
        self.expect(RBRACE);
        self.complete(start);
    }

    /// A `value_range` (§A.2.5): an expression, or `[low : high]`.
    fn value_range_or_expr(&mut self) {
        if self.at(LBRACKET) && self.nth(1) != RBRACKET {
            self.case_inside_expr();
        } else {
            self.expr();
        }
    }

    /// `randcase expression : statement ... endcase` (§A.6.15, §18.16).
    pub(super) fn randcase_stmt(&mut self) {
        let mark = self.start(RANDCASE_STMT);
        self.bump();
        while !self.at_any(&[KW_endcase, EOF]) && !self.at_end_of_description() {
            let before = self.raw();
            self.begin_item();
            if self.at(KW_default) {
                let default = self.start(CASE_DEFAULT);
                self.bump();
                self.eat(COLON);
                self.statement_or_null();
                self.complete(default);
            } else if self.at_expr_start() {
                let item = self.start(CASE_ITEM);
                self.constraint_head();
                self.expect(COLON);
                self.statement_or_null();
                self.complete(item);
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
        self.expect(KW_endcase);
        self.complete(mark);
    }

    /// `randsequence ( [ name ] ) production { production } endsequence` (§18.17).
    /// The parentheses are written even where no production is named, as
    /// every reference reads them; without them the statement is reported
    /// once and its productions are still read.
    pub(super) fn randsequence_stmt(&mut self) {
        let mark = self.start(RANDSEQUENCE_STMT);
        self.bump();
        if self.at_paren_expr() {
            self.bump();
            if !self.at(RPAREN) {
                self.name();
            }
            self.expect(RPAREN);
        } else {
            self.expect(LPAREN);
        }
        if self.at_any(&[KW_endsequence, EOF]) {
            self.error(format!("expected a production, found {}", self.found()));
        }
        self.production += 1;
        while !self.at_any(&[KW_endsequence, EOF]) {
            let before = self.raw();
            self.begin_item();
            self.production_decl();
            if self.raw() == before {
                let error = self.start(ERROR);
                self.bump();
                self.complete(error);
            }
        }
        self.production -= 1;
        self.expect(KW_endsequence);
        self.complete(mark);
    }

    /// One `production` (§18.17): `[ data_type ] name : item ;`.
    fn production_decl(&mut self) {
        let mark = self.start(PRODUCTION);
        // The type a production returns: `int add(int y) : ...`, `void f`.
        if (self.sv_at_data_type() || self.at(KW_void))
            && matches!(self.nth(1), IDENT | ESCAPED_IDENT)
        {
            let data_type = self.start(DATA_TYPE);
            if self.at(KW_void) {
                self.bump();
            } else {
                self.sv_data_type();
            }
            self.complete(data_type);
        }
        self.name();
        if self.at_paren_expr() {
            // The arguments a production takes: `void add(int y) : ...`.
            self.tf_header_ports();
        }
        self.expect(COLON);
        self.production_item();
        self.expect(SEMI);
        self.complete(mark);
    }

    /// One `production_item` (§18.17): `rand join [( weight )] item`, a
    /// `{ statements }` block, or a sequence of items and alternatives.
    fn production_item(&mut self) {
        let mark = self.start(PRODUCTION_ITEM);
        if self.at(KW_rand) && self.nth(1) == KW_join {
            self.bump();
            self.bump();
            if self.at_paren_expr() {
                self.paren_expr();
            }
        }
        if self.at(LBRACE) {
            self.bump();
            while !self.at_any(&[RBRACE, EOF]) {
                let before = self.raw();
                self.begin_item();
                self.statement();
                self.recover_stmts();
                if self.raw() == before {
                    let error = self.start(ERROR);
                    self.bump();
                    self.complete(error);
                }
            }
            self.expect(RBRACE);
        }
        // Productions may follow the block: `{ ... } fourth ;`.
        if !self.at_any(&[SEMI, RBRACE, KW_else, EOF]) {
            self.production_sequence();
        }
        self.complete(mark);
    }

    /// Items until the `;` of the production, each an alternative of the
    /// previous one when a `|` stands between them.
    fn production_sequence(&mut self) {
        while !self.at_any(&[SEMI, RBRACE, KW_else, EOF]) && !self.at_end_of_description() {
            let before = self.raw();
            if self.kind().is_block_start() {
                // The statements of a production stand in braces (§18.17
                // `rs_code_block`). A block in their place is reported
                // once and skipped whole, so the productions after it are
                // read.
                self.error(format!(
                    "expected a production item, found {}",
                    self.found()
                ));
                self.skip_statement_block();
                break;
            }
            self.production_alternative();
            if self.raw() == before {
                break;
            }
        }
    }

    /// Skips a block of statements, `begin ... end` or `fork ... join ...`
    /// and the blocks inside it, inside an `ERROR` node: up to the keyword
    /// that closes it and the name after that keyword, or up to the
    /// `endsequence` that closes the statement.
    fn skip_statement_block(&mut self) {
        let mark = self.start(ERROR);
        self.bump(); // begin or fork
        let mut blocks = 1usize;
        let mut sequences = 0usize;
        while blocks > 0 && !self.at(EOF) {
            match self.kind() {
                KW_endsequence if sequences == 0 => break,
                KW_endsequence => sequences -= 1,
                KW_randsequence => sequences += 1,
                // The nested production's "rand join" and statement blocks
                // belong to that sequence.
                _ if sequences > 0 => {}
                KW_disable | KW_wait if self.nth(1) == KW_fork => self.bump(),
                kind if kind.is_block_start() => blocks += 1,
                kind if kind.is_block_end() => blocks -= 1,
                _ => {}
            }
            self.bump();
        }
        if self.at(COLON) && matches!(self.nth(1), IDENT | ESCAPED_IDENT) {
            self.bump();
            self.bump();
        }
        self.complete(mark);
    }

    fn production_alternative(&mut self) {
        loop {
            self.production_one();
            // The weight of an alternative: `first := 1`. It ends before
            // the `|` of the next alternative.
            if self.at(COLON) && matches!(self.nth(1), EQ | SLASH) {
                self.bump();
                self.bump();
                self.expr_bp(7);
            }
            if !self.eat(PIPE) {
                break;
            }
        }
    }

    /// One `prod_item` or procedural production (§18.17): a production
    /// called by name, a function call, an `if`, a `case` or a loop.
    fn production_one(&mut self) {
        if !self.enter() {
            self.error("expression nested too deeply");
            return;
        }
        self.production_one_inner();
        self.leave();
    }

    fn production_one_inner(&mut self) {
        match self.kind() {
            KW_if => self.production_if(),
            KW_case | KW_casez | KW_casex => self.production_case(),
            KW_repeat | KW_while => {
                let kind = if self.at(KW_repeat) {
                    REPEAT_STMT
                } else {
                    WHILE_STMT
                };
                let mark = self.start(kind);
                self.bump();
                self.paren_expr();
                self.production_sequence();
                self.complete(mark);
            }
            KW_do => {
                let mark = self.start(DO_WHILE_STMT);
                self.bump();
                self.production_sequence();
                self.expect(KW_while);
                self.paren_expr();
                self.complete(mark);
            }
            KW_foreach => {
                let mark = self.start(FOREACH_STMT);
                self.foreach_header();
                self.production_sequence();
                self.complete(mark);
            }
            KW_rand if self.nth(1) == KW_join => {
                self.bump();
                self.bump();
                if self.at_paren_expr() {
                    self.paren_expr();
                }
                self.production_one();
            }
            _ => self.expr(),
        }
    }

    fn production_if(&mut self) {
        let mark = self.start(PROPERTY_IF);
        self.bump();
        if self.paren_expr() {
            self.production_branch();
            if self.eat(KW_else) {
                self.production_branch();
            }
        }
        self.complete(mark);
    }

    /// A branch of an `if` in a production: a production called by name,
    /// or a statement when the branch starts one, `x = 10;` or `return;`,
    /// as the references read a block of statements (§18.17).
    fn production_branch(&mut self) {
        match self.kind() {
            LBRACE => self.production_item(),
            IDENT | ESCAPED_IDENT
                if matches!(self.nth(1), EQ | LE | PLUS2 | DASH2 | LBRACKET)
                    || is_compound_assignment(self.nth(1)) =>
            {
                self.statement()
            }
            IDENT | ESCAPED_IDENT
                if matches!(
                    self.nth(1),
                    IDENT | ESCAPED_IDENT | LPAREN | SEMI | PIPE | COMMA | DOT | COLON2 | KW_else
                ) =>
            {
                self.production_sequence()
            }
            SYSTEM_IDENT | KW_return | KW_break | KW_continue | KW_begin | KW_disable | HASH
            | AT | SEMI => self.statement(),
            _ => self.production_sequence(),
        }
    }

    fn production_case(&mut self) {
        let mark = self.start(PROPERTY_CASE);
        self.bump();
        self.paren_expr();
        while !self.at_any(&[KW_endcase, EOF]) && !self.at(SEMI) {
            let before = self.raw();
            self.begin_item();
            if self.at(KW_default) {
                let default = self.start(CASE_DEFAULT);
                self.bump();
                self.eat(COLON);
                self.production_sequence();
                self.complete(default);
            } else if self.at_expr_start() {
                let item = self.start(CASE_ITEM);
                loop {
                    self.expr();
                    if !self.eat(COMMA) {
                        break;
                    }
                }
                self.expect(COLON);
                self.production_sequence();
                self.complete(item);
            } else {
                self.error(format!("expected a case item, found {}", self.found()));
                break;
            }
            self.eat(SEMI);
            if self.raw() == before {
                break;
            }
        }
        self.expect(KW_endcase);
        self.complete(mark);
    }

    /// The optional `this.`, `super.` or `this.super.` at the start
    /// of a variable or array path.
    fn class_handle_prefix(&mut self) {
        for handle in [KW_this, KW_super] {
            if self.at(handle) {
                let part = self.start(PATH_NAME);
                self.bump();
                self.complete(part);
                self.expect(DOT);
            }
        }
    }

    /// The path of a `foreach` array: names joined by `.` or `::`, each
    /// with the selects of an instance or array of instances. The bracket
    /// that closes the path, the one followed by `)`, holds the loop
    /// variables and stays unread.
    fn foreach_array_segments(&mut self) {
        loop {
            let part = self.start(PATH_NAME);
            if self.at_any(&[IDENT, ESCAPED_IDENT]) {
                self.bump();
            } else {
                self.error("expected a name");
            }
            self.complete(part);
            while self.at(LBRACKET) && !self.bracket_group_ends_header() {
                self.select();
            }
            if !self.eat(DOT) && !self.eat(COLON2) {
                break;
            }
        }
    }

    /// Whether the `[ ... ]` group at the cursor is the last of a `foreach`
    /// header, followed by the closing parenthesis.
    fn bracket_group_ends_header(&self) -> bool {
        let mut n = 0;
        let mut depth = 0usize;
        loop {
            match self.nth(n) {
                LBRACKET => depth += 1,
                RBRACKET => {
                    depth -= 1;
                    if depth == 0 {
                        return self.nth(n + 1) == RPAREN;
                    }
                }
                EOF => return true,
                _ => {}
            }
            n += 1;
        }
    }

    /// The `foreach ( array [ variables ] )` of a statement or of a
    /// constraint (§A.6.1, §A.2.4).
    pub(super) fn foreach_header(&mut self) {
        self.bump();
        self.expect(LPAREN);
        let array = self.start(PATH_EXPR);
        self.class_handle_prefix();
        self.foreach_array_segments();
        self.complete(array);
        self.expect(LBRACKET);
        loop {
            if self.eat(COMMA) {
                continue;
            }
            if !self.at_any(&[IDENT, ESCAPED_IDENT]) {
                break;
            }
            self.name();
            if !self.at(COMMA) {
                break;
            }
        }
        self.expect(RBRACKET);
        self.expect(RPAREN);
    }

    /// A statement of a `randsequence` production that only a production
    /// has (§18.17), when the statement starts one. Returns whether the
    /// current token opens one; otherwise the statement is read as any
    /// other.
    pub(super) fn production_statement(&mut self) -> bool {
        match self.kind() {
            IDENT | ESCAPED_IDENT if matches!(self.nth(1), IDENT | ESCAPED_IDENT) => {
                // Productions called one after another: `first second third`.
                while self.at_any(&[IDENT, ESCAPED_IDENT]) {
                    self.path_or_call();
                }
                true
            }
            KW_if => {
                self.production_if();
                true
            }
            KW_case | KW_casez | KW_casex => {
                self.production_case();
                true
            }
            KW_repeat | KW_while | KW_do | KW_foreach | KW_rand => {
                self.production_one();
                true
            }
            _ => false,
        }
    }

    // ---- assertions, properties and sequences -----------------------------------

    /// `sequence_declaration` (§A.1.5, §16.7): `sequence name [ ( ports ) ]
    /// ; { variable } sequence_expr ; endsequence [: name]`.
    pub(super) fn sequence_decl(&mut self) {
        let mark = self.start(SEQUENCE_DECL);
        self.attributes();
        self.bump();
        self.name();
        if self.at_paren_expr() {
            self.assertion_ports(AssertionContext::Sequence);
        }
        self.expect(SEMI);
        self.assertion_variables();
        // What a sequence opens with, a clocking event and a `disable
        // iff`, is read like a property's specification.
        let spec = self.start(PROPERTY_SPEC);
        self.assertion_clock();
        self.opt_disable_iff();
        self.sequence_expr();
        self.complete(spec);
        self.eat(SEMI);
        self.expect(KW_endsequence);
        self.end_label();
        self.complete(mark);
    }

    /// `property_declaration` (§A.1.5, §16.15): `property name [ ( ports )
    /// ] ; { variable } property_spec ; endproperty [: name]`.
    pub(super) fn property_decl(&mut self) {
        let mark = self.start(PROPERTY_DECL);
        self.attributes();
        self.bump();
        self.name();
        if self.at_paren_expr() {
            self.assertion_ports(AssertionContext::Property);
        }
        self.expect(SEMI);
        self.assertion_variables();
        self.property_spec();
        self.eat(SEMI);
        self.expect(KW_endproperty);
        self.end_label();
        self.complete(mark);
    }

    /// The port list of a property or a sequence (§A.1.5). An attributed
    /// port may be local, with a direction after `local`.
    fn assertion_ports(&mut self, context: AssertionContext) {
        let directions: &[_] = match context {
            AssertionContext::Property => &[KW_input],
            AssertionContext::Sequence => &[KW_input, KW_inout, KW_output],
        };
        let list = self.start(ARG_LIST);
        self.expect(LPAREN);
        while !self.at_any(&[RPAREN, EOF]) {
            let before = self.raw();
            self.reset_suppress();
            let port = self.start(TF_PORT);
            self.attributes();
            if self.eat(KW_local) && self.at_any(directions) {
                self.bump();
            }
            self.assertion_port_type();
            self.name();
            self.unpacked_dimensions();
            if self.eat(EQ) {
                // The default is read in the grammar of the declaration
                // it belongs to: `v = a |-> b` in a property, `v = a ##1 b`
                // in a sequence (§A.2.10 `property_actual_arg`).
                self.assertion_expr(context);
            }
            self.complete(port);
            if !self.eat(COMMA) || self.raw() == before {
                break;
            }
        }
        self.expect(RPAREN);
        self.complete(list);
    }

    /// The type of an assertion port when it has one: `sequence`,
    /// `property`, `untyped`, or an explicit or implicit data type.
    fn assertion_port_type(&mut self) {
        match self.kind() {
            KW_sequence | KW_property | KW_untyped => self.bump(),
            _ => self.sv_data_type_or_implicit(),
        }
    }

    /// The `var data_type names ;` declarations at the start of a property
    /// or a sequence (§A.1.5 `assertion_variable_declaration`).
    fn assertion_variables(&mut self) {
        // A data type opens a local variable declaration; the type may span
        // several tokens (`logic [3:0]`, `int unsigned`, `pkg::t`). A cast
        // `int'(x)` or a scoped value without a declarator opens the body.
        while match self.kind() {
            KW_var => true,
            IDENT | ESCAPED_IDENT | SYSTEM_IDENT => self.sv_at_declaration(),
            _ => self.sv_at_data_type() && self.nth(1) != APOSTROPHE,
        } {
            let item = self.start(BLOCK_ITEM);
            if self.at(KW_var) {
                self.sv_data_declaration(VAR_DECL);
            } else {
                self.sv_typed_decl();
            }
            self.complete(item);
        }
    }

    /// `property_spec` (§A.2.10): `[clocking_event] [disable iff (
    /// expression_or_dist )] property_expr`.
    pub(super) fn property_spec(&mut self) {
        let mark = self.start(PROPERTY_SPEC);
        self.assertion_clock();
        self.opt_disable_iff();
        self.property_expr();
        self.complete(mark);
    }

    /// `default disable iff expression_or_dist ;` (§16.15, §A.1.8).
    pub(super) fn default_disable_decl(&mut self) {
        let mark = self.start(DEFAULT_DISABLE_DECL);
        self.bump(); // default
        self.expect(KW_disable);
        self.expect(KW_iff);
        // Preserve the inner condition of a wholly parenthesized form.
        if self.at(LPAREN) && self.nth(self.after_balanced_parens(0)) == SEMI {
            self.paren_expression_or_dist();
        } else {
            self.expression_or_dist(None);
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    fn opt_disable_iff(&mut self) {
        if self.at(KW_disable) && self.nth(1) == KW_iff {
            self.bump();
            self.disable_iff_condition();
        }
    }

    fn disable_iff_condition(&mut self) {
        self.expect(KW_iff);
        self.paren_expression_or_dist();
    }

    /// An assertion test is an `expression_or_dist` (§A.2.10). Only a
    /// sequence operand inherits the assertion grammar inside parentheses.
    /// The list values and weights are ordinary expressions in either case.
    fn expression_or_dist(&mut self, context: Option<AssertionContext>) {
        let saved = core::mem::replace(&mut self.assertion_context, context);
        self.flush_trivia();
        let start = self.events.len();
        self.boolean_expr();
        self.assertion_context = None;
        self.dist_from(start);
        self.assertion_context = saved;
    }

    fn paren_expression_or_dist(&mut self) -> bool {
        self.expect(LPAREN);
        self.expression_or_dist(None);
        self.expect(RPAREN)
    }

    /// The clocking event a property, a sequence or a `cover sequence` may
    /// open with: `@ ( posedge clk )` or `@ cb`.
    fn assertion_clock(&mut self) {
        if self.at(AT) {
            self.event_control();
        }
    }

    /// A `property_expr` (§A.2.10, §16.12).
    pub(super) fn property_expr(&mut self) {
        self.assertion_expr(AssertionContext::Property);
    }

    /// A `sequence_expr` (§A.2.10, §16.9).
    pub(super) fn sequence_expr(&mut self) {
        self.assertion_expr(AssertionContext::Sequence);
    }

    /// Reads an assertion expression, preserving its grammar for nested operands.
    pub(super) fn assertion_expr(&mut self, context: AssertionContext) {
        let saved = self.assertion_context.replace(context);
        match context {
            AssertionContext::Property => self.property_iff(),
            AssertionContext::Sequence => self.sequence_and_or(),
        }
        self.assertion_context = saved;
    }

    /// `property_expr iff property_expr`, to the right.
    fn property_iff(&mut self) {
        if !self.enter() {
            self.error("expression nested too deeply");
            return;
        }
        self.flush_trivia();
        let start = self.events.len();
        self.property_implies();
        if self.at(KW_iff) {
            self.open_before(start, PROPERTY_EXPR);
            self.bump();
            self.property_iff();
            self.events.push(Event::Finish);
        }
        self.leave();
    }

    fn property_implies(&mut self) {
        if !self.enter() {
            self.error("expression nested too deeply");
            return;
        }
        self.flush_trivia();
        let start = self.events.len();
        self.property_until();
        if self.at(KW_implies) {
            self.open_before(start, PROPERTY_EXPR);
            self.bump();
            self.property_implies();
            self.events.push(Event::Finish);
        }
        self.leave();
    }

    fn property_until(&mut self) {
        self.flush_trivia();
        let start = self.events.len();
        self.property_antecedent();
        while self.at_any(&[KW_until, KW_s_until, KW_until_with, KW_s_until_with]) {
            self.open_before(start, PROPERTY_EXPR);
            self.bump();
            self.property_antecedent();
            self.events.push(Event::Finish);
        }
    }

    /// The antecedent of an implication, `sequence_expr |-> property_expr`
    /// and the `|=>`, `#-#` and `#=#` forms, to the right.
    fn property_antecedent(&mut self) {
        if !self.enter() {
            self.error("expression nested too deeply");
            return;
        }
        self.flush_trivia();
        let start = self.events.len();
        self.sequence_and_or();
        if self.at_property_implication() {
            self.require_sequence(start);
            self.open_before(start, PROPERTY_EXPR);
            self.bump();
            if matches!(self.kind(), ARROW | EQ_GT | GT) {
                self.bump();
            } else {
                self.bump();
                self.bump();
            }
            // The consequent is a property, which a prefix operator may
            // open: `a |=> always b`.
            self.property_iff();
            self.events.push(Event::Finish);
        }
        self.leave();
    }

    /// Whether `|->`, `|=>`, `#-#` or `#=#` stands here. The lexer reads
    /// `|=>` as `|` then `=>`, and each form as the tokens it is made of.
    fn at_property_implication(&self) -> bool {
        match (self.kind(), self.nth(1)) {
            (PIPE, ARROW) | (PIPE, EQ_GT) | (PIPE_EQ, GT) => true,
            (HASH, DASH) | (HASH, EQ) => self.nth(2) == HASH,
            _ => false,
        }
    }

    /// Whether a prefix operator of a property stands here (§A.2.10).
    fn at_property_prefix(&self) -> bool {
        self.at_any(&[
            KW_not,
            KW_always,
            KW_s_always,
            KW_eventually,
            KW_s_eventually,
            KW_nexttime,
            KW_s_nexttime,
            KW_accept_on,
            KW_reject_on,
            KW_sync_accept_on,
            KW_sync_reject_on,
        ])
    }

    /// `not property_expr`, `always property_expr`, `nexttime [n]
    /// property_expr` and the `accept_on ( expression_or_dist ) property_expr`
    /// forms (§16.12).
    fn property_prefix(&mut self) {
        self.flush_trivia();
        let start = self.events.len();
        self.open_before(start, PROPERTY_EXPR);
        // Only the abort forms take a condition in parentheses after the
        // keyword; `not ( ... )` opens its operand's own parentheses.
        let abort = self.at_any(&[
            KW_accept_on,
            KW_reject_on,
            KW_sync_accept_on,
            KW_sync_reject_on,
        ]);
        let not = self.at(KW_not);
        self.bump();
        if abort {
            let condition = self.start(PAREN_EXPR);
            self.paren_expression_or_dist();
            self.complete(condition);
        } else if self.at(LBRACKET) {
            self.select();
        }
        if not {
            self.and_or_operand();
        } else {
            self.property_iff();
        }
        self.events.push(Event::Finish);
    }

    /// `strong ( sequence_expr )` and `weak ( sequence_expr )` (§16.12.2).
    /// The operand is a sequence, so a property operator inside it is an
    /// error.
    fn property_strength(&mut self) {
        let mark = self.start(PROPERTY_EXPR);
        self.bump();
        self.expect(LPAREN);
        self.sequence_expr();
        self.expect(RPAREN);
        self.complete(mark);
    }

    /// `sequence_expr or sequence_expr`, to the left. `and` binds tighter
    /// than `or` (§16.12, Table 16-1).
    fn sequence_and_or(&mut self) {
        self.flush_trivia();
        let start = self.events.len();
        self.sequence_and();
        while self.at(KW_or) {
            self.open_before(start, SEQUENCE_EXPR);
            self.bump();
            self.sequence_and();
            self.events.push(Event::Finish);
        }
    }

    /// `sequence_expr and sequence_expr`, to the left.
    fn sequence_and(&mut self) {
        self.flush_trivia();
        let start = self.events.len();
        self.and_or_operand();
        while self.at(KW_and) {
            self.open_before(start, SEQUENCE_EXPR);
            self.bump();
            self.and_or_operand();
            self.events.push(Event::Finish);
        }
    }

    /// An operand of `and` or `or`, including a property prefix.
    fn and_or_operand(&mut self) {
        if !self.enter() {
            self.error("expression nested too deeply");
            return;
        }
        if self.assertion_context == Some(AssertionContext::Property) && self.at_property_prefix() {
            self.property_prefix();
        } else if self.assertion_context == Some(AssertionContext::Property)
            && self.at_any(&[KW_strong, KW_weak])
        {
            self.property_strength();
        } else {
            self.sequence_binary(0);
        }
        self.leave();
    }

    /// A parenthesized operand or an `and`/`or` can be a sequence or a
    /// property. Once the following operator requires a sequence, check the
    /// operand already read. A call's arguments have their own grammar.
    fn require_sequence(&mut self, start: usize) {
        if self.assertion_context != Some(AssertionContext::Property) {
            return;
        }
        let mut skipped = 0usize;
        for event in &self.events[start..] {
            match event {
                Event::Start(PROPERTY_EXPR | PROPERTY_IF | PROPERTY_CASE) if skipped == 0 => {
                    self.error("expected a sequence operand, found a property");
                    return;
                }
                Event::Start(EXPR | PAREN_EXPR | SEQUENCE_EXPR) if skipped == 0 => {}
                Event::Start(_) => skipped += 1,
                Event::Finish => skipped = skipped.saturating_sub(1),
                Event::Token(..) => {}
            }
        }
    }

    /// Sequence-only binary operators (§16.9), left-associative within
    /// each precedence level. The right operand is always a sequence.
    fn sequence_binary(&mut self, min_precedence: u8) {
        self.flush_trivia();
        let start = self.events.len();
        let saved = self.assertion_context;
        self.sequence_operand();
        loop {
            let precedence = match self.kind() {
                KW_within | KW_intersect => 1,
                KW_throughout => 2,
                HASH if self.nth(1) == HASH => 3,
                _ => break,
            };
            if precedence < min_precedence {
                break;
            }
            self.require_sequence(start);
            self.assertion_context = Some(AssertionContext::Sequence);
            self.open_before(start, SEQUENCE_EXPR);
            if self.at(HASH) {
                self.cycle_delay_range();
            } else {
                self.bump();
            }
            self.sequence_binary(precedence + 1);
            self.events.push(Event::Finish);
        }
        self.assertion_context = saved;
    }

    /// One operand of a sequence (§A.2.10 `sequence_expr`): a boolean
    /// expression with its repetition, a `##` cycle delay before it, a
    /// clocking event before it, or `first_match`. A property operand
    /// can also be an `if` or a `case`.
    fn sequence_operand(&mut self) {
        // The guard comes before the branches that read another operand
        // (`##`, a clocking event, `first_match`), which recurse here.
        if !self.enter() {
            self.error("expression nested too deeply");
            return;
        }
        self.sequence_operand_inner();
        self.leave();
    }

    fn sequence_operand_inner(&mut self) {
        if self.at(HASH) && self.nth(1) == HASH {
            self.flush_trivia();
            let start = self.events.len();
            self.open_before(start, SEQUENCE_EXPR);
            let saved = self.assertion_context.replace(AssertionContext::Sequence);
            self.cycle_delay_range();
            self.sequence_operand();
            self.assertion_context = saved;
            self.events.push(Event::Finish);
            return;
        }
        if self.at(AT) {
            self.flush_trivia();
            let start = self.events.len();
            self.open_before(start, SEQUENCE_EXPR);
            self.event_control();
            self.sequence_operand();
            self.events.push(Event::Finish);
            return;
        }
        if self.at(KW_first_match) && self.nth(1) == LPAREN {
            self.first_match_expr();
            return;
        }
        if self.assertion_context == Some(AssertionContext::Property) {
            if self.at(KW_if) {
                self.property_conditional();
                return;
            }
            if self.at(KW_case) {
                self.property_case();
                return;
            }
        }
        self.flush_trivia();
        let start = self.events.len();
        self.expression_or_dist(self.assertion_context);
        // The repetition and its operand are one sequence expression, so
        // the operand's text and the repetition are read together.
        if self.at_sequence_repeat() {
            self.require_sequence(start);
            self.open_before(start, SEQUENCE_EXPR);
            let mark = self.start(SEQUENCE_REPEAT);
            self.sequence_repeat();
            self.complete(mark);
            self.events.push(Event::Finish);
        }
    }

    /// Whether a `[` here opens the repetition of a sequence rather than
    /// a select: `[*`, `[->`, `[=` or `[+]`.
    pub(super) fn at_sequence_repeat(&self) -> bool {
        self.at(LBRACKET)
            && (matches!(self.nth(1), STAR | ARROW | EQ)
                || (self.nth(1) == PLUS && self.nth(2) == RBRACKET))
    }

    /// The `[* n]`, `[-> n]` or `[= n]` of a sequence (§A.2.10, §16.9):
    /// a count, a range `[a:b]` or an open range `[a:$]`.
    fn sequence_repeat(&mut self) {
        self.bump(); // [
        self.bump(); // *, ->, = or +
        if !self.at(RBRACKET) {
            self.expr();
            if self.eat(COLON) && !self.eat(DOLLAR) {
                self.expr();
            }
        }
        self.expect(RBRACKET);
    }

    /// A `cycle_delay_range` (§A.2.10): `## n`, `## [a:b]`, `## [a:$]` or
    /// `## [*]`, read as a prefix or between two operands.
    fn cycle_delay_range(&mut self) {
        let mark = self.start(CYCLE_DELAY);
        self.bump();
        self.bump();
        if self.eat(LBRACKET) {
            // `## [*]` and `## [+]` have no bound; a range may end at `$`.
            if !self.eat(STAR) && !self.eat(PLUS) && !self.at(RBRACKET) {
                self.expr();
                if self.eat(COLON) && !self.eat(DOLLAR) {
                    self.expr();
                }
            }
            self.expect(RBRACKET);
        } else {
            self.cycle_delay_count();
        }
        self.complete(mark);
    }

    /// The count of a `## n` delay: a number, a name, a parenthesized
    /// expression or a macro. A name is complete by itself, so a
    /// parenthesized operand after it stays outside the delay.
    fn cycle_delay_count(&mut self) {
        match self.kind() {
            INT_NUMBER | BASE => self.number(),
            IDENT | ESCAPED_IDENT => {
                // A scoped or hierarchical name, never a call.
                let path = self.start(PATH_EXPR);
                self.path_segments(false);
                self.complete(path);
            }
            LPAREN if self.at_paren_expr() => self.paren_expr_node(),
            MACRO_CALL => self.primary(),
            _ => {
                self.error(format!(
                    "expected a cycle delay count, found {}",
                    self.found()
                ));
                self.skip_unexpected();
            }
        }
    }

    /// A statement's `cycle_delay` (§A.6.2, §14.13). An identifier is
    /// complete by itself, so a parenthesized RHS stays outside the delay.
    pub(super) fn statement_cycle_delay(&mut self) {
        let delay = self.start(CYCLE_DELAY);
        self.bump();
        self.bump();
        self.cycle_delay_count();
        self.complete(delay);
    }

    /// `first_match ( sequence_expr { , sequence_match_item } )` (§16.9).
    fn first_match_expr(&mut self) {
        let mark = self.start(FIRST_MATCH_EXPR);
        self.bump();
        self.expect(LPAREN);
        self.sequence_expr();
        self.sequence_match_items();
        self.expect(RPAREN);
        self.complete(mark);
    }

    /// The assignments, increments and subroutine calls that follow a
    /// sequence in parentheses (§A.2.10).
    pub(super) fn sequence_match_items(&mut self) {
        let saved = self.assertion_context.take();
        while self.eat(COMMA) {
            self.flush_trivia();
            let start = self.events.len();
            let increment = self.at_any(&[PLUS2, DASH2]);
            self.operand();
            if self.at(EQ) || is_compound_assignment(self.kind()) {
                self.wrap_lvalue(start);
                self.open_before(start, BLOCKING_ASSIGN);
                self.bump();
                self.expr();
                self.complete(start);
            } else {
                match self.events.get(start) {
                    Some(Event::Start(PATH_EXPR)) => {
                        // A task or function call can omit its argument list.
                        self.wrap_range(start, self.events.len(), CALL);
                    }
                    // A member of the result of a call is a method called on
                    // it, `obj.get().m(1)`, or one that omits its list.
                    Some(Event::Start(CALL | POSTFIX_EXPR | MEMBER_EXPR)) => {}
                    Some(Event::Start(UNARY_EXPR)) if increment => {}
                    _ => self.error("expected a sequence match item"),
                }
            }
        }
        self.assertion_context = saved;
    }

    /// `if ( expression_or_dist ) property_expr [else property_expr]` (§A.2.10).
    fn property_conditional(&mut self) {
        let mark = self.start(PROPERTY_IF);
        self.bump();
        if self.paren_expression_or_dist() {
            self.property_iff();
            if self.eat(KW_else) {
                self.property_iff();
            }
        }
        self.complete(mark);
    }

    /// `case ( expression_or_dist ) expression_or_dist : property_expr ; ... endcase`
    /// (§A.2.10).
    fn property_case(&mut self) {
        let mark = self.start(PROPERTY_CASE);
        self.bump();
        self.paren_expression_or_dist();
        while !self.at_any(&[KW_endcase, EOF]) && !self.at_end_of_description() {
            let before = self.raw();
            self.begin_item();
            if self.at(KW_default) {
                let default = self.start(CASE_DEFAULT);
                self.bump();
                self.eat(COLON);
                self.property_iff();
                self.eat(SEMI);
                self.complete(default);
            } else if self.at_expr_start() {
                let item = self.start(CASE_ITEM);
                loop {
                    self.expression_or_dist(None);
                    if !self.eat(COMMA) {
                        break;
                    }
                }
                self.expect(COLON);
                self.property_iff();
                self.eat(SEMI);
                self.complete(item);
            } else {
                self.error(format!("expected a case item, found {}", self.found()));
                break;
            }
            if self.raw() == before {
                break;
            }
        }
        self.expect(KW_endcase);
        self.complete(mark);
    }

    /// An immediate assertion (§A.6.15 `immediate_assertion`, §16.2):
    /// `assert ( expression ) action_block`, deferred with `#0` or
    /// `final`, and the `assume` and `cover` forms.
    pub(super) fn immediate_assertion(&mut self) {
        let mark = self.start(IMMEDIATE_ASSERTION);
        self.opt_statement_label();
        let cover = self.at(KW_cover);
        self.bump();
        if self.at(HASH) {
            let delay = self.start(DELAY_CONTROL);
            self.bump();
            if self.at(INT_NUMBER) {
                let number = self.start(NUMBER);
                if !self
                    .text()
                    .bytes()
                    .all(|digit| matches!(digit, b'0' | b'_'))
                {
                    self.error("expected `#0` for a deferred immediate assertion");
                }
                self.bump();
                self.complete(number);
            } else {
                self.error("expected `0` after `#` in a deferred immediate assertion");
            }
            self.complete(delay);
        } else {
            self.eat(KW_final);
        }
        if self.paren_expr() {
            if cover {
                // `cover ( expression ) statement_or_null` has no
                // `else` (§16.3): a following `else` belongs to the
                // enclosing `if`.
                self.statement_or_null();
            } else {
                self.action_block();
            }
        }
        self.complete(mark);
    }

    /// `expect ( property_spec ) action_block` (§A.6.15, §16.17).
    pub(super) fn expect_stmt(&mut self) {
        let mark = self.start(IMMEDIATE_ASSERTION);
        self.bump();
        if self.assertion_paren_spec() {
            self.action_block();
        }
        self.complete(mark);
    }

    /// The `( property_spec )` of a concurrent assertion; `false` when the
    /// header is malformed.
    fn assertion_paren_spec(&mut self) -> bool {
        self.expect(LPAREN);
        self.property_spec();
        self.expect(RPAREN)
    }

    /// A concurrent assertion (§A.6.15 `concurrent_assertion_item`,
    /// §16.12): `assert property ( property_spec ) action_block`, the
    /// `assume` form, `cover property ( ... ) statement`, `restrict
    /// property ( ... ) ;` and `cover sequence ( ... ) statement`.
    pub(super) fn concurrent_assertion(&mut self, kind: SyntaxKind) {
        let mark = self.start(CONCURRENT_ASSERTION);
        self.opt_statement_label();
        self.bump(); // assert, assume, cover or restrict
        let sequence = self.at(KW_sequence);
        if sequence && kind != KW_cover {
            self.error("only `cover` permits `sequence` here");
        }
        self.expect(if sequence { KW_sequence } else { KW_property });
        let complete = if sequence {
            // `cover sequence ( [clocking_event] [disable iff ( ... )]
            // sequence_expr )`.
            self.expect(LPAREN);
            let spec = self.start(PROPERTY_SPEC);
            self.assertion_clock();
            self.opt_disable_iff();
            self.sequence_expr();
            self.complete(spec);
            self.expect(RPAREN)
        } else {
            self.assertion_paren_spec()
        };
        if complete {
            if kind == KW_restrict {
                self.expect(SEMI);
            } else if kind == KW_cover {
                self.statement_or_null();
            } else {
                self.action_block();
            }
        }
        self.complete(mark);
    }

    /// An `action_block` (§A.6.15): `[pass statement] [else fail
    /// statement]`. A missing pass statement leaves only the `else`.
    fn action_block(&mut self) {
        let mark = self.start(ACTION_BLOCK);
        if !self.at(KW_else) {
            self.statement_or_null();
        }
        if self.eat(KW_else) {
            self.statement();
        }
        self.complete(mark);
    }

    // ---- clocking blocks --------------------------------------------------------

    /// `clocking_declaration` (§A.1.4, §14): `[default | global] clocking
    /// [name] event ;`, `clocking name event { item } endclocking [: name]`
    /// and `default clocking name ;`.
    pub(super) fn clocking_decl(&mut self) {
        let mark = self.start(CLOCKING_DECL);
        self.attributes();
        let default = self.eat(KW_default);
        if !default {
            self.eat(KW_global);
        }
        self.expect(KW_clocking);
        let named = self.at_any(&[IDENT, ESCAPED_IDENT]);
        if named {
            self.name();
        }
        if default && named && self.eat(SEMI) {
            self.complete(mark);
            return;
        }
        if self.at(AT) {
            self.event_control();
        } else if !self.at(LBRACE) {
            self.error("expected a clocking event");
        }
        let braced = self.at(LBRACE);
        if braced {
            self.bump();
        } else {
            self.expect(SEMI);
        }
        while !self.at_any(&[RBRACE, KW_endclocking, EOF]) && self.at_clocking_item() {
            let before = self.raw();
            self.reset_suppress();
            let item = self.start(CLOCKING_ITEM);
            self.clocking_item();
            self.complete(item);
            if self.raw() == before {
                break;
            }
        }
        if braced {
            self.expect(RBRACE);
        }
        if self.expect(KW_endclocking) {
            self.end_label();
        }
        self.complete(mark);
    }

    /// Whether a `clocking_item` opens here (§A.1.4): `default`, a
    /// direction, an attribute, an assertion or an assertion item
    /// declaration (`property`, `sequence`, `let`).
    fn at_clocking_item(&self) -> bool {
        self.at_attribute()
            || matches!(
                self.kind(),
                KW_default
                    | KW_input
                    | KW_output
                    | KW_inout
                    | KW_property
                    | KW_sequence
                    | KW_let
                    | KW_assert
                    | KW_assume
                    | KW_cover
                    | KW_restrict
            )
    }

    /// One `clocking_item` (§A.1.4): `default clocking_item ;`, a
    /// direction with its signals, or a concurrent assertion.
    fn clocking_item(&mut self) {
        self.attributes();
        if self.eat(KW_default) {
            self.attributes();
        }
        match self.kind() {
            KW_input | KW_output | KW_inout => {
                // `default input #1step output #0 ;` sets the skews alone.
                self.clocking_direction();
                if self.at_any(&[IDENT, ESCAPED_IDENT]) {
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
                self.expect(SEMI);
            }
            KW_assert | KW_assume | KW_cover | KW_restrict => {
                self.concurrent_assertion(self.kind());
            }
            KW_property => self.property_decl(),
            KW_sequence => self.sequence_decl(),
            KW_let => self.let_decl(),
            _ => {
                self.error(format!("expected a clocking item, found {}", self.found()));
                self.recover_items();
            }
        }
    }

    /// A `clocking_direction` (§A.1.4): `input [skew]`, `output [skew]`,
    /// `inout [skew]` or `input skew output [skew]`.
    fn clocking_direction(&mut self) {
        let input = self.at(KW_input);
        self.bump();
        self.opt_clocking_skew();
        if input && self.eat(KW_output) {
            self.opt_clocking_skew();
        }
    }

    /// The optional `clocking_skew` after a direction (§A.1.4): a delay
    /// `#10ns`, an edge `posedge`, or an edge and a delay `posedge #1step`.
    fn opt_clocking_skew(&mut self) {
        let edge = self.at_any(&[KW_posedge, KW_negedge, KW_edge]);
        if !edge && !self.at(HASH) {
            return;
        }
        let mark = self.start(CLOCKING_SKEW);
        if edge {
            self.bump();
        }
        if self.at(HASH) {
            self.delay_control();
            // `#1step`: the time check unit of an input skew (§14.4),
            // which the lexer reads as the number `1` and an identifier.
            self.eat_step();
        }
        self.complete(mark);
    }

    /// The `step` of `#1step`, the unit of a clocking skew's input delay
    /// (§14.4), which follows the number `1` as an identifier.
    fn eat_step(&mut self) {
        if self.at_word("step") {
            self.bump();
        }
    }

    /// The statement `clocking cb ; { statement } endclocking` (§14.13),
    /// which runs in the event of the clocking block.
    pub(super) fn clocking_block_stmt(&mut self) {
        let mark = self.start(CLOCKING_BLOCK);
        self.bump(); // clocking
        self.name();
        self.expect(SEMI);
        while !self.at_any(&[KW_endclocking, EOF]) && !self.at_end_of_description() {
            let before = self.raw();
            self.begin_item();
            self.statement();
            self.recover_stmts();
            if self.raw() == before {
                let error = self.start(ERROR);
                self.bump();
                self.complete(error);
            }
        }
        self.expect(KW_endclocking);
        self.complete(mark);
    }

    // ---- checkers ---------------------------------------------------------------

    /// `checker_declaration` (§A.1.5, §17.2): `checker name [ ( ports ) ] ;
    /// { item } endchecker [: name]`. The items stand between the `;` and
    /// the `endchecker`, each in a node of its own.
    pub(super) fn checker_decl(&mut self) {
        let mark = self.start(CHECKER_DECL);
        self.attributes();
        if !self.enter_nest() {
            self.complete(mark);
            return;
        }
        self.bump();
        self.name();
        if self.at(HASH) {
            // A checker takes no parameters (§17.2). The list is read, and
            // reported once, rather than left to the items.
            self.error("a checker has no parameter port list");
            self.param_list_paren();
        }
        if self.at_paren_expr() {
            self.checker_ports();
        }
        self.expect(SEMI);
        while !self.at_checker_end() {
            let before = self.raw();
            self.begin_item();
            self.checker_body_item();
            // Checker-only item starters and enclosing terminators must survive
            // recovery. The next item diagnoses an unsupported system task.
            if !self.at_checker_end() && !self.at_any(&[SYSTEM_IDENT, KW_rand, KW_randc]) {
                self.report_unread_token("checker item");
                self.recover_items();
            }
            self.recover_stuck(before);
        }
        self.expect(KW_endchecker);
        self.end_label();
        self.leave_nest();
        self.complete(mark);
    }

    /// One item in a checker body or one of its generate constructs.
    pub(super) fn checker_body_item(&mut self) {
        let item = self.start(CHECKER_ITEM);
        self.checker_item();
        self.complete(item);
    }

    /// Whether an elaboration system task stands here, `$fatal`, `$error`,
    /// `$warning` or `$info` (§20.2): an item a checker's body admits.
    fn at_elaboration_task(&self) -> bool {
        self.at(SYSTEM_IDENT) && is_elaboration_task(self.text())
    }

    /// Whether the item loop of a checker body ends here: its `endchecker`,
    /// the keyword that closes the construct around the body, or the start
    /// of a new description. A nested checker is none of these: its items
    /// are read by its own declaration.
    pub(super) fn at_checker_end(&self) -> bool {
        matches!(
            self.kind(),
            EOF | KW_endmodule
                | KW_endgenerate
                | KW_endfunction
                | KW_endtask
                | KW_end
                | KW_endcase
                | KW_endprimitive
                | KW_endspecify
                | KW_endconfig
                | KW_endtable
        ) || self.kind().is_verification_end()
            || self.at_end_of_description()
    }

    /// `( checker_port_list )`: the ports of a checker (§A.1.8). A port is
    /// a `checker_port_item`: its attributes, an optional `input` or
    /// `output` direction, a `property_formal_type` and its name with its
    /// dimensions, and an optional default read as a `property_actual_arg`
    /// (§A.2.10), which can be an event, a sequence or a property.
    fn checker_ports(&mut self) {
        let list = self.start(ARG_LIST);
        self.expect(LPAREN);
        while !self.at_any(&[RPAREN, EOF]) {
            let before = self.raw();
            self.reset_suppress();
            let port = self.start(TF_PORT);
            self.attributes();
            if self.at_any(&[KW_input, KW_output]) {
                self.bump();
            }
            let event = self.at(KW_event);
            self.assertion_port_type();
            let item = self.start(DECL_ITEM);
            self.name();
            self.unpacked_dimensions();
            if self.eat(EQ) {
                if event {
                    self.event_expr(false, true, true);
                } else {
                    self.property_actual_arg();
                }
            }
            self.complete(item);
            self.complete(port);
            if !self.eat(COMMA) || self.raw() == before {
                break;
            }
            if self.at(RPAREN) {
                self.error("expected a checker port after `,`");
                break;
            }
        }
        self.expect(RPAREN);
        self.complete(list);
    }

    /// A checker port default or an instance connection (§A.2.10).
    fn property_actual_arg(&mut self) {
        if self.actual_arg_has_edge() {
            self.event_expr(false, true, true);
        } else {
            self.property_expr();
        }
    }

    /// An edge outside a property clocking control selects the event
    /// grammar. The assertion grammar handles the ambiguous operators
    /// `or` and `iff` when there is no explicit edge or event type.
    fn actual_arg_has_edge(&self) -> bool {
        let mut depth = 0;
        let mut clocking_depth = None;
        let mut previous = None;
        for token in self.tokens[self.raw()..]
            .iter()
            .filter(|token| !token.kind.is_trivia())
        {
            match token.kind {
                EOF | SEMI => break,
                COMMA | RPAREN if depth == 0 => break,
                LPAREN | LBRACKET | LBRACE => {
                    depth += 1;
                    if token.kind == LPAREN && previous == Some(AT) && clocking_depth.is_none() {
                        clocking_depth = Some(depth);
                    }
                }
                RPAREN | RBRACKET | RBRACE => {
                    if clocking_depth == Some(depth) {
                        clocking_depth = None;
                    }
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                }
                KW_posedge | KW_negedge | KW_edge if clocking_depth.is_none() => return true,
                _ => {}
            }
            previous = Some(token.kind);
        }
        false
    }

    /// One `checker_or_generate_item` (§A.1.8). An unsupported module
    /// item is diagnosed and read whole so parsing can resume at its end.
    fn checker_item(&mut self) {
        self.attributes();
        match self.kind() {
            SEMI => self.bump(),
            KW_initial => self.process(),
            kind if kind.is_always_keyword() => self.process(),
            KW_final => self.final_process(),
            KW_assign => self.cont_assign(),
            KW_property => self.property_decl(),
            KW_sequence => self.sequence_decl(),
            KW_let => self.let_decl(),
            KW_covergroup => self.covergroup_decl(),
            KW_checker => self.checker_decl(),
            KW_function => self.function_decl(),
            KW_genvar => self.simple_decl(GENVAR_DECL),
            KW_clocking => self.clocking_decl(),
            KW_default if self.nth(1) == KW_clocking => self.clocking_decl(),
            KW_default if self.nth(1) == KW_disable => self.default_disable_decl(),
            KW_global if self.nth(1) == KW_clocking => self.clocking_decl(),
            // The generate constructs of `checker_generate_item` (§A.4.2)
            // and the elaboration system task (§20.2).
            KW_if => self.generate_if(GenerateContext::Checker),
            kind if kind.is_case_keyword() => self.generate_case(GenerateContext::Checker),
            KW_for => self.generate_for(GenerateContext::Checker),
            KW_generate => self.generate_region(GenerateContext::Checker),
            _ if self.at_elaboration_task() => self.system_task_enable(),
            // An assertion item with its optional label, `name : assert ...`
            // (§A.6.10).
            IDENT | ESCAPED_IDENT
                if self.nth(1) == COLON
                    && matches!(self.nth(2), KW_assert | KW_assume | KW_cover | KW_restrict) =>
            {
                self.checker_assertion(2)
            }
            KW_assert | KW_assume | KW_cover | KW_restrict => self.checker_assertion(0),
            // The `data_declaration` alternatives (§A.2.1.1) and a random
            // variable of a checker (§18).
            KW_typedef => self.typedef_decl(),
            KW_import if self.nth(1) != STRING => self.import_decl(),
            KW_nettype => self.nettype_decl(),
            KW_rand => self.rand_decl(),
            KW_randc => {
                self.error("`randc` is invalid in a checker data declaration");
                self.rand_decl();
            }
            KW_var | KW_const | KW_static | KW_automatic | KW_struct | KW_union | KW_enum
            | KW_event => self.sv_data_declaration(VAR_DECL),
            KW_type if self.nth(1) == LPAREN => self.sv_data_declaration(VAR_DECL),
            KW_virtual => self.sv_data_declaration(VAR_DECL),
            kind if kind.is_data_type_keyword() => self.var_decl(),
            IDENT | ESCAPED_IDENT | SYSTEM_IDENT if self.sv_at_declaration() => {
                self.sv_typed_decl()
            }
            IDENT | ESCAPED_IDENT if self.at_checker_instantiation() => {
                self.checker_instantiation()
            }
            // A method prototype of a class, `extern` or `pure virtual`, is
            // a class item, not a checker item. It is read to the `;` of
            // its header, so a body after it is not taken for statements.
            KW_extern | KW_pure => {
                self.error(format!("expected a checker item, found {}", self.found()));
                while self.at_any(&[
                    KW_extern,
                    KW_pure,
                    KW_virtual,
                    KW_static,
                    KW_protected,
                    KW_local,
                ]) {
                    self.bump();
                }
                self.method_decl(true);
            }
            // A call of another system task is a statement, not an item.
            SYSTEM_IDENT => {
                self.error(format!("expected a checker item, found {}", self.found()));
                self.system_task_enable();
            }
            _ => {
                self.error(format!("expected a checker item, found {}", self.found()));
                self.item_content();
            }
        }
    }

    /// A named checker instance may have an array dimension (§A.4.1.4).
    fn at_checker_instantiation(&self) -> bool {
        let mut name = 1;
        while self.nth(name) == COLON2 && matches!(self.nth(name + 1), IDENT | ESCAPED_IDENT) {
            name += 2;
        }
        matches!(self.nth(name), IDENT | ESCAPED_IDENT)
            && self.nth(self.after_balanced_brackets(name + 1)) == LPAREN
    }

    /// `checker_instantiation` (§A.4.1.4) uses property actual arguments
    /// and a single named instance.
    fn checker_instantiation(&mut self) {
        let mark = self.start(INSTANTIATION);
        self.instantiated_name();
        self.instance(Self::property_actual_arg);
        self.expect(SEMI);
        self.complete(mark);
    }

    /// A random variable of a checker with its qualifier in the declaration.
    fn rand_decl(&mut self) {
        let mark = self.start(VAR_DECL);
        self.bump();
        self.sv_data_declaration_body(true);
        self.expect(SEMI);
        self.complete(mark);
    }

    /// An assertion that stands in a checker body (§A.6.15): a concurrent
    /// assertion, or an immediate assertion in its deferred forms, `#0` and
    /// `final` (§16.4). The tokens before the assertion's keyword, `label`
    /// of them, are its label.
    fn checker_assertion(&mut self, label: usize) {
        let kind = self.nth(label);
        if kind == KW_restrict || matches!(self.nth(label + 1), KW_property | KW_sequence) {
            self.concurrent_assertion(kind);
        } else {
            if !matches!(self.nth(label + 1), HASH | KW_final) {
                self.error(
                    "expected `#0` or `final`: only a deferred immediate assertion stands in a checker body",
                );
            }
            self.immediate_assertion();
        }
    }

    // ---- covergroups ------------------------------------------------------------

    /// `covergroup_declaration` (§A.1.5, §19): `covergroup name [ ( [event]
    /// ports ) ] [event] { item } endgroup [: name]`, whose event is a
    /// clocking event or `with function sample ( ports )`.
    pub(super) fn covergroup_decl(&mut self) {
        let mark = self.start(COVERGROUP_DECL);
        self.attributes();
        self.bump();
        self.name();
        if self.at_paren_expr() {
            // The ports of a covergroup that is instantiated with
            // arguments, its event possibly among them (§19.4).
            let list = self.start(ARG_LIST);
            self.bump();
            if self.at(AT) {
                self.event_control();
            }
            if self.at(KW_with) {
                self.covergroup_sample();
            }
            while !self.at_any(&[RPAREN, EOF]) {
                let before = self.raw();
                self.reset_suppress();
                self.sv_tf_port(true);
                if !self.eat(COMMA) || self.raw() == before {
                    break;
                }
            }
            self.expect(RPAREN);
            self.complete(list);
        }
        if self.at(AT) {
            self.event_control();
        } else if self.at(KW_with) {
            self.covergroup_sample();
        }
        // The items stand between the `;` and the `endgroup`, in no block.
        self.expect(SEMI);
        while !self.at_any(&[KW_endgroup, EOF]) {
            let before = self.raw();
            self.begin_item();
            self.covergroup_item();
            if self.raw() == before {
                break;
            }
        }
        self.expect(KW_endgroup);
        self.end_label();
        self.complete(mark);
    }

    /// `with function sample ( tf_port_item {, tf_port_item} )` (§19.7.1).
    fn covergroup_sample(&mut self) {
        self.bump(); // with
        self.expect(KW_function);
        // `sample` is not a reserved word (Annex B); here it names the method.
        if !self.at_word("sample") {
            self.error("expected `sample`");
        }
        self.bump();
        self.tf_header_ports();
    }

    /// One `covergroup_item` (§A.1.5): a coverage option, a coverpoint or
    /// a cross.
    fn covergroup_item(&mut self) {
        self.attributes();
        match self.kind() {
            IDENT | ESCAPED_IDENT if self.nth(1) == COLON => match self.nth(2) {
                KW_coverpoint => self.coverpoint_decl(false),
                KW_cross => self.cross_decl(),
                _ => self.error("expected `coverpoint` or `cross` after the label"),
            },
            _ if self.nth(1) == DOT && (self.at_word("option") || self.at_word("type_option")) => {
                self.coverage_option();
            }
            KW_coverpoint => self.coverpoint_decl(false),
            KW_bins | KW_wildcard | KW_ignore_bins | KW_illegal_bins => self.bins_decl(),
            KW_cross => self.cross_decl(),
            SEMI => self.bump(),
            _ if self.sv_at_data_type() || self.at_any(&[KW_signed, KW_unsigned, LBRACKET]) => {
                self.coverpoint_decl(true);
            }
            _ => {
                self.error(format!(
                    "expected a coverage option, a coverpoint or a cross, found {}",
                    self.found()
                ));
                self.recover_items();
            }
        }
    }

    /// Whether the current token is the identifier `word`: the names of a
    /// covergroup's options are not reserved words (§19.7).
    fn at_word(&self, word: &str) -> bool {
        self.at(IDENT) && self.text() == word
    }

    /// A `coverage_option` (§A.1.5): `option.name = expression ;` or
    /// `type_option.name = expression ;`.
    fn coverage_option(&mut self) {
        let mark = self.start(COVERAGE_OPTION);
        self.bump();
        self.expect(DOT);
        // A member may be named by a keyword, `option.comment`.
        if self.at_any(&[IDENT, ESCAPED_IDENT]) {
            self.name();
        } else if self.kind().is_keyword() {
            let member = self.start(NAME);
            self.bump();
            self.complete(member);
        } else {
            self.error("expected the option's name");
        }
        self.expect(EQ);
        self.expr();
        self.expect(SEMI);
        self.complete(mark);
    }

    /// `coverpoint` (§A.1.5, §19.5): `[[type] name :] coverpoint expression [iff (
    /// expression )] { bins } ;`, where the braces may hold one `bins`
    /// declaration directly.
    fn coverpoint_decl(&mut self, typed: bool) {
        let mark = self.start(COVERPOINT_DECL);
        if typed {
            // Built-in and implicit types normally emit their tokens into
            // the declaration. Give them a DATA_TYPE child here as well.
            let wrap = self.kind().is_data_type_keyword()
                || self.at_any(&[KW_event, KW_signed, KW_unsigned, LBRACKET]);
            let ty = wrap.then(|| self.start(DATA_TYPE));
            self.sv_data_type_or_implicit();
            if let Some(ty) = ty {
                self.complete(ty);
            }
        }
        self.opt_statement_label();
        self.expect(KW_coverpoint);
        self.expr();
        if self.eat(KW_iff) {
            self.paren_expr();
        }
        let braced = self.at(LBRACE);
        if braced {
            self.bins_block();
        } else if self.at(KW_bins)
            || self.at(KW_wildcard)
            || self.at(KW_ignore_bins)
            || self.at(KW_illegal_bins)
        {
            self.bins_decl();
        }
        // The `;` ends a coverpoint with no braces, or one declaration of
        // bins; after a block of bins the references take either.
        if braced {
            self.eat(SEMI);
        } else {
            self.expect(SEMI);
        }
        self.complete(mark);
    }

    /// `cross` (§A.1.5, §19.6): `[name :] cross identifier {, identifier}
    /// [iff ( expression )] { bins } ;`.
    fn cross_decl(&mut self) {
        let mark = self.start(CROSS_DECL);
        self.opt_statement_label();
        self.expect(KW_cross);
        loop {
            self.name();
            if !self.eat(COMMA) {
                break;
            }
        }
        if self.eat(KW_iff) {
            self.paren_expr();
        }
        if self.at(LBRACE) {
            self.bins_block();
            self.eat(SEMI);
        } else {
            self.expect(SEMI);
        }
        self.complete(mark);
    }

    /// The `{ ... }` of a coverpoint or a cross, holding its bins and
    /// coverage options.
    fn bins_block(&mut self) {
        self.expect(LBRACE);
        while !self.at_any(&[RBRACE, EOF]) {
            let before = self.raw();
            self.begin_item();
            self.covergroup_item();
            if self.raw() == before {
                break;
            }
        }
        self.expect(RBRACE);
    }

    /// A `bins_or_options` declaration (§A.1.5, §19.5.1):
    /// `[wildcard] bins name [ [ [size] ] ] = selection [iff (expr)] ;`, the
    /// keyword being `bins`, `ignore_bins` or `illegal_bins`. The selection
    /// is `default [sequence]`, a `{ range list }` with an optional
    /// `with ( expr )` filter, a `trans_list`, or a set expression.
    fn bins_decl(&mut self) {
        let mark = self.start(BINS_DECL);
        self.eat(KW_wildcard);
        self.bump(); // bins, ignore_bins or illegal_bins
        self.name();
        // `bins b[] = ...` and `bins b[4] = ...`: an array of bins, whose
        // size is optional.
        if self.at(LBRACKET) {
            self.bump();
            if !self.at(RBRACKET) {
                self.expr();
            }
            self.expect(RBRACKET);
        }
        self.expect(EQ);
        if self.at(KW_default) {
            self.bump();
            self.eat(KW_sequence);
        } else if self.at(LBRACE) {
            // `{ [1:3], 5 }`: a list of ranges and values.
            self.range_list();
            if self.at(KW_with) && self.nth(1) == LPAREN {
                self.bump();
                self.paren_expr();
            }
        } else if self.at_transition() {
            // `(0 => 255), (1 => 2)`: a list of transitions, each in
            // parentheses.
            loop {
                self.transition_set();
                if self.at(COMMA) && self.nth(1) == LPAREN {
                    self.bump();
                } else {
                    break;
                }
            }
        } else {
            self.select_expression();
        }
        if self.eat(KW_iff) {
            self.paren_expr();
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    /// The `{ [1:3], 5 }` a bins selection lists: ranges and values, each
    /// possibly a transition.
    fn range_list(&mut self) {
        let mark = self.start(LIST);
        self.bump();
        while !self.at_any(&[RBRACE, EOF]) {
            self.transition_set();
            if !self.eat(COMMA) {
                break;
            }
        }
        self.expect(RBRACE);
        self.complete(mark);
    }

    /// Whether a parenthesised transition follows `=`: a `=>` stands
    /// inside the parentheses before they close.
    fn at_transition(&self) -> bool {
        if !self.at(LPAREN) {
            return false;
        }
        let mut depth = 0usize;
        let mut n = 0usize;
        loop {
            match self.nth(n) {
                EOF => return false,
                LPAREN | LBRACKET | LBRACE => depth += 1,
                RPAREN | RBRACKET | RBRACE => {
                    depth -= 1;
                    if depth == 0 {
                        return false;
                    }
                }
                EQ_GT if depth == 1 => return true,
                SEMI if depth == 0 => return false,
                _ => {}
            }
            n += 1;
        }
    }

    /// One `trans_set` of a transition list (§19.5.1): `a`, `[a:b]`, a
    /// wildcard value `?1?`, or values joined by `=>`, each with its
    /// repetition.
    fn transition_set(&mut self) {
        loop {
            if self.at(LBRACKET) && self.nth(1) != RBRACKET {
                self.case_inside_expr();
            } else if self.at(QUESTION) || (self.at(INT_NUMBER) && self.nth(1) == QUESTION) {
                // A wildcard value: `?`, digits and bases up to the next
                // separator.
                let mark = self.start(NUMBER);
                while self.at_any(&[QUESTION, INT_NUMBER, BASE, BASED_DIGITS]) {
                    self.bump();
                }
                self.complete(mark);
            } else if self.at_paren_expr() && self.at_transition() {
                self.bump();
                self.transition_set();
                self.expect(RPAREN);
                self.opt_transition_repeat();
            } else {
                self.expr();
                self.opt_transition_repeat();
            }
            if !self.eat(EQ_GT) {
                break;
            }
        }
    }

    fn opt_transition_repeat(&mut self) {
        if self.at_sequence_repeat() || (self.at(LBRACKET) && self.nth(1) == STAR) {
            let mark = self.start(SEQUENCE_REPEAT);
            self.sequence_repeat();
            self.complete(mark);
        }
    }

    /// A `select_expression` (§A.1.5): an expression, a `binsof`
    /// condition with an optional `intersect` range list, or a combination
    /// of conditions. A `with` filter follows the condition's range list.
    fn select_expression(&mut self) {
        let mark = self.start(EXPR);
        loop {
            // `binsof ( x )` and the conditions joined to it by `&&` and
            // `||`, which the expression reads.
            self.cond_expr(ExprContext::Normal);
            // `intersect { ... }` is part of the select condition.
            if self.eat(KW_intersect) {
                if self.at(LBRACE) {
                    self.range_list();
                } else {
                    self.cond_expr(ExprContext::Normal);
                }
            }
            if self.at(KW_with) && self.nth(1) == LPAREN {
                self.bump();
                self.bump();
                if self.at(LBRACE) {
                    self.bins_options();
                } else {
                    self.expr();
                }
                self.expect(RPAREN);
                if self.eat(KW_matches) {
                    self.expr();
                }
            }
            // A condition may follow: `binsof(a) intersect { ... } && binsof(b)`.
            if self.at_any(&[AND2, OR2]) {
                self.bump();
                continue;
            }
            break;
        }
        self.complete(mark);
    }

    /// The `{ option ... }` a `with` clause of a cross bin holds.
    fn bins_options(&mut self) {
        self.bump();
        while self.at_word("option") || self.at_word("type_option") {
            self.coverage_option();
        }
        self.expect(RBRACE);
    }

    // ---- the direct programming interface ----------------------------------------

    /// `import "DPI-C" [context|pure] [c_name = ] function|task ... ;`
    /// (§A.2.3 `dpi_import_export`, §35.5), a prototype without a body. At
    /// most one property is given, and `pure` is a property of a function
    /// only.
    pub(super) fn dpi_import_decl(&mut self) {
        let mark = self.start(DPI_IMPORT_DECL);
        self.bump();
        self.expect(STRING);
        let pure = self.at(KW_pure);
        if self.at(KW_context) || pure {
            self.bump();
        }
        self.dpi_c_name();
        if !self.at_any(&[KW_function, KW_task]) {
            self.error(format!(
                "expected `function` or `task`, found {}",
                self.found()
            ));
            self.recover_items();
        } else {
            if pure && self.at(KW_task) {
                self.error("a `pure` DPI import is a function, not a task");
            }
            self.dpi_subroutine(true);
        }
        self.complete(mark);
    }

    /// `export "DPI-C" [c_name = ] function|task name ;` (§A.2.3, §35.5):
    /// the name of the exported subroutine, with no property, ports or
    /// return type.
    pub(super) fn dpi_export_decl(&mut self) {
        let mark = self.start(DPI_EXPORT_DECL);
        self.bump();
        self.expect(STRING);
        self.dpi_c_name();
        if !self.at_any(&[KW_function, KW_task]) {
            self.error(format!(
                "expected `function` or `task`, found {}",
                self.found()
            ));
            self.recover_items();
            self.complete(mark);
            return;
        }
        let method = self.start(CLASS_METHOD);
        self.dpi_subroutine(false);
        self.complete(method);
        self.complete(mark);
    }

    /// A DPI import gives a prototype, an export just its keyword and
    /// identifier. Both take an ordinary subroutine name (§35.5).
    fn dpi_subroutine(&mut self, import: bool) {
        let function = self.at(KW_function);
        let decl = self.start(if function { FUNCTION_DECL } else { TASK_DECL });
        self.bump();
        if import && function {
            self.function_return_type();
        }
        self.name();
        if import && self.at_paren_expr() {
            self.tf_header_ports();
        }
        self.expect(SEMI);
        self.complete(decl);
    }

    /// The optional C name a DPI declaration gives: `c_identifier =`.
    fn dpi_c_name(&mut self) {
        if self.at_any(&[IDENT, ESCAPED_IDENT]) && self.nth(1) == EQ {
            self.name();
            self.bump();
        }
    }
}

/// Whether a system identifier names an elaboration system task (§20.2):
/// `$fatal`, `$error`, `$warning` or `$info`.
fn is_elaboration_task(name: &str) -> bool {
    matches!(name, "$fatal" | "$error" | "$warning" | "$info")
}
