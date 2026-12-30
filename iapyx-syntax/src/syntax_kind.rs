//! The kinds of tokens, trivia and tree nodes of the syntax tree.
//!
//! The token kinds follow the lexical conventions of IEEE 1364-2005 (clause
//! 2) and the keyword list of Annex B; the node kinds follow the grammar
//! productions of Annex A, one node per production the parser builds. The
//! tree is laid out so the SystemVerilog grammar of IEEE 1800 extends it:
//! every token and keyword is a variant, so a new keyword is a new variant
//! and not a change of shape, and a SystemVerilog construct reuses the node
//! kinds here wherever its production matches a Verilog-2005 one.

#[allow(non_camel_case_types)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum SyntaxKind {
    // ---- trivia: kept in the tree, skipped by the parser (1364-2005 §2.2,
    // §2.3, §19)
    /// Blanks, tabs and form feeds.
    WHITESPACE,
    /// A line feed.
    NEWLINE,
    /// `// text` to the end of the line, or `/* text */` (§2.3).
    COMMENT,
    /// A compiler directive (§19), from the backtick to the end of its line.
    DIRECTIVE,

    // ---- literals (§2.5)
    /// A decimal integer, or the size before a based number.
    INT_NUMBER,
    /// A real number such as `1.5`, `2e10` or `3.5E-3`.
    REAL_NUMBER,
    /// The base of a based number: `'d`, `'sH` and so on.
    BASE,
    /// The digits after the base of a based number.
    BASED_DIGITS,
    /// A string literal (§2.6).
    STRING,

    // ---- names (§2.7)
    /// A simple identifier, or an escaped one.
    IDENT,
    /// An escaped identifier, `\` and the characters up to the next white
    /// space, which is not part of the name.
    ESCAPED_IDENT,
    /// A system identifier: `$display`, `$time` (§2.7.2).
    SYSTEM_IDENT,
    /// A text macro substitution (§19.3.1): a backtick and a macro name
    /// that is no compiler directive.
    MACRO_CALL,

    // ---- punctuation and operators (§A.1.4, §5.1)
    LPAREN,
    RPAREN,
    LBRACE,
    RBRACE,
    LBRACKET,
    RBRACKET,
    SEMI,
    COLON,
    COMMA,
    DOT,
    QUESTION,
    AT,
    HASH,
    DOLLAR,
    TICK,
    EQ,
    PLUS,
    DASH,
    STAR,
    SLASH,
    PERCENT,
    LT,
    GT,
    BANG,
    TILDE,
    AMP,
    PIPE,
    CARET,
    LE,
    GE,
    EQ2,
    NE,
    EQ3,
    NE3,
    EQ_QUESTION,
    NE_QUESTION,
    SHL,
    SHR,
    ASHL,
    ASHR,
    AND2,
    OR2,
    POW,
    PLUS_COLON,
    DASH_COLON,
    ARROW,
    /// The logical equivalence operator `<->` of IEEE 1800 (§11.4.7).
    EQUIV,
    TILDE_AMP,
    TILDE_PIPE,
    TILDE_CARET,
    CARET_TILDE,
    /// The unbased literals `'0`, `'1`, `'x` and `'z` of IEEE 1800, which
    /// Icarus Verilog also reads in its Verilog-2005 mode.
    UNBASED,
    /// An apostrophe that opens no based or unbased number (IEEE 1800):
    /// the `'` of an assignment pattern `'{ ... }` or of a cast `int'(x)`.
    APOSTROPHE,
    /// The scope operator `::` of IEEE 1800 (§6.20.2, §25.8).
    COLON2,
    /// The increment `++` and the decrement `--` of IEEE 1800 (§11.4.1).
    PLUS2,
    DASH2,
    /// The token `&&&`, the condition of a timing check event (§A.7.5.2 of
    /// IEEE 1364) and the guard of a pattern (§12.6.1 of IEEE 1800).
    AND3,
    /// The unit of a time literal, `ns` in `1ns` and `ms` in `2.1ms`
    /// (IEEE 1800 §5.8).
    TIME_UNIT,
    /// The compound assignments `+=`, `-=`, `*=`, `/=`, `%=` of IEEE 1800.
    PLUS_EQ,
    DASH_EQ,
    STAR_EQ,
    SLASH_EQ,
    PERCENT_EQ,
    /// The compound assignments `&=`, `|=`, `^=` of IEEE 1800.
    AMP_EQ,
    PIPE_EQ,
    CARET_EQ,
    /// The compound shift assignments `<<=`, `>>=`, `<<<=`, `>>>=`.
    SHL_EQ,
    SHR_EQ,
    ASHL_EQ,
    ASHR_EQ,
    /// `=>`, between the ends of a parallel path (§13.3.1).
    EQ_GT,
    /// `*>`, between the ends of a full path (§13.3.2).
    STAR_GT,
    /// A character no token can start with.
    UNKNOWN,
    /// The end of the text: a token of length zero.
    EOF,

    // ---- keywords (Anex B of 1364-2005)
    KW_always,
    KW_and,
    KW_assign,
    KW_automatic,
    KW_begin,
    KW_buf,
    KW_bufif0,
    KW_bufif1,
    KW_case,
    KW_casex,
    KW_casez,
    KW_cell,
    KW_cmos,
    KW_config,
    KW_deassign,
    KW_default,
    KW_defparam,
    KW_design,
    KW_disable,
    KW_edge,
    KW_else,
    KW_end,
    KW_endcase,
    KW_endconfig,
    KW_endfunction,
    KW_endgenerate,
    KW_endmodule,
    KW_endprimitive,
    KW_endspecify,
    KW_endtable,
    KW_endtask,
    KW_event,
    KW_for,
    KW_force,
    KW_forever,
    KW_fork,
    KW_function,
    KW_generate,
    KW_genvar,
    KW_highz0,
    KW_highz1,
    KW_if,
    KW_ifnone,
    KW_incdir,
    KW_include,
    KW_initial,
    KW_inout,
    KW_input,
    KW_instance,
    KW_integer,
    KW_join,
    KW_large,
    KW_liblist,
    KW_library,
    KW_localparam,
    KW_macromodule,
    KW_medium,
    KW_module,
    KW_nand,
    KW_negedge,
    KW_nmos,
    KW_nor,
    KW_noshowcancelled,
    KW_not,
    KW_notif0,
    KW_notif1,
    KW_or,
    KW_output,
    KW_parameter,
    KW_pmos,
    KW_posedge,
    KW_primitive,
    KW_pull0,
    KW_pull1,
    KW_pulldown,
    KW_pullup,
    KW_pulsestyle_ondetect,
    KW_pulsestyle_onevent,
    KW_rcmos,
    KW_real,
    KW_realtime,
    KW_reg,
    KW_release,
    KW_repeat,
    KW_rnmos,
    KW_rpmos,
    KW_rtran,
    KW_rtranif0,
    KW_rtranif1,
    KW_scalared,
    KW_showcancelled,
    KW_signed,
    KW_small,
    KW_specify,
    KW_specparam,
    KW_strong0,
    KW_strong1,
    KW_supply0,
    KW_supply1,
    KW_table,
    KW_task,
    KW_time,
    KW_tran,
    KW_tranif0,
    KW_tranif1,
    KW_tri,
    KW_tri0,
    KW_tri1,
    KW_triand,
    KW_trior,
    KW_trireg,
    KW_unsigned,
    KW_use,
    KW_uwire,
    KW_vectored,
    KW_wait,
    KW_wand,
    KW_weak0,
    KW_weak1,
    KW_while,
    KW_wire,
    KW_wor,
    KW_xnor,
    KW_xor,
    // The keywords IEEE 1800 adds in Annex B. They are reserved words only
    // when the text is read as SystemVerilog; in Verilog-2005 they spell
    // identifiers.
    KW_accept_on,
    KW_alias,
    KW_always_comb,
    KW_always_ff,
    KW_always_latch,
    KW_assert,
    KW_assume,
    KW_before,
    KW_bind,
    KW_bin,
    KW_bins,
    KW_binsof,
    KW_bit,
    KW_break,
    KW_byte,
    KW_chandle,
    KW_checker,
    KW_class,
    KW_clocking,
    KW_const,
    KW_constraint,
    KW_context,
    KW_continue,
    KW_cover,
    KW_covergroup,
    KW_coverpoint,
    KW_cross,
    KW_dist,
    KW_do,
    KW_endchecker,
    KW_endclass,
    KW_endclocking,
    KW_endgroup,
    KW_endinterface,
    KW_endpackage,
    KW_endprogram,
    KW_endproperty,
    KW_endsequence,
    KW_enum,
    KW_eventually,
    KW_expect,
    KW_export,
    KW_extends,
    KW_extern,
    KW_final,
    KW_first_match,
    KW_foreach,
    KW_forkjoin,
    KW_global,
    KW_iff,
    KW_ignore_bins,
    KW_illegal_bins,
    KW_implements,
    KW_implies,
    KW_import,
    KW_inside,
    KW_int,
    KW_interconnect,
    KW_interface,
    KW_intersect,
    KW_join_any,
    KW_join_none,
    KW_let,
    KW_local,
    KW_logic,
    KW_longint,
    KW_matches,
    KW_modport,
    KW_nettype,
    KW_new,
    KW_nexttime,
    KW_null,
    KW_package,
    KW_packed,
    KW_priority,
    KW_program,
    KW_property,
    KW_protected,
    KW_pure,
    KW_rand,
    KW_randc,
    KW_randcase,
    KW_randsequence,
    KW_ref,
    KW_reject_on,
    KW_restrict,
    KW_return,
    KW_s_always,
    KW_s_eventually,
    KW_s_nexttime,
    KW_s_until,
    KW_s_until_with,
    KW_sequence,
    KW_shortint,
    KW_shortreal,
    KW_soft,
    KW_solve,
    KW_static,
    KW_string,
    KW_strong,
    KW_struct,
    KW_super,
    KW_sync_accept_on,
    KW_sync_reject_on,
    KW_tagged,
    KW_this,
    KW_throughout,
    KW_timeprecision,
    KW_timeunit,
    KW_type,
    KW_typedef,
    KW_union,
    KW_unique,
    KW_unique0,
    KW_until,
    KW_until_with,
    KW_untyped,
    KW_var,
    KW_virtual,
    KW_void,
    KW_wait_order,
    KW_weak,
    KW_wildcard,
    KW_with,
    KW_within,

    // ---- nodes: a production of Annex A each
    /// The whole file (§A.1.3 `source_text`).
    SOURCE_FILE,
    /// Tokens the parser could not place (§ error recovery).
    ERROR,
    /// An `(* attribute_name = constant_expression *)` instance (§A.1.5,
    /// §5.1).
    ATTRIBUTE,
    /// A module or macromodule declaration (§A.1.3, §12.1).
    MODULE_DECL,
    /// A user-defined primitive declaration (§A.1.4, §8).
    UDP_DECL,
    /// A configuration declaration (§A.1.5, §13).
    CONFIG_DECL,
    /// `module_keyword [identifier] [list_of_ports | list_of_port_declarations] ;`.
    MODULE_HEADER,
    /// The module name of a declaration.
    NAME,
    /// A list of ports, parenthesised or empty (§12.3).
    PORT_LIST,
    /// One port of a port list: an identifier, a concatenation or a
    /// declaration (§12.3.3).
    PORT,
    /// `input`/`output`/`inout` with a type, a range and names (§12.3.3).
    PORT_DECL,
    /// `net_type [signed] [delay] {list_of_net_identifiers}` (§A.2.1.1).
    NET_DECL,
    /// The net type keyword.
    NET_TYPE,
    /// `integer`, `real`, `time` or `realtime` declarations (§A.2.1.2).
    VAR_DECL,
    /// `event ...` (§A.2.1.3).
    EVENT_DECL,
    /// `genvar ...` (§A.2.1.3).
    GENVAR_DECL,
    /// `parameter` or `localparam` with a type, a range and assignments
    /// (§A.2.1.2, §12.2).
    PARAM_DECL,
    /// One `name = constant_expression` of a parameter list.
    PARAM_ASSIGN,
    /// One `name [range] [ = expression]` of a declaration's name list.
    DECL_ITEM,
    /// The dimension `[msb:lsb]` of a declaration, or `[a]` of a bit select.
    DIMENSION,
    /// The `[a]`, `[a:b]`, `[a+:b]` or `[a-:b]` after a name.
    SELECT,
    /// `signed` or `unsigned`.
    SIGNING,
    /// `vectored` or `scalared`.
    VECTOR_KIND,
    /// `#(a)` or `#(a, b, c)`, and `#a`, after a net, gate or instance.
    DELAY,
    /// An item of a module body (§A.1.4, §12.1.2).
    MODULE_ITEM,
    /// `assign [drive_strength] [delay] lvalue = expression , ... ;`
    /// (§A.6.1, §6.1).
    CONT_ASSIGN,
    /// `(strong0, weak1)` and the like, on an assignment or a gate.
    DRIVE_STRENGTH,
    /// `(small)`, `(medium)` or `(large)` on a net.
    CHARGE_STRENGTH,
    /// An instantiation of modules, gates or primitives (§A.4.1, §A.4.2,
    /// §7.1, §8.2).
    INSTANTIATION,
    /// `#(...)` parameter overrides before an instance.
    PARAM_VALUE_ASSIGNMENT,
    /// `#(a)` ordered or `#(.a(x))` named parameter overrides.
    PARAM_VALUE_LIST,
    /// `#(.name(value))`.
    PARAM_VALUE,
    /// One instance of an instantiation: its name, array and connections.
    INSTANCE,
    /// The connections of an instance: `(a, .b(c), *)`.
    PORT_CONNECTIONS,
    /// One connection: an expression, `.name(expression)` or `.name`.
    PORT_CONNECTION,
    /// `defparam ... ;` (§12.2.1).
    DEFPARAM,
    /// `defparam name = value` item.
    DEFPARAM_ITEM,
    /// `always`, `always #`, `always @ ...` and their statement (§9.9).
    ALWAYS,
    /// `initial statement` (§9.9).
    INITIAL,
    /// A procedural statement (§A.6.1, §9).
    STMT,
    /// A `begin ... end` block, named or not (§9.8.1).
    SEQ_BLOCK,
    /// A `fork ... join` block, named or not (§9.8.2).
    PAR_BLOCK,
    /// The optional closing label after a procedural block's end or join keyword.
    BLOCK_END_LABEL,
    /// A block's declaration (§9.8.1).
    BLOCK_ITEM,
    /// `lvalue = [delay_or_event_control] expression` (§9.2.1).
    BLOCKING_ASSIGN,
    /// `lvalue <= [delay_or_event_control] expression` (§9.2.2).
    NONBLOCKING_ASSIGN,
    /// `lvalue = expression`, one of a continuous assignment's list.
    NET_ASSIGN,
    /// `assign`, `deassign`, `force` or `release` (§9.3).
    PROCD_ASSIGN,
    /// The left-hand side of an assignment.
    LVALUE,
    /// `case (expr) ... endcase` (§9.5).
    CASE_STMT,
    /// One `expr [, expr] : stmt` arm of a case statement.
    CASE_ITEM,
    /// `default [:] stmt`.
    CASE_DEFAULT,
    /// `for (a; b; c) stmt` (§9.6).
    FOR_STMT,
    /// The three clauses of a `for` header.
    FOR_SPEC,
    /// `while (expr) stmt` (§9.6.1).
    WHILE_STMT,
    /// `repeat (expr) stmt` (§9.6.2).
    REPEAT_STMT,
    /// `forever stmt` (§9.6.3).
    FOREVER_STMT,
    /// `if (expr) stmt [else stmt]` (§9.4).
    IF_STMT,
    /// A lone `;` (§9.1).
    NULL_STMT,
    /// `-> event_identifier ;` (§9.7.2).
    EVENT_TRIGGER,
    /// `#delay` or `#(min:typ:max)` before a statement or assignment.
    DELAY_CONTROL,
    /// `@event_expression`, `@*`, `@(*)` (§9.7).
    EVENT_CONTROL,
    /// `a [or a ...]`, `posedge a`, `negedge a` inside `@`.
    EVENT_EXPR,
    /// `wait (expr) stmt` (§9.7.1).
    WAIT_STMT,
    /// `disable hierarchical_identifier ;` (§9.6.3, §11).
    DISABLE_STMT,
    /// A task or system task call statement (§A.6.1).
    TASK_ENABLE,
    /// `sys_fcall` or `func_call` in an expression (§A.8.1).
    CALL,
    /// The argument list of a call.
    ARG_LIST,
    /// One argument of a call.
    ARG,
    /// A hierarchical name with selects, or a plain identifier (§5.1.1... §4.3).
    PATH_EXPR,
    /// A segment of a hierarchical name.
    PATH_NAME,
    /// A member of the value of an expression, `make().x`, `(v).a` or
    /// `s_t'(y).a`, or a method called on it, `u.f(1).g()`: the receiver,
    /// the name and the arguments (§A.8.1).
    MEMBER_EXPR,
    /// A select of the value of an expression, `f()[3:0]`: the receiver and
    /// its `SELECT` (§A.8.1).
    SELECT_EXPR,
    /// A literal number: a decimal, real or based number (§2.5).
    NUMBER,
    /// The `size` of a based number.
    NUMBER_SIZE,
    /// The value of a based number.
    NUMBER_VALUE,
    /// An expression: a primary or a chain that is nothing else (§A.8.1).
    EXPR,
    /// A unary operation `op expr` (§5.1).
    UNARY_EXPR,
    /// A binary operation `expr op expr` (§5.1).
    BINARY_EXPR,
    /// `expr ? expr : expr` (§5.1.9).
    CONDITIONAL_EXPR,
    /// `{expr, ...}` and `{n{expr}}` (§5.1.10, §5.1.11).
    CONCAT,
    /// `n{expr}` inside a concatenation.
    REPLICATION,
    /// `min:typ:max` (§7.12).
    MIN_TYP_MAX,
    /// `(expr)` or `(min:typ:max)`.
    PAREN_EXPR,
    /// A text macro the parser kept as an expression or statement.
    MACRO_ITEM,
    /// The arguments of a text macro call: the `( ... )` after `` `name ``.
    MACRO_ARGS,
    /// A task declaration (§A.1.4, §10.1).
    TASK_DECL,
    /// A function declaration (§A.1.4, §10.2).
    FUNCTION_DECL,
    /// One port of a task or function (§A.2.1.1): `[input] [reg] [signed] [range] name`.
    TF_PORT,
    /// The expression after `=` on a body port, or on any Verilog-2005
    /// task or function port. Kept for diagnostics at its source range.
    REJECTED_PORT_DEFAULT,
    /// `generate ... endgenerate` and what is inside (§12.4).
    GENERATE_REGION,
    /// A `begin ... end` inside a generate region (§12.4.1).
    GENERATE_BLOCK,
    /// `if (expr) generate_item [else generate_item]` (§12.4.3).
    GENERATE_IF,
    /// `case (expr) ... endcase` inside a generate region (§12.4.4).
    GENERATE_CASE,
    /// `for (genvar = a; b; c) generate_block` (§12.4.2).
    GENERATE_FOR,
    /// The three clauses of a generate `for` header.
    GENERATE_FOR_SPEC,
    /// One item of a generate region (§A.4.2).
    GENERATE_ITEM,
    /// `specify ... endspecify` (§A.1.4, §13).
    SPECIFY_BLOCK,
    /// One item of a specify block (§A.2.1.4).
    SPECIFY_ITEM,
    /// `specparam ... ;` (§13.2).
    SPECPARAM_DECL,
    /// `specparam name = value`.
    SPECPARAM_ASSIGN,
    /// The `( reject , error )` of a `PATHPULSE$` specparam (A.2.4
    /// `pulse_control_specparam`).
    PULSE_CONTROL,
    /// `path_description = path_delay_value ;` (§13.3, §13.4).
    PATH_DECL,
    /// `pulsestyle_onevent outputs ;` and the three like it (§A.7.1).
    PULSE_DECL,
    /// `(a => b)`, `(a *> b)`, `(posedge a => b)` and `a +> b`.
    PATH_DESC,
    /// The `posedge` or `negedge` of a path.
    PATH_EDGE,
    /// The `edge [ descriptor {, descriptor} ]` before the event of a
    /// timing check argument (A.7.5.3).
    EDGE_CONTROL_SPECIFIER,
    /// One `01`, `10`, `0x`, `x1`, `1x`, `x0`, `0z`, `z1`, `1z` or `z0` of
    /// an edge control specifier, a number and a name when it begins with a
    /// digit.
    EDGE_DESCRIPTOR,
    /// One end of a path: a name with an optional select.
    PATH_TERMINAL,
    /// The separator and data source inside the destination parentheses (A.7.4).
    PATH_DATA_SOURCE,
    /// `[min:typ:max]` of a path delay.
    PATH_DELAY_VALUE,
    /// A state-dependent path's `if (expr)` condition.
    SDP_CONDITION,
    /// `$setup(...) ;` and the other system timing checks (§13.5).
    TIMING_CHECK,
    /// `primitive ... endprimitive` (§8).
    UDP_BODY,
    /// `output [reg] name` or `input name` of a primitive (§8.1, §8.2).
    UDP_PORT_DECL,
    /// The `initial name = constant ;` of a sequential primitive (§8.2).
    UDP_INITIAL,
    /// A `table ... endtable` block (§8.1.4, §8.2.2).
    UDP_TABLE,
    /// One row of a primitive table.
    UDP_ENTRY,
    /// The symbol groups of one row, split by its `:` separators.
    UDP_SYMBOLS,
    /// One `design ... ;` of a configuration (§13.3.1).
    CONFIG_DESIGN,
    /// One `instance ... ;` of a configuration (§13.3.2).
    CONFIG_INSTANCE,
    /// One `cell ... ;` of a configuration (§13.3.3).
    CONFIG_CELL,
    /// A `liblist` of a cell clause.
    CONFIG_LIBLIST,
    /// A `use ... ;` of a cell clause.
    CONFIG_USE,
    /// A `cell [.lib] [design]` reference in a configuration.
    CELL_REF,
    /// The parameter overrides of a use clause of a configuration (§A.1.5).
    CONFIG_PARAM_LIST,
    /// One override of that list: `.name(value)`.
    CONFIG_PARAM,
    /// A list of comma-separated elements.
    LIST,

    // ---- nodes of IEEE 1800, a production of Annex A each
    /// A data type that is not one keyword: a struct, a union, an enum, a
    /// type named by an identifier or `type ( expression )`, with its packed
    /// dimensions (§A.2.2.1).
    DATA_TYPE,
    /// The `[a:b]`, `[n]`, `[]`, `[$]`, `[$:n]`, `[*]` or `[type]` after a
    /// declared name (§A.2.2.1 `variable_dimension`).
    UNPACKED_DIMENSION,
    /// `typedef data_type name {dimension} ;` (§A.2.1.3, §6.18).
    TYPEDEF_DECL,
    /// `struct [packed [signing]] { member }` (§A.2.2.1, §7.2).
    STRUCT_DECL,
    /// `union [packed [signing]] { member }` (§A.2.2.1, §7.3).
    UNION_DECL,
    /// One `data_type name {, name} ;` of a struct or a union.
    STRUCT_MEMBER,
    /// `enum [base_type] { name, name = value, ... }` (§A.2.2.1, §6.19).
    ENUM_DECL,
    /// One `name [range] [= value]` of an enum.
    ENUM_NAME,
    /// `import pkg::* , pkg::item ;` (§A.1.1, §26.3).
    IMPORT_DECL,
    /// One `pkg::*` or `pkg::item` of an import.
    IMPORT_ITEM,
    /// `export *::export ;` or `export pkg::* ;` of a package (§26.3).
    EXPORT_DECL,
    /// `package name ; { item } endpackage [: name]` (§A.1.1, §26.1).
    PACKAGE_DECL,
    /// `interface name ... endinterface` (§A.1.2, §25).
    INTERFACE_DECL,
    /// `modport name ( ports ) {, name ( ports )}` (§A.1.2, §25.7).
    MODPORT_DECL,
    /// One `name ( ... )` of a modport declaration.
    MODPORT_ITEM,
    /// One `input logic [7:0] data`, `.name([expr])`, `import task` or
    /// `export function` of a modport.
    MODPORT_PORT,
    /// `timeunit 1ns ;`, `timeunit 1ns / 1ps ;`, `timeprecision 1ps ;`
    /// (§A.1.1, §3.14.2).
    TIMEUNIT_DECL,
    /// `nettype data_type name [with task] ;` (§A.2.1.1, §6.6.7).
    NETTYPE_DECL,
    /// `final statement` (§A.6.1, §9.2.3).
    FINAL,
    /// `wait_order ( event {, event} ) statement [else statement]` (§A.6.5,
    /// §15.5.4).
    WAIT_ORDER_STMT,
    /// `do statement while ( expr ) ;` (§A.6.1, §12.7.5).
    DO_WHILE_STMT,
    /// `foreach ( array [ loop variables ] ) statement` (§A.6.1, §12.7.3).
    FOREACH_STMT,
    /// `break ;` (§A.6.1, §12.8).
    BREAK_STMT,
    /// `continue ;` (§A.6.1, §12.8).
    CONTINUE_STMT,
    /// `return [expression] ;` (§A.6.1, §12.8).
    RETURN_STMT,
    /// An expression followed by `;`, as a statement: `void'(f());` (§A.6.1).
    EXPR_STMT,
    /// `lvalue ++ ;`, `++ lvalue ;` and the like (§A.6.1, §10.5.1).
    INC_DEC_STMT,
    /// A postfix `++` or `--` of an expression (§A.8.1, §11.4.1).
    POSTFIX_EXPR,
    /// `'{ element, key: element, ... }` (§A.8.1, §5.10, §10.9).
    ASSIGN_PATTERN,
    /// An assignment pattern expression with its own type (§10.9, A.6.7.1).
    TYPED_ASSIGN_PATTERN,
    /// One element of an assignment pattern, with its optional key.
    PATTERN_ITEM,
    /// A pattern of `matches` or a case pattern: `tagged name [pattern]`,
    /// `.name`, `*` (§A.6.5, §A.8.4, §12.6).
    PATTERN,
    /// The `&&& expression` after a pattern, its guard (§A.6.7.1, §12.6.3).
    PATTERN_GUARD,
    /// A conditional predicate of more than one term:
    /// `expression &&& expression {&&& expression}` (§A.6.6, §12.4); each
    /// term after the first is a `PATTERN_GUARD`.
    COND_PREDICATE,
    /// The `&&& expression` after the event of a timing check argument
    /// (§A.7.5.2).
    TIMING_CONDITION,
    /// `expression matches pattern [&&& expression]` (§A.8.1, §12.6).
    MATCHES_EXPR,
    /// `expression inside { ... }` (§A.8.1, §11.4.13).
    INSIDE_EXPR,
    /// The `[low : high]` of an `inside` list (§11.4.13).
    VALUE_RANGE,
    /// `{<< [size] { ... }}` and `{>> [size] { ... }}` (§A.8.1, §11.4.14).
    STREAM_CONCAT,
    /// The slice size of a streaming concatenation, an expression or a
    /// simple type (§A.8.1, §11.4.14).
    SLICE_SIZE,
    /// `type'(expression)` (§A.8.1, §6.24).
    CAST_EXPR,
    /// `type ( expression )` as a type or a primary (§A.2.2.1, §6.23).
    TYPE_EXPR,
    /// `new [size] [(value)]` and `new [(arguments)]` (§A.8.1, §7.7.1, §8.7).
    NEW_EXPR,
    /// `tagged member [expression]` (§A.8.1, §11.9).
    TAGGED_EXPR,
    /// `with ( expression )` after an array method, `with [ range ]` in a
    /// streaming concatenation, or an inline constraint (§18.7).
    WITH_CLAUSE,
    /// `let name ( ports ) = expression ;` (§11.12).
    LET_DECL,
    /// `bind target [ : target {, target} ] instantiation ;`, where a target
    /// is a scope or an instance and the instantiation is an
    /// `INSTANTIATION` without its `;` (§23.11).
    BIND_DECL,

    // ---- nodes of the verification half of IEEE 1800, a production of
    // Annex A each
    /// `program name [ ( ports ) ] ; { item } endprogram [: name]` (§A.1.4,
    /// §24.3).
    PROGRAM_DECL,
    /// `[virtual] [class | interface] name [#( values )]` as a type: in a
    /// declaration, an `extends` or an `implements` clause (§A.2.2.1
    /// `class_type`, `virtual_interface`, §8.3, §8.25).
    CLASS_TYPE,
    /// `[virtual] class name ... endclass [: name]` and `interface class`
    /// (§A.1.2, §8.1, §8.26).
    CLASS_DECL,
    /// One item of a class body (§A.1.2 `class_item`).
    CLASS_ITEM,
    /// A method of a class with its qualifiers: a declaration or a
    /// prototype (§A.1.2 `class_method`, §8.24).
    CLASS_METHOD,
    /// `[static] constraint name { ... }`, the prototype `constraint name ;`
    /// and the out-of-block `constraint class :: name { ... }` (§A.1.2,
    /// §18.5.1, §18.5.11).
    CONSTRAINT_DECL,
    /// The `{ ... }` of a constraint declaration or of a `with` clause
    /// (§A.2.4 `constraint_block`).
    CONSTRAINT_BLOCK,
    /// One constraint of a constraint block (§A.2.4 `constraint_expression`).
    CONSTRAINT_ITEM,
    /// `solve names before names ;` (§A.2.4, §18.5.10).
    SOLVE_BEFORE,
    /// `expression dist { dist_item }` (§A.2.5, §18.5.4).
    DIST_EXPR,
    /// One `value [:= | :/ weight]` of a `dist` list (§A.2.5 `dist_item`).
    DIST_ITEM,
    /// `randcase expression : statement ... endcase` (§A.6.15, §18.16).
    RANDCASE_STMT,
    /// `randsequence ( [ name ] ) production ... endsequence` (§18.17).
    RANDSEQUENCE_STMT,
    /// One `[ type ] name : item ;` of a `randsequence` (§18.17 `production`).
    PRODUCTION,
    /// One item of a production, or one alternative of it (§18.17).
    PRODUCTION_ITEM,
    /// `sequence name [ ( ports ) ] ; ... sequence_expr ; endsequence`
    /// (§A.1.5, §16.7).
    SEQUENCE_DECL,
    /// `property name [ ( ports ) ] ; ... property_spec ; endproperty`
    /// (§A.1.5, §16.15).
    PROPERTY_DECL,
    /// `[clocking_event] [disable iff ( expression )] property_expr`
    /// (§A.2.10 `property_spec`).
    PROPERTY_SPEC,
    /// `assert property ( property_spec ) action_block`, and the `assume`,
    /// `cover` and `restrict` forms (§A.6.15, §16.12).
    CONCURRENT_ASSERTION,
    /// `assert ( expression ) action_block`, deferred with `#0` or `final`
    /// (§A.6.15 `immediate_assertion`, §16.2), and `expect`.
    IMMEDIATE_ASSERTION,
    /// `[pass statement] [else fail statement]` of an assertion (§A.6.15).
    ACTION_BLOCK,
    /// `## n`, `## [a:b]`, `## [a:$]`, `## [*]` (§A.2.10 `cycle_delay_range`).
    CYCLE_DELAY,
    /// The `[* n]`, `[-> n]` or `[= n]` after a sequence (§A.2.10, §16.9).
    SEQUENCE_REPEAT,
    /// `first_match ( sequence_expr [ ( match items ) ] )` (§A.2.10, §16.9).
    FIRST_MATCH_EXPR,
    /// A property operator over a sequence or a property: the implications
    /// `|->`, `|=>`, `#-#`, `#=#`, the `until` family, `implies`, `iff`,
    /// and the prefix `not`, `always`, `s_always`, `eventually`,
    /// `s_eventually`, `nexttime`, `s_nexttime` and the four abort forms
    /// (§A.2.10 `property_expr`).
    PROPERTY_EXPR,
    /// A sequence operator over expressions: `##`, `and`, `or`,
    /// `throughout`, `within`, `intersect`, and a clocking event before a
    /// sequence (§A.2.10 `sequence_expr`).
    SEQUENCE_EXPR,
    /// `if ( expression ) expr [else expr]` in a property, a constraint or
    /// a production (§A.2.10, §18.17).
    PROPERTY_IF,
    /// `case ( expression ) expr : expr ; ... endcase` in a property or a
    /// production (§A.2.10, §18.17).
    PROPERTY_CASE,
    /// `[default | global] clocking name event ;` or `... { item }
    /// endclocking [: name]` (§A.1.4, §14).
    CLOCKING_DECL,
    /// `default disable iff ( expression ) ;` (§16.15).
    DEFAULT_DISABLE_DECL,
    /// One item of a clocking block (§A.1.4 `clocking_item`).
    CLOCKING_ITEM,
    /// The `#10ns` or `posedge #1step` skew of a clocking direction
    /// (§A.1.4 `clocking_skew`).
    CLOCKING_SKEW,
    /// The statement `clocking cb ; { statement } endclocking` (§A.6.1,
    /// §14.13).
    CLOCKING_BLOCK,
    /// `covergroup name [( args )] [coverage_event] { item } endgroup`
    /// (§A.1.5, §19).
    COVERGROUP_DECL,
    /// `coverpoint expression [iff ( expression )] { bins } ;` (§A.1.5, §19.5).
    COVERPOINT_DECL,
    /// `cross identifier , identifier { bins } ;` (§A.1.5, §19.6).
    CROSS_DECL,
    /// `bins name = selection ;`, `ignore_bins` and `illegal_bins` (§A.1.5,
    /// §19.5.1).
    BINS_DECL,
    /// `option.name = expression ;` or `type_option.name = expression ;`
    /// (§A.1.5 `coverage_option`, §19.7).
    COVERAGE_OPTION,
    /// `import "DPI-C" [context|pure] function ... ;` (§A.2.3, §35.5).
    DPI_IMPORT_DECL,
    /// `export "DPI-C" [context] function|task name ;` (§A.2.3, §35.5).
    DPI_EXPORT_DECL,
    /// `checker name [ ( ports ) ] ; { item } endchecker [: name]` (§A.1.5,
    /// §17).
    CHECKER_DECL,
    /// One item of a checker body (§A.1.5 `checker_item`).
    CHECKER_ITEM,
}

use crate::Language;

impl SyntaxKind {
    /// Whether a token kind is trivia: kept in the tree and skipped by the
    /// parser.
    pub fn is_trivia(self) -> bool {
        matches!(
            self,
            Self::WHITESPACE | Self::NEWLINE | Self::COMMENT | Self::DIRECTIVE
        )
    }

    /// Whether a kind is a keyword of Annex B: of IEEE 1364-2005 or of
    /// IEEE 1800.
    pub fn is_keyword(self) -> bool {
        self >= Self::KW_always && self <= Self::KW_within
    }

    /// Whether a kind is a keyword IEEE 1800 reserves (its Annex B) and
    /// Verilog-2005 does not: an identifier, read as Verilog-2005.
    pub fn is_systemverilog_keyword(self) -> bool {
        self >= Self::KW_accept_on && self <= Self::KW_within
    }

    /// Whether a kind is a token rather than a node or trivia.
    pub fn is_token(self) -> bool {
        self < Self::SOURCE_FILE
    }

    /// Whether a kind is a node of the tree.
    pub fn is_node(self) -> bool {
        self >= Self::SOURCE_FILE
    }

    /// The keyword of Annex B of IEEE 1364-2005 an identifier spells, if any.
    pub fn from_keyword(text: &str) -> Option<SyntaxKind> {
        Some(match text {
            "always" => KW_always,
            "and" => KW_and,
            "assign" => KW_assign,
            "automatic" => KW_automatic,
            "begin" => KW_begin,
            "buf" => KW_buf,
            "bufif0" => KW_bufif0,
            "bufif1" => KW_bufif1,
            "case" => KW_case,
            "casex" => KW_casex,
            "casez" => KW_casez,
            "cell" => KW_cell,
            "cmos" => KW_cmos,
            "config" => KW_config,
            "deassign" => KW_deassign,
            "default" => KW_default,
            "defparam" => KW_defparam,
            "design" => KW_design,
            "disable" => KW_disable,
            "edge" => KW_edge,
            "else" => KW_else,
            "end" => KW_end,
            "endcase" => KW_endcase,
            "endconfig" => KW_endconfig,
            "endfunction" => KW_endfunction,
            "endgenerate" => KW_endgenerate,
            "endmodule" => KW_endmodule,
            "endprimitive" => KW_endprimitive,
            "endspecify" => KW_endspecify,
            "endtable" => KW_endtable,
            "endtask" => KW_endtask,
            "event" => KW_event,
            "for" => KW_for,
            "force" => KW_force,
            "forever" => KW_forever,
            "fork" => KW_fork,
            "function" => KW_function,
            "generate" => KW_generate,
            "genvar" => KW_genvar,
            "highz0" => KW_highz0,
            "highz1" => KW_highz1,
            "if" => KW_if,
            "ifnone" => KW_ifnone,
            "incdir" => KW_incdir,
            "include" => KW_include,
            "initial" => KW_initial,
            "inout" => KW_inout,
            "input" => KW_input,
            "instance" => KW_instance,
            "integer" => KW_integer,
            "join" => KW_join,
            "large" => KW_large,
            "liblist" => KW_liblist,
            "library" => KW_library,
            "localparam" => KW_localparam,
            "macromodule" => KW_macromodule,
            "medium" => KW_medium,
            "module" => KW_module,
            "nand" => KW_nand,
            "negedge" => KW_negedge,
            "nmos" => KW_nmos,
            "nor" => KW_nor,
            "noshowcancelled" => KW_noshowcancelled,
            "not" => KW_not,
            "notif0" => KW_notif0,
            "notif1" => KW_notif1,
            "or" => KW_or,
            "output" => KW_output,
            "parameter" => KW_parameter,
            "pmos" => KW_pmos,
            "posedge" => KW_posedge,
            "primitive" => KW_primitive,
            "pull0" => KW_pull0,
            "pull1" => KW_pull1,
            "pulldown" => KW_pulldown,
            "pullup" => KW_pullup,
            "pulsestyle_ondetect" => KW_pulsestyle_ondetect,
            "pulsestyle_onevent" => KW_pulsestyle_onevent,
            "rcmos" => KW_rcmos,
            "real" => KW_real,
            "realtime" => KW_realtime,
            "reg" => KW_reg,
            "release" => KW_release,
            "repeat" => KW_repeat,
            "rnmos" => KW_rnmos,
            "rpmos" => KW_rpmos,
            "rtran" => KW_rtran,
            "rtranif0" => KW_rtranif0,
            "rtranif1" => KW_rtranif1,
            "scalared" => KW_scalared,
            "showcancelled" => KW_showcancelled,
            "signed" => KW_signed,
            "small" => KW_small,
            "specify" => KW_specify,
            "specparam" => KW_specparam,
            "strong0" => KW_strong0,
            "strong1" => KW_strong1,
            "supply0" => KW_supply0,
            "supply1" => KW_supply1,
            "table" => KW_table,
            "task" => KW_task,
            "time" => KW_time,
            "tran" => KW_tran,
            "tranif0" => KW_tranif0,
            "tranif1" => KW_tranif1,
            "tri" => KW_tri,
            "tri0" => KW_tri0,
            "tri1" => KW_tri1,
            "triand" => KW_triand,
            "trior" => KW_trior,
            "trireg" => KW_trireg,
            "unsigned" => KW_unsigned,
            "use" => KW_use,
            "uwire" => KW_uwire,
            "vectored" => KW_vectored,
            "wait" => KW_wait,
            "wand" => KW_wand,
            "weak0" => KW_weak0,
            "weak1" => KW_weak1,
            "while" => KW_while,
            "wire" => KW_wire,
            "wor" => KW_wor,
            "xnor" => KW_xnor,
            "xor" => KW_xor,
            _ => return None,
        })
    }

    /// The keyword IEEE 1800 reserves and IEEE 1364-2005 does not, which an
    /// identifier spells, if any (Annex B of each).
    pub fn systemverilog_keyword(text: &str) -> Option<SyntaxKind> {
        Some(match text {
            "accept_on" => KW_accept_on,
            "alias" => KW_alias,
            "always_comb" => KW_always_comb,
            "always_ff" => KW_always_ff,
            "always_latch" => KW_always_latch,
            "assert" => KW_assert,
            "assume" => KW_assume,
            "before" => KW_before,
            "bind" => KW_bind,
            "bin" => KW_bin,
            "bins" => KW_bins,
            "binsof" => KW_binsof,
            "bit" => KW_bit,
            "break" => KW_break,
            "byte" => KW_byte,
            "chandle" => KW_chandle,
            "checker" => KW_checker,
            "class" => KW_class,
            "clocking" => KW_clocking,
            "const" => KW_const,
            "constraint" => KW_constraint,
            "context" => KW_context,
            "continue" => KW_continue,
            "cover" => KW_cover,
            "covergroup" => KW_covergroup,
            "coverpoint" => KW_coverpoint,
            "cross" => KW_cross,
            "dist" => KW_dist,
            "do" => KW_do,
            "endchecker" => KW_endchecker,
            "endclass" => KW_endclass,
            "endclocking" => KW_endclocking,
            "endgroup" => KW_endgroup,
            "endinterface" => KW_endinterface,
            "endpackage" => KW_endpackage,
            "endprogram" => KW_endprogram,
            "endproperty" => KW_endproperty,
            "endsequence" => KW_endsequence,
            "enum" => KW_enum,
            "eventually" => KW_eventually,
            "expect" => KW_expect,
            "export" => KW_export,
            "extends" => KW_extends,
            "extern" => KW_extern,
            "final" => KW_final,
            "first_match" => KW_first_match,
            "foreach" => KW_foreach,
            "forkjoin" => KW_forkjoin,
            "global" => KW_global,
            "iff" => KW_iff,
            "ignore_bins" => KW_ignore_bins,
            "illegal_bins" => KW_illegal_bins,
            "implements" => KW_implements,
            "implies" => KW_implies,
            "import" => KW_import,
            "inside" => KW_inside,
            "int" => KW_int,
            "interconnect" => KW_interconnect,
            "interface" => KW_interface,
            "intersect" => KW_intersect,
            "join_any" => KW_join_any,
            "join_none" => KW_join_none,
            "let" => KW_let,
            "local" => KW_local,
            "logic" => KW_logic,
            "longint" => KW_longint,
            "matches" => KW_matches,
            "modport" => KW_modport,
            "nettype" => KW_nettype,
            "new" => KW_new,
            "nexttime" => KW_nexttime,
            "null" => KW_null,
            "package" => KW_package,
            "packed" => KW_packed,
            "priority" => KW_priority,
            "program" => KW_program,
            "property" => KW_property,
            "protected" => KW_protected,
            "pure" => KW_pure,
            "rand" => KW_rand,
            "randc" => KW_randc,
            "randcase" => KW_randcase,
            "randsequence" => KW_randsequence,
            "ref" => KW_ref,
            "reject_on" => KW_reject_on,
            "restrict" => KW_restrict,
            "return" => KW_return,
            "s_always" => KW_s_always,
            "s_eventually" => KW_s_eventually,
            "s_nexttime" => KW_s_nexttime,
            "s_until" => KW_s_until,
            "s_until_with" => KW_s_until_with,
            "sequence" => KW_sequence,
            "shortint" => KW_shortint,
            "shortreal" => KW_shortreal,
            "soft" => KW_soft,
            "solve" => KW_solve,
            "static" => KW_static,
            "string" => KW_string,
            "strong" => KW_strong,
            "struct" => KW_struct,
            "super" => KW_super,
            "sync_accept_on" => KW_sync_accept_on,
            "sync_reject_on" => KW_sync_reject_on,
            "tagged" => KW_tagged,
            "this" => KW_this,
            "throughout" => KW_throughout,
            "timeprecision" => KW_timeprecision,
            "timeunit" => KW_timeunit,
            "type" => KW_type,
            "typedef" => KW_typedef,
            "union" => KW_union,
            "unique" => KW_unique,
            "unique0" => KW_unique0,
            "until" => KW_until,
            "until_with" => KW_until_with,
            "untyped" => KW_untyped,
            "var" => KW_var,
            "virtual" => KW_virtual,
            "void" => KW_void,
            "wait_order" => KW_wait_order,
            "weak" => KW_weak,
            "wildcard" => KW_wildcard,
            "with" => KW_with,
            "within" => KW_within,
            _ => return None,
        })
    }

    /// The keyword an identifier spells when the text is read in `language`:
    /// the keywords of IEEE 1364-2005, and for IEEE 1800 the keywords it
    /// reserves as well.
    pub fn from_keyword_in(text: &str, language: Language) -> Option<SyntaxKind> {
        Self::from_keyword(text).or_else(|| {
            language
                .is_systemverilog()
                .then(|| Self::systemverilog_keyword(text))
                .flatten()
        })
    }

    /// Whether a keyword names a net type (§A.1.4, §7), the `interconnect`
    /// of IEEE 1800 included.
    pub fn is_net_type(self) -> bool {
        matches!(
            self,
            Self::KW_wire
                | Self::KW_tri
                | Self::KW_tri0
                | Self::KW_tri1
                | Self::KW_wand
                | Self::KW_wor
                | Self::KW_triand
                | Self::KW_trior
                | Self::KW_supply0
                | Self::KW_supply1
                | Self::KW_trireg
                | Self::KW_uwire
                | Self::KW_interconnect
        )
    }

    /// Whether a keyword names a 2-state or 4-state integer vector type:
    /// `bit`, `logic` or `reg` (IEEE 1800 §6.3).
    pub fn is_integer_vector_type(self) -> bool {
        matches!(self, Self::KW_bit | Self::KW_logic | Self::KW_reg)
    }

    /// Whether a keyword names an integer atom type: `byte`, `shortint`,
    /// `int`, `longint`, `integer` or `time` (IEEE 1800 §6.3).
    pub fn is_integer_atom_type(self) -> bool {
        matches!(
            self,
            Self::KW_byte
                | Self::KW_shortint
                | Self::KW_int
                | Self::KW_longint
                | Self::KW_integer
                | Self::KW_time
        )
    }

    /// Whether a keyword names a real type: `real`, `shortreal` or
    /// `realtime` (IEEE 1800 §6.3.2).
    pub fn is_non_integer_type(self) -> bool {
        matches!(self, Self::KW_real | Self::KW_shortreal | Self::KW_realtime)
    }

    /// Whether a keyword is a data type that is one word: an integer or a
    /// real type, `string` or `chandle` (IEEE 1800 §6.3, §6.16).
    pub fn is_data_type_keyword(self) -> bool {
        self.is_integer_vector_type()
            || self.is_integer_atom_type()
            || self.is_non_integer_type()
            || matches!(self, Self::KW_string | Self::KW_chandle)
    }

    /// Whether a keyword names a lifetime: `automatic` or `static`
    /// (IEEE 1800 §6.21, §13.4.1).
    pub fn is_lifetime(self) -> bool {
        matches!(self, Self::KW_automatic | Self::KW_static)
    }

    /// Whether a keyword names a port direction, including SystemVerilog's `ref`.
    pub fn is_port_direction(self) -> bool {
        matches!(
            self,
            Self::KW_input | Self::KW_output | Self::KW_inout | Self::KW_ref
        )
    }

    /// Whether a keyword opens a process: `always`, `always_comb`,
    /// `always_ff` or `always_latch` (IEEE 1800 §9.2.2).
    pub fn is_always_keyword(self) -> bool {
        matches!(
            self,
            Self::KW_always | Self::KW_always_comb | Self::KW_always_ff | Self::KW_always_latch
        )
    }

    /// Whether a keyword opens a case statement: `case`, `casez` or `casex`.
    pub fn is_case_keyword(self) -> bool {
        matches!(self, Self::KW_case | Self::KW_casez | Self::KW_casex)
    }

    /// Whether a keyword opens a block: `begin` or `fork`.
    pub fn is_block_start(self) -> bool {
        matches!(self, Self::KW_begin | Self::KW_fork)
    }

    /// Whether a keyword closes a block: `end`, `join`, `join_any` or
    /// `join_none` (IEEE 1800 §9.3.2).
    pub fn is_block_end(self) -> bool {
        matches!(
            self,
            Self::KW_end | Self::KW_join | Self::KW_join_any | Self::KW_join_none
        )
    }

    /// Whether a keyword qualifies an `if` or a `case` statement: `unique`,
    /// `unique0` or `priority` (IEEE 1800 §12.4.2).
    pub fn is_uniqueness_qualifier(self) -> bool {
        matches!(self, Self::KW_unique | Self::KW_unique0 | Self::KW_priority)
    }

    /// Whether a keyword opens an item of the verification half of IEEE
    /// 1800, in a body or in a class: a class, a program, a checker, a
    /// clocking block, a property, a sequence, a covergroup, a constraint,
    /// or a method or a property of a class with its qualifiers.
    pub fn is_verification_item(self) -> bool {
        matches!(
            self,
            Self::KW_class
                | Self::KW_program
                | Self::KW_checker
                | Self::KW_clocking
                | Self::KW_property
                | Self::KW_sequence
                | Self::KW_covergroup
                | Self::KW_constraint
                | Self::KW_extern
                | Self::KW_pure
                | Self::KW_virtual
                | Self::KW_rand
                | Self::KW_randc
                | Self::KW_local
                | Self::KW_protected
                | Self::KW_assert
                | Self::KW_assume
                | Self::KW_cover
                | Self::KW_restrict
        )
    }

    /// Whether a keyword closes a construct of the verification half of
    /// IEEE 1800, and so ends the item or the statement before it.
    pub fn is_verification_end(self) -> bool {
        matches!(
            self,
            Self::KW_endclass
                | Self::KW_endprogram
                | Self::KW_endclocking
                | Self::KW_endproperty
                | Self::KW_endsequence
                | Self::KW_endgroup
                | Self::KW_endchecker
        )
    }

    /// Whether IEEE 1800 lets `: name` follow a keyword that closes a
    /// construct, as in `endclass : c` (§9.3.4, §A.1.2, §A.1.5, §A.2.6,
    /// §A.2.7, §A.2.10, §A.2.11, §A.5.1, §A.6.11).
    pub fn takes_end_label(self) -> bool {
        self.is_block_end()
            || self.is_verification_end()
            || matches!(
                self,
                Self::KW_endmodule
                    | Self::KW_endinterface
                    | Self::KW_endpackage
                    | Self::KW_endprimitive
                    | Self::KW_endconfig
                    | Self::KW_endfunction
                    | Self::KW_endtask
            )
    }

    /// Whether a keyword names a gate type (§7.1) or a switch type (§7.1.5).
    pub fn is_gate_type(self) -> bool {
        matches!(
            self,
            Self::KW_and
                | Self::KW_nand
                | Self::KW_or
                | Self::KW_nor
                | Self::KW_xor
                | Self::KW_xnor
                | Self::KW_buf
                | Self::KW_not
                | Self::KW_bufif0
                | Self::KW_bufif1
                | Self::KW_notif0
                | Self::KW_notif1
                | Self::KW_nmos
                | Self::KW_pmos
                | Self::KW_cmos
                | Self::KW_rnmos
                | Self::KW_rpmos
                | Self::KW_rcmos
                | Self::KW_tran
                | Self::KW_tranif0
                | Self::KW_tranif1
                | Self::KW_rtran
                | Self::KW_rtranif0
                | Self::KW_rtranif1
                | Self::KW_pullup
                | Self::KW_pulldown
        )
    }

    /// Whether a keyword opens a module or a primitive.
    pub fn is_module_keyword(self) -> bool {
        matches!(self, Self::KW_module | Self::KW_macromodule)
    }

    /// The binary operator a compound assignment names, `+` for `+=` up to
    /// `>>>` for `>>>=` (IEEE 1800 §11.4.1); `None` for any other kind.
    pub fn compound_assignment_operator(self) -> Option<SyntaxKind> {
        Some(match self {
            Self::PLUS_EQ => Self::PLUS,
            Self::DASH_EQ => Self::DASH,
            Self::STAR_EQ => Self::STAR,
            Self::SLASH_EQ => Self::SLASH,
            Self::PERCENT_EQ => Self::PERCENT,
            Self::AMP_EQ => Self::AMP,
            Self::PIPE_EQ => Self::PIPE,
            Self::CARET_EQ => Self::CARET,
            Self::SHL_EQ => Self::SHL,
            Self::SHR_EQ => Self::SHR,
            Self::ASHL_EQ => Self::ASHL,
            Self::ASHR_EQ => Self::ASHR,
            _ => return None,
        })
    }

    /// The name a token kind prints in a diagnostic.
    pub fn name(self) -> &'static str {
        self.token_name().unwrap_or("token")
    }

    fn token_name(self) -> Option<&'static str> {
        Some(match self {
            Self::WHITESPACE => "white space",
            Self::NEWLINE => "new line",
            Self::COMMENT => "comment",
            Self::DIRECTIVE => "compiler directive",
            Self::INT_NUMBER | Self::BASED_DIGITS => "a number",
            Self::REAL_NUMBER => "a real number",
            Self::BASE => "a number base",
            Self::UNBASED => "an unbased literal",
            Self::APOSTROPHE => "`'`",
            Self::COLON2 => "`::`",
            Self::PLUS2 => "`++`",
            Self::DASH2 => "`--`",
            Self::AND3 => "`&&&`",
            Self::TIME_UNIT => "a time unit",
            Self::PLUS_EQ => "`+=`",
            Self::DASH_EQ => "`-=`",
            Self::STAR_EQ => "`*=`",
            Self::SLASH_EQ => "`/=`",
            Self::PERCENT_EQ => "`%=`",
            Self::AMP_EQ => "`&=`",
            Self::PIPE_EQ => "`|=`",
            Self::CARET_EQ => "`^=`",
            Self::SHL_EQ => "`<<=`",
            Self::SHR_EQ => "`>>=`",
            Self::ASHL_EQ => "`<<<=`",
            Self::ASHR_EQ => "`>>>=`",
            Self::STRING => "a string",
            Self::IDENT | Self::ESCAPED_IDENT => "an identifier",
            Self::SYSTEM_IDENT => "a system identifier",
            Self::MACRO_CALL => "a text macro",
            Self::LPAREN => "`(`",
            Self::RPAREN => "`)`",
            Self::LBRACE => "`{`",
            Self::RBRACE => "`}`",
            Self::LBRACKET => "`[`",
            Self::RBRACKET => "`]`",
            Self::SEMI => "`;`",
            Self::COLON => "`:`",
            Self::COMMA => "`,`",
            Self::DOT => "`.`",
            Self::QUESTION => "`?`",
            Self::AT => "`@`",
            Self::HASH => "`#`",
            Self::DOLLAR => "`$`",
            Self::TICK => "`` ` ``",
            Self::EQ => "`=`",
            Self::PLUS => "`+`",
            Self::DASH => "`-`",
            Self::STAR => "`*`",
            Self::SLASH => "`/`",
            Self::PERCENT => "`%`",
            Self::LT => "`<`",
            Self::GT => "`>`",
            Self::BANG => "`!`",
            Self::TILDE => "`~`",
            Self::AMP => "`&`",
            Self::PIPE => "`|`",
            Self::CARET => "`^`",
            Self::LE => "`<=`",
            Self::GE => "`>=`",
            Self::EQ2 => "`==`",
            Self::NE => "`!=`",
            Self::EQ3 => "`===`",
            Self::NE3 => "`!==`",
            Self::EQ_QUESTION => "`==?`",
            Self::NE_QUESTION => "`!=?`",
            Self::SHL => "`<<`",
            Self::SHR => "`>>`",
            Self::ASHL => "`<<<`",
            Self::ASHR => "`>>>`",
            Self::AND2 => "`&&`",
            Self::OR2 => "`||`",
            Self::POW => "`**`",
            Self::PLUS_COLON => "`+:`",
            Self::DASH_COLON => "`-:`",
            Self::ARROW => "`->`",
            Self::EQUIV => "`<->`",
            Self::TILDE_AMP => "`~&`",
            Self::TILDE_PIPE => "`~|`",
            Self::TILDE_CARET | Self::CARET_TILDE => "`~^`",
            Self::EQ_GT => "`=>`",
            Self::STAR_GT => "`*>`",
            Self::UNKNOWN => "an unknown character",
            Self::EOF => "the end of the file",
            KW_module | KW_macromodule => "`module`",
            _ if self.is_keyword() => {
                return keyword_text(self);
            }
            _ => return None,
        })
    }
}

use crate::syntax_kind::SyntaxKind::*;

/// The source text of a keyword kind.
fn keyword_text(kind: SyntaxKind) -> Option<&'static str> {
    KEYWORD_TEXTS
        .iter()
        .find(|(_, keyword)| *keyword == kind)
        .map(|(text, _)| *text)
}

/// Every keyword of Annex B with its kind, in the order of the enum.
const KEYWORD_TEXTS: &[(&str, SyntaxKind)] = &[
    ("always", SyntaxKind::KW_always),
    ("and", SyntaxKind::KW_and),
    ("assign", SyntaxKind::KW_assign),
    ("automatic", SyntaxKind::KW_automatic),
    ("begin", SyntaxKind::KW_begin),
    ("buf", SyntaxKind::KW_buf),
    ("bufif0", SyntaxKind::KW_bufif0),
    ("bufif1", SyntaxKind::KW_bufif1),
    ("case", SyntaxKind::KW_case),
    ("casex", SyntaxKind::KW_casex),
    ("casez", SyntaxKind::KW_casez),
    ("cell", SyntaxKind::KW_cell),
    ("cmos", SyntaxKind::KW_cmos),
    ("config", SyntaxKind::KW_config),
    ("deassign", SyntaxKind::KW_deassign),
    ("default", SyntaxKind::KW_default),
    ("defparam", SyntaxKind::KW_defparam),
    ("design", SyntaxKind::KW_design),
    ("disable", SyntaxKind::KW_disable),
    ("edge", SyntaxKind::KW_edge),
    ("else", SyntaxKind::KW_else),
    ("end", SyntaxKind::KW_end),
    ("endcase", SyntaxKind::KW_endcase),
    ("endconfig", SyntaxKind::KW_endconfig),
    ("endfunction", SyntaxKind::KW_endfunction),
    ("endgenerate", SyntaxKind::KW_endgenerate),
    ("endmodule", SyntaxKind::KW_endmodule),
    ("endprimitive", SyntaxKind::KW_endprimitive),
    ("endspecify", SyntaxKind::KW_endspecify),
    ("endtable", SyntaxKind::KW_endtable),
    ("endtask", SyntaxKind::KW_endtask),
    ("event", SyntaxKind::KW_event),
    ("for", SyntaxKind::KW_for),
    ("force", SyntaxKind::KW_force),
    ("forever", SyntaxKind::KW_forever),
    ("fork", SyntaxKind::KW_fork),
    ("function", SyntaxKind::KW_function),
    ("generate", SyntaxKind::KW_generate),
    ("genvar", SyntaxKind::KW_genvar),
    ("highz0", SyntaxKind::KW_highz0),
    ("highz1", SyntaxKind::KW_highz1),
    ("if", SyntaxKind::KW_if),
    ("ifnone", SyntaxKind::KW_ifnone),
    ("incdir", SyntaxKind::KW_incdir),
    ("include", SyntaxKind::KW_include),
    ("initial", SyntaxKind::KW_initial),
    ("inout", SyntaxKind::KW_inout),
    ("input", SyntaxKind::KW_input),
    ("instance", SyntaxKind::KW_instance),
    ("integer", SyntaxKind::KW_integer),
    ("join", SyntaxKind::KW_join),
    ("large", SyntaxKind::KW_large),
    ("liblist", SyntaxKind::KW_liblist),
    ("library", SyntaxKind::KW_library),
    ("localparam", SyntaxKind::KW_localparam),
    ("macromodule", SyntaxKind::KW_macromodule),
    ("medium", SyntaxKind::KW_medium),
    ("module", SyntaxKind::KW_module),
    ("nand", SyntaxKind::KW_nand),
    ("negedge", SyntaxKind::KW_negedge),
    ("nmos", SyntaxKind::KW_nmos),
    ("nor", SyntaxKind::KW_nor),
    ("noshowcancelled", SyntaxKind::KW_noshowcancelled),
    ("not", SyntaxKind::KW_not),
    ("notif0", SyntaxKind::KW_notif0),
    ("notif1", SyntaxKind::KW_notif1),
    ("or", SyntaxKind::KW_or),
    ("output", SyntaxKind::KW_output),
    ("parameter", SyntaxKind::KW_parameter),
    ("pmos", SyntaxKind::KW_pmos),
    ("posedge", SyntaxKind::KW_posedge),
    ("primitive", SyntaxKind::KW_primitive),
    ("pull0", SyntaxKind::KW_pull0),
    ("pull1", SyntaxKind::KW_pull1),
    ("pulldown", SyntaxKind::KW_pulldown),
    ("pullup", SyntaxKind::KW_pullup),
    ("pulsestyle_ondetect", SyntaxKind::KW_pulsestyle_ondetect),
    ("pulsestyle_onevent", SyntaxKind::KW_pulsestyle_onevent),
    ("rcmos", SyntaxKind::KW_rcmos),
    ("real", SyntaxKind::KW_real),
    ("realtime", SyntaxKind::KW_realtime),
    ("reg", SyntaxKind::KW_reg),
    ("release", SyntaxKind::KW_release),
    ("repeat", SyntaxKind::KW_repeat),
    ("rnmos", SyntaxKind::KW_rnmos),
    ("rpmos", SyntaxKind::KW_rpmos),
    ("rtran", SyntaxKind::KW_rtran),
    ("rtranif0", SyntaxKind::KW_rtranif0),
    ("rtranif1", SyntaxKind::KW_rtranif1),
    ("scalared", SyntaxKind::KW_scalared),
    ("showcancelled", SyntaxKind::KW_showcancelled),
    ("signed", SyntaxKind::KW_signed),
    ("small", SyntaxKind::KW_small),
    ("specify", SyntaxKind::KW_specify),
    ("specparam", SyntaxKind::KW_specparam),
    ("strong0", SyntaxKind::KW_strong0),
    ("strong1", SyntaxKind::KW_strong1),
    ("supply0", SyntaxKind::KW_supply0),
    ("supply1", SyntaxKind::KW_supply1),
    ("table", SyntaxKind::KW_table),
    ("task", SyntaxKind::KW_task),
    ("time", SyntaxKind::KW_time),
    ("tran", SyntaxKind::KW_tran),
    ("tranif0", SyntaxKind::KW_tranif0),
    ("tranif1", SyntaxKind::KW_tranif1),
    ("tri", SyntaxKind::KW_tri),
    ("tri0", SyntaxKind::KW_tri0),
    ("tri1", SyntaxKind::KW_tri1),
    ("triand", SyntaxKind::KW_triand),
    ("trior", SyntaxKind::KW_trior),
    ("trireg", SyntaxKind::KW_trireg),
    ("unsigned", SyntaxKind::KW_unsigned),
    ("use", SyntaxKind::KW_use),
    ("uwire", SyntaxKind::KW_uwire),
    ("vectored", SyntaxKind::KW_vectored),
    ("wait", SyntaxKind::KW_wait),
    ("wand", SyntaxKind::KW_wand),
    ("weak0", SyntaxKind::KW_weak0),
    ("weak1", SyntaxKind::KW_weak1),
    ("while", SyntaxKind::KW_while),
    ("wire", SyntaxKind::KW_wire),
    ("wor", SyntaxKind::KW_wor),
    ("xnor", SyntaxKind::KW_xnor),
    ("xor", SyntaxKind::KW_xor),
    ("accept_on", SyntaxKind::KW_accept_on),
    ("alias", SyntaxKind::KW_alias),
    ("always_comb", SyntaxKind::KW_always_comb),
    ("always_ff", SyntaxKind::KW_always_ff),
    ("always_latch", SyntaxKind::KW_always_latch),
    ("assert", SyntaxKind::KW_assert),
    ("assume", SyntaxKind::KW_assume),
    ("before", SyntaxKind::KW_before),
    ("bind", SyntaxKind::KW_bind),
    ("bin", SyntaxKind::KW_bin),
    ("bins", SyntaxKind::KW_bins),
    ("binsof", SyntaxKind::KW_binsof),
    ("bit", SyntaxKind::KW_bit),
    ("break", SyntaxKind::KW_break),
    ("byte", SyntaxKind::KW_byte),
    ("chandle", SyntaxKind::KW_chandle),
    ("checker", SyntaxKind::KW_checker),
    ("class", SyntaxKind::KW_class),
    ("clocking", SyntaxKind::KW_clocking),
    ("const", SyntaxKind::KW_const),
    ("constraint", SyntaxKind::KW_constraint),
    ("context", SyntaxKind::KW_context),
    ("continue", SyntaxKind::KW_continue),
    ("cover", SyntaxKind::KW_cover),
    ("covergroup", SyntaxKind::KW_covergroup),
    ("coverpoint", SyntaxKind::KW_coverpoint),
    ("cross", SyntaxKind::KW_cross),
    ("dist", SyntaxKind::KW_dist),
    ("do", SyntaxKind::KW_do),
    ("endchecker", SyntaxKind::KW_endchecker),
    ("endclass", SyntaxKind::KW_endclass),
    ("endclocking", SyntaxKind::KW_endclocking),
    ("endgroup", SyntaxKind::KW_endgroup),
    ("endinterface", SyntaxKind::KW_endinterface),
    ("endpackage", SyntaxKind::KW_endpackage),
    ("endprogram", SyntaxKind::KW_endprogram),
    ("endproperty", SyntaxKind::KW_endproperty),
    ("endsequence", SyntaxKind::KW_endsequence),
    ("enum", SyntaxKind::KW_enum),
    ("eventually", SyntaxKind::KW_eventually),
    ("expect", SyntaxKind::KW_expect),
    ("export", SyntaxKind::KW_export),
    ("extends", SyntaxKind::KW_extends),
    ("extern", SyntaxKind::KW_extern),
    ("final", SyntaxKind::KW_final),
    ("first_match", SyntaxKind::KW_first_match),
    ("foreach", SyntaxKind::KW_foreach),
    ("forkjoin", SyntaxKind::KW_forkjoin),
    ("global", SyntaxKind::KW_global),
    ("iff", SyntaxKind::KW_iff),
    ("ignore_bins", SyntaxKind::KW_ignore_bins),
    ("illegal_bins", SyntaxKind::KW_illegal_bins),
    ("implements", SyntaxKind::KW_implements),
    ("implies", SyntaxKind::KW_implies),
    ("import", SyntaxKind::KW_import),
    ("inside", SyntaxKind::KW_inside),
    ("int", SyntaxKind::KW_int),
    ("interconnect", SyntaxKind::KW_interconnect),
    ("interface", SyntaxKind::KW_interface),
    ("intersect", SyntaxKind::KW_intersect),
    ("join_any", SyntaxKind::KW_join_any),
    ("join_none", SyntaxKind::KW_join_none),
    ("let", SyntaxKind::KW_let),
    ("local", SyntaxKind::KW_local),
    ("logic", SyntaxKind::KW_logic),
    ("longint", SyntaxKind::KW_longint),
    ("matches", SyntaxKind::KW_matches),
    ("modport", SyntaxKind::KW_modport),
    ("nettype", SyntaxKind::KW_nettype),
    ("new", SyntaxKind::KW_new),
    ("nexttime", SyntaxKind::KW_nexttime),
    ("null", SyntaxKind::KW_null),
    ("package", SyntaxKind::KW_package),
    ("packed", SyntaxKind::KW_packed),
    ("priority", SyntaxKind::KW_priority),
    ("program", SyntaxKind::KW_program),
    ("property", SyntaxKind::KW_property),
    ("protected", SyntaxKind::KW_protected),
    ("pure", SyntaxKind::KW_pure),
    ("rand", SyntaxKind::KW_rand),
    ("randc", SyntaxKind::KW_randc),
    ("randcase", SyntaxKind::KW_randcase),
    ("randsequence", SyntaxKind::KW_randsequence),
    ("ref", SyntaxKind::KW_ref),
    ("reject_on", SyntaxKind::KW_reject_on),
    ("restrict", SyntaxKind::KW_restrict),
    ("return", SyntaxKind::KW_return),
    ("s_always", SyntaxKind::KW_s_always),
    ("s_eventually", SyntaxKind::KW_s_eventually),
    ("s_nexttime", SyntaxKind::KW_s_nexttime),
    ("s_until", SyntaxKind::KW_s_until),
    ("s_until_with", SyntaxKind::KW_s_until_with),
    ("sequence", SyntaxKind::KW_sequence),
    ("shortint", SyntaxKind::KW_shortint),
    ("shortreal", SyntaxKind::KW_shortreal),
    ("soft", SyntaxKind::KW_soft),
    ("solve", SyntaxKind::KW_solve),
    ("static", SyntaxKind::KW_static),
    ("string", SyntaxKind::KW_string),
    ("strong", SyntaxKind::KW_strong),
    ("struct", SyntaxKind::KW_struct),
    ("super", SyntaxKind::KW_super),
    ("sync_accept_on", SyntaxKind::KW_sync_accept_on),
    ("sync_reject_on", SyntaxKind::KW_sync_reject_on),
    ("tagged", SyntaxKind::KW_tagged),
    ("this", SyntaxKind::KW_this),
    ("throughout", SyntaxKind::KW_throughout),
    ("timeprecision", SyntaxKind::KW_timeprecision),
    ("timeunit", SyntaxKind::KW_timeunit),
    ("type", SyntaxKind::KW_type),
    ("typedef", SyntaxKind::KW_typedef),
    ("union", SyntaxKind::KW_union),
    ("unique", SyntaxKind::KW_unique),
    ("unique0", SyntaxKind::KW_unique0),
    ("until", SyntaxKind::KW_until),
    ("until_with", SyntaxKind::KW_until_with),
    ("untyped", SyntaxKind::KW_untyped),
    ("var", SyntaxKind::KW_var),
    ("virtual", SyntaxKind::KW_virtual),
    ("void", SyntaxKind::KW_void),
    ("wait_order", SyntaxKind::KW_wait_order),
    ("weak", SyntaxKind::KW_weak),
    ("wildcard", SyntaxKind::KW_wildcard),
    ("with", SyntaxKind::KW_with),
    ("within", SyntaxKind::KW_within),
];
