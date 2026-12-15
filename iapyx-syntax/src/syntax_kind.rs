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
    TILDE_AMP,
    TILDE_PIPE,
    TILDE_CARET,
    CARET_TILDE,
    /// The unbased literals `'0`, `'1`, `'x` and `'z` of IEEE 1800, which
    /// Icarus Verilog also reads in its Verilog-2005 mode.
    UNBASED,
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

    // ---- nodes: a production of Annex A each
    /// The whole file (§A.1.3 `source_text`).
    SOURCE_FILE,
    /// Tokens the parser could not place (§ error recovery).
    ERROR,
    /// An `(* attribute_name = constant_expression *)` instance (§A.1.5,
    /// §5.1).
    ATTRIBUTE,
    ATTRIBUTE_LIST,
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
    /// A port direction keyword with its type.
    PORT_DIRECTION,
    /// `net_type [signed] [delay] {list_of_net_identifiers}` (§A.2.1.1).
    NET_DECL,
    /// The net type keyword.
    NET_TYPE,
    /// `reg [signed] [range] {list_of_variable_identifiers}` (§A.2.1.2).
    REG_DECL,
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
    /// The `[msb_constant_expression : lsb_constant_expression]` of a range.
    RANGE,
    /// An item of a module body (§A.1.4, §12.1.2).
    MODULE_ITEM,
    /// `parameter ... ;`, an override inside a module (§12.2.1).
    PARAM_OVERRIDE,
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
    /// A block's declaration (§9.8.1).
    BLOCK_ITEM,
    /// The name before a block's semicolon.
    BLOCK_NAME,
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
    /// An item declaration at the start of a task or function (§10.1.1).
    TF_ITEM,
    /// One port of a task or function (§A.2.1.1): `[input] [reg] [signed] [range] name`.
    TF_PORT,
    /// `generate ... endgenerate` and what is inside (§12.4).
    GENERATE_REGION,
    /// A `begin ... end` inside a generate region (§12.4.1).
    GENERATE_BLOCK,
    /// `if (expr) generate_item [else generate_item]` (§12.4.3).
    GENERATE_IF,
    /// `case (expr) ... endcase` inside a generate region (§12.4.4).
    GENERATE_CASE,
    /// One arm of a generate case.
    GENERATE_CASE_ITEM,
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
    /// One end of a path: a name with an optional select.
    PATH_TERMINAL,
    /// `[min:typ:max]` of a path delay.
    PATH_DELAY_VALUE,
    /// `if (expr) path_description = ...` (§13.3.3, §13.3.4).
    STATE_DEPENDENT_PATH,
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
    /// A list of comma-separated elements.
    LIST,
    /// A parenthesised list `( ... )` not covered by a more specific kind.
    PAREN_LIST,
}

impl SyntaxKind {
    /// Whether a token kind is trivia: kept in the tree and skipped by the
    /// parser.
    pub fn is_trivia(self) -> bool {
        matches!(
            self,
            Self::WHITESPACE | Self::NEWLINE | Self::COMMENT | Self::DIRECTIVE
        )
    }

    /// Whether a kind is a keyword of Annex B.
    pub fn is_keyword(self) -> bool {
        self >= Self::KW_always && self <= Self::KW_xor
    }

    /// Whether a kind is a token rather than a node or trivia.
    pub fn is_token(self) -> bool {
        self < Self::SOURCE_FILE
    }

    /// Whether a kind is a node of the tree.
    pub fn is_node(self) -> bool {
        self >= Self::SOURCE_FILE
    }

    /// The keyword of Annex B an identifier spells, if any.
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

    /// Whether a keyword names a net type (§A.1.4, §7).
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
];
