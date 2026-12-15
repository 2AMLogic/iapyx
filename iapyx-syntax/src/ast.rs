//! The typed view over the syntax tree.
//!
//! Every type here is a thin wrapper that casts a [`SyntaxNode`] of one
//! kind and gives its parts by their roles. The cast is checked: a node of
//! another kind is `None`, never a misread. The tree stays lossless and
//! untyped underneath, so the SystemVerilog grammar adds node kinds and
//! wrappers without changing these.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use crate::syntax::{SyntaxNode, SyntaxToken};
use crate::syntax_kind::SyntaxKind::{self, *};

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
    /// One end of a path: a name with an optional select.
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

/// An expression of the tree: a node, or a string literal, which is a
/// token.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Expr {
    Node(ExprKind),
    Str(SyntaxToken),
}

impl Expr {
    /// The expression's text.
    pub fn text(&self) -> &str {
        match self {
            Expr::Node(kind) => kind.syntax().text(),
            Expr::Str(token) => token.text(),
        }
    }

    /// The expression's node, when it is one.
    pub fn node(&self) -> Option<&SyntaxNode> {
        match self {
            Expr::Node(kind) => Some(kind.syntax()),
            Expr::Str(_) => None,
        }
    }

    /// The string literal's token, when the expression is one.
    pub fn string(&self) -> Option<&SyntaxToken> {
        match self {
            Expr::Str(token) => Some(token),
            Expr::Node(_) => None,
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
    Paren(ParenExpr),
    MinTypMax(MinTypMax),
    Macro(MacroItem),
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
            ExprKind::Paren(node) => node.syntax(),
            ExprKind::MinTypMax(node) => node.syntax(),
            ExprKind::Macro(node) => node.syntax(),
        }
    }
}

/// Casts an expression node by the kind of its node. A plain `EXPR` node
/// stands for the expression it wraps.
pub fn expr_of(node: SyntaxNode) -> Option<Expr> {
    if node.kind() == EXPR {
        return match node
            .children_with_tokens()
            .find(|element| !element.is_trivia())?
        {
            crate::syntax::SyntaxElement::Node(inner) => expr_of(inner),
            crate::syntax::SyntaxElement::Token(token) => {
                (token.kind() == STRING).then_some(Expr::Str(token))
            }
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
        PAREN_EXPR => ExprKind::Paren(ParenExpr::from_syntax(node)),
        MIN_TYP_MAX => ExprKind::MinTypMax(MinTypMax::from_syntax(node)),
        MACRO_ITEM => ExprKind::Macro(MacroItem::from_syntax(node)),
        _ => return None,
    })
}

/// The expression nodes that are the direct children of a node.
pub fn exprs(node: &SyntaxNode) -> impl Iterator<Item = SyntaxNode> + use<> {
    node.children()
        .filter(|child| child.kind() == EXPR || expr_kind(child.clone()).is_some())
}

/// The first expression among a node's direct children, a string
/// literal included.
pub fn first_expr(node: &SyntaxNode) -> Option<Expr> {
    node.children_with_tokens()
        .find_map(|element| match element {
            crate::syntax::SyntaxElement::Node(node) => expr_of(node),
            crate::syntax::SyntaxElement::Token(token) => {
                (token.kind() == STRING).then_some(Expr::Str(token))
            }
        })
}

/// Every expression among a node's direct children, string literals
/// included.
pub fn all_exprs(node: SyntaxNode) -> impl Iterator<Item = Expr> + use<> {
    node.children_with_tokens()
        .filter_map(|element| match element {
            crate::syntax::SyntaxElement::Node(node) => expr_of(node),
            crate::syntax::SyntaxElement::Token(token) => {
                (token.kind() == STRING).then_some(Expr::Str(token))
            }
        })
}

/// The first token of a node, as text.
fn first_text(node: &SyntaxNode) -> Option<&str> {
    node.first_token_text()
}

/// The name a `NAME` node spells.
fn name_of(node: &SyntaxNode) -> Option<&str> {
    node.child_text(NAME)
}

/// A description of a source file: a module, a primitive or a
/// configuration.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Description {
    Module(ModuleDecl),
    Udp(UdpDecl),
    Config(ConfigDecl),
}

impl Description {
    pub fn syntax(&self) -> &SyntaxNode {
        match self {
            Description::Module(module) => module.syntax(),
            Description::Udp(udp) => udp.syntax(),
            Description::Config(config) => config.syntax(),
        }
    }

    /// The description's name.
    pub fn name(&self) -> Option<&str> {
        match self {
            Description::Module(module) => module.name(),
            Description::Udp(udp) => udp.name(),
            Description::Config(config) => config.name(),
        }
    }
}

/// An item of a module body or of a generate region (§A.1.4, §A.4.2).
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
    Process(SyntaxNode),
    Function(FunctionDecl),
    Task(TaskDecl),
    Generate(GenerateRegion),
    Specify(SpecifyBlock),
    Macro(MacroItem),
    /// The parser could not read this item.
    Error(SyntaxNode),
}

impl Item {
    fn from_node(node: SyntaxNode) -> Item {
        // An item's attributes come first; the item is what follows them.
        let Some(inner) = node.children().find(|child| child.kind() != ATTRIBUTE) else {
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
            ALWAYS | INITIAL => Item::Process(inner),
            FUNCTION_DECL => Item::Function(FunctionDecl::from_syntax(inner)),
            TASK_DECL => Item::Task(TaskDecl::from_syntax(inner)),
            GENERATE_REGION => Item::Generate(GenerateRegion::from_syntax(inner)),
            SPECIFY_BLOCK => Item::Specify(SpecifyBlock::from_syntax(inner)),
            MACRO_ITEM => Item::Macro(MacroItem::from_syntax(inner)),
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
            Item::Error(_) => ERROR,
        }
    }
}

/// A statement, by what it does (§A.6.1).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StmtKind {
    Null,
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
    Disable(DisableStmt),
    Trigger(EventTrigger),
    ProcdAssign(ProcdAssign),
    Blocking(BlockingAssign),
    Nonblocking(NonblockingAssign),
    Task(TaskEnable),
    Macro(MacroItem),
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
        let kind = match children.next() {
            None => StmtKind::Null,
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
                DISABLE_STMT => StmtKind::Disable(DisableStmt::from_syntax(child)),
                EVENT_TRIGGER => StmtKind::Trigger(EventTrigger::from_syntax(child)),
                PROCD_ASSIGN => StmtKind::ProcdAssign(ProcdAssign::from_syntax(child)),
                BLOCKING_ASSIGN => StmtKind::Blocking(BlockingAssign::from_syntax(child)),
                NONBLOCKING_ASSIGN => StmtKind::Nonblocking(NonblockingAssign::from_syntax(child)),
                TASK_ENABLE => StmtKind::Task(TaskEnable::from_syntax(child)),
                MACRO_ITEM => StmtKind::Macro(MacroItem::from_syntax(child)),
                DELAY_CONTROL => StmtKind::Delay(
                    DelayControl::from_syntax(child),
                    children.next().and_then(Stmt::cast).map(Box::new),
                ),
                EVENT_CONTROL => StmtKind::Event(
                    EventControl::from_syntax(child),
                    children.next().and_then(Stmt::cast).map(Box::new),
                ),
                _ => StmtKind::Null,
            },
        };
        Self { node, kind }
    }
}

impl Stmt {
    /// What the statement does.
    pub fn kind(&self) -> &StmtKind {
        &self.kind
    }
}

/// A generate construct: a conditional, a case, a loop or a block.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum GenerateKind {
    If(GenerateIf),
    Case(GenerateCase),
    For(GenerateFor),
    Block(GenerateBlock),
    Item(Item),
}

impl GenerateItem {
    /// What the item is.
    pub fn kind(&self) -> GenerateKind {
        let Some(inner) = self.0.children().find(|child| child.kind() != ATTRIBUTE) else {
            return GenerateKind::Item(Item::Error(self.0.clone()));
        };
        match inner.kind() {
            GENERATE_IF => GenerateKind::If(GenerateIf::from_syntax(inner)),
            GENERATE_CASE => GenerateKind::Case(GenerateCase::from_syntax(inner)),
            GENERATE_FOR => GenerateKind::For(GenerateFor::from_syntax(inner)),
            GENERATE_BLOCK => GenerateKind::Block(GenerateBlock::from_syntax(inner)),
            MODULE_ITEM => GenerateKind::Item(Item::from_node(inner)),
            _ => GenerateKind::Item(Item::Error(self.0.clone())),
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
        let Some(inner) = self.0.children().find(|child| child.kind() != ATTRIBUTE) else {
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
}

impl SourceFile {
    /// The descriptions of the file, in order.
    pub fn descriptions(&self) -> impl Iterator<Item = Description> + use<> {
        self.0.children().filter_map(|node| match node.kind() {
            MODULE_DECL => Some(Description::Module(ModuleDecl::from_syntax(node))),
            UDP_DECL => Some(Description::Udp(UdpDecl::from_syntax(node))),
            CONFIG_DECL => Some(Description::Config(ConfigDecl::from_syntax(node))),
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
        self.0.descendant_text(NAME)
    }

    /// The keyword that opens the declaration: `module` or `macromodule`.
    pub fn keyword(&self) -> Option<&str> {
        self.0.first_token_text()
    }

    /// The items of the body.
    pub fn items(&self) -> impl Iterator<Item = Item> + use<> {
        self.0.child_nodes(MODULE_ITEM).map(Item::from_node)
    }
}

impl ModuleHeader {
    /// The module's name.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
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
    /// The ports of the list: names and declarations.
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
    /// The direction: `input`, `output` or `inout`.
    pub fn direction(&self) -> Option<&str> {
        first_text(&self.0)
    }

    /// The net type or `reg`, when the declaration names one.
    pub fn net_type(&self) -> Option<&str> {
        self.0.child_text(NET_TYPE)
    }

    /// The `[msb:lsb]` before the names.
    pub fn range(&self) -> Option<SyntaxNode> {
        self.0.child_node(DIMENSION)
    }

    /// Whether the port is `signed`.
    pub fn is_signed(&self) -> bool {
        self.0.child_node(SIGNING).is_some()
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
    /// The keyword that opens the declaration, when it has one.
    pub fn keyword(&self) -> Option<&str> {
        self.0
            .first_token()
            .filter(|token| matches!(token.kind(), KW_parameter | KW_localparam))
            .map(|token| self.0.text_at(token.text_range()))
    }

    /// The parameter type: `integer`, `real`, `time` or `realtime`.
    pub fn param_type(&self) -> Option<&str> {
        self.0
            .descendant_tokens()
            .take_while(|token| token.kind() != EQ)
            .find(|token| matches!(token.kind(), KW_integer | KW_real | KW_time | KW_realtime))
            .map(|token| token.kind().name())
    }

    /// The `[msb:lsb]` before the names.
    pub fn range(&self) -> Option<SyntaxNode> {
        self.0.child_node(DIMENSION)
    }

    /// Whether the parameter is `signed`.
    pub fn is_signed(&self) -> bool {
        self.0.child_node(SIGNING).is_some()
    }

    /// The assignments of the declaration, a header's `#( ... )` list
    /// included.
    pub fn assignments(&self) -> impl Iterator<Item = ParamAssign> + use<> {
        self.0.descendants().filter_map(ParamAssign::cast)
    }
}

impl ParamAssign {
    /// The parameter's name.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The value assigned.
    pub fn value(&self) -> Option<SyntaxNode> {
        exprs(&self.0).next()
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
        self.0.child_node(SIGNING).is_some()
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
        self.0.child_node(SIGNING).is_some()
    }

    /// The `[msb:lsb]` before the names.
    pub fn range(&self) -> Option<SyntaxNode> {
        self.0.child_node(DIMENSION)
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

    /// The `#( ... )` parameter overrides, when there are any.
    pub fn params(&self) -> Option<SyntaxNode> {
        self.0.child_node(PARAM_VALUE_ASSIGNMENT)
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
    /// Whether the connection is named, `.name(expr)`.
    pub fn is_named(&self) -> bool {
        self.0
            .first_token()
            .is_some_and(|token| token.kind() == DOT)
    }

    /// Whether the connection is empty.
    pub fn is_empty(&self) -> bool {
        self.0.first_token().is_none()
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

impl FunctionDecl {
    /// The function's name.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// Whether the function is `automatic`.
    pub fn is_automatic(&self) -> bool {
        self.0
            .descendant_tokens()
            .any(|token| token.kind() == KW_automatic)
    }

    /// The ports declared in the header or in the body.
    pub fn ports(&self) -> impl Iterator<Item = TfPort> + use<> {
        self.0.descendants().filter_map(TfPort::cast)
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
        self.0
            .descendant_tokens()
            .any(|token| token.kind() == KW_automatic)
    }

    /// The ports declared in the header or in the body.
    pub fn ports(&self) -> impl Iterator<Item = TfPort> + use<> {
        self.0.descendants().filter_map(TfPort::cast)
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
    /// The direction: `input`, `output`, `inout` or none.
    pub fn direction(&self) -> Option<&str> {
        self.0.first_token().and_then(|_| {
            self.0
                .descendant_tokens()
                .find(|token| matches!(token.kind(), KW_input | KW_output | KW_inout))
                .map(|token| token.kind().name())
        })
    }

    /// Whether the port is a `reg`.
    pub fn is_reg(&self) -> bool {
        self.0
            .descendant_tokens()
            .any(|token| token.kind() == KW_reg)
    }

    /// The port's name.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }
}

impl GenerateRegion {
    /// The items of the region.
    pub fn items(&self) -> impl Iterator<Item = GenerateItem> + use<> {
        self.0
            .child_nodes(GENERATE_ITEM)
            .filter_map(GenerateItem::cast)
    }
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

    /// The items of the block.
    pub fn items(&self) -> impl Iterator<Item = GenerateItem> + use<> {
        self.0
            .child_nodes(GENERATE_ITEM)
            .filter_map(GenerateItem::cast)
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
    /// The condition of a state-dependent path, when it has one.
    pub fn condition(&self) -> Option<SyntaxNode> {
        self.0
            .child_node(SDP_CONDITION)
            .filter(|node| node.child_node(EXPR).is_some())
    }

    /// Whether the path is the `ifnone` path.
    pub fn is_ifnone(&self) -> bool {
        self.0.child_node(SDP_CONDITION).is_some_and(|condition| {
            condition
                .first_token()
                .is_some_and(|token| token.kind() == KW_ifnone)
        })
    }

    /// The path description: its ends, its edge and its data source.
    pub fn path(&self) -> Option<PathDesc> {
        PathDesc::cast(self.0.child_node(PATH_DESC)?)
    }

    /// The delay value.
    pub fn delay(&self) -> Option<SyntaxNode> {
        self.0.child_node(PATH_DELAY_VALUE)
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

    /// The data source of an edge-sensitive path, when it has one.
    pub fn data_source(&self) -> Option<SyntaxNode> {
        exprs(&self.0).next()
    }

    /// The polarity operator before the data source, `+` or `-`, when
    /// the path has a data source and the operator: the `+:` or `-:` token
    /// without its colon.
    pub fn data_source_polarity(&self) -> Option<&str> {
        self.0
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

impl TimingCheck {
    /// The name of the system task.
    pub fn name(&self) -> Option<&str> {
        first_text(&self.0)
    }

    /// The arguments of the check.
    pub fn args(&self) -> impl Iterator<Item = Expr> + use<> {
        self.0
            .descendants()
            .find(|node| node.kind() == ARG_LIST)
            .into_iter()
            .flat_map(all_exprs)
    }
}

impl UdpDecl {
    /// The primitive's name.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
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
    /// The configuration's name, when it has one.
    pub fn name(&self) -> Option<&str> {
        name_of(&self.0)
    }

    /// The clauses of the configuration.
    pub fn clauses(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        self.0
            .children()
            .filter(|node| matches!(node.kind(), CONFIG_DESIGN | CONFIG_INSTANCE | CONFIG_CELL))
    }
}

impl BinaryExpr {
    /// The left operand.
    pub fn lhs(&self) -> Option<SyntaxNode> {
        self.0.children().next()
    }

    /// The operator.
    pub fn op_token(&self) -> Option<SyntaxToken> {
        self.0
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .find(|token| !token.is_trivia())
    }

    /// The operator's text.
    pub fn op(&self) -> Option<&str> {
        self.op_token()
            .map(|token| self.0.text_at(token.text_range()))
    }

    /// The right operand.
    pub fn rhs(&self) -> Option<SyntaxNode> {
        self.0.children().nth(1)
    }
}

impl UnaryExpr {
    /// The operator.
    pub fn op(&self) -> Option<&str> {
        first_text(&self.0)
    }

    /// The operand.
    pub fn operand(&self) -> Option<SyntaxNode> {
        self.0.children().next()
    }
}

impl ConditionalExpr {
    /// The condition.
    pub fn condition(&self) -> Option<SyntaxNode> {
        self.0.children().next()
    }

    /// The then value.
    pub fn then_expr(&self) -> Option<SyntaxNode> {
        self.0.children().nth(1)
    }

    /// The else value.
    pub fn else_expr(&self) -> Option<SyntaxNode> {
        self.0.children().nth(2)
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

impl ArgList {
    /// The arguments of the list, empty ones included.
    pub fn args(&self) -> impl Iterator<Item = Arg> + use<> {
        self.0.child_nodes(ARG).filter_map(Arg::cast)
    }

    /// The expressions of the arguments that are not empty.
    pub fn exprs(&self) -> impl Iterator<Item = Expr> + use<> {
        self.0.child_nodes(ARG).flat_map(all_exprs)
    }
}

impl Arg {
    /// The argument's expression, `None` for an empty argument.
    pub fn expr(&self) -> Option<Expr> {
        first_expr(&self.0)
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
}

impl Delay {
    /// The values of the delay: one, two or three, each possibly a
    /// `min:typ:max`.
    pub fn values(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        exprs(&self.0)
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

    /// The delay or event control after `<=`, when there is one.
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

impl Lvalue {
    /// The expression assigned to.
    pub fn expr(&self) -> Option<SyntaxNode> {
        self.0.children().next()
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
}

impl IfStmt {
    /// The condition.
    pub fn condition(&self) -> Option<SyntaxNode> {
        exprs(&self.0).next()
    }

    /// The then branch.
    pub fn then_branch(&self) -> Option<Stmt> {
        Stmt::cast(self.0.child_node(STMT)?)
    }

    /// The else branch, when there is one.
    pub fn else_branch(&self) -> Option<Stmt> {
        self.0.child_nodes(STMT).nth(1).and_then(Stmt::cast)
    }
}

impl CaseStmt {
    /// The case keyword: `case`, `casez` or `casex`.
    pub fn keyword(&self) -> Option<&str> {
        first_text(&self.0)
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
        self.0
            .descendant_tokens()
            .any(|token| token.kind() == STAR && !token.is_trivia())
    }
}

impl EventExpr {
    /// The expressions the control is sensitive to, in order.
    pub fn expressions(&self) -> impl Iterator<Item = SyntaxNode> + use<> {
        exprs(&self.0)
    }

    /// The edge before each expression: `posedge`, `negedge` or none, in
    /// the order the expressions come.
    pub fn edges(&self) -> impl Iterator<Item = Option<&'static str>> {
        let mut edge = None;
        let mut edges = Vec::new();
        for element in self.0.children_with_tokens() {
            match element {
                crate::syntax::SyntaxElement::Token(token) => {
                    if matches!(token.kind(), KW_posedge | KW_negedge) {
                        edge = Some(token.kind().name());
                    }
                }
                crate::syntax::SyntaxElement::Node(node) => {
                    if expr_kind(node.clone()).is_some() {
                        edges.push(edge);
                        edge = None;
                    }
                }
            }
        }
        edges.into_iter()
    }
}

impl MacroItem {
    /// The macro's name, with its backtick.
    pub fn name(&self) -> Option<&str> {
        first_text(&self.0)
    }
}
