//! The typed view over the syntax tree.
//!
//! Every type here is a thin wrapper that casts a [`SyntaxNode`] of one
//! kind and gives its parts by their roles. The cast is checked: a node of
//! another kind is `None`, never a misread. The tree stays lossless and
//! untyped underneath. The wrappers of the productions IEEE 1800 adds to
//! Annex A read trees that `parse_systemverilog` builds; a wrapper that
//! reads a declaration also finds a type the tree wraps in a [`DATA_TYPE`]
//! node, which only those trees have.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use crate::parser::is_array_method_keyword;
use crate::syntax::{SyntaxElement, SyntaxNode, SyntaxToken};
use crate::syntax_kind::SyntaxKind::{self, *};
use crate::text::TextRange;

/// A node of the tree with one kind, seen through a type.
pub trait AstNode {
    /// The one kind a node of this type has.
    const KIND: SyntaxKind;

    /// The node itself.
    fn syntax(&self) -> &SyntaxNode;

    /// Wraps a node without checking its kind.
    fn from_syntax(node: SyntaxNode) -> Self
    where
        Self: Sized;

    /// Casts a node to this type when its kind matches.
    fn cast(node: SyntaxNode) -> Option<Self>
    where
        Self: Sized,
    {
        (node.kind() == Self::KIND).then(|| Self::from_syntax(node))
    }

    /// The source text of the node.
    fn text(&self) -> &str {
        self.syntax().text()
    }
}

macro_rules! node_type {
    ($(#[$doc:meta])* $name:ident = $kind:ident) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Eq, Debug)]
        pub struct $name(SyntaxNode);

        impl AstNode for $name {
            const KIND: SyntaxKind = $kind;

            fn syntax(&self) -> &SyntaxNode {
                &self.0
            }

            fn from_syntax(node: SyntaxNode) -> Self {
                Self(node)
            }
        }

        impl $name {
            /// The first child node of a kind.
            pub fn child(&self, kind: SyntaxKind) -> Option<SyntaxNode> {
                self.0.child_node(kind)
            }

            /// The children of a kind.
            pub fn children_of(&self, kind: SyntaxKind) -> impl Iterator<Item = SyntaxNode> + use<> {
                self.0.child_nodes(kind)
            }
        }
    };
}

node_type!(
    /// The whole file (§A.1.3 `source_text`).
    SourceFile = SOURCE_FILE
);
node_type!(
    /// A module or macromodule declaration.
    ModuleDecl = MODULE_DECL
);
node_type!(
    /// The header of a module: its keyword, name, parameters and ports.
    ModuleHeader = MODULE_HEADER
);
node_type!(
    /// The `( ... )` of a module header.
    PortList = PORT_LIST
);
node_type!(
    /// A port of a port list: a name, a concatenation or a declaration.
    Port = PORT
);
node_type!(
    /// An `input`, `output` or `inout` declaration.
    PortDecl = PORT_DECL
);
node_type!(
    /// A `parameter` or `localparam` declaration, or the `#( ... )` of a
    /// module header.
    ParamDecl = PARAM_DECL
);
node_type!(
    /// A `name = value` of a parameter list.
    ParamAssign = PARAM_ASSIGN
);
node_type!(
    /// A net declaration.
    NetDecl = NET_DECL
);
node_type!(
    /// A `reg`, `integer`, `real`, `time` or `realtime` declaration.
    VarDecl = VAR_DECL
);
node_type!(
    /// One name of a declaration's name list.
    DeclItem = DECL_ITEM
);
node_type!(
    /// A continuous assignment.
    ContAssign = CONT_ASSIGN
);
node_type!(
    /// An instantiation of modules, gates or primitives.
    Instantiation = INSTANTIATION
);
node_type!(
    /// One instance of an instantiation.
    Instance = INSTANCE
);
node_type!(
    /// The `( ... )` of an instance.
    PortConnections = PORT_CONNECTIONS
);
node_type!(
    /// One connection of an instance.
    PortConnection = PORT_CONNECTION
);
node_type!(
    /// A `defparam` declaration.
    Defparam = DEFPARAM
);
node_type!(
    /// An `always` construct.
    Always = ALWAYS
);
node_type!(
    /// An `initial` construct.
    Initial = INITIAL
);
node_type!(
    /// A function declaration.
    FunctionDecl = FUNCTION_DECL
);
node_type!(
    /// A task declaration.
    TaskDecl = TASK_DECL
);
node_type!(
    /// A port of a task or function.
    TfPort = TF_PORT
);
node_type!(
    /// A `generate` region.
    GenerateRegion = GENERATE_REGION
);
node_type!(
    /// An item of a generate region.
    GenerateItem = GENERATE_ITEM
);
node_type!(
    /// A conditional generate construct.
    GenerateIf = GENERATE_IF
);
node_type!(
    /// A case generate construct.
    GenerateCase = GENERATE_CASE
);
node_type!(
    /// A loop generate construct.
    GenerateFor = GENERATE_FOR
);
node_type!(
    /// A `begin ... end` block of a generate region.
    GenerateBlock = GENERATE_BLOCK
);
node_type!(
    /// A `specify` block.
    SpecifyBlock = SPECIFY_BLOCK
);
node_type!(
    /// One item of a specify block.
    SpecifyItem = SPECIFY_ITEM
);
node_type!(
    /// A `specparam` declaration.
    SpecparamDecl = SPECPARAM_DECL
);
node_type!(
    /// A `name = value` of a `specparam` declaration.
    SpecparamAssign = SPECPARAM_ASSIGN
);
node_type!(
    /// The `( reject , error )` of a `PATHPULSE$` specparam.
    PulseControl = PULSE_CONTROL
);
node_type!(
    /// A path declaration.
    PathDecl = PATH_DECL
);
node_type!(
    /// A path description: `(a => b)`, `(a, b *> c, d)` or
    /// `(posedge a *> (c, d +: e))`.
    PathDesc = PATH_DESC
);
node_type!(
    /// One end of a path, or an output of a [`PulseDecl`]: a name with an
    /// optional select.
    PathTerminal = PATH_TERMINAL
);
node_type!(
    /// A `pulsestyle_*` or `*showcancelled` declaration.
    PulseDecl = PULSE_DECL
);
node_type!(
    /// A system timing check.
    TimingCheck = TIMING_CHECK
);
node_type!(
    /// One argument of a system timing check.
    TimingCheckArg = ARG
);
node_type!(
    /// The `edge [ descriptor {, descriptor} ]` before the event of a
    /// timing check argument.
    EdgeControlSpecifier = EDGE_CONTROL_SPECIFIER
);
node_type!(
    /// One edge descriptor of an edge control specifier.
    EdgeDescriptor = EDGE_DESCRIPTOR
);
node_type!(
    /// A user-defined primitive declaration.
    UdpDecl = UDP_DECL
);
node_type!(
    /// One row of a primitive table.
    UdpEntry = UDP_ENTRY
);
node_type!(
    /// A configuration declaration.
    ConfigDecl = CONFIG_DECL
);
node_type!(
    /// One parameter override of a use clause of a configuration, as IEEE
    /// 1800 writes it (§A.1.5): `.parameter_identifier([expression])`.
    ConfigParam = CONFIG_PARAM
);
node_type!(
    /// A text macro substitution kept as an item.
    MacroItem = MACRO_ITEM
);
node_type!(
    /// A binary operation.
    BinaryExpr = BINARY_EXPR
);
node_type!(
    /// A unary operation.
    UnaryExpr = UNARY_EXPR
);
node_type!(
    /// `a ? b : c`.
    ConditionalExpr = CONDITIONAL_EXPR
);
node_type!(
    /// A literal number.
    Number = NUMBER
);
node_type!(
    /// A hierarchical identifier with selects.
    PathExpr = PATH_EXPR
);
node_type!(
    /// A concatenation `{a, b}`.
    Concat = CONCAT
);
node_type!(
    /// A replication `{n{a}}`.
    Replication = REPLICATION
);
node_type!(
    /// A call: `name(args)`.
    Call = CALL
);
node_type!(
    /// A member of the value of an expression, `make().x`, or a method
    /// called on it, `u.f(1).g()` (§A.8.1).
    MemberExpr = MEMBER_EXPR
);
node_type!(
    /// A select of the value of an expression, `f()[3:0]` (§A.8.1).
    SelectExpr = SELECT_EXPR
);
node_type!(
    /// The `( ... )` of a call.
    ArgList = ARG_LIST
);
node_type!(
    /// One argument of a call.
    Arg = ARG
);
node_type!(
    /// `min:typ:max`.
    MinTypMax = MIN_TYP_MAX
);
node_type!(
    /// A parenthesised expression.
    ParenExpr = PAREN_EXPR
);
node_type!(
    /// A delay `#...`.
    Delay = DELAY
);
node_type!(
    /// The left-hand side of an assignment.
    Lvalue = LVALUE
);
node_type!(
    /// A blocking assignment `a = b;`.
    BlockingAssign = BLOCKING_ASSIGN
);
node_type!(
    /// A nonblocking assignment `a <= b;`.
    NonblockingAssign = NONBLOCKING_ASSIGN
);
node_type!(
    /// A sequential block.
    SeqBlock = SEQ_BLOCK
);
node_type!(
    /// A parallel block.
    ParBlock = PAR_BLOCK
);
node_type!(
    /// An `if` statement.
    IfStmt = IF_STMT
);
node_type!(
    /// A `case` statement.
    CaseStmt = CASE_STMT
);
node_type!(
    /// One arm of a case statement.
    CaseItem = CASE_ITEM
);
node_type!(
    /// The `default` arm of a case statement.
    CaseDefault = CASE_DEFAULT
);
node_type!(
    /// A `for` statement.
    ForStmt = FOR_STMT
);
node_type!(
    /// A `while` statement.
    WhileStmt = WHILE_STMT
);
node_type!(
    /// A `repeat` statement.
    RepeatStmt = REPEAT_STMT
);
node_type!(
    /// A `forever` statement.
    ForeverStmt = FOREVER_STMT
);
node_type!(
    /// A `wait` statement.
    WaitStmt = WAIT_STMT
);
node_type!(
    /// A `wait_order` statement, with the events it waits for in order.
    WaitOrderStmt = WAIT_ORDER_STMT
);
node_type!(
    /// A `disable` statement.
    DisableStmt = DISABLE_STMT
);
node_type!(
    /// `-> event ;`.
    EventTrigger = EVENT_TRIGGER
);
node_type!(
    /// `assign`, `deassign`, `force` or `release` in a process.
    ProcdAssign = PROCD_ASSIGN
);
node_type!(
    /// A call of a task, as a statement.
    TaskEnable = TASK_ENABLE
);
node_type!(
    /// `#delay` before a statement or after `=`.
    DelayControl = DELAY_CONTROL
);
node_type!(
    /// `@event` before a statement or after `=`.
    EventControl = EVENT_CONTROL
);
node_type!(
    /// The `@(...)` expression of an event control.
    EventExpr = EVENT_EXPR
);

/// An expression of the tree: a node, or a literal that is a lone token:
/// a string, or a keyword such as `null`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Expr {
    Node(ExprKind),
    Str(SyntaxToken),
    /// A keyword literal such as `null`, which has no node of its own.
    Token(SyntaxToken),
}

impl Expr {
    /// The expression's text.
    pub fn text(&self) -> &str {
        match self {
            Expr::Node(kind) => kind.syntax().text(),
            Expr::Str(token) | Expr::Token(token) => token.text(),
        }
    }

    /// The source range of the expression's node or literal token.
    pub fn text_range(&self) -> TextRange {
        match self {
            Expr::Node(kind) => kind.syntax().text_range(),
            Expr::Str(token) | Expr::Token(token) => token.text_range(),
        }
    }

    /// The expression's node, when it is one.
    pub fn node(&self) -> Option<&SyntaxNode> {
        match self {
            Expr::Node(kind) => Some(kind.syntax()),
            Expr::Str(_) | Expr::Token(_) => None,
        }
    }

    /// The string literal's token, when the expression is one.
    pub fn string(&self) -> Option<&SyntaxToken> {
        match self {
            Expr::Str(token) => Some(token),
            Expr::Node(_) | Expr::Token(_) => None,
        }
    }
}

/// An expression node, by what it does (§A.8.1).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ExprKind {
    Binary(BinaryExpr),
    Unary(UnaryExpr),
    Conditional(ConditionalExpr),
    Number(Number),
    Path(PathExpr),
    Concat(Concat),
    Replication(Replication),
    Call(Call),
    /// A member of the value of an expression, or a method called on it.
    Member(MemberExpr),
    /// A select of the value of an expression.
    Select(SelectExpr),
    Paren(ParenExpr),
    MinTypMax(MinTypMax),
    Macro(MacroItem),
    Inside(InsideExpr),
    Matches(MatchesExpr),
    Pattern(AssignPattern),
    TypedPattern(TypedAssignPattern),
    Streaming(StreamConcat),
    Cast(CastExpr),
    Type(TypeExpr),
    New(NewExpr),
    Tagged(TaggedExpr),
    Postfix(PostfixExpr),
    /// An expression with its distribution list in an assertion or constraint (§A.2.5).
    Dist(DistExpr),
    /// A `## n` cycle delay before a sequence (§16.9).
    Cycle(CycleDelay),
    /// `first_match ( ... )` (§16.9).
    FirstMatch(FirstMatchExpr),
    /// Two sequences joined by `##`, `and`, `or`, `throughout`, `within` or
    /// `intersect`, or a clocking event before a sequence.
    Sequence(SequenceExpr),
    /// A property operator: an implication, `until`, `implies`, `iff` or a
    /// prefix operator (§16.12).
    Property(PropertyExpr),
    /// `if` or `case` inside a property or a sequence.
    PropertyConditional(SyntaxNode),
    Predicate(CondPredicate),
}

impl ExprKind {
    /// The expression's node.
    pub fn syntax(&self) -> &SyntaxNode {
        match self {
            ExprKind::Binary(node) => node.syntax(),
            ExprKind::Unary(node) => node.syntax(),
            ExprKind::Conditional(node) => node.syntax(),
            ExprKind::Number(node) => node.syntax(),
            ExprKind::Path(node) => node.syntax(),
            ExprKind::Concat(node) => node.syntax(),
            ExprKind::Replication(node) => node.syntax(),
            ExprKind::Call(node) => node.syntax(),
            ExprKind::Member(node) => node.syntax(),
            ExprKind::Select(node) => node.syntax(),
            ExprKind::Paren(node) => node.syntax(),
            ExprKind::MinTypMax(node) => node.syntax(),
            ExprKind::Macro(node) => node.syntax(),
            ExprKind::Inside(node) => node.syntax(),
            ExprKind::Matches(node) => node.syntax(),
            ExprKind::Pattern(node) => node.syntax(),
            ExprKind::TypedPattern(node) => node.syntax(),
            ExprKind::Streaming(node) => node.syntax(),
            ExprKind::Cast(node) => node.syntax(),
            ExprKind::Type(node) => node.syntax(),
            ExprKind::New(node) => node.syntax(),
            ExprKind::Tagged(node) => node.syntax(),
            ExprKind::Postfix(node) => node.syntax(),
            ExprKind::Dist(node) => node.syntax(),
            ExprKind::Cycle(node) => node.syntax(),
            ExprKind::FirstMatch(node) => node.syntax(),
            ExprKind::Sequence(node) => node.syntax(),
            ExprKind::Property(node) => node.syntax(),
            ExprKind::PropertyConditional(node) => node,
            ExprKind::Predicate(node) => node.syntax(),
        }
    }
}

/// Casts an expression node by the kind of its node. A plain `EXPR` node
/// stands for the expression it wraps, past an attribute instance that
/// precedes the expression inside it.
pub fn expr_of(node: SyntaxNode) -> Option<Expr> {
    if node.kind() == EXPR {
        return match node
            .children_with_tokens()
            .find(|element| !element.is_trivia() && element.kind() != ATTRIBUTE)?
        {
            crate::syntax::SyntaxElement::Node(inner) => expr_of(inner),
            crate::syntax::SyntaxElement::Token(token) => Some(token_expr(token)),
        };
    }
    expr_kind(node).map(Expr::Node)
}

/// Casts an expression node by the kind of its node.
pub fn expr_kind(node: SyntaxNode) -> Option<ExprKind> {
    if node.kind() == EXPR {
        return expr_of(node)?
            .node()
            .and_then(|inner| expr_kind(inner.clone()));
    }
    Some(match node.kind() {
        BINARY_EXPR => ExprKind::Binary(BinaryExpr::from_syntax(node)),
        UNARY_EXPR => ExprKind::Unary(UnaryExpr::from_syntax(node)),
        CONDITIONAL_EXPR => ExprKind::Conditional(ConditionalExpr::from_syntax(node)),
        NUMBER => ExprKind::Number(Number::from_syntax(node)),
        PATH_EXPR => ExprKind::Path(PathExpr::from_syntax(node)),
        CONCAT => ExprKind::Concat(Concat::from_syntax(node)),
        REPLICATION => ExprKind::Replication(Replication::from_syntax(node)),
        CALL => ExprKind::Call(Call::from_syntax(node)),
        MEMBER_EXPR => ExprKind::Member(MemberExpr::from_syntax(node)),
        SELECT_EXPR => ExprKind::Select(SelectExpr::from_syntax(node)),
        PAREN_EXPR => ExprKind::Paren(ParenExpr::from_syntax(node)),
        MIN_TYP_MAX => ExprKind::MinTypMax(MinTypMax::from_syntax(node)),
        MACRO_ITEM => ExprKind::Macro(MacroItem::from_syntax(node)),
        INSIDE_EXPR => ExprKind::Inside(InsideExpr::from_syntax(node)),
        MATCHES_EXPR => ExprKind::Matches(MatchesExpr::from_syntax(node)),
        ASSIGN_PATTERN => ExprKind::Pattern(AssignPattern::from_syntax(node)),
        TYPED_ASSIGN_PATTERN => ExprKind::TypedPattern(TypedAssignPattern::from_syntax(node)),
        STREAM_CONCAT => ExprKind::Streaming(StreamConcat::from_syntax(node)),
        CAST_EXPR => ExprKind::Cast(CastExpr::from_syntax(node)),
        TYPE_EXPR => ExprKind::Type(TypeExpr::from_syntax(node)),
        NEW_EXPR => ExprKind::New(NewExpr::from_syntax(node)),
        TAGGED_EXPR => ExprKind::Tagged(TaggedExpr::from_syntax(node)),
        POSTFIX_EXPR => ExprKind::Postfix(PostfixExpr::from_syntax(node)),
        DIST_EXPR => ExprKind::Dist(DistExpr::from_syntax(node)),
        CYCLE_DELAY => ExprKind::Cycle(CycleDelay::from_syntax(node)),
        FIRST_MATCH_EXPR => ExprKind::FirstMatch(FirstMatchExpr::from_syntax(node)),
        SEQUENCE_EXPR => ExprKind::Sequence(SequenceExpr::from_syntax(node)),
        PROPERTY_EXPR => ExprKind::Property(PropertyExpr::from_syntax(node)),
        PROPERTY_IF | PROPERTY_CASE => ExprKind::PropertyConditional(node),
        COND_PREDICATE => ExprKind::Predicate(CondPredicate::from_syntax(node)),
        _ => return None,
    })
}

/// Whether a node is an expression: an `EXPR`, or one of the nodes the
/// parser builds for an operator, a literal or a name.
pub fn is_expr(node: &SyntaxNode) -> bool {
    node.kind() == EXPR || expr_kind(node.clone()).is_some()
}

/// The expression nodes that are the direct children of a node.
pub fn exprs(node: &SyntaxNode) -> impl Iterator<Item = SyntaxNode> + use<> {
    node.children().filter(is_expr)
}

/// The first expression among a node's direct children, a string
/// literal included.
pub fn first_expr(node: &SyntaxNode) -> Option<Expr> {
    node.children_with_tokens().find_map(expr_from_element)
}

/// Every expression among a node's direct children, string literals
/// included.
pub fn all_exprs(node: SyntaxNode) -> impl Iterator<Item = Expr> + use<> {
    node.children_with_tokens().filter_map(expr_from_element)
}

fn exactly_one<T>(mut items: impl Iterator<Item = T>) -> Option<T> {
    let first = items.next()?;
    items.next().is_none().then_some(first)
}

/// The child nodes of a node other than its attribute instances: the
/// operands of an operator node beside the attribute that follows its
/// operator.
fn unattributed(node: &SyntaxNode) -> impl Iterator<Item = SyntaxNode> + use<> {
    node.children().filter(|child| child.kind() != ATTRIBUTE)
}

fn expr_from_element(element: SyntaxElement) -> Option<Expr> {
    match element {
        SyntaxElement::Node(node) => expr_of(node),
        SyntaxElement::Token(token) => (token.kind() == STRING).then_some(Expr::Str(token)),
    }
}

/// The expression a lone token stands for: a string literal, or a
/// keyword literal such as `null`.
fn token_expr(token: SyntaxToken) -> Expr {
    if token.kind() == STRING {
        Expr::Str(token)
    } else {
        Expr::Token(token)
    }
}

/// The first token of a node, as text.
fn first_text(node: &SyntaxNode) -> Option<&str> {
    node.first_token_text()
}

fn direct_tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> {
    node.children_with_tokens()
        .filter_map(SyntaxElement::into_token)
}

fn has_direct_token(node: &SyntaxNode, kind: SyntaxKind) -> bool {
    direct_tokens(node).any(|token| token.kind() == kind)
}

fn direct_token_text<'a>(node: &'a SyntaxNode, kinds: &[SyntaxKind]) -> Option<&'a str> {
    direct_tokens(node)
        .find(|token| kinds.contains(&token.kind()))
        .map(|token| node.text_at(token.text_range()))
}

fn first_text_past<'a>(node: &'a SyntaxNode, skip: &[SyntaxKind]) -> Option<&'a str> {
    node.children_with_tokens()
        .filter(|element| !skip.contains(&element.kind()))
        .filter_map(|element| match element {
            SyntaxElement::Node(child) => child.first_token(),
            SyntaxElement::Token(token) => Some(token),
        })
        .find(|token| !token.kind().is_trivia())
        .map(|token| node.text_at(token.text_range()))
}

/// The kind of the first thing a port writes, past its attribute instances.
fn first_written(port: &SyntaxNode) -> Option<SyntaxKind> {
    port.children_with_tokens()
        .map(|element| element.kind())
        .find(|kind| !kind.is_trivia() && *kind != ATTRIBUTE)
}

fn port_direction(node: &SyntaxNode) -> Option<&str> {
    direct_tokens(node)
        .find(|token| token.kind().is_port_direction())
        .map(|token| node.text_at(token.text_range()))
}

/// The name a `NAME` node spells.
fn name_of(node: &SyntaxNode) -> Option<&str> {
    node.child_text(NAME)
}

/// The `PARAM_ASSIGN` nodes under `node` that are parameter assignments:
/// those inside an attribute instance are its specifications, written the
/// same way, and are left out.
fn parameter_assignments(node: &SyntaxNode, found: &mut Vec<SyntaxNode>) {
    for child in node.children() {
        match child.kind() {
            PARAM_ASSIGN => found.push(child),
            ATTRIBUTE => {}
            _ => parameter_assignments(&child, found),
        }
    }
}

/// The tokens of a declaration before its first `=`. The tokens of an
/// attribute instance before the declaration are no part of it, and the `=`
/// of its specification is not the declaration's.
fn tokens_before_value(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> + use<> {
    let attributes: Vec<TextRange> = node
        .child_nodes(ATTRIBUTE)
        .map(|attribute| attribute.text_range())
        .collect();
    node.descendant_tokens()
        .filter(move |token| {
            let at = token.text_range();
            !attributes
                .iter()
                .any(|attribute| attribute.contains_range(at))
        })
        .take_while(|token| token.kind() != EQ)
}

/// A description of a source file: a module, a primitive, a configuration,
/// an interface, a package, a program, a class or a checker.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Description {
    Module(ModuleDecl),
    Udp(UdpDecl),
    Config(ConfigDecl),
    Interface(InterfaceDecl),
    Package(PackageDecl),
    Program(ProgramDecl),
    Class(ClassDecl),
    Checker(CheckerDecl),
}

impl Description {
    pub fn syntax(&self) -> &SyntaxNode {
        match self {
            Description::Module(module) => module.syntax(),
            Description::Udp(udp) => udp.syntax(),
            Description::Config(config) => config.syntax(),
            Description::Interface(interface) => interface.syntax(),
            Description::Package(package) => package.syntax(),
            Description::Program(program) => program.syntax(),
            Description::Class(class) => class.syntax(),
            Description::Checker(checker) => checker.syntax(),
        }
    }

    /// The description's name.
    pub fn name(&self) -> Option<&str> {
        match self {
            Description::Module(module) => module.name(),
            Description::Udp(udp) => udp.name(),
            Description::Config(config) => config.name(),
            Description::Interface(interface) => interface.name(),
            Description::Package(package) => package.name(),
            Description::Program(program) => program.name(),
            Description::Class(class) => class.name(),
            Description::Checker(checker) => checker.name(),
        }
    }
}

/// The design-unit keyword of an external header (§A.1.2). Only direct
/// tokens belong to the declaration itself; attributes and body items can
/// contain keywords of their own.
pub fn extern_header_keyword(node: &SyntaxNode) -> Option<&str> {
    if !matches!(node.kind(), MODULE_DECL | INTERFACE_DECL | PROGRAM_DECL) {
        return None;
    }
    let mut tokens = direct_tokens(node).filter(|token| !token.kind().is_trivia());
    if tokens.next()?.kind() != KW_extern {
        return None;
    }
    Some(node.text_at(tokens.next()?.text_range()))
}

/// An item of a module body, of an interface, of a package or of a
/// generate region (§A.1.4, §A.4.2).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Item {
    Port(PortDecl),
    Param(ParamDecl),
    Net(NetDecl),
    Var(VarDecl),
    Event(SyntaxNode),
    Genvar(SyntaxNode),
    Specparam(SpecparamDecl),
    Assign(ContAssign),
    Instantiation(Instantiation),
    Defparam(Defparam),
    /// `always`, `always_comb`, `always_ff`, `always_latch`, `initial` or
    /// `final` with its statement.
    Process(SyntaxNode),
    Function(FunctionDecl),
    Task(TaskDecl),
    Generate(GenerateRegion),
    Specify(SpecifyBlock),
    Macro(MacroItem),
    Typedef(TypedefDecl),
    Import(ImportDecl),
    Modport(ModportDecl),
    Timeunit(TimeunitDecl),
    /// An `export` declaration of a package.
    Export(SyntaxNode),
    Nettype(SyntaxNode),
    Let(SyntaxNode),
    Bind(SyntaxNode),
    /// A conditional, case or loop generate construct that stands in a
    /// body without a `generate` region, as IEEE 1800 allows (§27).
    GenerateConstruct(SyntaxNode),
    /// A class declaration (§8).
    Class(ClassDecl),
    /// A clocking block, `default clocking` or `global clocking` (§14).
    Clocking(ClockingDecl),
    /// A module's default assertion disable condition (§16.15).
    DefaultDisable(DefaultDisableDecl),
    /// A property declaration (§16.15).
    Property(PropertyDecl),
    /// A sequence declaration (§16.7).
    Sequence(SequenceDecl),
    /// A constraint declaration or prototype, outside its class (§18.5.1).
    Constraint(ConstraintDecl),
    /// A covergroup declaration (§19).
    Covergroup(CovergroupDecl),
    /// A checker declaration (§17).
    Checker(CheckerDecl),
    /// A concurrent assertion that stands in a body (§16.12), or a
    /// deferred immediate assertion that stands there.
    Assertion(SyntaxNode),
    /// An `import "DPI-C"` or `export "DPI-C"` declaration (§35).
    Dpi(SyntaxNode),
    /// An external design-unit header nested in a module or interface.
    ExternHeader(SyntaxNode),
    /// A module declared in a module (IEEE 1800 §23.4, §A.1.4).
    Module(ModuleDecl),
    /// An interface declared in a module or in an interface (IEEE 1800
    /// §25.3, §A.1.4, §A.1.6).
    Interface(InterfaceDecl),
    /// A program declared in a module or an interface (IEEE 1800 §24.3,
    /// §A.1.4, §A.1.6).
    Program(ProgramDecl),
    /// The parser could not read this item.
    Error(SyntaxNode),
}

impl Item {
    /// The item a `MODULE_ITEM` node holds, read by the kind of what is
    /// inside it.
    pub fn from_node(node: SyntaxNode) -> Item {
        let Some(inner) = node.child_after_attributes() else {
            return Item::Error(node);
        };
        match inner.kind() {
            PORT_DECL => Item::Port(PortDecl::from_syntax(inner)),
            PARAM_DECL => Item::Param(ParamDecl::from_syntax(inner)),
            NET_DECL => Item::Net(NetDecl::from_syntax(inner)),
            VAR_DECL => Item::Var(VarDecl::from_syntax(inner)),
            EVENT_DECL => Item::Event(inner),
            GENVAR_DECL => Item::Genvar(inner),
            SPECPARAM_DECL => Item::Specparam(SpecparamDecl::from_syntax(inner)),
            CONT_ASSIGN => Item::Assign(ContAssign::from_syntax(inner)),
            INSTANTIATION => Item::Instantiation(Instantiation::from_syntax(inner)),
            DEFPARAM => Item::Defparam(Defparam::from_syntax(inner)),
            ALWAYS | INITIAL | FINAL => Item::Process(inner),
            FUNCTION_DECL => Item::Function(FunctionDecl::from_syntax(inner)),
            TASK_DECL => Item::Task(TaskDecl::from_syntax(inner)),
            GENERATE_REGION => Item::Generate(GenerateRegion::from_syntax(inner)),
            SPECIFY_BLOCK => Item::Specify(SpecifyBlock::from_syntax(inner)),
            MACRO_ITEM => Item::Macro(MacroItem::from_syntax(inner)),
            TYPEDEF_DECL => Item::Typedef(TypedefDecl::from_syntax(inner)),
            IMPORT_DECL => Item::Import(ImportDecl::from_syntax(inner)),
            MODPORT_DECL => Item::Modport(ModportDecl::from_syntax(inner)),
            TIMEUNIT_DECL => Item::Timeunit(TimeunitDecl::from_syntax(inner)),
            EXPORT_DECL => Item::Export(inner),
            NETTYPE_DECL => Item::Nettype(inner),
            LET_DECL => Item::Let(inner),
            BIND_DECL => Item::Bind(inner),
            GENERATE_IF | GENERATE_CASE | GENERATE_FOR => Item::GenerateConstruct(inner),
            CLASS_DECL => Item::Class(ClassDecl::from_syntax(inner)),
            CLOCKING_DECL => Item::Clocking(ClockingDecl::from_syntax(inner)),
            DEFAULT_DISABLE_DECL => Item::DefaultDisable(DefaultDisableDecl::from_syntax(inner)),
            PROPERTY_DECL => Item::Property(PropertyDecl::from_syntax(inner)),
            SEQUENCE_DECL => Item::Sequence(SequenceDecl::from_syntax(inner)),
            CONSTRAINT_DECL => Item::Constraint(ConstraintDecl::from_syntax(inner)),
            COVERGROUP_DECL => Item::Covergroup(CovergroupDecl::from_syntax(inner)),
            CHECKER_DECL => Item::Checker(CheckerDecl::from_syntax(inner)),
            CONCURRENT_ASSERTION | IMMEDIATE_ASSERTION => Item::Assertion(inner),
            DPI_IMPORT_DECL | DPI_EXPORT_DECL => Item::Dpi(inner),
            _ if extern_header_keyword(&inner).is_some() => Item::ExternHeader(inner),
            MODULE_DECL => Item::Module(ModuleDecl::from_syntax(inner)),
            INTERFACE_DECL => Item::Interface(InterfaceDecl::from_syntax(inner)),
            PROGRAM_DECL => Item::Program(ProgramDecl::from_syntax(inner)),
            _ => Item::Error(node),
        }
    }

    /// The item's node.
    pub fn syntax(&self) -> &SyntaxNode {
        match self {
            Item::Port(node) => node.syntax(),
            Item::Param(node) => node.syntax(),
            Item::Net(node) => node.syntax(),
            Item::Var(node) => node.syntax(),
            Item::Event(node) | Item::Genvar(node) => node,
            Item::Specparam(node) => node.syntax(),
            Item::Assign(node) => node.syntax(),
            Item::Instantiation(node) => node.syntax(),
            Item::Defparam(node) => node.syntax(),
            Item::Process(node) => node,
            Item::Function(node) => node.syntax(),
            Item::Task(node) => node.syntax(),
            Item::Generate(node) => node.syntax(),
            Item::Specify(node) => node.syntax(),
            Item::Macro(node) => node.syntax(),
            Item::Typedef(node) => node.syntax(),
            Item::Import(node) => node.syntax(),
            Item::Modport(node) => node.syntax(),
            Item::Timeunit(node) => node.syntax(),
            Item::Export(node) | Item::Nettype(node) | Item::Let(node) | Item::Bind(node) => node,
            Item::GenerateConstruct(node) => node,
            Item::Class(node) => node.syntax(),
            Item::Clocking(node) => node.syntax(),
            Item::DefaultDisable(node) => node.syntax(),
            Item::Property(node) => node.syntax(),
            Item::Sequence(node) => node.syntax(),
            Item::Constraint(node) => node.syntax(),
            Item::Covergroup(node) => node.syntax(),
            Item::Checker(node) => node.syntax(),
            Item::Assertion(node) => node,
            Item::Dpi(node) | Item::ExternHeader(node) => node,
            Item::Module(node) => node.syntax(),
            Item::Interface(node) => node.syntax(),
            Item::Program(node) => node.syntax(),
            Item::Error(node) => node,
        }
    }

    /// The item's kind: the kind of the node inside.
    pub fn kind(&self) -> SyntaxKind {
        match self {
            Item::Port(_) => PORT_DECL,
            Item::Param(_) => PARAM_DECL,
            Item::Net(_) => NET_DECL,
            Item::Var(_) => VAR_DECL,
            Item::Event(_) => EVENT_DECL,
            Item::Genvar(_) => GENVAR_DECL,
            Item::Specparam(_) => SPECPARAM_DECL,
            Item::Assign(_) => CONT_ASSIGN,
            Item::Instantiation(_) => INSTANTIATION,
            Item::Defparam(_) => DEFPARAM,
            Item::Process(node) => node.kind(),
            Item::Function(_) => FUNCTION_DECL,
            Item::Task(_) => TASK_DECL,
            Item::Generate(_) => GENERATE_REGION,
            Item::Specify(_) => SPECIFY_BLOCK,
            Item::Macro(_) => MACRO_ITEM,
            Item::Typedef(_) => TYPEDEF_DECL,
            Item::Import(_) => IMPORT_DECL,
            Item::Modport(_) => MODPORT_DECL,
            Item::Timeunit(_) => TIMEUNIT_DECL,
            Item::Export(_) => EXPORT_DECL,
            Item::Nettype(_) => NETTYPE_DECL,
            Item::Let(_) => LET_DECL,
            Item::Bind(_) => BIND_DECL,
            Item::GenerateConstruct(node) => node.kind(),
            Item::Class(_) => CLASS_DECL,
            Item::Clocking(_) => CLOCKING_DECL,
            Item::DefaultDisable(_) => DEFAULT_DISABLE_DECL,
            Item::Property(_) => PROPERTY_DECL,
            Item::Sequence(_) => SEQUENCE_DECL,
            Item::Constraint(_) => CONSTRAINT_DECL,
            Item::Covergroup(_) => COVERGROUP_DECL,
            Item::Checker(_) => CHECKER_DECL,
            Item::Assertion(node) => node.kind(),
            Item::Dpi(node) | Item::ExternHeader(node) => node.kind(),
            Item::Module(_) => MODULE_DECL,
            Item::Interface(_) => INTERFACE_DECL,
            Item::Program(_) => PROGRAM_DECL,
            Item::Error(_) => ERROR,
        }
    }
}

/// A statement, by what it does (§A.6.1).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StmtKind {
    Null,
    /// A statement whose syntax could not be classified.
    Unclassified,
    Seq(SeqBlock),
    Par(ParBlock),
    If(IfStmt),
    Case(CaseStmt),
    For(ForStmt),
    While(WhileStmt),
    Repeat(RepeatStmt),
    Forever(ForeverStmt),
    /// `#delay statement`, the statement being possibly empty.
    Delay(DelayControl, Option<Box<Stmt>>),
    /// `@event statement`, the statement being possibly empty.
    Event(EventControl, Option<Box<Stmt>>),
    Wait(WaitStmt),
    /// `wait_order ( events ) statement [else statement]`.
    WaitOrder(WaitOrderStmt),
    Disable(DisableStmt),
    Trigger(EventTrigger),
    ProcdAssign(ProcdAssign),
    Blocking(BlockingAssign),
    Nonblocking(NonblockingAssign),
    Task(TaskEnable),
    /// A checker instantiated in procedural code (§17.3).
    CheckerInstantiation(Instantiation),
    Macro(MacroItem),
    /// `do statement while ( expression ) ;`.
    DoWhile(DoWhileStmt),
    /// `foreach ( array [ variables ] ) statement`.
    Foreach(ForeachStmt),
    Break,
    Continue,
    Return(ReturnStmt),
    /// An expression followed by `;`: `void'(f());`.
    Expr(ExprStmt),
    /// `lvalue ++ ;` or `++ lvalue ;`.
    IncDec(IncDecStmt),
    /// `assert property ( ... ) ...`, and the `assume`, `cover` and
    /// `restrict` forms (§16.12).
    Assertion(ConcurrentAssertion),
    /// An immediate assertion, deferred or not, and `expect` (§16.2).
    Immediate(ImmediateAssertion),
    /// `randcase ... endcase` (§18.16).
    Randcase(RandcaseStmt),
    /// `randsequence ... endsequence` (§18.17).
    Randsequence(RandsequenceStmt),
    /// `clocking cb ; ... endclocking` (§14.13).
    ClockingBlock(ClockingBlock),
    /// `## n statement`, the statement being possibly empty.
    Cycle(CycleDelay, Option<Box<Stmt>>),
}

/// A statement: a `STMT` node with what it does.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stmt {
    node: SyntaxNode,
    kind: StmtKind,
}

impl AstNode for Stmt {
    const KIND: SyntaxKind = STMT;

    fn syntax(&self) -> &SyntaxNode {
        &self.node
    }

    fn from_syntax(node: SyntaxNode) -> Self {
        let mut children = node.children();
        // A statement label (§A.6.3) and attribute instances precede
        // the child that describes what the statement does.
        let first = children.find(|child| !matches!(child.kind(), NAME | ATTRIBUTE));
        let kind = match first {
            None if node.kind() == NULL_STMT => StmtKind::Null,
            None => StmtKind::Unclassified,
            Some(child) => match child.kind() {
                NULL_STMT => StmtKind::Null,
                SEQ_BLOCK => StmtKind::Seq(SeqBlock::from_syntax(child)),
                PAR_BLOCK => StmtKind::Par(ParBlock::from_syntax(child)),
                IF_STMT => StmtKind::If(IfStmt::from_syntax(child)),
                CASE_STMT => StmtKind::Case(CaseStmt::from_syntax(child)),
                FOR_STMT => StmtKind::For(ForStmt::from_syntax(child)),
                WHILE_STMT => StmtKind::While(WhileStmt::from_syntax(child)),
                REPEAT_STMT => StmtKind::Repeat(RepeatStmt::from_syntax(child)),
                FOREVER_STMT => StmtKind::Forever(ForeverStmt::from_syntax(child)),
                WAIT_STMT => StmtKind::Wait(WaitStmt::from_syntax(child)),
                WAIT_ORDER_STMT => StmtKind::WaitOrder(WaitOrderStmt::from_syntax(child)),
                DISABLE_STMT => StmtKind::Disable(DisableStmt::from_syntax(child)),
                EVENT_TRIGGER => StmtKind::Trigger(EventTrigger::from_syntax(child)),
                PROCD_ASSIGN => StmtKind::ProcdAssign(ProcdAssign::from_syntax(child)),
                BLOCKING_ASSIGN => StmtKind::Blocking(BlockingAssign::from_syntax(child)),
                NONBLOCKING_ASSIGN => StmtKind::Nonblocking(NonblockingAssign::from_syntax(child)),
                TASK_ENABLE => StmtKind::Task(TaskEnable::from_syntax(child)),
                INSTANTIATION => StmtKind::CheckerInstantiation(Instantiation::from_syntax(child)),
                MACRO_ITEM => StmtKind::Macro(MacroItem::from_syntax(child)),
                DO_WHILE_STMT => StmtKind::DoWhile(DoWhileStmt::from_syntax(child)),
                FOREACH_STMT => StmtKind::Foreach(ForeachStmt::from_syntax(child)),
                BREAK_STMT => StmtKind::Break,
                CONTINUE_STMT => StmtKind::Continue,
                RETURN_STMT => StmtKind::Return(ReturnStmt::from_syntax(child)),
                EXPR_STMT => StmtKind::Expr(ExprStmt::from_syntax(child)),
                INC_DEC_STMT => StmtKind::IncDec(IncDecStmt::from_syntax(child)),
                CONCURRENT_ASSERTION => {
                    StmtKind::Assertion(ConcurrentAssertion::from_syntax(child))
                }
                IMMEDIATE_ASSERTION => StmtKind::Immediate(ImmediateAssertion::from_syntax(child)),
                RANDCASE_STMT => StmtKind::Randcase(RandcaseStmt::from_syntax(child)),
                RANDSEQUENCE_STMT => StmtKind::Randsequence(RandsequenceStmt::from_syntax(child)),
                CLOCKING_BLOCK => StmtKind::ClockingBlock(ClockingBlock::from_syntax(child)),
                CYCLE_DELAY => StmtKind::Cycle(
                    CycleDelay::from_syntax(child),
                    children.next().and_then(Stmt::cast).map(Box::new),
                ),
                DELAY_CONTROL => StmtKind::Delay(
                    DelayControl::from_syntax(child),
                    children.next().and_then(Stmt::cast).map(Box::new),
                ),
                EVENT_CONTROL => StmtKind::Event(
                    EventControl::from_syntax(child),
                    children.next().and_then(Stmt::cast).map(Box::new),
                ),
                _ => StmtKind::Unclassified,
            },
        };
        Self { node, kind }
    }
}

impl Stmt {
    /// The explicit block, or the implicit sequential block around a
    /// labeled statement (IEEE 1800 §9.3.5).
    pub fn block_scope(&self) -> Option<(&SyntaxNode, Option<SyntaxNode>)> {
        let prefix = self.node.child_node(NAME);
        let block = match self.kind() {
            StmtKind::Seq(block) => block.syntax(),
            StmtKind::Par(block) => block.syntax(),
            _ => return prefix.map(|label| (&self.node, Some(label))),
        };
        Some((block, prefix.or_else(|| block.child_node(NAME))))
    }

    /// What the statement does.
    pub fn kind(&self) -> &StmtKind {
        &self.kind
    }
}

/// The scope `node` opens, as the node whose names the scope holds and the
/// name of its block.
///
/// A block with a name opens a scope, and one without a name opens one only
/// where it declares something (IEEE 1800 §9.3.4). A label before any other
/// statement names a block around it (§9.3.5), whose node is the statement
/// itself. A `for` whose header declares its variable and a `foreach` open a
/// scope without a name, the latter also where it names no loop variable
/// (§12.7.1, §12.7.3). The braces of a `randsequence` production enclose
/// a code block with a scope of its own (§18.17).
pub fn opened_scope(node: &SyntaxNode) -> Option<(SyntaxNode, Option<SyntaxNode>)> {
    match node.kind() {
        STMT => {
            let statement = Stmt::from_syntax(node.clone());
            let (block, label) = statement.block_scope()?;
            (label.is_some() || block.child_node(BLOCK_ITEM).is_some())
                .then(|| (block.clone(), label))
        }
        FOR_STMT => {
            node.child_node(FOR_SPEC)?.child_node(VAR_DECL)?;
            Some((node.clone(), None))
        }
        FOREACH_STMT => Some((node.clone(), None)),
        PRODUCTION_ITEM if has_direct_token(node, LBRACE) => Some((node.clone(), None)),
        _ => None,
    }
}

/// The blocks the scope of `container` declares by their names, in source
/// order, each with the name of its block: the node of each one is the node
/// its names are held in ([`opened_scope`]). A statement that opens no
/// scope, a control statement or a block without a name that declares
/// nothing, passes the blocks written inside it to the scope around it, and
/// an expression declares none. A name is declared for the whole of the
/// scope it stands in (IEEE 1800-2017 §3.13 f), §23.9).
pub fn block_names(container: &SyntaxNode) -> Vec<(SyntaxNode, SyntaxNode)> {
    let mut names = Vec::new();
    let mut pending: Vec<_> = container.children().collect();
    while let Some(node) = pending.pop() {
        if let Some((block, label)) = opened_scope(&node) {
            names.extend(label.map(|label| (block, label)));
        } else if let Some(case) = CaseStmt::cast(node.clone()).filter(CaseStmt::is_matches) {
            // Each pattern scopes its guard and statement (§12.6.1). Only
            // a default arm can declare a block name in the enclosing scope.
            // Elaboration reports these statements as unsupported; when it
            // lowers them, it must scope each arm's block names itself.
            pending.extend(case.syntax().child_nodes(CASE_DEFAULT));
        } else if !matches!(node.kind(), EXPR | LVALUE | ATTRIBUTE) {
            pending.extend(node.children());
        }
    }
    names.reverse();
    names
}

/// A generate construct: a conditional, a case, a loop or a block.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum GenerateKind {
    If(GenerateIf),
    Case(GenerateCase),
    For(GenerateFor),
    Block(GenerateBlock),
    CheckerItem(CheckerItem),
    Item(Item),
}

impl GenerateItem {
    /// What the item is.
    pub fn kind(&self) -> GenerateKind {
        let Some(inner) = self.0.child_after_attributes() else {
            return GenerateKind::Item(Item::Error(self.0.clone()));
        };
        match inner.kind() {
            GENERATE_IF => GenerateKind::If(GenerateIf::from_syntax(inner)),
            GENERATE_CASE => GenerateKind::Case(GenerateCase::from_syntax(inner)),
            GENERATE_FOR => GenerateKind::For(GenerateFor::from_syntax(inner)),
            GENERATE_BLOCK => GenerateKind::Block(GenerateBlock::from_syntax(inner)),
            CHECKER_ITEM => GenerateKind::CheckerItem(CheckerItem::from_syntax(inner)),
            MODULE_ITEM => GenerateKind::Item(Item::from_node(inner)),
            // A module item stands directly in the generate item, without
            // the `MODULE_ITEM` a body wraps it in (A.4.2).
            _ => GenerateKind::Item(Item::from_node(self.0.clone())),
        }
    }
}

/// A specify item: a specparam, a path, a pulse declaration or a timing check.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SpecifyKind {
    Specparam(SpecparamDecl),
    Path(PathDecl),
    Pulse(PulseDecl),
    Check(TimingCheck),
    Error(SyntaxNode),
}

impl SpecifyItem {
    /// What the item is.
    pub fn kind(&self) -> SpecifyKind {
        let Some(inner) = self.0.child_after_attributes() else {
            return SpecifyKind::Error(self.0.clone());
        };
        match inner.kind() {
            SPECPARAM_DECL => SpecifyKind::Specparam(SpecparamDecl::from_syntax(inner)),
            SDP_CONDITION | PATH_DECL => {
                let path = self
                    .0
                    .child_node(PATH_DECL)
                    .unwrap_or_else(|| self.0.clone());
                SpecifyKind::Path(PathDecl::from_syntax(path))
            }
            PULSE_DECL => SpecifyKind::Pulse(PulseDecl::from_syntax(inner)),
            TIMING_CHECK => SpecifyKind::Check(TimingCheck::from_syntax(inner)),
            _ => SpecifyKind::Error(self.0.clone()),
        }
    }

    /// The `if ( expression )` or the `ifnone` before a state-dependent
    /// path, which the item holds beside its path declaration (A.7.4).
    pub fn path_condition(&self) -> Option<SyntaxNode> {
        self.0.child_node(SDP_CONDITION)
    }

    /// The condition of a state-dependent path, when it has one: the
    /// expression of its `if ( expression )`.
    pub fn condition(&self) -> Option<SyntaxNode> {
        exprs(&self.path_condition()?).next()
    }

    /// Whether the item is the `ifnone` path.
    pub fn is_ifnone(&self) -> bool {
        self.path_condition().is_some_and(|condition| {
            condition
                .first_token()
                .is_some_and(|token| token.kind() == KW_ifnone)
        })
    }
}

impl SourceFile {
    /// The file's definitions, excluding external design-unit headers (§23.5).
    pub fn definitions(&self) -> impl Iterator<Item = Description> + use<> {
        self.descriptions()
            .filter(|decl| extern_header_keyword(decl.syntax()).is_none())
    }

    /// The descriptions of the file, in order.
    pub fn descriptions(&self) -> impl Iterator<Item = Description> + use<> {
        self.0.children().filter_map(|node| match node.kind() {
            MODULE_DECL => Some(Description::Module(ModuleDecl::from_syntax(node))),
            UDP_DECL => Some(Description::Udp(UdpDecl::from_syntax(node))),
            CONFIG_DECL => Some(Description::Config(ConfigDecl::from_syntax(node))),
            INTERFACE_DECL => Some(Description::Interface(InterfaceDecl::from_syntax(node))),
            PACKAGE_DECL => Some(Description::Package(PackageDecl::from_syntax(node))),
            PROGRAM_DECL => Some(Description::Program(ProgramDecl::from_syntax(node))),
            CLASS_DECL => Some(Description::Class(ClassDecl::from_syntax(node))),
            CHECKER_DECL => Some(Description::Checker(CheckerDecl::from_syntax(node))),
            _ => None,
        })
    }

    /// The `ERROR` nodes the parser left where it could not parse.
    pub fn errors(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0.child_nodes(ERROR)
    }

    /// Every `ERROR` node in the file, at any depth.
    pub fn all_errors(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0.descendants().filter(|node| node.kind() == ERROR)
    }
}

impl ModuleDecl {
    /// The header up to and including its `;`.
    pub fn header(&self) -> Option<ModuleHeader> {
        ModuleHeader::cast(self.0.child_node(MODULE_HEADER)?)
    }

    /// The module's name.
    pub fn name(&self) -> Option<&str> {
        self.0
            .child_node(MODULE_HEADER)
            .and_then(|header| header.child_node(NAME))
            .map(|name| self.0.text_at(name.text_range()))
    }

    /// The keyword that opens the declaration: `module` or `macromodule`.
    pub fn keyword(&self) -> Option<&str> {
        direct_token_text(&self.0, &[KW_module, KW_macromodule])
    }

    /// The items of the body.
    pub fn items(&self) -> impl Iterator<Item = Item> + use<> {
        self.0.child_nodes(MODULE_ITEM).map(Item::from_node)
    }

    /// The `: name` after `endmodule`, when there is one (IEEE 1800).
    pub fn end_label(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }

    /// The `timeunit` and `timeprecision` declarations at the start of the
    /// body (IEEE 1800 §3.14.2).
    pub fn timeunits(&self) -> impl Iterator<Item = TimeunitDecl> + use<> {
        self.0
            .child_nodes(TIMEUNIT_DECL)
            .filter_map(TimeunitDecl::cast)
    }
}

impl ModuleHeader {
    /// The module's name.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The lifetime the module declares: `automatic` or `static`.
    pub fn lifetime(&self) -> Option<&str> {
        self.0
            .descendant_tokens()
            .find(|token| token.kind().is_lifetime())
            .map(|token| self.0.text_at(token.text_range()))
    }

    /// The `import` declarations of the header (IEEE 1800 §A.1.3).
    pub fn imports(&self) -> impl Iterator<Item = ImportDecl> + use<> {
        self.0.child_nodes(IMPORT_DECL).filter_map(ImportDecl::cast)
    }

    /// The parameter port list, `#( ... )`.
    pub fn params(&self) -> Option<ParamDecl> {
        ParamDecl::cast(self.0.child_node(PARAM_DECL)?)
    }

    /// The port list, `( ... )`.
    pub fn ports(&self) -> Option<PortList> {
        PortList::cast(self.0.child_node(PORT_LIST)?)
    }
}

impl PortList {
    /// The ports of the list, including empty slots in a non-ANSI header.
    pub fn ports(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0
            .children()
            .filter(|node| matches!(node.kind(), PORT | PORT_DECL))
    }
}

impl Port {
    /// The port's name, when it is a plain name.
    pub fn name(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }
}

impl PortDecl {
    /// The written direction keyword (`input`, `output`, `inout` or `ref`).
    pub fn direction(&self) -> Option<&str> {
        port_direction(&self.0)
    }

    /// The net type or `reg`, when the declaration names one.
    pub fn net_type(&self) -> Option<&str> {
        self.0.child_text(NET_TYPE)
    }

    /// The first `[msb:lsb]` before the names.
    pub fn range(&self) -> Option<SyntaxNode> {
        child_in_type(&self.0, DIMENSION)
    }

    /// Every `[msb:lsb]` before the names, the several packed dimensions
    /// of IEEE 1800 included.
    pub fn ranges(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        dims_in_type(&self.0)
    }

    /// The data type, when the port names one that is not a keyword.
    pub fn data_type(&self) -> Option<DataType> {
        DataType::cast(self.0.child_node(DATA_TYPE)?)
    }

    /// Whether the port declares a variable, `output var logic q`.
    pub fn is_var(&self) -> bool {
        self.0
            .descendant_tokens()
            .take_while(|token| !matches!(token.kind(), DECL_ITEM))
            .any(|token| token.kind() == KW_var)
    }

    /// Whether the port is `signed`.
    pub fn is_signed(&self) -> bool {
        has_signed_keyword(&self.0)
    }

    /// Whether the port has explicit interface syntax, `interface b` or
    /// `bus.modport b` (IEEE 1800-2017 §25). Resolving the unqualified
    /// name in `bus b` requires looking it up as a possible data type.
    pub fn is_interface_port(&self) -> bool {
        self.direction().is_none()
            && (self.0.first_token_text() == Some("interface") || self.0.child_node(NAME).is_some())
    }

    /// Whether the port is written `direction . name ( [expr] )`, which
    /// names the port apart from the object it binds (IEEE 1800-2017
    /// §23.2.2.1, §23.2.2.2): the dot follows the direction keyword directly.
    pub fn is_explicit_port(&self) -> bool {
        self.direction().is_some() && self.0.children_with_tokens().any(|part| part.kind() == DOT)
    }

    /// Whether the port takes the type of the port before it in the list, as
    /// the `b` of `input [7:0] a, b` does: it writes nothing before its
    /// declarator but attribute instances (IEEE 1800-2017 §23.2.2.3). A
    /// `NAME` there is the interface of an interface port, not a declarator.
    /// The first port of a list has none before it to take a type from.
    pub fn inherits_type(&self) -> bool {
        first_written(&self.0) == Some(DECL_ITEM)
    }

    /// The names declared.
    pub fn names(&self) -> Vec<DeclItem> {
        self.0
            .child_nodes(DECL_ITEM)
            .filter_map(DeclItem::cast)
            .collect()
    }
}

impl ParamDecl {
    /// The keyword that opens the declaration, when it has one. An
    /// attribute before it, `(* keep *) parameter W = 1`, comes first.
    pub fn keyword(&self) -> Option<&str> {
        self.0
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .find(|token| matches!(token.kind(), KW_parameter | KW_localparam))
            .map(|token| self.0.text_at(token.text_range()))
    }

    /// The parameter type: `integer`, `real`, `time` or `realtime`.
    pub fn param_type(&self) -> Option<&str> {
        tokens_before_value(&self.0)
            .find(|token| matches!(token.kind(), KW_integer | KW_real | KW_time | KW_realtime))
            .map(|token| token.kind().name())
    }

    /// The first `[msb:lsb]` before the names.
    pub fn range(&self) -> Option<SyntaxNode> {
        child_in_type(&self.0, DIMENSION)
    }

    /// Whether the parameter is `signed`.
    pub fn is_signed(&self) -> bool {
        has_signed_keyword(&self.0)
    }

    /// Whether the declaration (or the first declaration of a header list)
    /// is of a type parameter, `parameter type T`.
    pub fn is_type(&self) -> bool {
        if let Some(first) = self.declarations().next() {
            return first.is_type();
        }
        // A type reference such as `type(expr) P` is a DATA_TYPE node,
        // whereas the keyword declaring a type parameter is a direct token.
        self.0
            .children_with_tokens()
            .take_while(|element| element.kind() != PARAM_ASSIGN)
            .any(|element| element.kind() == KW_type)
    }

    /// The assignments of the declaration, a header's `#( ... )` list
    /// included. An attribute instance before the declaration is no
    /// assignment of it, though its specification is written as one is.
    pub fn assignments(&self) -> impl Iterator<Item = ParamAssign> + use<> {
        let mut found = Vec::new();
        parameter_assignments(&self.0, &mut found);
        found.into_iter().map(ParamAssign::from_syntax)
    }

    /// The parameter declarations a header's `#( ... )` list holds, one per
    /// element of it (IEEE 1800-2017 §A.1.3.1 `parameter_port_declaration`):
    /// `parameter W = 8`, `N = 9` continuing that declaration, `localparam
    /// L = 1` and `type T = logic`. A declaration of a body holds none.
    pub fn declarations(&self) -> impl Iterator<Item = ParamDecl> + use<> {
        self.0.child_nodes(PARAM_DECL).map(ParamDecl::from_syntax)
    }
}

impl ParamAssign {
    /// The parameter's name.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The default expression or data type, when supplied.
    pub fn value(&self) -> Option<SyntaxNode> {
        exprs(&self.0)
            .next()
            .or_else(|| self.0.child_node(DATA_TYPE))
    }
}

impl DeclItem {
    /// The declared name.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The select after the name, `[a]` or `[a:b]`.
    pub fn select(&self) -> Option<SyntaxNode> {
        self.0.child_node(SELECT)
    }

    /// The dimensions after the name, `[3:0]`, `[]`, `[$]` and the like
    /// (IEEE 1800).
    pub fn dimensions(&self) -> impl Iterator<Item = UnpackedDimension> + use<> {
        self.0
            .child_nodes(UNPACKED_DIMENSION)
            .filter_map(UnpackedDimension::cast)
    }

    /// The unpacked dimensions the name adds, whichever way the text was
    /// read: the nodes of [`Self::dimensions`], or, read as Verilog-2005,
    /// the fixed ranges of a memory, `reg mem [0:255]` (IEEE 1364-2005
    /// §3.10), which are `SELECT` nodes.
    pub fn unpacked_dimensions(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0
            .children()
            .filter(|child| child.kind() == UNPACKED_DIMENSION || child.kind() == SELECT)
    }

    /// The initial value, when there is one.
    pub fn value(&self) -> Option<SyntaxNode> {
        exprs(&self.0).next()
    }
}

impl NetDecl {
    /// The net type: `wire`, `tri`, `trireg` and so on.
    pub fn net_type(&self) -> Option<&str> {
        self.0.child_text(NET_TYPE)
    }

    /// Whether the net is `vectored` or `scalared`.
    pub fn vector_kind(&self) -> Option<&str> {
        self.0.child_text(VECTOR_KIND)
    }

    /// Whether the net is `signed`.
    pub fn is_signed(&self) -> bool {
        has_signed_keyword(&self.0)
    }

    /// The `[msb:lsb]` before the names.
    pub fn range(&self) -> Option<SyntaxNode> {
        self.0.child_node(DIMENSION)
    }

    /// The drive strength, when the declaration names one.
    pub fn drive_strength(&self) -> Option<SyntaxNode> {
        self.0.child_node(DRIVE_STRENGTH)
    }

    /// The charge strength of a `trireg`, when it names one.
    pub fn charge_strength(&self) -> Option<SyntaxNode> {
        self.0.child_node(CHARGE_STRENGTH)
    }

    /// The delay of the net.
    pub fn delay(&self) -> Option<Delay> {
        Delay::cast(self.0.child_node(DELAY)?)
    }

    /// The names declared, with their initial values.
    pub fn names(&self) -> Vec<DeclItem> {
        self.0
            .child_nodes(DECL_ITEM)
            .filter_map(DeclItem::cast)
            .collect()
    }
}

impl VarDecl {
    /// The type keyword: `reg`, `integer`, `real`, `time` or `realtime`.
    pub fn type_keyword(&self) -> Option<&str> {
        first_text(&self.0)
    }

    /// Whether the variable is `signed`.
    pub fn is_signed(&self) -> bool {
        has_signed_keyword(&self.0)
    }

    /// The first `[msb:lsb]` before the names.
    pub fn range(&self) -> Option<SyntaxNode> {
        child_in_type(&self.0, DIMENSION)
    }

    /// Every `[msb:lsb]` before the names, the several packed dimensions
    /// of IEEE 1800 included.
    pub fn ranges(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        dims_in_type(&self.0)
    }

    /// The data type, when the variable's is one that is not a keyword: a
    /// struct, an enum or a type named by an identifier.
    pub fn data_type(&self) -> Option<DataType> {
        DataType::cast(self.0.child_node(DATA_TYPE)?)
    }

    /// Whether the declaration is `const` (IEEE 1800 §6.20.6).
    pub fn is_const(&self) -> bool {
        has_direct_token(&self.0, KW_const)
    }

    /// Whether the declaration is of a variable, `var` (IEEE 1800 §6.3).
    pub fn is_var(&self) -> bool {
        self.0
            .descendant_tokens()
            .take_while(|token| !matches!(token.kind(), DECL_ITEM | DATA_TYPE))
            .any(|token| token.kind() == KW_var)
    }

    /// Whether the declaration is of a random variable, `rand` or `randc`
    /// (IEEE 1800 §18.4): a property of a class or a variable of a checker
    /// (§17).
    pub fn is_rand(&self) -> bool {
        direct_tokens(&self.0).any(|token| matches!(token.kind(), KW_rand | KW_randc))
    }

    /// The lifetime the declaration names: `automatic` or `static`.
    pub fn lifetime(&self) -> Option<&str> {
        self.0
            .descendant_tokens()
            .take_while(|token| !matches!(token.kind(), DECL_ITEM | DATA_TYPE))
            .find(|token| token.kind().is_lifetime())
            .map(|token| self.0.text_at(token.text_range()))
    }

    /// The names declared, with their initial values.
    pub fn names(&self) -> Vec<DeclItem> {
        self.0
            .child_nodes(DECL_ITEM)
            .filter_map(DeclItem::cast)
            .collect()
    }
}

impl ContAssign {
    /// The drive strength, when the assignment names one.
    pub fn drive_strength(&self) -> Option<SyntaxNode> {
        self.0.child_node(DRIVE_STRENGTH)
    }

    /// The delay of the assignment.
    pub fn delay(&self) -> Option<Delay> {
        Delay::cast(self.0.child_node(DELAY)?)
    }

    /// The `lvalue = expr` pairs of the assignment, each with an `LVALUE`
    /// and an expression.
    pub fn assignments(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0.child_nodes(NET_ASSIGN)
    }
}

impl Instantiation {
    /// The module or gate being instantiated.
    pub fn target(&self) -> Option<&str> {
        first_text(&self.0)
    }

    /// Whether the instantiation is of a gate or switch type.
    pub fn is_gate(&self) -> bool {
        self.0
            .first_token()
            .is_some_and(|token| token.kind().is_gate_type())
    }

    /// The drive strength, when the instantiation names one.
    pub fn drive_strength(&self) -> Option<SyntaxNode> {
        self.0.child_node(DRIVE_STRENGTH)
    }

    /// The delay of the instantiation.
    pub fn delay(&self) -> Option<Delay> {
        Delay::cast(self.0.child_node(DELAY)?)
    }

    /// The `#value` without parentheses, where the parameter values of what
    /// takes no delay stand. The parser reads it as a delay, since the
    /// instance of a gate or of a primitive takes one there (A.3, A.5) and
    /// it does not know what the name is. A delay in parentheses and a
    /// delay after a drive strength, which names a primitive, are not one;
    /// [`Self::delay`] gives each delay.
    pub fn bare_delay(&self) -> Option<Delay> {
        if self.drive_strength().is_some() {
            return None;
        }
        self.delay().filter(|delay| !delay.parenthesized())
    }

    /// The `#( ... )` parameter overrides, when there are any.
    pub fn params(&self) -> Option<SyntaxNode> {
        self.0.child_node(PARAM_VALUE_ASSIGNMENT)
    }

    /// The nodes that hold the parameter values the instantiation writes,
    /// in order: each `PARAM_VALUE` of its `#( ... )`, or, where it has none
    /// and what is instantiated takes no delay, the `DELAY` of its bare
    /// `#value` when that is a number ([`Delay::is_number`]). The node holds
    /// it as a `PARAM_VALUE` holds an ordered one: as a child of its own,
    /// naming neither a parameter nor a data type.
    pub fn param_values(&self, takes_delay: bool) -> Vec<SyntaxNode> {
        if let Some(list) = self
            .params()
            .and_then(|params| params.child_node(PARAM_VALUE_LIST))
        {
            return list.child_nodes(PARAM_VALUE).collect();
        }
        let mut values = Vec::new();
        if let Some(bare) = self
            .bare_delay()
            .filter(|delay| !takes_delay && delay.is_number())
        {
            values.push(bare.syntax().clone());
        }
        values
    }

    /// The instances.
    pub fn instances(&self) -> impl Iterator<Item = Instance> + use<> {
        self.0.child_nodes(INSTANCE).filter_map(Instance::cast)
    }
}

impl Instance {
    /// The instance's name, when it has one.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The instance's array range, `[a:b]`.
    pub fn array(&self) -> Option<SyntaxNode> {
        self.0.child_node(DIMENSION)
    }

    /// The connections of the instance.
    pub fn connections(&self) -> Option<PortConnections> {
        PortConnections::cast(self.0.child_node(PORT_CONNECTIONS)?)
    }
}

impl PortConnections {
    /// The connections.
    pub fn connections(&self) -> impl Iterator<Item = PortConnection> + use<> {
        self.0
            .child_nodes(PORT_CONNECTION)
            .filter_map(PortConnection::cast)
    }
}

impl PortConnection {
    /// Whether the connection starts with a dot after any attributes.
    pub fn is_named(&self) -> bool {
        has_direct_token(&self.0, DOT)
    }

    /// Whether this is the wildcard connection `.*`.
    pub fn is_wildcard(&self) -> bool {
        self.is_named() && has_direct_token(&self.0, STAR)
    }

    /// Whether this is a blank ordered connection, possibly with attributes.
    pub fn is_empty(&self) -> bool {
        self.0
            .children_with_tokens()
            .all(|part| part.is_trivia() || part.kind() == ATTRIBUTE)
    }

    /// The port's name, for a named connection.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The connected expression, when there is one.
    pub fn expr(&self) -> Option<Expr> {
        if let Some(arg) = self
            .0
            .child_node(ARG_LIST)
            .and_then(|args| args.child_node(ARG))
        {
            return first_expr(&arg);
        }
        first_expr(&self.0)
    }
}

impl Defparam {
    /// The `path = value` items.
    pub fn items(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0.child_nodes(DEFPARAM_ITEM)
    }
}

impl Always {
    /// The keyword that opens the construct: `always`, `always_comb`,
    /// `always_ff` or `always_latch`.
    pub fn keyword(&self) -> Option<&str> {
        first_text(&self.0)
    }

    /// The delay or event control before the statement, when there is one.
    pub fn control(&self) -> Option<SyntaxNode> {
        self.0
            .children()
            .find(|node| matches!(node.kind(), DELAY_CONTROL | EVENT_CONTROL))
    }

    /// The sensitivity list, for an event control.
    pub fn sensitivity(&self) -> Option<EventExpr> {
        self.0
            .descendants()
            .find(|node| node.kind() == EVENT_EXPR)
            .and_then(EventExpr::cast)
    }

    /// The statement of the construct.
    pub fn statement(&self) -> Option<Stmt> {
        Stmt::cast(self.0.child_node(STMT)?)
    }
}

impl Initial {
    /// The statement of the construct.
    pub fn statement(&self) -> Option<Stmt> {
        Stmt::cast(self.0.child_node(STMT)?)
    }
}

/// The ports of a task or a function: those of the list in its header, or
/// those of the declarations of its body when the header has no list.
fn subroutine_ports(node: &SyntaxNode) -> impl Iterator<Item = TfPort> + use<> {
    let header = node.child_node(ARG_LIST);
    let body = header
        .is_none()
        .then(|| node.child_nodes(BLOCK_ITEM))
        .into_iter()
        .flatten();
    header
        .into_iter()
        .chain(body)
        .flat_map(|list| list.child_nodes(TF_PORT))
        .filter_map(TfPort::cast)
}

impl FunctionDecl {
    /// The function's name.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// Whether the function is `automatic`.
    pub fn is_automatic(&self) -> bool {
        has_direct_token(&self.0, KW_automatic)
    }

    /// The return type when written as a built-in type keyword, including
    /// `void` (IEEE 1800 §13.4).
    pub fn return_type(&self) -> Option<&str> {
        self.0
            .children_with_tokens()
            .take_while(|element| element.kind() != NAME)
            .filter_map(SyntaxElement::into_token)
            .find(|token| token.kind().is_data_type_keyword() || token.kind() == KW_void)
            .map(|token| self.0.text_at(token.text_range()))
    }

    /// The ports of the function: the ones its header lists, or the ones its
    /// body declares when the header has no list. An empty list, `()`, is a
    /// list. A port the body declares beside a list is illegal (IEEE
    /// 1800-2017 A.2.6) and is not one of them.
    pub fn ports(&self) -> impl Iterator<Item = TfPort> + use<> {
        subroutine_ports(&self.0)
    }

    /// The declarations at the start of the body.
    pub fn items(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0.child_nodes(BLOCK_ITEM)
    }

    /// The statements of the body.
    pub fn statements(&self) -> impl Iterator<Item = Stmt> + use<> {
        self.0.children().filter_map(Stmt::cast)
    }
}

impl TaskDecl {
    /// The task's name.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// Whether the task is `automatic`.
    pub fn is_automatic(&self) -> bool {
        has_direct_token(&self.0, KW_automatic)
    }

    /// The ports of the task: the ones its header lists, or the ones its
    /// body declares when the header has no list. An empty list, `()`, is a
    /// list. A port the body declares beside a list is illegal (IEEE
    /// 1800-2017 A.2.7) and is not one of them.
    pub fn ports(&self) -> impl Iterator<Item = TfPort> + use<> {
        subroutine_ports(&self.0)
    }

    /// The declarations at the start of the body.
    pub fn items(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0.child_nodes(BLOCK_ITEM)
    }

    /// The statements of the body.
    pub fn statements(&self) -> impl Iterator<Item = Stmt> + use<> {
        self.0.children().filter_map(Stmt::cast)
    }
}

impl TfPort {
    /// The name from the port's declarator, when present.
    pub fn name(&self) -> Option<&str> {
        if let Some(item) = self.0.child_node(DECL_ITEM) {
            item.child_node(NAME)
                .map(|name| self.0.text_at(name.text_range()))
        } else {
            name_of(&self.0)
        }
    }

    /// The direction: `input`, `output`, `inout`, `ref` or none.
    pub fn direction(&self) -> Option<&str> {
        direct_token_text(&self.0, &[KW_input, KW_output, KW_inout, KW_ref])
    }

    /// Whether the port takes the type of the port before it in the list, as
    /// the `b` of `f(input [7:0] a, b)` does: it writes nothing before its
    /// name but attribute instances (IEEE 1800-2017 §13.3, §13.4, A.2.7).
    /// Read as Verilog-2005, the name has no declarator around it. The first
    /// port of a list has none before it to take a type from.
    pub fn inherits_type(&self) -> bool {
        matches!(first_written(&self.0), Some(DECL_ITEM | NAME))
    }

    /// Whether the port is declared `untyped` (IEEE 1800 §11.12, §16.8.1).
    pub fn is_untyped(&self) -> bool {
        has_direct_token(&self.0, KW_untyped)
    }

    /// Whether the port writes a type of its own before its name: a data
    /// type, an implicit one such as `[7:0]` or `unsigned`, `event`,
    /// `sequence` or `property`. A direction, `local`, `const` and `var`
    /// write none, so a port that writes one and no type is untyped (IEEE
    /// 1800 §11.12, §16.8, §17.2).
    pub fn writes_type(&self) -> bool {
        self.0
            .children_with_tokens()
            .take_while(|element| !matches!(element.kind(), DECL_ITEM | NAME))
            .any(|element| match element {
                SyntaxElement::Node(node) => matches!(node.kind(), DATA_TYPE | DIMENSION),
                SyntaxElement::Token(token) => {
                    token.kind().is_data_type_keyword()
                        || matches!(
                            token.kind(),
                            KW_event | KW_sequence | KW_property | KW_signed | KW_unsigned
                        )
                }
            })
    }

    /// Whether an assertion port is declared `local` (IEEE 1800 §16.7, §16.15).
    pub fn is_local(&self) -> bool {
        has_direct_token(&self.0, KW_local)
    }

    /// Whether the port is `const ref` (IEEE 1800 §13.5.2).
    pub fn is_const(&self) -> bool {
        has_direct_token(&self.0, KW_const)
    }

    /// The default value of the port, when it has one (IEEE 1800).
    /// A task or function body port has no default (§13.5.3). A written
    /// initializer there is a [`REJECTED_PORT_DEFAULT`] for diagnostics.
    pub fn default_value(&self) -> Option<SyntaxNode> {
        self.0
            .child_node(DECL_ITEM)
            .and_then(DeclItem::cast)
            .and_then(|item| item.child(EVENT_EXPR).or_else(|| item.value()))
    }

    /// Whether the port is a `reg`.
    pub fn is_reg(&self) -> bool {
        self.0
            .descendant_tokens()
            .any(|token| token.kind() == KW_reg)
    }
}

impl GenerateRegion {
    /// The items of the region, with those of a region nested in it, which
    /// the parser reports, in the place of that region.
    pub fn items(&self) -> impl Iterator<Item = GenerateItem> + use<> {
        generate_items(&self.0).into_iter()
    }
}

/// The items a generate region or a generate block holds. A region there is
/// a syntax error and opens no scope: its items are read where it stands, so
/// that a name they declare is not reported as undeclared as well.
fn generate_items(node: &SyntaxNode) -> Vec<GenerateItem> {
    fn collect(node: &SyntaxNode, items: &mut Vec<GenerateItem>) {
        for item in node.child_nodes(GENERATE_ITEM) {
            match item.child_node(GENERATE_REGION) {
                Some(region) => collect(&region, items),
                None => items.extend(GenerateItem::cast(item)),
            }
        }
    }
    let mut items = Vec::new();
    collect(node, &mut items);
    items
}

impl GenerateIf {
    /// The condition.
    pub fn condition(&self) -> Option<SyntaxNode> {
        exprs(&self.0).next()
    }

    /// The then branch.
    pub fn then_item(&self) -> Option<GenerateItem> {
        GenerateItem::cast(self.0.child_node(GENERATE_ITEM)?)
    }

    /// The else branch, when there is one.
    pub fn else_item(&self) -> Option<GenerateItem> {
        self.0
            .child_nodes(GENERATE_ITEM)
            .nth(1)
            .and_then(GenerateItem::cast)
    }
}

impl GenerateCase {
    /// The selector expression.
    pub fn selector(&self) -> Option<SyntaxNode> {
        exprs(&self.0).next()
    }

    /// The arms of the generate case.
    pub fn arms(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0
            .children()
            .filter(|node| matches!(node.kind(), CASE_ITEM | CASE_DEFAULT))
    }
}

impl GenerateFor {
    /// The loop's spec: its init, condition and step.
    pub fn spec(&self) -> Option<SyntaxNode> {
        self.0.child_node(GENERATE_FOR_SPEC)
    }

    /// The body of the loop: a `GENERATE_BLOCK` or one `GENERATE_ITEM`.
    pub fn body(&self) -> Option<SyntaxNode> {
        self.0
            .children()
            .find(|node| matches!(node.kind(), GENERATE_BLOCK | GENERATE_ITEM))
    }
}

impl GenerateBlock {
    /// The block's name, when it has one.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The items of the block, with those of a region nested in it, which
    /// the parser reports, in the place of that region.
    pub fn items(&self) -> impl Iterator<Item = GenerateItem> + use<> {
        generate_items(&self.0).into_iter()
    }
}

impl SpecifyBlock {
    /// The items of the block.
    pub fn items(&self) -> impl Iterator<Item = SpecifyItem> + use<> {
        self.0
            .child_nodes(SPECIFY_ITEM)
            .filter_map(SpecifyItem::cast)
    }
}

impl SpecparamDecl {
    /// The `name = value` pairs.
    pub fn assignments(&self) -> impl Iterator<Item = SpecparamAssign> + use<> {
        self.0
            .child_nodes(SPECPARAM_ASSIGN)
            .filter_map(SpecparamAssign::cast)
    }
}

impl SpecparamAssign {
    /// The specparam's name.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The constant expression assigned, when the assignment is not a
    /// pulse control.
    pub fn value(&self) -> Option<SyntaxNode> {
        exprs(&self.0).next()
    }

    /// The pulse limits of a `PATHPULSE$` specparam, when it has them.
    pub fn pulse_control(&self) -> Option<PulseControl> {
        PulseControl::cast(self.0.child_node(PULSE_CONTROL)?)
    }

    /// Whether the name is a `PATHPULSE$` one: the pulse limits of a path,
    /// written with parentheses or as a single value, the global limit of
    /// IEEE 1800-2017 §30.7.1.
    pub fn is_pulse_limit(&self) -> bool {
        self.pulse_control().is_some()
            || self
                .name()
                .is_some_and(|name| name.starts_with("PATHPULSE$"))
    }
}

impl PulseControl {
    /// The reject limit: a constant expression or a `min:typ:max`.
    pub fn reject_limit(&self) -> Option<SyntaxNode> {
        exprs(&self.0).next()
    }

    /// The error limit, when the specparam has one.
    pub fn error_limit(&self) -> Option<SyntaxNode> {
        exprs(&self.0).nth(1)
    }
}

impl PathDecl {
    /// The path description: its ends, its edge and its data source.
    pub fn path(&self) -> Option<PathDesc> {
        PathDesc::cast(self.0.child_node(PATH_DESC)?)
    }

    /// The delay value.
    pub fn delay(&self) -> Option<SyntaxNode> {
        self.0.child_node(PATH_DELAY_VALUE)
    }

    /// The delay expressions of the delay value, in the order they are
    /// written, each an expression or a `min:typ:max` (A.7.4).
    pub fn delays(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.delay().into_iter().flat_map(|value| exprs(&value))
    }
}

impl PathDesc {
    /// The `posedge` or `negedge` of the path, when it has one.
    pub fn edge(&self) -> Option<&str> {
        self.0.child_text(PATH_EDGE)
    }

    /// The input terminals of the path, before `=>` or `*>`.
    pub fn inputs(&self) -> impl Iterator<Item = PathTerminal> + use<> {
        self.terminals(false)
    }

    /// The output terminals of the path, after `=>` or `*>`: one, a list
    /// for a full connection, or the parenthesised list of an
    /// edge-sensitive path.
    pub fn outputs(&self) -> impl Iterator<Item = PathTerminal> + use<> {
        self.terminals(true)
    }

    /// Whether the path is a full connection (`*>`) rather than a
    /// parallel one (`=>`).
    pub fn is_full(&self) -> bool {
        self.0
            .children_with_tokens()
            .any(|element| element.kind() == STAR_GT)
    }

    /// The polarity operator of the path, the `+` or the `-` before its
    /// `=>` or `*>`, when it has one (A.7.2, A.7.4).
    pub fn polarity(&self) -> Option<SyntaxToken> {
        self.0
            .children_with_tokens()
            .take_while(|element| !matches!(element.kind(), EQ_GT | STAR_GT))
            .filter_map(SyntaxElement::into_token)
            .find(|token| matches!(token.kind(), PLUS | DASH))
    }

    /// Whether the destinations are written in parentheses of their own,
    /// `(clk => (q : d))`, as an edge-sensitive path writes them with its
    /// data source (A.7.4).
    pub fn has_parenthesized_destinations(&self) -> bool {
        self.0
            .children_with_tokens()
            .skip_while(|element| !matches!(element.kind(), EQ_GT | STAR_GT))
            .any(|element| element.kind() == LPAREN)
    }

    /// The node of the edge identifier before the first source.
    pub fn edge_node(&self) -> Option<SyntaxNode> {
        self.0.child_node(PATH_EDGE)
    }

    /// The data source of an edge-sensitive path, when it has one.
    pub fn data_source(&self) -> Option<SyntaxNode> {
        exprs(&self.0.child_node(PATH_DATA_SOURCE)?).next()
    }

    /// A source written outside the destination parentheses during recovery.
    pub fn misplaced_data_source(&self) -> Option<SyntaxNode> {
        exprs(&self.0).next()
    }

    /// The polarity operator before the data source, `+` or `-`, when
    /// the path has a data source and the operator: the `+:` or `-:` token
    /// without its colon.
    pub fn data_source_polarity(&self) -> Option<&str> {
        self.0
            .child_node(PATH_DATA_SOURCE)?
            .children_with_tokens()
            .find(|element| matches!(element.kind(), COLON | PLUS_COLON | DASH_COLON))
            .and_then(|element| element.into_token())
            .map(|token| self.0.text_at(token.text_range()))
            .and_then(|text| text.strip_suffix(':'))
            .filter(|operator| !operator.is_empty())
    }

    /// The terminals on one side of the path's `=>` or `*>`.
    fn terminals(&self, outputs: bool) -> impl Iterator<Item = PathTerminal> + use<> {
        let mut past = false;
        self.0
            .children_with_tokens()
            .filter_map(move |element| match element {
                crate::syntax::SyntaxElement::Token(token)
                    if matches!(token.kind(), EQ_GT | STAR_GT) =>
                {
                    past = true;
                    None
                }
                crate::syntax::SyntaxElement::Node(node) => (past == outputs).then_some(node),
                _ => None,
            })
            .filter_map(PathTerminal::cast)
    }
}

impl PathTerminal {
    /// The terminal's name.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The select after the name, `[a]` or `[a:b]`, when there is one.
    pub fn select(&self) -> Option<SyntaxNode> {
        self.0.child_node(SELECT)
    }
}

impl PulseDecl {
    /// The keyword: `pulsestyle_onevent`, `pulsestyle_ondetect`,
    /// `showcancelled` or `noshowcancelled`.
    pub fn keyword(&self) -> Option<&str> {
        first_text(&self.0)
    }

    /// The outputs the declaration names (A.7.1 `list_of_path_outputs`).
    pub fn outputs(&self) -> impl Iterator<Item = PathTerminal> + use<> {
        self.0
            .child_nodes(PATH_TERMINAL)
            .filter_map(PathTerminal::cast)
    }
}

impl TimingCheck {
    /// The name of the system task.
    pub fn name(&self) -> Option<&str> {
        first_text(&self.0)
    }

    /// Whether the parser found the `;` that ends the check.
    pub fn is_terminated(&self) -> bool {
        has_direct_token(&self.0, SEMI)
    }

    /// The arguments of the check by position, `None` for one that is null:
    /// nothing before its comma, or nothing after the last comma. `None` for
    /// a list the parser did not find both parentheses of.
    pub fn args(&self) -> Option<Vec<Option<TimingCheckArg>>> {
        let list = self.0.child_node(ARG_LIST)?;
        // The list's own, not one of an expression at either end of it.
        if !has_direct_token(&list, LPAREN) || !has_direct_token(&list, RPAREN) {
            return None;
        }
        let mut args = Vec::new();
        let mut after_comma = false;
        for element in list.children_with_tokens() {
            match element {
                SyntaxElement::Node(node) => {
                    if let Some(arg) = TimingCheckArg::cast(node) {
                        args.push((!arg.0.text().is_empty()).then_some(arg));
                        after_comma = false;
                    }
                }
                SyntaxElement::Token(token) => after_comma |= token.kind() == COMMA,
            }
        }
        if after_comma {
            args.push(None);
        }
        Some(args)
    }
}

impl TimingCheckArg {
    /// The `posedge`, `negedge` or bare `edge` before the event.
    pub fn edge(&self) -> Option<&str> {
        direct_token_text(&self.0, &[KW_posedge, KW_negedge, KW_edge])
    }

    /// The `edge [ ... ]` list before the event.
    pub fn edge_specifier(&self) -> Option<EdgeControlSpecifier> {
        EdgeControlSpecifier::cast(self.0.child_node(EDGE_CONTROL_SPECIFIER)?)
    }

    /// The value of the argument, or the signal of an event: an expression,
    /// or a `min:typ:max` of three.
    pub fn value(&self) -> Option<SyntaxNode> {
        self.0
            .children()
            .find(|node| node.kind() == MIN_TYP_MAX || is_expr(node))
    }

    /// The expression after the `&&&` of an event.
    pub fn condition(&self) -> Option<SyntaxNode> {
        exprs(&self.0.child_node(TIMING_CONDITION)?).next()
    }
}

impl EdgeControlSpecifier {
    /// The edge descriptors of the list, in the order they are written.
    pub fn descriptors(&self) -> impl Iterator<Item = EdgeDescriptor> + use<> {
        self.0
            .child_nodes(EDGE_DESCRIPTOR)
            .filter_map(EdgeDescriptor::cast)
    }
}

impl EdgeDescriptor {
    /// The descriptor as written: one of `01`, `10`, `0x`, `x1`, `1x`, `x0`,
    /// `0z`, `z1`, `1z` and `z0`.
    pub fn text(&self) -> &str {
        self.0.text()
    }
}

/// The declared name, if present, before the port list of a primitive or
/// the semicolon of a configuration. A port or closing label cannot supply
/// a missing name.
fn name_before(node: &SyntaxNode, end: SyntaxKind) -> Option<&str> {
    let name = node
        .children_with_tokens()
        .take_while(|child| child.kind() != end)
        .filter_map(SyntaxElement::into_node)
        .find(|node| node.kind() == NAME)?;
    Some(node.text_at(name.first_token()?.text_range()))
}

/// The `NAME` following the closing keyword of a declaration or generate
/// block. Only direct children count, so a nested declaration keeps its
/// own label.
pub fn end_label(node: &SyntaxNode, end: SyntaxKind) -> Option<SyntaxNode> {
    node.children_with_tokens()
        .skip_while(|child| child.kind() != end)
        .filter_map(SyntaxElement::into_node)
        .find(|node| node.kind() == NAME)
}

impl UdpDecl {
    /// The primitive's name.
    pub fn name(&self) -> Option<&str> {
        name_before(&self.0, LPAREN)
    }

    /// Bare port names in the header (A.5.1), in terminal order. An ANSI
    /// header has declarations instead. The name after `endprimitive` is
    /// a label, outside the parentheses.
    pub fn listed_ports(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0
            .children_with_tokens()
            .skip_while(|child| child.kind() != LPAREN)
            // Even if the closing parenthesis is missing, stop at the body.
            .take_while(|child| !matches!(child.kind(), RPAREN | UDP_BODY))
            .filter_map(SyntaxElement::into_node)
            .filter(|node| node.kind() == NAME)
    }

    /// The port declarations: for the ANSI header, each an `output [reg]
    /// name` or an `input name`; for a header that lists bare port names,
    /// each an `output`, `input` or `reg` declaration statement after it
    /// (A.5.1), which can name several ports.
    pub fn ports(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0.child_nodes(UDP_PORT_DECL)
    }

    /// The `initial name = value ;` of a sequential primitive.
    pub fn initial(&self) -> Option<SyntaxNode> {
        self.0.descendant(UDP_INITIAL)
    }

    /// The rows of the table.
    pub fn entries(&self) -> impl Iterator<Item = UdpEntry> + use<> {
        self.0.descendants().filter_map(UdpEntry::cast)
    }
}

impl UdpEntry {
    /// The symbol groups of the row, split by its `:` separators.
    pub fn groups(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0.child_nodes(UDP_SYMBOLS)
    }

    /// The symbols of a group, as the text of each token.
    pub fn symbols(group: &SyntaxNode) -> impl Iterator<Item = String> + use<> {
        group
            .descendant_tokens()
            .filter(|token| !token.is_trivia())
            .map(|token| String::from(token.text()))
    }
}

impl ConfigDecl {
    /// The configuration's name, when it has one: the name before the
    /// first `;`, not a label after `endconfig`.
    pub fn name(&self) -> Option<&str> {
        name_before(&self.0, SEMI)
    }

    /// The clauses of the configuration.
    pub fn clauses(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0
            .children()
            .filter(|node| matches!(node.kind(), CONFIG_DESIGN | CONFIG_INSTANCE | CONFIG_CELL))
    }

    /// The local parameters the configuration declares (§A.1.5, §33.4.3).
    pub fn localparams(&self) -> impl Iterator<Item = ParamDecl> + use<> {
        self.0.child_nodes(PARAM_DECL).map(ParamDecl::from_syntax)
    }

    /// The `: name` after `endconfig`, when there is one (IEEE 1800).
    pub fn end_label(&self) -> Option<&str> {
        let label = end_label(&self.0, KW_endconfig)?;
        Some(self.0.text_at(label.first_token()?.text_range()))
    }
}

impl ConfigParam {
    /// The parameter overrides in a `CONFIG_PARAM_LIST` node.
    pub fn from_list(list: &SyntaxNode) -> impl Iterator<Item = Self> + use<> {
        list.child_nodes(CONFIG_PARAM).map(Self::from_syntax)
    }

    /// The name of the parameter.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The node that holds the value, the argument of `.name(value)`; `None`
    /// for `.name()`.
    pub fn argument(&self) -> Option<SyntaxNode> {
        self.0.child_node(ARG_LIST)?.child_node(ARG)
    }

    /// The value: an expression, or the data type a type parameter takes;
    /// `None` for `.name()`.
    pub fn value(&self) -> Option<SyntaxNode> {
        let argument = self.argument()?;
        exprs(&argument)
            .next()
            .or_else(|| argument.child_node(DATA_TYPE))
    }
}

impl BinaryExpr {
    /// The left operand.
    pub fn lhs(&self) -> Option<SyntaxNode> {
        unattributed(&self.0).next()
    }

    /// The operator. A string literal is a token of the node as well, and
    /// an operand of it: the left one stands before the operator.
    pub fn op_token(&self) -> Option<SyntaxToken> {
        self.0
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .find(|token| !token.is_trivia() && token.kind() != STRING)
    }

    /// The operator's text.
    pub fn op(&self) -> Option<&str> {
        self.op_token()
            .map(|token| self.0.text_at(token.text_range()))
    }

    /// The right operand.
    pub fn rhs(&self) -> Option<SyntaxNode> {
        unattributed(&self.0).nth(1)
    }
}

impl UnaryExpr {
    /// The operator.
    pub fn op(&self) -> Option<&str> {
        first_text(&self.0)
    }

    /// The operand.
    pub fn operand(&self) -> Option<SyntaxNode> {
        unattributed(&self.0).next()
    }
}

impl ConditionalExpr {
    /// The condition.
    pub fn condition(&self) -> Option<SyntaxNode> {
        unattributed(&self.0).next()
    }

    /// The then value.
    pub fn then_expr(&self) -> Option<SyntaxNode> {
        unattributed(&self.0).nth(1)
    }

    /// The else value.
    pub fn else_expr(&self) -> Option<SyntaxNode> {
        unattributed(&self.0).nth(2)
    }
}

impl Number {
    /// The size of a based number, when it has one.
    pub fn size(&self) -> Option<&str> {
        self.0.child_text(NUMBER_SIZE)
    }

    /// The base of a based number: `'d`, `'h`, `'sb` and so on.
    pub fn base(&self) -> Option<&str> {
        let token = self
            .0
            .descendant_tokens()
            .find(|token| token.kind() == BASE)?;
        Some(self.0.text_at(token.text_range()))
    }

    /// The digits of a based number.
    pub fn digits(&self) -> Option<&str> {
        self.0.child_text(NUMBER_VALUE)
    }

    /// Whether the number is a real number.
    pub fn is_real(&self) -> bool {
        self.0
            .first_token()
            .is_some_and(|token| token.kind() == REAL_NUMBER)
    }

    /// Whether the number is a based number.
    pub fn is_based(&self) -> bool {
        self.base().is_some()
    }

    /// The unit of a time literal, `ns` in `1ns` (IEEE 1800 §5.8).
    pub fn time_unit(&self) -> Option<&str> {
        self.0
            .descendant_tokens()
            .find(|token| token.kind() == TIME_UNIT)
            .map(|token| self.0.text_at(token.text_range()))
    }

    /// Whether the number is a time literal.
    pub fn is_time_literal(&self) -> bool {
        self.time_unit().is_some()
    }
}

impl PathExpr {
    /// The segments of the hierarchical name.
    pub fn segments(&self) -> impl Iterator<Item = String> + use<> {
        self.0
            .child_nodes(PATH_NAME)
            .filter_map(|name| name.first_token_text().map(String::from))
    }

    /// The name as written, without white space and selects.
    pub fn name(&self) -> Option<&str> {
        self.0.child_text(PATH_NAME)
    }

    /// The selects after the segments.
    pub fn selects(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0.child_nodes(SELECT)
    }

    /// The final segment's last select, if there is one. Selects on earlier
    /// segments can index instance arrays in a hierarchical callee.
    pub fn trailing_select(&self) -> Option<SyntaxNode> {
        self.0
            .children()
            .last()
            .filter(|child| child.kind() == SELECT)
    }

    /// Whether the identifier is a system identifier.
    pub fn is_system(&self) -> bool {
        self.0
            .first_token()
            .is_some_and(|token| token.kind() == SYSTEM_IDENT)
    }
}

impl Concat {
    /// The operands of the concatenation.
    pub fn operands(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        exprs(&self.0)
    }
}

impl Replication {
    /// The repeat count.
    pub fn count(&self) -> Option<SyntaxNode> {
        self.0.children().next()
    }

    /// The concatenation repeated.
    pub fn operand(&self) -> Option<Concat> {
        Concat::cast(self.0.child_node(CONCAT)?)
    }
}

impl Call {
    /// The callee: a hierarchical identifier or a system identifier.
    pub fn callee(&self) -> Option<PathExpr> {
        PathExpr::cast(self.0.child_node(PATH_EXPR)?)
    }

    /// The arguments, when the call has a list.
    pub fn args(&self) -> Option<ArgList> {
        ArgList::cast(self.0.child_node(ARG_LIST)?)
    }
}

impl MemberExpr {
    /// The expression whose value has the member, and on which the method is
    /// called: the call, the parenthesized expression or the cast, or the
    /// member or select, written before the `.`.
    pub fn receiver(&self) -> Option<Expr> {
        self.0.children().next().and_then(expr_of)
    }

    /// The name of the member or of the method.
    pub fn name(&self) -> Option<&str> {
        self.0.child_text(PATH_NAME)
    }

    /// The arguments of the method call, when it has a list.
    pub fn args(&self) -> Option<ArgList> {
        ArgList::cast(self.0.child_node(ARG_LIST)?)
    }
}

impl SelectExpr {
    /// The expression whose value is selected.
    pub fn receiver(&self) -> Option<Expr> {
        self.0.children().next().and_then(expr_of)
    }

    /// The `[ ... ]` of the select.
    pub fn select(&self) -> Option<SyntaxNode> {
        self.0.child_node(SELECT)
    }
}

impl ArgList {
    /// The arguments of the list, empty ones included.
    pub fn args(&self) -> impl Iterator<Item = Arg> + use<> {
        self.0.child_nodes(ARG).filter_map(Arg::cast)
    }

    /// The formal ports of a property or sequence.
    pub fn ports(&self) -> impl Iterator<Item = TfPort> + use<> {
        self.0.child_nodes(TF_PORT).filter_map(TfPort::cast)
    }

    /// The expressions of the arguments that are not empty.
    pub fn exprs(&self) -> impl Iterator<Item = Expr> + use<> {
        self.0.child_nodes(ARG).flat_map(all_exprs)
    }

    /// The comma that ends the list, `(a, b,)`: an item the list leaves
    /// out after its last one. The parser holds that comma as a token
    /// alone, without an `ARG` node.
    pub fn trailing_comma(&self) -> Option<SyntaxToken> {
        let last = self
            .0
            .children_with_tokens()
            .filter(|element| !element.is_trivia())
            .take_while(|element| element.kind() != SyntaxKind::RPAREN)
            .last()?;
        if last.kind() != SyntaxKind::COMMA {
            return None;
        }
        last.into_token()
    }

    /// Whether the list ends in the comma of an omitted argument, `(a, b,)`.
    /// The parser holds that comma as a token alone, without an `ARG` node.
    pub fn has_trailing_comma(&self) -> bool {
        self.trailing_comma().is_some()
    }
}

impl Arg {
    /// The argument's expression, `None` for an empty argument.
    pub fn expr(&self) -> Option<Expr> {
        first_expr(&self.0)
    }

    /// The name of a named argument, `.name(expression)` (IEEE 1800).
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// Whether the argument is empty.
    pub fn is_empty(&self) -> bool {
        self.0.first_token().is_none()
    }
}

impl MinTypMax {
    /// The three values: minimum, typical and maximum.
    pub fn values(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        exprs(&self.0)
    }
}

impl ParenExpr {
    /// The expression inside the parentheses.
    pub fn inner(&self) -> Option<SyntaxNode> {
        self.0.children().next()
    }

    /// The match items following a parenthesized sequence.
    pub fn sequence_match_items(&self) -> impl Iterator<Item = SequenceMatchItem> + use<> {
        sequence_match_items(&self.0)
    }
}

impl Delay {
    /// The values of the delay: one, two or three, each possibly a
    /// `min:typ:max`.
    pub fn values(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        exprs(&self.0)
    }

    /// Whether the delay is written in parentheses, `#( ... )`, which hold
    /// one to three `min:typ:max` values; a `#value` without them is a
    /// `delay_value` (A.2.2.3).
    pub fn parenthesized(&self) -> bool {
        self.0
            .children_with_tokens()
            .any(|part| part.kind() == LPAREN)
    }

    /// Whether the delay is one number, an integer or a real, and no time
    /// literal: `#5` and `#1.5`.
    pub fn is_number(&self) -> bool {
        let mut values = self.values();
        let Some(value) = values.next() else {
            return false;
        };
        if values.next().is_some() {
            return false;
        }
        let mut children = value.children();
        children.next().is_some_and(|child| {
            Number::cast(child).is_some_and(|number| !number.is_time_literal())
        }) && children.next().is_none()
    }
}

impl BlockingAssign {
    /// The left-hand side.
    pub fn lvalue(&self) -> Option<Lvalue> {
        Lvalue::cast(self.0.child_node(LVALUE)?)
    }

    /// The delay or event control after `=`, when there is one.
    pub fn control(&self) -> Option<SyntaxNode> {
        self.0
            .children()
            .find(|node| matches!(node.kind(), DELAY_CONTROL | EVENT_CONTROL))
    }

    /// The right-hand side.
    pub fn value(&self) -> Option<SyntaxNode> {
        exprs(&self.0).last()
    }
}

impl NonblockingAssign {
    /// The left-hand side.
    pub fn lvalue(&self) -> Option<Lvalue> {
        Lvalue::cast(self.0.child_node(LVALUE)?)
    }

    /// The delay, event control or clocking cycle delay after `<=`.
    pub fn control(&self) -> Option<SyntaxNode> {
        self.0
            .children()
            .find(|node| matches!(node.kind(), DELAY_CONTROL | EVENT_CONTROL | CYCLE_DELAY))
    }

    /// The right-hand side.
    pub fn value(&self) -> Option<SyntaxNode> {
        exprs(&self.0)
            .filter(|node| node.kind() != CYCLE_DELAY)
            .last()
    }
}

impl Lvalue {
    /// The expression assigned to.
    pub fn expr(&self) -> Option<SyntaxNode> {
        self.0.children().next()
    }

    /// Whether the target, or a target inside a concatenation, is the value
    /// of a call or a select of one (IEEE 1364-2005 and IEEE 1800-2017
    /// §A.8.5). The parser has reported such a write as an error in either
    /// language, and leaves no error node in the tree.
    pub fn writes_call_result(&self) -> bool {
        let mut pending: Vec<_> = self.0.children().collect();
        while let Some(node) = pending.pop() {
            match node.kind() {
                CALL => return true,
                EXPR | PAREN_EXPR | SELECT_EXPR | CONCAT | STREAM_CONCAT => {
                    pending.extend(node.children());
                }
                MEMBER_EXPR
                    if node.children().any(|child| match child.kind() {
                        ARG_LIST | WITH_CLAUSE => true,
                        PATH_NAME => child
                            .first_token()
                            .is_some_and(|name| is_array_method_keyword(name.kind())),
                        _ => false,
                    }) =>
                {
                    return true;
                }
                _ => {}
            }
        }
        false
    }
}

impl SeqBlock {
    /// The block's name, when it has one.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The declarations at the start of the block.
    pub fn items(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0.child_nodes(BLOCK_ITEM)
    }

    /// The statements of the block.
    pub fn statements(&self) -> impl Iterator<Item = Stmt> + use<> {
        self.0.children().filter_map(Stmt::cast)
    }
}

impl ParBlock {
    /// The block's name, when it has one.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The declarations at the start of the block.
    pub fn items(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0.child_nodes(BLOCK_ITEM)
    }

    /// The statements of the block.
    pub fn statements(&self) -> impl Iterator<Item = Stmt> + use<> {
        self.0.children().filter_map(Stmt::cast)
    }

    /// The keyword that closes the block: `join`, `join_any` or
    /// `join_none` (IEEE 1800 §9.3.2).
    pub fn join_kind(&self) -> Option<&str> {
        direct_token_text(&self.0, &[KW_join, KW_join_any, KW_join_none])
    }
}

impl IfStmt {
    /// The `unique`, `unique0` or `priority` before the `if`, when there
    /// is one (IEEE 1800 §12.4.2).
    pub fn qualifier(&self) -> Option<&str> {
        self.0
            .first_token()
            .filter(|token| token.kind().is_uniqueness_qualifier())
            .map(|token| self.0.text_at(token.text_range()))
    }

    /// The condition.
    pub fn condition(&self) -> Option<SyntaxNode> {
        exprs(&self.0).next()
    }

    /// The then branch, a null statement included.
    pub fn then_branch(&self) -> Option<Stmt> {
        self.branches().next()
    }

    /// The else branch, when there is one, a null statement included.
    pub fn else_branch(&self) -> Option<Stmt> {
        self.branches().nth(1)
    }

    /// The branches in the order they are written. Each is a statement or a
    /// null statement (IEEE 1364-2005 §9.4, Annex A.6.6; IEEE 1800-2017
    /// §12.4), and the lone `;` of a null one holds its position: in
    /// `if (c) ; else s`, `s` is the else branch.
    fn branches(&self) -> impl Iterator<Item = Stmt> + use<> {
        self.0.children().filter_map(stmt_or_null)
    }
}

impl CaseStmt {
    /// The case keyword: `case`, `casez` or `casex`.
    pub fn keyword(&self) -> Option<&str> {
        self.0
            .descendant_tokens()
            .find(|token| token.kind().is_case_keyword())
            .map(|token| self.0.text_at(token.text_range()))
    }

    /// The `unique`, `unique0` or `priority` before the `case`, when there
    /// is one (IEEE 1800 §12.4.2).
    pub fn qualifier(&self) -> Option<&str> {
        self.0
            .first_token()
            .filter(|token| token.kind().is_uniqueness_qualifier())
            .map(|token| self.0.text_at(token.text_range()))
    }

    /// Whether the case is `case ... inside` (IEEE 1800 §12.5.2).
    pub fn is_inside(&self) -> bool {
        has_direct_token(&self.0, KW_inside)
    }

    /// Whether the case is `case ... matches` (IEEE 1800 §12.6.1).
    pub fn is_matches(&self) -> bool {
        has_direct_token(&self.0, KW_matches)
    }

    /// The selector expression.
    pub fn selector(&self) -> Option<SyntaxNode> {
        exprs(&self.0).next()
    }

    /// The arms of the case statement.
    pub fn arms(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0
            .children()
            .filter(|node| matches!(node.kind(), CASE_ITEM | CASE_DEFAULT))
    }
}

impl CaseItem {
    /// The expressions the arm matches.
    pub fn patterns(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        exprs(&self.0)
    }

    /// The guard after `&&&` (§12.6.1), evaluated only when the pattern
    /// matched, when the arm has one.
    pub fn guard(&self) -> Option<SyntaxNode> {
        self.0
            .child_node(PATTERN_GUARD)
            .and_then(|g| exprs(&g).next())
    }

    /// The statement of the arm.
    pub fn statement(&self) -> Option<Stmt> {
        Stmt::cast(self.0.child_node(STMT)?)
    }
}

impl CaseDefault {
    /// The statement of the arm.
    pub fn statement(&self) -> Option<Stmt> {
        Stmt::cast(self.0.child_node(STMT)?)
    }
}

impl ForStmt {
    /// The `for` header: init, condition and step.
    pub fn spec(&self) -> Option<SyntaxNode> {
        self.0.child_node(FOR_SPEC)
    }

    /// The body of the loop.
    pub fn body(&self) -> Option<Stmt> {
        Stmt::cast(self.0.child_node(STMT)?)
    }
}

impl WhileStmt {
    /// The condition.
    pub fn condition(&self) -> Option<SyntaxNode> {
        exprs(&self.0).next()
    }

    /// The body of the loop.
    pub fn body(&self) -> Option<Stmt> {
        Stmt::cast(self.0.child_node(STMT)?)
    }
}

impl RepeatStmt {
    /// The repeat count.
    pub fn count(&self) -> Option<SyntaxNode> {
        exprs(&self.0).next()
    }

    /// The body of the loop.
    pub fn body(&self) -> Option<Stmt> {
        Stmt::cast(self.0.child_node(STMT)?)
    }
}

impl ForeverStmt {
    /// The body of the loop.
    pub fn body(&self) -> Option<Stmt> {
        Stmt::cast(self.0.child_node(STMT)?)
    }
}

impl WaitStmt {
    /// The condition.
    pub fn condition(&self) -> Option<SyntaxNode> {
        exprs(&self.0).next()
    }

    /// The body of the wait.
    pub fn body(&self) -> Option<Stmt> {
        Stmt::cast(self.0.child_node(STMT)?)
    }
}

impl WaitOrderStmt {
    /// The events waited for, in the order they have to trigger.
    pub fn events(&self) -> impl Iterator<Item = PathExpr> + use<> {
        self.0.children().filter_map(PathExpr::cast)
    }

    /// The statement that runs when they trigger in order, when there is
    /// one and it is not empty.
    pub fn action(&self) -> Option<Stmt> {
        self.actions().0
    }

    /// The statement after `else`, which runs when one of them triggers out
    /// of order, when there is one and it is not empty.
    pub fn else_action(&self) -> Option<Stmt> {
        self.actions().1
    }

    /// The statement before `else` and the one after it.
    fn actions(&self) -> (Option<Stmt>, Option<Stmt>) {
        let else_at = direct_tokens(&self.0)
            .find(|token| token.kind() == KW_else)
            .map_or(self.0.text_range().end, |token| token.text_range().start);
        let mut actions = (None, None);
        for statement in self.0.children().filter_map(Stmt::cast) {
            if statement.syntax().text_range().end <= else_at {
                actions.0 = Some(statement);
            } else {
                actions.1 = Some(statement);
            }
        }
        actions
    }
}

impl DisableStmt {
    /// The block or task disabled.
    pub fn target(&self) -> Option<PathExpr> {
        PathExpr::cast(self.0.child_node(PATH_EXPR)?)
    }
}

impl EventTrigger {
    /// The event triggered.
    pub fn event(&self) -> Option<PathExpr> {
        PathExpr::cast(self.0.child_node(PATH_EXPR)?)
    }

    /// Whether the trigger is nonblocking, `->>` (IEEE 1800 §15.5.1).
    pub fn is_nonblocking(&self) -> bool {
        has_direct_token(&self.0, GT)
    }
}

impl ProcdAssign {
    /// The keyword: `assign`, `deassign`, `force` or `release`.
    pub fn keyword(&self) -> Option<&str> {
        first_text(&self.0)
    }

    /// The left-hand side.
    pub fn lvalue(&self) -> Option<Lvalue> {
        Lvalue::cast(self.0.child_node(LVALUE)?)
    }

    /// The right-hand side, for `assign` and `force`.
    pub fn value(&self) -> Option<SyntaxNode> {
        exprs(&self.0).last()
    }
}

impl TaskEnable {
    /// The call, when the statement is one.
    pub fn call(&self) -> Option<Call> {
        Call::cast(self.0.child_node(CALL)?)
    }

    /// The task's name, when the statement names one without a list.
    pub fn name(&self) -> Option<&str> {
        self.0.descendant_text(PATH_NAME)
    }
}

impl DelayControl {
    /// The values of the delay.
    pub fn values(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        exprs(&self.0)
    }
}

impl EventControl {
    /// The event expression, for `@( ... )` and `@name`.
    pub fn expression(&self) -> Option<EventExpr> {
        EventExpr::cast(self.0.child_node(EVENT_EXPR)?)
    }

    /// Whether the control is `@*` or `@(*)`, the implicit sensitivity.
    pub fn is_implicit(&self) -> bool {
        has_direct_token(&self.0, STAR)
    }
}

/// One item of an event expression: the expression an event control is
/// sensitive to, the edge written before it and the condition written
/// after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventItem {
    /// The edge before the expression: `posedge`, `negedge`, `edge`, or
    /// `None`, any change in the value of the expression.
    pub edge: Option<&'static str>,
    /// The expression the control is sensitive to.
    pub expr: SyntaxNode,
    /// The condition after `iff`, when the item has one (IEEE 1800
    /// §9.4.2.3): the item triggers only while it is true.
    pub cond: Option<SyntaxNode>,
}

impl EventExpr {
    /// The items of the expression, in order: each expression the control
    /// is sensitive to, with the edge written before it and the `iff`
    /// condition written after it, which qualifies that item alone.
    pub fn items(&self) -> impl Iterator<Item = EventItem> + use<> {
        let mut edge = None;
        let mut iff = false;
        let mut items: Vec<EventItem> = Vec::new();
        for element in self.0.children_with_tokens() {
            match element {
                SyntaxElement::Token(token) => match token.kind() {
                    KW_posedge | KW_negedge | KW_edge => edge = Some(token.kind().name()),
                    KW_iff => iff = true,
                    _ => {}
                },
                SyntaxElement::Node(node) if is_expr(&node) => {
                    if iff {
                        iff = false;
                        if let Some(item) = items.last_mut() {
                            item.cond = Some(node);
                            continue;
                        }
                    }
                    items.push(EventItem {
                        edge,
                        expr: node,
                        cond: None,
                    });
                    edge = None;
                }
                SyntaxElement::Node(_) => {}
            }
        }
        items.into_iter()
    }
}

impl MacroItem {
    /// The macro's name, with its backtick.
    pub fn name(&self) -> Option<&str> {
        first_text(&self.0)
    }
}

// ---- IEEE 1800 ---------------------------------------------------------------

node_type!(
    /// A package declaration.
    PackageDecl = PACKAGE_DECL
);
node_type!(
    /// An interface declaration.
    InterfaceDecl = INTERFACE_DECL
);
node_type!(
    /// A `modport` declaration.
    ModportDecl = MODPORT_DECL
);
node_type!(
    /// One `name ( ports )` of a modport declaration.
    ModportItem = MODPORT_ITEM
);
node_type!(
    /// One port of a modport: a direction with its names, an imported or
    /// exported task or function, or the `clocking` keyword and the name of
    /// a clocking block.
    ModportPort = MODPORT_PORT
);
node_type!(
    /// A `typedef` declaration.
    TypedefDecl = TYPEDEF_DECL
);
node_type!(
    /// A data type that is not one keyword: a struct, a union, an enum, a
    /// type named by an identifier, a class type, a virtual interface or
    /// `type ( expression )`.
    DataType = DATA_TYPE
);
node_type!(
    /// A `struct` type.
    StructDecl = STRUCT_DECL
);
node_type!(
    /// A `union` type.
    UnionDecl = UNION_DECL
);
node_type!(
    /// One member of a struct or a union.
    StructMember = STRUCT_MEMBER
);
node_type!(
    /// An `enum` type.
    EnumDecl = ENUM_DECL
);
node_type!(
    /// One name of an enum, with its value.
    EnumName = ENUM_NAME
);
node_type!(
    /// An `import` declaration.
    ImportDecl = IMPORT_DECL
);
node_type!(
    /// One `pkg::*` or `pkg::item` of an import.
    ImportItem = IMPORT_ITEM
);
node_type!(
    /// A `timeunit` or `timeprecision` declaration.
    TimeunitDecl = TIMEUNIT_DECL
);
node_type!(
    /// A `final` block.
    Final = FINAL
);
node_type!(
    /// A `do ... while` statement.
    DoWhileStmt = DO_WHILE_STMT
);
node_type!(
    /// A `foreach` statement.
    ForeachStmt = FOREACH_STMT
);
node_type!(
    /// A `return` statement.
    ReturnStmt = RETURN_STMT
);
node_type!(
    /// An expression followed by `;`, as a statement.
    ExprStmt = EXPR_STMT
);
node_type!(
    /// `lvalue ++ ;` or `++ lvalue ;`.
    IncDecStmt = INC_DEC_STMT
);
node_type!(
    /// The terms of a conditional predicate joined by `&&&` (§12.4).
    CondPredicate = COND_PREDICATE
);
node_type!(
    /// A postfix `++` or `--`.
    PostfixExpr = POSTFIX_EXPR
);
node_type!(
    /// An assignment pattern `'{ ... }`.
    AssignPattern = ASSIGN_PATTERN
);
node_type!(
    /// An assignment pattern with an explicit type (§10.9).
    TypedAssignPattern = TYPED_ASSIGN_PATTERN
);
node_type!(
    /// One element of an assignment pattern, with its optional key.
    PatternItem = PATTERN_ITEM
);
node_type!(
    /// `expression matches pattern`.
    MatchesExpr = MATCHES_EXPR
);
node_type!(
    /// `expression inside { ... }`.
    InsideExpr = INSIDE_EXPR
);
node_type!(
    /// The `[low : high]` of an `inside` list.
    ValueRange = VALUE_RANGE
);
node_type!(
    /// A streaming concatenation `{<< [size] { ... }}`.
    StreamConcat = STREAM_CONCAT
);
node_type!(
    /// The slice size of a streaming concatenation: an expression or a
    /// simple type.
    SliceSize = SLICE_SIZE
);
node_type!(
    /// A cast `type'(expression)`.
    CastExpr = CAST_EXPR
);
node_type!(
    /// `type ( expression )`.
    TypeExpr = TYPE_EXPR
);
node_type!(
    /// `new [size] [(value)]`, and `new handle`, a shallow copy (§8.12).
    NewExpr = NEW_EXPR
);
node_type!(
    /// A tagged union expression, `tagged member [expression]`.
    TaggedExpr = TAGGED_EXPR
);
node_type!(
    /// A dimension after a declared name: `[a:b]`, `[n]`, `[]`, `[$]`,
    /// `[$:n]`, `[*]` or an index type in brackets.
    UnpackedDimension = UNPACKED_DIMENSION
);

/// The first child node of a kind, or the one inside the node's
/// [`DATA_TYPE`] when the declaration names its type that way.
fn child_in_type(node: &SyntaxNode, kind: SyntaxKind) -> Option<SyntaxNode> {
    node.child_node(kind)
        .or_else(|| node.child_node(DATA_TYPE).and_then(|t| t.child_node(kind)))
}

fn has_signed_keyword(node: &SyntaxNode) -> bool {
    child_in_type(node, SIGNING).is_some_and(|signing| has_direct_token(&signing, KW_signed))
}

/// Every child node of a kind, and those inside the node's [`DATA_TYPE`]
/// when the declaration names its type that way.
fn dims_in_type(node: &SyntaxNode) -> impl Iterator<Item = SyntaxNode> + use<> {
    node.child_nodes(DIMENSION).chain(
        node.child_node(DATA_TYPE)
            .into_iter()
            .flat_map(|data_type| data_type.child_nodes(DIMENSION)),
    )
}

impl PackageDecl {
    /// The package's name.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The items of the package.
    pub fn items(&self) -> impl Iterator<Item = Item> + use<> {
        self.0.child_nodes(MODULE_ITEM).map(Item::from_node)
    }
}

impl InterfaceDecl {
    /// The header up to and including its `;`.
    pub fn header(&self) -> Option<ModuleHeader> {
        ModuleHeader::cast(self.0.child_node(MODULE_HEADER)?)
    }

    /// The interface's name.
    pub fn name(&self) -> Option<&str> {
        self.0
            .child_node(MODULE_HEADER)
            .and_then(|header| header.child_node(NAME))
            .map(|name| self.0.text_at(name.text_range()))
    }

    /// The items of the body.
    pub fn items(&self) -> impl Iterator<Item = Item> + use<> {
        self.0.child_nodes(MODULE_ITEM).map(Item::from_node)
    }

    /// The modport declarations of the body.
    pub fn modports(&self) -> impl Iterator<Item = ModportDecl> + use<> {
        self.0
            .descendants()
            .filter(|node| node.kind() == MODPORT_DECL)
            .filter_map(ModportDecl::cast)
    }
}

impl ModportDecl {
    /// The modports declared.
    pub fn items(&self) -> impl Iterator<Item = ModportItem> + use<> {
        self.0
            .child_nodes(MODPORT_ITEM)
            .filter_map(ModportItem::cast)
    }
}

impl ModportItem {
    /// The modport's name.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The ports of the modport.
    pub fn ports(&self) -> impl Iterator<Item = ModportPort> + use<> {
        self.0.descendants().filter_map(ModportPort::cast)
    }
}

impl ModportPort {
    /// The written direction keyword (`input`, `output`, `inout` or `ref`).
    pub fn direction(&self) -> Option<&str> {
        port_direction(&self.0)
    }

    /// Whether the port imports a task or function from the module.
    pub fn is_import(&self) -> bool {
        has_direct_token(&self.0, KW_import)
    }

    /// Whether the port exports a task or function to the module.
    pub fn is_export(&self) -> bool {
        has_direct_token(&self.0, KW_export)
    }

    /// Whether the port is the name of a clocking block the modport uses
    /// (§A.2.9 `modport_clocking_declaration`).
    pub fn is_clocking(&self) -> bool {
        has_direct_token(&self.0, KW_clocking)
    }

    /// The names the port declares, when it declares names.
    pub fn names(&self) -> Vec<DeclItem> {
        self.0
            .descendants()
            .filter(|node| node.kind() == DECL_ITEM)
            .filter_map(DeclItem::cast)
            .collect()
    }

    /// The first name of the port, as text: a declared name, a method's
    /// name or a clocking block's.
    pub fn name(&self) -> Option<&str> {
        self.0.descendant_text(NAME)
    }
}

impl TypedefDecl {
    /// The type defined, as a `DATA_TYPE` node. `None` for a forward
    /// declaration by name, and also when the type is a single built-in
    /// keyword (`typedef int x;`), which is laid out as a bare token of the
    /// declaration rather than a child node; use [`Self::is_forward`] to tell
    /// the two apart.
    pub fn data_type(&self) -> Option<DataType> {
        DataType::cast(self.0.child_node(DATA_TYPE)?)
    }

    /// Whether this is a forward declaration by name or by a `class`,
    /// `interface class`, `enum`, `struct` or `union` keyword (§6.18, §8.27).
    /// A definition of a built-in type (`typedef int x;`) is not one.
    pub fn is_forward(&self) -> bool {
        if self.0.first_token_text() != Some("typedef") {
            return false;
        }
        // By name or by a class keyword: nothing is written between
        // `typedef` and the name, so the only direct tokens are `typedef`,
        // the class keywords, trivia and `;`.
        let by_name = self.0.children().all(|child| child.kind() == NAME)
            && direct_tokens(&self.0).all(|token| {
                token.kind().is_trivia()
                    || matches!(token.kind(), KW_typedef | KW_class | KW_interface | SEMI)
            });
        by_name
            || self
                .data_type()
                .is_some_and(|data_type| data_type.is_forward())
    }

    /// The basic data type the declaration names, when it names one: the
    /// `class`, `interface class`, `enum`, `struct` or `union` a forward
    /// declaration writes, and the `enum`, `struct` or `union` a definition
    /// writes (§6.18). `None` for a forward declaration by name alone and
    /// for a definition of any other type.
    pub fn basic_data_type(&self) -> Option<&'static str> {
        if let Some(data_type) = self.data_type() {
            if data_type.struct_decl().is_some() {
                return Some("struct");
            }
            if data_type.union_decl().is_some() {
                return Some("union");
            }
            if data_type.enum_decl().is_some() {
                return Some("enum");
            }
        }
        let keywords: Vec<_> = direct_tokens(&self.0)
            .filter(|token| !token.kind().is_trivia())
            .map(|token| token.kind())
            .collect();
        if keywords.contains(&KW_interface) {
            Some("interface class")
        } else if keywords.contains(&KW_class) {
            Some("class")
        } else {
            None
        }
    }

    /// The name the type is given.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The dimensions after the name, which make the type an array.
    pub fn dimensions(&self) -> impl Iterator<Item = UnpackedDimension> + use<> {
        self.0
            .child_nodes(UNPACKED_DIMENSION)
            .filter_map(UnpackedDimension::cast)
    }
}

impl DataType {
    /// The struct type, when it is one.
    pub fn struct_decl(&self) -> Option<StructDecl> {
        StructDecl::cast(self.0.child_node(STRUCT_DECL)?)
    }

    /// The union type, when it is one.
    pub fn union_decl(&self) -> Option<UnionDecl> {
        UnionDecl::cast(self.0.child_node(UNION_DECL)?)
    }

    /// The enum type, when it is one.
    pub fn enum_decl(&self) -> Option<EnumDecl> {
        EnumDecl::cast(self.0.child_node(ENUM_DECL)?)
    }

    /// The name of the type, when it is named by an identifier, with the
    /// scope that qualifies it. A class type's name is found through its
    /// [`CLASS_TYPE`] node.
    pub fn type_name(&self) -> Option<PathExpr> {
        self.0
            .child_node(PATH_EXPR)
            .and_then(PathExpr::cast)
            .or_else(|| {
                self.class_type()
                    .and_then(|class| class.0.child_node(PATH_EXPR))
                    .and_then(PathExpr::cast)
            })
    }

    /// The class type, a `virtual` class or a `virtual interface`, when the
    /// type is one (§A.2.2.1 `class_type`, `virtual_interface`).
    pub fn class_type(&self) -> Option<ClassType> {
        ClassType::cast(self.0.child_node(CLASS_TYPE)?)
    }

    /// The `type ( expression )`, when the type is the type of an
    /// expression.
    pub fn type_expression(&self) -> Option<TypeExpr> {
        TypeExpr::cast(self.0.child_node(TYPE_EXPR)?)
    }

    /// The packed dimensions after the type.
    pub fn packed_dimensions(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0.child_nodes(DIMENSION)
    }

    /// Whether the type is a struct, a union or an enum declared forward,
    /// by its keyword alone (§6.18).
    pub fn is_forward(&self) -> bool {
        self.struct_decl()
            .map(|decl| !decl.is_packed() && decl.members().next().is_none())
            .or_else(|| {
                self.union_decl().map(|decl| {
                    !decl.is_tagged() && !decl.is_packed() && decl.members().next().is_none()
                })
            })
            .or_else(|| self.enum_decl().map(|decl| decl.names().next().is_none()))
            .unwrap_or(false)
    }
}

impl StructDecl {
    /// Whether the struct is `packed`.
    pub fn is_packed(&self) -> bool {
        has_direct_token(&self.0, KW_packed)
    }

    /// Whether the struct is `signed`.
    pub fn is_signed(&self) -> bool {
        has_signed_keyword(&self.0)
    }

    /// The members of the struct.
    pub fn members(&self) -> impl Iterator<Item = StructMember> + use<> {
        self.0
            .child_nodes(STRUCT_MEMBER)
            .filter_map(StructMember::cast)
    }
}

impl UnionDecl {
    /// Whether the union is `packed`.
    pub fn is_packed(&self) -> bool {
        has_direct_token(&self.0, KW_packed)
    }

    /// Whether the union is `tagged`.
    pub fn is_tagged(&self) -> bool {
        has_direct_token(&self.0, KW_tagged)
    }

    /// Whether the union is `signed`.
    pub fn is_signed(&self) -> bool {
        has_signed_keyword(&self.0)
    }

    /// The members of the union.
    pub fn members(&self) -> impl Iterator<Item = StructMember> + use<> {
        self.0
            .child_nodes(STRUCT_MEMBER)
            .filter_map(StructMember::cast)
    }
}

impl StructMember {
    /// The member's type, when it is not one keyword.
    pub fn data_type(&self) -> Option<DataType> {
        DataType::cast(self.0.child_node(DATA_TYPE)?)
    }

    /// The member's type as written: a keyword, or the text of a type that
    /// is not one keyword.
    pub fn type_text(&self) -> Option<&str> {
        first_text_past(&self.0, &[ATTRIBUTE, KW_rand, KW_randc])
    }

    /// The first `[msb:lsb]` of the member's type.
    pub fn range(&self) -> Option<SyntaxNode> {
        child_in_type(&self.0, DIMENSION)
    }

    /// The member's names.
    pub fn names(&self) -> Vec<DeclItem> {
        self.0
            .child_nodes(DECL_ITEM)
            .filter_map(DeclItem::cast)
            .collect()
    }
}

impl EnumDecl {
    /// The base type of the enum, when it names one.
    pub fn base_type(&self) -> Option<DataType> {
        DataType::cast(self.0.child_node(DATA_TYPE)?)
    }

    /// The names of the enum, in order.
    pub fn names(&self) -> impl Iterator<Item = EnumName> + use<> {
        self.0.child_nodes(ENUM_NAME).filter_map(EnumName::cast)
    }
}

impl EnumName {
    /// The name.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The value assigned to the name, when there is one.
    pub fn value(&self) -> Option<SyntaxNode> {
        exprs(&self.0).next()
    }

    /// The range of the values the name spans, `[n]` (§6.19).
    pub fn range(&self) -> Option<SyntaxNode> {
        self.0.child_node(DIMENSION)
    }
}

impl ImportDecl {
    /// The items imported.
    pub fn items(&self) -> impl Iterator<Item = ImportItem> + use<> {
        self.0.child_nodes(IMPORT_ITEM).filter_map(ImportItem::cast)
    }
}

impl ImportItem {
    /// Whether the item imports a whole package, `pkg::*`.
    pub fn is_wildcard(&self) -> bool {
        self.0
            .descendant_tokens()
            .any(|token| token.kind() == STAR && !token.is_trivia())
    }

    /// The package imported from.
    pub fn package(&self) -> Option<&str> {
        self.0
            .descendant_tokens()
            .find(|token| !token.is_trivia())
            .map(|token| self.0.text_at(token.text_range()))
    }

    /// The name imported from the package, when one is.
    pub fn item(&self) -> Option<&str> {
        let mut tokens = self
            .0
            .descendant_tokens()
            .filter(|token| !token.is_trivia())
            .skip_while(|token| token.kind() != COLON2);
        tokens.next()?;
        tokens
            .next()
            .filter(|token| token.kind() == IDENT || token.kind() == ESCAPED_IDENT)
            .map(|token| self.0.text_at(token.text_range()))
    }
}

impl TimeunitDecl {
    /// The keyword: `timeunit` or `timeprecision`.
    pub fn keyword(&self) -> Option<&str> {
        first_text(&self.0)
    }

    /// The time unit, as written: `1ns`.
    pub fn unit(&self) -> Option<&str> {
        self.number_text(0)
    }

    /// The precision of a `timeunit 1ns / 1ps` declaration.
    pub fn precision(&self) -> Option<&str> {
        self.number_text(1)
    }

    fn number_text(&self, index: usize) -> Option<&str> {
        self.0
            .child_nodes(NUMBER)
            .nth(index)
            .map(|number| self.0.text_at(number.text_range()))
    }
}

impl Final {
    /// The statement of the block.
    pub fn statement(&self) -> Option<Stmt> {
        Stmt::cast(self.0.child_node(STMT)?)
    }
}

impl DoWhileStmt {
    /// The body of the loop.
    pub fn body(&self) -> Option<Stmt> {
        Stmt::cast(self.0.child_node(STMT)?)
    }

    /// The condition, tested after each pass.
    pub fn condition(&self) -> Option<SyntaxNode> {
        exprs(&self.0).last()
    }
}

impl ForeachStmt {
    /// The array iterated over.
    pub fn array(&self) -> Option<PathExpr> {
        PathExpr::cast(self.0.child_node(PATH_EXPR)?)
    }

    /// The loop variables, one per dimension iterated, in order.
    pub fn loop_variables(&self) -> Vec<&str> {
        self.0
            .child_nodes(NAME)
            .map(|name| self.0.text_at(name.text_range()))
            .collect()
    }

    /// The slots between the brackets of the header, in order: the name
    /// written in each, or `None` for an empty one, which skips its
    /// dimension (IEEE 1800 §12.7.3). The brackets of a select of the array
    /// are inside the node of the array, not among the children of the loop.
    pub fn loop_variable_slots(&self) -> Vec<Option<SyntaxNode>> {
        let mut slots = Vec::new();
        // Whether the next name opens a slot of its own.
        let mut open = true;
        let mut header = false;
        for element in self.0.children_with_tokens() {
            match element.kind() {
                LBRACKET if !header => header = true,
                RBRACKET if header => break,
                NAME if header => {
                    slots.push(element.into_node());
                    open = false;
                }
                COMMA if header => {
                    if open {
                        slots.push(None);
                    }
                    open = true;
                }
                _ => {}
            }
        }
        slots
    }

    /// The body of the loop.
    pub fn body(&self) -> Option<Stmt> {
        Stmt::cast(self.0.child_node(STMT)?)
    }
}

impl ReturnStmt {
    /// The value returned, when there is one.
    pub fn value(&self) -> Option<SyntaxNode> {
        exprs(&self.0).next()
    }
}

impl ExprStmt {
    /// The expression.
    pub fn expr(&self) -> Option<Expr> {
        first_expr(&self.0)
    }
}

impl IncDecStmt {
    /// The left-hand side.
    pub fn lvalue(&self) -> Option<Lvalue> {
        Lvalue::cast(self.0.child_node(LVALUE)?)
    }

    /// The operator: `++` or `--`.
    pub fn operator(&self) -> Option<&str> {
        direct_token_text(&self.0, &[PLUS2, DASH2])
    }

    /// Whether the operator comes before the left-hand side.
    pub fn is_prefix(&self) -> bool {
        self.0
            .first_token()
            .is_some_and(|token| matches!(token.kind(), PLUS2 | DASH2))
    }
}

impl CondPredicate {
    /// The terms, in order: the first, then each after a `&&&`.
    pub fn terms(&self) -> impl Iterator<Item = Expr> + use<> {
        self.0.children().filter_map(|child| match child.kind() {
            PATTERN_GUARD => first_expr(&child),
            _ => expr_of(child),
        })
    }
}

impl PostfixExpr {
    /// The operand.
    pub fn operand(&self) -> Option<SyntaxNode> {
        self.0.children().next()
    }

    /// The operator: `++` or `--`.
    pub fn operator(&self) -> Option<&str> {
        direct_token_text(&self.0, &[PLUS2, DASH2])
    }
}

impl TypedAssignPattern {
    /// The type before the apostrophe.
    pub fn data_type(&self) -> Option<SyntaxNode> {
        self.0.child_node(DATA_TYPE)
    }

    /// The pattern that takes this type.
    pub fn pattern(&self) -> Option<AssignPattern> {
        self.0
            .child_node(ASSIGN_PATTERN)
            .and_then(AssignPattern::cast)
    }
}

impl AssignPattern {
    /// The elements of the pattern.
    pub fn items(&self) -> impl Iterator<Item = PatternItem> + use<> {
        self.0
            .child_nodes(PATTERN_ITEM)
            .filter_map(PatternItem::cast)
    }

    /// The value expression nodes of the elements, in source order.
    pub fn values(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.items().filter_map(|item| {
            item.value_elements()
                .filter_map(SyntaxElement::into_node)
                .find(|node| node.kind() == EXPR || expr_kind(node.clone()).is_some())
        })
    }
}

impl PatternItem {
    /// The key of the element as a node, when it is one: the member a
    /// `.name` names, a type that is not one keyword, or a member's name
    /// or an index. A `default` key and a type that is one keyword are
    /// tokens, and `None` here.
    pub fn key(&self) -> Option<SyntaxNode> {
        let first = self.0.children().next()?;
        match self.colon() {
            Some(colon) => (first.text_range().end <= colon.text_range().start).then_some(first),
            None => has_direct_token(&self.0, DOT).then_some(first),
        }
    }

    /// Whether the element's key is `default`.
    pub fn is_default(&self) -> bool {
        self.0
            .first_token()
            .is_some_and(|token| token.kind() == KW_default)
    }

    /// The text of a key node or the `default` keyword.
    pub fn key_text(&self) -> Option<&str> {
        if self.is_default() {
            return Some("default");
        }
        self.key().map(|node| self.0.text_at(node.text_range()))
    }

    /// The value of the element.
    pub fn value(&self) -> Option<Expr> {
        self.value_elements().find_map(expr_from_element)
    }

    fn colon(&self) -> Option<SyntaxToken> {
        direct_tokens(&self.0).find(|token| token.kind() == COLON)
    }

    fn value_elements(&self) -> impl Iterator<Item = SyntaxElement> {
        let start = match self.colon() {
            Some(colon) => colon.text_range().end,
            // A shorthand `.name` pattern has no separate value.
            None if has_direct_token(&self.0, DOT) => self.0.text_range().end,
            None => self.0.text_range().start,
        };
        self.0
            .children_with_tokens()
            .skip_while(move |element| element.text_range().start < start)
    }
}

impl MatchesExpr {
    /// The expression tested.
    pub fn operand(&self) -> Option<SyntaxNode> {
        self.0.children().next()
    }

    /// The pattern it is tested against.
    pub fn pattern(&self) -> Option<SyntaxNode> {
        self.0.children().nth(1)
    }

    /// The guard after `&&&` (§12.6.3), evaluated only when the pattern
    /// matched, when there is one.
    pub fn guard(&self) -> Option<Expr> {
        self.guards().next()
    }

    /// Every term after `&&&`, in order: `a matches p &&& b &&& c` has the
    /// guards `b` and `c`.
    pub fn guards(&self) -> impl Iterator<Item = Expr> + use<> {
        self.0
            .child_nodes(PATTERN_GUARD)
            .filter_map(|guard| first_expr(&guard))
    }
}

impl InsideExpr {
    /// The expression tested.
    pub fn operand(&self) -> Option<SyntaxNode> {
        self.0.children().next()
    }

    /// The values the expression may take: expressions and ranges.
    pub fn values(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0
            .children_with_tokens()
            .scan(false, |inside, element| {
                if let crate::syntax::SyntaxElement::Token(token) = &element {
                    if token.kind() == LBRACE {
                        *inside = true;
                    }
                }
                Some((*inside, element))
            })
            .filter_map(|(inside, element)| match element {
                crate::syntax::SyntaxElement::Node(node) if inside => Some(node),
                _ => None,
            })
            .filter(|node| matches!(node.kind(), VALUE_RANGE) || expr_kind(node.clone()).is_some())
    }
}

impl ValueRange {
    /// The low and the high bound of the range.
    pub fn bounds(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        exprs(&self.0)
    }
}

impl StreamConcat {
    /// The operator: `<<` or `>>`.
    pub fn operator(&self) -> Option<&str> {
        self.0
            .descendant_tokens()
            .find(|token| matches!(token.kind(), SHL | SHR) && !token.is_trivia())
            .map(|token| self.0.text_at(token.text_range()))
    }

    /// The slice size, when one is given.
    pub fn slice_size(&self) -> Option<SyntaxNode> {
        self.0.child_node(SLICE_SIZE)
    }

    /// The expressions streamed, in order, each followed by its `with`
    /// clause when it has one.
    pub fn expressions(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0
            .children()
            .filter(|node| is_expr(node) || node.kind() == WITH_CLAUSE)
    }
}

impl CastExpr {
    /// The type cast to, as written before the apostrophe: a keyword, a
    /// size, a named type or `type (...)`.
    pub fn type_text(&self) -> Option<&str> {
        let apostrophe = self
            .0
            .descendant_tokens()
            .find(|token| token.kind() == APOSTROPHE)?;
        let start = self.0.text_range().start.as_usize();
        let end = apostrophe.text_range().start.as_usize();
        Some(self.0.text()[..end - start].trim_end())
    }

    /// The type cast to as a node, when it is one that the tree wraps.
    pub fn data_type(&self) -> Option<SyntaxNode> {
        self.0.children().next()
    }

    /// The expression cast: the parenthesized expression after the
    /// apostrophe, which is not the first one when the size is itself in
    /// parentheses, `(W + 1)'(x)`.
    pub fn expression(&self) -> Option<SyntaxNode> {
        self.0
            .children_with_tokens()
            .skip_while(|element| element.kind() != APOSTROPHE)
            .filter_map(SyntaxElement::into_node)
            .find(|node| matches!(node.kind(), PAREN_EXPR | MIN_TYP_MAX))
    }
}

impl TypeExpr {
    /// The expression whose type is taken, or the data type written in its
    /// place.
    pub fn operand(&self) -> Option<SyntaxNode> {
        self.0.children().next()
    }
}

impl NewExpr {
    /// The size of the dynamic array, when one is given.
    pub fn size(&self) -> Option<SyntaxNode> {
        self.0.child_node(SELECT)
    }

    /// The object copied into the new one, `new handle` (§8.12).
    pub fn copied(&self) -> Option<Expr> {
        all_exprs(self.0.clone()).next()
    }

    /// The arguments: the initial value of the array, or the class's.
    pub fn args(&self) -> Option<ArgList> {
        ArgList::cast(self.0.child_node(ARG_LIST)?)
    }
}

impl TaggedExpr {
    /// The member tagged.
    pub fn member(&self) -> Option<PathExpr> {
        PathExpr::cast(self.0.child_node(PATH_EXPR)?)
    }

    /// The value tagged with the member, when there is one: `5` in
    /// `tagged Word 5` and `(5)` as written in `tagged Word (5)`.
    pub fn value(&self) -> Option<Expr> {
        expr_of(self.0.children().nth(1)?)
    }
}

impl UnpackedDimension {
    /// The token following the opening bracket, if it starts no child node.
    fn index_token(&self) -> Option<SyntaxKind> {
        self.0
            .children_with_tokens()
            .filter(|element| !element.is_trivia())
            .nth(1)
            .and_then(SyntaxElement::into_token)
            .map(|token| token.kind())
    }

    /// Whether the dimension is `[]`, the empty range of a dynamic array
    /// (§7.5).
    pub fn is_unbounded(&self) -> bool {
        self.index_token() == Some(RBRACKET)
    }

    /// Whether the dimension is `[$]` or `[$:n]`, a queue (§7.10).
    pub fn is_queue(&self) -> bool {
        self.index_token() == Some(DOLLAR)
    }

    /// Whether the dimension is `[*]`, an associative array with any index
    /// (§7.8.1).
    pub fn is_wildcard(&self) -> bool {
        self.index_token() == Some(STAR)
    }

    /// Whether the dimension has a wildcard or an explicit index type (§7.8).
    /// An identifier in brackets can name a type or a size.
    pub fn is_associative(&self) -> bool {
        self.0.child_node(DATA_TYPE).is_some()
            || self
                .index_token()
                .is_some_and(|kind| kind == STAR || kind.is_data_type_keyword())
    }

    /// The size of the dimension, when it is one expression: `[n]`.
    pub fn size(&self) -> Option<SyntaxNode> {
        if self.is_unbounded() || self.is_queue() {
            return None;
        }
        exactly_one(self.range())
    }

    /// The low and the high bound of a range, `[msb:lsb]`.
    pub fn range(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        exprs(&self.0)
    }

    /// The bound of a bounded queue, `[$:n]`.
    pub fn queue_bound(&self) -> Option<SyntaxNode> {
        if self.is_queue() {
            exprs(&self.0).next()
        } else {
            None
        }
    }
}

// ---- the verification half of IEEE 1800 -------------------------------------

node_type!(
    /// A program block, laid out like a module (§A.1.4, §24.3).
    ProgramDecl = PROGRAM_DECL
);
node_type!(
    /// A class declaration, an `interface class` too (§A.1.2, §8.1, §8.26).
    ClassDecl = CLASS_DECL
);
node_type!(
    /// One item of a class body (§A.1.2 `class_item`).
    ClassItem = CLASS_ITEM
);
node_type!(
    /// A method of a class with its qualifiers (§A.1.2 `class_method`).
    ClassMethod = CLASS_METHOD
);
node_type!(
    /// `[virtual] [class | interface] name [#( values )]` as a type
    /// (§A.2.2.1).
    ClassType = CLASS_TYPE
);
node_type!(
    /// A constraint declaration or prototype (§A.1.2, §18.5.1).
    ConstraintDecl = CONSTRAINT_DECL
);
node_type!(
    /// The `{ ... }` of a constraint (§A.2.4 `constraint_block`).
    ConstraintBlock = CONSTRAINT_BLOCK
);
node_type!(
    /// One constraint of a constraint block (§A.2.4).
    ConstraintItem = CONSTRAINT_ITEM
);
node_type!(
    /// `solve names before names ;` (§18.5.10).
    SolveBefore = SOLVE_BEFORE
);
node_type!(
    /// `expression dist { ... }` (§A.2.5).
    DistExpr = DIST_EXPR
);
node_type!(
    /// One `value [:= | :/ weight]` of a `dist` list (§A.2.5).
    DistItem = DIST_ITEM
);
node_type!(
    /// `randcase ... endcase` (§18.16).
    RandcaseStmt = RANDCASE_STMT
);
node_type!(
    /// `randsequence ... endsequence` (§18.17).
    RandsequenceStmt = RANDSEQUENCE_STMT
);
node_type!(
    /// One `[ type ] name [( args )] : item ;` of a `randsequence`
    /// (§18.17).
    Production = PRODUCTION
);
node_type!(
    /// One item of a production (§18.17).
    ProductionItem = PRODUCTION_ITEM
);
node_type!(
    /// A sequence declaration (§A.1.5, §16.7).
    SequenceDecl = SEQUENCE_DECL
);
node_type!(
    /// A property declaration (§A.1.5, §16.15).
    PropertyDecl = PROPERTY_DECL
);
node_type!(
    /// `[clocking_event] [disable iff ( expression )] property_expr`
    /// (§A.2.10).
    PropertySpec = PROPERTY_SPEC
);
node_type!(
    /// A concurrent assertion: `assert property ( ... ) ...`, the `assume`,
    /// `cover` and `restrict` forms (§A.6.15, §16.12).
    ConcurrentAssertion = CONCURRENT_ASSERTION
);
node_type!(
    /// An immediate assertion, deferred or not, and `expect` (§A.6.15,
    /// §16.2, §16.17).
    ImmediateAssertion = IMMEDIATE_ASSERTION
);
node_type!(
    /// `[pass statement] [else fail statement]` (§A.6.15).
    ActionBlock = ACTION_BLOCK
);
node_type!(
    /// `## n`, `## [a:b]`, `## [a:$]` or `## [*]` (§A.2.10).
    CycleDelay = CYCLE_DELAY
);
node_type!(
    /// The `[* n]`, `[-> n]` or `[= n]` after a sequence (§A.2.10, §16.9).
    SequenceRepeat = SEQUENCE_REPEAT
);
node_type!(
    /// `first_match ( ... )` (§A.2.10).
    FirstMatchExpr = FIRST_MATCH_EXPR
);
node_type!(
    /// Two sequences joined by an operator, or a clocking event before one
    /// (§A.2.10 `sequence_expr`).
    SequenceExpr = SEQUENCE_EXPR
);
node_type!(
    /// A property operator over sequences or properties (§A.2.10
    /// `property_expr`).
    PropertyExpr = PROPERTY_EXPR
);
node_type!(
    /// `if ( ... ) expr [else expr]` inside a property, a constraint or a
    /// production.
    PropertyIf = PROPERTY_IF
);
node_type!(
    /// `case ( ... ) ... endcase` inside a property or a production.
    PropertyCase = PROPERTY_CASE
);
node_type!(
    /// A clocking block, `default clocking` or `global clocking` (§A.1.4,
    /// §14).
    ClockingDecl = CLOCKING_DECL
);
node_type!(
    /// A module's `default disable iff ( expression );` (§16.15).
    DefaultDisableDecl = DEFAULT_DISABLE_DECL
);
node_type!(
    /// One item of a clocking block (§A.1.4 `clocking_item`).
    ClockingItem = CLOCKING_ITEM
);
node_type!(
    /// The skew of a clocking direction (§A.1.4 `clocking_skew`).
    ClockingSkew = CLOCKING_SKEW
);
node_type!(
    /// The statement `clocking cb ; ... endclocking` (§14.13).
    ClockingBlock = CLOCKING_BLOCK
);
node_type!(
    /// A covergroup declaration (§A.1.5, §19).
    CovergroupDecl = COVERGROUP_DECL
);
node_type!(
    /// A coverpoint (§A.1.5, §19.5).
    CoverpointDecl = COVERPOINT_DECL
);
node_type!(
    /// A cross of two or more coverpoints (§A.1.5, §19.6).
    CrossDecl = CROSS_DECL
);
node_type!(
    /// A `bins`, `ignore_bins` or `illegal_bins` declaration (§A.1.5,
    /// §19.5.1).
    BinsDecl = BINS_DECL
);
node_type!(
    /// `option.name = value ;` or `type_option.name = value ;` (§A.1.5,
    /// §19.7).
    CoverageOption = COVERAGE_OPTION
);
node_type!(
    /// `import "DPI-C" ...` (§A.2.3, §35.5).
    DpiImportDecl = DPI_IMPORT_DECL
);
node_type!(
    /// `export "DPI-C" ...` (§A.2.3, §35.5).
    DpiExportDecl = DPI_EXPORT_DECL
);
node_type!(
    /// `checker name [ ( ports ) ] ; { item } endchecker [: name]` (§A.1.5,
    /// §17).
    CheckerDecl = CHECKER_DECL
);
node_type!(
    /// One item of a checker body (§A.1.5 `checker_item`).
    CheckerItem = CHECKER_ITEM
);

impl ProgramDecl {
    /// The header up to and including its `;`.
    pub fn header(&self) -> Option<ModuleHeader> {
        ModuleHeader::cast(self.0.child_node(MODULE_HEADER)?)
    }

    /// The program's name.
    pub fn name(&self) -> Option<&str> {
        self.0
            .child_node(MODULE_HEADER)
            .and_then(|header| header.child_node(NAME))
            .map(|name| self.0.text_at(name.text_range()))
    }

    /// The items of the body.
    pub fn items(&self) -> impl Iterator<Item = Item> + use<> {
        self.0.child_nodes(MODULE_ITEM).map(Item::from_node)
    }

    /// The `: name` after `endprogram`, when there is one.
    pub fn end_label(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }
}

/// The text of the end label of a node: the `NAME` child that follows a
/// `:`, after the `end` keyword. A declaration without a label has only its
/// declared name, which is not an end label.
fn last_name_text(node: &SyntaxNode) -> Option<&str> {
    let mut after_colon = false;
    let mut label = None;
    for element in node.children_with_tokens() {
        if element.is_trivia() {
            continue;
        }
        match element {
            SyntaxElement::Node(inner) if inner.kind() == NAME && after_colon => {
                label = Some(inner);
                after_colon = false;
            }
            other => after_colon = other.kind() == COLON,
        }
    }
    let label = label?;
    Some(node.text_at(label.text_range()))
}

/// The class types an `extends` or an `implements` clause lists.
fn class_types_after(
    node: &SyntaxNode,
    keyword: SyntaxKind,
) -> impl Iterator<Item = ClassType> + use<> {
    let mut inside = false;
    // The clauses end with the header, which the items of the body follow.
    let header = node
        .children_with_tokens()
        .take_while(|element| element.kind() != SEMI);
    header.filter_map(move |element| {
        if element.kind() == keyword {
            inside = true;
        } else if element.kind() == KW_implements {
            inside = false;
        }
        match element {
            SyntaxElement::Node(inner) if inside && inner.kind() == CLASS_TYPE => {
                ClassType::cast(inner)
            }
            _ => None,
        }
    })
}

impl ClassDecl {
    /// The class's name.
    pub fn name(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }

    /// Whether the class is `virtual`, an abstract class (§8.21).
    pub fn is_virtual(&self) -> bool {
        has_direct_token(&self.0, KW_virtual)
    }

    /// Whether the class is an `interface class` (§8.26).
    pub fn is_interface(&self) -> bool {
        has_direct_token(&self.0, KW_interface)
    }

    /// The parameter port list, `#( ... )`.
    pub fn parameters(&self) -> Option<ParamDecl> {
        ParamDecl::cast(self.0.child_node(PARAM_DECL)?)
    }

    /// The base class of the `extends` clause, with its parameter values.
    pub fn extends(&self) -> impl Iterator<Item = ClassType> + use<> {
        class_types_after(&self.0, KW_extends)
    }

    /// The interface classes of the `implements` clause.
    pub fn implements(&self) -> impl Iterator<Item = ClassType> + use<> {
        class_types_after(&self.0, KW_implements)
    }

    /// The items of the body.
    pub fn items(&self) -> impl Iterator<Item = ClassItem> + use<> {
        self.0.child_nodes(CLASS_ITEM).map(ClassItem::from_syntax)
    }

    /// The `: name` after `endclass`, when there is one.
    pub fn end_label(&self) -> Option<&str> {
        last_name_text(&self.0)
    }
}

/// A class item, by what it declares (§A.1.2).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ClassItemKind {
    /// A method with its qualifiers: a declaration or a prototype.
    Method(ClassMethod),
    /// A property, `rand` and its other qualifiers included.
    Property(VarDecl),
    /// A constraint, its prototype, or an external constraint.
    Constraint(ConstraintDecl),
    Param(ParamDecl),
    Typedef(TypedefDecl),
    Import(ImportDecl),
    Class(ClassDecl),
    Covergroup(CovergroupDecl),
    /// The parser could not read this item.
    Error(SyntaxNode),
}

impl ClassItem {
    /// What the item declares.
    pub fn kind(&self) -> ClassItemKind {
        let Some(inner) = self.0.child_after_attributes() else {
            return ClassItemKind::Error(self.0.clone());
        };
        match inner.kind() {
            CLASS_METHOD => ClassItemKind::Method(ClassMethod::from_syntax(inner)),
            VAR_DECL => ClassItemKind::Property(VarDecl::from_syntax(inner)),
            FUNCTION_DECL => ClassItemKind::Method(ClassMethod::from_syntax(self.0.clone())),
            TASK_DECL => ClassItemKind::Method(ClassMethod::from_syntax(self.0.clone())),
            CONSTRAINT_DECL => ClassItemKind::Constraint(ConstraintDecl::from_syntax(inner)),
            PARAM_DECL => ClassItemKind::Param(ParamDecl::from_syntax(inner)),
            TYPEDEF_DECL => ClassItemKind::Typedef(TypedefDecl::from_syntax(inner)),
            IMPORT_DECL => ClassItemKind::Import(ImportDecl::from_syntax(inner)),
            CLASS_DECL => ClassItemKind::Class(ClassDecl::from_syntax(inner)),
            COVERGROUP_DECL => ClassItemKind::Covergroup(CovergroupDecl::from_syntax(inner)),
            _ => ClassItemKind::Error(inner),
        }
    }
}

/// A method of a class: a function or a task.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum MethodBody {
    Function(FunctionDecl),
    Task(TaskDecl),
}

impl MethodBody {
    /// The method's node.
    pub fn syntax(&self) -> &SyntaxNode {
        match self {
            MethodBody::Function(function) => function.syntax(),
            MethodBody::Task(task) => task.syntax(),
        }
    }

    /// The method's name, `new` for a constructor, scoped for a method
    /// declared outside its class.
    pub fn name(&self) -> Option<&str> {
        match self {
            MethodBody::Function(function) => function.name(),
            MethodBody::Task(task) => task.name(),
        }
    }
}

impl ClassMethod {
    /// The function or the task, with its body when it has one.
    pub fn body(&self) -> Option<MethodBody> {
        self.0
            .child_node(FUNCTION_DECL)
            .map(|inner| MethodBody::Function(FunctionDecl::from_syntax(inner)))
            .or_else(|| {
                self.0
                    .child_node(TASK_DECL)
                    .map(|inner| MethodBody::Task(TaskDecl::from_syntax(inner)))
            })
    }

    /// Whether the method is declared `virtual`.
    pub fn is_virtual(&self) -> bool {
        has_direct_token(&self.0, KW_virtual)
    }

    /// Whether the method is `pure virtual`, a prototype an abstract class
    /// or an interface class declares (§8.21, §8.26).
    pub fn is_pure(&self) -> bool {
        has_direct_token(&self.0, KW_pure)
    }

    /// Whether the method is declared outside the class body, `extern`
    /// here (§8.24).
    pub fn is_extern(&self) -> bool {
        has_direct_token(&self.0, KW_extern)
    }

    /// Whether the method is `static` (§8.10).
    pub fn is_static(&self) -> bool {
        has_direct_token(&self.0, KW_static)
    }

    /// Whether the method is `local` or `protected` (§8.18).
    pub fn visibility(&self) -> Option<&str> {
        direct_token_text(&self.0, &[KW_local, KW_protected])
    }

    /// Whether only the header is declared, with no body: a prototype.
    pub fn is_prototype(&self) -> bool {
        self.body().is_some_and(|body| {
            !body
                .syntax()
                .descendant_tokens()
                .any(|token| matches!(token.kind(), KW_endfunction | KW_endtask))
        })
    }
}

impl ClassType {
    /// The class's name, the last segment of its scope.
    pub fn name(&self) -> Option<&str> {
        let path = self.0.child_node(PATH_EXPR)?;
        let name = path.child_nodes(PATH_NAME).last()?.first_token()?;
        Some(self.0.text_at(name.text_range()))
    }

    /// The scope that qualifies the name, when one does.
    pub fn path(&self) -> Option<PathExpr> {
        PathExpr::cast(self.0.child_node(PATH_EXPR)?)
    }

    /// Whether the type is `virtual`: a virtual class, or a virtual
    /// interface (§25.9).
    pub fn is_virtual(&self) -> bool {
        has_direct_token(&self.0, KW_virtual)
    }

    /// Whether the type is a `virtual interface`.
    pub fn is_interface(&self) -> bool {
        has_direct_token(&self.0, KW_interface)
    }

    /// The parameter values of the type, `#( ... )` (§8.25).
    pub fn parameters(&self) -> Option<SyntaxNode> {
        self.0.child_node(PARAM_VALUE_ASSIGNMENT)
    }

    /// The modport of a virtual interface, `slave` in `virtual bus.slave`,
    /// when one is named (§25.9).
    pub fn modport(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }
}

impl ConstraintDecl {
    /// The constraint's name, the last segment of its scope.
    pub fn name(&self) -> Option<&str> {
        let head = self
            .0
            .children()
            .find(|child| matches!(child.kind(), NAME | PATH_EXPR))?;
        let last = if head.kind() == PATH_EXPR {
            head.descendants()
                .filter(|inner| inner.kind() == PATH_NAME)
                .last()
                .map(|name| name.text_range())
        } else {
            Some(head.text_range())
        };
        last.map(|range| self.0.text_at(range))
    }

    /// The constraint's name in the scope of the class whose constraint is
    /// declared outside its body, `C::c` in `constraint C::c { ... }`
    /// (§18.5.1).
    pub fn qualified_name(&self) -> Option<PathExpr> {
        PathExpr::cast(self.0.child_node(PATH_EXPR)?)
    }

    /// Whether the constraint is `static` (§18.5.11).
    pub fn is_static(&self) -> bool {
        has_direct_token(&self.0, KW_static)
    }

    /// Whether the constraint is `pure` (§18.5.2).
    pub fn is_pure(&self) -> bool {
        has_direct_token(&self.0, KW_pure)
    }

    /// Whether the constraint is declared outside the class body, `extern`
    /// here (§18.5.1).
    pub fn is_extern(&self) -> bool {
        has_direct_token(&self.0, KW_extern)
    }

    /// The constraint block, when the declaration is no prototype.
    pub fn block(&self) -> Option<ConstraintBlock> {
        ConstraintBlock::cast(self.0.child_node(CONSTRAINT_BLOCK)?)
    }
}

impl ConstraintBlock {
    /// The constraints of the block.
    pub fn items(&self) -> impl Iterator<Item = ConstraintItem> + use<> {
        self.0
            .child_nodes(CONSTRAINT_ITEM)
            .map(ConstraintItem::from_syntax)
    }
}

impl ConstraintItem {
    /// The `solve ... before ...` (§18.5.10), when the constraint is one.
    pub fn solve_before(&self) -> Option<SolveBefore> {
        SolveBefore::cast(self.0.child_node(SOLVE_BEFORE)?)
    }

    /// The `if` or `foreach` constraint, when it is one. A `unique`
    /// constraint starts no node of its own: its keyword and expressions
    /// sit directly under the item.
    pub fn conditional(&self) -> Option<SyntaxNode> {
        self.0.child_node(PROPERTY_IF)
    }

    /// The constraint's expression, the first of it, with its `dist` list
    /// or its implication included.
    pub fn expression(&self) -> Option<Expr> {
        first_expr(&self.0)
    }

    /// Whether the constraint is `soft` (§18.5.14).
    pub fn is_soft(&self) -> bool {
        has_direct_token(&self.0, KW_soft)
    }

    /// Whether the constraint is `disable soft`, which discards the soft
    /// constraints on a variable (§18.5.14.2).
    pub fn is_disable_soft(&self) -> bool {
        has_direct_token(&self.0, KW_disable)
    }

    /// The variable of a `solve`, a `unique` or a `disable soft`.
    pub fn variables(&self) -> impl Iterator<Item = Lvalue> + use<> {
        self.0.child_nodes(LVALUE).map(Lvalue::from_syntax)
    }

    /// The constraint set an implication or a `foreach` holds, when it is
    /// a block.
    pub fn set(&self) -> Option<ConstraintBlock> {
        ConstraintBlock::cast(self.0.child_node(CONSTRAINT_BLOCK)?)
    }
}

impl SolveBefore {
    /// The variables on each side of `before`.
    fn sides(&self) -> (Vec<SyntaxNode>, Vec<SyntaxNode>) {
        let mut left = Vec::new();
        let mut right = Vec::new();
        let mut seen = false;
        for element in self.0.children_with_tokens() {
            if element.kind() == KW_before {
                seen = true;
            } else if let SyntaxElement::Node(node) = element {
                if node.kind() == LVALUE {
                    if seen {
                        right.push(node);
                    } else {
                        left.push(node);
                    }
                }
            }
        }
        (left, right)
    }

    /// The variables solved: those before `before`.
    pub fn solved(&self) -> Vec<SyntaxNode> {
        self.sides().0
    }

    /// The variables they are solved before.
    pub fn before(&self) -> Vec<SyntaxNode> {
        self.sides().1
    }
}

impl DistExpr {
    /// The expression the distribution constrains.
    pub fn expression(&self) -> Option<Expr> {
        first_expr(&self.0)
    }

    /// The items of the `dist` list.
    pub fn items(&self) -> impl Iterator<Item = DistItem> + use<> {
        self.0.child_nodes(DIST_ITEM).map(DistItem::from_syntax)
    }
}

impl DistItem {
    /// The value, when the item is one.
    pub fn value(&self) -> Option<Expr> {
        if self.0.child_node(VALUE_RANGE).is_some() {
            return None;
        }
        all_exprs(self.0.clone()).next()
    }

    /// The `[low : high]` range, when the item is one.
    pub fn range(&self) -> Option<ValueRange> {
        ValueRange::cast(self.0.child_node(VALUE_RANGE)?)
    }

    /// The weight of the item, when it has one.
    pub fn weight(&self) -> Option<Expr> {
        let expressions: Vec<Expr> = all_exprs(self.0.clone()).collect();
        // A range holds its bounds in a node of its own, so the weight is
        // the only expression directly inside the item.
        if self.range().is_some() {
            expressions.first().cloned()
        } else {
            expressions.get(1).cloned()
        }
    }

    /// Whether the weight is proportional, written `:/` (§18.5.4).
    pub fn is_proportional(&self) -> bool {
        has_direct_token(&self.0, SLASH)
    }
}

impl RandcaseStmt {
    /// The `expression : statement` arms of the `randcase`.
    pub fn items(&self) -> impl Iterator<Item = CaseItem> + use<> {
        self.0.child_nodes(CASE_ITEM).map(CaseItem::from_syntax)
    }
}

impl RandsequenceStmt {
    /// The production the sequence starts with, when it is named.
    pub fn root(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }

    /// The productions of the sequence.
    pub fn productions(&self) -> impl Iterator<Item = Production> + use<> {
        self.0.child_nodes(PRODUCTION).map(Production::from_syntax)
    }
}

impl Production {
    /// The type the production returns, when it declares one.
    pub fn data_type(&self) -> Option<DataType> {
        DataType::cast(self.0.child_node(DATA_TYPE)?)
    }

    /// The production's name.
    pub fn name(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }

    /// The ports the production takes.
    pub fn ports(&self) -> Option<ArgList> {
        ArgList::cast(self.0.child_node(ARG_LIST)?)
    }

    /// The production's item.
    pub fn item(&self) -> Option<ProductionItem> {
        ProductionItem::cast(self.0.child_node(PRODUCTION_ITEM)?)
    }
}

impl ProductionItem {
    /// Whether the item interleaves with others, `rand join` (§18.17).
    pub fn is_rand_join(&self) -> bool {
        has_direct_token(&self.0, KW_join)
    }

    /// The productions called by the item, the function calls among them,
    /// and the weights written after them, in order.
    pub fn expressions(&self) -> impl Iterator<Item = Expr> + use<> {
        self.0.children().filter_map(expr_of)
    }

    /// The statements of the item's `{ ... }` block.
    pub fn statements(&self) -> impl Iterator<Item = Stmt> + use<> {
        self.0.children().filter_map(Stmt::cast)
    }
}

impl SequenceDecl {
    /// The sequence's name.
    pub fn name(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }

    /// The ports of the sequence.
    pub fn ports(&self) -> Option<ArgList> {
        ArgList::cast(self.0.child_node(ARG_LIST)?)
    }

    /// The variable declarations at the start of the body.
    pub fn variables(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0.child_nodes(BLOCK_ITEM)
    }

    /// The sequence's expression, with the clocking event and the `disable
    /// iff` it may open with.
    pub fn spec(&self) -> Option<PropertySpec> {
        PropertySpec::cast(self.0.child_node(PROPERTY_SPEC)?)
    }

    /// The `: name` after `endsequence`, when there is one.
    pub fn end_label(&self) -> Option<&str> {
        last_name_text(&self.0)
    }
}

impl PropertyDecl {
    /// The property's name.
    pub fn name(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }

    /// The ports of the property.
    pub fn ports(&self) -> Option<ArgList> {
        ArgList::cast(self.0.child_node(ARG_LIST)?)
    }

    /// The variable declarations at the start of the body.
    pub fn variables(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0.child_nodes(BLOCK_ITEM)
    }

    /// The property's specification: its clocking event, its `disable iff`
    /// and its expression.
    pub fn spec(&self) -> Option<PropertySpec> {
        PropertySpec::cast(self.0.child_node(PROPERTY_SPEC)?)
    }

    /// The `: name` after `endproperty`, when there is one.
    pub fn end_label(&self) -> Option<&str> {
        last_name_text(&self.0)
    }
}

impl PropertySpec {
    /// The clocking event the specification opens with.
    pub fn clock(&self) -> Option<EventControl> {
        EventControl::cast(self.0.child_node(EVENT_CONTROL)?)
    }

    /// Whether the specification has a `disable iff`.
    pub fn has_disable(&self) -> bool {
        has_direct_token(&self.0, KW_disable)
    }

    /// The condition of the `disable iff`, when there is one.
    pub fn disable_condition(&self) -> Option<Expr> {
        self.has_disable().then(|| first_expr(&self.0)).flatten()
    }

    /// The property or sequence expression, the last expression of the
    /// specification.
    pub fn expression(&self) -> Option<Expr> {
        all_exprs(self.0.clone()).last()
    }
}

/// What an assertion asks (§16).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AssertionKind {
    /// `assert`.
    Assert,
    /// `assume`.
    Assume,
    /// `cover`.
    Cover,
    /// `restrict`.
    Restrict,
}

impl AssertionKind {
    fn of(node: &SyntaxNode) -> Self {
        if has_direct_token(node, KW_assume) {
            Self::Assume
        } else if has_direct_token(node, KW_cover) {
            Self::Cover
        } else if has_direct_token(node, KW_restrict) {
            Self::Restrict
        } else {
            Self::Assert
        }
    }

    /// The keyword of the kind.
    pub fn keyword(self) -> &'static str {
        match self {
            Self::Assert => "assert",
            Self::Assume => "assume",
            Self::Cover => "cover",
            Self::Restrict => "restrict",
        }
    }
}

impl ConcurrentAssertion {
    /// Whether the assertion is `assert`, `assume`, `cover` or `restrict`.
    pub fn kind(&self) -> AssertionKind {
        AssertionKind::of(&self.0)
    }

    /// Whether the assertion is over a sequence, `cover sequence`.
    pub fn is_sequence(&self) -> bool {
        has_direct_token(&self.0, KW_sequence)
    }

    /// The property specification in the parentheses.
    pub fn spec(&self) -> Option<PropertySpec> {
        PropertySpec::cast(self.0.child_node(PROPERTY_SPEC)?)
    }

    /// The pass and fail statements, when the assertion has an action
    /// block.
    pub fn action(&self) -> Option<ActionBlock> {
        ActionBlock::cast(self.0.child_node(ACTION_BLOCK)?)
    }

    /// The statement of a `cover` assertion, a null statement included.
    pub fn body(&self) -> Option<Stmt> {
        self.0.children().find_map(stmt_or_null)
    }
}

impl ImmediateAssertion {
    /// Whether the assertion is `assert`, `assume` or `cover`.
    pub fn kind(&self) -> AssertionKind {
        AssertionKind::of(&self.0)
    }

    /// Whether the assertion is deferred, by `#0` or by `final` (§16.4).
    pub fn is_deferred(&self) -> bool {
        self.0.child_node(DELAY_CONTROL).is_some() || self.is_final()
    }

    /// Whether the deferred assertion waits for the end of the time step,
    /// `assert final`.
    pub fn is_final(&self) -> bool {
        has_direct_token(&self.0, KW_final)
    }

    /// The expression checked.
    pub fn expression(&self) -> Option<Expr> {
        first_expr(&self.0)
    }

    /// The pass and fail statements.
    pub fn action(&self) -> Option<ActionBlock> {
        ActionBlock::cast(self.0.child_node(ACTION_BLOCK)?)
    }

    /// The statement of an immediate `cover`, including a null statement.
    pub fn body(&self) -> Option<Stmt> {
        self.0.children().find_map(stmt_or_null)
    }
}

/// A statement node, a null statement included: the `;` that stands alone
/// has no `STMT` node of its own.
fn stmt_or_null(node: SyntaxNode) -> Option<Stmt> {
    Stmt::cast(node.clone()).or_else(|| (node.kind() == NULL_STMT).then(|| Stmt::from_syntax(node)))
}

impl ActionBlock {
    /// The pass statement, when the block has one.
    pub fn pass(&self) -> Option<Stmt> {
        let mut before_else = true;
        self.0.children_with_tokens().find_map(|element| {
            if element.kind() == KW_else {
                before_else = false;
            }
            match element {
                SyntaxElement::Node(node) if before_else => stmt_or_null(node),
                _ => None,
            }
        })
    }

    /// The fail statement, after `else`.
    pub fn fail(&self) -> Option<Stmt> {
        let mut after_else = false;
        self.0.children_with_tokens().find_map(|element| {
            if element.kind() == KW_else {
                after_else = true;
            }
            match element {
                SyntaxElement::Node(node) if after_else => stmt_or_null(node),
                _ => None,
            }
        })
    }
}

impl CycleDelay {
    /// The delay's count, when it is one: `## 3`.
    pub fn count(&self) -> Option<Expr> {
        if has_direct_token(&self.0, COLON) {
            return None;
        }
        exactly_one(self.range())
    }

    /// The low and the high bound of a range, `## [1:3]`.
    pub fn range(&self) -> impl Iterator<Item = Expr> + use<> {
        all_exprs(self.0.clone())
    }

    /// Whether the range is open at its end, `## [1:$]`.
    pub fn is_open(&self) -> bool {
        has_direct_token(&self.0, DOLLAR)
    }

    /// Whether the delay has no bound, `## [*]` or `## [+]`.
    pub fn is_unbounded(&self) -> bool {
        has_direct_token(&self.0, STAR) || has_direct_token(&self.0, PLUS)
    }
}

impl SequenceRepeat {
    /// The kind of repetition: `*` (consecutive), `->` (goto), `=`
    /// (nonconsecutive) or `+` (`[+]`, one or more), or `None` when the token is not one of them.
    pub fn kind(&self) -> Option<&str> {
        direct_token_text(&self.0, &[STAR, ARROW, EQ, PLUS])
    }

    /// The count of the repetition, when it is one: `[*2]`.
    pub fn count(&self) -> Option<Expr> {
        if has_direct_token(&self.0, COLON) {
            return None;
        }
        exactly_one(self.range())
    }

    /// The low and the high bound of a range, `[*2:10]`.
    pub fn range(&self) -> impl Iterator<Item = Expr> + use<> {
        all_exprs(self.0.clone())
    }

    /// Whether the range is open at its end, `[*1:$]`.
    pub fn is_open(&self) -> bool {
        has_direct_token(&self.0, DOLLAR)
    }

    /// Whether the repetition is any number of times, `[*]`; `[+]` is
    /// one or more and reports `false` here (see `is_one_or_more`).
    pub fn is_unbounded(&self) -> bool {
        exprs(&self.0).next().is_none() && !self.is_open() && !self.is_one_or_more()
    }

    /// Whether the repetition is `[+]`, one or more times.
    pub fn is_one_or_more(&self) -> bool {
        has_direct_token(&self.0, PLUS)
    }
}

/// An action taken when a sequence matches (§16.9).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SequenceMatchItem {
    Assignment(BlockingAssign),
    Call(Call),
    /// A method called on the result of a call.
    Member(MemberExpr),
    Prefix(UnaryExpr),
    Postfix(PostfixExpr),
}

impl SequenceMatchItem {
    /// The syntax of the assignment, call or increment/decrement.
    pub fn syntax(&self) -> &SyntaxNode {
        match self {
            Self::Assignment(node) => node.syntax(),
            Self::Call(node) => node.syntax(),
            Self::Member(node) => node.syntax(),
            Self::Prefix(node) => node.syntax(),
            Self::Postfix(node) => node.syntax(),
        }
    }
}

fn sequence_match_items(node: &SyntaxNode) -> impl Iterator<Item = SequenceMatchItem> + use<> {
    node.children().skip(1).filter_map(|child| {
        Some(match child.kind() {
            BLOCKING_ASSIGN => SequenceMatchItem::Assignment(BlockingAssign::from_syntax(child)),
            CALL => SequenceMatchItem::Call(Call::from_syntax(child)),
            MEMBER_EXPR => SequenceMatchItem::Member(MemberExpr::from_syntax(child)),
            UNARY_EXPR => SequenceMatchItem::Prefix(UnaryExpr::from_syntax(child)),
            POSTFIX_EXPR => SequenceMatchItem::Postfix(PostfixExpr::from_syntax(child)),
            _ => return None,
        })
    })
}

impl FirstMatchExpr {
    /// The sequence whose first match is taken.
    pub fn sequence(&self) -> Option<Expr> {
        first_expr(&self.0)
    }

    /// The targets of assignments in the match items.
    pub fn match_items(&self) -> impl Iterator<Item = Lvalue> + use<> {
        self.sequence_match_items().filter_map(|item| match item {
            SequenceMatchItem::Assignment(assignment) => assignment.lvalue(),
            _ => None,
        })
    }

    /// All match items following the sequence.
    pub fn sequence_match_items(&self) -> impl Iterator<Item = SequenceMatchItem> + use<> {
        sequence_match_items(&self.0)
    }
}

/// The operands of a property or a sequence operator: the expressions
/// among the node's children, in order.
fn operands(node: &SyntaxNode) -> Vec<Expr> {
    node.children().filter_map(expr_of).collect()
}

impl PropertyExpr {
    /// The operator's spelling, including compound implications such as `|=>`.
    pub fn operator(&self) -> Option<&str> {
        let mut tokens = self
            .0
            .children_with_tokens()
            .filter_map(SyntaxElement::into_token)
            .filter(|token| !token.is_trivia());
        let first = tokens.next()?;
        match first.kind() {
            PIPE => match tokens.next()?.kind() {
                ARROW => Some("|->"),
                EQ_GT => Some("|=>"),
                _ => None,
            },
            PIPE_EQ if tokens.next()?.kind() == GT => Some("|=>"),
            HASH => match tokens.next()?.kind() {
                DASH => Some("#-#"),
                EQ => Some("#=#"),
                _ => None,
            },
            kind if kind.is_keyword() => Some(self.0.text_at(first.text_range())),
            _ => None,
        }
    }

    /// Whether the operator is a prefix one, `not`, `always` or an abort.
    pub fn is_prefix(&self) -> bool {
        self.operator().is_some_and(|operator| {
            !matches!(
                operator,
                "|->"
                    | "|=>"
                    | "#-#"
                    | "#=#"
                    | "iff"
                    | "implies"
                    | "until"
                    | "s_until"
                    | "until_with"
                    | "s_until_with"
            )
        })
    }

    /// The operand or the operands of the operator.
    pub fn operands(&self) -> Vec<Expr> {
        operands(&self.0)
    }
}

impl SequenceExpr {
    /// The operator: `and`, `or`, `throughout`, `within`, `intersect`, or
    /// `##` (its cycle delay is [`Self::cycle_delay`]); `None` for an
    /// operand alone, with or without a repetition.
    pub fn operator(&self) -> Option<&str> {
        self.0
            .children_with_tokens()
            .filter_map(SyntaxElement::into_token)
            .find(|token| token.kind().is_keyword())
            .map(|token| match token.kind() {
                KW_and => "and",
                KW_or => "or",
                KW_throughout => "throughout",
                KW_within => "within",
                KW_intersect => "intersect",
                _ => "##",
            })
            // The `##` lives in the cycle delay node, not among the tokens.
            .or_else(|| self.0.child_node(CYCLE_DELAY).map(|_| "##"))
    }

    /// The repetition that follows the operand, `a[*2]`, when there is one.
    pub fn repetition(&self) -> Option<SequenceRepeat> {
        SequenceRepeat::cast(self.0.child_node(SEQUENCE_REPEAT)?)
    }

    /// The clocking event before the sequence, when there is one.
    pub fn clock(&self) -> Option<EventControl> {
        EventControl::cast(self.0.child_node(EVENT_CONTROL)?)
    }

    /// The cycle delay that joins the operands or precedes the sequence.
    pub fn cycle_delay(&self) -> Option<CycleDelay> {
        CycleDelay::cast(self.0.child_node(CYCLE_DELAY)?)
    }

    /// The operands of the sequence operator. Use [`Self::cycle_delay`]
    /// to read its delay.
    pub fn operands(&self) -> Vec<Expr> {
        self.0
            .children()
            .filter(|node| node.kind() != CYCLE_DELAY)
            .filter_map(expr_of)
            .collect()
    }
}

impl PropertyIf {
    /// The condition.
    pub fn condition(&self) -> Option<Expr> {
        first_expr(&self.0)
    }

    /// What the `if` holds, and what the `else` holds, as its expression
    /// nodes or its constraints; the condition, which comes first, is left
    /// out.
    pub fn branches(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0
            .children()
            .filter(|node| {
                matches!(node.kind(), CONSTRAINT_ITEM) || expr_kind(node.clone()).is_some()
            })
            .skip(1)
    }
}

impl PropertyCase {
    /// The selector.
    pub fn selector(&self) -> Option<Expr> {
        first_expr(&self.0)
    }

    /// The `expression : expr ;` arms, the `default` among them.
    pub fn items(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0
            .children()
            .filter(|node| matches!(node.kind(), CASE_ITEM | CASE_DEFAULT))
    }
}

impl DefaultDisableDecl {
    /// The expression that disables the module's assertions by default.
    pub fn condition(&self) -> Option<Expr> {
        first_expr(&self.0)
    }
}

impl ClockingDecl {
    /// The optional identifier immediately after `clocking` (IEEE 1800 A.6.11).
    pub fn name(&self) -> Option<&str> {
        let mut header = self.0.children_with_tokens().filter(|e| !e.is_trivia());
        header.find(|e| e.kind() == KW_clocking)?;
        let name = header
            .next()?
            .into_node()
            .filter(|node| node.kind() == NAME)?;
        Some(self.0.text_at(name.first_token()?.text_range()))
    }

    /// Whether the block is the default one (§14.11).
    pub fn is_default(&self) -> bool {
        has_direct_token(&self.0, KW_default)
    }

    /// Whether this is `default clocking name;`, which selects a declared
    /// block (§14.11).
    pub fn is_default_reference(&self) -> bool {
        self.0
            .children_with_tokens()
            .filter(|element| !element.is_trivia() && element.kind() != ATTRIBUTE)
            .map(|element| element.kind())
            .eq([KW_default, KW_clocking, NAME, SEMI])
    }

    /// Whether the block is the global one (§14.12).
    pub fn is_global(&self) -> bool {
        has_direct_token(&self.0, KW_global)
    }

    /// The clocking event.
    pub fn event(&self) -> Option<EventControl> {
        EventControl::cast(self.0.child_node(EVENT_CONTROL)?)
    }

    /// The items of the block.
    pub fn items(&self) -> impl Iterator<Item = ClockingItem> + use<> {
        self.0
            .child_nodes(CLOCKING_ITEM)
            .map(ClockingItem::from_syntax)
    }

    /// The `: name` after `endclocking`, when there is one.
    pub fn end_label(&self) -> Option<&str> {
        last_name_text(&self.0)
    }
}

impl ClockingItem {
    /// Whether the item sets the default skews.
    pub fn is_default(&self) -> bool {
        has_direct_token(&self.0, KW_default)
    }

    /// The direction: `input`, `output` or `inout`.
    pub fn direction(&self) -> Option<&str> {
        port_direction(&self.0)
    }

    /// The output direction's skew when the item gives two, `input #1
    /// output #2`.
    pub fn is_input_output(&self) -> bool {
        has_direct_token(&self.0, KW_output) && has_direct_token(&self.0, KW_input)
    }

    /// The skews of the item, in order.
    pub fn skews(&self) -> impl Iterator<Item = ClockingSkew> + use<> {
        self.0
            .child_nodes(CLOCKING_SKEW)
            .map(ClockingSkew::from_syntax)
    }

    /// The skew written after `input` or `inout`: in `input #1 output #2`
    /// the one before `output`.
    pub fn input_skew(&self) -> Option<ClockingSkew> {
        self.skew_of(false)
    }

    /// The skew written after `output`.
    pub fn output_skew(&self) -> Option<ClockingSkew> {
        self.skew_of(true)
    }

    /// The first skew that stands after the `output` keyword, or the first
    /// that does not. A skew belongs to the keyword it follows, so that the
    /// one skew of `input output #2` is the output's.
    fn skew_of(&self, after_output: bool) -> Option<ClockingSkew> {
        let output = direct_tokens(&self.0)
            .find(|token| token.kind() == KW_output)
            .map(|token| token.text_range().start);
        self.skews()
            .find(|skew| output.is_some_and(|at| skew.0.text_range().start > at) == after_output)
    }

    /// The signals of the item with their default values.
    pub fn signals(&self) -> impl Iterator<Item = DeclItem> + use<> {
        self.0.child_nodes(DECL_ITEM).map(DeclItem::from_syntax)
    }

    /// The assertion the item holds, when it is one.
    pub fn assertion(&self) -> Option<ConcurrentAssertion> {
        ConcurrentAssertion::cast(self.0.child_node(CONCURRENT_ASSERTION)?)
    }
}

impl ClockingSkew {
    /// The edge of the skew: `posedge`, `negedge` or `edge`.
    pub fn edge(&self) -> Option<&str> {
        direct_token_text(&self.0, &[KW_posedge, KW_negedge, KW_edge])
    }

    /// The delay of the skew: `#10ns`, `#1step`.
    pub fn delay(&self) -> Option<DelayControl> {
        DelayControl::cast(self.0.child_node(DELAY_CONTROL)?)
    }
}

impl ClockingBlock {
    /// The clocking block the statement runs in.
    pub fn name(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }

    /// The statements of the block.
    pub fn statements(&self) -> impl Iterator<Item = Stmt> + use<> {
        self.0.children().filter_map(Stmt::cast)
    }
}

impl CovergroupDecl {
    /// The covergroup's name.
    pub fn name(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }

    /// The ports of a covergroup instantiated with arguments (§19.4).
    pub fn ports(&self) -> Option<ArgList> {
        ArgList::cast(self.0.child_node(ARG_LIST)?)
    }

    /// The clocking event, when the covergroup samples on one.
    pub fn event(&self) -> Option<EventControl> {
        EventControl::cast(self.0.child_node(EVENT_CONTROL)?)
    }

    /// Whether the covergroup samples through a function, `with function
    /// sample` (§19.7.1).
    pub fn samples_with_function(&self) -> bool {
        has_direct_token(&self.0, KW_function)
    }

    /// The coverpoints of the covergroup.
    pub fn coverpoints(&self) -> impl Iterator<Item = CoverpointDecl> + use<> {
        self.0
            .child_nodes(COVERPOINT_DECL)
            .map(CoverpointDecl::from_syntax)
    }

    /// The crosses of the covergroup.
    pub fn crosses(&self) -> impl Iterator<Item = CrossDecl> + use<> {
        self.0.child_nodes(CROSS_DECL).map(CrossDecl::from_syntax)
    }

    /// The coverage options of the covergroup.
    pub fn options(&self) -> impl Iterator<Item = CoverageOption> + use<> {
        self.0
            .child_nodes(COVERAGE_OPTION)
            .map(CoverageOption::from_syntax)
    }

    /// The `: name` after `endgroup`, when there is one.
    pub fn end_label(&self) -> Option<&str> {
        last_name_text(&self.0)
    }
}

impl CoverpointDecl {
    /// The coverpoint's label, when it has one.
    pub fn label(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }

    /// The type written before the coverpoint's label, if present.
    pub fn data_type(&self) -> Option<DataType> {
        DataType::cast(self.0.child_node(DATA_TYPE)?)
    }

    /// The expression sampled.
    pub fn expression(&self) -> Option<Expr> {
        first_expr(&self.0)
    }

    /// The condition of the `iff`, when there is one.
    pub fn condition(&self) -> Option<Expr> {
        has_direct_token(&self.0, KW_iff)
            .then(|| exprs(&self.0))
            .and_then(|mut expressions| expressions.nth(1))
            .and_then(expr_of)
    }

    /// The bins of the coverpoint.
    pub fn bins(&self) -> impl Iterator<Item = BinsDecl> + use<> {
        self.0.child_nodes(BINS_DECL).map(BinsDecl::from_syntax)
    }
}

impl CrossDecl {
    /// The cross's label, when it has one.
    pub fn label(&self) -> Option<&str> {
        has_direct_token(&self.0, COLON)
            .then(|| self.0.child_text(NAME))
            .flatten()
    }

    /// The coverpoints crossed.
    pub fn identifiers(&self) -> Vec<&str> {
        self.0
            .child_nodes(NAME)
            .skip(usize::from(self.label().is_some()))
            .map(|name| self.0.text_at(name.text_range()))
            .collect()
    }

    /// The condition of the `iff`, when there is one.
    pub fn condition(&self) -> Option<Expr> {
        has_direct_token(&self.0, KW_iff)
            .then(|| exprs(&self.0))
            .and_then(|mut expressions| expressions.next())
            .and_then(expr_of)
    }

    /// The bins of the cross.
    pub fn bins(&self) -> impl Iterator<Item = BinsDecl> + use<> {
        self.0.child_nodes(BINS_DECL).map(BinsDecl::from_syntax)
    }
}

impl BinsDecl {
    /// The keyword: `bins`, `ignore_bins` or `illegal_bins`.
    pub fn keyword(&self) -> Option<&str> {
        direct_token_text(&self.0, &[KW_bins, KW_ignore_bins, KW_illegal_bins])
    }

    /// Whether the bins match a wildcard pattern (§19.5.1).
    pub fn is_wildcard(&self) -> bool {
        has_direct_token(&self.0, KW_wildcard)
    }

    /// The bins' name.
    pub fn name(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }

    /// Whether the bins are an array, `bins b[]` (§19.5.1).
    pub fn is_array(&self) -> bool {
        self.0
            .children_with_tokens()
            .filter(|element| !element.is_trivia())
            .take_while(|element| element.kind() != EQ)
            .any(|element| element.kind() == LBRACKET)
    }

    /// Whether the bins are the default ones, `bins others = default`.
    pub fn is_default(&self) -> bool {
        has_direct_token(&self.0, KW_default)
    }

    /// The values, ranges and transitions the bins select, when they are
    /// not the default.
    pub fn values(&self) -> impl Iterator<Item = Expr> + use<> {
        all_exprs(self.0.clone())
    }
}

impl CoverageOption {
    /// Whether the option is a `type_option`.
    pub fn is_type_option(&self) -> bool {
        self.0.first_token_text() == Some("type_option")
    }

    /// The option's name, `name` in `option.name`.
    pub fn name(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }

    /// The option's value.
    pub fn value(&self) -> Option<Expr> {
        first_expr(&self.0)
    }
}

impl DpiImportDecl {
    /// The C name the imported function or task is given, when one is.
    pub fn c_name(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }

    /// Whether the import is `pure`.
    pub fn is_pure(&self) -> bool {
        has_direct_token(&self.0, KW_pure)
    }

    /// Whether the import or export is `context`.
    pub fn is_context(&self) -> bool {
        has_direct_token(&self.0, KW_context)
    }

    /// The imported function or task, a prototype.
    pub fn method(&self) -> Option<MethodBody> {
        self.0
            .child_node(CLASS_METHOD)
            .and_then(|method| ClassMethod::from_syntax(method).body())
            .or_else(|| {
                let function = self.0.child_node(FUNCTION_DECL)?;
                Some(MethodBody::Function(FunctionDecl::from_syntax(function)))
            })
            .or_else(|| {
                let task = self.0.child_node(TASK_DECL)?;
                Some(MethodBody::Task(TaskDecl::from_syntax(task)))
            })
    }
}

impl DpiExportDecl {
    /// The C name the exported function or task is given, when one is.
    pub fn c_name(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }

    /// Whether the export is `context`.
    pub fn is_context(&self) -> bool {
        has_direct_token(&self.0, KW_context)
    }

    /// The exported function or task.
    pub fn method(&self) -> Option<MethodBody> {
        self.0
            .child_node(CLASS_METHOD)
            .and_then(|method| ClassMethod::from_syntax(method).body())
    }
}

impl CheckerDecl {
    /// The checker's name.
    pub fn name(&self) -> Option<&str> {
        self.0.child_text(NAME)
    }

    /// The ports of the checker, `ArgList::ports` giving each as a `TfPort`
    /// with its direction and its default (§17.2).
    pub fn ports(&self) -> Option<ArgList> {
        ArgList::cast(self.0.child_node(ARG_LIST)?)
    }

    /// The items of the body.
    pub fn items(&self) -> impl Iterator<Item = CheckerItem> + use<> {
        self.0
            .child_nodes(CHECKER_ITEM)
            .map(CheckerItem::from_syntax)
    }

    /// The `: name` after `endchecker`, when there is one.
    pub fn end_label(&self) -> Option<&str> {
        last_name_text(&self.0)
    }
}

/// A checker body or generate item (§A.1.8).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CheckerItemKind {
    /// A data declaration, a random variable included.
    Data(VarDecl),
    /// A `typedef`, a `data_declaration` alternative (§A.2.1.1).
    Typedef(TypedefDecl),
    /// A package import, a `data_declaration` alternative.
    Import(ImportDecl),
    /// A `nettype` declaration, a `data_declaration` alternative.
    Nettype(SyntaxNode),
    /// A function.
    Function(FunctionDecl),
    /// A checker declared in the checker.
    Checker(CheckerDecl),
    /// A property declaration.
    Property(PropertyDecl),
    /// A sequence declaration.
    Sequence(SequenceDecl),
    /// A `let` declaration.
    Let(SyntaxNode),
    /// A covergroup.
    Covergroup(CovergroupDecl),
    /// A `genvar` declaration.
    Genvar(SyntaxNode),
    /// A clocking block, `default clocking` or `global clocking`.
    Clocking(ClockingDecl),
    /// `default disable iff expression_or_dist ;` (§16.15).
    DefaultDisable(DefaultDisableDecl),
    /// A concurrent assertion, or a deferred immediate assertion (§16.4),
    /// that stands in the body.
    Assertion(SyntaxNode),
    /// An `initial`, `always` or `final` process.
    Process(SyntaxNode),
    /// A continuous assignment.
    Assign(ContAssign),
    /// A checker instance, an alternative of a concurrent assertion item.
    Instantiation(Instantiation),
    /// An empty checker item.
    Empty,
    /// A generate construct that stands in the body: an `if`, a `case`, a
    /// `for` or a region.
    Generate(SyntaxNode),
    /// An elaboration system task: `$fatal`, `$error`, `$warning` or `$info`
    /// (§20.2).
    Task(TaskEnable),
    /// The parser could not read this item.
    Error(SyntaxNode),
}

impl CheckerItem {
    /// What the item declares.
    pub fn kind(&self) -> CheckerItemKind {
        let Some(inner) = self.0.child_after_attributes() else {
            return if has_direct_token(&self.0, SEMI) {
                CheckerItemKind::Empty
            } else {
                CheckerItemKind::Error(self.0.clone())
            };
        };
        match inner.kind() {
            VAR_DECL => CheckerItemKind::Data(VarDecl::from_syntax(inner)),
            TYPEDEF_DECL => CheckerItemKind::Typedef(TypedefDecl::from_syntax(inner)),
            IMPORT_DECL => CheckerItemKind::Import(ImportDecl::from_syntax(inner)),
            NETTYPE_DECL => CheckerItemKind::Nettype(inner),
            FUNCTION_DECL => CheckerItemKind::Function(FunctionDecl::from_syntax(inner)),
            CHECKER_DECL => CheckerItemKind::Checker(CheckerDecl::from_syntax(inner)),
            PROPERTY_DECL => CheckerItemKind::Property(PropertyDecl::from_syntax(inner)),
            SEQUENCE_DECL => CheckerItemKind::Sequence(SequenceDecl::from_syntax(inner)),
            LET_DECL => CheckerItemKind::Let(inner),
            COVERGROUP_DECL => CheckerItemKind::Covergroup(CovergroupDecl::from_syntax(inner)),
            GENVAR_DECL => CheckerItemKind::Genvar(inner),
            CLOCKING_DECL => CheckerItemKind::Clocking(ClockingDecl::from_syntax(inner)),
            DEFAULT_DISABLE_DECL => {
                CheckerItemKind::DefaultDisable(DefaultDisableDecl::from_syntax(inner))
            }
            CONCURRENT_ASSERTION | IMMEDIATE_ASSERTION => CheckerItemKind::Assertion(inner),
            INITIAL | ALWAYS | FINAL => CheckerItemKind::Process(inner),
            CONT_ASSIGN => CheckerItemKind::Assign(ContAssign::from_syntax(inner)),
            INSTANTIATION => CheckerItemKind::Instantiation(Instantiation::from_syntax(inner)),
            GENERATE_IF | GENERATE_CASE | GENERATE_FOR | GENERATE_REGION => {
                CheckerItemKind::Generate(inner)
            }
            TASK_ENABLE => CheckerItemKind::Task(TaskEnable::from_syntax(inner)),
            _ => CheckerItemKind::Error(inner),
        }
    }
}
