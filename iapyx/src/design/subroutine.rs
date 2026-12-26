//! The tasks and functions of an elaborated design: what each declares
//! and the statement its body is, by index into the design.

use super::source::Loc;
use super::{Direction, ExprId, InstanceId, ObjectId, ScopeId, StmtId};
use crate::typing::scope::identifier_key;

/// A formal argument of a task or a function (IEEE 1364-2005 §10.2.1,
/// §10.3.1; IEEE 1800 §13.3, §13.5): the object it declares, in the scope
/// of the subroutine, with its direction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Argument {
    pub name: String,
    pub direction: Direction,
    pub object: ObjectId,
    /// The default value of an argument, whatever its direction (IEEE 1800
    /// §13.5.3): the expression its declaration writes, lowered in the
    /// scope of the subroutine, which a call that omits the argument
    /// passes. One of an `output`, an `inout` or a `ref` argument is
    /// checked as an actual of its direction where a call passes it.
    pub default: Option<ExprId>,
    pub loc: Loc,
}

/// The initializer of a variable a task or a function declares, `int c = 0`
/// (IEEE 1800 clause 6, clause 13): the blocking assignment the
/// declaration stands for, with its value lowered in the scope of the
/// subroutine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Initializer {
    /// The variable the declaration declares.
    pub object: ObjectId,
    /// The value written.
    pub value: ExprId,
    /// From the `=` to the end of the value.
    pub loc: Loc,
}

/// Whether a subroutine is a task or a function, and what a function
/// returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubroutineKind {
    Task,
    /// The variable the body assigns its result to, or `None` for a
    /// function declared `void` (IEEE 1800 §13.4).
    Function {
        returns: Option<ObjectId>,
    },
}

/// A task or a function (IEEE 1364-2005 clause 10; IEEE 1800 clause 13).
/// Its name is declared in `scope`; its arguments, the variable a function
/// returns its result through and the variables its body declares are
/// objects of `own`, a scope inside `scope`. The body runs where it is
/// called: the design holds it once, and a call names the subroutine.
#[derive(Clone, Debug, PartialEq)]
pub struct Subroutine {
    pub name: String,
    /// The scope the subroutine is declared in.
    pub scope: ScopeId,
    /// The scope of its arguments and of the variables its body declares.
    pub own: ScopeId,
    pub instance: InstanceId,
    pub kind: SubroutineKind,
    /// Whether the subroutine is `automatic`: each call has its own
    /// arguments and locals (IEEE 1800 §13.4.1, §13.5.1). The lifetime a
    /// module declares is inherited.
    pub automatic: bool,
    /// The formal arguments, in the order they are declared.
    pub arguments: Vec<Argument>,
    /// The initializers of the variables the body declares, in the order
    /// of their declarations. A `static` subroutine applies each once,
    /// before the processes start, as a variable of the module does; an
    /// `automatic` one applies them at each call.
    pub initializers: Vec<Initializer>,
    /// The statement(s) of the body, a block without a name when there are
    /// several; `None` when no call the design lowers reaches the
    /// subroutine, so its body is not part of what runs: a function only a
    /// constant expression calls is read by the constant evaluator alone.
    pub body: Option<StmtId>,
    /// Where the name was written.
    pub loc: Loc,
}

impl Subroutine {
    /// Whether the subroutine is a function that returns no value.
    pub fn is_void(&self) -> bool {
        matches!(self.kind, SubroutineKind::Function { returns: None })
    }

    /// The formal argument a call's named argument names.
    pub fn argument(&self, name: &str) -> Option<&Argument> {
        self.arguments
            .iter()
            .find(|argument| identifier_key(&argument.name) == identifier_key(name))
    }
}
