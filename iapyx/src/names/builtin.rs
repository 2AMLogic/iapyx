//! The built-in package `std` (IEEE 1800-2017 §26.7, Annex G): the classes
//! every compilation unit can name without a declaration of its own.
//!
//! The package is read as a file of the design is, from the declarations
//! below, so a member of one of its classes is found and reported by the
//! rules of any other class. It is read for a design that names it alone.

use iapyx_syntax::{Language, Parse, SyntaxKind};

use crate::typing::scope::identifier_key;

/// The name of the package, and of its file in a diagnostic.
pub(super) const PACKAGE: &str = "std";
/// The class that no class extends (§9.7).
pub(super) const PROCESS: &str = "process";
/// The scope randomize function of the package (§18.12, §G.5), which is
/// read where it is called and not from a declaration.
pub(super) const RANDOMIZE: &str = "randomize";
/// The names a design reaches the package by: its own and its classes'.
const NAMES: [&str; 4] = [PACKAGE, PROCESS, "mailbox", "semaphore"];

/// The declarations of the package, written from the prototypes of §15.3,
/// §15.4 and §9.7. Two of them say what a prototype does not:
///
/// - A mailbox with no type argument is typeless, `dynamic_singular_type`,
///   "a special type that enables run-time type checking" (§G.4) that no
///   declaration can write. `int` stands for it: a name is never read
///   through the type of a message.
/// - An object of `process` is created with its process alone, and a call of
///   `new` is an error (§9.7), as it is where the constructor is `local`.
///
/// [`RANDOMIZE`] takes any variables of the scope it is called in, which no
/// prototype declares.
pub(super) const SOURCE: &str = "\
package std;
  class semaphore;
    function new(int keyCount = 0); endfunction
    function void put(int keyCount = 1); endfunction
    task get(int keyCount = 1); endtask
    function int try_get(int keyCount = 1); endfunction
  endclass
  class mailbox #(type T = int);
    function new(int bound = 0); endfunction
    function int num(); endfunction
    task put(T message); endtask
    function int try_put(T message); endfunction
    task get(ref T message); endtask
    function int try_get(ref T message); endfunction
    task peek(ref T message); endtask
    function int try_peek(ref T message); endfunction
  endclass
  class process;
    typedef enum { FINISHED, RUNNING, WAITING, SUSPENDED, KILLED } state;
    local function new(); endfunction
    static function process self(); endfunction
    function state status(); endfunction
    function void kill(); endfunction
    task await(); endtask
    function void suspend(); endfunction
    function void resume(); endfunction
    function void srandom(int seed); endfunction
    function string get_randstate(); endfunction
    function void set_randstate(string state); endfunction
  endclass
endpackage
";

/// Whether a file writes a name of the package. A file read as Verilog-2005
/// has no packages. The text is searched first, as most files have none.
pub(super) fn is_named(file: &Parse) -> bool {
    let root = file.syntax();
    root.language() == Language::SystemVerilog
        && NAMES.iter().any(|name| file.source().contains(name))
        && root
            .descendant_tokens()
            .filter(|token| matches!(token.kind(), SyntaxKind::IDENT | SyntaxKind::ESCAPED_IDENT))
            .any(|token| NAMES.contains(&identifier_key(token.text())))
}
