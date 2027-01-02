//! The productions IEEE 1800 adds to Annex A, and the forms its own
//! productions take over Verilog-2005's.
//!
//! Every function here is reached from the shared productions in the parent
//! module, at the place a construct of either language may appear: a
//! description of the file, an item of a body, a statement, a primary. A
//! production of IEEE 1800 that matches one of Verilog-2005, a module
//! header or a continuous assignment, stays in the parent module and is
//! parsed there for both languages. The productions of the verification
//! half of the language (classes, assertions, constraints, coverage,
//! clocking, checkers) are in [`super::verification`], reached from here
//! as well.

use alloc::format;

use crate::diagnostics::Diagnostic;
use crate::syntax_kind::SyntaxKind::{self, *};
use crate::text::TextRange;

use super::{is_compound_assignment, ConcatContext, Event, ExprContext, Parser, PathStart};

/// What opens a description at the compilation-unit scope.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DescriptionStart {
    Class,
    Interface,
    Package,
    Program,
    Checker,
    Extern(SyntaxKind),
    Item,
}

/// What the current token opens as a block item declaration (§A.6.4
/// `block_item_declaration`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockItemStart {
    Port,
    Parameter,
    Typedef,
    Import,
    Let,
    Event,
    /// A data declaration that opens with a qualifier or an aggregate
    /// keyword: `const`, `static`, `var`, `automatic`, `struct`, `union`,
    /// `enum`, `virtual`, and `type ( ... )`.
    Data,
    /// A data declaration of a type that is one keyword, `int x;`.
    DataType,
    /// A data declaration of a type named by an identifier, `word_t x;`.
    Named,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ForClause {
    Initialization,
    Step,
}

impl<'s> Parser<'s> {
    // ---- what starts a construct only IEEE 1800 has ---------------------------

    /// Whether the current token starts a statement of IEEE 1800, and so
    /// ends the one before it (§A.6.1).
    pub(super) fn sv_at_stmt_boundary(&self) -> bool {
        matches!(
            self.kind(),
            KW_join_any
                | KW_join_none
                | KW_endinterface
                | KW_endpackage
                | KW_do
                | KW_foreach
                | KW_break
                | KW_continue
                | KW_return
                | KW_unique
                | KW_unique0
                | KW_priority
                | KW_tagged
                | KW_new
                | KW_null
                | KW_type
                | KW_this
                | KW_super
                | KW_void
                | KW_let
                | KW_assert
                | KW_assume
                | KW_cover
                | KW_expect
                | KW_clocking
                | KW_randcase
                | KW_randsequence
                | KW_restrict
                | KW_wait_order
                | APOSTROPHE
                | PLUS2
                | DASH2
        ) || self.kind().is_verification_end()
            || self.at_pattern_type()
    }

    /// Whether the keyword starts a primary of IEEE 1800 (§A.8.1):
    /// `type ( ... )`, `new`, `null`, `tagged`, `this`, an assignment
    /// pattern, or a cast whose type is a keyword or `const` (§6.24).
    pub(super) fn sv_at_expr_start(&self, kind: SyntaxKind) -> bool {
        self.is_sv()
            && match kind {
                KW_type | KW_new | KW_null | KW_tagged | KW_this | KW_super | APOSTROPHE => true,
                KW_signed | KW_unsigned | KW_const => self.nth(1) == APOSTROPHE,
                kind => {
                    (kind.is_data_type_keyword() || kind == KW_void) && self.nth(1) == APOSTROPHE
                }
            }
    }

    /// Whether `$unit ::` stands here: the compilation-unit scope named as
    /// a `package_scope` (§A.1.9, §3.12.1). `$unit` is lexed as a system
    /// identifier.
    pub(super) fn at_unit_scope(&self) -> bool {
        self.is_sv() && self.at(SYSTEM_IDENT) && self.text() == "$unit" && self.nth(1) == COLON2
    }

    /// Whether `$root .` stands here: the root of the instance tree, with
    /// which a `hierarchical_identifier` starts (§A.9.3, §23.3.1). `$root`
    /// is lexed as a system identifier, and alone it is the name of a
    /// system task.
    pub(super) fn at_root_path(&self) -> bool {
        self.is_sv() && self.at(SYSTEM_IDENT) && self.text() == "$root" && self.nth(1) == DOT
    }

    /// The number of tokens of the `$unit ::` that opens a scoped name
    /// here: `2`, or `0` when none does.
    fn unit_scope_prefix(&self) -> usize {
        if self.at_unit_scope() {
            2
        } else {
            0
        }
    }

    /// The first name of a path scoped with `::`, the node a `PATH_NAME`:
    /// `$unit`, the compilation-unit scope (§A.1.9 `package_scope`), or an
    /// identifier.
    pub(super) fn scope_name(&mut self) {
        let part = self.start(PATH_NAME);
        if self.at_unit_scope() {
            self.bump();
        } else {
            self.name();
        }
        self.complete(part);
    }

    // ---- the compilation unit ----------------------------------------------

    /// A description of IEEE 1800 that Verilog-2005 has no form of, or an
    /// item of the compilation-unit scope (§A.1.1, §3.8.1). Returns whether
    /// the current token opens one.
    pub(super) fn sv_description(&mut self) -> bool {
        // Attribute instances belong to the declaration they precede
        // (§A.1.1), so the declaration is recognised after them; the
        // declaration's own parser reads them.
        let saved = self.pos;
        let attributed = self.at_attribute();
        if attributed {
            self.pos = self.index_after_attributes();
        }
        let start = self.sv_description_start();
        self.pos = saved;
        let Some(start) = start else {
            return false;
        };
        self.reset_suppress();
        match start {
            DescriptionStart::Class => self.class_decl(),
            DescriptionStart::Interface => self.description(INTERFACE_DECL, KW_endinterface),
            DescriptionStart::Package => self.package_decl(),
            DescriptionStart::Program => self.program_decl(),
            DescriptionStart::Checker => self.checker_decl(),
            DescriptionStart::Extern(kind) => self.extern_declaration(kind),
            DescriptionStart::Item => self.unit_item(),
        }
        true
    }

    /// What the current token opens at the compilation-unit scope, if
    /// anything.
    fn sv_description_start(&self) -> Option<DescriptionStart> {
        use DescriptionStart::*;
        if let Some((_, kind)) = self.extern_header_at(self.raw()) {
            return Some(Extern(kind));
        }
        Some(match self.kind() {
            _ if self.sv_at_class_decl() => Class,
            SEMI => Item,
            KW_interface => Interface,
            KW_package => Package,
            KW_program => Program,
            KW_checker => Checker,
            KW_clocking | KW_property | KW_sequence | KW_covergroup | KW_constraint
            | KW_virtual | KW_extern | KW_pure => Item,
            KW_timeunit | KW_timeprecision | KW_typedef | KW_import | KW_export | KW_parameter
            | KW_localparam | KW_genvar | KW_function | KW_task | KW_var | KW_const | KW_let
            | KW_bind | KW_struct | KW_union | KW_enum | KW_event | KW_nettype => Item,
            kind if kind.is_net_type() || kind.is_data_type_keyword() || kind.is_lifetime() => Item,
            IDENT | ESCAPED_IDENT | SYSTEM_IDENT if self.sv_at_declaration() => Item,
            IDENT | ESCAPED_IDENT if self.sv_at_delayed_declaration() => Item,
            _ => return None,
        })
    }

    /// An item of the compilation-unit scope: a declaration, read like an
    /// item of a body (§3.8.1).
    fn unit_item(&mut self) {
        self.body_item(SOURCE_FILE);
    }

    /// Whether a class declaration opens here: `class`, `virtual class`
    /// or `interface class` (§A.1.2).
    pub(super) fn sv_at_class_decl(&self) -> bool {
        self.at(KW_class)
            || (self.at(KW_interface) && self.nth(1) == KW_class)
            || (self.at(KW_virtual)
                && (self.nth(1) == KW_class
                    || (self.nth(1) == KW_interface && self.nth(2) == KW_class)))
    }

    /// `package [lifetime] name ; { item } endpackage [: name]` (§A.1.1, §26.1).
    fn package_decl(&mut self) {
        let mark = self.start(PACKAGE_DECL);
        self.attributes();
        self.bump();
        self.opt_lifetime();
        self.name();
        self.expect(SEMI);
        self.opt_timeunit_decls();
        while !self.at_any(&[KW_endpackage, EOF]) && !self.at_description_outside(PACKAGE_DECL) {
            self.body_item(PACKAGE_DECL);
        }
        self.expect_closing_keyword(KW_endpackage);
        self.end_label();
        self.complete(mark);
    }

    /// The optional `: name` after `endmodule`, `endpackage`,
    /// `endprimitive` or another closing keyword. The label is one
    /// identifier (§A.1.2, §A.2.7, §A.5.1): a keyword and a scoped name are
    /// none.
    pub(super) fn end_label(&mut self) {
        if self.eat(COLON) {
            self.name();
        }
    }

    /// The optional label after `endfunction`: the name of the function, or
    /// the `new` of a constructor (§A.1.9, §A.2.6).
    pub(super) fn function_end_label(&mut self) {
        if self.at(COLON) && self.nth(1) == KW_new {
            self.bump();
            self.method_name();
        } else {
            self.end_label();
        }
    }

    /// The `[ : name ]` that closes a generate block or a clocking block,
    /// which may be written without a name. A label repeats the name of what
    /// it closes (§A.4.2, §A.6.11), so one after a block with none is
    /// reported at the label.
    pub(super) fn optional_name_end_label(&mut self, named: bool, block: &str) {
        if !named && self.at(COLON) && matches!(self.nth(1), IDENT | ESCAPED_IDENT) {
            self.bump();
            self.error(format!("a closing label requires a named {block}"));
            self.name();
            return;
        }
        self.end_label();
    }

    /// `[lifetime]`: `automatic` or `static` after a module, interface,
    /// program, package or function keyword (§A.1.3, §13.4.1).
    pub(super) fn opt_lifetime(&mut self) {
        if self.kind().is_lifetime() {
            self.bump();
        }
    }

    /// The `import pkg::* ;` declarations of a module or interface header
    /// (§A.1.3).
    pub(super) fn opt_import_decls(&mut self) {
        while self.at(KW_import) && self.nth(1) != STRING {
            self.import_decl();
        }
    }

    /// The `timeunit` and `timeprecision` declarations at the start of a
    /// body (§A.1.1, §3.14.2).
    pub(super) fn opt_timeunit_decls(&mut self) {
        while self.at_any(&[KW_timeunit, KW_timeprecision]) {
            self.timeunit_decl();
        }
    }

    /// `timeunit 1ns ;`, `timeunit 1ns / 1ps ;` or `timeprecision 1ps ;`.
    fn timeunit_decl(&mut self) {
        let mark = self.start(TIMEUNIT_DECL);
        self.bump();
        self.number();
        if self.eat(SLASH) {
            self.number();
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    /// `import pkg::* , pkg::item ;` (§A.2.1.1, §26.3).
    pub(super) fn import_decl(&mut self) {
        // A caller that takes `dpi_import_export` reads it itself, so one
        // that arrives here is misplaced. The whole declaration is read
        // after the report, so that what follows it is read as written.
        if self.nth(1) == STRING {
            self.error(misplaced_dpi("import"));
            return self.dpi_import_decl();
        }
        let mark = self.start(IMPORT_DECL);
        self.bump();
        loop {
            self.package_import_item();
            if !self.eat(COMMA) {
                break;
            }
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    /// `pkg::*` or `pkg::item`: one `package_import_item` (§A.2.1.1), read
    /// by both an import and an export.
    fn package_import_item(&mut self) {
        let item = self.start(IMPORT_ITEM);
        self.unqualified_name();
        self.expect(COLON2);
        if !self.eat(STAR) {
            self.unqualified_name();
        }
        self.complete(item);
    }

    /// `export *::* ;` or `export pkg::* , pkg::item ;` of a package
    /// (§A.1.1 package_export_declaration, §26.6).
    pub(super) fn export_decl(&mut self) {
        if self.nth(1) == STRING {
            self.error(misplaced_dpi("export"));
            return self.dpi_export_decl();
        }
        let mark = self.start(EXPORT_DECL);
        self.bump();
        if self.eat(STAR) {
            self.expect(COLON2);
            self.expect(STAR);
        } else {
            loop {
                self.package_import_item();
                if !self.eat(COMMA) {
                    break;
                }
            }
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    /// A path consisting of one simple or escaped identifier.
    fn unqualified_name(&mut self) {
        let path = self.start(PATH_EXPR);
        let part = self.start(PATH_NAME);
        self.name();
        self.complete(part);
        self.complete(path);
    }

    /// A name with the scope that may qualify it: `pkg::item` or
    /// `$unit::item` (§6.20.2 `ps_or_hierarchical_identifier`). Only the
    /// first name is a scope a type or a class is named in.
    pub(super) fn scoped_name(&mut self) {
        let path = self.start(PATH_EXPR);
        self.scope_name();
        while self.eat(COLON2) {
            let part = self.start(PATH_NAME);
            self.name();
            self.complete(part);
        }
        self.complete(path);
    }

    // ---- data types ----------------------------------------------------------

    /// A data type (§A.2.2.1). A type that is one keyword is laid out as
    /// Verilog-2005 lays out `reg`: the keyword, its signing and its packed
    /// dimensions directly in the declaration. `event` is a data type too,
    /// with neither signing nor dimension (§15.5). Every other type is a
    /// [`DATA_TYPE`] node: a struct, a union, an enum, a type named by an
    /// identifier or `type ( expression )`, with its packed dimensions.
    pub(super) fn sv_data_type(&mut self) {
        match self.kind() {
            kind if kind.is_data_type_keyword() => {
                self.bump();
                self.opt_signing();
                self.packed_dimensions();
            }
            KW_event => self.bump(),
            KW_struct | KW_union | KW_enum => {
                let mark = self.start(DATA_TYPE);
                self.struct_union_or_enum();
                self.packed_dimensions();
                self.complete(mark);
            }
            KW_type if self.nth(1) == LPAREN => {
                let mark = self.start(DATA_TYPE);
                self.type_expr();
                self.packed_dimensions();
                self.complete(mark);
            }
            KW_virtual => {
                let mark = self.start(DATA_TYPE);
                self.virtual_type();
                self.complete(mark);
            }
            IDENT | ESCAPED_IDENT => {
                let mark = self.start(DATA_TYPE);
                self.named_type();
                self.complete(mark);
            }
            // `$unit::T`: a type named in the compilation-unit scope.
            SYSTEM_IDENT if self.at_unit_scope() => {
                let mark = self.start(DATA_TYPE);
                self.named_type();
                self.complete(mark);
            }
            _ => self.error("expected a data type"),
        }
    }

    /// A type named by an identifier, with the class scope and the
    /// parameter values a class type may carry: `pkg::C #(T) [3:0]`
    /// (§A.2.2.1 `class_type`).
    pub(super) fn named_type(&mut self) {
        // A class type with its parameter values is a node of its own; a
        // plain name, scoped or not, stays the type's own path.
        if self.sv_at_class_type() {
            self.class_type();
        } else {
            self.scoped_name();
        }
        self.packed_dimensions();
    }

    /// Whether a parameter value assignment `#( ... )` follows the scoped
    /// name that starts here, making the type a class type.
    fn sv_at_class_type(&self) -> bool {
        let mut index = self.ahead(self.unit_scope_prefix());
        loop {
            if !matches!(self.tokens[index].kind, IDENT | ESCAPED_IDENT) {
                return false;
            }
            index = self.after(index);
            if self.tokens[index].kind != COLON2 {
                return self.at_param_values(index);
            }
            index = self.after(index);
        }
    }

    /// Whether a parameter value assignment `#( ... )` starts at `index`.
    fn at_param_values(&self, index: usize) -> bool {
        self.tokens[index].kind == HASH && self.tokens[self.after(index)].kind == LPAREN
    }

    /// A `virtual` class type or a `virtual interface` as a type (§A.2.2.1
    /// `virtual_interface`, §25.9): `virtual [interface] ifc [#( values )]
    /// [. modport]`.
    fn virtual_type(&mut self) {
        let mark = self.start(CLASS_TYPE);
        self.bump();
        if self.eat(KW_class) {
            self.class_type_name();
        } else {
            self.eat(KW_interface);
            self.unqualified_name();
        }
        if self.at(HASH) && self.nth(1) == LPAREN {
            self.param_value_assignment();
        }
        // The modport of a virtual interface: `virtual bus.slave`, or a
        // second name with the declared name still to come.
        if self.eat(DOT)
            || (self.at_any(&[IDENT, ESCAPED_IDENT])
                && matches!(self.nth(1), IDENT | ESCAPED_IDENT))
        {
            self.name();
        }
        self.complete(mark);
        self.packed_dimensions();
    }

    /// A data type, or none: the implicit data type `[ signing ] {
    /// packed_dimension }` of a port or a parameter whose type is left out
    /// (§A.2.2.1 `data_type_or_implicit`). An identifier is a type only
    /// when a declared name stands after it; alone it is the name.
    pub(super) fn sv_data_type_or_implicit(&mut self) {
        if self.sv_at_data_type() {
            self.sv_data_type();
        } else {
            self.opt_signing();
            self.packed_dimensions();
        }
    }

    /// Whether the current token is a data type (§A.2.2.1) followed by a
    /// declared name, for the lookahead of a declaration. `$unit ::` opens
    /// the name of a type as a package does (§A.1.9).
    pub(super) fn sv_at_data_type(&self) -> bool {
        match self.kind() {
            kind if kind.is_data_type_keyword() => true,
            KW_event => true,
            KW_struct | KW_union | KW_enum => true,
            KW_type => self.nth(1) == LPAREN,
            KW_virtual => true,
            IDENT | ESCAPED_IDENT | SYSTEM_IDENT => self.sv_at_type_name(),
            _ => false,
        }
    }

    /// Whether an identifier here names a type: a declared name, a scope
    /// or a packed dimension stands after it (§A.2.2.1 `type_identifier`).
    /// The name may open with `$unit ::`, which the type's identifier
    /// follows (§A.1.9 `package_scope`); another system identifier is no
    /// type.
    pub(super) fn sv_at_type_name(&self) -> bool {
        if self.at(SYSTEM_IDENT) && !self.at_unit_scope() {
            return false;
        }
        let n = self.unit_scope_prefix();
        match self.nth(n + 1) {
            IDENT | ESCAPED_IDENT | COLON2 => true,
            HASH | LBRACKET => self
                .after_named_type()
                .is_some_and(|(end, _)| matches!(self.tokens[end].kind, IDENT | ESCAPED_IDENT)),
            _ => false,
        }
    }

    /// `{ packed_dimension }`: the `[msb:lsb]` ranges after a type (§A.2.2.1).
    pub(super) fn packed_dimensions(&mut self) {
        while self.at(LBRACKET) {
            self.dimension();
        }
    }

    /// `{ unpacked_dimension }`: the dimensions after a declared name:
    /// `[msb:lsb]`, `[size]`, `[]`, `[$]`, `[$:bound]`, `[*]` or the index
    /// type of an associative array in brackets (§A.2.2.1).
    pub(super) fn unpacked_dimensions(&mut self) {
        while self.at(LBRACKET) {
            let mark = self.start(UNPACKED_DIMENSION);
            self.bump();
            match self.kind() {
                RBRACKET => {}
                DOLLAR => {
                    self.bump();
                    if self.eat(COLON) {
                        self.expr();
                    }
                }
                STAR => self.bump(),
                KW_struct | KW_union | KW_enum => self.sv_data_type(),
                kind if kind.is_data_type_keyword()
                    && !matches!(self.nth(1), EQ | COLON | APOSTROPHE) =>
                {
                    self.bump();
                    self.opt_signing();
                    self.packed_dimensions();
                }
                _ => {
                    self.expr();
                    if self.eat(COLON) {
                        self.expr();
                    }
                }
            }
            self.expect(RBRACKET);
            self.complete(mark);
        }
    }

    /// A struct, a union or an enum, each a node of its own kind
    /// (§A.2.2.1, §7.2, §7.3, §6.19).
    fn struct_union_or_enum(&mut self) {
        if self.at(KW_enum) {
            self.enum_decl();
        } else {
            self.struct_union(if self.at(KW_struct) {
                STRUCT_DECL
            } else {
                UNION_DECL
            });
        }
    }

    /// `struct [packed [signing]] { member {member} }` or `union [tagged]
    /// [packed [signing]] { member {member} }` (§A.2.2.1, §7.2, §7.3). The
    /// keyword alone is no data type: `typedef_decl` reads the forward
    /// declaration of one.
    fn struct_union(&mut self, kind: SyntaxKind) {
        let mark = self.start(kind);
        self.bump();
        // Only a union is tagged; the typing of a struct reports one that is.
        self.eat(KW_tagged);
        if self.eat(KW_packed) {
            self.opt_signing();
        }
        if self.at_any(&[KW_tagged, KW_packed]) {
            // Out of its place or written twice: reported once, and read.
            self.expect(LBRACE);
            while self.eat(KW_tagged) || self.eat(KW_packed) {
                self.opt_signing();
            }
        }
        if !self.at(LBRACE) {
            self.expect(LBRACE);
            self.complete(mark);
            return;
        }
        self.bump();
        if self.at(RBRACE) {
            self.error("expected a member in the braces of a struct or a union");
        }
        while !self.at_any(&[RBRACE, EOF]) {
            let before = self.raw();
            self.struct_member();
            if self.raw() == before {
                break;
            }
        }
        self.expect(RBRACE);
        self.complete(mark);
    }

    /// One `data_type name {, name} ;` of a struct or a union, whose type
    /// may be `void` (§A.2.2.1 `struct_union_member`).
    fn struct_member(&mut self) {
        let mark = self.start(STRUCT_MEMBER);
        self.operand_attributes();
        // The `rand` and `randc` of a member that is randomized (§18.x).
        while self.at(KW_rand) || self.at(KW_randc) {
            self.bump();
        }
        if self.at(KW_void) {
            self.bump();
        } else {
            self.sv_data_type();
        }
        self.decl_items(Self::variable_initializer);
        self.expect(SEMI);
        self.complete(mark);
    }

    /// `enum [base_type] { name [ [range] ] [= value] {, ...} }`
    /// (§A.2.2.1, §6.19), with at least one name and one after each comma.
    fn enum_decl(&mut self) {
        let mark = self.start(ENUM_DECL);
        self.bump();
        // A name that neither `{` nor the rest of a type follows is the
        // declared one, in an enum without its braces.
        let declared = self.at_any(&[IDENT, ESCAPED_IDENT])
            && self.nth(1) != LBRACE
            && !self.sv_at_type_name()
            && self.nth(1) != LBRACKET;
        if !self.at(LBRACE) && !declared {
            let base = self.start(DATA_TYPE);
            self.sv_data_type();
            self.complete(base);
        }
        if !self.at(LBRACE) {
            self.expect(LBRACE);
            self.complete(mark);
            return;
        }
        self.bump();
        if self.at(RBRACE) {
            self.error("expected a name in the braces of an enum");
        }
        while !self.at_any(&[RBRACE, EOF]) {
            self.enum_name();
            if !self.eat(COMMA) {
                break;
            }
            if self.at(RBRACE) {
                self.error("expected an enum name after `,`");
            }
        }
        self.expect(RBRACE);
        self.complete(mark);
    }

    fn enum_name(&mut self) {
        let mark = self.start(ENUM_NAME);
        self.name();
        if self.at(LBRACKET) {
            self.dimension();
        }
        if self.eat(EQ) {
            self.expr();
        }
        self.complete(mark);
    }

    /// `type ( expression )`: the type of an expression (§A.2.2.1, §6.23).
    fn type_expr(&mut self) {
        let mark = self.start(TYPE_EXPR);
        self.expect(KW_type);
        self.expect(LPAREN);
        // A parameter actual likewise accepts either a data type or an expression.
        self.param_value();
        self.expect(RPAREN);
        self.complete(mark);
    }

    /// `typedef data_type name {dimension} ;` (§A.2.1.3, §6.18), or the
    /// forward declaration of a type by its name alone (§6.18).
    pub(super) fn typedef_decl(&mut self) {
        let mark = self.start(TYPEDEF_DECL);
        self.bump();
        if self.at_any(&[IDENT, ESCAPED_IDENT]) && self.nth(1) == SEMI {
            self.name();
            self.expect(SEMI);
            self.complete(mark);
            return;
        }
        // `typedef class C ;` and `typedef interface class C ;`: a class
        // that is declared later (§8.27).
        if self.sv_at_class_decl() && self.sv_at_forward_class() {
            if !self.eat(KW_class) {
                self.bump();
                self.bump();
            }
            self.name();
            self.expect(SEMI);
            self.complete(mark);
            return;
        }
        if self.at_any(&[KW_struct, KW_union, KW_enum])
            && matches!(self.nth(1), IDENT | ESCAPED_IDENT)
            && self.nth(2) == SEMI
        {
            self.forward_struct_union_or_enum();
        } else {
            self.sv_data_type();
        }
        self.name();
        self.unpacked_dimensions();
        self.expect(SEMI);
        self.complete(mark);
    }

    /// The `struct`, `union` or `enum` of `typedef struct name ;`, the
    /// forward declaration of a type that is defined later (§6.18). Only a
    /// `typedef` has this form (§A.2.1.3), with the keyword alone, in the
    /// nodes of a type without a body.
    fn forward_struct_union_or_enum(&mut self) {
        let ty = self.start(DATA_TYPE);
        let mark = self.start(match self.kind() {
            KW_struct => STRUCT_DECL,
            KW_union => UNION_DECL,
            _ => ENUM_DECL,
        });
        self.bump();
        self.complete(mark);
        self.complete(ty);
    }

    /// Whether a forward declaration of a class stands after `typedef`:
    /// `class name ;` or `interface class name ;`.
    fn sv_at_forward_class(&self) -> bool {
        let name = if self.at(KW_class) { 1 } else { 2 };
        matches!(self.nth(name), IDENT | ESCAPED_IDENT)
    }

    // ---- declarations --------------------------------------------------------

    /// A data declaration (§A.2.1.1): `[const] [var] [lifetime]
    /// data_type name {dimension} [= value] {, ...} ;`, in a
    /// [`VAR_DECL`] node.
    pub(super) fn sv_data_declaration(&mut self) {
        let mark = self.start(VAR_DECL);
        self.sv_data_declaration_body(true);
        self.expect(SEMI);
        self.complete(mark);
    }

    /// The data declaration without the `;` that ends it. A `var` may
    /// stand without a data type, which is then implicit (§A.2.1.1
    /// `var_data_type`), in a body. The header of a `for` requires a data
    /// type, and an expression as the initializer of each name, gives its
    /// names no dimensions, and its list of names ends before a comma that
    /// the next declaration of the header follows (§12.7.1, Annex A.6.8).
    pub(super) fn sv_data_declaration_body(&mut self, in_body: bool) {
        let mut var = false;
        while self.at_any(&[KW_const, KW_var]) || self.kind().is_lifetime() {
            var |= self.at(KW_var);
            self.bump();
        }
        if var && in_body {
            self.sv_data_type_or_implicit();
        } else {
            self.sv_data_type();
        }
        if in_body {
            self.decl_items(Self::variable_initializer);
        } else {
            self.decl_items_until(
                Self::for_variable_initializer,
                Self::at_comma_before_for_variable_declaration,
            );
        }
    }

    /// A declaration whose type is named by an identifier: `pkg::type
    /// [range] names ;` (§A.2.1.1), its type in a [`DATA_TYPE`] node.
    pub(super) fn sv_typed_decl(&mut self) {
        let mark = self.start(VAR_DECL);
        self.sv_data_type();
        // The delay of a net of a user-defined nettype (§A.2.1.3).
        if self.at(HASH) {
            self.delay();
        }
        self.decl_items(Self::variable_initializer);
        self.expect(SEMI);
        self.complete(mark);
    }

    /// Whether a declaration with a delay after its type starts here, `nt
    /// #5 d ;` (§A.2.1.3 `net_declaration` of a `nettype_identifier`). No
    /// instantiation is read so: its instance name is followed by `(`. A
    /// delay written `#( ... )` is read as the parameter values of a type.
    fn sv_at_delayed_declaration(&self) -> bool {
        let Some((hash, _)) = self.after_named_type() else {
            return false;
        };
        let mut index = self.after(hash);
        if self.tokens[hash].kind != HASH || self.tokens[index].kind == LPAREN {
            return false;
        }
        // The delay: a number with its time unit, or a name, in a package or
        // the compilation unit.
        if matches!(self.tokens[index].kind, INT_NUMBER | REAL_NUMBER) {
            index = self.after(index);
            if self.tokens[index].kind == TIME_UNIT {
                index = self.after(index);
            }
        } else {
            index = self.after(index);
            while self.tokens[index].kind == COLON2 {
                index = self.after(self.after(index));
            }
        }
        matches!(self.tokens[index].kind, IDENT | ESCAPED_IDENT)
            && matches!(
                self.tokens[self.after_brackets(self.after(index))].kind,
                SEMI | COMMA | EQ
            )
    }

    /// A net declaration's data type (§A.2.1.1): `wire logic [7:0] w`,
    /// `wire my_t w`, or the implicit `[7:0]` of Verilog-2005.
    pub(super) fn sv_net_data_type(&mut self) {
        self.sv_data_type_or_implicit();
    }

    /// The assignments of a body parameter declaration (§A.2.1.1).
    pub(super) fn sv_param_assigns(&mut self) {
        let mut type_param = self.sv_param_type_assign(false, false);
        while self.eat(COMMA) && !self.at_any(&[SEMI, EOF, RPAREN]) {
            type_param = self.sv_param_type_assign(type_param, false);
        }
    }

    /// A parameter assignment with its optional type. The result tells the
    /// list whether a bare name after the comma continues a type declaration.
    pub(super) fn sv_param_type_assign(&mut self, type_param: bool, in_header: bool) -> bool {
        let explicit_type =
            self.at(KW_type) && !matches!(self.nth(1), LPAREN | APOSTROPHE | COLON2);
        let continued_type =
            type_param && self.at_any(&[IDENT, ESCAPED_IDENT]) && !self.sv_at_type_name();
        if explicit_type || continued_type {
            if explicit_type {
                self.bump();
            }
            let mark = self.start(PARAM_ASSIGN);
            self.name();
            self.unpacked_dimensions();
            if !in_header || !self.at_any(&[COMMA, RPAREN]) {
                self.expect(EQ);
                let data_type = self.start(DATA_TYPE);
                self.sv_data_type();
                self.complete(data_type);
            }
            self.complete(mark);
            true
        } else {
            self.sv_data_type_or_implicit();
            self.param_assign(in_header);
            false
        }
    }

    /// `nettype data_type name [dimension] [with [function|task] [data_type]
    /// name [ ( ports ) ]] ;` (§A.2.1.1, §6.6.7).
    pub(super) fn nettype_decl(&mut self) {
        let mark = self.start(NETTYPE_DECL);
        self.bump();
        self.sv_data_type();
        self.name();
        self.unpacked_dimensions();
        if self.eat(KW_with) {
            if self.at(KW_function) || self.at(KW_task) {
                self.bump();
            }
            if self.at_paren_expr() {
                self.tf_header_ports();
            } else if self
                .after_type_path()
                .is_some_and(|(end, _)| self.tokens[end].kind == SEMI)
            {
                // `[package_scope | class_scope] tf_identifier`.
                self.named_type();
            } else {
                if !self.at_any(&[IDENT, ESCAPED_IDENT]) || self.nth(1) != SEMI {
                    self.sv_data_type_or_implicit();
                }
                self.name();
                if self.at_paren_expr() {
                    self.tf_header_ports();
                }
            }
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    /// `let name ( ports ) = expression ;` (§11.12).
    pub(super) fn let_decl(&mut self) {
        let mark = self.start(LET_DECL);
        self.bump();
        self.name();
        if self.at_paren_expr() {
            self.let_ports();
        }
        self.expect(EQ);
        self.expr();
        self.expect(SEMI);
        self.complete(mark);
    }

    /// The port list of a `let` (§A.2.11 `let_port_item`): `[ data_type |
    /// untyped ] name { unpacked_dimension } [= expression]`. A formal has
    /// no direction and no `var`, and one that writes no type is untyped
    /// (§11.12).
    fn let_ports(&mut self) {
        let list = self.start(ARG_LIST);
        self.expect(LPAREN);
        while !self.at_any(&[RPAREN, EOF]) {
            self.reset_suppress();
            let port = self.start(TF_PORT);
            self.attributes();
            // What `sv_tf_port` reads before a type, `const ref` and `var`
            // included, is refused here at its first word.
            if self.kind().is_port_direction() || self.at(KW_const) && self.nth(1) == KW_ref {
                self.error("a formal argument of a `let` has no direction");
                if self.at(KW_const) {
                    self.bump();
                }
                self.bump();
                // `ref var` is one mistake: the `var` goes unreported.
                self.eat(KW_var);
            } else if self.at(KW_var) {
                self.error("a formal argument of a `let` is not declared with `var`");
                self.bump();
            }
            if self.at(KW_untyped) {
                self.bump();
            } else {
                self.sv_data_type_or_implicit();
            }
            let item = self.start(DECL_ITEM);
            self.name();
            self.unpacked_dimensions();
            if self.eat(EQ) {
                self.expr();
            }
            self.complete(item);
            self.complete(port);
            if !self.eat(COMMA) {
                break;
            }
        }
        self.expect(RPAREN);
        self.complete(list);
    }

    /// `bind bind_target_scope [ : bind_target_instance_list ]
    /// bind_instantiation ;` or `bind bind_target_instance
    /// bind_instantiation ;` (§23.11, Syntax 23-9). The first name is a
    /// target scope or a target instance, a hierarchical identifier with
    /// its constant bit select; which one it is, the standard says by what
    /// the name resolves to, so the tree keeps every name and name
    /// resolution reads them. The instantiation is laid out as any other
    /// one, without its `;`.
    fn bind_decl(&mut self) {
        let mark = self.start(BIND_DECL);
        self.bump();
        self.event_path();
        if self.eat(COLON) {
            loop {
                self.event_path();
                if !self.eat(COMMA) {
                    break;
                }
            }
        }
        let instantiation = self.start(INSTANTIATION);
        self.instantiated_name();
        self.instantiation_body(false);
        self.complete(instantiation);
        self.expect(SEMI);
        self.complete(mark);
    }

    // ---- ports ---------------------------------------------------------------

    /// One element of a port list (§A.1.3 `ansi_port_declaration`), or a
    /// non-ANSI port: `input var logic [7:0] name [3:0] = '0`, the
    /// interface port `bus.slave name`, `.name([expr])`, `{a, b}` or a name.
    /// Once a declaration establishes an ANSI list, a bare name inherits
    /// its header and introduces another declarator (§23.2.2.2).
    pub(super) fn sv_port_or_decl(&mut self, ansi: &mut bool) {
        self.attributes();
        let has_direction = self.kind().is_port_direction();
        if self.at(KW_interface) || self.sv_at_modport_name() {
            *ansi = true;
            let mark = self.start(PORT_DECL);
            // `interface [.modport] port` or `bus.modport port`.
            if !self.eat(KW_interface) {
                self.name();
            }
            if self.eat(DOT) {
                self.name();
            }
            self.sv_header_port_item();
            self.complete(mark);
        } else if has_direction
            || self.kind().is_net_type()
            || self.at_any(&[KW_var, KW_signed, KW_unsigned, LBRACKET])
            || self.sv_at_data_type()
            || (*ansi && self.at_any(&[IDENT, ESCAPED_IDENT]))
        {
            *ansi = true;
            let mark = self.start(PORT_DECL);
            if has_direction {
                self.bump();
            }
            if has_direction && self.eat(DOT) {
                // `dir . name ( [expression] )`: the port is declared elsewhere.
                self.port_name_and_value();
            } else {
                self.port_data_type();
                self.sv_header_port_item();
            }
            self.complete(mark);
        } else {
            self.non_ansi_port();
        }
    }

    /// The name, dimensions and optional default of an ANSI port.
    fn sv_header_port_item(&mut self) {
        let item = self.start(DECL_ITEM);
        self.name();
        self.unpacked_dimensions();
        if self.eat(EQ) {
            self.expr();
        }
        self.complete(item);
    }

    /// Whether an interface and modport precede the port name, as in
    /// `bus.slave port` (§A.1.3).
    fn sv_at_modport_name(&self) -> bool {
        self.at_any(&[IDENT, ESCAPED_IDENT])
            && self.nth(1) == DOT
            && matches!(self.nth(2), IDENT | ESCAPED_IDENT)
            && matches!(self.nth(3), IDENT | ESCAPED_IDENT)
    }

    /// A port of an interface declared in a body: `bus.modport p, q ;`
    /// (§A.1.3 `interface_port_declaration`), read as the header reads
    /// `bus.modport p` in its port list.
    fn interface_port_decl(&mut self) {
        let mark = self.start(PORT_DECL);
        self.name();
        self.bump();
        self.name();
        self.sv_header_port_item();
        while self.eat(COMMA) {
            self.sv_header_port_item();
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    /// Whether the `n`-th token ahead opens a port name: `.name` or a
    /// name.
    fn nth_is_port_name(&self, n: usize) -> bool {
        matches!(self.nth(n), DOT | IDENT | ESCAPED_IDENT)
    }

    /// The type of a port: a net type, `var` with a data type, an explicit
    /// data type, or an implicit data type (§A.1.3).
    pub(super) fn port_data_type(&mut self) {
        if self.kind().is_net_type() {
            let net = self.start(NET_TYPE);
            self.bump();
            self.complete(net);
            self.sv_net_data_type();
        } else {
            self.eat(KW_var);
            self.sv_data_type_or_implicit();
        }
    }

    /// A port declaration in a body: `input [net_type | var] [data_type |
    /// implicit] names ;` (§A.1.3, §23.2.2.3).
    pub(super) fn sv_port_decl(&mut self) {
        let mark = self.start(PORT_DECL);
        self.bump();
        self.port_data_type();
        self.decl_items(Self::expr);
        self.expect(SEMI);
        self.complete(mark);
    }

    /// `modport name ( ports ) {, name ( ports )}` (§A.1.2, §25.7). Each
    /// port is one `direction name {, name}` or `.name([expr])` group, an
    /// imported or exported task or function, or a clocking block's name
    /// after its keyword (§A.2.9 `modport_clocking_declaration`).
    fn modport_decl(&mut self) {
        let mark = self.start(MODPORT_DECL);
        self.bump();
        loop {
            let item = self.start(MODPORT_ITEM);
            self.name();
            let list = self.start(ARG_LIST);
            self.expect(LPAREN);
            while !self.at_any(&[RPAREN, EOF]) {
                let before = self.raw();
                self.begin_item();
                self.modport_port();
                let comma = self.eat(COMMA);
                if !comma && self.raw() == before {
                    break;
                }
            }
            self.expect(RPAREN);
            self.complete(list);
            self.complete(item);
            if !self.eat(COMMA) {
                break;
            }
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    fn modport_port(&mut self) {
        let mark = self.start(MODPORT_PORT);
        self.attributes();
        if self.at(KW_import) || self.at(KW_export) {
            self.bump();
            let is_function = self.at(KW_function);
            if is_function || self.at(KW_task) {
                self.bump();
            }
            // `import function void f()`: the return type of a method
            // prototype (§25.5.4), before the name.
            if is_function && (self.at(KW_void) || self.sv_at_data_type()) {
                self.function_return_type();
            }
            if !self.at(COMMA) && !self.at(RPAREN) {
                self.name();
                if self.at_paren_expr() {
                    self.tf_header_ports();
                }
            }
        } else if self.at(KW_clocking) {
            // `clocking name`: the clocking block the modport uses (§A.2.9
            // `modport_clocking_declaration ::= clocking clocking_identifier`).
            // The block itself is not read (§14); its name is kept.
            self.bump();
            self.name();
        } else if self.kind().is_port_direction() {
            self.bump();
            if self.kind().is_net_type() || self.at(KW_var) || self.sv_at_data_type() {
                self.port_data_type();
            }
            loop {
                let before = self.raw();
                let item = self.start(DECL_ITEM);
                if self.at(DOT) {
                    self.bump();
                    self.port_name_and_value();
                } else {
                    self.name();
                    self.unpacked_dimensions();
                }
                self.complete(item);
                // A comma continues the group only with another name.
                if self.raw() == before || !self.at(COMMA) || !self.nth_is_port_name(1) {
                    break;
                }
                self.bump();
            }
        } else {
            // A name alone, which the productions of §A.2.9 write only
            // after a direction; Verilator takes it as a port, so it is
            // read rather than reported.
            self.name();
        }
        self.complete(mark);
    }

    // ---- functions and tasks --------------------------------------------------

    /// The return type of a function: a data type, the implicit data type
    /// of Verilog-2005, or `void` (§A.2.3, §13.4).
    pub(super) fn function_return_type(&mut self) {
        if self.at(KW_void) {
            self.bump();
        } else if self.at_any(&[IDENT, ESCAPED_IDENT]) || self.at_unit_scope() {
            // A named return type (including its dimensions) must be followed
            // by the method name. With an implicit return, the path here is
            // the method name itself, as in `function $unit::C::f();`.
            if self.after_named_type().is_some_and(|(end, _)| {
                matches!(self.tokens[end].kind, IDENT | ESCAPED_IDENT | SYSTEM_IDENT)
            }) {
                self.sv_data_type();
            }
        } else {
            self.sv_data_type_or_implicit();
        }
    }

    /// One port of a task or function (§A.2.3 `tf_port_item`):
    /// `[input | output | inout | ref | const ref] [var] [data_type_or_implicit]
    /// name {dimension} [= constant_expression]`.
    pub(super) fn sv_tf_port(&mut self, in_header: bool) {
        let mark = self.start(TF_PORT);
        self.attributes();
        match self.kind() {
            KW_input | KW_output | KW_inout | KW_ref => self.bump(),
            KW_const if self.nth(1) == KW_ref => {
                self.bump();
                self.bump();
            }
            // The first port in a body declaration starts with its
            // direction. A later port can inherit it.
            _ => {}
        }
        self.eat(KW_var);
        self.sv_data_type_or_implicit();
        let item = self.start(DECL_ITEM);
        self.name();
        self.unpacked_dimensions();
        self.tf_port_default(in_header);
        self.complete(item);
        self.complete(mark);
    }

    /// The declarations at the start of a block (§9.8.1): a parameter, a
    /// localparam, a data declaration, a typedef, an import or a `let`.
    /// A name that begins a statement is not one. An attribute instance
    /// belongs to the declaration it precedes (§A.2.8), which keeps it; one
    /// before the first statement stays with the statement (§A.6.4).
    pub(super) fn sv_block_declarations(&mut self, allow_ports: bool) {
        loop {
            let before = self.raw();
            self.reset_suppress();
            let Some(start) = self.sv_block_item_start(allow_ports) else {
                break;
            };
            let item = self.start(BLOCK_ITEM);
            self.attributes();
            match start {
                BlockItemStart::Port => self.tf_body_ports(),
                BlockItemStart::Parameter => self.param_decl(),
                BlockItemStart::Typedef => self.typedef_decl(),
                BlockItemStart::Import => self.import_decl(),
                BlockItemStart::Let => self.let_decl(),
                BlockItemStart::Event => self.simple_decl(EVENT_DECL),
                BlockItemStart::Data => self.sv_data_declaration(),
                BlockItemStart::DataType => self.var_decl(),
                BlockItemStart::Named => self.sv_typed_decl(),
            }
            self.complete(item);
            if self.raw() == before {
                break;
            }
        }
    }

    /// What the current token opens as a block item declaration, if
    /// anything. Attribute instances belong to the declaration they
    /// precede (§A.2.8), so it is recognised after them, as a description
    /// is at the compilation-unit scope; the declaration's own parser
    /// reads them, and an instance before a statement is left to it.
    fn sv_block_item_start(&mut self, allow_ports: bool) -> Option<BlockItemStart> {
        use BlockItemStart::*;
        let saved = self.pos;
        if self.at_attribute() {
            self.pos = self.index_after_attributes();
        }
        let start = match self.kind() {
            // `int'{a, b} = c;` and `type(c)'{a, b} = c;` are statements,
            // whose target is an assignment pattern of that type (A.8.5).
            _ if self.at_pattern_type() => None,
            KW_input | KW_output | KW_inout | KW_ref if allow_ports => Some(Port),
            KW_const if allow_ports && self.nth(1) == KW_ref => Some(Port),
            KW_parameter | KW_localparam => Some(Parameter),
            KW_typedef => Some(Typedef),
            KW_import => Some(Import),
            KW_let => Some(Let),
            KW_event => Some(Event),
            KW_var | KW_const | KW_static | KW_automatic | KW_struct | KW_union | KW_enum => {
                Some(Data)
            }
            KW_type if self.nth(1) == LPAREN => Some(Data),
            KW_virtual => Some(Data),
            kind if kind.is_data_type_keyword() => Some(DataType),
            IDENT | ESCAPED_IDENT | SYSTEM_IDENT if self.sv_at_declaration() => Some(Named),
            _ => None,
        };
        self.pos = saved;
        start
    }

    // ---- items ----------------------------------------------------------------

    /// An item of a module, interface, package or generate block that only
    /// IEEE 1800 has, after its attributes (§A.4.1, §A.4.2). Returns whether
    /// the current token opens one.
    pub(super) fn sv_item(&mut self) -> bool {
        match self.kind() {
            // Before the data declaration `static`: `static constraint C::c`.
            _ if self.at_constraint_decl() => self.constraint_decl(),
            SEMI => self.bump(),
            KW_typedef => self.typedef_decl(),
            // `import "DPI-C"` and `export "DPI-C"` name the direct
            // programming interface (§35); an import of a package does not.
            KW_import if self.nth(1) != STRING => self.import_decl(),
            KW_import => self.dpi_import_decl(),
            KW_export if self.nth(1) != STRING => self.export_decl(),
            KW_export => self.dpi_export_decl(),
            KW_timeunit | KW_timeprecision => self.timeunit_decl(),
            KW_nettype => self.nettype_decl(),
            KW_let => self.let_decl(),
            KW_bind => self.bind_decl(),
            KW_program => self.program_decl(),
            KW_modport => self.modport_decl(),
            KW_var | KW_const | KW_static | KW_automatic | KW_struct | KW_union | KW_enum => {
                self.sv_data_declaration()
            }
            KW_type if self.nth(1) == LPAREN => self.sv_data_declaration(),
            kind if kind.is_data_type_keyword() => self.var_decl(),
            KW_always_comb | KW_always_ff | KW_always_latch => self.process(),
            KW_final => self.final_process(),
            KW_class | KW_interface | KW_virtual if self.sv_at_class_decl() => self.class_decl(),
            KW_checker => self.checker_decl(),
            KW_clocking => self.clocking_decl(),
            KW_default if self.nth(1) == KW_clocking => self.clocking_decl(),
            KW_default if self.nth(1) == KW_disable => self.default_disable_decl(),
            KW_global if self.nth(1) == KW_clocking => self.clocking_decl(),
            KW_property => self.property_decl(),
            KW_sequence => self.sequence_decl(),
            KW_covergroup => self.covergroup_decl(),
            // A `virtual` class type or a `virtual interface` as the type
            // of a declaration (§8.21, §25.9).
            KW_virtual => self.sv_data_declaration(),
            // A concurrent assertion is an item of a body (§A.4.1), and a
            // deferred immediate assertion stands there as the references
            // read it.
            KW_assert | KW_assume | KW_cover | KW_restrict => self.assertion_after(0),
            // `label : assert property ...`: the optional label is part of
            // the assertion item (§A.6.10, §16.14).
            IDENT | ESCAPED_IDENT
                if self.nth(1) == COLON
                    && matches!(self.nth(2), KW_assert | KW_assume | KW_cover | KW_restrict) =>
            {
                self.assertion_after(2)
            }
            // An interface port declared in the body of a module whose port
            // list names it, the form without ANSI declarations:
            // `bus.slave p ;` (§A.1.3 `interface_port_declaration`).
            IDENT | ESCAPED_IDENT if self.sv_at_modport_name() => self.interface_port_decl(),
            IDENT | ESCAPED_IDENT | SYSTEM_IDENT if self.sv_at_declaration() => {
                self.sv_typed_decl()
            }
            SYSTEM_IDENT if self.at_checker_instantiation() => self.checker_instantiation(),
            IDENT | ESCAPED_IDENT if self.sv_at_delayed_declaration() => self.sv_typed_decl(),
            _ => return false,
        }
        true
    }

    /// Whether an identifier at the start of an item opens a declaration
    /// rather than an instantiation or a statement: `type name`,
    /// `pkg::type name` or `type [range] name` (§A.4.1). An
    /// instantiation's second name is followed by its array and its
    /// connections; a statement's name by an operator.
    pub(super) fn sv_at_declaration(&self) -> bool {
        let Some((name, _)) = self.after_named_type() else {
            return false;
        };
        if !matches!(self.tokens[name].kind, IDENT | ESCAPED_IDENT) {
            return false;
        }
        // The declared name's own dimensions precede what ends the item.
        let after = self.after_brackets(self.after(name));
        !matches!(self.tokens[after].kind, LPAREN | HASH)
    }

    /// A parameter argument is a type when its final name is specialized.
    /// A specialization in a qualifying scope can also occur in a value
    /// expression, as in `C#(int)::N + 1`.
    pub(super) fn sv_at_parameterized_type_argument(&self) -> bool {
        self.sv_at_class_type()
            && self.after_named_type().is_some_and(|(end, specialized)| {
                specialized && matches!(self.tokens[end].kind, COMMA | RPAREN)
            })
    }

    /// The index of the token after a scoped type name and its packed
    /// dimensions, and whether its final name has a parameter value
    /// assignment. The name may open with `$unit ::` (§A.1.9).
    fn after_named_type(&self) -> Option<(usize, bool)> {
        let (end, specialized) = self.after_type_path()?;
        Some((self.after_brackets(end), specialized))
    }

    /// The end of the name itself, before any dimensions or selects.
    fn after_type_path(&self) -> Option<(usize, bool)> {
        let mut index = self.ahead(self.unit_scope_prefix());
        loop {
            if !matches!(self.tokens[index].kind, IDENT | ESCAPED_IDENT) {
                return None;
            }
            index = self.after(index);
            let specialized = self.at_param_values(index);
            if specialized {
                index = self.after_parens(self.after(index));
            }
            if self.tokens[index].kind != COLON2 {
                return Some((index, specialized));
            }
            index = self.after(index);
        }
    }

    // ---- generate ---------------------------------------------------------------

    /// The first clause of a generate `for` (§A.4.2 `genvar_initialization`,
    /// §27.4): `genvar name = value`, `name = value`, or a type before the
    /// name as tools read it. The genvar is an identifier, which no
    /// `package_scope` precedes.
    pub(super) fn generate_init(&mut self) {
        let assign = self.start(BLOCKING_ASSIGN);
        if self.at(KW_genvar) || self.kind().is_data_type_keyword() {
            self.bump();
        }
        self.lvalue_without_unit_scope();
        self.expect(EQ);
        self.expr();
        self.complete(assign);
    }

    // ---- statements ---------------------------------------------------------------

    /// A statement only IEEE 1800 has (§A.6.1). Returns whether the current
    /// token opens one.
    pub(super) fn sv_statement(&mut self) -> bool {
        match self.kind() {
            KW_do => self.do_while_stmt(),
            KW_foreach => self.foreach_stmt(),
            KW_wait_order => self.wait_order_stmt(),
            KW_break => self.keyword_statement(BREAK_STMT),
            KW_continue => self.keyword_statement(CONTINUE_STMT),
            KW_return => self.return_stmt(),
            KW_void => {
                let mark = self.start(EXPR_STMT);
                self.expr();
                self.expect(SEMI);
                self.complete(mark);
            }
            KW_wait if self.nth(1) == KW_fork => {
                let mark = self.start(WAIT_STMT);
                self.bump();
                self.bump();
                self.expect(SEMI);
                self.complete(mark);
            }
            KW_disable if self.nth(1) == KW_fork || self.nth(1) == KW_this => {
                let mark = self.start(DISABLE_STMT);
                self.bump();
                self.bump();
                self.expect(SEMI);
                self.complete(mark);
            }
            PLUS2 | DASH2 => self.inc_dec_stmt(true),
            KW_randcase => self.randcase_stmt(),
            KW_randsequence => self.randsequence_stmt(),
            KW_clocking => self.clocking_block_stmt(),
            HASH if self.nth(1) == HASH => {
                // `## n statement`: the clock cycle delay of a clocking
                // block (§A.6.1, §14.13), laid out like `#delay statement`.
                self.statement_cycle_delay();
                self.statement_or_null();
            }
            KW_assert | KW_assume | KW_cover | KW_restrict => self.assertion_after(0),
            KW_expect => self.expect_stmt(),
            _ if self.production > 0 && self.production_statement() => {}
            // No other statement has two names side by side (§17.3); which
            // of them is a checker is left to name resolution.
            _ if self.at_checker_instantiation() => self.checker_instantiation(),
            _ => return false,
        }
        true
    }

    /// The assertion whose keyword stands `label` tokens ahead, the tokens
    /// before it being its `name :` label (none, or two).
    fn assertion_after(&mut self, label: usize) {
        let kind = self.nth(label);
        if kind == KW_restrict || matches!(self.nth(label + 1), KW_property | KW_sequence) {
            self.concurrent_assertion(kind);
        } else {
            self.immediate_assertion();
        }
    }

    fn keyword_statement(&mut self, kind: SyntaxKind) {
        let mark = self.start(kind);
        self.bump();
        self.expect(SEMI);
        self.complete(mark);
    }

    /// `wait_order ( event {, event} ) statement [else statement]` (§A.6.5,
    /// §15.5.4): the events waited for in order, then the statement that
    /// runs when they trigger in it, or alone before the `else` statement
    /// that runs when one triggers out of turn.
    fn wait_order_stmt(&mut self) {
        let mark = self.start(WAIT_ORDER_STMT);
        self.bump();
        self.expect(LPAREN);
        self.event_path();
        while self.eat(COMMA) {
            self.event_path();
        }
        self.expect(RPAREN);
        if self.at(SEMI) {
            // A null action is complete: an `else` after it belongs to the
            // enclosing `if` (§A.6.9).
            self.statement_or_null();
        } else if self.eat(KW_else) {
            self.statement_or_null();
        } else {
            self.statement_or_null();
            if self.eat(KW_else) {
                self.statement_or_null();
            }
        }
        self.complete(mark);
    }

    /// A hierarchical event name whose components may be selected, as in
    /// `$root.top.u[0].ready` (§A.9.3), or an event the compilation unit
    /// declares, `$unit::e` (§A.1.9, §3.12.1). `$root` and `$unit` are read
    /// in IEEE 1800 alone.
    pub(super) fn event_path(&mut self) {
        let mark = self.start(PATH_EXPR);
        if self.at_unit_scope() {
            let unit = self.start(PATH_NAME);
            self.bump();
            self.complete(unit);
            self.expect(COLON2);
        } else if self.at_root_path() {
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
            while self.at(LBRACKET) {
                self.select();
            }
            if !self.eat(DOT) {
                break;
            }
        }
        self.complete(mark);
    }

    /// `do statement while ( expression ) ;` (§A.6.1, §12.7.5).
    fn do_while_stmt(&mut self) {
        let mark = self.start(DO_WHILE_STMT);
        self.bump();
        self.statement_or_null();
        self.expect(KW_while);
        self.paren_expr();
        self.expect(SEMI);
        self.complete(mark);
    }

    /// `foreach ( array [ loop variables ] ) statement` (§A.6.1, §12.7.3).
    fn foreach_stmt(&mut self) {
        let mark = self.start(FOREACH_STMT);
        self.foreach_header();
        self.statement_or_null();
        self.complete(mark);
    }

    /// `return [expression] ;` (§A.6.1, §12.8).
    fn return_stmt(&mut self) {
        let mark = self.start(RETURN_STMT);
        self.bump();
        if !self.at(SEMI) {
            let enclosing = core::mem::replace(&mut self.in_return_or_call_args, true);
            self.expr();
            self.in_return_or_call_args = enclosing;
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    /// `lvalue ++ ;` or `++ lvalue ;` (§A.6.1, §10.5.1); `prefix` says
    /// whether the operator comes first.
    fn inc_dec_stmt(&mut self, prefix: bool) {
        let mark = self.start(INC_DEC_STMT);
        if prefix {
            self.bump();
            self.lvalue();
        } else {
            self.lvalue();
            self.bump();
        }
        self.expect(SEMI);
        self.complete(mark);
    }

    /// The optional label before a statement, `name :` (§9.3.5).
    pub(super) fn opt_statement_label(&mut self) -> Option<&'s str> {
        if self.at_any(&[IDENT, ESCAPED_IDENT]) && self.nth(1) == COLON {
            let name = self.text();
            self.name();
            self.bump();
            return Some(name);
        }
        None
    }

    /// The `unique`, `unique0` or `priority` before an `if` or a `case`
    /// (§12.4.2).
    pub(super) fn opt_uniqueness_qualifier(&mut self) {
        if self.is_sv() && self.kind().is_uniqueness_qualifier() {
            self.bump();
        }
    }

    /// The `inside` or `matches` after the selector of a `case`
    /// (§12.5.2, §12.6.1), returned as two flags.
    pub(super) fn opt_case_kind(&mut self) -> (bool, bool) {
        if self.eat(KW_inside) {
            (true, false)
        } else if self.eat(KW_matches) {
            (false, true)
        } else {
            (false, false)
        }
    }

    /// One expression of a case item under `inside`: an expression or the
    /// range `[low : high]` (§12.5.2).
    pub(super) fn case_inside_expr(&mut self) {
        if self.at(LBRACKET) && self.nth(1) != RBRACKET {
            let mark = self.start(VALUE_RANGE);
            self.bump();
            self.expr();
            self.expect(COLON);
            self.expr();
            self.expect(RBRACKET);
            self.complete(mark);
        } else {
            self.expr();
        }
    }

    /// A pattern (§A.8.4, §12.6): `tagged member [pattern]`, `.name`,
    /// `'{ ... }`, `*`, or the constant expression a pattern may be. The
    /// expression binds as tightly as an operand of `matches`: a
    /// conditional operator after it belongs to the enclosing expression,
    /// `a matches b ? x : y`.
    pub(super) fn pattern(&mut self) {
        match self.kind() {
            KW_tagged => self.tagged_pattern(),
            APOSTROPHE => {
                self.assign_pattern(true);
            }
            STAR => {
                let mark = self.start(PATTERN);
                self.bump();
                self.complete(mark);
            }
            DOT => {
                let mark = self.start(PATTERN);
                self.bump();
                if !self.eat(STAR) {
                    self.unqualified_name();
                }
                self.complete(mark);
            }
            _ => {
                if !self.enter() {
                    self.error("expression nested too deeply");
                    return;
                }
                self.flush_trivia();
                let start = self.events.len();
                self.expr_bp(9);
                self.wrap_literal(start);
                self.leave();
            }
        }
    }

    /// Whether the current token starts a pattern that is not also the
    /// start of an expression: `.name` or `.*` (§A.6.7.1).
    pub(super) fn at_binding_pattern(&self) -> bool {
        self.at(DOT) && (self.nth(1) == STAR || matches!(self.nth(1), IDENT | ESCAPED_IDENT))
    }

    /// The `&&& expression` after a case arm's pattern (§A.6.7.1, §12.6.1):
    /// its guard, in a node of its own, read to the `:` of its arm.
    pub(super) fn opt_pattern_guard(&mut self) {
        if self.at(AND3) {
            let guard = self.start(PATTERN_GUARD);
            self.bump();
            self.expr();
            self.complete(guard);
        }
    }

    /// The `&&& expression` terms after the pattern of `matches`, or after
    /// the first term of a predicate (§12.4, §12.6.3): each is a whole
    /// expression, so `a matches p &&& b || c` has the guard `b || c`, and
    /// the next `&&&` starts another term.
    pub(super) fn guard_terms(&mut self) {
        while self.at(AND3) {
            let guard = self.start(PATTERN_GUARD);
            self.bump();
            self.expr_in(ExprContext::PredicateTerm);
            self.complete(guard);
        }
    }

    /// `tagged member [pattern]` as a pattern (§A.6.7.1, §12.6.1): the
    /// member's own pattern follows unless the arm, the guard or the
    /// enclosing expression ends here.
    fn tagged_pattern(&mut self) {
        let mark = self.start(TAGGED_EXPR);
        self.bump();
        self.unqualified_name();
        if self.at(APOSTROPHE) || self.at(STAR) || self.at_binding_pattern() || self.at_expr_start()
        {
            self.pattern();
        }
        self.complete(mark);
    }

    /// The first clause of a `for` header (§A.6.8, §12.7.1): variable
    /// declarations or a list of `variable_lvalue = expression` assignments.
    pub(super) fn for_init(&mut self) {
        if self.at_for_variable_declaration() {
            self.for_variable_declarations(VAR_DECL);
            return;
        }
        self.for_assignment_list(ForClause::Initialization);
    }

    /// `for_variable_declaration { , for_variable_declaration }` (§A.6.8):
    /// several declarations, each with its own type and each a node of
    /// `kind`, as in `for (int i = 0, bit c = 1, word_t w = 2; ...)`. The
    /// comma between two of them stands between their nodes.
    fn for_variable_declarations(&mut self, kind: SyntaxKind) {
        loop {
            let mark = self.start(kind);
            self.sv_data_declaration_body(false);
            self.complete(mark);
            if !self.at(COMMA) || !self.at_comma_before_for_variable_declaration() {
                break;
            }
            self.bump();
        }
    }

    /// Whether a `for_variable_declaration` starts here (§A.6.8): `[ var ]
    /// data_type variable_identifier`. The data type is any of §A.2.2.1: one
    /// that a keyword opens, `type ( ... )`, or a name, scoped or
    /// specialized, which is a type only when the declared name stands after
    /// it. Alone, a name is the target of an assignment or the next variable
    /// of the declaration before it.
    fn at_for_variable_declaration(&self) -> bool {
        match self.kind() {
            KW_var => true,
            IDENT | ESCAPED_IDENT | SYSTEM_IDENT => self.sv_at_declaration(),
            // `int'{a, b} = c` and `type(c)'{a, b} = c` assign to a
            // pattern, including after a comma (A.6.8, A.8.5).
            _ => self.sv_at_data_type() && !self.at_pattern_type(),
        }
    }

    /// Whether the comma here separates two declarations of a `for` header
    /// rather than two variables of one: `, word_t k = 2` declares with a
    /// type of its own, and `, m = 3` goes on with the type before it
    /// (§A.6.8).
    pub(super) fn at_comma_before_for_variable_declaration(&mut self) -> bool {
        debug_assert!(self.at(COMMA));
        let saved = self.pos;
        self.pos = self.raw() + 1;
        let declares = self.at_for_variable_declaration();
        self.pos = saved;
        declares
    }

    /// What follows `name` in a `for_variable_declaration`: `= expression`
    /// (§A.6.8). A name without it is reported here, and not where the loop
    /// is lowered, because a constant function runs the loop without
    /// lowering it and a generate branch that is not taken does neither. At
    /// the `,` or the `;` only the initializer is missing, so what a later
    /// name or the condition gets wrong is reported too, unless the header
    /// had its error before this name.
    fn for_variable_initializer(&mut self, name: TextRange) {
        let reported = self.suppress;
        self.for_variable_dimensions();
        if self.eat(EQ) {
            self.expr();
            return;
        }
        self.error_at(
            name,
            "a variable declared in a `for` header requires an initializer (IEEE 1800 §12.7.1)",
        );
        if !reported && self.at_any(&[COMMA, SEMI]) {
            self.reset_suppress();
        }
    }

    /// A `for_variable_declaration` is `variable_identifier = expression`
    /// with no dimension after the name (§A.6.8): an array takes its type
    /// from a typedef. Dimensions written there are reported once for the
    /// name, at the first `[`, and still read, so that the variable keeps
    /// the type its text gives it and its initializer is no second error.
    /// At the `=` the header is read in its place again, so what a later
    /// variable gets wrong is reported too.
    fn for_variable_dimensions(&mut self) {
        if !self.at(LBRACKET) {
            return;
        }
        self.error(
            "a variable declared in a `for` header takes no dimension after its name (IEEE 1800 Annex A.6.8)",
        );
        self.unpacked_dimensions();
        if self.at(EQ) {
            self.reset_suppress();
        }
    }

    /// Only the step list admits a function call (IEEE 1800-2017 A.6.8).
    /// The initialization either assigns or declares: a declaration after
    /// an assignment, `i = 0, word_t k = 2`, is reported once where it
    /// starts and read as an error node, so that the rest of the header is
    /// read in its place and nothing lowers it.
    pub(super) fn for_assignment_list(&mut self, clause: ForClause) {
        loop {
            if clause == ForClause::Initialization && self.at_for_variable_declaration() {
                self.error(
                    "a declaration cannot follow an assignment in the initialization of a `for` header (IEEE 1800 Annex A.6.8)",
                );
                self.for_variable_declarations(ERROR);
                break;
            }
            // A braced list and a pattern without a type are targets alone.
            // A pattern after its type can be the receiver of a method too.
            if clause == ForClause::Step && !self.at_any(&[PLUS2, DASH2, LBRACE, APOSTROPHE]) {
                self.for_step_or_call();
            } else {
                self.for_header_assignment(clause, Self::lvalue);
            }
            if !self.eat(COMMA) {
                break;
            }
            self.reset_suppress();
        }
    }

    /// A name or a typed assignment pattern can start either a call or an
    /// assignment. Read the primary once, then use the following operator or
    /// delimiter to distinguish them.
    fn for_step_or_call(&mut self) {
        self.flush_trivia();
        let start = self.events.len();
        let target = self.range();
        let system = self.at(SYSTEM_IDENT) && !self.at_unit_scope() && self.text() != "$root";
        if self.at_unit_scope() && !self.at_pattern_type() {
            self.path_from(PathStart::UnitScope, true);
        } else {
            self.primary_with_suffixes(start);
        }
        let root = self.events.get(start);
        if self.at_any(&[COMMA, RPAREN]) {
            // A zero-argument call may omit its parentheses. A final
            // select is a value, even when its receiver was a call.
            match root {
                Some(Event::Start(CALL | MEMBER_EXPR)) => {}
                Some(Event::Start(PATH_EXPR)) if self.tokens[self.pos - 1].kind != RBRACKET => {
                    self.wrap_range(start, self.events.len(), CALL);
                }
                _ => self.error_at(
                    target,
                    "expected a function call or an assignment in the for step",
                ),
            }
            return;
        }
        // A pattern is the whole target: a member or a select of one names
        // no variable (A.8.5).
        let base = self.events[start..]
            .iter()
            .find(|event| !matches!(event, Event::Start(MEMBER_EXPR | SELECT_EXPR)));
        let suffixed_pattern = matches!(root, Some(Event::Start(MEMBER_EXPR | SELECT_EXPR)))
            && matches!(base, Some(Event::Start(TYPED_ASSIGN_PATTERN)));
        if system
            || suffixed_pattern
            || !matches!(
                root,
                Some(Event::Start(
                    PATH_EXPR | MEMBER_EXPR | SELECT_EXPR | CALL | TYPED_ASSIGN_PATTERN
                ))
            )
        {
            self.error_at(target, "expected a variable in the for step assignment");
        }
        self.check_write_target(start, target);
        self.wrap_range(start, self.events.len(), LVALUE);
        self.open_before(start, BLOCKING_ASSIGN);
        self.for_assignment_tail();
        self.complete(start);
    }

    /// Recover an invalid initializer as an error node so neither statement
    /// lowering nor constant evaluation can mistake it for an assignment.
    /// `lvalue` reads each target: the target of a statement admits
    /// `$unit ::`, and the genvar of a loop generate construct does not.
    pub(super) fn for_header_assignment(&mut self, clause: ForClause, lvalue: fn(&mut Self)) {
        let assign = self.start(BLOCKING_ASSIGN);
        let prefix = self.at_any(&[PLUS2, DASH2]);
        if !prefix {
            lvalue(self);
        }
        if clause == ForClause::Initialization
            && (self.at_any(&[PLUS2, DASH2]) || is_compound_assignment(self.kind()))
        {
            self.error(format!(
                "an assignment in the initialization of a `for` header uses `=`, not `{}` (IEEE 1800 Annex A.6.8)",
                self.text()
            ));
            self.retype(assign, ERROR);
        }
        if prefix {
            self.bump();
            lvalue(self);
        } else {
            self.for_assignment_tail();
        }
        self.complete(assign);
    }

    fn for_assignment_tail(&mut self) {
        if self.at_any(&[PLUS2, DASH2]) {
            self.bump();
        } else if self.kind() == EQ || is_compound_assignment(self.kind()) {
            self.bump();
            self.expr();
        } else {
            self.expect(EQ);
        }
    }

    // ---- expressions ---------------------------------------------------------------

    /// A primary only IEEE 1800 has (§A.8.1). Returns whether the current
    /// token opens one.
    pub(super) fn sv_primary(&mut self) -> bool {
        match self.kind() {
            _ if self.at_pattern_type() => self.typed_assign_pattern(),
            APOSTROPHE => {
                self.assign_pattern(false);
            }
            KW_type if self.nth(1) == LPAREN => self.type_expr(),
            KW_new if self.nth(1) == LBRACKET => self.dynamic_array_new(ERROR),
            KW_new => self.new_expr(),
            KW_null => self.bump(),
            KW_tagged => self.tagged_expr(),
            KW_this | KW_super => self.path_or_call(),
            KW_local if self.nth(1) == COLON2 => self.path_or_call(),
            KW_binsof if self.nth(1) == LPAREN => {
                // `binsof ( expression )` of a cross coverage bin (§19.6).
                let call = self.start(CALL);
                let path = self.start(PATH_EXPR);
                let part = self.start(PATH_NAME);
                self.bump();
                self.complete(part);
                self.complete(path);
                self.call_args(false);
                self.complete(call);
            }
            KW_const if self.nth(1) == APOSTROPHE => self.bump(),
            KW_signed | KW_unsigned if self.nth(1) == APOSTROPHE => {
                self.opt_signing();
                self.packed_dimensions();
            }
            kind if (kind.is_data_type_keyword() || kind == KW_void)
                && self.nth(1) == APOSTROPHE =>
            {
                self.bump();
                self.opt_signing();
                self.packed_dimensions();
            }
            KW_cover | KW_randcase | KW_randsequence => {
                let name = self.kind().name();
                self.error(format!(
                    "`{name}` is a SystemVerilog construct this parser does not read in an expression"
                ));
                self.skip_unexpected();
            }
            _ => return false,
        }
        true
    }

    /// A variable declaration or an undelayed blocking assignment admits
    /// dynamic_array_new as the entire RHS (Annex A.2.4 and A.6.2).
    pub(super) fn variable_initializer(&mut self) {
        if self.at(KW_new) && self.nth(1) == LBRACKET {
            let rhs = self.start(EXPR);
            self.dynamic_array_new(NEW_EXPR);
            self.complete(rhs);
        } else {
            self.expr();
        }
    }

    /// `new [size] [(value)]` (§7.5.1). In expression position consume
    /// the entire misplaced allocation as one error for parser recovery.
    fn dynamic_array_new(&mut self, kind: SyntaxKind) {
        let start = self.range();
        let mark = self.start(kind);
        self.bump();
        self.select();
        if self.at_paren_expr() {
            self.call_args(false);
        }
        self.complete(mark);
        if kind == ERROR {
            self.diagnostics.push(Diagnostic::error(
                start.cover(self.tokens[self.pos - 1].range),
                "`new[...]` stands only as the whole right-hand side of a declaration \
                 assignment or of a blocking assignment to a dynamic array",
            ));
        }
    }

    /// A class constructor or shallow copy (§8.7, §8.12).
    fn new_expr(&mut self) {
        let invalid = self.in_return_or_call_args;
        if invalid {
            // Each class_new can be consumed in full, so diagnose all
            // misplaced constructors in the same statement.
            self.diagnostics.push(Diagnostic::error(
                self.range(),
                "a class `new` cannot appear in a return value or call argument",
            ));
        }
        let mark = self.start(if invalid { ERROR } else { NEW_EXPR });
        self.bump();
        if self.at_paren_expr() {
            self.call_args(false);
        } else if self.at_expr_start() && !self.at(LBRACE) {
            self.expr();
        }
        self.complete(mark);
    }

    /// `tagged member [expression]` (§A.8.1, §11.9): the value of the
    /// member, when one follows; bare, in parentheses or an assignment
    /// pattern.
    fn tagged_expr(&mut self) {
        let mark = self.start(TAGGED_EXPR);
        self.bump();
        self.unqualified_name();
        if self.at_expr_start() {
            self.expr();
        }
        self.complete(mark);
    }

    /// The optional type of an assignment pattern (IEEE 1800-2017 A.6.7.1).
    /// Only a type name, integer atom or type reference can precede the brace
    /// form. A parenthesis after the apostrophe belongs to a cast.
    fn at_pattern_type(&self) -> bool {
        let end = match self.kind() {
            kind if kind.is_integer_atom_type() => self.ahead(1),
            KW_type if self.nth(1) == LPAREN => self.after_parens(self.ahead(1)),
            IDENT | ESCAPED_IDENT | SYSTEM_IDENT if matches!(self.nth(1), COLON2 | HASH) => {
                let Some((end, false)) = self.after_type_path() else {
                    return false;
                };
                end
            }
            IDENT | ESCAPED_IDENT => self.ahead(1),
            _ => return false,
        };
        self.tokens[end].kind == APOSTROPHE && self.tokens[self.after(end)].kind == LBRACE
    }

    /// Whether an assignment pattern opens here as the target of an
    /// assignment: `'{` alone, or after the type that
    /// `assignment_pattern_expression_type` admits (IEEE 1800-2017
    /// A.6.7.1, A.8.5). IEEE 1364-2005 has no such target.
    pub(super) fn at_pattern_lvalue(&self) -> bool {
        self.is_sv() && (self.at_pattern_type() || self.at(APOSTROPHE) && self.nth(1) == LBRACE)
    }

    /// The assignment pattern of a left-hand side, with its type when one
    /// is written. The pattern is the whole target: a member or a select
    /// after it is no `variable_lvalue` (A.8.5), so none is read here.
    pub(super) fn pattern_lvalue(&mut self) {
        if self.at(APOSTROPHE) {
            self.assign_pattern(false);
        } else {
            self.typed_pattern();
        }
    }

    fn typed_assign_pattern(&mut self) {
        if let Some(mark) = self.typed_pattern() {
            self.primary_suffixes(mark);
        }
    }

    /// A type and the assignment pattern it is written before. Returns
    /// where the node starts when the pattern closed on its `}`.
    fn typed_pattern(&mut self) -> Option<usize> {
        let mark = self.start(TYPED_ASSIGN_PATTERN);
        if self.kind().is_integer_atom_type() {
            let ty = self.start(DATA_TYPE);
            self.bump();
            self.complete(ty);
        } else {
            self.sv_data_type();
        }
        let closed = self.assign_pattern(false);
        self.complete(mark);
        closed.then_some(mark)
    }

    /// `'{ element {, element} }`, an assignment pattern (§A.8.1, §5.10):
    /// each element an expression, or a key and its value: `default`,
    /// a data type, an index or a member's name. Under `pattern` the
    /// values are patterns, and `.name` alone is one (§12.6). Returns
    /// whether the pattern closed on its `}`.
    fn assign_pattern(&mut self, pattern: bool) -> bool {
        if !self.enter() {
            self.error("expression nested too deeply");
            return false;
        }
        let mark = self.start(ASSIGN_PATTERN);
        self.bump();
        self.expect(LBRACE);
        let mut first_keyed = None;
        while !self.at_any(&[RBRACE, EOF]) {
            let before = self.raw();
            let item = self.start(PATTERN_ITEM);
            let keyed = if pattern && self.at(DOT) && self.nth(1) != STAR {
                self.bump();
                self.unqualified_name();
                if self.eat(COLON) {
                    self.pattern();
                }
                false
            } else if self.at(KW_default) && self.nth(1) == COLON {
                self.bump();
                self.bump();
                self.pattern_value(pattern);
                true
            } else if self.pattern_key_ahead() {
                self.pattern_key();
                self.expect(COLON);
                self.pattern_value(pattern);
                true
            } else {
                let start = self.events.len();
                self.pattern_value(pattern);
                if self.at(LBRACE) {
                    // `'{3{1}}`: a replication whose count stands bare.
                    self.open_before(start, REPLICATION);
                    self.concat(ConcatContext::Bare);
                    self.complete(start);
                }
                false
            };
            // Matching patterns (§12.6) have a separate grammar. An
            // assignment pattern (A.6.7.1) uses one form throughout.
            if !pattern && *first_keyed.get_or_insert(keyed) != keyed {
                let range = self.tokens[before]
                    .range
                    .cover(self.tokens[self.pos - 1].range);
                self.error_at(
                    range,
                    "an assignment pattern gives a key to every value or to none",
                );
                self.retype(mark, ERROR);
            }
            self.complete(item);
            if !self.eat(COMMA) {
                break;
            }
            // Each `,` of an assignment pattern has an entry after it
            // (IEEE 1800-2017 A.6.7.1).
            if !pattern && self.at(RBRACE) {
                self.error("expected an assignment pattern entry after `,`, found `}`");
            }
        }
        let closed = self.expect(RBRACE);
        self.complete(mark);
        self.leave();
        closed
    }

    fn pattern_value(&mut self, pattern: bool) {
        if pattern {
            self.pattern();
        } else {
            self.expr();
        }
    }

    /// Whether a key and its `:` open the element: a `:` stands before the
    /// next `,` or `}` at the element's depth, and is not the `:` of a
    /// conditional operator (§10.9.1, §12.6.2).
    fn pattern_key_ahead(&self) -> bool {
        const LOOKAHEAD: usize = 256;
        let mut n = 0usize;
        let mut depth = 0usize;
        let mut conditional = 0usize;
        loop {
            if n > LOOKAHEAD {
                return false;
            }
            match self.nth(n) {
                EOF => return false,
                LBRACKET | LBRACE | LPAREN => depth += 1,
                RBRACKET | RBRACE | RPAREN => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                COMMA if depth == 0 => return false,
                QUESTION if depth == 0 => conditional += 1,
                COLON if depth == 0 => {
                    if conditional > 0 {
                        conditional -= 1;
                    } else {
                        return true;
                    }
                }
                _ => {}
            }
            n += 1;
        }
    }

    /// The key of an assignment pattern element: a data type, a member's
    /// name or an index expression (§10.9.1). A name and an index are both
    /// expressions, and an index may start with a scoped name and continue,
    /// as in `$unit::C::I + 1`. A bare path can name either a type or a value.
    fn pattern_key(&mut self) {
        match self.kind() {
            kind if self.sv_at_expr_start(kind) => self.expr(),
            kind if kind.is_data_type_keyword() || matches!(kind, KW_signed | KW_unsigned) => {
                self.sv_data_type()
            }
            // Keep a whole pkg::T key as a named type and a plain $unit
            // path as an expression. A call, select or operator after
            // either name belongs to the index expression.
            _ if self.nth(1) == COLON2
                && self.after_type_path().is_some_and(|(end, specialized)| {
                    self.tokens[end].kind == COLON && (!self.at_unit_scope() || specialized)
                }) =>
            {
                self.sv_data_type()
            }
            _ => self.expr(),
        }
    }

    /// `{<< [size] { expression, ... }}` or `{>> [size] { ... }}`: a
    /// streaming concatenation (§A.8.1, §11.4.14).
    pub(super) fn stream_concat(&mut self) {
        if !self.enter() {
            self.error("expression nested too deeply");
            return;
        }
        let mark = self.start(STREAM_CONCAT);
        self.bump(); // {
        self.bump(); // << or >>
        if self.kind().is_data_type_keyword() && self.nth(1) == LBRACE {
            // The slice size may be a simple type: `{<< byte { ... }}`.
            let size = self.start(SLICE_SIZE);
            self.bump();
            self.complete(size);
        } else if !self.at(LBRACE) {
            let size = self.start(SLICE_SIZE);
            self.expr();
            self.complete(size);
        }
        self.expect(LBRACE);
        loop {
            self.expr();
            if self.at(KW_with) && self.nth(1) == LBRACKET {
                let range = self.start(WITH_CLAUSE);
                self.bump();
                self.select();
                self.complete(range);
            }
            if !self.eat(COMMA) {
                break;
            }
        }
        self.expect(RBRACE);
        self.expect(RBRACE);
        self.complete(mark);
        self.leave();
    }

    /// Reads `with ( expression )` after an array method or an inline
    /// randomization constraint with an optional identifier list (§7.12.2,
    /// §18.7). A bracketed range belongs to the stream expression (§11.4.14.2).
    pub(super) fn call_with_clause(&mut self) -> bool {
        if !self.at(KW_with) || !matches!(self.nth(1), LPAREN | LBRACE) {
            return false;
        }
        let mark = self.start(WITH_CLAUSE);
        self.bump();
        if self.at(LPAREN) && self.tokens[self.after_parens(self.ahead(0))].kind == LBRACE {
            self.bump();
            if !self.at(RPAREN) {
                loop {
                    self.name();
                    if !self.eat(COMMA) {
                        break;
                    }
                }
            }
            self.expect(RPAREN);
            self.constraint_block();
        } else if self.at(LBRACE) {
            self.constraint_block();
        } else {
            self.paren_expr();
        }
        self.complete(mark);
        true
    }

    /// Whether `{` opens a streaming concatenation rather than a
    /// concatenation: the token after it is `<<` or `>>`.
    pub(super) fn at_stream_concat(&self) -> bool {
        self.at(LBRACE) && matches!(self.nth(1), SHL | SHR)
    }

    /// The `' ( expression )` of a cast, around the type that was read
    /// (§A.8.1, §6.24).
    pub(super) fn cast_from(&mut self, start: usize) {
        if !self.at(APOSTROPHE) || self.nth(1) != LPAREN {
            return;
        }
        self.open_before(start, CAST_EXPR);
        self.bump();
        self.paren_expr_node();
        self.complete(start);
    }

    /// The argument of a call: `.name(expression)`, named (§A.8.1
    /// `list_of_arguments`), or the data type a system function asks for,
    /// `$typename(logic)` (§20.6); `false` when the current token opens none.
    pub(super) fn call_argument(&mut self, system_operand: bool) -> bool {
        if system_operand && self.sv_at_parameterized_type_argument() {
            let mark = self.start(DATA_TYPE);
            self.named_type();
            self.complete(mark);
            return true;
        }
        if self.at(DOT) && matches!(self.nth(1), IDENT | ESCAPED_IDENT) && self.nth(2) == LPAREN {
            self.bump();
            self.name();
            if self.nth(1) == RPAREN {
                // `.name()`: the expression is optional (§A.8.1).
                let mark = self.start(PAREN_EXPR);
                self.bump();
                self.bump();
                self.complete(mark);
            } else {
                self.paren_expr_node();
            }
            return true;
        }
        let kind = self.kind();
        let keyword_type = match self.nth(1) {
            COMMA | RPAREN | LBRACKET => kind.is_data_type_keyword(),
            KW_signed | KW_unsigned => kind.is_integer_atom_type() || kind.is_integer_vector_type(),
            _ => false,
        };
        if keyword_type
            || system_operand
                && matches!(kind, KW_event | KW_struct | KW_union | KW_enum | KW_virtual)
        {
            let mark = self.start(DATA_TYPE);
            self.sv_data_type();
            self.complete(mark);
            return true;
        }
        false
    }

    /// A time unit after a number: `1ns` is a NUMBER whose tokens are the
    /// number and its unit (§5.8).
    pub(super) fn opt_time_unit(&mut self) {
        self.eat(TIME_UNIT);
    }

    /// The `iff expression` after an item of an event control, its
    /// condition (§9.4.2.3).
    pub(super) fn opt_iff(&mut self) {
        if self.eat(KW_iff) {
            self.expr();
        }
    }
}

/// The diagnostic of a DPI declaration where `dpi_import_export` is no item
/// (§A.1.4, §35.4): a class, a subroutine or a procedural block.
fn misplaced_dpi(keyword: &str) -> alloc::string::String {
    alloc::format!(
        "a DPI {keyword} declaration is not allowed here: it is an item of a module, \
         an interface, a program, a package, a generate block or the compilation unit \
         (§A.1.4, §35.4)"
    )
}
