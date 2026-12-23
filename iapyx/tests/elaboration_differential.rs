//! Differential test of elaboration against Icarus Verilog and Verilator.
//!
//! Each program prints `%m`, the hierarchical name of the scope each process
//! stands in, and the parameters it names, with `$display("%m %0d", P)`.
//! Elaboration answers the same lines from the instance tree it builds
//! ([`iapyx::elab::probe::lines`]), so the paths of every instance,
//! instance array element and generate block, and the value of every
//! parameter under its overrides, are compared with what the references
//! print. The programs are ones both references accept, so every difference
//! is a defect here; the one place the references disagree with each other is
//! recorded in `DISAGREEMENTS`.
//!
//! A second set, programs both references refuse to elaborate, must each make
//! this crate report an error. A third, programs Icarus Verilog refuses for
//! their syntax and Verilator accepts, must each be a syntax error here: the
//! standard is with Icarus Verilog. A fourth, programs that write an escape
//! sequence neither standard defines, must each be reported here once an
//! occurrence; what each reference then does is pinned beside it, Verilator
//! refusing the program or Icarus Verilog accepting it and printing what it
//! holds for the literal.
//!
//! An ANSI-style port written `input .EXT(sig)` is one both references
//! refuse, Icarus Verilog with a syntax error and Verilator as a complex
//! port. Its test pins each refusal beside the report elaboration makes at
//! the declaration, which leaves the design incomplete.
//!
//! Two sets hold the programs one reference does not read: `ICARUS_ONLY`,
//! compared with Icarus Verilog, and `VERILATOR_ONLY`, compared with
//! Verilator. Each program names the disagreement, which is recorded in
//! `elaboration-coverage.md`. A further test pins one disagreement on its
//! own: a parameter that reads a specparam, which Verilator rejects and
//! Icarus Verilog compiles with a warning, and which elaboration rejects.
//! Another pins a specparam inside a generate block, which both references
//! refuse and elaboration rejects at the declaration. Another pins a
//! specparam in an interface and in a program: Verilator refuses each and
//! elaboration rejects it at the assignment; Icarus Verilog refuses it in
//! an interface and reads it in a program, where the standard is with
//! Verilator. Another pins a real control bit of `$countbits`, which
//! Icarus Verilog refuses and Verilator converts, and which elaboration
//! refuses at the control bit. Another pins a system function name written
//! in another case, which both references reject in a parameter initializer
//! and inside a constant function, and which elaboration rejects at the call.
//! Another checks wide size casts of real operands against Verilator.
//! Icarus Verilog refuses these casts.
//! Another pins a real operand of a size cast, which Icarus Verilog refuses
//! and Verilator rounds, and which elaboration rounds as Verilator does.
//! Another pins a `string` parameter given to `$signed`, which Icarus Verilog
//! refuses and Verilator reads as 0, and which elaboration refuses at the
//! argument. Another pins `$rtoi` of a real beyond 32 bits, which Icarus
//! Verilog reads as the low 32 bits and Verilator as -2147483648.
//! Another pins a byte at or above 0x80 read
//! from a string through an index in a parameter initializer, which Verilator
//! reads unsigned and elaboration reads as the signed `byte` the standard
//! gives; Icarus Verilog refuses the string parameter. Another pins a
//! specify block and the specparams it declares: both references read them
//! where the standard places them and elaboration declares them in each
//! instance, both refuse the placements elaboration refuses, and three
//! readings Icarus Verilog 13.0 gives against Verilator 5.054 are pinned.
//! Another pins a hierarchical name in a constant expression: both
//! references refuse a parameter value that reads one and elaboration
//! refuses it at the name. Another pins where they disagree on one: a
//! range bound and a generate condition, which Icarus Verilog 13.0 refuses
//! and Verilator 5.054 reads, and a call through a hierarchy, the other way
//! round; elaboration refuses each. Another holds the conditional
//! expression: one program both references print alike, and five Verilator
//! alone reads, a string arm, a string arm beside an integral one, a net in
//! the arm a known condition leaves, a conditional nested with bit-vector
//! queries and two array arms, each disagreement recorded in
//! `elaboration-coverage.md`.
//! Another pins a `string` parameter
//! and a real given to the mathematical functions and the conversions: Icarus
//! Verilog reads the bytes of the string and rounds the real, Verilator
//! stops with an internal error, and elaboration reports each at the
//! argument, as the standard reads it.
//! Another holds the string methods beyond `len` in a parameter
//! initializer. Verilator reads the methods, and elaboration matches its
//! results. Icarus Verilog 13.0 refuses the program.
//! Another pins the default of an input port: both references read
//! it, Verilator 5.054 as the standard does, and the forms in which Icarus
//! Verilog 13.0 leaves the port at `z` are pinned beside the assignments
//! elaboration lowers. Another pins an initializer of a port declared
//! in the body of a module whose header lists names: Icarus Verilog 13.0
//! rejects it for an input, an output net and an inout and reads it for an
//! output variable, Verilator 5.054 drives each but refuses an inout, and
//! elaboration follows Icarus Verilog.
//! Another pins a port of a non-ANSI header written `.EXT(sig)`: Icarus
//! Verilog 13.0 reads it and binds the `sig` the body declares, Verilator
//! refuses the form (`Unsupported: complex ports`), and elaboration binds the
//! object as Icarus Verilog does.
//! Another pins an output of an `integer` or a `time` type declared in
//! the body of a module whose header lists names: Icarus Verilog 13.0 reads
//! it under `-g2005` and Verilator 5.054 as 1364-2005, and read as
//! Verilog-2005, elaboration declares it an output variable of that type.
//! Another pins a concatenation in a header of port declarations,
//! which Icarus Verilog 13.0 refuses with a syntax error and Verilator 5.054
//! reads: elaboration follows the standard and Icarus Verilog, and reports
//! the concatenation.
//! Another pins an attribute instance before a declaration at the start
//! of the body of a task, a function or a named block: Icarus Verilog 13.0
//! refuses it with a syntax error under `-g2005` and under `-g2012`,
//! Verilator 5.054 reads it as 1364-2005 and as 1800-2017, and
//! elaboration follows the standard and Verilator in both languages; an
//! instance before the first statement of a body, which both read, stays
//! with the statement.
//! Another pins a `const ref` port declared in the body of an automatic
//! task or function, with and without an attribute instance before it
//! (IEEE 1800-2017 A.2.7): Icarus Verilog 13.0 refuses each with a syntax
//! error under `-g2012`, Verilator 5.054 reads each, and elaboration reads
//! each as the standard does. The subroutine is not called. In a
//! `begin`/`end` block, which declares no port, all three refuse the line.
//! Another pins a port the body of a task or a function declares when
//! the header lists its ports in parentheses: Icarus Verilog 13.0 refuses
//! it with a syntax error, Verilator 5.054 adds it to the listed ports,
//! and elaboration follows the standard and Icarus Verilog, and reports
//! the declaration.
//! Another pins a select in a port of
//! a non-ANSI header: Icarus Verilog 13.0 binds the selected bits, Verilator
//! binds the whole object of a plain select port and refuses the alias form,
//! and elaboration binds the bits with Icarus Verilog; an indexed part select
//! in a port is a syntax error in both references and an error here.
//! Another pins the ports and the terminals of an instance array: both
//! references read a gate array and an array of modules, each element taking
//! its share of an actual from the left bound as written, and elaboration
//! binds the same bits. Another checks width mismatches, including
//! the one-element module array for which the references disagree.
//! Another pins a `for` header with two assignments in its
//! initialization or in its step: Verilator runs the loops as written and
//! Icarus Verilog 13.0 refuses the header in every generation, and, read
//! as Verilog-2005, a second assignment in a clause is an error here, as
//! the standard gives each clause one. Another pins the
//! initialization of a `for` header written with an increment, a decrement
//! or an operator assignment alone: both references refuse each with a
//! syntax error, read as IEEE 1800 and as 1364-2005, and each is an error
//! at the operator here.
//! Another checks selected `do` loops against hand-written `while`
//! loops in both references. Elaboration keeps each `do` body once. Both
//! references reject a body-local name in the condition and read `do` as
//! an identifier in Verilog-2005.
//! Another holds the `unique`, `unique0` and `priority` before an
//! `if` or a `case`: each qualified statement selects the branch the
//! statement without its qualifier selects in Verilator 5.054, and each
//! qualified `case` in Icarus Verilog 13.0 too, which refuses a qualified
//! `if`. What each reference does with a violated qualifier is pinned
//! beside the qualifier elaboration holds, and both refuse the statements
//! read as 1364-2005.
//! Another pins a generate region inside a region or a generate block,
//! which the grammar derives in a checker alone: both references refuse a
//! region in a region of a module, Icarus Verilog 13.0 reads one in a block
//! with no region around it, Verilator 5.054 reads one in a region of an
//! interface, and each is a syntax error at the inner `generate` here.
//! Another holds the `edge` keyword and the `iff` qualifier of an event
//! control (IEEE 1800 §9.4.2, §9.4.2.3): both references read `edge`
//! alike, Verilator 5.054 reads `iff` and Icarus Verilog 13.0 refuses it
//! with a syntax error, and both refuse `iff` read as 1364-2005 and the
//! two forms the standard does not give, an `iff` after an unparenthesized
//! `@` and the `edge [01]` of a timing check. Read as 1364-2005, Icarus
//! Verilog 13.0 refuses `edge` and Verilator 5.054 reads it.
//! Another holds `disable fork` and `wait fork` (IEEE 1800 clause
//! 9): both references run two programs alike and elaboration holds each
//! statement; read as 1364-2005, Icarus Verilog refuses each and Verilator
//! reads it. Another holds the nonblocking event trigger `->>`:
//! Verilator 5.054 reads the forms without `repeat` and what it prints is
//! pinned, Icarus Verilog 13.0 refuses each `->>`, neither reads the
//! `repeat` form, and the blocking `->` with the same controls is pinned
//! as both references run it. Another holds the operand of an event
//! trigger (IEEE 1364-2005 §9.7.2; IEEE 1800 §15.5.1): a net, a variable
//! and a constant, in the scope of the operand and through a hierarchy,
//! and a whole array of events are errors here; Icarus Verilog 13.0
//! refuses the first group with `is not a named event` and gives no
//! verdict on the array, Verilator 5.054 reads most of them, warns
//! `REALCVT` on a real and refuses a parameter, and the three read a named
//! event and a formal argument of a task declared `event` alike, but for
//! Icarus Verilog 13.0, which stops on the formal with a syntax error.
//! Another pins the text a delay of one value prints as (IEEE 1364-2005
//! A.2.2.3; IEEE 1800 A.2.2.3): a name, a number and a `min:typ:max` as
//! written, and any other expression in the parentheses `delay_control`
//! gives it. Both references read each delay of a statement and of an
//! assignment as printed and refuse it without the parentheses; the delay
//! of a `->>` prints the same way, which Verilator 5.054 alone reads.
//! Another pins the text a unary operator over a unary expression prints
//! as (IEEE 1364-2005 A.8.3, A.8.4; IEEE 1800-2017 A.8.3, A.8.4): with the
//! operand in parentheses, `q = -(-1);`, which both references read. The
//! text the tree printed before, `q = - -1;`, Icarus Verilog 13.0 refuses
//! with a syntax error and Verilator 5.054 reads.
//! Another holds an operator with a string literal as its left operand,
//! and a unary operator over one (IEEE 1800-2017 §5.9, §11.10): read as
//! IEEE 1800 and as 1364-2005, both references print the same for it as
//! for the operator over the sized number of the literal's characters.
//! Elaboration prints the same where the operands are constants, and
//! lowers each statement over variables to the text it is written as.
//! Another pins the text an infinite real and an infinite time literal
//! print as: `1e999` for a real, and `10^309` and its unit for a time
//! literal, since both references refuse an exponent before a unit. Both
//! read each as printed, in the initializer of a declaration, as an
//! operand, under a unary minus and as a delay, and refuse the `inf` and
//! the `infs` the tree printed before.
//! Another pins the `edge [ descriptor {, descriptor} ]` list before
//! the event of a timing check argument (IEEE 1364-2005 A.7.5.3; IEEE 1800
//! A.7.5.3): both references read the list alike, read as IEEE 1800 and as
//! 1364-2005, Icarus Verilog silently and Verilator with a `SPECIFYIGN`
//! warning; of the forms the grammar does not derive, Verilator alone reads
//! an empty list, a trailing comma and a list before a limit argument,
//! Icarus Verilog refuses each with the parser; a bare `edge` is read as
//! IEEE 1800 and refused as 1364-2005, Icarus Verilog refusing it in both
//! and Verilator reading it in both, as it reads upper case (derivable),
//! and both refuse a descriptor split by white space or none at all.
//! Another holds `break` and `continue` (IEEE 1800 §12.8): both
//! references print the same for loops with each as for the loops written
//! without them, and Verilator 5.054 reads each wherever it stands in its
//! loop, where Icarus Verilog 13.0 prints the statement after the loop
//! twice for a `break` in a block of the body and stops with a fault of the
//! tool for a `case` item. Both refuse the statements outside a loop and
//! read as 1364-2005, where each is a call of a task nothing declares. A
//! `break` inside a fork-join block to control the loop outside it is an
//! error here, as the standard gives; Verilator breaks the loop and Icarus
//! Verilog ends the branch alone.
//! Another holds the rules of the body of a function that need neither a
//! type nor a scope, for a function only a constant expression calls and
//! for one only a process calls (IEEE 1800 §12.8, §13.4, §13.4.1): both
//! references refuse a `break`, a `continue` and a `return` without a value
//! in a function a parameter calls, and a delay control, an event control
//! and a `wait` in a function a process calls, and each is an error at the
//! statement here, whichever reader meets the body. A control inside a
//! `fork ... join_none` block of a function is read, as the standard gives
//! (§13.4.4) and as Verilator reads it; Icarus Verilog refuses it. A `fork
//! ... join` or a `fork ... join_any` block of a function a process calls
//! is an error at the block here, as the standard gives and as Verilator
//! refuses it; Icarus Verilog reads it, and so is it read here as
//! Verilog-2005.
//! Another holds a task called as a statement of a function (IEEE 1800
//! §13.4), which both references refuse and which is an error at the call
//! here, once: inside a `fork ... join_none` block of the function Verilator
//! reads it, as the standard gives (§13.4.4), and Icarus Verilog refuses
//! it, and inside a named block of the function Icarus Verilog reads it and
//! Verilator refuses it, as the standard gives.
//! Another holds `foreach` (IEEE 1800 §12.7.3): both references
//! print the same for loops over unpacked and packed dimensions, an empty
//! slot, a header with no loop variable, an integer atom, a net, loops one
//! inside another, loops with delays and in the branches of a `fork`, and
//! the arrays of two instances, and the lines follow from the dimensions
//! elaboration holds for each loop variable. Both refuse a loop variable
//! past the dimensions of the array and one named twice, and neither reads
//! a loop over a scalar, a `real` or an event that names no loop variable,
//! an error here at the name. Both read a loop
//! variable that is written and one with the name of the array, where each
//! is an error here, as the standard gives. A select of an array and an
//! array through a hierarchy as the array, which Verilator reads and
//! Icarus Verilog refuses, and a loop over the characters of a string are
//! reported here as not elaborated yet. Read as 1364-2005, Icarus Verilog
//! refuses the statement and Verilator reads it.
//! Another holds the assignment compatibility of a statement and of
//! a variable initializer (IEEE 1800 §6.22, §7.6): both references refuse
//! a select of a `real`, a slice of two elements into an array of three, a
//! scalar into an unpacked array, an array into a scalar and three values
//! into an array of two, each an error here at the value, and both read an
//! element of an array into a scalar. Icarus Verilog 13.0 refuses a slice
//! of an unpacked array assigned to an array of the same length and an
//! assignment of a whole array. Verilator 5.054 and elaboration read both.
//! Both pinned references and elaboration refuse assigning a slice to a
//! scalar. Local Verilator 5.050 accepted it in lint mode. Verilator reads
//! an unpacked array as an operand of a concatenation, which elaboration
//! refuses. Verilator reads an unpacked array concatenation (§10.10),
//! Icarus Verilog 13.0 stops with an internal error, and elaboration
//! reports it as not elaborated yet.
//! Another pins an instantiation that mixes positional and named
//! connections (IEEE 1800 §23.3.2): Icarus Verilog 13.0 refuses it with a
//! syntax error, Verilator with `Mixing positional and .*/named
//! instantiation connection`, and elaboration reports the first connection
//! written in the other form than the first, and refuses the design.
//! Another holds a type query of a function a generate block
//! declares (IEEE 1800 §20.6.2, §13.4.3): both references run a range
//! written `[$bits(f())-1:0]`, in the block and in a task of the block, and
//! elaboration gives the variable the bits the function returns. A call of
//! the function for a value is pinned beside them: Icarus Verilog 13.0
//! reads it, Verilator 5.054 refuses it, and it is an error here at the
//! call.
//! Another pins a decimal number with a second `x` or `z` digit,
//! `8'dzz` (IEEE 1364-2005 A.8.7; IEEE 1800-2017 A.8.7): Icarus Verilog 13.0
//! refuses it with a syntax error, Verilator 5.054 reads it, and elaboration
//! reports it at the literal, where all three read the one digit the
//! grammar writes.
//! Another pins an underscore in the number of a time literal, `1_000ns`
//! (IEEE 1800-2017 §5.8, A.8.4; §5.7.1, A.8.7): Icarus Verilog 13.0 refuses
//! it with `Invalid timeunit constant ('_' is not supported).`, Verilator
//! 5.054 reads it as the number without the underscore, and elaboration
//! reads it as Verilator does, where all three read the number written
//! without it.
//! Another pins a `.*` written more than once in the connections of
//! an instance (IEEE 1800 §23.3.2.4; Annex A, footnote 29): Verilator 5.054
//! refuses each `.*` after the first with `Duplicate .* in an instance`,
//! Icarus Verilog 13.0 accepts the list, and elaboration reports each
//! where Verilator does, as the standard gives the list one `.*`.
//! Another holds the module paths of a specify block (IEEE 1800
//! clause 30): Icarus Verilog 13.0, which elaborates them under
//! `-gspecify`, and elaboration read the same simple, edge-sensitive and
//! state-dependent paths and refuse the same ends, widths, delay counts
//! and delays that are no constants, and Verilator 5.054 reads every
//! program, ignoring the block with `SPECIFYIGN`. Where Icarus Verilog
//! reads what clause 30 forbids, or refuses what Annex A.7.4 derives,
//! elaboration follows the standard, and each such reading is pinned.
//! Another pins a system task called where an expression is read (IEEE
//! 1364-2005 clause 17; IEEE 1800 clauses 20 and 21): Verilator 5.054
//! refuses each call with a syntax error, read as 1364-2005 and as 1800-2017,
//! but ignores the specify block one stands in, warning `SPECIFYIGN`; Icarus
//! Verilog 13.0 refuses the call in a continuous assignment, where it looks
//! the name up as a system function, and in the condition of a module path
//! under `-gspecify`, where it then stops on an assertion of its own, and
//! reads the call in a procedural statement without a diagnostic. Both read
//! a system task called as a statement and a system function in an
//! expression, and elaboration reports each call in an expression once, at
//! the call.
//! Another gives Icarus Verilog 13.0 what the design writes for a system
//! function without arguments: read as 1364-2005 it takes `$time` in a
//! timing check, a module path and a statement and refuses `$time()` in
//! each, which Verilator 5.054 reads.
//! Another holds a generate `if`, `case` and `for` directly in the body
//! of a module read as Verilog-2005 (IEEE 1364-2005 §12.4): both references
//! print the same scopes for them, and elaboration names the same with a
//! generate region around them and without one. Another pins an attribute
//! instance before each of them, which Icarus Verilog 13.0 refuses with a
//! syntax error and Verilator 5.054 reads, in a region and directly in a
//! body: elaboration reads it, as the standard does.
//! Another holds a scope as the argument of a system task, which the syntax
//! of `$printtimescale`, `$dumpvars`, `$dumpports` and `$sdf_annotate` gives
//! a module: Icarus Verilog 13.0 names the scope `$printtimescale` is
//! given, and elaboration holds the scope of the same path. A scope where a
//! system task reads an expression is refused, as Verilator 5.054 refuses
//! it and Icarus Verilog 13.0 at run time; the rest of what each does with
//! the argument is pinned beside it.
//!
//! Either simulator that is not on `PATH` is reported and skipped. The
//! `pinned-oracles` CI job sets `IAPYX_REQUIRE_ORACLES`, which makes a
//! missing simulator fail the test there, and the version each simulator
//! reports must equal the one `tools/oracle/pins.toml` pins.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use iapyx::design::{
    Callee, Code, Const, Construct, Design, Dim, Direction, Element, ExprKind, Found, InstanceId,
    ObjKind, ObjectId, ProcessKind, Section, Severity, StmtKind,
};
use iapyx::elab::{elaborate, probe, Elaborated, SourceFile};
use iapyx_syntax::Language;

mod differential_common;
#[path = "common/nested_function_query.rs"]
mod nested_function_query;

#[path = "../../tools/oracle/scratch.rs"]
mod oracle_scratch;

use differential_common::references;
use oracle_scratch::Scratch;

const PROGRAMS: &[(&str, &str, Language)] = &[
    (
        "conditional expressions",
        concat!(
            "module top;\n",
            "  parameter P = 8;\n",
            "  localparam [7:0] V = 8'hA5;\n",
            "  localparam real R = 2.5, NAN = 0.0 / 0.0;\n",
            "  localparam X = 4'bx010;\n",
            "  localparam A = P ? V : 8'h0F, B = !P ? V : 8'h0F;\n",
            "  localparam N = NAN ? 1 : 2, F = (NAN ? 1.5 : 2.5) == 1.5;\n",
            "  localparam bit [7:0] C = X ? 8'h0F : 8'hF0;\n",
            "  localparam [15:0] E = (P ? (V + V + V) : 8'd0) + 16'd0;\n",
            "  initial $display(\"%m A=%0d B=%0d N=%0d F=%0d C=%0d E=%0d\", A, B, N, F, C, E);\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "hierarchy",
        concat!(
            "module leaf; initial $display(\"%m\"); endmodule\n",
            "module inner #(parameter P = 1, localparam L = P * 2, parameter Q = L + 1);\n",
            "  initial $display(\"%m P=%0d L=%0d Q=%0d\", P, L, Q);\n",
            "endmodule\n",
            "module top;\n",
            "  parameter W = 8;\n",
            "  localparam N = W / 2;\n",
            "  if (W == 8) begin : named_blk\n",
            "    localparam K = 3;\n",
            "    leaf u_leaf();\n",
            "    inner #(.P(K), .Q(9)) u_in();\n",
            "    initial $display(\"%m K=%0d W=%0d N=%0d\", K, W, N);\n",
            "  end else begin\n",
            "    initial $display(\"else %m\");\n",
            "  end\n",
            "  if (W == 1) begin\n",
            "    initial $display(\"never %m\");\n",
            "  end\n",
            "  for (genvar i = 0; i < 2; i = i + 1) begin\n",
            "    leaf u_a();\n",
            "    for (genvar j = 0; j < 2; j = j + 1) begin : inner_loop\n",
            "      leaf u_b();\n",
            "    end\n",
            "  end\n",
            "  for (genvar k = 0; k < N; k = k + 1) begin : arrayed\n",
            "    leaf u_c();\n",
            "  end\n",
            "  leaf arr[2:0]();\n",
            "  leaf up[0:1]();\n",
            "  inner #(-1, 5) u_pos();\n",
            "  case (W) 8: leaf u_case(); default: leaf u_default(); endcase\n",
            "  initial $display(\"top %m\");\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "names",
        concat!(
            "module top;\n",
            "  parameter A = 0;\n",
            "  if (A) begin : nm_a initial $display(\"a %m\"); end else begin initial $display(\"b %m\"); end\n",
            "  if (!A) begin : nm_c initial $display(\"c %m\"); end else begin initial $display(\"d %m\"); end\n",
            "  if (!A) begin if (!A) begin initial $display(\"e %m\"); end end\n",
            "  if (!A) begin if (A) begin : inner_n initial $display(\"f %m\"); end else begin initial $display(\"g %m\"); end end\n",
            "  case (A) 0: begin : cz initial $display(\"h %m\"); end 1: begin initial $display(\"i %m\"); end default: begin initial $display(\"j %m\"); end endcase\n",
            "  if (!A) begin initial $display(\"k %m\"); if (A) begin : deep initial $display(\"l %m\"); end else begin initial $display(\"m %m\"); end end\n",
            "  if (!A) initial $display(\"n %m\");\n",
            "  if (A) begin initial $display(\"o %m\"); end else begin initial $display(\"p %m\"); end\n",
            "  for (genvar i = 0; i < 2; i = i + 1) initial $display(\"q %m\");\n",
            "  for (genvar i = 0; i < 1; i = i + 1) begin initial $display(\"r %m\"); initial $display(\"s %m\"); end\n",
            "  for (genvar i = 0; i < 1; i = i + 1) begin : blk2 if (A) begin : sub initial $display(\"t %m\"); end else begin initial $display(\"u %m\"); end end\n",
            "  initial $display(\"top %m\");\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "values",
        concat!(
            "module inner #(parameter A = 1, localparam C = A * 2, parameter [7:0] W = 8, parameter integer D = 5);\n",
            "  localparam L = C + A;\n",
            "  initial $display(\"%m %0d %0d %0d %0d %0d\", A, C, W, D, L);\n",
            "endmodule\n",
            "module top;\n",
            "  parameter K = 3;\n",
            "  inner u1();\n",
            "  inner #(K) u2();\n",
            "  inner #(.A(2), .D(300)) u3();\n",
            "  inner #(.W(9'd300), .D(-1)) u4();\n",
            "  parameter [7:0] T = 300;\n",
            "  parameter signed [3:0] S = -2;\n",
            "  parameter U = S >>> 1;\n",
            "  parameter V = $clog2(K) + {2{4'hA}} / 3 + (K == 3 ? 1 : 0);\n",
            "  parameter integer I = 2.5 * 2;\n",
            "  localparam [15:0] X = 8'shFF;\n",
            "  parameter M = -7 / 2;\n",
            "  parameter O = 8'd255 + 1;\n",
            "  parameter P = 8'sd255 > 0;\n",
            "  parameter Y = {4'hA, 4'b1010} ^ ~|8'h00;\n",
            "  parameter Z = 7 % 0;\n",
            "  parameter AA = $bits(8'd3) + (K == 3 ? 1 : 0);\n",
            "  initial $display(\"%m %0d %0d %0d %0d %0d %0d %0d %0d %0d %0d %0d\", T, S, U, V, I, X, M, O, P, Y, AA);\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "defparam",
        concat!(
            "module inner #(parameter A = 1, parameter B = A + 1);\n",
            "  localparam C = A * 10;\n",
            "  initial $display(\"%m %0d %0d %0d\", A, B, C);\n",
            "endmodule\n",
            "module mid;\n",
            "  parameter P = 5;\n",
            "  inner u0();\n",
            "  inner #(.A(2)) u1();\n",
            "  defparam u0.A = P;\n",
            "endmodule\n",
            "module top;\n",
            "  mid m();\n",
            "  inner u0();\n",
            "  defparam u0.B = 100;\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "generate region declarations, genvar updates, and legacy overrides",
        concat!(
            "module legacy; parameter N = 3; initial $display(\"%m N=%0d\", N); endmodule\n",
            "module top;\n",
            "  generate\n",
            "    localparam K = 3;\n",
            "    if (K == 3) begin : active legacy #(9) u(); end\n",
            "    for (genvar i = 0; i < 2; i++) begin : g initial $display(\"%m\"); end\n",
            "    for (genvar j = 1; j >= 0; j--) begin : down initial $display(\"%m\"); end\n",
            "    for (genvar k = 0; k < 4; k += 2) begin : stride initial $display(\"%m\"); end\n",
            "  endgenerate\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    // "It is not possible to have two nested loop generate constructs that
    // use the same genvar" (§27.4): the index of the loop around is an
    // implicit localparam inside its block. A nested loop whose header
    // declares a genvar of its own uses another one, and two loops side by
    // side over one genvar and two nested ones over two genvars are legal.
    (
        "nested and side-by-side loop generate constructs over one genvar",
        concat!(
            "module top;\n",
            "  genvar i, j;\n",
            "  for (i = 0; i < 2; i = i + 1) begin : g\n",
            "    for (genvar i = 0; i < 2; i = i + 1) begin : h\n",
            "      initial $display(\"h %m %0d\", i);\n",
            "    end\n",
            "    for (j = 0; j < 2; j = j + 1) begin : k\n",
            "      initial $display(\"k %m %0d %0d\", i, j);\n",
            "    end\n",
            "  end\n",
            "  for (i = 2; i < 4; i = i + 1) begin : s\n",
            "    initial $display(\"s %m %0d\", i);\n",
            "  end\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    // An escaped identifier whose characters are those of a simple one is
    // that identifier (IEEE 1800-2017 §5.6.1): a loop generate construct
    // reads `\i` and `i` as one genvar in its header, for a genvar declared
    // before it and for one the header declares, and in the block of the
    // loop, where the index is read under either spelling.
    (
        "an escaped and a plain spelling of one genvar in loop generate constructs",
        concat!(
            "module top;\n",
            "  genvar i, j;\n",
            "  genvar \\k ;\n",
            "  for (\\i = 0; i < 2; i = i + 1) begin : a\n",
            "    initial $display(\"a %m %0d\", \\i );\n",
            "  end\n",
            "  for (j = 0; j < 2; \\j = j + 1) begin : b\n",
            "    initial $display(\"b %m %0d\", j);\n",
            "  end\n",
            "  for (\\k = 0; \\k < 2; \\k = \\k + 1) begin : c\n",
            "    initial $display(\"c %m %0d %0d\", k, \\k );\n",
            "  end\n",
            "  for (genvar \\m = 0; m < 2; m = \\m + 1) begin : d\n",
            "    initial $display(\"d %m %0d\", m);\n",
            "  end\n",
            "  for (i = 2; i < 4; i = i + 1) begin : e\n",
            "    initial $display(\"e %m %0d\", \\i );\n",
            "    for (genvar \\i = 0; \\i < 2; \\i = \\i + 1) begin : f\n",
            "      initial $display(\"f %m %0d\", i);\n",
            "    end\n",
            "  end\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "packed parameter contexts and selects",
        concat!(
            "module top;\n",
            "  localparam LIT = 8'hF;\n",
            "  localparam [8:0] SUM = 8'd255 + 8'd1;\n",
            "  localparam [7:0] MASK = '1;\n",
            "  localparam C = 1 ? 4'd3 : 8'd4;\n",
            "  localparam [4:1] R = 4'b1000;\n",
            "  localparam [1:4] A = 4'b1010;\n",
            "  localparam [1:-2] N = 4'b0010;\n",
            "  initial $display(\"%m LIT=%0d SUM=%0d MASK=%0d C=%0d CBITS=%0d R=%0d A=%0d N=%0d\",\n",
            "                   LIT, SUM, MASK, C, $bits(C), R[4], A[1:3], N[-1]);\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "declared signing, two-state types, casts and unknown digits",
        concat!(
            "module top;\n",
            "  localparam int unsigned A = -1;\n",
            "  localparam byte unsigned B = -1;\n",
            "  localparam signed C = 4'hF;\n",
            "  localparam F = int'(8'hFF);\n",
            "  localparam G = $clog2(-1);\n",
            "  localparam H = (4'b000? === 4'b000z);\n",
            "  initial $display(\"%m A=%0d B=%0d C=%0d F=%0d G=%0d H=%0d\",\n",
            "                   A, B, C, F, G, H);\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "unknown bits of parameters printed in decimal",
        concat!(
            "module leaf #(parameter V = 1); initial $display(\"%m V=%0d\", V); endmodule\n",
            "module top;\n",
            "  localparam A1 = 4'bx, A2 = 4'bx1, A3 = 4'bx000, A4 = 4'bxz;\n",
            "  localparam A5 = 4'bz, A6 = 4'bz1, A7 = 8'b0000_z0x1;\n",
            "  localparam B1 = 4'bxxzz, B2 = 4'bzx01, B3 = 4'bz000;\n",
            "  parameter P = 4'bx1;\n",
            "  leaf #(4'bz1) u();\n",
            "  leaf #(.V(4'bx000)) v();\n",
            "  initial $display(\"%m A1=%0d A2=%0d A3=%0d A4=%0d A5=%0d A6=%0d A7=%0d\",\n",
            "                   A1, A2, A3, A4, A5, A6, A7);\n",
            "  initial $display(\"%m B1=%0d B2=%0d B3=%0d P=%0d\", B1, B2, B3, P);\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "indexed part selects of constants",
        concat!(
            "module leaf; initial $display(\"%m\"); endmodule\n",
            "module inner #(parameter V = 0); initial $display(\"%m V=%0d\", V); endmodule\n",
            "module top;\n",
            "  localparam [15:0] P = 16'hABCD;\n",
            "  localparam [1:4] ASC = 4'b1010;\n",
            "  localparam [1:-2] NEG = 4'b0010;\n",
            "  localparam bit [7:0] T = 8'hA5;\n",
            "  localparam UP = P[9+:6], DOWN = P[9-:6];\n",
            "  localparam AUP = ASC[2+:2], ADOWN = ASC[3-:2];\n",
            "  localparam NUP = NEG[-1+:2], NDOWN = NEG[1-:3];\n",
            "  localparam SUM = P[1+1+:2+2], SIGNED = P[32'sd7-:2], ONE = P[3+:1];\n",
            "  localparam TWO_UP = T[2+:4], TWO_DOWN = T[3-:4];\n",
            "  inner #(DOWN) u();\n",
            "  leaf arr[P[1+:3]:0]();\n",
            "  if (UP == 21) begin : gen_blk initial $display(\"%m %0d %0d\", NUP, NDOWN); end\n",
            "  initial $display(\"%m %0d %0d %0d %0d %0d %0d %0d %0d %0d %0d %0d %0d %0d %0d\",\n",
            "                   UP, DOWN, AUP, ADOWN, NUP, NDOWN, SUM, SIGNED, ONE, TWO_UP, TWO_DOWN,\n",
            "                   P[9+:6], NEG[1-:3], T[2+:4]);\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "empty named overrides",
        concat!(
            "module leaf #(parameter N = 3); initial $display(\"%m N=%0d\", N); endmodule\n",
            "module top;\n",
            "  leaf #(.N()) e();\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "header continuations, contextual casts and wide clog2",
        concat!(
            "module top #(parameter logic [3:0] A = 4'hf, B = 8'hff,\n",
            "             parameter int unsigned C = -1, D = -1);\n",
            "  localparam CARRY = int'(8'd255 + 8'd1), ROUND = int'(1.75);\n",
            "  localparam WIDE = $clog2(128'hffff_ffff_ffff_ffff_ffff_ffff_ffff_ffff);\n",
            "  initial $display(\"%m %0d %0d %0d %0d %0d\", B, D, CARRY, ROUND, WIDE);\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "escaped defparam targets with the same printed path",
        concat!(
            "module leaf;\n",
            "  parameter V = 1, \\p.q  = 2;\n",
            "  initial $display(\"%m %0d %0d\", V, \\p.q );\n",
            "endmodule\n",
            "module branch; leaf b(); endmodule\n",
            "module top;\n",
            "  branch \\a.x ();\n",
            "  leaf \\a.x.b ();\n",
            "  defparam \\a.x.b .V = 7;\n",
            "  defparam \\a.x.b .\\p.q  = 9;\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "string generate case and loop index in a nested probe",
        concat!(
            "module top;\n",
            "  localparam MODE = \"fast\";\n",
            "  case (MODE)\n",
            "    \"slow\", \"fast\": begin : chosen\n",
            "      for (genvar i = 0; i < 2; i++) begin : g\n",
            "        if (1) begin : sub initial $display(\"%m %0d\", i); end\n",
            "      end\n",
            "    end\n",
            "    default: begin : unused initial $display(\"%m\"); end\n",
            "  endcase\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "type parameters, their casts, and a string literal as an integer",
        concat!(
            "module inner #(type T = int, parameter V = 1, parameter [7:0] c = \"A\");\n",
            "  localparam W = $bits(T);\n",
            "  localparam X = T'(8'hff);\n",
            "  initial $display(\"%m T=%0d V=%0d X=%0d c=%0d\", W, V, X, c);\n",
            "endmodule\n",
            "module top;\n",
            "  parameter type U = logic [7:0];\n",
            "  parameter type S = bit [3:0];\n",
            "  inner a();\n",
            "  inner #(bit [3:0]) b();\n",
            "  inner #(.T(logic signed [1:0][3:0])) c();\n",
            "  inner #(.T(U), .V(2)) d();\n",
            "  inner #(.T()) e();\n",
            "  inner #(.T(byte), .V(3), .c(\"B\")) f();\n",
            "  inner #(.T(S), .V(4)) g();\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "string escapes in parameters and conditions",
        r#"module top;
  localparam ZERO = ("\x00") ? 1 : 0;
  localparam MIXED = ("\x00A") ? 1 : 0;
  localparam [15:0] P = "\377";
  localparam real R = "\x80A";
  if (P == 255 && R == 32833.0) begin : high_bytes initial $display("%m"); end
  if ("\x00") begin : wrong_zero initial $display("%m"); end
  else begin : zero initial $display("%m"); end
  if ("\x00A") begin : mixed initial $display("%m"); end
  else begin : wrong_mixed initial $display("%m"); end
  initial $display("%m %0d %0d", ZERO, MIXED);
endmodule"#,
        Language::SystemVerilog,
    ),
    (
        "octal string escapes over 255 and high bytes",
        concat!(
            "module top;\n",
            "  localparam OCTAL = \"\\400\";\n",
            "  localparam WIDE = \"\\777\";\n",
            "  localparam HIGH = \"\\377\";\n",
            "  localparam HEX = \"\\xff\";\n",
            "  localparam LETTER = \"\\x41\";\n",
            "  if (\"\\400\") begin : wrong_octal initial $display(\"%m\"); end\n",
            "  else begin : octal_over_255 initial $display(\"%m\"); end\n",
            "  if (\"\\777\") begin : wide initial $display(\"%m\"); end\n",
            "  else begin : wrong_wide initial $display(\"%m\"); end\n",
            "  if (\"\\377\") begin : high_octal initial $display(\"%m\"); end\n",
            "  else begin : wrong_high initial $display(\"%m\"); end\n",
            "  if (\"\\xff\") begin : high_hex initial $display(\"%m\"); end\n",
            "  else begin : wrong_hex initial $display(\"%m\"); end\n",
            "  if (\"\\x41\") begin : letter initial $display(\"%m\"); end\n",
            "  else begin : wrong_letter initial $display(\"%m\"); end\n",
            "  initial $display(\"top %m\");\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "attribute instances after operators",
        concat!(
            "module top;\n",
            "  localparam [3:0] A = 1 + (* k *) 2;\n",
            "  localparam [3:0] B = !(* k *) 1'b0;\n",
            "  localparam [3:0] C = 1'b1 ? (* k *) 4'd3 : 4'd5;\n",
            "  initial $display(\"%m %0d %0d %0d\", A, B, C);\n",
            "endmodule\n",
        ),
        Language::Verilog2005,
    ),
    (
        "gates",
        concat!(
            "module leaf; initial $display(\"%m\"); endmodule\n",
            "module top;\n",
            "  parameter W = 2;\n",
            "  wire [W-1:0] a, b, c;\n",
            "  wire out;\n",
            "  and g0(out, a[0], b[0]);\n",
            "  and g1[1:0](c, a, b);\n",
            "  generate\n",
            "    if (W == 2) begin : two leaf u(); end\n",
            "    else begin : other leaf v(); end\n",
            "  endgenerate\n",
            "  initial $display(\"%m\");\n",
            "endmodule\n",
        ),
        Language::Verilog2005,
    ),
    (
        "constant functions",
        concat!(
            "module leaf #(parameter N = 3, localparam D = double(N), localparam W = width(N), localparam S = sum(N));\n",
            "  localparam BIAS = 1;\n",
            "  function integer twice(input integer v); twice = v * 2; endfunction\n",
            "  function integer double(input integer v);\n",
            "    double = twice(v) + BIAS;\n",
            "  endfunction\n",
            "  function integer width(input integer v);\n",
            "    integer bits;\n",
            "    begin\n",
            "      bits = 0;\n",
            "      while (v > 0) begin v = v / 2; bits = bits + 1; end\n",
            "      width = bits;\n",
            "    end\n",
            "  endfunction\n",
            "  function integer sum(input integer v);\n",
            "    integer i, total;\n",
            "    begin\n",
            "      total = 0;\n",
            "      for (i = 1; i <= v; i = i + 1) total = total + i;\n",
            "      sum = total;\n",
            "    end\n",
            "  endfunction\n",
            "  initial $display(\"%m N=%0d D=%0d W=%0d S=%0d\", N, D, W, S);\n",
            "endmodule\n",
            "module top;\n",
            "  parameter K = 5;\n",
            "  function integer triple(input integer v);\n",
            "    triple = v * 3 + K;\n",
            "  endfunction\n",
            "  localparam M = triple(K) - 2;\n",
            "  leaf a();\n",
            "  leaf #(K) b();\n",
            "  leaf #(triple(K)) c();\n",
            "  initial $display(\"top %m K=%0d M=%0d\", K, M);\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "a constant function exits its named block",
        concat!(
            "module top;\n",
            "  function automatic integer f(input integer x);\n",
            "    begin : work\n",
            "      f = x;\n",
            "      if (x == 0) disable work;\n",
            "      f = x + 1;\n",
            "    end\n",
            "  endfunction\n",
            "  localparam A = f(4), B = f(0);\n",
            "  initial $display(\"%m A=%0d B=%0d\", A, B);\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "a constant function exits a named block inside a block without a name",
        concat!(
            "module top;\n",
            "  function automatic integer f(input integer x);\n",
            "    begin\n",
            "      begin : work\n",
            "        f = x;\n",
            "        if (x == 0) disable work;\n",
            "        f = x + 1;\n",
            "      end\n",
            "      f = f + 10;\n",
            "    end\n",
            "  endfunction\n",
            "  localparam A = f(4), B = f(0);\n",
            "  initial $display(\"%m A=%0d B=%0d\", A, B);\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "constant function arguments query complete declaration types",
        concat!(
            "module legacy(q);\n",
            "  output q;\n",
            "  integer q;\n",
            "  function integer id(input integer v); id = v; endfunction\n",
            "  localparam BITS = id($bits(q));\n",
            "  initial $display(\"%m BITS=%0d\", BITS);\n",
            "endmodule\n",
            "module top(input logic [7:0] port_a, port_b);\n",
            "  localparam W = 8;\n",
            "  function integer id(input integer v); id = v; endfunction\n",
            "  logic [W-1:0] bus;\n",
            "  logic [7:0] var_array [0:1];\n",
            "  wire [7:0] net_array [2];\n",
            "  wire scalar;\n",
            "  legacy u();\n",
            "  if (1) begin : blk\n",
            "    localparam W = 3;\n",
            "    localparam BUS = id($bits(bus)), VAR_ARRAY = id($bits(var_array));\n",
            "    localparam NET_ARRAY = id($bits(net_array)), SCALAR = id($bits(scalar));\n",
            "    localparam PORT_A = id($bits(port_a)), PORT_B = id($bits(port_b));\n",
            "    initial $display(\"%m BUS=%0d VAR_ARRAY=%0d NET_ARRAY=%0d SCALAR=%0d PORT_A=%0d PORT_B=%0d\",\n",
            "                     BUS, VAR_ARRAY, NET_ARRAY, SCALAR, PORT_A, PORT_B);\n",
            "  end\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "fixed-size queries of nets and variables",
        concat!(
            "module leaf #(parameter W = 1);\n",
            "  initial $display(\"%m W=%0d\", W);\n",
            "endmodule\n",
            "module top;\n",
            "  wire [7:0] n;\n",
            "  logic [4:0] v;\n",
            "  wire [3:0] a [0:2];\n",
            "  localparam int N = $bits(n);\n",
            "  localparam int V = $bits(v);\n",
            "  localparam SEL = $bits(n[3:1]), CAT = $bits({n, v}),\n",
            "             ARR = $bits(a), SUM = $bits(n + v), TWICE = $bits(n) * 2;\n",
            "  wire [$bits(n)-1:0] sized;\n",
            "  wire [$bits(a)-1:0] arrayed;\n",
            "  if ($bits(v) == 5) begin : taken\n",
            "    initial $display(\"%m N=%0d V=%0d SEL=%0d CAT=%0d ARR=%0d SUM=%0d TWICE=%0d\",\n",
            "                     N, V, SEL, CAT, ARR, SUM, TWICE);\n",
            "  end else begin : skipped\n",
            "    initial $display(\"%m\");\n",
            "  end\n",
            "  leaf #(.W($bits(v))) by_override();\n",
            "  leaf by_defparam();\n",
            "  defparam by_defparam.W = $bits(v);\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "constant function time unit",
        concat!(
            "`timescale 1us/1ns\n",
            "module top;\n",
            "  function integer ticks(input integer v); ticks = v + 1us; endfunction\n",
            "  if (1) begin : blk\n",
            "    localparam T = ticks(0);\n",
            "    initial $display(\"%m T=%0d\", T);\n",
            "  end\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "specparams",
        concat!(
            "module leaf; specparam t = 7; initial $display(\"%m t=%0d\", t); endmodule\n",
            "module top;\n",
            "  specparam \\D = 50, E = \\D * 2;\n",
            "  specparam [7:0] M = 300;\n",
            "  specparam T = 1:2:3;\n",
            "  parameter P = 3;\n",
            "  function integer width_of_m(); return $bits(M); endfunction\n",
            "  localparam N = $bits(M), F = width_of_m();\n",
            "  wire [$bits(M)-1:0] w;\n",
            "  assign #D w = 1;\n",
            "  leaf u();\n",
            "  initial begin #E; $display(\"%m D=%0d E=%0d M=%0d T=%0d P=%0d N=%0d F=%0d\", D, E, M, T, P, N, F); end\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "a string literal given to $bits and $clog2",
        r#"module top;
  localparam W = $bits("A"), C = $clog2("A"), WIDE = $bits("AB"), LOG = $clog2("AB");
  localparam EMPTY = $bits(""), EMPTY_LOG = $clog2(""), PAREN = $bits(("A")), PAREN_LOG = $clog2(("A"));
  localparam PAREN_EMPTY = $bits(("")), PAREN_EMPTY_LOG = $clog2((""));
  if (W == 8 && C == 7 && WIDE == 16 && LOG == 15 && EMPTY == 8 && EMPTY_LOG == 0 && PAREN == 8 && PAREN_LOG == 7 && PAREN_EMPTY == 8 && PAREN_EMPTY_LOG == 0) begin : expected initial $display("%m"); end
  else begin : unexpected initial $display("%m"); end
  initial $display("%m %0d %0d %0d %0d", W, C, WIDE, LOG);
  initial $display("%m %0d %0d %0d %0d %0d %0d", EMPTY, EMPTY_LOG, PAREN, PAREN_LOG, PAREN_EMPTY, PAREN_EMPTY_LOG);
endmodule"#,
        Language::SystemVerilog,
    ),
    (
        "bit-vector queries of an overridden parameter",
        r#"module leaf #(parameter [129:0] V = 0);
  localparam N = $countones(V), O = $onehot(V), Z = $onehot0(V), X = $isunknown(V);
  initial $display("%m N=%0d O=%0d Z=%0d X=%0d", N, O, Z, X);
  if ($onehot(V)) begin : one initial $display("%m"); end
endmodule
module top;
  leaf a();
  leaf #({1'b1, 129'b0}) b();
  leaf #({1'b1, 125'b0, 4'b1001}) c();
endmodule"#,
        Language::SystemVerilog,
    ),
    (
        "replications with a count of zero inside a concatenation",
        r#"module padded #(parameter [63:0] N = 0);
  localparam [7:0] B = 8'hA5;
  localparam Z = {{N{1'b0}}, B}, W = $bits(Z);
  initial $display("%m N=%0d Z=%0d W=%0d", N, Z, W);
endmodule
module top;
  localparam [7:0] A = 8'h5A, B = 8'hA5;
  localparam bit [7:0] T = 8'hA5;
  parameter N = 0;
  localparam Z = {{0{1'b0}}, T}, ZN = {{N{1'b0}}, B}, ZE = {B, {0{1'b0}}};
  localparam ZM = {A[7:4], {0{A}}, A[3:0]}, ZR = {2{ {0{A}}, B }}, ZP = { ({0{A}}), B };
  localparam WZ = $bits(Z), WZR = $bits(ZR);
  if (Z == 8'hA5 && $bits(ZR) == 16) begin : expected initial $display("%m"); end
  else begin : unexpected initial $display("%m"); end
  initial $display("%m Z=%0d ZN=%0d ZE=%0d ZM=%0d ZR=%0d ZP=%0d WZ=%0d WZR=%0d", Z, ZN, ZE, ZM, ZR, ZP, WZ, WZR);
  padded u0();
  padded #(.N(2)) u2();
  padded #(.N(3)) u3();
endmodule"#,
        Language::SystemVerilog,
    ),
    (
        "bit counts with control bits",
        r#"module leaf #(parameter [7:0] V = 8'h00);
  localparam N = $countbits(V, '1), O = $countbits(V, '0), X = $countbits(V, 'x), Z = $countbits(V, 'z), K = $countbits(V, '0, '1), T = $countbits(V, '1, 'x, 'z);
  initial $display("%m N=%0d O=%0d X=%0d Z=%0d K=%0d T=%0d", N, O, X, Z, K, T);
  if ($countbits(V, 'x, 'z)) begin : unknown initial $display("%m"); end
endmodule
module top;
  localparam [7:0] U = 8'b1xz0_1010;
  localparam A = $countbits(U, '1, '1), B = $countbits(U, 1'b1), C = $countbits(U, 32'd1), D = $countbits(U, 4'bxxx1);
  localparam [$countbits(U, '1):0] R = 0;
  localparam RB = $bits(R);
  initial $display("%m A=%0d B=%0d C=%0d D=%0d RB=%0d", A, B, C, D, RB);
  leaf a();
  leaf #(8'hF0) f();
  leaf #({7'b0, 1'bz}) z();
endmodule"#,
        Language::SystemVerilog,
    ),
    (
        "size casts and the signedness functions",
        r#"module leaf; initial $display("%m"); endmodule
module inner #(parameter V = 0); initial $display("%m V=%0d", V); endmodule
module top;
  localparam [7:0] A = 8'hAB;
  localparam signed [7:0] S = -8'sd5;
  localparam [255:0] W = 4;
  function automatic int width_of_nibble(); return 4; endfunction
  localparam BY_BITS = $bits(4'b0)'(A), BY_FUNCTION = width_of_nibble()'(A);
  localparam NARROW = 4'(A), SIGNED_NARROW = 4'(S), WIDE = 12'(A), SIGNED_WIDE = 12'(S);
  localparam BY_NAME = W'(A), PARENTHESIZED = (W + 8)'(A), NESTED = 4'(12'(A)), MINUS = 4'(-3);
  localparam FILLED = 8'('1), ZERO = 4'('0), UNKNOWN = 4'(4'bx), TEXT = 16'("AB"), TEXT_LOW = 8'("ABC");
  localparam CONCAT = 4'({A[7:4], S[7:4]}), SHIFT = 2'(A >> 4), ARITHMETIC = 12'(S >>> 1);
  localparam [7:0] SUM = 8'(4'd5 - 4'd8), CARRY = 8'(4'd15 + 4'd1), PRODUCT = 8'(4'd15 * 4'd15);
  localparam SIGNED_SUM = 4'(4'sd5 - 4'sd8), SIGNED_DIFFERENCE = 12'(4'sd8 - 4'sd5);
  localparam SIGNED_A = $signed(A), UNSIGNED_S = $unsigned(S);
  localparam SIGNED_CAST = $signed(4'(A)), UNSIGNED_CAST = $unsigned(4'(S));
  localparam SIGNED_TEXT = $signed("AB"), SIGNED_PAIR = $signed({A, A});
  localparam [8:0] SUM_OF_SIGNS = $signed(A) + $unsigned(S), SUM_OF_CASTS = 4'(A) + 4'(S);
  localparam DIFFERENCE = $signed(S) - $unsigned(A), SHIFTED = $signed(A) >>> 2, NEGATED = -$unsigned(S);
  localparam COMPARE = $signed(S) < A, SIGNED_COMPARE = $signed(S) < $signed(A);
  leaf arr[4'(A)-1:0]();
  inner #(4'(A)) u();
  inner #(.V($signed(8'h80))) named();
  inner d();
  defparam d.V = 8'("ABC");
  if (4'(S) == -5 && $unsigned(S) == 251 && $bits(4'(A)) == 4) begin : taken initial $display("%m"); end
  if (1) begin : inner_width
    localparam W = 2;
    localparam X = W'(A);
    initial $display("%m X=%0d", X);
  end
  initial $display("%m NARROW=%0d SIGNED_NARROW=%0d WIDE=%0d SIGNED_WIDE=%0d", NARROW, SIGNED_NARROW, WIDE, SIGNED_WIDE);
  initial $display("%m BY_NAME=%0d PARENTHESIZED=%0d NESTED=%0d MINUS=%0d", BY_NAME, PARENTHESIZED, NESTED, MINUS);
  initial $display("%m BY_BITS=%0d BY_FUNCTION=%0d WIDTHS=%0d/%0d/%0d", BY_BITS, BY_FUNCTION, $bits(BY_NAME), $bits(BY_BITS), $bits(BY_FUNCTION));
  initial $display("%m FILLED=%0d ZERO=%0d UNKNOWN=%0d TEXT=%0d TEXT_LOW=%0d", FILLED, ZERO, UNKNOWN, TEXT, TEXT_LOW);
  initial $display("%m CONCAT=%0d SHIFT=%0d ARITHMETIC=%0d", CONCAT, SHIFT, ARITHMETIC);
  initial $display("%m SUM=%0d CARRY=%0d PRODUCT=%0d SIGNED_SUM=%0d SIGNED_DIFFERENCE=%0d", SUM, CARRY, PRODUCT, SIGNED_SUM, SIGNED_DIFFERENCE);
  initial $display("%m SIGNED_A=%0d UNSIGNED_S=%0d SIGNED_CAST=%0d UNSIGNED_CAST=%0d", SIGNED_A, UNSIGNED_S, SIGNED_CAST, UNSIGNED_CAST);
  initial $display("%m SIGNED_TEXT=%0d SIGNED_PAIR=%0d SUM_OF_SIGNS=%0d SUM_OF_CASTS=%0d", SIGNED_TEXT, SIGNED_PAIR, SUM_OF_SIGNS, SUM_OF_CASTS);
  initial $display("%m DIFFERENCE=%0d SHIFTED=%0d NEGATED=%0d COMPARE=%0d SIGNED_COMPARE=%0d", DIFFERENCE, SHIFTED, NEGATED, COMPARE, SIGNED_COMPARE);
endmodule"#,
        Language::SystemVerilog,
    ),
    (
        "reals converted to integral parameters wider than 128 bits",
        concat!(
            "module top;\n",
            "  localparam signed [199:0] A = -2.5;\n",
            "  localparam [199:0] B = -2.5;\n",
            "  localparam signed [128:0] C = -2.5;\n",
            "  localparam signed [129:0] D = -0.5;\n",
            "  localparam signed [64:0] E = -2.5;\n",
            "  localparam signed [255:0] F = 2.5;\n",
            "  localparam [199:0] G = 2.5;\n",
            "  localparam signed [199:0] H = 1e40;\n",
            "  localparam signed [199:0] I = -1e40;\n",
            "  localparam signed [199:0] J = -(2.0**128);\n",
            "  localparam [199:0] K = 2.0**128;\n",
            "  localparam [39:0] N = 1e40;\n",
            "  localparam signed [199:0] W = 4503599627370497.0, X = 4503599627370494.5;\n",
            "  localparam signed [255:0] V = 2.0**200 + 2.0**150, NEG = -(2.0**200 + 2.0**150);\n",
            "  initial $display(\"%m A=%0d B=%0d C=%0d D=%0d E=%0d F=%0d G=%0d H=%0d I=%0d J=%0d K=%0d N=%0d W=%0d X=%0d V=%0d NEG=%0d\",\n",
            "                   A, B, C, D, E, F, G, H, I, J, K, N, W, X, V, NEG);\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "the constant system functions",
        concat!(
            "module inner #(parameter V = 1);\n",
            "  initial $display(\"%m V=%0d\", V);\n",
            "endmodule\n",
            "module top;\n",
            "  parameter W = 8;\n",
            "  localparam int N = 10;\n",
            "  localparam [7:0] D = 8'h12;\n",
            "  localparam integer G = 5;\n",
            "  localparam real LN = $ln(N) * 1000000.0, SIN = $sin(2) * 1000000.0;\n",
            "  localparam real COS = $cos(2) * 1000000.0, TAN = $tan(0.5) * 1000000.0;\n",
            "  localparam real ASIN = $asin(0.5) * 1000000.0, ACOS = $acos(0.5) * 1000000.0;\n",
            "  localparam real ATAN = $atan(2) * 1000000.0, ATAN2 = $atan2(1, 1) * 1000000.0;\n",
            "  localparam real SINH = $sinh(1) * 1000000.0, COSH = $cosh(1) * 1000000.0;\n",
            "  localparam real TANH = $tanh(1) * 1000000.0, ASINH = $asinh(1) * 1000000.0;\n",
            "  localparam real ACOSH = $acosh(2) * 1000000.0, ATANH = $atanh(0.5) * 1000000.0;\n",
            "  localparam real LOG = $log10(1000.0), EXP = $exp(0.0), SQRT = $sqrt(144.0);\n",
            "  localparam real POW = $pow(2, 10), FLOOR = $floor(2.7), CEIL = $ceil(2.3), HYPOT = $hypot(3, 4);\n",
            "  localparam real NESTED = $sqrt($pow(3, 2)), TEXT = $ln(\"A\"), UNKNOWN = $ln(8'hx1);\n",
            "  localparam real MIXED = 8'hx1 + 0.5, OTHER = 1.5 * $itor(8'hx2);\n",
            "  localparam integer TRUNCATED = $rtoi(2.7), NEGATIVE = $rtoi(-2.7), UNKNOWNBITS = $rtoi(8'hx1);\n",
            "  localparam integer UBYTE = $rtoi(8'hFF), SBYTE = $rtoi(8'shFF), TEXTBYTE = $rtoi(\"\\377\");\n",
            "  localparam real TEXTCOND = 1 ? \"A\" : 2.0;\n",
            "  localparam real ITOR = $itor(W) / 4, IUNKNOWN = $itor(8'hx1), ITEXT = $itor(\"A\");\n",
            "  localparam SZ = $size(D), LF = $left(D), RT = $right(D), HI = $high(D), LO = $low(D);\n",
            "  localparam INC = $increment(D), SZW = $size(W), LFW = $left(W), SZG = $size(G), LFG = $left(G);\n",
            "  localparam SZ1 = $size(D, 1), LF1 = $left(D, 1), RT1 = $right(D, 1), HI1 = $high(D, 1);\n",
            "  localparam LO1 = $low(D, 1), INC1 = $increment(D, 1), ROUNDED = $rtoi($pow(2, 10));\n",
            "  wire [$size(D) + $right(D):0] w;\n",
            "  inner #($size(D) + $left(D)) u();\n",
            "  inner d();\n",
            "  defparam d.V = $left(D);\n",
            "  if ($size(D) == 8 && $left(D) == 7 && $rtoi($pow(2, 3)) == 8) begin : taken\n",
            "    initial $display(\"%m\");\n",
            "  end else begin : skipped\n",
            "    initial $display(\"%m\");\n",
            "  end\n",
            "  initial $display(\"%m a=%0d %0d %0d %0d\", LN, SIN, COS, TAN);\n",
            "  initial $display(\"%m b=%0d %0d %0d %0d\", ASIN, ACOS, ATAN, ATAN2);\n",
            "  initial $display(\"%m c=%0d %0d %0d\", SINH, COSH, TANH);\n",
            "  initial $display(\"%m d=%0d %0d %0d\", ASINH, ACOSH, ATANH);\n",
            "  initial $display(\"%m e=%0d %0d %0d %0d %0d %0d %0d %0d\", LOG, EXP, SQRT, POW, FLOOR, CEIL, HYPOT, NESTED);\n",
            "  initial $display(\"%m f=%0d %0d %0d %0d %0d %0d %0d\", TEXT, UNKNOWN, TRUNCATED, NEGATIVE, UNKNOWNBITS, ITOR, ITEXT);\n",
            "  initial $display(\"%m k=%0d %0d\", MIXED * 10, OTHER * 10);\n",
            "  initial $display(\"%m bytes=%0d %0d %0d textcond=%0d\", UBYTE, SBYTE, TEXTBYTE, TEXTCOND);\n",
            "  initial $display(\"%m g=%0d %0d %0d %0d %0d %0d\", SZ, LF, RT, HI, LO, INC);\n",
            "  initial $display(\"%m h=%0d %0d %0d %0d\", SZW, LFW, SZG, LFG);\n",
            "  initial $display(\"%m i=%0d %0d %0d %0d %0d %0d\", SZ1, LF1, RT1, HI1, LO1, INC1);\n",
            "  initial $display(\"%m j=%0d %0d\", ROUNDED, $rtoi($pow(2, 3)));\n",
            "  localparam signed [127:0] N128 = -1;\n",
            "  localparam signed [128:0] N129 = -1;\n",
            "  localparam real WA = $floor(N128) * 10.0, WB = $floor(N129) * 10.0, WC = $itor(N129) * 10.0;\n",
            "  initial $display(\"%m wide=%0d %0d %0d\", WA, WB, WC);\n",
            "  localparam logic [127:0] PU = 128'h0020000000000001_0000000000000001;\n",
            "  localparam logic signed [127:0] PS = PU;\n",
            "  localparam real RU = $itor(PU), RS = $itor(PS);\n",
            "  initial $display(\"%m same_real=%0d\", RU == RS);\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
    (
        "reals read from integral values with unknown bits",
        r#"module inner #(parameter real R = 1.5) (input logic [7:0] a);
  localparam real L = R;
  initial $display("%m R=%0d L=%0d", R * 10, L * 10);
endmodule
module top;
  localparam [15:0] P = 16'hAB;
  localparam real A = 8'hx, B = 8'bz, C = 4'b1x01, D = P[11:4], E = 8'hA5, F = 8'shFE, G = "AB";
  localparam I = real'(8'hx1), J = real'(8'shFE), K = real'("AB");
  inner u0();
  inner u1();
  inner #(.R(8'hx7)) u2();
  defparam u0.R = 8'hx3;
  if (A == 0.0 && C == 9.0 && D == 10.0 && I == 1.0) begin : taken
    initial $display("%m");
  end else begin : skipped
    initial $display("%m");
  end
  initial $display("%m a=%0d %0d %0d %0d", A * 10, B * 10, C * 10, D * 10);
  initial $display("%m b=%0d %0d %0d", E * 10, F * 10, G * 10);
  initial $display("%m d=%0d %0d %0d", I * 10, J * 10, K * 10);
endmodule"#,
        Language::SystemVerilog,
    ),
    (
        "positional patterns of packed parameters",
        concat!(
            "module leaf #(parameter logic [3:0] P = '{1, 0, 1, 1}, parameter bit [3:0] Q = '{4'd3, 4'd2, 4'd1, 4'd0});\n",
            "  initial $display(\"%m P=%0d Q=%0d P3=%0d P0=%0d Q3=%0d\", P, Q, P[3], P[0], Q[3]);\n",
            "endmodule\n",
            "module top;\n",
            "  parameter signed [3:0] S = '{1, 1, 1, 1};\n",
            "  parameter int I = '{0,0,0,0, 0,0,0,0, 0,0,0,0, 0,0,0,0, 0,0,0,0, 0,0,0,0, 1,1,0,0, 1,0,1,1};\n",
            "  parameter byte T = '{1,0,1,0,1,0,1,0};\n",
            "  localparam logic [7:0] L = '{8'h1, 8'h0, 8'h1, 8'h0, 8'h01, 8'h00, 8'h1, 8'h1};\n",
            "  localparam logic [3:0] G = (('{1'b1, 1'b0, 1'b0, 1'b0}));\n",
            "  localparam logic [0:0] V = '{1'b1};\n",
            "  leaf u0();\n",
            "  leaf #(.P('{4'd0, 4'd1, 4'd0, 4'd1})) u1();\n",
            "  initial $display(\"%m S=%0d I=%0d T=%0d L=%0d G=%0d V=%0d\", S, I, T, L, G, V);\n",
            "endmodule\n",
        ),
        Language::SystemVerilog,
    ),
];

const ICARUS_ONLY: &[(&str, &str, &str)] = &[
    (
        "positional pattern of an ascending packed parameter",
        r#"module top;
  localparam logic [0:3] P = '{1'b1, 1'b0, 1'b0, 1'b0};
  initial $display("%m P=%0d P0=%0d P3=%0d", P, P[0], P[3]);
endmodule"#,
        "Icarus Verilog 13.0 gives the first value to the declared left bound, with P=8 P0=1 P3=0; Verilator 5.054 gives P=1 P0=0 P3=1 (IEEE 1800-2017 §10.9, §7.4.1).",
    ),
    (
        "a string parameter given to a real parameter",
        r#"module top;
  localparam string S = "AB";
  localparam real R = S;
  localparam string W = "L8g5ubbb";
  localparam real LONG = W;
  localparam CAST = real'(W);
  initial $display("%m r=%0d", R);
  // Compare the binary64 encodings, retaining the low bit of precision.
  initial $display("%m long=%0d cast=%0d", $realtobits(LONG), $realtobits(CAST));
endmodule"#,
        "Icarus Verilog 13.0 reads the string as the unsigned constant it stands for; Verilator 5.054 stops with `Internal Error: ../V3Number.cpp: Number operation called with non-logic (double or string) argument`. IEEE 1364-2005 §2.6.1.",
    ),
    (
        "wide integral rtoi inside and outside a constant function",
        r#"module top;
  function automatic integer truncate(input logic [63:0] v);
    return $rtoi(v);
  endfunction
  localparam logic [63:0] W = 64'h0020_0000_0000_0001;
  localparam integer DIRECT = $rtoi(W), INDIRECT = truncate(W);
  initial $display("%m direct=%0d function=%0d", DIRECT, INDIRECT);
endmodule"#,
        "Icarus Verilog 13.0 preserves the low 32 bits (1 in both calls); Verilator 5.054 prints -2147483648 in both calls. IEEE 1364-2005 §17.4.",
    ),
    (
        "array query of an empty string parameter",
        r#"module top;
  localparam string S = "";
  localparam N = $size(S);
  wire [N-1:0] w;
  initial $display("%m size=%0d", N);
endmodule"#,
        "Icarus Verilog 13.0 prints 8; Verilator 5.054 prints 0. Elaboration uses the packed string rule (IEEE 1364-2005 §2.6.1).",
    ),
    (
        "bit-vector queries of a four-state parameter",
        r#"module top;
  localparam V = 4'bxz10;
  localparam N = $countones(V), O = $onehot(V), Z = $onehot0(V), X = $isunknown(V);
  initial $display("%m N=%0d O=%0d Z=%0d X=%0d", N, O, Z, X);
endmodule"#,
        "Verilator 5.054 prints x for N, O and Z. IEEE 1800 §20.9 counts only bits equal to one.",
    ),
    (
        "four control bits of $countbits",
        r#"module top;
  localparam [7:0] U = 8'b1xz0_1010;
  localparam ALL = $countbits(U, '0, '1, 'x, 'z), ONES = $countbits(U, '1, '1, '1, '1);
  initial $display("%m ALL=%0d ONES=%0d", ALL, ONES);
endmodule"#,
        "Verilator 5.054 reports `Unsupported: $countbits with more than 3 control fields`. IEEE 1800 §20.9 takes one or more control bits, and a repeated one counts a bit once.",
    ),
    (
        "implicit generate names collide with declarations",
        concat!(
            "module top;\n",
            "  if (1) begin initial $display(\"%m\"); end\n",
            "  for (genvar i = 0; i < 1; i++) begin initial $display(\"%m\"); end\n",
            "  localparam genblk1 = 1, genblk01 = 1;\n",
            "  wire genblk2;\n",
            "endmodule\n",
        ),
        "Icarus Verilog adds leading zeroes to the implicit names (IEEE 1800 §27.6); Verilator reports `Variable has same name as generate block`",
    ),
    (
        "wide unsized literal and packed parameter overrides",
        concat!(
            "module leaf #(parameter [8:0] P = 0, parameter [7:0] M = 0);\n",
            "  initial $display(\"%m P=%0d M=%0d\", P, M);\n",
            "endmodule\n",
            "module top;\n",
            "  localparam WIDE = 'h1_0000_0000;\n",
            "  leaf #(.P(8'd255 + 8'd1), .M('1)) u();\n",
            "  leaf v();\n",
            "  defparam v.P = 8'd255 + 8'd1;\n",
            "  defparam v.M = '1;\n",
            "  initial $display(\"%m WIDE=%0d\", WIDE);\n",
            "endmodule\n",
        ),
        "Icarus Verilog keeps the wide literal and the carry in the 9-bit parameter overrides; Verilator prints zero in both cases",
    ),
    (
        "defparam over an instance override",
        concat!(
            "module inner #(parameter A = 1);\n",
            "  initial $display(\"%m %0d\", A);\n",
            "endmodule\n",
            "module top;\n",
            "  inner #(2) u0();\n",
            "  defparam u0.A = 9;\n",
            "endmodule\n",
        ),
        "A defparam overrides a parameter the instantiation also overrides: Icarus Verilog 13.0 takes the defparam, IEEE 1364-2005 §12.2.1 names no error for it, and Verilator reports `Duplicate parameter connection`",
    ),
    (
        "a defparam written in another module",
        concat!(
            "module inner #(parameter B = 1);\n",
            "  initial $display(\"%m %0d\", B);\n",
            "endmodule\n",
            "module mid;\n",
            "  inner u1();\n",
            "endmodule\n",
            "module top;\n",
            "  mid m();\n",
            "  defparam m.u1.B = 70;\n",
            "endmodule\n",
        ),
        "A defparam written in `top` names an instance below `m`: Icarus Verilog 13.0 applies it and Verilator 5.054 accepts the program without applying it",
    ),
    (
        "defparam into a generate array",
        concat!(
            "module inner #(parameter A = 1);\n",
            "  initial $display(\"%m %0d\", A);\n",
            "endmodule\n",
            "module top;\n",
            "  for (genvar i = 0; i < 2; i = i + 1) begin : blk\n",
            "    inner u();\n",
            "  end\n",
            "  defparam blk[1].u.A = 4;\n",
            "endmodule\n",
        ),
        "A defparam names an instance inside a loop generate block: Icarus Verilog 13.0 applies it and Verilator reports `Unsupported: defparam with arrayed instance`",
    ),
    (
        "a two-state packed parameter drops unknown bits",
        concat!(
            "module top;\n",
            "  localparam bit [3:0] D = 4'bz1x1;\n",
            "  initial $display(\"%m D=%0d\", D);\n",
            "endmodule\n",
        ),
        "A parameter declared `bit [3:0]` takes `4'bz1x1` as 5 in Icarus Verilog 13.0 (IEEE 1800 §6.11.2: a two-state type has no x or z); Verilator keeps the unknown bits and prints `X`",
    ),
    (
        "a loop header does not see the body's declarations",
        concat!(
            "module top;\n",
            "  localparam STEP = 1;\n",
            "  for (genvar i = 0; i < 3; i += STEP) begin : g\n",
            "    localparam STEP = 3;\n",
            "    initial $display(\"%m STEP=%0d\", STEP);\n",
            "  end\n",
            "endmodule\n",
        ),
        "The step `i += STEP` names the enclosing `STEP` in Icarus Verilog 13.0, so three blocks are built (IEEE 1800 §27.4); Verilator reads the block's own `STEP` and builds one",
    ),
    (
        "a constant index in a defparam target",
        concat!(
            "module leaf #(parameter V = 0); initial $display(\"%m V=%0d\", V); endmodule\n",
            "module top;\n",
            "  localparam N = 1;\n",
            "  leaf u[1:0]();\n",
            "  defparam u[N].V = 7;\n",
            "endmodule\n",
        ),
        "A defparam names an element of an instance array by a constant index: Icarus Verilog 13.0 sets only that element (IEEE 1364-2005 §12.2.1), and Verilator reports `Unsupported: defparam with arrayed instance`",
    ),
    (
        "a two-state integer cast drops unknown bits",
        concat!(
            "module top;\n",
            "  localparam B = byte'(8'b10xz0101);\n",
            "  initial $display(\"%m %0d\", B);\n",
            "endmodule\n",
        ),
        "Icarus Verilog 13.0 converts the unknown bits to zero and prints -123; Verilator 5.050 prints X",
    ),
    (
        "a specparam supplies a replication count in a subsequent size query",
        concat!(
            "module top;\n",
            "  specparam [7:0] D=3; specparam N=$bits({D{1'b1}});\n",
            "  initial $display(\"%m N=%0d\", N);\n",
            "endmodule\n",
        ),
        "IEEE 1800 §6.20.5 allows a subsequent specparam initializer to read D. Icarus returns 3 and Verilator rejects the replication count.",
    ),
    (
        "a specparam in a generate region",
        concat!(
            "module top;\n",
            "  generate specparam d = 5; endgenerate\n",
            "  parameter p = 3;\n",
            "  initial $display(\"%m d=%0d p=%0d\", d, p);\n",
            "endmodule\n",
        ),
        "A specparam in a generate region is a specparam of the module, as a parameter of one is; Verilator 5.054 reports a syntax error",
    ),
    (
        "an indexed part select of a constant outside its range, from a negative base, or at an unknown base",
        concat!(
            "module top;\n",
            "  localparam [15:0] P = 16'hABCD;\n",
            "  localparam ABOVE = P[12+:8], BELOW = P[1-:4], NEGATIVE = P[-2+:4], UNKNOWN = P[2'bx+:2];\n",
            "  initial $display(\"%m %0d %0d %0d %0d %0d %0d %0d %0d %0d\",\n",
            "    ABOVE === 8'bxxxx1010, BELOW === 4'b01xx, NEGATIVE === 4'b01xx, UNKNOWN === 2'bxx,\n",
            "    P[14+:4] === 4'bxx10, P[-1+:2] === 2'b1x, P[0-:3] === 3'b1xx, P[8'shFF+:2] === 2'b1x,\n",
            "    P[13+:4] === 4'bx101);\n",
            "endmodule\n",
        ),
        "A select of a four-state constant reads `x` outside the declared range, below bit 0 and at every index of a base with an `x` or a `z`, in Icarus Verilog 13.0 and here (IEEE 1800-2017 §11.5.1). Verilator 5.054 reads `0` above the top (`0010` for `P[14+:4]`), gives another value for a negative base (`xx10` for `P[-2+:4]`) and stops with `Internal Error: ../V3Number.cpp: toUInt with 4-state` at an unknown base",
    ),
    (
        "a string generate case skips a packed item containing unknown bits",
        r#"module top;
            localparam string S = "AB";
            case (S)
              16'hxx42: begin : unknown_item initial $display("%m"); end
              "AB": begin : matching_string initial $display("%m"); end
            endcase
            case (16'hzz42)
              S: begin : string_item initial $display("%m"); end
              default: begin : fallback initial $display("%m"); end
            endcase
        endmodule"#,
        "Icarus Verilog 13.0 selects the matching string and the fallback (IEEE 1800 §6.16, §27.5). Verilator 5.054 rejects an x in a generate case item.",
    ),
    (
        "a NaN or an infinity converted to an integer",
        concat!(
            "module top;\n",
            "  localparam signed [199:0] PI = 1.0/0.0;\n",
            "  localparam signed [199:0] NI = -1.0/0.0;\n",
            "  localparam [199:0] PN = 0.0/0.0;\n",
            "  localparam [8:0] SHORT = 1.0/0.0;\n",
            "  initial $display(\"%m PI=%0d NI=%0d PN=%0d SHORT=%0d\", PI, NI, PN, SHORT);\n",
            "endmodule\n",
        ),
        "Verilator 5.054 prints 0 for each of the four: it holds no `x`.",
    ),
];

/// Programs where iapyx follows Verilator and Icarus Verilog rejects the
/// program or produces a different value.
const VERILATOR_ONLY: &[(&str, &str, &str)] = &[
    (
        "a conditional with a string arm",
        r#"module top;
  localparam string S = "AB";
  localparam T = 1 ? {"A","B"} : S;
  localparam U = 0 ? S : {"A","B"};
  localparam V = 1 ? S : 16'hxx42, W = 0 ? 16'hzz42 : S;
  localparam [0:127] Q = {66'd0, 2'b11, 60'd0};
  localparam A = Q[T[1]+:2], B = Q[U[1]+:2], C = Q[V[1]+:2], D = Q[W[1]+:2];
  initial $display("%m A=%0d B=%0d C=%0d D=%0d", A, B, C, D);
endmodule"#,
        "Icarus Verilog 13.0 reads each conditional as a 16-bit integral, so `[1]` is a bit and prints 0 for all four. Verilator 5.054 accepts these mixed arms as strings, reads byte 1 and prints 3.",
    ),
    (
        "a conditional of a string arm and an integral arm",
        r#"module top;
  parameter P = 8;
  localparam string S = "abc";
  localparam string T = P ? S : 66, U = P ? 66 : S, V = !P ? S : 66, W = !P ? 66 : S;
  localparam N = T.len(), M = U.len(), O = V.len(), Q = W.len();
  initial $display("%m %0d %0d %0d %0d", N, M, O, Q);
endmodule"#,
        "Icarus Verilog 13.0 refuses the string parameters: it reads the conditional as a 32-bit integral. Verilator 5.054 and iapyx accept the bare integral arm as an extension, converting it as if cast to string.",
    ),
    (
        "a net in the arm a known condition leaves",
        r#"module top;
  parameter P = 8;
  wire [7:0] w = 8'h77;
  localparam T = P ? 1 : w, U = !P ? w : 1;
  localparam [7:0] V = P ? 8'h5A : w[3:0];
  localparam string S = "abc";
  int signal;
  localparam G = P ? 42 : S.getc(signal), H = P ? 42 : S[signal];
  initial $display("%m %0d %0d %0d %0d %0d", T, U, V, G, H);
endmodule"#,
        "Icarus Verilog 13.0 rejects a reference to a net or variable in a constant expression even in the untaken arm and does not implement `getc`. Verilator 5.054 evaluates only the selected arm, including when the untaken arm contains a string method or subscript (IEEE 1800 §11.4.11).",
    ),
    (
        "a conditional nested with bit-vector queries",
        r#"module top;
  logic v;
  localparam P = 3;
  localparam int A = 1 ? 7 : $countones(v);
  localparam int B = $onehot(1 ? 1 : v);
  localparam int C = 1 ? 7 : $countbits(3, v);
  localparam int D = $countbits(3, 1 ? 1 : v);
  localparam int E = 1 ? 7 : $isunknown(P[v]);
  localparam int F = {1 ? 7 : $countones(v), 1'b0};
  initial $display("%m %0d %0d %0d %0d %0d %0d", A, B, C, D, E, F);
endmodule"#,
        "Icarus Verilog 13.0 rejects the variable reference in every skipped arm; Verilator 5.054 prints 7 1 7 2 7 14 (IEEE 1800 §11.4.11, §20.9).",
    ),
    (
        "a conditional of two array arms",
        r#"module top;
  parameter P = 8;
  localparam int A[4] = '{1, 2, 3, 4};
  localparam int AR[4] = P ? A : A;
  initial $display("%m %0d %0d", AR[0], AR[3]);
endmodule"#,
        "Icarus Verilog 13.0 does not read an unpacked array parameter; Verilator 5.054 reads the array the conditional of two arms of one type gives (IEEE 1800 §11.4.11).",
    ),
    (
        "array query of a fixed-size recursive function return",
        r#"module top;
  function automatic logic [31:0] tally(input integer n);
    if (n == 0) return 0;
    return 1 + tally(n - 1);
  endfunction
  localparam int N = $size(tally(70));
  wire [N-1:0] w;
  initial $display("%m size=%0d", N);
endmodule"#,
        "Icarus Verilog 13.0 prints 0; Verilator 5.054 gives the fixed width of 32 (IEEE 1800-2017 §20.7).",
    ),
    (
        "array query of the declared bounds of a function return and a cast",
        r#"module top;
  function automatic logic [2:9] asc(input int n); return n; endfunction
  function automatic logic [3:2][2:5] two(input int n); return '0; endfunction
  function automatic int left_of(input int n); return $left(asc(n)); endfunction
  parameter type pair_t = logic [3:2][2:5];
  localparam int OUTER = $left(asc(1)), INNER = left_of(1);
  localparam int CD = $dimensions(two(1)), KD = $dimensions(pair_t'(0));
  wire [OUTER:INNER] w;
  initial $display("%m outer=%0d inner=%0d cd=%0d kd=%0d", OUTER, INNER, CD, KD);
endmodule"#,
        "Icarus Verilog 13.0 prints 0 for all four values; Verilator 5.054 keeps the declared left bound of 2 and counts two dimensions for both operands (IEEE 1800-2017 §20.7).",
    ),
    (
        "array query of an empty string literal",
        r#"module top;
  localparam N = $size(""), B = $bits("");
  wire [N-1:0] w;
  initial $display("%m size=%0d bits=%0d", N, B);
endmodule"#,
        "Icarus Verilog 13.0 prints x for $size and 8 for $bits; Verilator 5.054 prints 8 for each (IEEE 1364-2005 §2.6.1).",
    ),
    (
        "a string literal given to $countones",
        r#"module top;
  localparam N = $countones("A");
  initial $display("%m N=%0d", N);
endmodule"#,
        "Icarus Verilog 13.0 rejects the string literal; Verilator 5.054 counts its two set bits (IEEE 1800 §5.9 and §20.9).",
    ),
    (
        "a string literal given to $countbits",
        r#"module top;
  localparam N = $countbits("A", '1), O = $countbits(("A"), '0), P = $countbits(4'b1011, "A"), Q = $countbits(4'b1011, ("A"));
  initial $display("%m N=%0d O=%0d P=%0d Q=%0d", N, O, P, Q);
endmodule"#,
        "Icarus Verilog 13.0 rejects the string literal (`$countbits() does not support a string argument`); Verilator 5.054 counts the bits of the unsigned constant it stands for (IEEE 1800 §5.9 and §20.9).",
    ),
    (
        "a string subscript supplies the base of an indexed part select",
        r#"module top;
            localparam string S = "AB";
            localparam [0:127] P = {65'd0, 3'b101, 60'd0};
            localparam X = P[S[0]+:2], Y = P[S[1]+:2];
            if (X == 2'b10 && Y == 2'b01) begin : bytes initial $display("%m"); end
            else begin : other initial $display("%m"); end
        endmodule"#,
        "IEEE 1800 §6.16 indexes a string by character. Verilator 5.054 selects top.bytes. Icarus Verilog 13.0 reads bits 0 and 1 and selects top.other.",
    ),
    (
        "a select after a concatenation or a replication",
        r#"module top;
            localparam [7:0] A = 8'h5A, B = 8'hA5;
            localparam bit [7:0] T = 8'h5A, U = 8'hA5;
            localparam X2 = {A, B}[9:2], X3 = {2{A}}[9:2], X5 = {A, B}[3];
            localparam NESTED = { {2{A}}[3:0], B[1:0] };
            localparam X6 = {T, U}[9+:8], X7 = {2{T}}[9+:8];
            localparam X8 = {T + 8'd0, U}[9+:8], X9 = {T[7:0], U}[9+:8], X10 = { {T, U} }[9+:8];
            if (X2 == 8'b10101001 && X3 == 8'b10010110 && X5 == 1'b0 && NESTED == 6'b101001
                && X6 == 8'b00101101 && X7 == 8'b00101101 && X8 == 8'b00101101
                && X9 == 8'b00101101 && X10 == 8'b00101101) begin : selected initial $display("%m"); end
            else begin : other initial $display("%m"); end
        endmodule"#,
        "IEEE 1800-2017 Annex A.8.1 and A.8.4 take one select after a concatenation and after a replication, which reads the operands as one unsigned vector (IEEE 1800 §11.4.12). Verilator 5.054 and iapyx both read `0` for the out-of-range bit of `[9+:8]` over two-state constants, named, computed, selected or nested. Icarus Verilog 13.0 reports a syntax error at each select.",
    ),
    (
        "unpacked array and string parameters",
        concat!(
            "module inner #(parameter logic [31:0] p [3:0] = '{1,2,3,4}, parameter string s = \"d\");\n",
            "  initial $display(\"%m p0=%0d p1=%0d p3=%0d s=%0d\", p[0], p[1], p[3], s);\n",
            "endmodule\n",
            "module top;\n",
            "  parameter logic [31:0] r [3:0] = '{5,6,7,8};\n",
            "  localparam [31:0] q [0:3] = r;\n",
            "  localparam F = q[1];\n",
            "  parameter int m [1:0][2:0] = '{'{1,2,3},'{4,5,6}};\n",
            "  localparam G = m[1][2];\n",
            "  localparam H = m[0][1];\n",
            "  parameter logic [7:0] u [4] = '{1,2,3,4};\n",
            "  parameter byte t [1:0] = '{300, -129};\n",
            "  parameter signed a_signed[2] = '{2, 3};\n",
            "  initial $display(\"%m signed_width=%0d\", $bits(a_signed[0]));\n",
            "  parameter w [1:0] = '{1, 0};\n",
            "  localparam string text = 40'h68656c6c6f;\n",
            "  localparam string from = text;\n",
            "  inner a();\n",
            "  inner #(.p(r)) b();\n",
            "  inner #(.p(q)) c();\n",
            "  inner #(.p('{17,18,19,20}), .s(\"x\")) d();\n",
            "  inner #(.p()) e();\n",
            "  inner #('{21,22,23,24}, from) g();\n",
            "  initial $display(\"top %m F=%0d G=%0d H=%0d u0=%0d u3=%0d t0=%0d t1=%0d w0=%0d w1=%0d from=%0d\", F, G, H, u[0], u[3], t[0], t[1], w[0], w[1], from);\n",
            "endmodule\n",
        ),
        "Icarus Verilog reports `sorry: unpacked array parameters are not supported yet.`, rejects an integer given to a `string` parameter and prints a `string` parameter's value as a number with `%0d`; Verilator 5.054 elaborates the program and prints its text (IEEE 1800 §6.16, §6.20.2, §6.7)",
    ),
    (
        "a constant function reads a parameter declared after it",
        concat!(
            "module leaf #(parameter N = 3, localparam D = double(N));\n",
            "  function integer double(input integer v);\n",
            "    double = v * 2 + BIAS;\n",
            "  endfunction\n",
            "  localparam BIAS = 1;\n",
            "  initial $display(\"%m N=%0d D=%0d\", N, D);\n",
            "endmodule\n",
            "module top;\n",
            "  leaf a();\n",
            "  leaf #(5) b();\n",
            "endmodule\n",
        ),
        "Icarus Verilog 13.0 rejects a constant function that reads a parameter declared after it (`Unable to bind wire/reg/memory `BIAS'`: `double' is being used as a constant function, so may only reference local variables; Check for declaration after use`); Verilator 5.054 elaborates the program and prints `D=7` and `D=11`",
    ),
    (
        "the signedness functions inside a constant function",
        concat!(
            "module top;\n",
            "  localparam [7:0] A = 8'hAB;\n",
            "  function automatic integer quotient(input [7:0] v); return $signed(v) / 3; endfunction\n",
            "  function automatic integer remainder(input [7:0] v); return $signed(v) % 3; endfunction\n",
            "  function automatic integer negative(input [7:0] v); return $signed(v) < 0; endfunction\n",
            "  function automatic integer product(input [7:0] v); return $signed(v) * 3; endfunction\n",
            "  localparam Q = quotient(A), R = remainder(A), N = negative(A), P = product(A);\n",
            "  initial $display(\"%m Q=%0d R=%0d N=%0d P=%0d\", Q, R, N, P);\n",
            "endmodule\n",
        ),
        "IEEE 1364-2005 §5.5.1 and §5.5.2 make an expression signed when each operand is, and `$signed(v)` is (§5.5.2). Verilator 5.054 and iapyx read `-28`, `-1`, `1` and `-255`. Icarus Verilog 13.0 divides, takes the remainder of and compares `$signed(v)` as unsigned inside a constant function, `1431655737`, `0` and `0`, where it reads `-28` for the same division outside one",
    ),
    (
        "a real of exactly 2**127 converted to a wider integer",
        r#"module top;
  localparam signed [199:0] P = -2.0**127, Q = 2.0**127;
  initial $display("%m P=%0d Q=%0d", P, Q);
endmodule"#,
        "Icarus Verilog 13.0 prints both as -170141183460469231731687303715884105728.",
    ),
    (
        "a NaN or an infinity converted to a two-state integer",
        r#"module top;
  localparam bit signed [199:0] T = 1.0/0.0;
  localparam bit [7:0] U = 0.0/0.0;
  initial $display("%m T=%0d U=%0d", T, U);
endmodule"#,
        "Icarus Verilog 13.0 prints x for each; a two-state type holds no x (IEEE 1800 §6.11.2).",
    ),
    (
        "the conversions between a real and its bits",
        r#"module top;
  localparam real R = -2.5;
  localparam [63:0] B = $realtobits(1.5), N = $realtobits(R), W = $realtobits(8'hFF), X = $realtobits(8'hx1);
  localparam [63:0] INTEGRAL = $realtobits(3);
  localparam [31:0] L = $realtobits(1.5);
  localparam real D = $bitstoreal(64'hC000400000000000), BACK = $bitstoreal(B);
  localparam real SCALED = $bitstoreal($realtobits(0.1)) * 10000000.0;
  initial $display("%m bits=%0d %0d %0d %0d %0d %0d", B, N, W, X, INTEGRAL, L);
  initial $display("%m reals=%0d %0d %0d", D * 8, BACK * 8, SCALED);
endmodule"#,
        "Icarus Verilog 13.0 refuses `$realtobits` and `$bitstoreal` in a parameter initializer (`Unable to evaluate parameter B value: $realtobits(1.50000)`); Verilator 5.054 reads them (IEEE 1364-2005 §17.4; IEEE 1800-2017 §20.4).",
    ),
    (
        "the array queries of arrays, of another dimension than the first, of a type, and $dimensions",
        r#"module top;
  parameter type T = logic [3:0];
  localparam [0:7] U = 8'h12;
  localparam signed [3:-4] S = 9'h1AB;
  localparam int A[0:3] = '{1, 2, 3, 4};
  localparam byte B[3:0] = '{1, 2, 3, 4};
  localparam int AA[1:2][3:4] = '{'{1, 2}, '{3, 4}};
  localparam SZ = $size(A), LF = $left(A), RT = $right(A), HI = $high(A), LO = $low(A), INC = $increment(A);
  localparam DIM = $dimensions(A), UD = $unpacked_dimensions(A), SZ2 = $size(A, 2), LF2 = $left(A, 2);
  localparam SZB = $size(B), LFB = $left(B), RTB = $right(B), DIMB = $dimensions(B);
  localparam SZAA = $size(AA), LFAA = $left(AA), SZAA2 = $size(AA, 2), LFAA2 = $left(AA, 2);
  localparam RTAA2 = $right(AA, 2), SZAA3 = $size(AA, 3), DIMAA = $dimensions(AA), UDAA = $unpacked_dimensions(AA);
  localparam SZU = $size(U), LFU = $left(U), RTU = $right(U), HIU = $high(U), LOU = $low(U), INCU = $increment(U);
  localparam SZS = $size(S), LFS = $left(S), RTS = $right(S), HIS = $high(S), LOS = $low(S);
  localparam SZT = $size(T), LFT = $left(T), RTT = $right(T), DIMT = $dimensions(T);
  localparam SZI = $size(int), LFI = $left(int), DIMI = $dimensions(int), SZL = $size(logic [5:0]), LFL = $left(logic [5:0]);
  localparam BITSI = $bits(int), BITSL = $bits(logic [5:0]), DIMD = $dimensions(U), UDD = $unpacked_dimensions(U);
  localparam WR = $left(A) + $right(A) + $size(AA, 3);
  localparam SZE = $size(A[0]), LFE = $left(A[0]), SZA1 = $size(AA[1]), LFA1 = $left(AA[1]);
  localparam SZLT = $size(8'h12), LFLT = $left(8'h12), SZ3 = $size(3), LF3 = $left(3), SZST = $size("AB");
  wire [$left(A):$right(A)] wu [0:0];
  wire [$size(AA, 3) - 1:0] w3;
  initial $display("%m a=%0d %0d %0d %0d %0d %0d %0d %0d %0d %0d", SZ, LF, RT, HI, LO, INC, DIM, UD, SZ2, LF2);
  initial $display("%m b=%0d %0d %0d %0d", SZB, LFB, RTB, DIMB);
  initial $display("%m c=%0d %0d %0d %0d %0d %0d %0d %0d", SZAA, LFAA, SZAA2, LFAA2, RTAA2, SZAA3, DIMAA, UDAA);
  initial $display("%m d=%0d %0d %0d %0d %0d %0d", SZU, LFU, RTU, HIU, LOU, INCU);
  initial $display("%m e=%0d %0d %0d %0d %0d", SZS, LFS, RTS, HIS, LOS);
  initial $display("%m f=%0d %0d %0d %0d %0d %0d %0d %0d %0d %0d %0d %0d %0d", SZT, LFT, RTT, DIMT, SZI, LFI, DIMI, SZL, LFL, BITSI, BITSL, DIMD, UDD);
  initial $display("%m g=%0d %0d %0d %0d %0d %0d %0d %0d %0d %0d", SZE, LFE, SZA1, LFA1, SZLT, LFLT, SZ3, LF3, SZST, WR);
endmodule"#,
        "Icarus Verilog 13.0 reports `sorry: unpacked array parameters are not supported yet.`; asked for a dimension other than the first it aborts (`assert: eval_tree.cc:2174: failed assertion dim == 1`), it prints `0` for `$dimensions` of a packed vector and nothing for `$unpacked_dimensions`, and it reads `$left` and `$right` of an ascending range as `[7:0]`; Verilator 5.054 reads them (IEEE 1800-2017 §20.7).",
    ),
    (
        "a real parameter read from an element of an array of reals, and a cast to real of a string parameter",
        r#"module top;
  localparam real U [0:2] = '{8'hx1, 2.5, 8'hzz};
  localparam real M = U[0], N = U[1], O = U[2];
  localparam string S = "AB";
  localparam real T = real'(S);
  initial $display("%m c=%0d %0d %0d t=%0d", M * 10, N * 10, O * 10, T * 10);
endmodule"#,
        "Icarus Verilog 13.0 reports `sorry: unpacked array parameters are not supported yet.`; Verilator 5.054 reads the elements (IEEE 1800 §6.20.2, §6.7) and the cast as the unsigned constant the string stands for (§2.6.1, §6.24.1).",
    ),
    (
        "a signed integral value with unknown bits read as a real",
        r#"module top;
  localparam real G1 = 8'sh9x, G2 = 8'shDx, G3 = 8'shx9, G4 = 8'sh8x;
  localparam real G8 = $itor(8'sh9x), G9 = real'(8'sh9x), GA = 1 ? 8'sh9x : 2.0;
  localparam real G7 = 0 + 8'sh9x;
  initial $display("%m g=%0d %0d %0d %0d %0d %0d %0d %0d", G1, G2, G3, G4, G7, G8, G9, GA);
endmodule"#,
        "Icarus Verilog 13.0 gives -0.000000 for each signed value and for `$itor`, the cast and the conditional of one, where it reads the unsigned `8'hx1` as 1; Verilator 5.054 reads the known bits with the sign of the value, -112, -48, 9 and -128, and 0 for `0 + 8'sh9x`, whose sum is all unknown (IEEE 1364-2005 §5.1.5, §5.4.1).",
    ),
    (
        "keyed, default and replicated elements of assignment patterns",
        concat!(
            "module leaf #(parameter int A[4] = '{default: 1, 1: 5}, parameter int B[4] = '{2{1, 2}}, ",
            "parameter logic [3:0] P = '{0: 1, default: 0});\n",
            "  initial $display(\"%m A=%0d %0d %0d %0d B=%0d %0d %0d %0d P=%0d\", A[0], A[1], A[2], A[3], B[0], B[1], B[2], B[3], P);\n",
            "endmodule\n",
            "module top;\n",
            "  leaf u0();\n",
            "  leaf #(.A('{0: 9, default: 3}), .B('{4{7}}), .P('{3: 1, default: 0})) u1();\n",
            "  leaf #('{0: 1, default: 2}, '{0, 0, 2{1}}, '{default: 1}) u2();\n",
            "  localparam int C[3] = '{default: 4};\n",
            "  localparam int D[0:2] = '{2: 8, 0: 6, default: 1};\n",
            "  localparam int R[2:0] = '{default: 5, 2: 1, 0: 7};\n",
            "  localparam int E[4] = '{2{2, 1}};\n",
            "  localparam byte T = '{8{1'b1}};\n",
            "  localparam int N = '{default: 1'b0};\n",
            "  localparam int G[2][2] = '{'{default: 1}, '{default: 2}};\n",
            "  localparam int M[2][2] = '{default: 5};\n",
            "  localparam int NESTED[2][2] = '{default: '{3, 7}};\n",
            "  initial $display(\"%m C=%0d %0d %0d D=%0d %0d %0d R=%0d %0d %0d E=%0d %0d %0d %0d T=%0d N=%0d G=%0d %0d %0d %0d\", ",
            "C[0], C[1], C[2], D[0], D[1], D[2], R[2], R[1], R[0], E[0], E[1], E[2], E[3], T, N, G[0][0], G[0][1], G[1][0], G[1][1]);\n",
            "  initial $display(\"%m M=%0d %0d %0d %0d NESTED=%0d %0d %0d %0d\", ",
            "M[0][0], M[0][1], M[1][0], M[1][1], NESTED[0][0], NESTED[0][1], NESTED[1][0], NESTED[1][1]);\n",
            "endmodule\n",
        ),
        "Icarus Verilog 13.0 reports a syntax error at a keyed pattern and at a replication, and does not read unpacked array parameters (`sorry: unpacked array parameters are not supported yet.`); Verilator 5.054 reads each pattern (IEEE 1800 §10.9)",
    ),
    (
        "generate case selectors and items of a real type",
        concat!(
            "module top;\n",
            "  localparam real R = 2.5, N = -1.5, Z = -0.0, M = -3.0;\n",
            "  localparam T = 3;\n",
            "  localparam [7:0] X = 8'hx5;\n",
            "  localparam signed [7:0] S = -8'sd3;\n",
            "  case (R) 2: begin : int_item initial $display(\"a %m\"); end 2.5: begin : equal initial $display(\"b %m\"); end default: begin : fell_back initial $display(\"c %m\"); end endcase\n",
            "  case (R) 2.0: begin : other initial $display(\"d %m\"); end default: begin : other_fallback initial $display(\"e %m\"); end endcase\n",
            "  case (N) -1.5: begin : negative initial $display(\"f %m\"); end default: begin : negative_fallback initial $display(\"g %m\"); end endcase\n",
            "  case (T) 2.5: begin : real_item initial $display(\"h %m\"); end 3.0: begin : whole initial $display(\"i %m\"); end default: begin : whole_fallback initial $display(\"j %m\"); end endcase\n",
            "  case (Z) 0: begin : signed_zero initial $display(\"k %m\"); end default: begin : signed_zero_fallback initial $display(\"l %m\"); end endcase\n",
            "  case (R) R: begin : itself initial $display(\"m %m\"); end endcase\n",
            "  case (1.0 / 0.0) 1.0 / 0.0: begin : infinite initial $display(\"n %m\"); end default: begin : infinite_fallback initial $display(\"o %m\"); end endcase\n",
            "  case (0.0 / 0.0) 0.0 / 0.0: begin : nan initial $display(\"p %m\"); end default: begin : nan_fallback initial $display(\"q %m\"); end endcase\n",
            "  case (R) X: begin : unknown initial $display(\"r %m\"); end default: begin : unknown_fallback initial $display(\"s %m\"); end endcase\n",
            "  case (M) S: begin : signed_item initial $display(\"t %m\"); end default: begin : signed_fallback initial $display(\"u %m\"); end endcase\n",
            "  case (S) -3.0: begin : signed_selector initial $display(\"v %m\"); end default: begin : signed_selector_fallback initial $display(\"w %m\"); end endcase\n",
            "  case (R) 5 / 2: begin : quotient initial $display(\"x %m\"); end default: begin : quotient_fallback initial $display(\"y %m\"); end endcase\n",
            "endmodule\n",
        ),
        "Icarus Verilog 13.0 rejects this program at its real selectors and reached real items. Verilator 5.054 compares them by value (IEEE 1364-2005 §12.4.3; IEEE 1800 §27.5).",
    ),
    (
        "an index of a string cut to the int of getc",
        concat!(
            "module top;\n",
            "  localparam string S = \"ab\";\n",
            "  localparam longint L = 64'h1_0000_0001;\n",
            "  localparam longint unsigned U = 64'h1_0000_0000;\n",
            "  localparam A1 = S[64'h1_0000_0001], A2 = S[64'h1_0000_0000], A3 = S[64'hxxxx_xxxx_0000_0001];\n",
            "  localparam A4 = S['1], A5 = S['0], A6 = S[64'h1_0000_0002];\n",
            "  localparam B1 = S[64'hffff_ffff], B2 = S[64'h1_ffff_ffff], B3 = S[8'hff + 8'd2];\n",
            "  localparam B4 = S[1 ? '1 : '1], B5 = S[L], B6 = S[U], B7 = S[-1], B8 = S[2];\n",
            "  initial $display(\"%m a=%0d %0d %0d %0d %0d %0d b=%0d %0d %0d %0d %0d %0d %0d %0d\", A1, A2, A3, A4, A5, A6, B1, B2, B3, B4, B5, B6, B7, B8);\n",
            "endmodule\n",
        ),
        "Icarus Verilog 13.0 reads an index of a string in a parameter initializer as one bit of the vector of the characters, `16'h6162` for `\"ab\"`, so it prints `x` for an index at or above its 16 bits. Verilator 5.054 reads the index as the `int` argument of `getc`, cut to 32 signed bits with an unbased literal as wide (IEEE 1800 §6.16, Table 6-9; §6.16.3; §5.7.1).",
    ),
];

const REJECTED: &[&str] = &[
    "module top; parameter type T = int; if (T) begin : g end endmodule\n",
    concat!(
        "module top; localparam int A[2] = '{1, 2}; localparam int B[2][3] = A;\n",
        "  if (B[0][0]) begin : g end endmodule\n",
    ),
    "module inner #(type T = int); endmodule\nmodule top; inner #(.T(8'd1)) u(); endmodule\n",
    "module inner #(type T = int); endmodule\nmodule top; inner u(); defparam u.T = 8'd1; endmodule\n",
    "module leaf #(parameter V = 2); endmodule\nmodule top; leaf #(.V(int)) a(); endmodule\n",
    "module top; parameter type T = int; localparam string s = T; endmodule\n",
    concat!(
        "module leaf(ref logic p); endmodule\n",
        "module top; logic [1:0] actual; leaf u(.p(actual)); endmodule\n",
    ),
    concat!(
        "module inner #(localparam A = 1, B = 2, parameter C = 3); endmodule\n",
        "module top; inner #(.B(9)) u(); endmodule\n",
    ),
    "module top; if (1) begin : g end if (1) begin : g end endmodule\n",
    concat!(
        "module top;\n",
        "  for (genvar i = 0; i < 1; i++) begin : g end\n",
        "  for (genvar j = 1; j < 2; j++) begin : g end\n",
        "endmodule\n",
    ),
    // Two nested loop generate constructs cannot use one genvar (§27.4),
    // for a genvar declared before the loop around and for one its header
    // declares; the generate blocks and the conditionals between the two
    // loops do not end the nesting, nor does a single item of the loop
    // around.
    concat!(
        "module top;\n",
        "  genvar i;\n",
        "  for (i = 0; i < 2; i = i + 1) begin : g\n",
        "    for (i = 0; i < 2; i = i + 1) begin : h reg q; end\n",
        "  end\n",
        "endmodule\n",
    ),
    concat!(
        "module top;\n",
        "  genvar i;\n",
        "  for (i = 0; i < 2; i = i + 1) begin : g\n",
        "    if (1) begin : c\n",
        "      for (i = 0; i < 2; i = i + 1) begin : h reg q; end\n",
        "    end\n",
        "  end\n",
        "endmodule\n",
    ),
    concat!(
        "module top;\n",
        "  genvar i;\n",
        "  for (i = 0; i < 2; i = i + 1)\n",
        "    for (i = 0; i < 2; i = i + 1) begin : h reg q; end\n",
        "endmodule\n",
    ),
    concat!(
        "module top;\n",
        "  for (genvar i = 0; i < 2; i = i + 1) begin : g\n",
        "    for (i = 0; i < 2; i = i + 1) begin : h reg q; end\n",
        "  end\n",
        "endmodule\n",
    ),
    // The same with the genvar escaped (IEEE 1800-2017 §5.6.1), in the
    // header of the loop around, in that of the nested loop, and in that of
    // a loop declaring it.
    concat!(
        "module top;\n",
        "  genvar i;\n",
        "  for (\\i = 0; \\i < 2; \\i = \\i + 1) begin : g\n",
        "    for (i = 0; i < 2; i = i + 1) begin : h reg q; end\n",
        "  end\n",
        "endmodule\n",
    ),
    concat!(
        "module top;\n",
        "  genvar \\i ;\n",
        "  for (i = 0; i < 2; i = i + 1) begin : g\n",
        "    for (\\i = 0; \\i < 2; \\i = \\i + 1) begin : h reg q; end\n",
        "  end\n",
        "endmodule\n",
    ),
    concat!(
        "module top;\n",
        "  for (genvar \\i = 0; \\i < 2; \\i = \\i + 1) begin : g\n",
        "    for (i = 0; i < 2; i = i + 1) begin : h reg q; end\n",
        "  end\n",
        "endmodule\n",
    ),
    concat!(
        "module inner #(parameter A = 1, localparam C = 2);\n",
        "endmodule\n",
        "module top; inner #(.C(1)) u(); endmodule\n",
    ),
    concat!(
        "module inner #(parameter A = 1);\n",
        "endmodule\n",
        "module top; inner #(.Z(1)) u(); endmodule\n",
    ),
    "module top; nowhere u(); endmodule\n",
    concat!(
        "module inner #(parameter A = 1, localparam C = 2);\n",
        "endmodule\n",
        "module top; inner u(); defparam u.C = 1; endmodule\n",
    ),
    concat!(
        "module inner #(parameter A);\n",
        "endmodule\n",
        "module top; inner u(); endmodule\n",
    ),
    "module top; parameter A = B, B = A; endmodule\n",
    concat!(
        "module leaf #(parameter A = 1, parameter B = 2); endmodule\n",
        "module top;\n",
        "  leaf u();\n",
        "  defparam u.A = 3;\n",
        "  defparam u.B = MISSING;\n",
        "endmodule\n",
    ),
    concat!(
        "module leaf; endmodule\n",
        "module top; leaf u(); leaf u(); endmodule\n",
    ),
    "module top; parameter P = 1; parameter P = 2; endmodule\n",
    "module top #(parameter P = 1, parameter P = 2); endmodule\n",
    concat!(
        "module leaf #(parameter A = 0); parameter B = 2; endmodule\n",
        "module top; leaf #(.B(9)) u(); endmodule\n",
    ),
    concat!(
        "module leaf #(parameter A = 0); parameter B = 2; endmodule\n",
        "module top; leaf v(); defparam v.B = 3; endmodule\n",
    ),
    concat!(
        "module top;\n",
        "  localparam a = f(3);\n",
        "  function [7:0] f;\n",
        "    input [7:0] x;\n",
        "    begin #1 f = x; end\n",
        "  endfunction\n",
        "endmodule\n",
    ),
    concat!(
        "module top;\n",
        "  localparam a = f(3);\n",
        "  reg r;\n",
        "  function [7:0] f;\n",
        "    input [7:0] x;\n",
        "    begin f = top.r + x; end\n",
        "  endfunction\n",
        "endmodule\n",
    ),
    "module top; specparam d = 5; specparam d = 6; endmodule\n",
    "module top; specparam d = 5; parameter d = 2; endmodule\n",
    "module top; localparam [15:0] P = 16'hABCD; localparam X = P[2+:0]; endmodule\n",
    "module top; localparam [15:0] P = 16'hABCD; localparam X = P[7-:0]; endmodule\n",
    "module top; localparam [15:0] P = 16'hABCD; localparam X = P[2.0+:2]; endmodule\n",
    "module leaf(input a, output y); assign y = ~a; endmodule\nmodule top; wire [3:0] a, y; leaf u[3:0] (a[1:0], y); endmodule\n",
    "module top; wire [3:0] y, a; buf b[3:0] (y, a[1:0]); endmodule\n",
    "module top; wire [1:0] y, a; and g[1:0](y, ,a); endmodule\n",
    "module top; wire [1:0] y, a; buf g[1:0](.y(y), .a(a)); endmodule\n",
    "module top; localparam [7:0] A = 8'h5A; localparam X = {0{A}}; endmodule\n",
    "module top; localparam [7:0] A = 8'h5A; localparam X = { {0{A}} }; endmodule\n",
    "module top; localparam [7:0] A = 8'h5A, B = 8'hA5; localparam X = { {0{A}}, {0{B}} }; endmodule\n",
    "module top; localparam [7:0] A = 8'h5A; localparam X = {3{ {0{A}} }}; endmodule\n",
    "module top; localparam [7:0] A = 8'h5A; localparam X = { ({0{A}}) }; endmodule\n",
    "module top; localparam X = { {0{1.5}}, 4'hF }; endmodule\n",
    "module top; localparam N = $countbits(8'b1010_1010); endmodule\n",
    "module top; localparam N = $countbits(8'b1010_1010, '1,); endmodule\n",
    "module top; localparam N = $countbits(, '1); endmodule\n",
    "module top; localparam N = $countbits(8'b1010_1010, , '1); endmodule\n",
    r#"module top; localparam W=4; if (1) begin : g
        integer W; localparam X = W'(8'hAB); initial $display("%m X=%0d", X);
    end endmodule"#,
    "module top; localparam [7:0] A = 8'hAB; localparam X = 0'(A); endmodule\n",
    "module top; localparam [7:0] A = 8'hAB; localparam X = (-4)'(A); endmodule\n",
    "module top; localparam [7:0] A = 8'hAB; localparam X = (2.5)'(A); endmodule\n",
    "module top; localparam [7:0] A = 8'hAB; localparam real W = 4.0; localparam X = W'(A); endmodule\n",
    "module top; localparam X = $signed(1.5); endmodule\n",
    "module top; localparam real R = 1.5; localparam X = $unsigned(R); endmodule\n",
    "module top; localparam [7:0] A = 8'hAB; localparam X = $signed(A, A); endmodule\n",
    "module top; localparam [7:0] A = 8'hAB; localparam X = $signed(.x(A)); endmodule\n",
    "module top; localparam real A = $ln(.x(1.0)), B = $itor(.x(1)); endmodule\n",
    "module top; parameter type T = logic [3:0]; localparam real A = $itor(T); endmodule\n",
    "module top; localparam string S = \"abc\"; localparam [63:0] B = $realtobits(S); endmodule\n",
    "module top; localparam string S = \"abc\"; localparam real D = $bitstoreal(S); endmodule\n",
    "module top; localparam type T = int; localparam X = 4'(T); endmodule\n",
    "module top; localparam int A[3] = '{1, 2}; endmodule\n",
    "module top; localparam int A[2] = '{0: 1}; endmodule\n",
    "module top; localparam logic [3:0] P = '{1, 0, 1}; endmodule\n",
    "module top; localparam logic [3:0] P = '{4: 1, default: 0}; endmodule\n",
    "module top; localparam logic V = '{1}; endmodule\n",
    "module top; localparam int A[1] = '{0: 1, default: 2 + MISSING}; endmodule\n",
    "module top; localparam unsigned U = '{1, 0}; endmodule\n",
    r#"module top; localparam string S = '{"a"}; endmodule"#,
    // A decimal number that mixes a digit with `x`, in a net declaration
    // assignment, which the lowering pass reads (IEEE 1364-2005 §2.5.1).
    "module top; wire [7:0] w = 8'd1x; endmodule\n",
    // The name of a module as a value (IEEE 1800 §23.6): a scope is no
    // object, and the instance is named only where a system task takes one.
    "module top; reg y; assign y = top; endmodule\n",
];

/// Programs Icarus Verilog refuses for their syntax and Verilator accepts.
/// The standard is with Icarus Verilog, so each is a syntax error here.
const ICARUS_SYNTAX: &[(&str, &str, &str)] = &[
    (
        "an attribute instance before a concatenation operand",
        "module top; reg b, c; reg [3:0] r; initial r = {(* k *) b, c}; endmodule\n",
        "`expression` takes an `attribute_instance` after an operator only (IEEE 1364-2005 A.8.3; the operands of a concatenation, A.8.1, are expressions); Icarus Verilog 13.0 reports a syntax error",
    ),
    (
        "an attribute instance before a replication operand",
        "module top; reg b; reg [3:0] r; initial r = {2{(* k *) b}}; endmodule\n",
        "`expression` takes an `attribute_instance` after an operator only (IEEE 1364-2005 A.8.3; the operands of a concatenation, A.8.1, are expressions); Icarus Verilog 13.0 reports a syntax error",
    ),
    (
        "an attribute instance before a bare operand",
        "module top; reg b; reg [3:0] r; initial r = (* k *) b; endmodule\n",
        "`expression` takes an `attribute_instance` after an operator only (IEEE 1364-2005 A.8.3; the operands of a concatenation, A.8.1, are expressions); Icarus Verilog 13.0 reports a syntax error",
    ),
];

/// What Verilator does with a program that writes an undefined escape.
#[derive(Clone, Copy)]
enum Verilator {
    /// Refuses it, naming the escape: `Unknown escape sequence: \d`.
    Refuses(&'static str),
    /// Accepts it and prints these lines.
    Prints(&'static str),
}

/// A program that writes an escape sequence neither standard defines (IEEE
/// 1364-2005 §2.6.1; IEEE 1800-2017 §5.9.2).
struct Undefined {
    name: &'static str,
    program: &'static str,
    /// How many times the program writes the escape.
    occurrences: usize,
    /// What Icarus Verilog 13.0 prints: it accepts the program and holds
    /// the character after the backslash, except that `\x` with no digit
    /// is `0`.
    icarus: &'static str,
    verilator: Verilator,
}

const UNDEFINED: &[Undefined] = &[
    Undefined {
        name: "`\\d` in a parameter and in an assignment",
        program: concat!(
            "module top;\n",
            "  localparam D = \"\\d\";\n",
            "  reg [15:0] r;\n",
            "  initial begin r = \"a\\db\"; $display(\"D %0d R %0d\", D, r); end\n",
            "endmodule\n",
        ),
        occurrences: 2,
        icarus: "D 100 R 25698\n",
        verilator: Verilator::Refuses("\\d"),
    },
    Undefined {
        name: "`\\x` with no hexadecimal digit",
        program: concat!(
            "module top;\n",
            "  localparam X = \"\\x\";\n",
            "  initial $display(\"X %0d\", X);\n",
            "endmodule\n",
        ),
        occurrences: 1,
        icarus: "X 0\n",
        verilator: Verilator::Refuses("\\x"),
    },
    Undefined {
        name: "`\\q` in a parameter and twice in a statement",
        program: concat!(
            "module top;\n",
            "  localparam Q = \"\\q\";\n",
            "  initial $display(\"Q %0d S %0d\", Q, \"\\q\\q\");\n",
            "endmodule\n",
        ),
        occurrences: 3,
        icarus: "Q 113 S 29041\n",
        verilator: Verilator::Refuses("\\q"),
    },
    Undefined {
        name: "`\\r`, which Verilator reads as a carriage return",
        program: concat!(
            "module top;\n",
            "  localparam R = \"\\r\";\n",
            "  initial $display(\"R %0d\", R);\n",
            "endmodule\n",
        ),
        occurrences: 1,
        icarus: "R 114\n",
        verilator: Verilator::Prints("R 13\n"),
    },
];

/// The output's lines, trimmed and sorted.
fn lines(output: &str) -> Vec<String> {
    let mut lines: Vec<String> = output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("- "))
        .map(str::to_owned)
        .collect();
    lines.sort();
    lines
}

fn ours(source: &str, language: Language) -> Result<Vec<String>, String> {
    let parsed = language.parse(source);
    if !parsed.is_ok() {
        return Err(format!("the parser reports: {}", parsed.render("top.sv")));
    }
    let files = vec![SourceFile::new("top.sv", parsed)];
    let elaborated = elaborate(files.clone(), None);
    if elaborated.has_errors() {
        return Err(format!("elaboration reports: {}", elaborated.render()));
    }
    let mut lines = probe::lines(files, None)?;
    lines.sort();
    Ok(lines)
}

fn run_iverilog(source: &Path, work: &Path, index: usize) -> Result<String, String> {
    run_iverilog_as("-g2012", source, work, index)
}

/// The compile-and-run sequence of `run_iverilog` under one generation,
/// `-g2012` or `-g2005`.
fn run_iverilog_as(
    generation: &str,
    source: &Path,
    work: &Path,
    index: usize,
) -> Result<String, String> {
    let output = work.join(format!("case{index}.vvp"));
    let compiled = Command::new("iverilog")
        .args([generation, "-s", "top", "-o"])
        .arg(&output)
        .arg(source)
        .output()
        .map_err(|error| format!("iverilog: {error}"))?;
    if !compiled.status.success() {
        return Err(format!(
            "iverilog rejected the program: {}",
            String::from_utf8_lossy(&compiled.stderr)
        ));
    }
    let run = Command::new("vvp")
        .arg(&output)
        .output()
        .map_err(|error| format!("vvp: {error}"))?;
    if !run.status.success() {
        return Err(format!(
            "vvp did not end cleanly: {}",
            String::from_utf8_lossy(&run.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&run.stdout).into_owned())
}

fn run_verilator(source: &Path, work: &Path, index: usize) -> Result<String, String> {
    run_verilator_as(None, source, work, index)
}

/// The build half of `run_verilator_as`: builds `source` with Verilator,
/// reading it as `language`, `1364-2005`, in place of the language of its
/// extension, and returns the model it built.
fn build_verilator_as(
    language: Option<&str>,
    source: &Path,
    work: &Path,
    index: usize,
) -> Result<PathBuf, String> {
    let obj = work.join(format!("obj{index}"));
    let _ = fs::remove_dir_all(&obj);
    let mut verilator = Command::new("verilator");
    verilator.args([
        "--binary",
        "--timing",
        "-Wno-fatal",
        "-Wno-lint",
        "-Wno-style",
    ]);
    if let Some(language) = language {
        verilator.args(["--default-language", language]);
    }
    let compiled = verilator
        .args(["--top-module", "top", "-o", "sim", "--Mdir"])
        .arg(&obj)
        .arg(source)
        .output()
        .map_err(|error| format!("verilator: {error}"))?;
    if !compiled.status.success() {
        return Err(format!(
            "verilator rejected the program: {}",
            String::from_utf8_lossy(&compiled.stderr)
        ));
    }
    Ok(obj.join("sim"))
}

/// The build-and-run sequence of `run_verilator`, reading the source as
/// `language`, `1364-2005`, in place of the language of its extension.
fn run_verilator_as(
    language: Option<&str>,
    source: &Path,
    work: &Path,
    index: usize,
) -> Result<String, String> {
    let model = build_verilator_as(language, source, work, index)?;
    let run = Command::new(&model)
        .output()
        .map_err(|error| format!("verilator's model: {error}"))?;
    if !run.status.success() {
        return Err(format!(
            "verilator's model did not end cleanly: {}",
            String::from_utf8_lossy(&run.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&run.stdout).into_owned())
}

fn lint(name: &str, source: &Path) -> Result<(), String> {
    let output = Command::new(name)
        .args([
            "--lint-only",
            "--timing",
            "-Wno-fatal",
            "--top-module",
            "top",
        ])
        .arg(source)
        .output()
        .map_err(|error| format!("{name}: {error}"))?;
    if output.status.success() {
        return Err(format!("{name} accepted the program"));
    }
    Ok(())
}

/// The flags either reference reads a program of `language` with, its top module
/// named `top`. A test writes out a list of its own only where the list differs
/// for a reason: another top module, or an option the test is about.
fn reference_flags(simulator: &str, language: Language) -> Vec<&'static str> {
    let (icarus, verilator) = match language {
        Language::Verilog2005 => ("-g2005", "1364-2005"),
        Language::SystemVerilog => ("-g2012", "1800-2017"),
    };
    if simulator == "iverilog" {
        vec![icarus, "-s", "top"]
    } else {
        vec![
            "--lint-only",
            "--timing",
            "--default-language",
            verilator,
            "-Wno-fatal",
            "--top-module",
            "top",
        ]
    }
}

fn reference_stderr(
    simulator: &str,
    flags: &[&str],
    source: &Path,
    model: &Path,
) -> (bool, String) {
    let mut command = Command::new(simulator);
    command.args(flags);
    if simulator == "iverilog" {
        command.arg("-o").arg(model);
    }
    let ran = command
        .arg(source)
        .output()
        .map_err(|error| format!("{simulator}: {error}"))
        .expect("run the reference");
    (
        ran.status.success(),
        String::from_utf8_lossy(&ran.stderr).into_owned(),
    )
}

/// A program of the comparison: its name, its text, its language, and the
/// reference it is not compared with, when the references disagree on it,
/// with why.
type Case<'a> = (&'a str, &'a str, Language, Option<(&'a str, &'a str)>);

#[test]
fn the_references_and_iapyx_elaborate_the_same_hierarchy_and_the_same_parameters() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "differential");
    let mut failures = Vec::new();
    // Each program with the reference it is not compared with, and why.
    let programs: Vec<Case<'_>> = PROGRAMS
        .iter()
        .map(|(name, program, language)| (*name, *program, *language, None))
        .chain(ICARUS_ONLY.iter().map(|(name, program, reason)| {
            (
                *name,
                *program,
                Language::SystemVerilog,
                Some(("verilator", *reason)),
            )
        }))
        .chain(VERILATOR_ONLY.iter().map(|(name, program, reason)| {
            (
                *name,
                *program,
                Language::SystemVerilog,
                Some(("iverilog", *reason)),
            )
        }))
        .collect();
    for (index, (name, program, language, disagreement)) in programs.iter().enumerate() {
        let source = work.path().join(format!(
            "case{index}.{}",
            if *language == Language::Verilog2005 {
                "v"
            } else {
                "sv"
            }
        ));
        fs::write(&source, program).expect("the source");
        let ours = ours(program, *language);
        eprintln!("case {index} ({name}): {ours:?}");
        for (simulator, _path, version) in &references {
            if let Some((skipped, reason)) =
                disagreement.filter(|(skipped, _)| *skipped == *simulator)
            {
                eprintln!(
                    "case {index} ({name}) against {skipped}: recorded disagreement: {reason}"
                );
                continue;
            }
            let reference = match *simulator {
                "iverilog" => run_iverilog(&source, work.path(), index),
                _ => run_verilator(&source, work.path(), index),
            };
            match (reference, &ours) {
                (Ok(reference), Ok(ours)) if lines(&reference) == **ours => {}
                (Ok(reference), Ok(ours)) => failures.push(format!(
                    "case {index} ({name}) against {simulator} {version}: iapyx {ours:?}, reference {:?}",
                    lines(&reference)
                )),
                (Err(error), _) => failures.push(format!("case {index} ({name}) against {simulator} {version}: {error}")),
                (Ok(_), Err(error)) => failures.push(format!("case {index} ({name}): iapyx: {error}")),
            }
        }
        if let Err(error) = &ours {
            failures.push(format!("case {index} ({name}): iapyx: {error}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_references_and_iapyx_reject_the_same_bad_elaboration() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "rejected");
    let mut failures = Vec::new();
    for (index, program) in REJECTED.iter().enumerate() {
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        match ours(program, Language::SystemVerilog) {
            Err(error) if !error.starts_with("the parser") => {}
            Err(error) => failures.push(format!(
                "rejected case {index}: iapyx reports a parse error: {error}"
            )),
            Ok(lines) => failures.push(format!(
                "rejected case {index}: iapyx accepted the program: {lines:?}"
            )),
        }
        for (simulator, _path, _) in &references {
            let rejected: Result<(), String> = match *simulator {
                "iverilog" => run_iverilog(&source, work.path(), index)
                    .map_or(Ok(()), |_| Err("iverilog accepted the program".to_owned())),
                _ => lint("verilator", &source),
            };
            if let Err(error) = rejected {
                failures.push(format!(
                    "rejected case {index} against {simulator}: {error}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Each element matches the `int` key (IEEE 1800-2017 §10.9.2). Neither
/// pinned reference reads an array assignment pattern with a type key.
#[test]
fn a_type_key_initializes_an_array_parameter_where_the_references_refuse_it() {
    let program = r#"module top;
  localparam int A[1:0] = '{int: 7};
  initial $display("%m %0d %0d", A[1], A[0]);
endmodule"#;
    assert_eq!(ours(program, Language::SystemVerilog).unwrap(), ["top 7 7"]);
    let work = Scratch::new("iapyx-elab", "array-parameter-type-key");
    let source = work.path().join("top.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _, version) in references() {
        let (flags, reason): (&[&str], _) = if simulator == "iverilog" {
            (&["-g2012"], "syntax error")
        } else {
            (
                &["--lint-only"],
                "Data-type key in array assignment pattern",
            )
        };
        let (accepted, printed) =
            reference_stderr(simulator, flags, &source, &work.path().join("top.vvp"));
        assert!(
            !accepted && printed.contains(reason),
            "{simulator} {version}: {printed}"
        );
    }
}

/// An ANSI-style header may write a port as `direction .name(expr)`, which
/// names the port apart from the object it binds (IEEE 1800 §23.2.2.1/2).
/// Icarus Verilog 13.0 refuses the form with a syntax error in the port
/// declarations and Verilator 5.054 with `Unsupported: complex ports`.
/// Elaboration reads no such binding either: it reports the port at its
/// declaration, and the design is incomplete. `elaboration-coverage.md`
/// records the three.
#[test]
fn an_ansi_port_named_apart_from_its_object_is_refused_as_the_references_refuse_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "ansi-port-apart");
    let program = "module leaf(input .EXT(sig));\nendmodule\n";
    let source = work.path().join("case0.sv");
    let model = work.path().join("case0.vvp");
    fs::write(&source, program).expect("the source");
    let parsed = Language::SystemVerilog.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let changed = "reads an ANSI-style port written `input .EXT(sig)` otherwise than \
                  docs/elaboration-coverage.md records; make the record again";
    assert_eq!(
        elaborated.render(),
        "top.sv:1:13: error: the ANSI-style port `input .EXT( ... )` with a name apart \
         from its object (IEEE 1364-2005 §12.3; IEEE 1800 clause 23) is not elaborated \
         yet\n",
        "iapyx {changed}"
    );
    assert!(!elaborated.design.is_complete(), "iapyx {changed}");
    for (simulator, _path, version) in &references {
        let (flags, expected): (&[&str], &[&str]) = if *simulator == "iverilog" {
            (
                &["-g2012"],
                &["syntax error", "Errors in port declarations."],
            )
        } else {
            (
                &[
                    "--lint-only",
                    "--timing",
                    "-Wno-fatal",
                    "--top-module",
                    "leaf",
                ],
                &[":1:19: Unsupported: complex ports"],
            )
        };
        let (accepted, printed) = reference_stderr(simulator, flags, &source, &model);
        assert!(
            !accepted && expected.iter().all(|text| printed.contains(text)),
            "{simulator} {version} {changed}: {printed}"
        );
    }
}

/// "Positional and named module port connections shall not be mixed in the
/// same module instantiation" (IEEE 1800 §23.3.2). Icarus Verilog 13.0
/// refuses `leaf u(p, .b(q), .y(r))` with a syntax error in the instance
/// port expressions, and Verilator 5.050, the unpinned local release, with
/// `Mixing positional and .*/named instantiation connection`, measured on
/// 2026-12-22; `tools/oracle/pins.toml` pins 5.054, which the
/// `pinned-oracles` job runs. Elaboration reports the first connection
/// written in the other form than the first, and refuses the design.
#[test]
fn positional_and_named_connections_mixed_are_refused_as_the_references_refuse_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "mixed-connections");
    let program = concat!(
        "module leaf(input logic a, input logic b, output logic y);\n",
        "endmodule\n",
        "module top;\n",
        "  logic p, q, r;\n",
        "  leaf u(p, .b(q), .y(r));\n",
        "endmodule\n",
    );
    let source = work.path().join("case0.sv");
    let model = work.path().join("case0.vvp");
    fs::write(&source, program).expect("the source");
    let parsed = Language::SystemVerilog.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let changed = "reads an instantiation that mixes positional and named connections \
                   otherwise than docs/elaboration-coverage.md records; make the record again";
    assert_eq!(
        elaborated.render(),
        "top.sv:5:13: error: positional and named port connections shall not be mixed in \
         one instantiation of `leaf`\n",
        "iapyx {changed}"
    );
    for (simulator, _path, version) in &references {
        let expected: &[&str] = if *simulator == "iverilog" {
            &[
                "case0.sv:5: syntax error",
                "error: Syntax error in instance port expression(s).",
            ]
        } else {
            &[
                "case0.sv:5:",
                "Mixing positional and .*/named instantiation connection",
            ]
        };
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
        assert!(
            !accepted && expected.iter().all(|text| printed.contains(text)),
            "{simulator} {version} {changed}: {printed}"
        );
    }
}

/// "The .* token shall appear at most once in a list of port connections"
/// (IEEE 1800-2017 Annex A, footnote 29, on `list_of_port_connections` in
/// A.4.1.1), and "The .* token can only appear at most once in the port
/// list" (§23.3.2.4). Verilator 5.054 refuses each `.*` after the first
/// where it is written, with `Duplicate .* in an instance`, and Icarus
/// Verilog 13.0 accepts the list, measured on 2026-12-22 with the pinned
/// releases. The standard is with Verilator: elaboration reports each `.*`
/// after the first at the position Verilator reports it, and
/// `elaboration-coverage.md` records the disagreement. Both references and
/// elaboration read the one `.*`.
#[test]
fn a_repeated_wildcard_connection_is_refused_as_verilator_refuses_it_where_icarus_accepts_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "repeated-wildcard");
    let changed = "reads a `.*` repeated in the connections of an instance otherwise than \
                   docs/elaboration-coverage.md records; make the record again";
    // The connections of the instance, and where each `.*` after the first
    // is written.
    let lists: [(&str, &[&str]); 4] = [
        (".*", &[]),
        (".*, .*", &["5:14"]),
        (".*, .a(a), .*", &["5:21"]),
        (".*, .*, .*", &["5:14", "5:18"]),
    ];
    for (index, (written, refused)) in lists.into_iter().enumerate() {
        let program = format!(
            "module leaf(input logic a, input logic b);\nendmodule\nmodule top;\n  logic a, b;\n  \
             leaf u({written});\nendmodule\n"
        );
        let source = work.path().join(format!("case{index}.sv"));
        let model = work.path().join(format!("case{index}.vvp"));
        fs::write(&source, &program).expect("the source");
        let parsed = Language::SystemVerilog.parse(&program);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let expected: String = refused
            .iter()
            .map(|at| {
                format!(
                    "top.sv:{at}: error: `.*` shall appear at most once in the port \
                     connections of an instance of `leaf`\n"
                )
            })
            .collect();
        assert_eq!(
            elaborated.render(),
            expected,
            "`{written}`: iapyx {changed}"
        );
        for (simulator, _path, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            let as_recorded = if *simulator == "iverilog" || refused.is_empty() {
                accepted
            } else {
                !accepted
                    && refused.iter().all(|at| {
                        printed
                            .contains(&format!("case{index}.sv:{at}: Duplicate .* in an instance"))
                    })
            };
            assert!(
                as_recorded,
                "`{written}`: {simulator} {version} {changed}: {printed}"
            );
        }
    }
}

/// Elaborates `program` read as IEEE 1800 and fails unless its only errors
/// are `occurrences` reports of `Code::Literal` whose message starts with
/// `prefix`.
fn reports(program: &str, prefix: &str, occurrences: usize) -> Result<(), String> {
    let parsed = Language::SystemVerilog.parse(program);
    if !parsed.is_ok() {
        return Err(format!("the parser reports: {}", parsed.render("top.sv")));
    }
    let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let errors: Vec<_> = elaborated
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect();
    if errors.len() != occurrences
        || errors.iter().any(|diagnostic| {
            diagnostic.code != Code::Literal || !diagnostic.message.starts_with(prefix)
        })
    {
        return Err(format!(
            "{occurrences} reports of `{prefix}` expected; elaboration reports: {}",
            elaborated.render()
        ));
    }
    Ok(())
}

#[test]
fn an_undefined_escape_is_reported_once_and_what_each_reference_holds_is_pinned() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "undefined");
    let mut failures = Vec::new();
    for (
        index,
        Undefined {
            name,
            program,
            occurrences,
            icarus,
            verilator,
        },
    ) in UNDEFINED.iter().enumerate()
    {
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        if let Err(problem) = reports(program, "unknown escape sequence", *occurrences) {
            failures.push(format!("undefined case {index} ({name}): iapyx: {problem}"));
        }
        for (simulator, _path, version) in &references {
            let reference = match *simulator {
                "iverilog" => run_iverilog(&source, work.path(), index),
                _ => run_verilator(&source, work.path(), index),
            };
            let problem = match reference {
                Ok(output) if *simulator == "iverilog" && lines(&output) == lines(icarus) => None,
                Ok(output) if *simulator == "iverilog" => Some(format!(
                    "recorded {icarus:?}, printed {:?}",
                    lines(&output)
                )),
                Ok(output) => match verilator {
                    Verilator::Prints(expected) if lines(&output) == lines(expected) => None,
                    Verilator::Prints(expected) => Some(format!(
                        "recorded {expected:?}, printed {:?}",
                        lines(&output)
                    )),
                    Verilator::Refuses(escape) => Some(format!(
                        "accepted the program; `Unknown escape sequence: {escape}` recorded: {output:?}"
                    )),
                },
                Err(error) if *simulator == "iverilog" => Some(error),
                // Verilator stops at the program's first undefined escape.
                Err(error) => match verilator {
                    Verilator::Refuses(escape)
                        if error.contains(&format!("Unknown escape sequence: {escape}")) =>
                    {
                        None
                    }
                    Verilator::Prints(expected) => {
                        Some(format!("recorded {expected:?}; {error}"))
                    }
                    Verilator::Refuses(_) => Some(error),
                },
            };
            if let Some(problem) = problem {
                failures.push(format!(
                    "undefined case {index} ({name}) against {simulator} {version}: {problem}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_syntax_error_icarus_verilog_makes_and_verilator_does_not_is_made_here_too() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "syntax");
    let mut failures = Vec::new();
    for (index, (name, program, reason)) in ICARUS_SYNTAX.iter().enumerate() {
        let source = work.path().join(format!("case{index}.v"));
        fs::write(&source, program).expect("the source");
        match ours(program, Language::Verilog2005) {
            Err(error) if error.starts_with("the parser") => {}
            Err(error) => failures.push(format!(
                "syntax case {index} ({name}): iapyx reports an elaboration error: {error}"
            )),
            Ok(lines) => failures.push(format!(
                "syntax case {index} ({name}): iapyx accepted the program: {lines:?}"
            )),
        }
        for (simulator, _path, _) in &references {
            let recorded: Result<(), String> = match *simulator {
                "iverilog" => run_iverilog(&source, work.path(), index)
                    .map_or(Ok(()), |_| Err("iverilog accepted the program".to_owned())),
                _ => match lint("verilator", &source) {
                    Err(_) => Ok(()),
                    Ok(()) => Err("verilator rejected the program".to_owned()),
                },
            };
            if let Err(error) = recorded {
                failures.push(format!(
                    "syntax case {index} ({name}) against {simulator}: {error}; recorded disagreement: {reason}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A header of port declarations takes no concatenation: each of its ports
/// is a declaration or `dir .name(expr)` (IEEE 1800 §23.2.2, A.2.1.2), and a
/// concatenation is a port of a header of names. Icarus Verilog 13.0
/// refuses `module m(input a, {b, c});` with a syntax error and Verilator
/// 5.054 reads it. Elaboration follows the standard and Icarus Verilog: the
/// concatenation is reported where it stands, and the design is incomplete.
/// `elaboration-coverage.md` records the disagreement.
#[test]
fn a_concatenation_in_a_header_of_port_declarations_is_reported_as_icarus_refuses_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "header-concatenation");
    let program = "module m(input a, {b, c});\nendmodule\n";
    let source = work.path().join("case0.sv");
    let model = work.path().join("case0.vvp");
    fs::write(&source, program).expect("the source");
    let parsed = Language::SystemVerilog.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let changed = "reads a concatenation in a header of port declarations otherwise than \
                  docs/elaboration-coverage.md records; make the record again";
    assert_eq!(
        elaborated.render(),
        "top.sv:1:19: error: a concatenated port expression (IEEE 1364-2005 §12.3; IEEE 1800 \
         clause 23) is not elaborated yet\n",
        "iapyx {changed}"
    );
    assert!(!elaborated.design.is_complete(), "iapyx {changed}");
    for (simulator, _path, version) in &references {
        let (flags, refused): (&[&str], bool) = if *simulator == "iverilog" {
            (&["-g2012"], true)
        } else {
            (
                &["--lint-only", "--timing", "-Wno-fatal", "--top-module", "m"],
                false,
            )
        };
        let (accepted, printed) = reference_stderr(simulator, flags, &source, &model);
        if refused {
            assert!(
                !accepted
                    && printed.contains("syntax error")
                    && printed.contains("Errors in port declarations."),
                "iverilog {version} {changed}: {printed}"
            );
        } else {
            assert!(accepted, "verilator {version} {changed}: {printed}");
        }
    }
}

/// A decimal number writes one `x` or `z` digit, and underscores after it:
/// `[ size ] decimal_base x_digit { _ }`, and the same with `z_digit` (IEEE
/// 1364-2005 Annex A.8.7; IEEE 1800-2017 Annex A.8.7). A second such digit
/// is in neither production. Icarus Verilog 13.0 refuses `8'dzz`, `8'dz_z`,
/// `8'dxx` and `8'd?z` with a syntax error and Verilator 5.054 reads each.
/// Elaboration follows the standard and Icarus Verilog: each is reported at
/// the literal, in a net declaration assignment, which the lowering pass
/// reads, and in a parameter, which the constant evaluator reads. All three
/// read `8'dz` and `8'dz_`, which the grammar has, in both places.
/// `elaboration-coverage.md` records the disagreement.
#[test]
fn a_decimal_number_with_a_second_x_or_z_digit_is_refused_as_icarus_refuses_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "decimal-second-xz");
    let changed = "reads a decimal number with a second `x` or `z` digit otherwise than \
                   docs/elaboration-coverage.md records; make the record again";
    let refusal = "a decimal number may not have more than one `x` or `z` digit";
    let mut failures = Vec::new();
    let literals = [
        ("8'dzz", true),
        ("8'dz_z", true),
        ("8'dxx", true),
        ("8'd?z", true),
        ("8'dz", false),
        ("8'dz_", false),
    ];
    for (index, (literal, refused)) in literals.into_iter().enumerate() {
        for (place, program, at) in [
            (
                "net",
                format!("module top; wire [7:0] w = {literal}; endmodule\n"),
                "1:28",
            ),
            (
                "parameter",
                format!("module top; localparam [7:0] P = {literal}; endmodule\n"),
                "1:34",
            ),
        ] {
            let source = work.path().join(format!("{place}{index}.sv"));
            let model = work.path().join(format!("{place}{index}.vvp"));
            fs::write(&source, &program).expect("the source");
            let parsed = Language::SystemVerilog.parse(&program);
            assert!(parsed.is_ok(), "`{literal}`: {}", parsed.render("top.sv"));
            let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
            let expected = if refused {
                format!("top.sv:{at}: error: {refusal}\n")
            } else {
                String::new()
            };
            if elaborated.render() != expected {
                failures.push(format!(
                    "iapyx {changed}: `{literal}` as a {place}: {:?}",
                    elaborated.render()
                ));
            }
            for (simulator, _path, version) in &references {
                let flags = reference_flags(simulator, Language::SystemVerilog);
                let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
                // Icarus Verilog alone refuses the second digit.
                let recorded = if refused && *simulator == "iverilog" {
                    !accepted && printed.contains("syntax error")
                } else {
                    accepted
                };
                if !recorded {
                    failures.push(format!(
                        "{simulator} {version} {changed}: `{literal}` as a {place}: {printed}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// An underscore in the number of a time literal, `1_000ns` and `1_0.2_5ns`
/// (IEEE 1800-2017 §5.8, A.8.4; §5.7.1, A.8.7): `time_literal` writes
/// `unsigned_number time_unit` or `fixed_point_number time_unit`, and each
/// of the numbers is decimal digits with an underscore between two of them.
/// Icarus Verilog 13.0 refuses each with `Invalid timeunit constant ('_' is
/// not supported).` and Verilator 5.054 reads it. Elaboration follows the
/// standard and Verilator: the underscore is ignored, and all three print
/// the same for the numbers written without it. `elaboration-coverage.md`
/// records the disagreement.
#[test]
fn an_underscore_in_the_number_of_a_time_literal_is_read_as_verilator_reads_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "time-literal-underscore");
    let changed = "reads an underscore in the number of a time literal otherwise than \
                   docs/elaboration-coverage.md records; make the record again";
    let refusal = "Invalid timeunit constant ('_' is not supported).";
    let printed = ["top P=1000 Q=1025"];
    let module = |p: &str, q: &str| {
        format!(
            "module top;\n  timeunit 1ns; timeprecision 1ps;\n  \
             localparam real P = {p}, Q = {q};\n  \
             initial $display(\"%m P=%0d Q=%0d\", P, Q * 100);\nendmodule\n"
        )
    };
    // Each program, and whether Icarus Verilog 13.0 reads it.
    let programs = [
        (module("1_000ns", "1_0.2_5ns"), false),
        (module("1000ns", "10.25ns"), true),
    ];
    let mut failures = Vec::new();
    for (index, (program, icarus_reads)) in programs.into_iter().enumerate() {
        match ours(&program, Language::SystemVerilog) {
            Ok(found) if found == printed => {}
            found => failures.push(format!("iapyx {changed}: {found:?}")),
        }
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &program).expect("the source");
        for (simulator, _path, version) in &references {
            let found = if *simulator == "iverilog" {
                match run_iverilog(&source, work.path(), index) {
                    Ok(output) if icarus_reads && lines(&output) == printed => Ok(()),
                    // What is refused is the underscore, as the message says.
                    Err(error) if !icarus_reads && error.contains(refusal) => Ok(()),
                    found => Err(format!(
                        "was expected to {}: {found:?}",
                        if icarus_reads { "read it" } else { "refuse it" }
                    )),
                }
            } else {
                match run_verilator(&source, work.path(), index) {
                    Ok(output) if lines(&output) == printed => Ok(()),
                    found => Err(format!("was expected to read it: {found:?}")),
                }
            };
            if let Err(error) = found {
                failures.push(format!("{simulator} {version} {changed}: {error}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn an_earlier_specparam_supplies_a_cast_width() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "specparam-cast-width");
    let source = work.path().join("top.sv");
    for width in ["W", "(W)"] {
        let program = format!(
            "module top;\n  specparam W = 4;\n  specparam X = {width}'(8'hAB);\n  \
             initial $display(\"%m X=%0d\", X);\nendmodule\n"
        );
        fs::write(&source, &program).expect("the source");
        assert_eq!(
            ours(&program, Language::SystemVerilog).unwrap(),
            ["top X=11"],
            "{width}"
        );
        for (simulator, _, version) in &references {
            match *simulator {
                "iverilog" => assert_eq!(
                    lines(&run_iverilog(&source, work.path(), 0).unwrap()),
                    ["top X=11"],
                    "{simulator} {version}, {width}"
                ),
                _ => lint("verilator", &source).expect("Verilator rejects the specparam width"),
            }
        }
    }
}

/// A specparam gives a delay or a timing check its value, and a parameter
/// does not take its value from it (IEEE 1800 §6.20.2, §6.20.5). Verilator
/// 5.054 rejects the read and Icarus Verilog 13.0 compiles the program with
/// a warning, which is the disagreement `elaboration-coverage.md` records.
/// Elaboration rejects it where the specparam is read, in a parameter of a
/// module and in a parameter a block declares, whose value is a constant
/// expression as well.
#[test]
fn a_specparam_read_by_a_parameter_is_rejected_as_verilator_rejects_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "specparam");
    let programs = [
        (
            concat!(
                "module leaf #(parameter n = 1); initial $display(\"%m n=%0d\", n); endmodule\n",
                "module top;\n",
                "  specparam delay = 50;\n",
                "  localparam l = delay;\n",
                "  leaf #(delay + 2) u();\n",
                "endmodule\n",
            ),
            [
                "top.sv:4:18: error: `delay` is a specparam",
                "top.sv:5:10: error: `delay` is a specparam",
            ]
            .as_slice(),
        ),
        (
            concat!(
                "module top;\n",
                "  specparam delay = 50;\n",
                "  initial begin : blk\n",
                "    localparam l = delay + 2;\n",
                "    $display(\"%m l=%0d\", l);\n",
                "  end\n",
                "endmodule\n",
            ),
            ["top.sv:4:20: error: `delay` is a specparam"].as_slice(),
        ),
    ];
    for (index, (program, at)) in programs.iter().enumerate() {
        let source = work.path().join(format!("case{index}.sv"));
        let model = work.path().join(format!("case{index}.vvp"));
        fs::write(&source, program).expect("the source");
        let Err(error) = ours(program, Language::SystemVerilog) else {
            panic!("iapyx accepted a program that reads a specparam in a parameter");
        };
        for at in at.iter() {
            assert!(error.contains(at), "{at} is not in:\n{error}");
        }
        for (simulator, _path, version) in &references {
            // What each reference prints for the program, so that a moved pin
            // which changes either reading makes the record be written again.
            let expected = match *simulator {
                "iverilog" => "is being used in a constant expression",
                _ => "Expecting expression to be constant",
            };
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            assert!(
                accepted == (*simulator == "iverilog") && printed.contains(expected),
                "{simulator} {version} reads the program otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {printed}"
            );
        }
    }
}

/// A control bit of `$countbits` is one of `'0`, `'1`, `'x` and `'z` (IEEE
/// 1800-2017 §20.9), not a real. Icarus Verilog 13.0 rejects a real control
/// bit and Verilator 5.054 converts it to an integer, which is the
/// disagreement `elaboration-coverage.md` records. Elaboration rejects it
/// where the control bit is written.
#[test]
fn a_real_control_bit_of_countbits_is_rejected_as_icarus_rejects_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "countbits");
    let program = concat!(
        "module top;\n",
        "  localparam [7:0] v = 8'b0000_0001;\n",
        "  localparam n = $countbits(v, 1.5);\n",
        "  initial $display(\"%m n=%0d\", n);\n",
        "endmodule\n",
    );
    // The references also print `n` at elaboration, which shows the control
    // bit each of them selects; iapyx stops at the control bit before.
    let reference_program = program.replace("endmodule", "  $info(\"N=%0d\", n);\nendmodule");
    let source = work.path().join("case0.sv");
    let model = work.path().join("case0.vvp");
    fs::write(&source, reference_program).expect("the source");
    let Err(error) = ours(program, Language::SystemVerilog) else {
        panic!("iapyx accepted a real control bit of `$countbits`");
    };
    assert!(
        error.contains("top.sv:3:32: error: `$countbits` requires a control bit: '0, '1, 'x or 'z"),
        "{error}"
    );
    for (simulator, _path, version) in &references {
        // What each reference does with the program, so that a moved pin
        // which changes either reading makes the record be written again.
        let (accepts, expected) = match *simulator {
            "iverilog" => (false, "Unable to evaluate parameter n value"),
            _ => (
                true,
                // The operand has one one and seven zeros, so `N=7` shows
                // that the converted real selects the zeros.
                "N=7",
            ),
        };
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
        assert!(
            accepted == accepts && printed.contains(expected),
            "{simulator} {version} reads the program otherwise than \
             docs/elaboration-coverage.md records; make the record again: {printed}"
        );
    }
}

/// A system function name is case-sensitive (IEEE 1800-2017 §5.6.3). Icarus
/// Verilog 13.0 and Verilator 5.054 each reject a constant system function
/// written in another case, in a parameter initializer and inside a constant
/// function, as `elaboration-coverage.md` records. Elaboration rejects each
/// at the call and keeps the spelling as written.
#[test]
fn a_system_function_name_in_another_case_is_rejected_as_the_references_reject_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "mis-cased");
    let mut failures = Vec::new();
    let mut index = 0;
    for call in [
        "$COUNTONES(v)",
        "$BITS(v)",
        "$CLOG2(8)",
        "$SIZE(v)",
        "$RTOI(1.2)",
        "$SIGNED(v)",
        "$LN(1)",
    ] {
        let written = call.split('(').next().expect("the name");
        let meant = written.to_ascii_lowercase();
        for (form, in_function, program, ours_at) in [
            (
                "a parameter initializer",
                false,
                format!(
                    "module top;\n  localparam [7:0] v = 8'h42;\n  localparam n = {call};\n\
                     initial $display(\"%m n=%0d\", n);\nendmodule\n"
                ),
                // The typing evaluator reads the call in either form, and
                // names the function meant in its own words (IEEE 1800-2017
                // §5.6.3: a system function is named as written).
                format!(
                    "top.sv:3:18: error: `{written}` is not a system function; did you mean `{meant}`?"
                ),
            ),
            (
                "a constant function",
                true,
                format!(
                    "module top;\n  localparam [7:0] v = 8'h42;\n\
                     function automatic int f(input [7:0] x);\n    return {};\n  endfunction\n\
                     localparam n = f(v);\n  initial $display(\"%m n=%0d\", n);\nendmodule\n",
                    call.replace("(v)", "(x)")
                ),
                format!(
                    "top.sv:4:12: error: `{written}` is not a system function; did you mean `{meant}`?"
                ),
            ),
        ] {
            let source = work.path().join(format!("case{index}.sv"));
            let model = work.path().join(format!("case{index}.vvp"));
            index += 1;
            fs::write(&source, &program).expect("the source");
            match ours(&program, Language::SystemVerilog) {
                Err(error) if error.contains(&ours_at) => {}
                Err(error) => failures.push(format!(
                    "{call} in {form}: iapyx reports otherwise: {error}"
                )),
                Ok(lines) => failures.push(format!(
                    "{call} in {form}: iapyx accepted the program: {lines:?}"
                )),
            }
            for (simulator, _path, version) in &references {
                // What each reference prints for the program, so that a moved
                // pin which changes either reading makes the record be
                // written again.
                let expected = if *simulator == "iverilog" {
                    if in_function {
                        format!(
                            "{written} is not a built-in function, so cannot be used in a \
                             constant function"
                        )
                    } else {
                        "Unable to evaluate parameter n value".to_owned()
                    }
                } else {
                    format!("Unsupported or unknown PLI call: '{written}'")
                };
                let flags = reference_flags(simulator, Language::SystemVerilog);
                let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
                if accepted || !printed.contains(&expected) {
                    failures.push(format!(
                        "{call} in {form} against {simulator} {version}: expected a rejection \
                         with `{expected}`: {printed}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A system task is a statement and returns no value (IEEE 1364-2005
/// clause 17; IEEE 1800 clauses 20 and 21), as a task of the design does:
/// its call stands where A.6.9 puts a subroutine call statement, and an
/// expression has nothing to take from it. The references disagree on
/// where that leaves a call written in an expression, as
/// `elaboration-coverage.md` records. Verilator 5.054 refuses each with a
/// syntax error at the call, read as 1364-2005 and as 1800-2017, and
/// ignores the specify block one stands in, warning `SPECIFYIGN`. Icarus
/// Verilog 13.0 refuses the call in a continuous assignment, where it looks
/// the name up as a system function, and in the condition of a module path
/// under `-gspecify`, where it then stops on an assertion of its own; it
/// reads the call in a procedural statement without a diagnostic. A system
/// task called as a statement and a system function in an expression are
/// read by both. Elaboration reports each call in an expression once, at
/// the call, in both languages.
#[test]
fn a_system_task_called_in_an_expression_is_reported_once_as_the_references_are_pinned() {
    const TASK: &str = "is a system task and cannot be called in an expression";
    /// Whether a reference reads the program, and what it prints.
    type Reading = (bool, &'static str);
    const READ: Reading = (true, "");
    const UNDEFINED: Reading = (false, "not defined in system table or SFT file(s).");
    const IGNORED: Reading = (true, "SPECIFYIGN");
    let at = |line: usize, column: usize, name: &str| {
        format!("top.sv:{line}:{column}: error: `{name}` {TASK}")
    };
    // The program, what elaboration reports, Icarus Verilog 13.0 and
    // Verilator 5.054; the third reads its specify block in Icarus Verilog
    // under `-gspecify` alone.
    let cases: [(&str, String, Reading, Reading); 5] = [
        (
            "module top(input d, output q);\n  assign q = $display(d);\nendmodule\n",
            at(2, 14, "$display"),
            UNDEFINED,
            (false, "syntax error, unexpected $display"),
        ),
        (
            "module top(input d);\n  initial if ($display(d)) ;\nendmodule\n",
            at(2, 15, "$display"),
            READ,
            (false, "syntax error, unexpected $display"),
        ),
        (
            concat!(
                "module top(input d, clk, output q);\n  specify\n",
                "    if ($display(d)) (d => q) = 1;\n  endspecify\nendmodule\n",
            ),
            at(3, 9, "$display"),
            (false, "failed assertion"),
            IGNORED,
        ),
        (
            "module top(output q);\n  assign q = $finish;\nendmodule\n",
            at(2, 14, "$finish"),
            UNDEFINED,
            (false, "syntax error, unexpected $finish"),
        ),
        (
            concat!(
                "module top(input d, output [63:0] q);\n  initial $display(d);\n",
                "  assign q = $time;\nendmodule\n",
            ),
            String::new(),
            READ,
            READ,
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "system-task-call");
    let mut failures = Vec::new();
    for (index, (program, error, icarus, verilator)) in cases.iter().enumerate() {
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            match (error.is_empty(), ours(program, language)) {
                (true, Ok(_)) => {}
                (true, Err(reported)) => failures.push(format!(
                    "case {index} read as {language:?}: iapyx reports: {reported}"
                )),
                (false, Err(reported))
                    if reported.matches(": error: ").count() == 1 && reported.contains(error) => {}
                (false, Err(reported)) => failures.push(format!(
                    "case {index} read as {language:?}: iapyx reports {reported:?}, wanted \
                     `{error}` alone"
                )),
                (false, Ok(lines)) => failures.push(format!(
                    "case {index} read as {language:?}: iapyx accepted the program: {lines:?}"
                )),
            }
        }
        let source = work.path().join(format!("case{index}.v"));
        fs::write(&source, program).expect("the source");
        let model = work.path().join(format!("case{index}.vvp"));
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            for (simulator, _path, version) in &references {
                let mut flags = reference_flags(simulator, language);
                if *simulator == "iverilog" && icarus.1 == "failed assertion" {
                    flags.push("-gspecify");
                }
                let (reads, prints) = if *simulator == "iverilog" {
                    *icarus
                } else {
                    *verilator
                };
                let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
                if accepted != reads || !printed.contains(prints) {
                    failures.push(format!(
                        "case {index} read as {language:?}: {simulator} {version} reads the \
                         program otherwise than docs/elaboration-coverage.md records, which \
                         expects it to {} and to print `{prints}`; make the record again: \
                         {printed}",
                        if reads { "read it" } else { "refuse it" },
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A signing cast keeps the state its operand contributes to an enclosing
/// operator (IEEE 1800-2017 §6.24.1, §11.3.4). iapyx retains its computed
/// state rule for known literals inside operators, matching Verilator 5.054
/// for this probe. Icarus Verilog 13.0 reads the out-of-range bits as x.
#[test]
fn signing_casts_contribute_one_operand_state_in_both_scopes() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "signing-cast-state");
    let program = r#"module top;
  localparam bit [7:0] A = 8'h5a;
  localparam P = !(signed'(A + 8'd0)), U = !(unsigned'(A + 8'd0));
  localparam Q = {P,P}, V = {U,U};
  function automatic logic signed_fn();
    localparam P = !(signed'(A + 8'd0));
    localparam Q = {P,P};
    return Q[9];
  endfunction
  function automatic logic unsigned_fn();
    localparam U = !(unsigned'(A + 8'd0));
    localparam V = {U,U};
    return V[9];
  endfunction
  localparam logic [(Q[9] === 1'b0 ? 2 : 1):0] module_signed = '0;
  localparam logic [(signed_fn() === 1'b0 ? 2 : 1):0] function_signed = '0;
  localparam logic [(V[9] === 1'b0 ? 2 : 1):0] module_unsigned = '0;
  localparam logic [(unsigned_fn() === 1'b0 ? 2 : 1):0] function_unsigned = '0;
  initial $display("%m %0d %0d %0d %0d", $bits(module_signed), $bits(function_signed),
                   $bits(module_unsigned), $bits(function_unsigned));
endmodule"#;
    assert_eq!(
        ours(program, Language::SystemVerilog).unwrap(),
        ["top 3 3 3 3"]
    );
    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _, version) in &references {
        let (printed, expected) = if *simulator == "iverilog" {
            (run_iverilog(&source, work.path(), 0), "top 2 2 2 2")
        } else {
            (run_verilator(&source, work.path(), 0), "top 3 3 3 3")
        };
        assert_eq!(
            lines(&printed.unwrap()),
            [expected],
            "{simulator} {version}: signing cast state differs from the recorded reading"
        );
    }
}

/// A size cast of a real rounds the real and gives the low `N` bits of the
/// integer, extended with ones above bit 127 for a negative value, as below
/// it (IEEE 1364-2005 §4.8.2; IEEE 1800 §6.24.1). Icarus Verilog 13.0
/// refuses a real operand, so Verilator 5.054 is the reference, and what it
/// prints is compared with the elaborated parameter values here.
#[test]
fn a_negative_real_operand_of_a_size_cast_is_pinned_as_verilator_prints_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "size-cast-real");
    let program = r#"module top;
  localparam logic signed [199:0] X = 200'(-2.5), Y = 200'(2.5), A = 200'(-0.5);
  localparam logic signed [128:0] B = 129'(-2.5);
  localparam logic signed [64:0] C = 65'(-2.5);
  localparam logic signed [127:0] D = 128'(-2.5);
  localparam logic signed [199:0] K = 200'(-2.0**127), H = 200'(2.0**127);
  initial $display("%m X=%0d Y=%0d A=%0d B=%0d C=%0d D=%0d K=%0d H=%0d", X, Y, A, B, C, D, K, H);
endmodule"#;
    let expected = ["top X=-3 Y=3 A=-1 B=-3 C=-3 D=-3 \
         K=-170141183460469231731687303715884105728 \
         H=170141183460469231731687303715884105728"];
    assert_eq!(ours(program, Language::SystemVerilog).unwrap(), expected);
    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _path, version) in &references {
        let changed = format!(
            "{simulator} {version} reads a size cast of a real otherwise than \
             docs/elaboration-coverage.md records; make the record again"
        );
        if *simulator == "iverilog" {
            let Err(error) = run_iverilog(&source, work.path(), 0) else {
                panic!("{changed}: the program was accepted");
            };
            assert!(
                error.contains("Cast base expression must be a vector type."),
                "{changed}: {error}"
            );
        } else {
            let printed = run_verilator(&source, work.path(), 0)
                .unwrap_or_else(|error| panic!("{changed}: {error}"));
            assert_eq!(
                lines(&printed),
                expected,
                "{changed}: {:?}",
                lines(&printed)
            );
        }
    }
}

#[test]
fn string_lengths_select_generate_blocks_per_instance() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "string-length");
    let source = work.path().join("top.sv");
    let program = r#"module leaf #(parameter string S = "abc");
  localparam N = S.len();
  if (N > 1) begin : many
    initial $display("%m N=%0d", N);
  end else begin : few
    initial $display("%m N=%0d", N);
  end
endmodule
module top;
  leaf a();
  leaf #(.S("x")) b();
  leaf #(.S("")) c();
endmodule"#;
    let expected = ["top.a.many N=3", "top.b.few N=1", "top.c.few N=0"];
    for (i, spelling) in ["S.len()", "S.len"].iter().enumerate() {
        let program = program.replace("S.len()", spelling);
        assert_eq!(ours(&program, Language::SystemVerilog).unwrap(), expected);
        fs::write(&source, &program).unwrap();
        for (tool, _, version) in &references {
            if *tool == "iverilog" {
                let result = run_iverilog(&source, work.path(), i);
                if *spelling == "S.len" {
                    let error = result.unwrap_err();
                    assert!(
                        error.contains("A hierarchical reference"),
                        "{version}: {error}"
                    );
                } else {
                    assert_eq!(
                        lines(&result.unwrap()),
                        [expected[0], expected[1], "top.c.many N=4"]
                    );
                }
            } else {
                assert_eq!(
                    lines(&run_verilator(&source, work.path(), i).unwrap()),
                    expected
                );
            }
        }
    }
}

/// The methods of a string parameter in a parameter initializer that `len`
/// leaves: `getc`, `toupper`, `tolower`, `compare`, `icompare` and `substr`
/// (IEEE 1800-2017 §6.16.3 to §6.16.8). Verilator reads each as the standard
/// gives it, and elaboration, which reads them through the typing evaluator,
/// prints the same line. Icarus Verilog 13.0 reads `len` alone of the
/// methods of a string and refuses the program.
#[test]
fn string_methods_in_parameter_initializers_match_verilator() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "string-methods");
    let source = work.path().join("top.sv");
    let program = r#"module top;
  localparam string ms = "Hello, World", mt = "hello, world", mp = "Hello", me = "";
  localparam string mu = ms.toupper(), ml = ms.tolower(), mx = ms.substr(7, 11);
  localparam mul = mu.len(), mll = ml.len(), mxl = mx.len(), mug = mu.getc(1);
  localparam g0 = ms.getc(0), g11 = ms.getc(11), g12 = ms.getc(12), gn = ms.getc(-1), ge = me.getc(0);
  localparam c1 = ms.compare(mp), c2 = ms.compare(mt), c3 = mt.compare(ms), i1 = ms.icompare(mt), i2 = ms.icompare(mp);
  initial $display("%m %0d %0d %0d %0d %0d %0d %0d %0d %0d %0d %0d %0d %0d %0d", mul, mll, mxl, mug, g0, g11, g12, gn, ge, c1, c2, c3, i1, i2);
endmodule"#;
    let expected = ["top 12 12 5 69 72 100 0 0 0 44 -32 32 0 44"];
    assert_eq!(ours(program, Language::SystemVerilog).unwrap(), expected);
    for (tool, _, version) in &references {
        fs::write(&source, program).unwrap();
        if *tool == "iverilog" {
            let error = run_iverilog(&source, work.path(), 0).unwrap_err();
            assert!(
                error.contains("Unknown or unsupport string method"),
                "{version}: {error}"
            );
        } else {
            assert_eq!(
                lines(&run_verilator(&source, work.path(), 0).unwrap()),
                expected,
                "{version}"
            );
        }
    }
}

/// A byte at or above 0x80 read from a string through an index in a
/// parameter initializer is the signed `byte` of `getc` (IEEE 1800-2017
/// §6.16, Table 6-9; §6.16.3; §6.11.1), the reading the typing layer gives
/// it, so a wider type takes it extended with its sign bit (§6.11.2).
/// Verilator reads the byte unsigned, as it reads every spelling of it in
/// `tests/typing_differential.rs::a_byte_of_a_string_is_signed_here_and_unsigned_in_verilator`,
/// and Icarus Verilog 13.0 refuses the string parameter. What each prints is
/// pinned beside the elaborated parameter values.
#[test]
fn a_byte_read_from_a_string_by_index_is_signed_here_and_unsigned_in_verilator() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "string-byte");
    let program = r#"module top;
  localparam string nh = 24'h6162ff;
  localparam B = nh[2];
  localparam int I = nh[2];
  localparam [11:0] T = nh[2];
  localparam N = nh[2] < 0;
  initial $display("%m B=%0d I=%0d T=%0d N=%0d", B, I, T, N);
endmodule"#;
    let expected = ["top B=-1 I=-1 T=4095 N=1"];
    assert_eq!(ours(program, Language::SystemVerilog).unwrap(), expected);
    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _path, version) in &references {
        let changed = format!(
            "{simulator} {version} reads a byte of a string by index otherwise than \
             docs/elaboration-coverage.md records; make the record again"
        );
        if *simulator == "iverilog" {
            let Err(error) = run_iverilog(&source, work.path(), 0) else {
                panic!("{changed}: the program was accepted");
            };
            assert!(
                error.contains(
                    "The expression '24'd6382335' cannot be implicitly cast to the target type."
                ),
                "{changed}: {error}"
            );
        } else {
            let printed = run_verilator(&source, work.path(), 0)
                .unwrap_or_else(|error| panic!("{changed}: {error}"));
            assert_eq!(
                lines(&printed),
                ["top B=255 I=255 T=255 N=0"],
                "{changed}: {:?}",
                lines(&printed)
            );
        }
    }
}

/// The width of an indexed part select shall be a positive constant integer
/// (IEEE 1800-2017 §11.5.1). Verilator 5.054 rejects a negative width and
/// Icarus Verilog 13.0 accepts the select and gives it a value, which is the
/// disagreement `elaboration-coverage.md` records. Elaboration rejects it at
/// the select, as the typing layer reads it.
#[test]
fn an_indexed_part_select_with_a_negative_width_is_rejected_as_verilator_rejects_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "indexed-width");
    let program = concat!(
        "module top;\n",
        "  localparam [15:0] P = 16'hABCD;\n",
        "  localparam X = P[2+:1-2];\n",
        "endmodule\n",
    );
    let source = work.path().join("case0.sv");
    let model = work.path().join("case0.vvp");
    fs::write(&source, program).expect("the source");
    let Err(error) = ours(program, Language::SystemVerilog) else {
        panic!("iapyx accepted an indexed part select whose width is negative");
    };
    assert!(
        error.contains("top.sv:3:19: error: the width of an indexed part-select shall be positive"),
        "{error}"
    );
    for (simulator, _path, version) in &references {
        // Whether each reference accepts the program, and the text a
        // rejection prints, so that a moved pin which changes either reading
        // makes the record be written again.
        let (accepts, expected) = match *simulator {
            "iverilog" => (true, None),
            _ => (false, Some("Width of bit extract must be positive")),
        };
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
        assert!(
            accepted == accepts && expected.is_none_or(|text| printed.contains(text)),
            "{simulator} {version} reads the program otherwise than \
             docs/elaboration-coverage.md records; make the record again: {printed}"
        );
    }
}

/// Icarus permits an indexed part select of a scalar where Verilator requires
/// a vector (IEEE 1800-2017 §6.9.1, §11.5.1).
#[test]
fn an_indexed_part_select_of_a_scalar_is_accepted_as_icarus_accepts_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "indexed-scalar");
    let program = r#"module top;
        localparam logic F = 1'b1;
        localparam X = F[0+:1];
        initial $display("%m %0d", X);
    endmodule"#;
    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");

    assert_eq!(ours(program, Language::SystemVerilog).unwrap(), ["top 1"]);
    for (simulator, _path, version) in &references {
        match *simulator {
            "iverilog" => assert_eq!(
                lines(&run_iverilog(&source, work.path(), 0).unwrap()),
                ["top 1"]
            ),
            _ => lint("verilator", &source).unwrap_or_else(|error| {
                panic!("{simulator} {version} changed the scalar select result: {error}")
            }),
        }
    }
}

/// A specparam is declared in the body of a module or in a specify block
/// (IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5), and no item of a generate
/// block is one. Icarus Verilog 13.0 and Verilator 5.054 each refuse a
/// specparam inside a conditional, a case and a loop generate block, a loop
/// nested in a conditional included, in IEEE 1800 and in a Verilog-2005
/// generate region, in a branch no instance takes and in a module no
/// instance reaches too, and elaboration refuses it at the declaration, in
/// a design whose module body declares a specparam too.
#[test]
fn a_specparam_inside_a_generate_block_is_rejected_as_the_references_reject_it() {
    const RULE: &str = "a specparam may not be declared inside a generate block";
    let references = references();
    let work = Scratch::new("iapyx-elab", "specparam-generate");
    let mut failures = Vec::new();
    // Each program with `@` marking the name of the specparam of its
    // generate block, and the language it is read as.
    let programs = [
        (
            concat!(
                "module top;\n",
                "  specparam d = 5;\n",
                "  if (1) begin : g specparam @e = 7; wire w; end\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
        ),
        (
            concat!(
                "module top;\n",
                "  specparam d = 5;\n",
                "  case (1) 1: begin : c specparam @e = 7; wire w; end default: begin wire v; end endcase\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
        ),
        (
            concat!(
                "module top;\n",
                "  specparam d = 5;\n",
                "  for (genvar i = 0; i < 2; i = i + 1) begin : l specparam @e = 7; wire w; end\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
        ),
        (
            concat!(
                "module top;\n",
                "  specparam d = 5;\n",
                "  if (1) begin : g for (genvar i = 0; i < 1; i = i + 1) begin : l specparam @e = 7; wire w; end end\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
        ),
        (
            concat!(
                "module top;\n",
                "  specparam d = 5;\n",
                "  generate\n",
                "    if (1) begin : g specparam @e = 7; wire w; end\n",
                "  endgenerate\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
        ),
        (
            concat!(
                "module top;\n",
                "  specparam d = 5;\n",
                "  if (1) begin : t wire w; end else begin : e specparam @e = 7; end\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
        ),
        (
            concat!(
                "module leaf; if (1) begin : g specparam @e = 7; end endmodule\n",
                "module top; if (0) begin : h leaf u(); end endmodule\n",
            ),
            Language::SystemVerilog,
        ),
    ];
    for (index, (marked, language)) in programs.into_iter().enumerate() {
        // The line and the column of the specparam's name, which `@` marks.
        let at = marked.find('@').unwrap();
        let line = marked[..at].matches('\n').count() + 1;
        let column = at - marked[..at].rfind('\n').map_or(0, |newline| newline + 1) + 1;
        let program = marked.replace('@', "");
        let source = work.path().join(format!(
            "case{index}.{}",
            if language == Language::Verilog2005 {
                "v"
            } else {
                "sv"
            }
        ));
        fs::write(&source, &program).expect("the source");
        match ours(&program, language) {
            Err(error) if error.contains(&format!("top.sv:{line}:{column}: error: {RULE}")) => {}
            Err(error) => failures.push(format!(
                "generate-block specparam case {index}: iapyx reports otherwise than the placement rule: {error}"
            )),
            Ok(lines) => failures.push(format!(
                "generate-block specparam case {index}: iapyx accepted the program: {lines:?}"
            )),
        }
        for (simulator, _path, version) in &references {
            // What each reference prints for the program, so that a moved pin
            // which changes either reading makes the record be written again.
            let expected = match *simulator {
                "iverilog" => "specparam declaration is not allowed in generate block.",
                _ => "syntax error, unexpected specparam",
            };
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join(format!("case{index}.vvp"));
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            if accepted || !printed.contains(expected) {
                failures.push(format!(
                    "generate-block specparam case {index}: {simulator} {version} reads the program \
                     otherwise than docs/elaboration-coverage.md records, which expects `{expected}`; \
                     make the record again: {printed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A specparam is declared in the body of a module or in a specify block
/// (IEEE 1800 §6.20.5 and its Table 6-11), and no item of an interface or
/// of a program is one (IEEE 1800 A.1.6 and A.1.7). Verilator 5.054 refuses
/// a specparam in an interface and in a program with a syntax error, and
/// elaboration refuses it at the assignment: in the body, directly in a
/// generate region, and in an interface or a program no instance reaches.
/// Icarus Verilog 13.0 refuses it in an interface with a rule of its own
/// and reads it in a program; there elaboration follows the standard, with
/// Verilator 5.054.
#[test]
fn a_specparam_in_an_interface_or_a_program_is_rejected_as_verilator_rejects_it() {
    const RULE: &str = "a specparam may not be declared in";
    let references = references();
    let work = Scratch::new("iapyx-elab", "specparam-interface-program");
    let mut failures = Vec::new();
    // Each program with `@` marking the name of its specparam, the kind of
    // definition the specparam is declared in, and what Icarus Verilog
    // 13.0 reports for it: `None` when Icarus Verilog reads the program.
    let programs = [
        (
            concat!(
                "interface itf;\n",
                "  specparam @d = 5;\n",
                "endinterface\n",
                "module top;\n",
                "  itf i();\n",
                "endmodule\n",
            ),
            "an interface",
            Some("specparam declarations are not allowed in interfaces."),
        ),
        (
            concat!(
                "interface itf;\n",
                "  generate\n",
                "    specparam @d = 5;\n",
                "  endgenerate\n",
                "endinterface\n",
                "module top;\n",
                "  itf i();\n",
                "endmodule\n",
            ),
            "an interface",
            Some("specparam declarations are not allowed in interfaces."),
        ),
        (
            concat!(
                "interface itf;\n",
                "  specparam @d = 5;\n",
                "endinterface\n",
                "module top;\n",
                "  wire w;\n",
                "endmodule\n",
            ),
            "an interface",
            Some("specparam declarations are not allowed in interfaces."),
        ),
        (
            concat!(
                "program pg;\n",
                "  specparam @d = 5;\n",
                "endprogram\n",
                "module top;\n",
                "  pg p();\n",
                "endmodule\n",
            ),
            "a program",
            None,
        ),
        (
            concat!(
                "program pg;\n",
                "  generate\n",
                "    specparam @d = 5;\n",
                "  endgenerate\n",
                "endprogram\n",
                "module top;\n",
                "  pg p();\n",
                "endmodule\n",
            ),
            "a program",
            None,
        ),
        (
            concat!(
                "program pg;\n",
                "  specparam @d = 5;\n",
                "endprogram\n",
                "module top;\n",
                "  wire w;\n",
                "endmodule\n",
            ),
            "a program",
            None,
        ),
        (
            concat!(
                "module top;\n",
                "  program p; specparam @d = 1; endprogram\n",
                "endmodule\n",
            ),
            "a program",
            None,
        ),
    ];
    for (index, (marked, kind, icarus)) in programs.into_iter().enumerate() {
        // The line and the column of the specparam's name, which `@` marks.
        let at = marked.find('@').unwrap();
        let line = marked[..at].matches('\n').count() + 1;
        let column = at - marked[..at].rfind('\n').map_or(0, |newline| newline + 1) + 1;
        let program = marked.replace('@', "");
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &program).expect("the source");
        match ours(&program, Language::SystemVerilog) {
            Err(error) if error.contains(&format!("top.sv:{line}:{column}: error: {RULE} {kind}:")) => {}
            Err(error) => failures.push(format!(
                "interface or program specparam case {index}: iapyx reports otherwise than the placement rule: {error}"
            )),
            Ok(lines) => failures.push(format!(
                "interface or program specparam case {index}: iapyx accepted the program: {lines:?}"
            )),
        }
        for (simulator, _path, version) in &references {
            // What each reference prints for the program, so that a moved pin
            // which changes either reading makes the record be written again:
            // `None` when the reference reads it.
            let expected = match *simulator {
                "iverilog" => icarus,
                _ => Some("syntax error, unexpected specparam"),
            };
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join(format!("case{index}.vvp"));
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            if accepted == expected.is_some() || !printed.contains(expected.unwrap_or("")) {
                failures.push(format!(
                    "interface or program specparam case {index}: {simulator} {version} reads the program \
                     otherwise than docs/elaboration-coverage.md records, which expects `{}`; \
                     make the record again: {printed}",
                    expected.unwrap_or("the program to be read")
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A specparam is declared in the body of a module or in a specify block
/// (IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5), and a specify block is an item
/// of a module (IEEE 1364-2005 A.1.4; IEEE 1800 A.1.4). Icarus Verilog 13.0
/// and Verilator 5.054 read a specparam a specify block declares, alone,
/// with a range, reading a parameter each instance overrides and a specparam
/// of the body, and elaboration declares it in each instance. With a path,
/// a timing check, a pulse style declaration or a `PATHPULSE$` specparam
/// beside it the references and elaboration read the block; a range before a
/// `PATHPULSE$` specparam the references read and elaboration reports as not
/// read. Both references refuse a specparam of a specify block that repeats
/// the name of a specparam of the body or of a net, a specify block inside a generate
/// block, and one in an interface, and elaboration refuses each, and the
/// generate region it stands in when that region is itself in the block. Three
/// readings are pinned as the record has them: a specify block written
/// directly in a generate region, which Icarus Verilog reads and elaboration
/// reads with it, where Verilator refuses it; a specify block in a program,
/// which Icarus Verilog reads and Verilator and elaboration refuse; and a
/// localparam that reads a specparam of a specify block, which Icarus
/// Verilog reads with a warning and Verilator and elaboration refuse.
#[test]
fn specify_blocks_and_their_specparams_are_read_as_the_references_read_them() {
    const SECTION: &str =
        " (IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5, clause 30, clause 31) is not elaborated yet";
    const IN_GENERATE: &str = "a specify block may not be declared inside a generate block";
    const IN_KIND: &str = "a specify block may not be declared in";
    const READ: &str = "`t` is a specparam: its value is unavailable in this constant expression";
    const TWICE: &str = "`t` is declared twice in one scope";
    /// What a reference does with a program: whether it refuses it, and
    /// what it prints, a warning included when it reads it.
    struct Reference {
        refuses: bool,
        prints: &'static str,
    }
    /// What elaboration does with a program: reads it; refuses it with an
    /// error at each `@`, whose `line:column` the rule follows; refuses it
    /// with one error for each `@` and no other, a syntax error among them;
    /// or reads it but for the items it names, each reported as not
    /// elaborated yet.
    enum Ours {
        Read,
        Refuses(&'static str),
        Reports(&'static [&'static str]),
        Unread(&'static [&'static str]),
    }
    const READS: Reference = Reference {
        refuses: false,
        prints: "",
    };
    const REFUSES: fn(&'static str) -> Reference = |prints| Reference {
        refuses: true,
        prints,
    };
    let cases: &[(&str, Language, Ours, Reference, Reference)] = &[
        (
            concat!(
                "module m (input a, output b);\n",
                "  specify specparam t_rise = 1.5, t_fall = 2.5; endspecify\n",
                "  assign b = ~a;\n",
                "endmodule\n",
                "module top;\n",
                "  m u(.a(1'b0), .b());\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            Ours::Read,
            READS,
            READS,
        ),
        (
            concat!(
                "module top(input a, output y);\n",
                "  assign #D y = a;\n",
                "  specify specparam D = 3; endspecify\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            Ours::Read,
            READS,
            READS,
        ),
        (
            concat!(
                "module top;\n",
                "  if (1) begin : g @generate @specify specparam d = 2; endspecify endgenerate end\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            Ours::Reports(&[NESTED_REGION, IN_GENERATE]),
            REFUSES("specify block is not allowed in generate block."),
            REFUSES("syntax error, unexpected generate"),
        ),
        (
            concat!(
                "module top;\n",
                "  if (0) begin : g @generate @specify specparam d = 2; endspecify endgenerate end\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            Ours::Reports(&[NESTED_REGION, IN_GENERATE]),
            REFUSES("specify block is not allowed in generate block."),
            REFUSES("syntax error, unexpected generate"),
        ),
        (
            concat!(
                "module m #(parameter W = 4)(input a, output logic b);\n",
                "  specparam d = W + 1;\n",
                "  localparam L = 3;\n",
                "  specify\n",
                "    specparam [W - 1:0] k = L;\n",
                "    specparam t = d * 2;\n",
                "  endspecify\n",
                "  assign b = ~a;\n",
                "endmodule\n",
                "module top;\n",
                "  m one(.a(1'b0), .b());\n",
                "  m #(.W(6)) two(.a(1'b0), .b());\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            Ours::Read,
            READS,
            READS,
        ),
        (
            concat!(
                "module m (input a, output b);\n",
                "  specify\n",
                "    specparam t_rise = 1.5, t_fall = 2.5;\n",
                "    (a => b) = (t_rise, t_fall);\n",
                "  endspecify\n",
                "  assign b = ~a;\n",
                "endmodule\n",
                "module top;\n",
                "  m u(.a(1'b0), .b());\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            Ours::Read,
            READS,
            READS,
        ),
        (
            concat!(
                "module m (input a, b, output wire y);\n",
                "  specify\n",
                "    specparam t = 1, PATHPULSE$a$y = (1, 2);\n",
                "    $setup(a, posedge b, t);\n",
                "    $hold(posedge b, a, t);\n",
                "    pulsestyle_onevent y;\n",
                "    showcancelled y;\n",
                "    (a => y) = 1;\n",
                "  endspecify\n",
                "  assign y = a & b;\n",
                "endmodule\n",
                "module top;\n",
                "  m u(.a(1'b0), .b(1'b0), .y());\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            Ours::Read,
            READS,
            READS,
        ),
        (
            concat!(
                "module m (input a, output wire y);\n",
                "  specify\n",
                "    specparam [3:0] PATHPULSE$ = (1, 2);\n",
                "    (a => y) = 1;\n",
                "  endspecify\n",
                "  assign y = a;\n",
                "endmodule\n",
                "module top;\n",
                "  m u(.a(1'b0), .y());\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            Ours::Unread(&["the range of a `PATHPULSE$` specparam"]),
            READS,
            READS,
        ),
        (
            concat!(
                "module m (input a, output b);\n",
                "  specparam t = 1;\n",
                "  specify specparam @t = 2; endspecify\n",
                "  assign b = ~a;\n",
                "endmodule\n",
                "module top;\n",
                "  m u(.a(1'b0), .b());\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            Ours::Refuses(TWICE),
            REFUSES("'t' has already been declared in this scope"),
            REFUSES("Duplicate declaration of signal: 't'"),
        ),
        (
            concat!(
                "module m (input a, output b);\n",
                "  wire t;\n",
                "  specify specparam @t = 2; endspecify\n",
                "  assign b = ~a & ~t;\n",
                "endmodule\n",
                "module top;\n",
                "  m u(.a(1'b0), .b());\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            Ours::Refuses(TWICE),
            REFUSES("'t' has already been declared in this scope"),
            REFUSES("Duplicate declaration of signal: 't'"),
        ),
        (
            concat!(
                "module m (input a, output b);\n",
                "  specify specparam t = 2; endspecify\n",
                "  localparam K = @t;\n",
                "  assign b = ~a;\n",
                "endmodule\n",
                "module top;\n",
                "  m u(.a(1'b0), .b());\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            Ours::Refuses(READ),
            Reference {
                refuses: false,
                prints: "specparam 't' is being used in a constant expression",
            },
            REFUSES("Expecting expression to be constant, but variable isn't const: 't'"),
        ),
        (
            concat!(
                "module m (input a, output b);\n",
                "  generate\n",
                "    @specify specparam d = 5; endspecify\n",
                "  endgenerate\n",
                "  assign b = ~a;\n",
                "endmodule\n",
                "module top;\n",
                "  m u(.a(1'b0), .b());\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            Ours::Read,
            READS,
            REFUSES("syntax error, unexpected specify"),
        ),
        (
            concat!(
                "program pg(input logic a, output logic b);\n",
                "  @specify specparam d = 5; endspecify\n",
                "endprogram\n",
                "module top;\n",
                "  logic a, b;\n",
                "  pg p(.a(a), .b(b));\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            Ours::Refuses(IN_KIND),
            READS,
            REFUSES("syntax error, unexpected specify"),
        ),
        (
            concat!(
                "interface itf; logic a, b;\n",
                "  @specify specparam d = 5; endspecify\n",
                "endinterface\n",
                "module top;\n",
                "  itf i();\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            Ours::Refuses(IN_KIND),
            REFUSES("specify blocks are not allowed in interfaces."),
            REFUSES("syntax error, unexpected specify"),
        ),
        (
            concat!(
                "module top(input a, output b);\n",
                "  if (1) begin : g @specify specparam d = 7; endspecify wire w; end\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            Ours::Refuses(IN_GENERATE),
            REFUSES("specify block is not allowed in generate block."),
            REFUSES("syntax error, unexpected specify"),
        ),
        (
            concat!(
                "module top(input a, output b);\n",
                "  case (1) 1: begin : c @specify specparam d = 7; endspecify end default: begin wire v; end endcase\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            Ours::Refuses(IN_GENERATE),
            REFUSES("specify block is not allowed in generate block."),
            REFUSES("syntax error, unexpected specify"),
        ),
        (
            concat!(
                "module top(input a, output b);\n",
                "  for (genvar i = 0; i < 2; i = i + 1) begin : l @specify specparam d = 7; endspecify end\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            Ours::Refuses(IN_GENERATE),
            REFUSES("specify block is not allowed in generate block."),
            REFUSES("syntax error, unexpected specify"),
        ),
        (
            concat!(
                "module top(input a, output b);\n",
                "  if (1) begin : g for (genvar i = 0; i < 1; i = i + 1) begin : l @specify specparam d = 7; endspecify end end\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            Ours::Refuses(IN_GENERATE),
            REFUSES("specify block is not allowed in generate block."),
            REFUSES("syntax error, unexpected specify"),
        ),
        (
            concat!(
                "module top(input a, output b);\n",
                "  generate\n",
                "    if (1) begin : g @specify specparam d = 7; endspecify wire w; end\n",
                "  endgenerate\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            Ours::Refuses(IN_GENERATE),
            REFUSES("specify block is not allowed in generate block."),
            REFUSES("syntax error, unexpected specify"),
        ),
        (
            concat!(
                "module top(input a, output b);\n",
                "  if (0) begin : h @specify specparam d = 7; endspecify end\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            Ours::Refuses(IN_GENERATE),
            REFUSES("specify block is not allowed in generate block."),
            REFUSES("syntax error, unexpected specify"),
        ),
        (
            concat!(
                "module leaf; if (1) begin : g @specify specparam d = 7; endspecify end endmodule\n",
                "module top; if (0) begin : h leaf u(); end endmodule\n",
            ),
            Language::SystemVerilog,
            Ours::Refuses(IN_GENERATE),
            REFUSES("specify block is not allowed in generate block."),
            REFUSES("syntax error, unexpected specify"),
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "specify-blocks");
    let mut failures = Vec::new();
    for (index, (marked, language, mine, icarus, verilator)) in cases.iter().enumerate() {
        // The program without its `@`s, and for each the `line:column`
        // where it stood.
        let mut program = marked.to_string();
        let mut at = Vec::new();
        let mut from = 0;
        while let Some(found) = program[from..].find('@') {
            let found = from + found;
            let before = &program[..found];
            at.push(format!(
                "{}:{}",
                before.matches('\n').count() + 1,
                found - before.rfind('\n').map_or(0, |newline| newline + 1) + 1
            ));
            program.remove(found);
            from = found;
        }
        let result = ours(&program, *language);
        match mine {
            Ours::Read => {
                if let Err(error) = result {
                    failures.push(format!(
                        "specify block case {index}: iapyx refuses the program: {error}"
                    ));
                }
            }
            Ours::Refuses(rule) => match result {
                Err(error) => {
                    for at in &at {
                        if !error.contains(&format!("top.sv:{at}: error: {rule}")) {
                            failures.push(format!(
                                "specify block case {index}: iapyx reports otherwise than `{rule}` at {at}: {error}"
                            ));
                        }
                    }
                }
                Ok(lines) => failures.push(format!(
                    "specify block case {index}: iapyx accepted the program: {lines:?}"
                )),
            },
            Ours::Reports(rules) => {
                // `ours` ends at a syntax error, and elaboration reads on.
                let file = SourceFile::new("top.sv", language.parse(&program));
                let error = elaborate(vec![file], None).render();
                let complete = error.lines().count() == rules.len()
                    && at.len() == rules.len()
                    && error
                        .lines()
                        .zip(at.iter().zip(*rules))
                        .all(|(line, (at, rule))| {
                            line.starts_with(&format!("top.sv:{at}: error: {rule}"))
                        });
                if !complete {
                    failures.push(format!(
                        "specify block case {index}: iapyx reports otherwise than {rules:?} at \
                         {at:?}: {error}"
                    ));
                }
            }
            Ours::Unread(items) => match result {
                Err(error) => {
                    let reported = error.lines().collect::<Vec<_>>();
                    let complete = reported.len() == items.len()
                        && reported
                            .iter()
                            .all(|line| line.contains("is not elaborated yet"))
                        && items
                            .iter()
                            .all(|item| error.contains(&format!("{item}{SECTION}")));
                    if !complete {
                        failures.push(format!(
                            "specify block case {index}: iapyx reports otherwise than the unread \
                             items {items:?}: {error}"
                        ));
                    }
                }
                Ok(lines) => failures.push(format!(
                    "specify block case {index}: iapyx read the program whole: {lines:?}"
                )),
            },
        }
        let source = work.path().join(format!(
            "case{index}.{}",
            if *language == Language::Verilog2005 {
                "v"
            } else {
                "sv"
            }
        ));
        fs::write(&source, &program).expect("the source");
        for (simulator, _path, version) in &references {
            // What each reference does with the program, so that a moved pin
            // which changes either reading makes the record be written again.
            let expected = if *simulator == "iverilog" {
                icarus
            } else {
                verilator
            };
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join(format!("case{index}.vvp"));
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            if accepted == expected.refuses || !printed.contains(expected.prints) {
                failures.push(format!(
                    "specify block case {index}: {simulator} {version} reads the program otherwise \
                     than docs/elaboration-coverage.md records, which expects `{}`; make the \
                     record again: {printed}",
                    if expected.refuses {
                        expected.prints
                    } else {
                        "the program to be read"
                    }
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The module paths elaboration holds for `top`, as the design writes
/// them, or what the parser or elaboration reports.
fn module_paths(source: &str, language: Language) -> Result<Vec<String>, String> {
    specified(source, language, |design, top| {
        design
            .paths_of(top)
            .map(|path| design.path_text(path))
            .collect()
    })
}

/// As [`module_paths`], for the system timing checks.
fn timing_checks(source: &str, language: Language) -> Result<Vec<String>, String> {
    specified(source, language, |design, top| {
        design
            .timing_checks_of(top)
            .map(|check| design.timing_check_text(check))
            .collect()
    })
}

/// What `held` gives of `top` in the elaborated design, or what the parser
/// or elaboration reports.
fn specified(
    source: &str,
    language: Language,
    held: impl FnOnce(&Design, InstanceId) -> Vec<String>,
) -> Result<Vec<String>, String> {
    let parsed = language.parse(source);
    if !parsed.is_ok() {
        return Err(format!("the parser reports: {}", parsed.render("top.sv")));
    }
    let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    if elaborated.has_errors() {
        return Err(format!("elaboration reports: {}", elaborated.render()));
    }
    let design = &elaborated.design;
    let Some(Found::Instance(top)) = design.find("top") else {
        return Err("the design has no `top`".to_owned());
    };
    Ok(held(design, top))
}

/// A path declaration of a specify block is a module path of its module
/// (IEEE 1364-2005 clause 14; IEEE 1800 clause 30). Icarus Verilog 13.0
/// elaborates the paths under `-gspecify`, and Verilator 5.054 reads every
/// program below and ignores its specify block, warning `SPECIFYIGN`, so
/// Icarus Verilog is the reference that reads the construct.
///
/// Icarus Verilog and elaboration read alike: simple paths, parallel and
/// full, with lists, a polarity operator, the five numbers of delays, and
/// delays that read a parameter and a specparam; edge-sensitive paths
/// with `posedge`, `negedge` or no edge and each polarity of the data
/// source; `if` and `ifnone`; an inout port at either end; and a
/// `min:typ:max`, where Icarus Verilog warns that it chooses the typical
/// value. Both refuse a source that is no input or inout port, a
/// destination that is no output or inout port, an end nothing declares,
/// a parallel connection of ends of different widths, four and thirteen
/// delays, a delay that reads a net or a variable, a condition that reads
/// a name nothing declares, an edge without a data source and a data
/// source outside the parentheses of its destination.
///
/// The standard decides the rest, and each reading is pinned as the
/// record has it. Icarus Verilog reads, and elaboration refuses: an
/// `ifnone` path beside an unconditional simple path for the same module
/// path, and `ifnone` before an edge-sensitive path, for which Icarus
/// Verilog prints `sorry` (§30.4.4.4); a parallel connection with a list
/// of sources or of destinations (§30.4.5); a data source that reads a
/// name nothing declares, which Icarus Verilog does not bind; and a
/// source that is a variable (§30.4.1). Icarus Verilog refuses a delay
/// that calls a function, whatever the function holds; elaboration runs
/// it at each corner of the delay, and refuses an enum of the function
/// whose names have one value at a corner (§6.19). Icarus Verilog applies
/// a path with a bit or part select in a terminal to the whole vector,
/// with a warning, so it reads a select outside the range of the port, a
/// part select written against that range, a select of a scalar and an
/// indexed part select of no width, each an error here (§11.5.1, §30.4.1),
/// and elaboration holds the selects it reads. Icarus Verilog refuses, and
/// elaboration reads: a list of delays without parentheses and a delay
/// that is an expression without them, `-1` (A.7.4 `path_delay_value`),
/// and `edge` as the edge of a path read as IEEE 1800 (A.7.4
/// `edge_identifier`).
#[test]
fn module_paths_are_read_as_clause_30_gives_them_beside_the_references() {
    const SOURCE: &str = "the source of a module path is a net of an input or an inout port \
                          (IEEE 1800 §30.4.1)";
    const DESTINATION: &str = "the destination of a module path is a net or a variable of an \
                               output or an inout port (IEEE 1800 §30.4.1)";
    const ONE_EACH: &str = "a parallel connection `=>` joins one source and one destination \
                            (IEEE 1800 §30.4.5)";
    const WIDTHS: &str = "a parallel connection `=>` joins a source and a destination of the \
                          same number of bits (IEEE 1800 §30.4.5): `v` gives 4 and `y` gives 1";
    const COUNT: &str = "a module path takes 1, 2, 3, 6 or 12 delays (IEEE 1800 §30.5.1): this \
                         one gives";
    const SELECTS: &str = "not currently supported in path declarations. The declaration will \
                           be applied to the whole vector.";
    /// What Icarus Verilog does with a program: whether it refuses it, and
    /// what it prints, a warning included when it reads it.
    struct Icarus {
        refuses: bool,
        prints: &'static str,
    }
    /// What elaboration does with a program: holds the paths it lists for
    /// `top`, or refuses it with an error at each `@`, whose `line:column`
    /// the rule follows.
    enum Ours {
        Holds(&'static [&'static str]),
        Refuses(&'static str),
    }
    const READS: Icarus = Icarus {
        refuses: false,
        prints: "",
    };
    const WARNS: fn(&'static str) -> Icarus = |prints| Icarus {
        refuses: false,
        prints,
    };
    const REFUSES: fn(&'static str) -> Icarus = |prints| Icarus {
        refuses: true,
        prints,
    };
    let cases: &[(&str, Language, Ours, Icarus)] = &[
        // ---- what Icarus Verilog and elaboration read alike ----
        (
            concat!(
                "module top(a, b, c, en, clk, d, y, z, q, io);\n",
                "  parameter P = 3;\n",
                "  input a, b, c, en, clk, d;\n",
                "  output y, z;\n",
                "  output reg q;\n",
                "  inout io;\n",
                "  specify\n",
                "    specparam tr = 2, tf = 3;\n",
                "    (a => y) = 1;\n",
                "    (a, b *> z, q) = (tr, tf);\n",
                "    (b +=> y) = (1, 2, 3);\n",
                "    (c -*> q) = (tr + P);\n",
                "    (c => z) = (1, 2, 3, 4, 5, 6);\n",
                "    (en *> z) = (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12);\n",
                "    (io => y) = (-1);\n",
                "    (c => io) = 1.5;\n",
                "    if (en & ~b) (c => y) = 1;\n",
                "    ifnone (c => y) = 4;\n",
                "    (posedge clk => (q +: d)) = (tr, tf);\n",
                "    (negedge clk *> (q, y -: d & en)) = 1;\n",
                "    (clk => (z : d)) = 1;\n",
                "  endspecify\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            Ours::Holds(&[
                "(a => y) = (1)",
                "(a, b *> z, q) = (tr, tf)",
                "(b +=> y) = (1, 2, 3)",
                "(c -*> q) = (tr + P)",
                "(c => z) = (1, 2, 3, 4, 5, 6)",
                "(en *> z) = (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12)",
                "(io => y) = (-1)",
                "(c => io) = (1.5)",
                "if (en & ~b) (c => y) = (1)",
                "ifnone (c => y) = (4)",
                "(posedge clk => (q +: d)) = (tr, tf)",
                "(negedge clk *> (q, y -: d & en)) = (1)",
                "(clk => (z : d)) = (1)",
            ]),
            READS,
        ),
        (
            "module top(a, y);\n  input a; output y;\n  \
             specify (a => y) = (1:2:3, 4:5:6); endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Holds(&["(a => y) = (1:2:3, 4:5:6)"]),
            WARNS("Choosing typ expression."),
        ),
        // ---- what both refuse ----
        (
            "module top(a, y);\n  input a; output y; wire w;\n  \
             specify (@w => y) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses(SOURCE),
            REFUSES("Path source w must be an input or inout port."),
        ),
        (
            "module top(a, y, z);\n  input a; output y, z;\n  \
             specify (@y => z) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses(SOURCE),
            REFUSES("Path source y must be an input or inout port."),
        ),
        (
            "module top(a, b, y);\n  input a, b; output y;\n  \
             specify (a => @b) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses(DESTINATION),
            REFUSES("Path destination b must be an output or inout port."),
        ),
        (
            "module top(a, y);\n  input a; output y;\n  \
             specify (@nope => y) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses("nothing declares `nope`"),
            REFUSES("No wire 'nope' in this module."),
        ),
        (
            "module top(a, y);\n  input a; output y;\n  \
             specify (a => @nope) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses("nothing declares `nope`"),
            REFUSES("No wire 'nope' in this module."),
        ),
        (
            "module top(v, y);\n  input [3:0] v; output y;\n  \
             specify @(v => y) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses(WIDTHS),
            REFUSES(
                "For a parallel connection the source/destination width must match found (4/1).",
            ),
        ),
        (
            "module top(a, y);\n  input a; output y;\n  \
             specify (a => y) = @(1, 2, 3, 4); endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses(COUNT),
            REFUSES("Incorrect delay configuration. Given 4 delay expressions."),
        ),
        (
            "module top(a, y);\n  input a; output y;\n  \
             specify (a => y) = @(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13); endspecify\n\
             endmodule\n",
            Language::Verilog2005,
            Ours::Refuses(COUNT),
            REFUSES("Incorrect delay configuration. Given 13 delay expressions."),
        ),
        (
            "module top(a, y);\n  input a; output y; wire w;\n  \
             specify (a => y) = @w; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses("`w` is a variable: a constant expression may only read"),
            REFUSES("Path delay value must be constant (w)."),
        ),
        (
            "module top(a, y);\n  input a; output y; reg r;\n  \
             specify (a => y) = @r; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses("`r` is a variable: a constant expression may only read"),
            REFUSES("Path delay value must be constant (r)."),
        ),
        (
            "module top(a, b, y);\n  input a, b; output y;\n  \
             specify if (@nope) (a => y) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses("nothing declares `nope`"),
            REFUSES("Unable to bind wire/reg/memory `nope' in `top'"),
        ),
        (
            "module top(clk, d, q);\n  input clk, d; output reg q;\n  \
             specify (@posedge clk => q) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses("a module path that names the edge of its source is edge-sensitive"),
            REFUSES("Invalid simple path"),
        ),
        (
            "module top(clk, d, q);\n  input clk, d; output reg q;\n  \
             specify (clk => q : @d) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses(
                "the destination and the data source of an edge-sensitive path are written in \
                 parentheses of their own",
            ),
            REFUSES("Invalid simple path"),
        ),
        // ---- what Icarus Verilog reads and clause 30 forbids ----
        (
            "module top(a, b, y);\n  input a, b; output y;\n  \
             specify if (b) (a => y) = 1; ifnone (a => y) = 2; @(a => y) = 3; endspecify\n\
             endmodule\n",
            Language::Verilog2005,
            Ours::Refuses(
                "an unconditional path from `a` to `y`, which an `ifnone` path declares too",
            ),
            READS,
        ),
        (
            "module top(clk, d, q);\n  input clk, d; output reg q;\n  \
             specify @ifnone (posedge clk => (q : d)) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses("`ifnone` stands before a simple module path"),
            WARNS("sorry: ifnone with an edge-sensitive path is not supported."),
        ),
        (
            "module top(a, b, y);\n  input a, b; output y;\n  \
             specify @(a, b => y) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses(ONE_EACH),
            READS,
        ),
        (
            "module top(clk, d, q, qn);\n  input clk, d; output reg q, qn;\n  \
             specify @(posedge clk => (q, qn : d)) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses(ONE_EACH),
            READS,
        ),
        (
            "module top(clk, d, q);\n  input clk, d; output reg q;\n  \
             specify (posedge clk => (q : @nope)) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses("nothing declares `nope`"),
            READS,
        ),
        (
            "module top(input var logic v, output y);\n  \
             specify (@v => y) = 1; endspecify\nendmodule\n",
            Language::SystemVerilog,
            Ours::Refuses(SOURCE),
            READS,
        ),
        // ---- an enum the function of a delay declares, at a corner of the delay ----
        (
            "module top(input a, output y);\n  \
             function automatic int f(input int x);\n    \
             typedef enum int {B = 0, @A = (0:1:2)} e;\n    f = x;\n  endfunction\n  \
             specify (a => y) = (f(1)); endspecify\nendmodule\n",
            Language::SystemVerilog,
            Ours::Refuses("enum name `A` has a duplicate value"),
            REFUSES("Path delay value must be constant (top.f(32'sd1))."),
        ),
        (
            "module top(input a, output y);\n  \
             function automatic int f(input int x);\n    localparam int V = (0:1:2);\n    \
             typedef enum int {B = 0, @A = V} e;\n    f = x;\n  endfunction\n  \
             specify (a => y) = (f(1)); endspecify\nendmodule\n",
            Language::SystemVerilog,
            Ours::Refuses("enum name `A` has a duplicate value"),
            REFUSES("Path delay value must be constant (top.f(32'sd1))."),
        ),
        // ---- the selects, which Icarus Verilog applies to the whole vector ----
        (
            "module top(v, w);\n  input [3:0] v; output [3:0] w;\n  \
             specify (v[0] => w[1]) = 1; (v[3:2] => w[1:0]) = 1; (v[1 +: 2] *> w[3]) = 1; \
             endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Holds(&[
                "(v[0] => w[1]) = (1)",
                "(v[3:2] => w[1:0]) = (1)",
                "(v[1 +: 2] *> w[3]) = (1)",
            ]),
            WARNS(SELECTS),
        ),
        (
            "module top(v, y);\n  input [3:0] v; output y;\n  \
             specify (v@[7] *> y) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses("the terminal `v[7]` of a module path is out of range"),
            WARNS(SELECTS),
        ),
        (
            "module top(v, w);\n  input [0:3] v; output [1:0] w;\n  \
             specify (v@[1:0] *> w) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses("the terminal `v[1:0]` of a module path is reversed"),
            WARNS(SELECTS),
        ),
        (
            "module top(a, y);\n  input a; output y;\n  \
             specify (a@[0] => y) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses("the terminal of a module path selects a bit of `a`"),
            WARNS(SELECTS),
        ),
        (
            "module top(v, w);\n  input [3:0] v; output [3:0] w;\n  \
             specify (v[0 +: @0] *> w) = 1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Refuses("the width of the indexed part select `v[0+:0]` must be positive"),
            WARNS(SELECTS),
        ),
        // ---- what Icarus Verilog refuses and Annex A.7.4 derives ----
        (
            "module top(a, y);\n  input a; output y;\n  \
             specify (a => y) = 1, 2; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Holds(&["(a => y) = (1, 2)"]),
            REFUSES("Syntax error in specify block"),
        ),
        (
            "module top(a, y);\n  input a; output y;\n  \
             specify (a => y) = -1; endspecify\nendmodule\n",
            Language::Verilog2005,
            Ours::Holds(&["(a => y) = (-1)"]),
            REFUSES("Syntax error in specify block"),
        ),
        (
            "module top(input clk, d, output logic q);\n  \
             specify (edge clk => (q : d)) = (1, 2); endspecify\nendmodule\n",
            Language::SystemVerilog,
            Ours::Holds(&["(edge clk => (q : d)) = (1, 2)"]),
            REFUSES("Invalid simple path"),
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "module-paths");
    let mut failures = Vec::new();
    for (index, (marked, language, mine, icarus)) in cases.iter().enumerate() {
        // The program without its `@`s, and for each the `line:column`
        // where it stood.
        let mut program = marked.to_string();
        let mut at = Vec::new();
        let mut from = 0;
        while let Some(found) = program[from..].find('@') {
            let found = from + found;
            let before = &program[..found];
            at.push(format!(
                "{}:{}",
                before.matches('\n').count() + 1,
                found - before.rfind('\n').map_or(0, |newline| newline + 1) + 1
            ));
            program.remove(found);
            from = found;
        }
        let result = module_paths(&program, *language);
        match (mine, result) {
            (Ours::Holds(paths), Ok(held)) => {
                if held != *paths {
                    failures.push(format!(
                        "module path case {index}: iapyx holds {held:?}, not {paths:?}"
                    ));
                }
            }
            (Ours::Holds(_), Err(error)) => failures.push(format!(
                "module path case {index}: iapyx refuses the program: {error}"
            )),
            (Ours::Refuses(rule), Err(error)) => {
                for at in &at {
                    if !error.contains(&format!("top.sv:{at}: error: {rule}")) {
                        failures.push(format!(
                            "module path case {index}: iapyx reports otherwise than `{rule}` at \
                             {at}: {error}"
                        ));
                    }
                }
                let errors = error.matches(": error: ").count();
                if at.is_empty() || errors != at.len() {
                    failures.push(format!(
                        "module path case {index}: iapyx reports otherwise than one error at \
                         each of {at:?}: {error}"
                    ));
                }
            }
            (Ours::Refuses(_), Ok(held)) => failures.push(format!(
                "module path case {index}: iapyx accepted the program: {held:?}"
            )),
        }
        let verilog = *language == Language::Verilog2005;
        let source = work
            .path()
            .join(format!("case{index}.{}", if verilog { "v" } else { "sv" }));
        fs::write(&source, &program).expect("the source");
        for (simulator, _path, version) in &references {
            // What each reference does with the program, so that a moved pin
            // which changes either reading makes the record be written again.
            // Verilator reads every program and ignores its specify block.
            let (refuses, prints, flags): (bool, &str, &[&str]) = if *simulator == "iverilog" {
                (
                    icarus.refuses,
                    icarus.prints,
                    if verilog {
                        ["-g2005", "-gspecify", "-s", "top"].as_slice()
                    } else {
                        ["-g2012", "-gspecify", "-s", "top"].as_slice()
                    },
                )
            } else {
                (
                    false,
                    "SPECIFYIGN",
                    [
                        "--lint-only",
                        "--timing",
                        "-Wno-fatal",
                        "--top-module",
                        "top",
                    ]
                    .as_slice(),
                )
            };
            let model = work.path().join(format!("case{index}.vvp"));
            let (accepted, printed) = reference_stderr(simulator, flags, &source, &model);
            if accepted == refuses || !printed.contains(prints) {
                failures.push(format!(
                    "module path case {index}: {simulator} {version} reads the program otherwise \
                     than docs/elaboration-coverage.md records, which expects it to {} and to \
                     print `{prints}`; make the record again: {printed}",
                    if refuses { "refuse it" } else { "read it" },
                ));
            }
            // A reading without a warning is a silent one.
            if *simulator == "iverilog" && !refuses && prints.is_empty() && !printed.is_empty() {
                failures.push(format!(
                    "module path case {index}: {simulator} {version} prints where the record \
                     has it silent: {printed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The pulse control of a specify block (IEEE 1364-2005 §14.6; IEEE 1800
/// §30.7). Icarus Verilog 13.0 reads a `PATHPULSE$` specparam under
/// `-gspecify` in silence and warns of a pulse style as of a timing check it
/// does not support, and Verilator 5.054 ignores the block, warning
/// `SPECIFYIGN`. Neither gives a pulse limit to a path or applies a style, so
/// the two are oracles for the syntax alone and clause 30.7 decides the rest.
///
/// The three read alike a `PATHPULSE$` specparam of one path and of every
/// path, with one limit, with two and as a scalar, in the block or in the
/// body of the module, before the paths or after them, and the four pulse
/// style and showcancelled declarations. Elaboration reads the three values
/// of a `min:typ:max` as a limit (A.2.4), as Verilator does and Icarus
/// Verilog does not. All three read one limit that starts with parentheses,
/// `(3 + 1) * 2`, and refuse an operator after a list of two. Verilator and
/// elaboration refuse a `PATHPULSE$` name declared twice, by another
/// specparam, a net or a task, which Icarus Verilog reads. Icarus Verilog
/// and elaboration refuse a delay that reads `PATHPULSE$`, and a declaration
/// without an output, which Verilator reads.
///
/// Both references read, and elaboration refuses: an error limit below the
/// reject limit (§30.7), at one corner of a parameter too; a limit that is
/// no constant (A.2.4); a name that gives no input and output port (§30.7.1);
/// an output that is an input port or that nothing declares (A.7.3); and a
/// pulse style or a showcancelled declaration after a path to its output
/// (§30.7.4.1, §30.7.4.2). A specparam that names other than the first
/// terminals of a path is ignored by all three (§30.7.1).
#[test]
fn pulse_control_is_read_as_clause_30_7_gives_it_beside_the_references() {
    enum Ours {
        /// The paths, each with its pulse limits, and then the pulse styles.
        Holds(&'static [&'static str]),
        /// An error that starts with the rule at the `@` of the program.
        Refuses(&'static str),
    }
    /// Whether a reference reads a program, and what it prints.
    type Reading = (bool, &'static str);
    const SILENT: Reading = (true, "");
    const UNSUPPORTED: Reading = (true, "Timing checks are not supported.");
    const IGNORED: Reading = (true, "SPECIFYIGN");
    const SYNTAX: Reading = (false, "Syntax error in specify block");
    let cases: &[(&str, Ours, Reading, Reading)] = &[
        (
            "(a => y) = 12; (b => y) = 10; (c, b *> z) = 4;\n\
             specparam PATHPULSE$a$y = (2, 9), PATHPULSE$c$z = (0), PATHPULSE$ = 3;",
            Ours::Holds(&[
                "(a => y) = (12) (2, 9)",
                "(b => y) = (10) (3)",
                "(c, b *> z) = (4) (0)",
            ]),
            SILENT,
            IGNORED,
        ),
        (
            "endspecify specparam PATHPULSE$a$y = (1, 2);\nspecify (a => y) = 5; (b => y) = 6;",
            Ours::Holds(&["(a => y) = (5) (1, 2)", "(b => y) = (6)"]),
            SILENT,
            IGNORED,
        ),
        (
            "specparam PATHPULSE$b$y = 1; (a, b *> y) = 5;",
            Ours::Holds(&["(a, b *> y) = (5)"]),
            SILENT,
            IGNORED,
        ),
        (
            "pulsestyle_ondetect y; showcancelled y, z; (a => y) = 5;\n\
             pulsestyle_onevent z; noshowcancelled z;",
            Ours::Holds(&[
                "(a => y) = (5)",
                "pulsestyle_ondetect y",
                "showcancelled y, z",
                "pulsestyle_onevent z",
                "noshowcancelled z",
            ]),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "(a => y) = 5; specparam PATHPULSE$a$y = (1:2:3, 4:5:6);",
            Ours::Holds(&["(a => y) = (5) (1:2:3, 4:5:6)"]),
            SYNTAX,
            IGNORED,
        ),
        (
            "(a => y) = 10; specparam PATHPULSE$ = (3 + 1) * 2;",
            Ours::Holds(&["(a => y) = (10) ((3 + 1) * 2)"]),
            SILENT,
            IGNORED,
        ),
        (
            "(a => y) = 10; specparam PATHPULSE$ = (3, 4) @+ 7;",
            Ours::Refuses("expected `;`, found `+`"),
            SYNTAX,
            (false, "syntax error, unexpected '+', expecting ',' or ';'"),
        ),
        (
            "(a => y) = 5; endspecify parameter P = (1:2:9);\n\
             specify specparam PATHPULSE$ = (P, @3);",
            Ours::Refuses("the error limit of `PATHPULSE$` is below its reject limit"),
            (true, "Choosing typ expression."),
            IGNORED,
        ),
        (
            "(a => y) = 5; specparam PATHPULSE$ = 1;\n\
             endspecify wire @\\PATHPULSE$ ; specify",
            Ours::Refuses("`PATHPULSE$` is declared twice in one scope"),
            SILENT,
            (false, "Duplicate declaration of signal: 'PATHPULSE$'"),
        ),
        (
            "(a => y) = 5; endspecify task \\PATHPULSE$ ; begin end endtask\n\
             specify specparam @PATHPULSE$ = 1;",
            Ours::Refuses("`PATHPULSE$` is declared twice in one scope"),
            SILENT,
            (false, "Variable has same name as task: 'PATHPULSE$'"),
        ),
        (
            "(a => y) = 5; specparam PATHPULSE$ = (1, 2); specparam @PATHPULSE$ = 3;",
            Ours::Refuses("`PATHPULSE$` is declared twice in one scope"),
            SILENT,
            (false, "Duplicate declaration of signal: 'PATHPULSE$'"),
        ),
        (
            "specparam PATHPULSE$ = 3; (a => y) = @PATHPULSE$;",
            Ours::Refuses("`PATHPULSE$` is not a name this scope knows"),
            SYNTAX,
            IGNORED,
        ),
        (
            "pulsestyle_ondetect @; (a => y) = 5;",
            Ours::Refuses("expected a name"),
            SYNTAX,
            IGNORED,
        ),
        (
            "(a => y) = 5; specparam PATHPULSE$a$y = (4, @2);",
            Ours::Refuses("the error limit of `PATHPULSE$a$y` is below its reject limit"),
            SILENT,
            IGNORED,
        ),
        (
            "(a => y) = 5; specparam PATHPULSE$a$y = (@b, 2);",
            Ours::Refuses("`b` is a variable: a constant expression may only read"),
            SILENT,
            IGNORED,
        ),
        (
            "(a => y) = 5; specparam @PATHPULSE$a$nope = (1, 2);",
            Ours::Refuses("nothing declares `nope`"),
            SILENT,
            IGNORED,
        ),
        (
            "(a => y) = 5; specparam @PATHPULSE$a$b = (1, 2);",
            Ours::Refuses("the destination of a module path is a net or a variable of an output"),
            SILENT,
            IGNORED,
        ),
        (
            "(a => y) = 5; specparam @PATHPULSE$y = (1, 2);",
            Ours::Refuses("`PATHPULSE$y` names no module path"),
            SILENT,
            IGNORED,
        ),
        (
            "(a => y) = 5; pulsestyle_ondetect @y; (b => y) = 6;",
            Ours::Refuses("`pulsestyle_ondetect` names the output `y` after a module path"),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "(a => y) = 5; showcancelled z, @y; (b => y) = 6;",
            Ours::Refuses("`showcancelled` names the output `y` after a module path"),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "pulsestyle_onevent @a; (a => y) = 5;",
            Ours::Refuses("an output of a pulse style or a showcancelled declaration is a net"),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "noshowcancelled @nope; (a => y) = 5;",
            Ours::Refuses("nothing declares `nope`"),
            UNSUPPORTED,
            IGNORED,
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "pulse-control");
    let mut failures = Vec::new();
    for (index, (items, mine, icarus, verilator)) in cases.iter().enumerate() {
        let marked = format!(
            "module top(input a, b, c, output y, z);\nspecify\n{items}\nendspecify\nendmodule\n"
        );
        let at = marked.find('@').map(|at| {
            let before = &marked[..at];
            let line = before.rfind('\n').map_or(0, |newline| newline + 1);
            format!("{}:{}", before.matches('\n').count() + 1, at - line + 1)
        });
        let program = marked.replacen('@', "", 1);
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let result = specified(&program, language, |design, top| {
                let paths = design.paths_of(top).map(|path| {
                    let limits = design
                        .pulse_limits_text(path)
                        .map_or_else(String::new, |limits| format!(" {limits}"));
                    format!("{}{limits}", design.path_text(path))
                });
                let styles = design
                    .pulse_styles_of(top)
                    .map(|style| design.pulse_style_text(style));
                paths.chain(styles).collect()
            });
            let agrees = match (mine, &result, &at) {
                (Ours::Holds(held), Ok(found), None) => found == held,
                (Ours::Refuses(rule), Err(error), Some(at)) => {
                    error.contains(&format!("top.sv:{at}: error: {rule}"))
                        && error.matches(": error: ").count() == 1
                }
                _ => false,
            };
            if !agrees {
                failures.push(format!(
                    "pulse control case {index}: iapyx reads the program as {language:?} \
                     otherwise than the record has it: {result:?}\n{program}"
                ));
            }
        }
        let source = work.path().join(format!("case{index}.v"));
        fs::write(&source, &program).expect("the source");
        for (simulator, _path, version) in &references {
            // What each reference does with the program, so that a moved pin
            // which changes either reading makes the record be written again.
            let ((reads, prints), flags): (Reading, &[&str]) = if *simulator == "iverilog" {
                (*icarus, &["-g2005", "-gspecify", "-s", "top"])
            } else {
                (
                    *verilator,
                    &[
                        "--lint-only",
                        "--timing",
                        "-Wno-fatal",
                        "--top-module",
                        "top",
                    ],
                )
            };
            let model = work.path().join(format!("case{index}.vvp"));
            let (accepted, printed) = reference_stderr(simulator, flags, &source, &model);
            let silent = !(reads && prints.is_empty()) || printed.is_empty();
            if accepted != reads || !printed.contains(prints) || !silent {
                failures.push(format!(
                    "pulse control case {index}: {simulator} {version} reads the program \
                     otherwise than docs/elaboration-coverage.md records, which expects it to {} \
                     and to print `{prints}`; make the record again: {printed}",
                    if reads { "read it" } else { "refuse it" },
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A system timing check of a specify block is one of its module (IEEE
/// 1364-2005 clause 15; IEEE 1800 clause 31). Icarus Verilog 13.0 reads the
/// syntax of each under `-gspecify` and runs none, warning `Timing checks are
/// not supported.`, and Verilator 5.054 ignores each with `SPECIFYIGN` but
/// `$setuphold`, whose delayed signals it connects. So the two are oracles
/// for the syntax A.7.5.1 gives a check and not for the rules of clause 31.
///
/// The three read alike the twelve checks with their events, conditions,
/// notifiers, flags and delayed signals, and a limit written as a
/// `min:typ:max` without parentheses, which A.7.5.2 derives for an offset and
/// a condition and not for a limit. Icarus Verilog and elaboration refuse a
/// check without an argument it needs or with one too many, a comma after
/// the last argument a check takes, a null threshold of `$width`, an
/// expression as an event, an edge before a limit, and a name that is no
/// timing check; of these Verilator refuses the two of `$setuphold`. All
/// three refuse a delayed signal nothing declares. The two refuse three
/// values without parentheses as a threshold and as an event-based flag, a
/// `constant_expression` each (A.7.5.2); Icarus Verilog refuses them as a
/// remain-active flag too, which the syntax gives them. A system task as a
/// condition Verilator refuses in `$setuphold` and elaboration everywhere.
/// Neither reads what a condition does with an event, which elaboration takes
/// as IEEE 1800-2017 §15.5.5.3 has it.
///
/// Neither reference checks the rest, and elaboration refuses it as clause 31
/// has it: a name nothing declares, an event that is no port (A.7.3), a
/// select out of range, an event of `$width` or `$period` without an edge
/// (§31.4.4, §31.4.5), a reference event of `$nochange` other than a
/// `posedge` or a `negedge` (§31.4.6), a limit that is no constant (§31.2) or
/// is negative where the check takes none (§31.3, §31.4), and a notifier
/// that is no variable (§31.6).
#[test]
fn timing_checks_are_read_as_clause_31_gives_them_beside_the_references() {
    const PORT: &str = "an event of a timing check is a transition of an input, an output or an \
                        inout port of the module (IEEE 1800 A.7.5.3, A.7.3): `w` is no port";
    const NOTIFIER: &str = "the notifier of a timing check is a variable (IEEE 1800 §31.6)";
    const CONSTANT: &str = "`n` is a variable: a constant expression may only read parameters";
    const NOCHANGE: &str = "the reference event of `$nochange` must be a `posedge` or a \
                            `negedge` (IEEE 1800 §31.4.6)";
    const THRESHOLD: &str = "the threshold of `$width` can be left out only with the notifier";
    /// What a reference does with a check: refuses it or reads it, and what
    /// it prints.
    type Reading = (bool, &'static str);
    const UNSUPPORTED: Reading = (false, "Timing checks are not supported.");
    const COPIES: Reading = (
        false,
        "Delayed reference and data signals become copies of the original reference and data \
         signals.",
    );
    const TYPICAL: Reading = (false, "Choosing typ expression.");
    const SYNTAX: Reading = (true, "syntax error");
    const IGNORED: Reading = (false, "SPECIFYIGN");
    const READ: Reading = (false, "");
    /// What elaboration does with a check: holds it as it is written, holds
    /// it written another way, or refuses it with one error at the `@`.
    enum Ours {
        Holds,
        Writes(&'static str),
        Refuses(&'static str),
        /// Holds it read as IEEE 1800, and refuses it read as 1364-2005.
        HoldsInSystemVerilog(&'static str),
    }
    use Ours::{Holds, HoldsInSystemVerilog, Refuses, Writes};
    let cases: &[(&str, Ours, Reading, Reading)] = &[
        // ---- what the three read alike ----
        ("$setup(d, posedge clk, t, n)", Holds, UNSUPPORTED, IGNORED),
        (
            "$hold(posedge clk &&& en, v[2:1], 1)",
            Holds,
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$recovery(posedge en, posedge clk, 1.5, n)",
            Holds,
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$removal(posedge en, posedge clk, 0, n)",
            Holds,
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$skew(posedge clk, negedge io, P)",
            Holds,
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$timeskew(posedge clk, q, 1, , 1, 0)",
            Holds,
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$fullskew(posedge clk, d, 1, 2, n, , 1)",
            Holds,
            UNSUPPORTED,
            IGNORED,
        ),
        ("$period(posedge clk, 1, n)", Holds, UNSUPPORTED, IGNORED),
        ("$width(negedge clk, 1)", Holds, UNSUPPORTED, IGNORED),
        ("$width(posedge clk, 1, 0, n)", Holds, UNSUPPORTED, IGNORED),
        (
            "$nochange(posedge clk, d, -1, 1, n)",
            Holds,
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$setuphold(posedge clk, d, -1, 2, n)",
            Holds,
            UNSUPPORTED,
            READ,
        ),
        (
            "$setuphold(posedge clk, d, 1, 2, n, , en, w, w2[0])",
            Holds,
            COPIES,
            READ,
        ),
        (
            "$recrem(posedge en, posedge clk, 1, -1, , , , w, w)",
            Holds,
            COPIES,
            IGNORED,
        ),
        (
            "$setup(d, posedge clk, 1,)",
            Writes("$setup(d, posedge clk, 1)"),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$setup(d, posedge clk &&& (~en), 1)",
            Writes("$setup(d, posedge clk &&& ~en, 1)"),
            UNSUPPORTED,
            IGNORED,
        ),
        ("$setup(d, posedge clk, 1:2:3)", Holds, TYPICAL, IGNORED),
        (
            "$setuphold(posedge clk, d, 0:0:0, 1:2:3, n)",
            Holds,
            TYPICAL,
            READ,
        ),
        // ---- three values in parentheses, and a limit with an unknown bit ----
        ("$width(posedge clk, 1, (0:1:1))", Holds, TYPICAL, IGNORED),
        (
            "$timeskew(posedge clk, d, 1, , (0:1:1), (1:0:1))",
            Holds,
            TYPICAL,
            IGNORED,
        ),
        (
            "$fullskew(posedge clk, d, 1, 1, , (0:1:1), (1:0:1))",
            Holds,
            TYPICAL,
            IGNORED,
        ),
        (
            "$setuphold(posedge clk, d, 1, 1, , (1:0:1), (0:1:1))",
            Holds,
            TYPICAL,
            READ,
        ),
        (
            "$setup(d, posedge clk, 4'sb1xxx)",
            Holds,
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$width(posedge clk, 1, 4'sb1zz0)",
            Holds,
            UNSUPPORTED,
            IGNORED,
        ),
        // ---- three values without them, which A.7.5.2 gives the last alone ----
        (
            "$width(posedge clk, 1, 0@:1:1)",
            Refuses("the threshold of `$width` is one expression"),
            SYNTAX,
            IGNORED,
        ),
        (
            "$timeskew(posedge clk, d, 1, , 0@:1:1, 1)",
            Refuses("the event-based flag of `$timeskew` is one expression"),
            SYNTAX,
            IGNORED,
        ),
        (
            "$fullskew(posedge clk, d, 1, 1, , 0@:1:1, 1)",
            Refuses("the event-based flag of `$fullskew` is one expression"),
            SYNTAX,
            IGNORED,
        ),
        (
            "$timeskew(posedge clk, d, 1, , 1, 0:1:1)",
            Writes("$timeskew(posedge clk, d, 1, , 1, (0:1:1))"),
            SYNTAX,
            IGNORED,
        ),
        // ---- a condition without a value ----
        (
            "$setuphold(posedge clk, d, 1, 1, , @$display(d))",
            Refuses("`$display` is a system task and cannot be called in an expression"),
            UNSUPPORTED,
            SYNTAX,
        ),
        (
            "$recrem(posedge clk, d, 1, 1, , , @$display(d))",
            Refuses("`$display` is a system task and cannot be called in an expression"),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$setup(d &&& @$display(d), posedge clk, 1)",
            Refuses("`$display` is a system task and cannot be called in an expression"),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$setup(d &&& @$sync$or$plane(v, v, n), posedge clk, 1)",
            Refuses("`$sync$or$plane` is a system task and cannot be called in an expression"),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$setup(d &&& $sync$custom(d), posedge clk, 1)",
            Holds,
            UNSUPPORTED,
            IGNORED,
        ),
        // ---- an event in a condition, which has a value where it is compared ----
        (
            "$setuphold(posedge clk, d, 1, 1, , @a == b)",
            HoldsInSystemVerilog("the timestamp condition of `$setuphold` tests a value"),
            UNSUPPORTED,
            READ,
        ),
        (
            "$recrem(posedge clk, d, 1, 1, , , @a == b)",
            HoldsInSystemVerilog("the timecheck condition of `$recrem` tests a value"),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$setup(d &&& @a, posedge clk, 1)",
            HoldsInSystemVerilog("the condition of the data event of `$setup` tests a value"),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$setuphold(posedge clk, d, 1, 1, , $clog2(@a))",
            Refuses("the timestamp condition of `$setuphold` tests a value"),
            UNSUPPORTED,
            READ,
        ),
        (
            "$setup(d, posedge clk &&& $clog2(@a), 1)",
            Refuses("the condition of the reference event of `$setup` tests a value"),
            UNSUPPORTED,
            IGNORED,
        ),
        // ---- three values for a name, which A.7.5.2 gives none ----
        (
            "$setup(d, posedge clk, 1, n@:2:3)",
            Refuses("the notifier of `$setup` is the name of a variable"),
            SYNTAX,
            IGNORED,
        ),
        (
            "$setuphold(posedge clk, d, 1, 1, n@:2:3)",
            Refuses("the notifier of `$setuphold` is the name of a variable"),
            SYNTAX,
            SYNTAX,
        ),
        (
            "$setuphold(posedge clk, d, 1, 1, , , , w@:2:3, w)",
            Refuses("a delayed signal of `$setuphold` is the name of a signal"),
            SYNTAX,
            SYNTAX,
        ),
        (
            "$recrem(posedge clk, d, 1, 1, , , , w, w@:2:3)",
            Refuses("a delayed signal of `$recrem` is the name of a signal"),
            SYNTAX,
            IGNORED,
        ),
        // ---- what the syntax of A.7.5.1 refuses ----
        (
            "@$setup(d, posedge clk)",
            Refuses("`$setup` is given no limit as its argument 3"),
            SYNTAX,
            IGNORED,
        ),
        (
            "@$setup(d, , 1)",
            Refuses("`$setup` is given no reference event"),
            SYNTAX,
            IGNORED,
        ),
        (
            "@$setup(d, posedge clk, , n)",
            Refuses("`$setup` is given no limit"),
            SYNTAX,
            IGNORED,
        ),
        (
            "@$setup(d, posedge clk, 1, n,)",
            Refuses("`$setup` takes at most 4 arguments"),
            SYNTAX,
            IGNORED,
        ),
        (
            "$setup(d, posedge clk, 1, n, @n)",
            Refuses("`$setup` takes at most 4 arguments"),
            SYNTAX,
            IGNORED,
        ),
        (
            "@$fullskew(posedge clk, d, 1)",
            Refuses("`$fullskew` is given no limit"),
            SYNTAX,
            IGNORED,
        ),
        (
            "@$setuphold(posedge clk, d, 1)",
            Refuses("`$setuphold` is given no limit"),
            SYNTAX,
            SYNTAX,
        ),
        (
            "$setuphold(posedge clk, d, 1, 1, , , , w, w, @w)",
            Refuses("`$setuphold` takes at most 9"),
            SYNTAX,
            SYNTAX,
        ),
        (
            "@$width(posedge clk, 1, , n)",
            Refuses(THRESHOLD),
            SYNTAX,
            IGNORED,
        ),
        (
            "@$width(posedge clk, 1,)",
            Refuses(THRESHOLD),
            SYNTAX,
            IGNORED,
        ),
        (
            "$setup(@d & en, posedge clk, 1)",
            Refuses("an event of a timing check names a signal"),
            SYNTAX,
            IGNORED,
        ),
        (
            "$setup(d, posedge clk, @posedge en)",
            Refuses("`posedge` qualifies an event"),
            SYNTAX,
            IGNORED,
        ),
        (
            "@$foo(d, posedge clk, 1)",
            Refuses("`$foo` is no system timing check"),
            SYNTAX,
            IGNORED,
        ),
        (
            "@$display(d)",
            Refuses("`$display` is no system timing check"),
            SYNTAX,
            IGNORED,
        ),
        (
            "$setuphold(posedge clk, d, 1, 1, , , , @nope, w)",
            Refuses("nothing declares `nope`"),
            (true, "Cannot find: nope"),
            (true, "Can't find definition of variable: 'nope'"),
        ),
        // ---- what clause 31 refuses and neither reference checks ----
        (
            "$setup(@nope, posedge clk, 1)",
            Refuses("nothing declares `nope`"),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$setup(d, posedge clk &&& @nope, 1)",
            Refuses("nothing declares `nope`"),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$setup(@w, posedge clk, 1)",
            Refuses(PORT),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$setup(v@[9], posedge clk, 1)",
            Refuses("the signal `v[9]` of a timing check is out of range"),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$width(@clk, 1)",
            Refuses("the reference event of `$width` must name an edge"),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$period(@clk, 1)",
            Refuses("the reference event of `$period` must name an edge"),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$nochange(@clk, d, 0, 0)",
            Refuses(NOCHANGE),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$nochange(@edge [01] clk, d, 0, 0)",
            Refuses(NOCHANGE),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$setup(d, posedge clk, @n)",
            Refuses(CONSTANT),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$width(posedge clk, 1, @n)",
            Refuses(CONSTANT),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$setup(d, posedge clk, @-1)",
            Refuses("the limit of `$setup` must not be negative"),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$skew(posedge clk, d, @-1)",
            Refuses("the limit of `$skew` must not be negative"),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$setup(d, posedge clk, 1, @w)",
            Refuses(NOTIFIER),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$setup(d, posedge clk, 1, @n2[0])",
            Refuses(NOTIFIER),
            UNSUPPORTED,
            IGNORED,
        ),
        (
            "$setup(d, posedge clk, 1, @nope)",
            Refuses("nothing declares `nope`"),
            UNSUPPORTED,
            IGNORED,
        ),
    ];
    // The check stands alone on line 6, from column 5.
    const HEAD: &str = concat!(
        "module top(input d, clk, en, input [3:0] v, inout io, output reg q);\n",
        "  reg n; reg [1:0] n2; wire w; wire [1:0] w2; event a, b;\n",
        "  parameter P = 2;\n",
        "  specify\n",
        "    specparam t = 3;\n",
    );
    let references = references();
    let work = Scratch::new("iapyx-elab", "timing-checks");
    let mut failures = Vec::new();
    for (index, (marked, mine, icarus, verilator)) in cases.iter().enumerate() {
        let written = marked.replacen('@', "", 1);
        let program = format!("{HEAD}    {written};\n  endspecify\nendmodule\n");
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let result = timing_checks(&program, language);
            let verilog = language == Language::Verilog2005;
            let right = match (mine, &result) {
                (Holds, Ok(held)) => *held == [written.as_str()],
                (HoldsInSystemVerilog(_), Ok(held)) if !verilog => *held == [written.as_str()],
                (Writes(other), Ok(held)) => *held == [*other],
                (HoldsInSystemVerilog(_), Err(_)) if !verilog => false,
                (Refuses(rule) | HoldsInSystemVerilog(rule), Err(error)) => {
                    let column = 5 + marked.find('@').expect("the place of the error");
                    error.matches(": error: ").count() == 1
                        && error.contains(&format!("top.sv:6:{column}: error: {rule}"))
                }
                _ => false,
            };
            if !right {
                failures.push(format!(
                    "timing check case {index}, `{written}` read as {language:?}: iapyx gives \
                     {result:?}"
                ));
            }
        }
        let source = work.path().join(format!("case{index}.v"));
        fs::write(&source, &program).expect("the source");
        for (simulator, _path, version) in &references {
            let ((refuses, prints), flags): (Reading, &[&str]) = if *simulator == "iverilog" {
                (*icarus, &["-g2005", "-gspecify", "-s", "top"])
            } else {
                (
                    *verilator,
                    &[
                        "--lint-only",
                        "--timing",
                        "-Wno-fatal",
                        "--top-module",
                        "top",
                    ],
                )
            };
            let model = work.path().join(format!("case{index}.vvp"));
            let (accepted, printed) = reference_stderr(simulator, flags, &source, &model);
            let silent = prints.is_empty() && printed.contains("SPECIFYIGN");
            if accepted == refuses || !printed.contains(prints) || silent {
                failures.push(format!(
                    "timing check case {index}, `{written}`: {simulator} {version} reads the \
                     program otherwise than docs/elaboration-coverage.md records, which expects \
                     it to {} and to print `{prints}`; make the record again: {printed}",
                    if refuses { "refuse it" } else { "read it" },
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The design writes a system function without arguments by its name alone,
/// which Verilog-2005 reads: IEEE 1364-2005 A.8.2 gives the parentheses of a
/// `system_function_call` at least one expression. What it writes for a timing
/// check, a module path and a statement is put back in the program each was
/// read from. Icarus Verilog 13.0 reads that program under `-g2005` and
/// refuses it with `$time()` in any one of the three places; Verilator 5.054,
/// which ignores the specify block, reads all four as 1364-2005.
#[test]
fn a_system_function_without_arguments_is_written_as_verilog_2005_reads_it() {
    const WRITTEN: [&str; 3] = [
        "$setup(d &&& $time, posedge clk, 1)",
        "if ($time) (a => y) = (1)",
        "t = $time;",
    ];
    let program = |[check, path, statement]: [&str; 3]| {
        format!(
            "module top(input clk, d, a, output y);\n  time t;\n\
             \x20 specify\n    {check};\n    {path};\n  endspecify\n\
             \x20 initial {statement}\nendmodule\n"
        )
    };
    let printed = specified(&program(WRITTEN), Language::Verilog2005, |design, top| {
        let checks = design.timing_checks_of(top);
        let paths = design.paths_of(top);
        let statements =
            design
                .processes_of(top)
                .filter_map(|process| match &design.process(process).kind {
                    ProcessKind::Procedural { body, .. } => Some(design.stmt_text(*body)),
                    _ => None,
                });
        checks
            .map(|check| design.timing_check_text(check))
            .chain(paths.map(|path| design.path_text(path)))
            .chain(statements)
            .collect()
    })
    .expect("the program elaborates");
    let [check, path, statement] = &printed[..] else {
        panic!("a timing check, a module path and a statement, found {printed:?}")
    };
    let printed = [check.as_str(), path.as_str(), statement.as_str()];
    assert_eq!(printed, WRITTEN);

    let references = references();
    let work = Scratch::new("iapyx-elab", "system-function-parentheses");
    let mut failures = Vec::new();
    // As the design writes them, then with `$time()` in one place at a time.
    for index in 0..=printed.len() {
        let mut parts = printed.map(str::to_owned);
        let empty_list = index.checked_sub(1);
        if let Some(place) = empty_list {
            parts[place] = parts[place].replacen("$time", "$time()", 1);
        }
        let text = program([&parts[0], &parts[1], &parts[2]]);
        let source = work.path().join(format!("case{index}.v"));
        fs::write(&source, &text).expect("the source");
        for (simulator, _path, version) in &references {
            let mut flags = reference_flags(simulator, Language::Verilog2005);
            let mut refusal = None;
            if *simulator == "iverilog" {
                flags.push("-gspecify");
                refusal =
                    empty_list.map(|_| "Empty function argument list requires SystemVerilog.");
            }
            let model = work.path().join(format!("case{index}.vvp"));
            let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
            if accepted != refusal.is_none() || !stderr.contains(refusal.unwrap_or_default()) {
                failures.push(format!(
                    "{simulator} {version} was to {}:\n{text}{stderr}",
                    refusal.map_or_else(
                        || "read this program".to_owned(),
                        |message| format!("refuse this program with `{message}`")
                    )
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// `edge [ descriptor {, descriptor} ]` before the event of a timing check
/// argument is the `edge_control_specifier` of IEEE 1364-2005 A.7.5.3 and
/// IEEE 1800 A.7.5.3, a form of `timing_check_event_control`
/// (A.7.5.1). Icarus Verilog 13.0 and Verilator 5.054 read the list alike,
/// read as IEEE 1800 and as 1364-2005: the reported single descriptor, a
/// comma-separated list with every descriptor, the `x` and `z` transitions
/// included, with a comment in the argument and a `&&&` condition after
/// the event; Icarus Verilog is silent and Verilator warns `SPECIFYIGN`.
/// Elaboration holds each timing check with its list. The forms A.7.5.2 and
/// A.7.5.3 do not derive are
/// syntax errors of the parser, reported once at the construct, and Icarus
/// Verilog refuses each with a syntax error. Verilator 5.054 reads an empty
/// list, a list with a missing or trailing comma, and `edge` before a limit
/// argument with or without a list. It rejects invalid or split descriptors
/// in its lexer. A.7.5.3's `z_or_x` allows descriptors in upper case.
/// Both iapyx and Verilator accept them, and Icarus Verilog rejects them.
/// IEEE 1800 A.7.5.3 allows a bare `edge` before an event, so iapyx accepts
/// it in SystemVerilog and rejects it in Verilog-2005. Icarus Verilog
/// rejects it in both modes, and Verilator accepts it in both.
#[test]
fn an_edge_control_specifier_in_a_timing_check_is_read_as_the_references_read_it() {
    const DESCRIPTOR: &str = "expected an edge descriptor (`01`, `10`, `0x`, `x1`, `1x`, `x0`, \
                              `0z`, `z1`, `1z` or `z0`, with `x` and `z` in either case), found ";
    /// What a reference does with a program: whether it refuses it, and
    /// what it prints, a warning included when it reads it.
    struct Reading {
        refuses: bool,
        prints: &'static str,
    }
    /// What iapyx does with a program: elaboration reads it and holds the
    /// timing checks listed; or the parser refuses it with one diagnostic at
    /// its `@`.
    enum Ours {
        Holds(&'static [&'static str]),
        Refuses(String),
        /// Read as IEEE 1800 with the timing checks listed, refused as IEEE
        /// 1364-2005 with the diagnostic.
        HoldsInSystemVerilog(&'static [&'static str], String),
    }
    const READS: Reading = Reading {
        refuses: false,
        prints: "",
    };
    const LINTS: Reading = Reading {
        refuses: false,
        prints: "Ignoring unsupported: specify block construct",
    };
    const SYNTAX: Reading = Reading {
        refuses: true,
        prints: "syntax error",
    };
    const LEXER: Reading = Reading {
        refuses: true,
        prints: "Missing verilog.l rule",
    };
    let cases: &[(&str, Ours, Reading, Reading)] = &[
        (
            concat!(
                "module top(input a, b, en);\n",
                "  specify\n",
                "    $setup(edge[01] a, posedge b, 1);\n",
                "    $hold(posedge b, edge [01, 10] a, 2);\n",
                "    $period(edge[01, 10, 0x, x1, 1x, x0, 0z, z1, 1z, z0] a /* clock */, 3);\n",
                "    $width(edge[10, 01] a &&& en, 4);\n",
                "  endspecify\n",
                "endmodule\n",
            ),
            Ours::Holds(&[
                "$setup(edge [01] a, posedge b, 1)",
                "$hold(posedge b, edge [01, 10] a, 2)",
                "$period(edge [01, 10, 0x, x1, 1x, x0, 0z, z1, 1z, z0] a, 3)",
                "$width(edge [10, 01] a &&& en, 4)",
            ]),
            READS,
            LINTS,
        ),
        // `z_or_x` of A.7.5.3 is `x | X | z | Z`: an upper-case descriptor is
        // derivable; Icarus Verilog refuses it and Verilator reads it.
        (
            concat!(
                "module top(input a, b);\n",
                "  specify\n",
                "    $setup(edge[0X, X1, 1Z, Z0] a, posedge b, 1);\n",
                "    $hold(posedge b, a, 2);\n",
                "  endspecify\n",
                "endmodule\n",
            ),
            Ours::Holds(&[
                "$setup(edge [0x, x1, 1z, z0] a, posedge b, 1)",
                "$hold(posedge b, a, 2)",
            ]),
            SYNTAX,
            LINTS,
        ),
        (
            concat!(
                "module top(input a, b);\n",
                "  specify\n",
                "    $setup(edge[@] a, posedge b, 1);\n",
                "    $hold(posedge b, a, 2);\n",
                "  endspecify\n",
                "endmodule\n",
            ),
            Ours::Refuses(format!("{DESCRIPTOR}`]`")),
            SYNTAX,
            LINTS,
        ),
        (
            concat!(
                "module top(input a, b);\n",
                "  specify\n",
                "    $setup(edge[01 @10] a, posedge b, 1);\n",
                "    $hold(posedge b, a, 2);\n",
                "  endspecify\n",
                "endmodule\n",
            ),
            Ours::Refuses("expected `,` or `]` after an edge descriptor, found `10`".to_owned()),
            SYNTAX,
            LINTS,
        ),
        (
            concat!(
                "module top(input a, b);\n",
                "  specify\n",
                "    $setup(edge[01,@] a, posedge b, 1);\n",
                "    $hold(posedge b, a, 2);\n",
                "  endspecify\n",
                "endmodule\n",
            ),
            Ours::Refuses(format!("{DESCRIPTOR}`]`")),
            SYNTAX,
            LINTS,
        ),
        (
            concat!(
                "module top(input a, b);\n",
                "  specify\n",
                "    $setup(@edge a, posedge b, 1);\n",
                "    $hold(posedge b, a, 2);\n",
                "  endspecify\n",
                "endmodule\n",
            ),
            // A.7.5.3 of IEEE 1800 lists a bare `edge` beside the list;
            // IEEE 1364-2005 gives the event control the list alone.
            Ours::HoldsInSystemVerilog(
                &["$setup(edge a, posedge b, 1)", "$hold(posedge b, a, 2)"],
                "`edge` in a timing check takes its edge descriptors in brackets, as `edge [01, 10]`"
                    .to_owned(),
            ),
            SYNTAX,
            LINTS,
        ),
        (
            concat!(
                "module top(input a, b);\n",
                "  specify\n",
                "    $width(posedge a, @edge[01] b);\n",
                "    $hold(posedge b, a, 2);\n",
                "  endspecify\n",
                "endmodule\n",
            ),
            Ours::Refuses(
                "an `edge [ ... ]` list qualifies an event argument of a timing check alone"
                    .to_owned(),
            ),
            SYNTAX,
            LINTS,
        ),
        (
            concat!(
                "module top(input a, b);\n",
                "  specify\n",
                "    $width(posedge a, @edge);\n",
                "    $hold(posedge b, a, 2);\n",
                "  endspecify\n",
                "endmodule\n",
            ),
            Ours::Refuses("`edge` qualifies an event argument of a timing check alone".to_owned()),
            SYNTAX,
            LINTS,
        ),
        (
            concat!(
                "module top(input a, b);\n",
                "  specify\n",
                "    $period(posedge a, @edge[01] b);\n",
                "    $hold(posedge b, a, 2);\n",
                "  endspecify\n",
                "endmodule\n",
            ),
            Ours::Refuses(
                "an `edge [ ... ]` list qualifies an event argument of a timing check alone"
                    .to_owned(),
            ),
            SYNTAX,
            LINTS,
        ),
        (
            concat!(
                "module top(input a, b);\n",
                "  specify\n",
                "    $setup(edge[@2] a, posedge b, 1);\n",
                "    $hold(posedge b, a, 2);\n",
                "  endspecify\n",
                "endmodule\n",
            ),
            Ours::Refuses(format!("{DESCRIPTOR}`2`")),
            SYNTAX,
            LEXER,
        ),
        (
            concat!(
                "module top(input a, b);\n",
                "  specify\n",
                "    $setup(edge[@0 x] a, posedge b, 1);\n",
                "    $hold(posedge b, a, 2);\n",
                "  endspecify\n",
                "endmodule\n",
            ),
            Ours::Refuses(format!("{DESCRIPTOR}`0 x`")),
            SYNTAX,
            LEXER,
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "edge-control-specifier");
    let mut failures = Vec::new();
    for (index, (marked, mine, icarus, verilator)) in cases.iter().enumerate() {
        // The program without its `@`, and the `line:column` where it stood.
        let at = marked.find('@').map(|at| {
            let before = &marked[..at];
            (
                before.matches('\n').count() + 1,
                at - before.rfind('\n').map_or(0, |newline| newline + 1) + 1,
            )
        });
        let program = marked.replace('@', "");
        for language in [Language::SystemVerilog, Language::Verilog2005] {
            let result = timing_checks(&program, language);
            let split;
            let mine = match mine {
                Ours::HoldsInSystemVerilog(checks, rule) => {
                    split = if language == Language::Verilog2005 {
                        Ours::Refuses(rule.clone())
                    } else {
                        Ours::Holds(checks)
                    };
                    &split
                }
                other => other,
            };
            match mine {
                Ours::Holds(checks) => match result {
                    Ok(held) if held == *checks => {}
                    other => failures.push(format!(
                        "edge control case {index} read as {language:?}: iapyx holds otherwise \
                         than {checks:?}: {other:?}"
                    )),
                },
                Ours::HoldsInSystemVerilog(..) => unreachable!("split above"),
                Ours::Refuses(rule) => match (&result, at) {
                    (Err(error), Some((line, column)))
                        if error.lines().count() == 1
                            && error
                                .contains(&format!("top.sv:{line}:{column}: error: {rule}\n")) => {}
                    (Err(error), _) => failures.push(format!(
                        "edge control case {index} read as {language:?}: iapyx reports otherwise \
                         than `{rule}`: {error}"
                    )),
                    (Ok(lines), _) => failures.push(format!(
                        "edge control case {index} read as {language:?}: iapyx accepted the \
                         program: {lines:?}"
                    )),
                },
            }
        }
        for language in [Language::SystemVerilog, Language::Verilog2005] {
            let source = work.path().join(format!(
                "case{index}.{}",
                if language == Language::Verilog2005 {
                    "v"
                } else {
                    "sv"
                }
            ));
            fs::write(&source, &program).expect("the source");
            for (simulator, _path, version) in &references {
                let expected = if *simulator == "iverilog" {
                    icarus
                } else {
                    verilator
                };
                let model = work.path().join(format!("case{index}.vvp"));
                let flags = reference_flags(simulator, language);
                let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
                if accepted == expected.refuses || !printed.contains(expected.prints) {
                    failures.push(format!(
                        "edge control case {index} read as {language:?}: {simulator} {version} \
                         reads the program otherwise than docs/elaboration-coverage.md records, \
                         which expects `{}`; make the record again: {printed}",
                        if expected.refuses {
                            expected.prints
                        } else {
                            "the program to be read"
                        }
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// IEEE 1800 §6.20.5 requires the declaration to precede the reference.
/// Both reference simulators elaborate this forward reference.
#[test]
fn a_forward_specparam_reference_is_rejected_even_when_the_references_accept_it() {
    let program = concat!(
        "module top;\n",
        "  specparam A=D+1, D=2;\n",
        "  initial $display(\"%m A=%0d\", A);\n",
        "endmodule\n",
    );
    let error = ours(program, Language::SystemVerilog).unwrap_err();
    assert!(
        error.contains("top.sv:2:15: error: `D` is used before its specparam declaration"),
        "{error}"
    );
    let work = Scratch::new("iapyx-elab", "specparam-order");
    let source = work.path().join("top.sv");
    fs::write(&source, program).unwrap();
    for (tool, _, _) in references() {
        let result = if tool == "iverilog" {
            run_iverilog(&source, work.path(), 0)
        } else {
            run_verilator(&source, work.path(), 0)
        };
        assert_eq!(lines(&result.unwrap()), ["top A=3"], "{tool}");
    }
}

/// Elaboration refuses a bit or part select of a `vectored` net, which the
/// standards permit an implementation to do, and reads a `scalared` net and
/// a net with no keyword. Icarus Verilog 13.0 and Verilator 5.054 read a select of a `vectored`
/// net without a diagnostic, which is the disagreement
/// `docs/elaboration-coverage.md` records: elaboration refuses the select
/// where it is written, as an implementation choice the standards permit
/// (IEEE 1364-2005 §4.3.2; IEEE 1800-2023 §6.9.2). Icarus Verilog refuses
/// the keywords on a net with no range, as the grammar requires a range
/// (IEEE 1364-2005 §4.2.1; IEEE 1800-2023 §6.7), and elaboration does;
/// Verilator reads it as a scalar.
#[test]
fn a_select_of_a_vectored_net_is_rejected_where_the_references_read_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "vectored-nets");
    let continuous = |source: &str| {
        let parsed = Language::SystemVerilog.parse(source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete());
        let top = found.design.roots()[0];
        found
            .design
            .processes_of(top)
            .filter_map(|process| match &found.design.process(process).kind {
                ProcessKind::Continuous { assigns, .. } => Some(assigns),
                _ => None,
            })
            .flatten()
            .map(|assign| {
                format!(
                    "{} = {}",
                    found.design.expr_text(assign.lhs),
                    found.design.expr_text(assign.rhs)
                )
            })
            .collect::<Vec<_>>()
    };
    let read = concat!(
        "module top;\n",
        "  wire scalared [3:0] s;\n",
        "  wire [3:0] p;\n",
        "  assign s = 4'b0101;\n",
        "  assign p = 4'b1010;\n",
        "  wire [1:0] w = s[2:1];\n",
        "  wire z = s[0];\n",
        "  wire [1:0] u = p[3:2];\n",
        "  initial #1 $display(\"w=%b z=%b u=%b\", w, z, u);\n",
        "endmodule\n",
    );
    assert_eq!(
        continuous(read),
        [
            "s = 4'd5",
            "p = 4'd10",
            "w = s[2:1]",
            "z = s[0]",
            "u = p[3:2]",
        ]
    );
    let vectored = concat!(
        "module top;\n",
        "  wire vectored [3:0] v;\n",
        "  assign v = 4'b1010;\n",
        "  wire [1:0] y = v[1:0];\n",
        "  initial #1 $display(\"y=%b v=%b\", y, v);\n",
        "endmodule\n",
    );
    let error = ours(vectored, Language::SystemVerilog).unwrap_err();
    assert!(
        error.contains(
            "top.sv:4:19: error: `v` is declared `vectored`: iapyx does not read a bit or part \
             select of it (an implementation choice, IEEE 1364-2005 §4.3.2; IEEE 1800-2023 §6.9.2)"
        ),
        "{error}"
    );
    let scalar = concat!(
        "module top;\n",
        "  wire vectored v;\n",
        "  wire scalared s;\n",
        "  assign v = 1'b1;\n",
        "  assign s = 1'b0;\n",
        "  initial #1 $display(\"v=%b s=%b\", v, s);\n",
        "endmodule\n",
    );
    let error = ours(scalar, Language::SystemVerilog).unwrap_err();
    for (line, keyword) in [(2, "vectored"), (3, "scalared")] {
        assert!(
            error.contains(&format!(
                "top.sv:{line}:8: error: `{keyword}` needs a range: a net declared `{keyword}` has \
                 at least one packed dimension (IEEE 1364-2005 §4.2.1; IEEE 1800-2023 §6.7)"
            )),
            "{error}"
        );
    }
    let cases = [
        (read, ["w=10 z=1 u=10"]),
        (vectored, ["y=10 v=1010"]),
        (scalar, ["v=1 s=0"]),
    ];
    for (index, (source, expected)) in cases.iter().enumerate() {
        let path = work.path().join(format!("case{index}.sv"));
        fs::write(&path, source).expect("the source");
        for (simulator, _path, version) in &references {
            if *simulator == "iverilog" && index == 2 {
                let model = work.path().join("case2.vvp");
                let flags = reference_flags(simulator, Language::SystemVerilog);
                let (accepted, printed) = reference_stderr(simulator, &flags, &path, &model);
                assert!(
                    !accepted && printed.contains("syntax error"),
                    "{simulator} {version} reads a `vectored` net with no range otherwise than \
                     docs/elaboration-coverage.md records: {printed}"
                );
                continue;
            }
            let printed = if *simulator == "iverilog" {
                run_iverilog(&path, work.path(), index)
            } else {
                run_verilator(&path, work.path(), index)
            }
            .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(
                lines(&printed),
                *expected,
                "{simulator} {version}, case {index}"
            );
        }
    }
}

/// A real operand of a size cast is rounded to the nearest integer, away
/// from zero at a half, and the result is signed (IEEE 1364-2005 §4.8.2;
/// IEEE 1800 §6.24.1). Icarus Verilog 13.0 refuses a real operand and
/// Verilator 5.054 rounds it, which is the disagreement
/// `elaboration-coverage.md` records. Elaboration reads it as Verilator does.
#[test]
fn a_real_operand_of_a_size_cast_is_rounded_as_verilator_rounds_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "size-cast-real-rounding");
    let program = concat!(
        "module top;\n",
        "  localparam real R = -2.5;\n",
        "  localparam A = 8'(1.5), B = 4'(2.5), C = 8'(R);\n",
        "  initial $display(\"%m A=%0d B=%0d C=%0d\", A, B, C);\n",
        "endmodule\n",
    );
    // The references also print the values at elaboration; iapyx answers
    // the probe alone.
    let reference_program = program.replace(
        "endmodule",
        "  $info(\"A=%0d B=%0d C=%0d\", A, B, C);\nendmodule",
    );
    let source = work.path().join("case0.sv");
    let model = work.path().join("case0.vvp");
    fs::write(&source, &reference_program).expect("the source");
    assert_eq!(
        ours(program, Language::SystemVerilog).unwrap(),
        ["top A=2 B=3 C=-3"]
    );
    for (simulator, _path, version) in &references {
        // Whether each reference reads the program, and what it prints, so
        // that a moved pin which changes either reading makes the record be
        // written again.
        let (accepts, expected) = match *simulator {
            "iverilog" => (false, "Cast base expression must be a vector type."),
            _ => (true, "A=2 B=3 C=-3"),
        };
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
        assert!(
            accepted == accepts && printed.contains(expected),
            "{simulator} {version} reads the program otherwise than \
             docs/elaboration-coverage.md records; make the record again: {printed}"
        );
    }
}

/// Static casts use the target's assignment conversion (IEEE 1800-2017
/// §6.24.1). A real is neither assignment- nor cast-compatible with string
/// (§6.16, §6.22.4). Icarus Verilog rejects the cast, while Verilator
/// interprets the bytes of the binary64 representation as characters.
#[test]
fn a_real_to_string_cast_is_rejected_as_icarus_rejects_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "real-string-cast");
    let program = concat!(
        "module top;\n",
        "  localparam real R = 2.5;\n",
        "  localparam string S = string'(R);\n",
        "  localparam int L = S.len(), B0 = S.getc(0), B1 = S.getc(1), B2 = S.getc(2);\n",
        "endmodule\n",
    );
    let reference_program = program.replace(
        "endmodule",
        "  $info(\"L=%0d B0=%0d B1=%0d B2=%0d\", L, B0, B1, B2);\nendmodule",
    );
    let source = work.path().join("case0.sv");
    let model = work.path().join("case0.vvp");
    fs::write(&source, &reference_program).expect("the source");
    let Err(error) = ours(program, Language::SystemVerilog) else {
        panic!("iapyx accepted a real cast to string");
    };
    assert!(
        error.contains("the operand of a cast to `string` shall be an integral value or a string, and this is real"),
        "{error}"
    );
    for (simulator, _, version) in &references {
        let (accepts, expected) = match *simulator {
            "iverilog" => (false, "cast"),
            _ => (true, "L=2 B0=64 B1=4 B2=0"),
        };
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
        assert!(
            accepted == accepts && printed.contains(expected),
            "{simulator} {version} reads the program otherwise than \
             docs/elaboration-coverage.md records; make the record again: {printed}"
        );
    }
}

/// `$signed` and `$unsigned` take an integral argument (IEEE 1364-2005
/// §5.5.2; IEEE 1800-2017 §11.7), and a parameter of the `string` type is
/// none. Icarus Verilog 13.0 refuses the call and Verilator 5.054 reads 0,
/// which is the disagreement `elaboration-coverage.md` records. Elaboration
/// refuses it at the call, as the typing layer's evaluator reads it for it.
#[test]
fn a_string_argument_of_the_signedness_functions_is_rejected_as_icarus_rejects_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "sign-string");
    let program = concat!(
        "module top;\n",
        "  parameter string S = \"A\";\n",
        "  localparam X = $signed(S);\n",
        "  initial $display(\"%m X=%0d\", X);\n",
        "endmodule\n",
    );
    // Verilator also prints the value at elaboration; Icarus Verilog stops
    // at the call, as iapyx does.
    let reference_program = program.replace("endmodule", "  $info(\"X=%0d\", X);\nendmodule");
    let source = work.path().join("case0.sv");
    let model = work.path().join("case0.vvp");
    fs::write(&source, &reference_program).expect("the source");
    let Err(error) = ours(program, Language::SystemVerilog) else {
        panic!("iapyx accepted a `string` parameter given to `$signed`");
    };
    assert!(
        error.contains(
            "top.sv:3:18: error: `$signed` needs an integral argument, and this is a string"
        ),
        "{error}"
    );
    for (simulator, _path, version) in &references {
        // Whether each reference reads the program, and what it prints, so
        // that a moved pin which changes either reading makes the record be
        // written again.
        let (accepts, expected) = match *simulator {
            "iverilog" => (false, "The argument to $signed must be a vector type."),
            _ => (true, "X=0"),
        };
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
        assert!(
            accepted == accepts && printed.contains(expected),
            "{simulator} {version} reads the program otherwise than \
             docs/elaboration-coverage.md records; make the record again: {printed}"
        );
    }
}

/// `$rtoi` truncates a real toward zero into the 32 bits of an `integer`
/// (IEEE 1364-2005 §17.4; IEEE 1800-2017 §20.4). Of a real beyond them
/// Icarus Verilog 13.0 keeps the low 32 bits, as elaboration does, and
/// Verilator 5.054 gives -2147483648. This is the disagreement
/// `elaboration-coverage.md` records.
#[test]
fn rtoi_beyond_32_bits_wraps_as_icarus_wraps_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "rtoi-wide");
    let cases: [(&str, &str, &str, &str); 1] = [(
        concat!(
            "module top;\n",
            "  localparam integer T = $rtoi(1e10), U = $rtoi(1.5e18), V = $rtoi(1e30);\n",
            "  initial $display(\"%m T=%0d U=%0d V=%0d\", T, U, V);\n",
            "endmodule\n",
        ),
        "top T=1410065408 U=2065039360 V=0",
        "top T=1410065408 U=2065039360 V=0",
        "top T=-2147483648 U=-2147483648 V=-2147483648",
    )];
    for (index, (program, ours_expected, icarus, verilator)) in cases.iter().enumerate() {
        assert_eq!(
            ours(program, Language::SystemVerilog).unwrap(),
            [*ours_expected],
            "case {index}"
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            // What each reference prints, so that a moved pin which changes
            // either reading makes the record be written again.
            let ran = match *simulator {
                "iverilog" => run_iverilog(&source, work.path(), index),
                _ => run_verilator(&source, work.path(), index),
            };
            let printed = match ran {
                Ok(output) => lines(&output).join("\n"),
                Err(error) => error,
            };
            let expected = if *simulator == "iverilog" {
                icarus
            } else {
                verilator
            };
            assert!(
                printed.contains(expected),
                "{simulator} {version} reads case {index} otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {printed}"
            );
        }
    }
}

/// A string parameter is no number, so it is no argument of a mathematical
/// function or of a conversion (IEEE 1800-2017 §20.4, §20.8; §6.16), and
/// `$itor` takes an integer (IEEE 1364-2005 §17.4): elaboration reports
/// each at the argument and the parameter takes no value. Verilator 5.054
/// stops with an internal error for each, which says nothing of the
/// language. Icarus Verilog 13.0 reads the bytes of the string for `$ln`,
/// `$itor` and `$rtoi`, and rounds the real `$itor` takes, where the
/// standard is followed; `docs/elaboration-coverage.md` records each
/// disagreement. Measured on 2026-12-19.
#[test]
fn a_string_parameter_and_a_real_are_refused_as_the_number_functions_take_a_number() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "number-functions");
    let cases: [(&str, &[&str], &str, &str); 2] = [
        (
            concat!(
                "module top;\n",
                "  localparam string S = \"abc\";\n",
                "  localparam real A = $ln(S), B = $itor(S);\n",
                "  localparam integer C = $rtoi(S);\n",
                "  initial $display(\"%m A=%0d B=%0d C=%0d\", A, B, C);\n",
                "endmodule\n",
            ),
            &[
                "`$ln` needs an integral or a real argument, and this is a string",
                "`$itor` needs an integral argument, and this is a string",
                "`$rtoi` needs an integral or a real argument, and this is a string",
            ],
            "top A=16 B=6382179 C=6382179",
            "Number operation called with non-logic (double or string) argument",
        ),
        (
            concat!(
                "module top;\n",
                "  localparam real R = 2.5;\n",
                "  localparam real A = $itor(R), B = $itor(2.4), C = $itor(-2.5);\n",
                "  initial $display(\"%m A=%0d B=%0d C=%0d\", A, B, C);\n",
                "endmodule\n",
            ),
            &[
                "`$itor` needs an integral argument, and this is a real",
                "`$itor` needs an integral argument, and this is a real",
                "`$itor` needs an integral argument, and this is a real",
            ],
            "top A=3 B=2 C=-3",
            "Number operation called with non-logic (double or string) argument",
        ),
    ];
    for (index, (program, reports, icarus, verilator)) in cases.iter().enumerate() {
        // Each parameter reports its own argument, once.
        let parsed = Language::SystemVerilog.parse(program);
        assert!(parsed.is_ok(), "case {index}: {}", parsed.render("top.sv"));
        let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let errors: Vec<_> = elaborated
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .collect();
        let messages: Vec<&str> = errors
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert_eq!(messages, *reports, "case {index}: {}", elaborated.render());
        assert!(
            errors
                .iter()
                .all(|diagnostic| diagnostic.code == Code::Parameter),
            "case {index}: {}",
            elaborated.render()
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            // What each reference prints, so that a moved pin which changes
            // either reading makes the record be written again.
            let ran = match *simulator {
                "iverilog" => run_iverilog(&source, work.path(), index),
                _ => run_verilator(&source, work.path(), index),
            };
            let printed = match ran {
                Ok(output) => lines(&output).join("\n"),
                Err(error) => error,
            };
            let expected = if *simulator == "iverilog" {
                icarus
            } else {
                verilator
            };
            assert!(
                printed.contains(expected),
                "{simulator} {version} reads case {index} otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {printed}"
            );
        }
    }
}

/// Each line of the operator assignment program, written twice: with an
/// operator assignment or with an increment or a decrement, and as the
/// blocking assignment it stands for (IEEE 1800 §11.4.1). A line sets what
/// its second column says, runs the statement, and prints the third column
/// as `label value`; a line of a `for` header prints inside its loop.
const OPERATOR_ASSIGNMENTS: &[(&str, &str, &str, &str, &str)] = &[
    ("add", "a = 5; b = 3;", "a", "a += b;", "a = a + b;"),
    ("sub", "a = 5; b = 3;", "a", "a -= b;", "a = a - b;"),
    ("mul", "a = 5; b = 3;", "a", "a *= b;", "a = a * b;"),
    ("div", "a = 5; b = 3;", "a", "a /= b;", "a = a / b;"),
    ("rem", "a = 5; b = 3;", "a", "a %= b;", "a = a % b;"),
    ("and", "a = 5; b = 3;", "a", "a &= b;", "a = a & b;"),
    ("or", "a = 5; b = 3;", "a", "a |= b;", "a = a | b;"),
    ("xor", "a = 5; b = 3;", "a", "a ^= b;", "a = a ^ b;"),
    ("shl", "a = 5; b = 3;", "a", "a <<= b;", "a = a << b;"),
    ("shr", "a = 40; b = 3;", "a", "a >>= b;", "a = a >> b;"),
    ("ashr", "a = -40; b = 3;", "a", "a >>>= b;", "a = a >>> b;"),
    ("ashl", "a = -40; b = 3;", "a", "a <<<= b;", "a = a <<< b;"),
    ("pre", "a = 5;", "a", "++a;", "a = a + 1;"),
    ("post", "a = 5;", "a", "a++;", "a = a + 1;"),
    ("pred", "a = 5;", "a", "--a;", "a = a - 1;"),
    ("postd", "a = 5;", "a", "a--;", "a = a - 1;"),
    (
        "wadd",
        "v = 4'd15; w = 16'd1;",
        "v",
        "v += w;",
        "v = v + w;",
    ),
    (
        "wdiv",
        "v = 4'd7; w = 16'd16;",
        "v",
        "v /= w;",
        "v = v / w;",
    ),
    (
        "wrem",
        "v = 4'd7; w = 16'd16;",
        "v",
        "v %= w;",
        "v = v % w;",
    ),
    (
        "wand",
        "v = 4'd7; w = 16'd16;",
        "v",
        "v &= w;",
        "v = v & w;",
    ),
    ("wor", "v = 4'd7; w = 16'd16;", "v", "v |= w;", "v = v | w;"),
    (
        "wshl",
        "v = 4'd3; w = 16'd2;",
        "v",
        "v <<= w;",
        "v = v << w;",
    ),
    ("wmul", "v = 4'd3; w = 16'd2;", "v", "v *= w;", "v = v * w;"),
    (
        "wshr",
        "v = 4'd3; w = 16'd2;",
        "v",
        "v >>= w;",
        "v = v >> w;",
    ),
    (
        "wshl16",
        "u = 8'h10; w = 16'h8000;",
        "u",
        "u <<= w;",
        "u = u << w;",
    ),
    (
        "washr",
        "v = 4'hf; w = 16'h8000;",
        "v",
        "v >>>= w;",
        "v = v >>> w;",
    ),
    (
        "wshr16",
        "u = 8'h10; w = 16'h8000;",
        "u",
        "u >>= w;",
        "u = u >> w;",
    ),
    (
        "washl",
        "u = 8'h10; w = 16'h8000;",
        "u",
        "u <<<= w;",
        "u = u <<< w;",
    ),
    (
        "negshift",
        "n = 7; t = -4'sd3;",
        "n",
        "n <<= t;",
        "n = n << t;",
    ),
    ("wrap", "v = 4'hf;", "v", "v++;", "v = v + 1;"),
    (
        "part",
        "u = 8'h10;",
        "u",
        "u[3:0] += 1;",
        "u[3:0] = u[3:0] + 1;",
    ),
    (
        "bitsel",
        "u = 8'h10;",
        "u",
        "u[7:4]++;",
        "u[7:4] = u[7:4] + 1;",
    ),
    ("onebit", "u = 8'h10;", "u", "u[2]++;", "u[2] = u[2] + 1;"),
    ("onebitd", "u = 8'h02;", "u", "--u[1];", "u[1] = u[1] - 1;"),
    ("trunc", "u = 8'h10;", "u", "u += 8'hff;", "u = u + 8'hff;"),
    ("sdiv", "s = -8'sd9; a = 3;", "s", "s /= a;", "s = s / a;"),
    ("smul", "s = -8'sd5; a = 3;", "s", "s *= a;", "s = s * a;"),
    (
        "sshr",
        "s = -8'sd40; a = 2;",
        "s",
        "s >>>= a;",
        "s = s >>> a;",
    ),
    ("sdec", "s = -8'sd3;", "s", "s--;", "s = s - 1;"),
    ("realadd", "r = 1.5;", "r", "r += 2.25;", "r = r + 2.25;"),
    ("realdiv", "r = 8.0;", "r", "r /= 3;", "r = r / 3;"),
    ("realinc", "r = 3.5;", "r", "r++;", "r = r + 1;"),
    ("realmul", "r = 1.5;", "r", "r *= 4;", "r = r * 4;"),
    ("timeadd", "tm = 3;", "tm", "tm += 4;", "tm = tm + 4;"),
    ("timedec", "tm = 3;", "tm", "tm--;", "tm = tm - 1;"),
    (
        "concat",
        "a = 1; b = 2;",
        "a",
        "{a, b} *= 2;",
        "{a, b} = {a, b} * 2;",
    ),
    (
        "loop1",
        "",
        "",
        "for (k = 0; k < 4; k++) $display(\"loop1 %0d\", k);",
        "for (k = 0; k < 4; k = k + 1) $display(\"loop1 %0d\", k);",
    ),
    (
        "loop2",
        "",
        "",
        "for (k = 0; k < 8; k += 3) $display(\"loop2 %0d\", k);",
        "for (k = 0; k < 8; k = k + 3) $display(\"loop2 %0d\", k);",
    ),
    (
        "loop3",
        "",
        "",
        "for (k = 8; k > 4; --k) $display(\"loop3 %0d\", k);",
        "for (k = 8; k > 4; k = k - 1) $display(\"loop3 %0d\", k);",
    ),
    (
        "loop4",
        "",
        "",
        "for (k = 8; k > 4; k--) $display(\"loop4 %0d\", k);",
        "for (k = 8; k > 4; k = k - 1) $display(\"loop4 %0d\", k);",
    ),
    (
        "loop5",
        "",
        "",
        "for (k = 0; k < 2; ++k) $display(\"loop5 %0d\", k);",
        "for (k = 0; k < 2; k = k + 1) $display(\"loop5 %0d\", k);",
    ),
    (
        "loop6",
        "",
        "",
        "for (k = 2; k < 8; k <<= 1) $display(\"loop6 %0d\", k);",
        "for (k = 2; k < 8; k = k << 1) $display(\"loop6 %0d\", k);",
    ),
];

/// The operator assignment program. `written_out` writes each statement as
/// the blocking assignment it stands for.
fn operator_assignment_program(written_out: bool) -> String {
    let mut text = String::from(
        "module top;\n  int a, b, k;\n  reg [3:0] v;\n  reg [7:0] u;\n  reg [15:0] w;\n\
         reg signed [7:0] s;\n  reg signed [3:0] t;\n  longint n;\n  real r;\n  time tm;\n  initial begin\n",
    );
    for (label, set, shown, with_operator, written) in OPERATOR_ASSIGNMENTS {
        text.push_str("    ");
        text.push_str(set);
        if !set.is_empty() {
            text.push(' ');
        }
        text.push_str(if written_out { written } else { with_operator });
        if !shown.is_empty() {
            text.push_str(&format!(" $display(\"{label} %0d\", {shown});"));
        }
        text.push('\n');
    }
    text.push_str(
        "    $display(\"final a=%0d b=%0d v=%0d u=%0d k=%0d\", a, b, v, u, k);\n  end\nendmodule\n",
    );
    text
}

/// The statement of each procedural process of a design read as IEEE 1800
/// and elaborated whole.
fn lowered_statements(source: &str) -> Vec<String> {
    lowered_statements_as(Language::SystemVerilog, source)
}

/// `lowered_statements` of a design read as `language`.
fn lowered_statements_as(language: Language, source: &str) -> Vec<String> {
    let parsed = language.parse(source);
    if !parsed.is_ok() {
        panic!("the parser reports: {}", parsed.render("top.sv"));
    }
    let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(!elaborated.has_errors(), "{}", elaborated.render());
    assert!(elaborated.design.is_complete());
    let [root] = elaborated.design.roots() else {
        panic!(
            "one top-level instance, found {:?}",
            elaborated.design.roots()
        );
    };
    elaborated
        .design
        .processes_of(*root)
        .filter_map(|process| match &elaborated.design.process(process).kind {
            ProcessKind::Procedural { body, .. } => Some(elaborated.design.stmt_text(*body)),
            _ => None,
        })
        .collect()
}

/// An operator assignment and an increment or a decrement as a statement
/// stand for blocking assignments (IEEE 1800 §11.4.1): `a op= b` for
/// `a = a op b`, and `++a`, `a++`, `--a` and `a--` for `a = a + 1` and
/// `a = a - 1`. Elaboration lowers each form to the statement written out,
/// and Verilator 5.054 prints the same for the two programs. Icarus Verilog
/// 13.0 reads the same except for `/=`, `%=` and the four shift assignments
/// with a right-hand side wider than the left-hand side, and for a shift by
/// a signed count narrower than it: it reads each operand as wide as the
/// left-hand side, which is the disagreement `elaboration-coverage.md`
/// records.
#[test]
fn operator_assignments_and_increments_read_as_the_assignments_they_stand_for() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "operator-assignments");
    let sources = [false, true].map(|written_out| {
        let source = operator_assignment_program(written_out);
        let path = work
            .path()
            .join(format!("case{}.sv", usize::from(written_out)));
        fs::write(&path, &source).expect("the source");
        path
    });
    assert_eq!(
        lowered_statements(&operator_assignment_program(false)),
        lowered_statements(&operator_assignment_program(true))
    );
    for (simulator, _path, version) in &references {
        let read = |index: usize| {
            let ran = if *simulator == "iverilog" {
                run_iverilog(&sources[index], work.path(), index)
            } else {
                run_verilator(&sources[index], work.path(), index)
            };
            lines(&ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}")))
        };
        let operator_lines = read(0);
        let written_lines = read(1);
        assert_eq!(
            operator_lines.len(),
            written_lines.len(),
            "{simulator} {version}"
        );
        // What the reference prints with the operator where the statement
        // written out prints something else.
        let differences: Vec<String> = operator_lines
            .iter()
            .zip(&written_lines)
            .filter(|(with_operator, written_out)| with_operator != written_out)
            .map(|(with_operator, written_out)| format!("{with_operator} for {written_out}"))
            .collect();
        let recorded: &[&str] = if *simulator == "iverilog" {
            &[
                "negshift 0 for negshift 57344",
                "washl 16 for washl 0",
                "washr 15 for washr 0",
                "wdiv x for wdiv 0",
                "wrem x for wrem 7",
                "wshl16 16 for wshl16 0",
                "wshr16 16 for wshr16 0",
            ]
        } else {
            &[]
        };
        assert_eq!(
            differences, recorded,
            "{simulator} {version} reads an operator assignment otherwise than \
             docs/elaboration-coverage.md records; make the record again"
        );
    }
}

/// `{a, b}++` is an increment of a concatenation of left-hand sides, which
/// an increment statement takes (IEEE 1800 Annex A.6). Icarus Verilog 13.0
/// reads it as `{a, b} = {a, b} + 1`; Verilator 5.054 reports a syntax
/// error, which `elaboration-coverage.md` records. Elaboration lowers it
/// as it lowers `a++`.
#[test]
fn an_increment_of_a_concatenation_is_lowered_as_icarus_reads_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "increment-concatenation");
    let sources = ["{a, b}++;", "{a, b} = {a, b} + 1;"]
        .into_iter()
        .enumerate()
        .map(|(index, statement)| {
            let source = format!(
                "module top;\n  int a, b;\n  initial begin\n    a = 1; b = 2; {statement} \
                 $display(\"concat %0d %0d\", a, b);\n  end\nendmodule\n",
            );
            let lowered = lowered_statements(&source);
            let path = work.path().join(format!("case{index}.sv"));
            fs::write(&path, &source).expect("the source");
            (path, lowered)
        })
        .collect::<Vec<_>>();
    assert_eq!(sources[0].1, sources[1].1);
    for (simulator, _path, version) in &references {
        let read = |index: usize| {
            if *simulator == "iverilog" {
                run_iverilog(&sources[index].0, work.path(), index)
            } else {
                run_verilator(&sources[index].0, work.path(), index)
            }
        };
        assert_eq!(lines(&read(1).unwrap()), ["concat 1 3"]);
        match read(0) {
            Ok(output) => {
                assert_eq!(
                    *simulator, "iverilog",
                    "{simulator} {version} reads `{{a, b}}++`"
                );
                assert_eq!(lines(&output), ["concat 1 3"]);
            }
            Err(rejected) => {
                assert_eq!(*simulator, "verilator");
                assert!(
                    rejected.contains("syntax error, unexpected ++"),
                    "Verilator {version} refuses `{{a, b}}++` otherwise than \
                     docs/elaboration-coverage.md records: {rejected}"
                );
            }
        }
    }
}

/// An operator assignment is of IEEE 1800 (§11.4.1) and not of
/// Verilog-2005. Read as Verilog-2005, `x += 1;` is an error here and
/// Verilator 5.054 reports a syntax error; Icarus Verilog 13.0 reads it
/// under `-g2005` as it does under `-g2012`, which
/// `elaboration-coverage.md` records.
#[test]
fn an_operator_assignment_requires_systemverilog() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "operator-assignment-verilog");
    let program = "module top;\n  integer x;\n  initial x += 1;\nendmodule\n";
    let parsed = Language::Verilog2005.parse(program);
    assert!(
        parsed.is_ok(),
        "the parser reports: {}",
        parsed.render("top.v")
    );
    let elaborated = elaborate(vec![SourceFile::new("top.v", parsed)], None);
    let [diagnostic] = elaborated.diagnostics.as_slice() else {
        panic!("one diagnostic, found {}", elaborated.render());
    };
    assert_eq!(diagnostic.code, Code::Syntax);
    assert_eq!(diagnostic.message, "`+=` requires SystemVerilog");
    assert_eq!(
        elaborated.design.sources().text(diagnostic.loc.unwrap()),
        Some("+=")
    );
    let source = work.path().join("case0.v");
    let model = work.path().join("case0.vvp");
    fs::write(&source, program).expect("the source");
    for (simulator, _path, version) in &references {
        let (accepts, expected) = match *simulator {
            "iverilog" => (true, ""),
            _ => (false, "syntax error, unexpected '='"),
        };
        let flags = reference_flags(simulator, Language::Verilog2005);
        let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
        assert!(
            accepted == accepts && printed.contains(expected),
            "{simulator} {version} reads `x += 1` as Verilog-2005 otherwise than \
             docs/elaboration-coverage.md records; make the record again: {printed}"
        );
    }
}

/// Each fixture pairs a `do` loop with a hand-written comparison. Copying
/// a body that declares a static local would create two distinct variables.
fn do_loop_forms() -> [(&'static str, &'static str); 8] {
    [
        (
            "do begin x = x + 1; c = c + 1; end while (x < 3);",
            "begin x = x + 1; c = c + 1; while (x < 3) begin x = x + 1; c = c + 1; end end",
        ),
        (
            "do x = x + 1; while (x < 3);",
            "begin x = x + 1; while (x < 3) x = x + 1; end",
        ),
        (
            "do x = x + 1; while (1'bx);",
            "begin x = x + 1; while (1'bx) x = x + 1; end",
        ),
        (
            "do begin : again c = c + 1; if (c != 2) disable again; x = x + 1; end while (c < 3);",
            "begin begin : first_pass c = c + 1; if (c != 2) disable first_pass; x = x + 1; end \
             while (c < 3) begin : later_pass c = c + 1; if (c != 2) disable later_pass; \
             x = x + 1; end end",
        ),
        (
            "do @(posedge clk); while (x < 0);",
            "begin @(posedge clk); while (x < 0) @(posedge clk); end",
        ),
        (
            "do #1 x = x + 1; while (x < 0);",
            "begin #1 x = x + 1; while (x < 0) #1 x = x + 1; end",
        ),
        (
            "do begin c = c + 1; do x = x + 1; while (x < c); \
             $display(\"g pass c=%0d x=%0d m=%m\", c, x); end while (c < 3);",
            "begin c = c + 1; begin x = x + 1; while (x < c) x = x + 1; end \
             $display(\"g pass c=%0d x=%0d m=%m\", c, x); \
             while (c < 3) begin c = c + 1; begin x = x + 1; while (x < c) x = x + 1; end \
             $display(\"g pass c=%0d x=%0d m=%m\", c, x); end end",
        ),
        (
            "fork do begin c = c + 1; #1; end while (c < 3); do x = x + 1; while (x < 2); join",
            "fork begin begin c = c + 1; #1; end while (c < 3) begin c = c + 1; #1; end end \
             begin x = x + 1; while (x < 2) x = x + 1; end join",
        ),
    ]
}

/// What the references print for `do_loop_program`, in either writing.
const DO_LOOP_LINES: [&str; 11] = [
    "a x=3 c=3",
    "b x=6",
    "c x=1",
    "d x=1 c=3",
    "e x=0 c=0 t=5",
    "f x=1 t=6",
    "g pass c=1 x=1 m=top",
    "g pass c=2 x=2 m=top",
    "g pass c=3 x=3 m=top",
    "h x=3 c=3 t=6",
    "i c=4 x=4 t=7",
];

/// Builds the native or comparison program from the same fixture pairs.
fn do_loop_program(written_out: bool) -> String {
    let forms = do_loop_forms();
    let pick = |index: usize| {
        if written_out {
            forms[index].1
        } else {
            forms[index].0
        }
    };
    format!(
        concat!(
            "module top;\n",
            "  int x, c;\n",
            "  logic clk = 0;\n",
            "  initial begin\n",
            "    x = 0; c = 0;\n",
            "    {a}\n",
            "    $display(\"a x=%0d c=%0d\", x, c);\n",
            "    x = 5;\n",
            "    {b}\n",
            "    $display(\"b x=%0d\", x);\n",
            "    x = 0;\n",
            "    {c}\n",
            "    $display(\"c x=%0d\", x);\n",
            "    x = 0; c = 0;\n",
            "    {d}\n",
            "    $display(\"d x=%0d c=%0d\", x, c);\n",
            "    x = 0; c = 0;\n",
            "    {e}\n",
            "    $display(\"e x=%0d c=%0d t=%0t\", x, c, $time);\n",
            "    x = 0;\n",
            "    {f}\n",
            "    $display(\"f x=%0d t=%0t\", x, $time);\n",
            "    x = 0; c = 0;\n",
            "    {g}\n",
            "    $display(\"h x=%0d c=%0d t=%0t\", x, c, $time);\n",
            "    {h}\n",
            "    $display(\"i c=%0d x=%0d t=%0t\", c, x, $time);\n",
            "  end\n",
            "  initial begin #5 clk = 1; end\n",
            "endmodule\n",
        ),
        a = pick(0),
        b = pick(1),
        c = pick(2),
        d = pick(3),
        e = pick(4),
        f = pick(5),
        g = pick(6),
        h = pick(7),
    )
}

/// Both references produce the expected trace for each fixture pair. In
/// the named block, all three passes increment `c`, but only the second
/// reaches the increment of `x`. Elaboration retains the native loop.
#[test]
fn selected_do_loops_match_their_while_comparisons() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "do-loop");
    let sources = [false, true].map(|written_out| {
        let source = do_loop_program(written_out);
        let path = work
            .path()
            .join(format!("case{}.sv", usize::from(written_out)));
        fs::write(&path, &source).expect("the source");
        path
    });
    let lowered = lowered_statements(&do_loop_program(false));
    let [init, body, clock]: &[String] = lowered.as_slice() else {
        panic!("three processes, found {lowered:?}")
    };
    assert_eq!(init, "clk = 0;");
    assert_eq!(clock, "begin #5 clk = 1; end");
    // Each loop is held as it is written, in the order of the program, with
    // its statement and its condition as they stand.
    assert!(
        body.starts_with("begin x = 0; c = 0; do begin x = x + 1; c = c + 1; end while (x < 3); ")
    );
    assert!(body.ends_with("$display(\"i c=%0d x=%0d t=%0t\", c, x, $time); end"));
    let mut after = 0;
    for (r#loop, _) in do_loop_forms() {
        let at = body[after..]
            .find(r#loop)
            .unwrap_or_else(|| panic!("the design does not hold `{loop}` as written: {body}"));
        after += at + r#loop.len();
    }
    for (simulator, _path, version) in &references {
        let read = |index: usize| {
            let ran = if *simulator == "iverilog" {
                run_iverilog(&sources[index], work.path(), index)
            } else {
                run_verilator(&sources[index], work.path(), index)
            };
            lines(&ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}")))
        };
        let r#loop = read(0);
        let written_out = read(1);
        assert_eq!(r#loop, written_out, "{simulator} {version}");
        assert_eq!(
            r#loop, DO_LOOP_LINES,
            "{simulator} {version} prints for a `do` loop otherwise than \
             docs/elaboration-coverage.md records; make the record again"
        );
    }
}

/// A `do` loop is of IEEE 1800 (§12.7.5) and not of Verilog-2005, whose
/// `do` is an identifier: the parser reports a syntax error here, and
/// both references refuse the loop read as 1364-2005. A name the statement
/// declares is no name in the condition, which stands outside the
/// statement: both references refuse it, and elaboration reports the name.
#[test]
fn a_do_loop_requires_systemverilog_and_declares_no_name_in_its_condition() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "do-loop-verilog");
    let verilog = "module top;\n  integer x;\n  initial do x = x + 1; while (x < 3);\nendmodule\n";
    assert!(
        !Language::Verilog2005.parse(verilog).is_ok(),
        "read as Verilog-2005, `do` is an identifier"
    );
    let source = work.path().join("case0.v");
    let model = work.path().join("case0.vvp");
    fs::write(&source, verilog).expect("the source");
    for (simulator, _path, version) in &references {
        let flags = reference_flags(simulator, Language::Verilog2005);
        let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
        assert!(
            !accepted && printed.contains("syntax error"),
            "{simulator} {version} reads a `do` loop as Verilog-2005 otherwise than \
             docs/elaboration-coverage.md records; make the record again: {printed}"
        );
    }

    let systemverilog = concat!(
        "module top;\n",
        "  int x;\n",
        "  initial do begin int k = 1; x = k; end while (k);\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(systemverilog);
    assert!(
        parsed.is_ok(),
        "the parser reports: {}",
        parsed.render("top.sv")
    );
    let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let errors: Vec<&str> = elaborated
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(errors, ["nothing declares `k`"], "{}", elaborated.render());
    let source = work.path().join("case1.sv");
    fs::write(&source, systemverilog).expect("the source");
    for (simulator, _path, version) in &references {
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
        let refused = match *simulator {
            "iverilog" => "Unable to bind wire/reg/memory `k' in `top'",
            _ => "Can't find definition of variable: 'k'",
        };
        assert!(
            !accepted && printed.contains(refused),
            "{simulator} {version} reads a name of the statement of a `do` loop in its \
             condition otherwise than docs/elaboration-coverage.md records: {printed}"
        );
    }
}

/// Each fixture pairs a qualified `if` with the statement without its
/// qualifier. Every condition set satisfies its qualifier, so the two
/// writings select the same branches.
const QUALIFIED_IFS: &[(&str, &str)] = &[
    (
        "x = 2; unique if (x == 1) n = n + 1; else if (x == 2) n = n + 2; else n = n + 9;",
        "x = 2; if (x == 1) n = n + 1; else if (x == 2) n = n + 2; else n = n + 9;",
    ),
    (
        "priority if (x == 1) n = n + 1; else if (x == 2) n = n + 2; else n = n + 9;",
        "if (x == 1) n = n + 1; else if (x == 2) n = n + 2; else n = n + 9;",
    ),
    (
        "x = 5; unique0 if (x == 1) n = n + 1; else if (x == 2) n = n + 2;",
        "x = 5; if (x == 1) n = n + 1; else if (x == 2) n = n + 2;",
    ),
    (
        "priority if (x == 1) n = n + 1; else n = n + 9;",
        "if (x == 1) n = n + 1; else n = n + 9;",
    ),
    (
        "unique if (x == 1) n = n + 1; else if (x == 2) n = n + 2; else n = n + 9;",
        "if (x == 1) n = n + 1; else if (x == 2) n = n + 2; else n = n + 9;",
    ),
    ("unique0 if (x[0]) n = n + 4;", "if (x[0]) n = n + 4;"),
    (
        "priority if (x[0]) n = n + 4; else n = n + 1;",
        "if (x[0]) n = n + 4; else n = n + 1;",
    ),
];

/// What both references print for `qualified_program(QUALIFIED_IFS, _)`
/// and for the same statements without their qualifiers.
const QUALIFIED_IF_LINES: [&str; 7] = [
    "a x=2 n=2",
    "b x=2 n=4",
    "c x=5 n=4",
    "d x=5 n=13",
    "e x=5 n=22",
    "f x=5 n=26",
    "g x=5 n=30",
];

/// Each fixture pairs a qualified `case` with the statement without its
/// qualifier. Every selector matches as its qualifier claims.
const QUALIFIED_CASES: &[(&str, &str)] = &[
    (
        "x = 2; unique case (x) 1: n = n + 1; 2: n = n + 2; endcase",
        "x = 2; case (x) 1: n = n + 1; 2: n = n + 2; endcase",
    ),
    (
        "priority case (x) 1: n = n + 1; 2: n = n + 2; default: n = n + 9; endcase",
        "case (x) 1: n = n + 1; 2: n = n + 2; default: n = n + 9; endcase",
    ),
    (
        "x = 5; unique0 case (x) 1: n = n + 1; 2: n = n + 2; endcase",
        "x = 5; case (x) 1: n = n + 1; 2: n = n + 2; endcase",
    ),
    (
        "priority case (x) 1: n = n + 1; 2: n = n + 2; default: n = n + 9; endcase",
        "case (x) 1: n = n + 1; 2: n = n + 2; default: n = n + 9; endcase",
    ),
    (
        "unique case (x) 1: n = n + 1; default: n = n + 9; endcase",
        "case (x) 1: n = n + 1; default: n = n + 9; endcase",
    ),
    (
        "unique0 casez (x) 3'b1??: n = n + 4; default: n = n + 1; endcase",
        "casez (x) 3'b1??: n = n + 4; default: n = n + 1; endcase",
    ),
    (
        "priority casex (x) 3'b1x1: n = n + 8; 3'b101: n = n + 16; default: n = n + 1; endcase",
        "casex (x) 3'b1x1: n = n + 8; 3'b101: n = n + 16; default: n = n + 1; endcase",
    ),
];

/// What both references print for `qualified_program(QUALIFIED_CASES, _)`
/// and for the same statements without their qualifiers.
const QUALIFIED_CASE_LINES: [&str; 7] = [
    "a x=2 n=2",
    "b x=2 n=4",
    "c x=5 n=4",
    "d x=5 n=13",
    "e x=5 n=22",
    "f x=5 n=26",
    "g x=5 n=34",
];

/// The `$display` that follows the fixture at `index` in `qualified_program`.
fn display_of(index: usize) -> String {
    let letter = (b'a' + index as u8) as char;
    format!("$display(\"{letter} x=%0d n=%0d\", x, n);")
}

/// A program that runs each fixture after `n = 0` and prints `x` and `n`
/// after it: the fixtures as they are written, or without their
/// qualifiers.
fn qualified_program(fixtures: &[(&str, &str)], plain: bool) -> String {
    let mut text = String::from(concat!(
        "module top;\n",
        "  int x;\n",
        "  int n;\n",
        "  initial begin\n",
        "    n = 0;\n",
    ));
    for (index, (qualified, unqualified)) in fixtures.iter().enumerate() {
        text.push_str("    ");
        text.push_str(if plain { unqualified } else { qualified });
        text.push('\n');
        text.push_str("    ");
        text.push_str(&display_of(index));
        text.push('\n');
    }
    text.push_str(concat!("  end\n", "endmodule\n"));
    text
}

/// Builds and runs `source` with Verilator, and returns whether its model
/// ended cleanly and what it printed, the standard output then the
/// standard error.
fn verilator_model(source: &Path, work: &Path, index: usize) -> (bool, String) {
    let model =
        build_verilator_as(None, source, work, index).unwrap_or_else(|error| panic!("{error}"));
    let run = Command::new(&model)
        .output()
        .expect("run the model Verilator built");
    let mut printed = String::from_utf8_lossy(&run.stdout).into_owned();
    printed.push_str(&String::from_utf8_lossy(&run.stderr));
    (run.status.success(), printed)
}

/// A set of qualified fixtures, the lines both references print for them
/// and for the statements without their qualifiers, and whether Icarus
/// Verilog 13.0 reads the qualified statements.
struct QualifiedSet {
    fixtures: &'static [(&'static str, &'static str)],
    lines: [&'static str; 7],
    icarus_reads: bool,
}

const QUALIFIED_SETS: [QualifiedSet; 2] = [
    QualifiedSet {
        fixtures: QUALIFIED_IFS,
        lines: QUALIFIED_IF_LINES,
        icarus_reads: false,
    },
    QualifiedSet {
        fixtures: QUALIFIED_CASES,
        lines: QUALIFIED_CASE_LINES,
        icarus_reads: true,
    },
];

/// A `unique`, `unique0` or `priority` before an `if` or a `case` (IEEE
/// 1800 §12.4.2, §12.5.3) is held on the statement, and the statement selects the
/// branch it selects without its qualifier: Verilator 5.054 prints the
/// same for each fixture and for the statement without its qualifier, and
/// so does Icarus Verilog 13.0 for the qualified `case` statements. Icarus
/// Verilog 13.0 refuses a qualified `if` with a syntax error, which
/// `elaboration-coverage.md` records.
#[test]
fn qualified_statements_select_as_the_unqualified_ones_do() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "qualified-statements");
    for (
        set,
        QualifiedSet {
            fixtures,
            lines: expected,
            icarus_reads,
        },
    ) in QUALIFIED_SETS.iter().enumerate()
    {
        let sources = [false, true].map(|plain| {
            let path = work
                .path()
                .join(format!("case{set}{}.sv", usize::from(plain)));
            fs::write(&path, qualified_program(fixtures, plain)).expect("the source");
            path
        });
        // Each statement is held as it is written, with its qualifier: with
        // the keywords taken out, its text is that of the statement written
        // without its qualifier.
        let plain_lowered = lowered_statements(&qualified_program(fixtures, true));
        let qualified_lowered = lowered_statements(&qualified_program(fixtures, false));
        let [plain]: &[String] = plain_lowered.as_slice() else {
            panic!("one process in the program without qualifiers")
        };
        let [qualified]: &[String] = qualified_lowered.as_slice() else {
            panic!("one process in the program with qualifiers")
        };
        let mut stripped = qualified.clone();
        let mut qualifiers = 0;
        for keyword in ["unique", "unique0", "priority"] {
            for statement in ["if (", "case"] {
                let with = format!(" {keyword} {statement}");
                qualifiers += stripped.matches(&with).count();
                stripped = stripped.replace(&with, &format!(" {statement}"));
            }
        }
        assert_eq!(
            qualifiers,
            fixtures.len(),
            "each fixture carries one qualifier: {qualified}"
        );
        assert_eq!(
            &stripped, plain,
            "elaboration does not hold the qualified statements as written"
        );
        for (simulator, _path, version) in &references {
            let read = |index: usize| {
                if *simulator == "iverilog" {
                    run_iverilog(&sources[index], work.path(), set * 2 + index)
                } else {
                    run_verilator(&sources[index], work.path(), set * 2 + index)
                }
            };
            if *simulator == "iverilog" && !icarus_reads {
                let error = read(0).unwrap_err();
                assert!(
                    error.starts_with("iverilog rejected the program")
                        && error.contains("syntax error"),
                    "Icarus Verilog {version} reads a qualified `if` otherwise than \
                     docs/elaboration-coverage.md records: {error}"
                );
                continue;
            }
            let qualified =
                lines(&read(0).unwrap_or_else(|error| panic!("{simulator} {version}: {error}")));
            let plain =
                lines(&read(1).unwrap_or_else(|error| panic!("{simulator} {version}: {error}")));
            assert_eq!(qualified, plain, "{simulator} {version}");
            assert_eq!(
                qualified, expected,
                "{simulator} {version} prints for a qualified statement otherwise than \
                 docs/elaboration-coverage.md records; make the record again"
            );
        }
    }
}

/// What each reference does when the claim of a qualifier does not hold.
/// iapyx does not simulate, and the check belongs to the kernel: what
/// elaboration gives it is the qualifier each statement was written with.
/// Verilator 5.054 stops the run with `$stop` for every violation but a
/// `priority if` with no condition true, which it does not check. Icarus
/// Verilog 13.0 refuses a qualified `if`; it warns and continues when a
/// `unique case` or a `priority case` has no match, and makes no check of
/// the rest, noting at compile time `Case unique/unique0 qualities are
/// ignored`.
#[test]
fn a_violated_qualifier_stops_verilator_and_warns_in_icarus_verilog() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "qualified-violations");
    // The statement, what Verilator 5.054 prints as it stops, and what
    // Icarus Verilog 13.0 warns.
    let violations: [(&str, Option<&str>, Option<&str>); 8] = [
        (
            "x = 3; unique if (x == 1) n = n + 1; else if (x == 2) n = n + 2;",
            Some("'unique if' statement violated"),
            None,
        ),
        (
            "x = 1; unique if (x == 1) n = n + 1; else if (x < 3) n = n + 2;",
            Some("'unique if' statement violated"),
            None,
        ),
        (
            "x = 1; unique0 if (x == 1) n = n + 1; else if (x < 3) n = n + 2;",
            Some("'unique if' statement violated"),
            None,
        ),
        (
            "x = 3; priority if (x == 1) n = n + 1; else if (x == 2) n = n + 2;",
            None,
            None,
        ),
        (
            "unique case (3) 1: n = n + 1; 2: n = n + 2; endcase",
            Some("unique case, but none matched"),
            Some("value is unhandled for priority or unique case statement"),
        ),
        (
            "unique case (1) 1: n = n + 1; 1: n = n + 2; endcase",
            Some("unique case, but multiple matches found"),
            None,
        ),
        (
            "unique0 case (1) 1: n = n + 1; 1: n = n + 2; endcase",
            Some("unique0 case, but multiple matches found"),
            None,
        ),
        (
            "priority case (3) 1: n = n + 1; 2: n = n + 2; endcase",
            Some("priority case, but non-match found"),
            Some("value is unhandled for priority or unique case statement"),
        ),
    ];
    for (index, (statement, stopped, warned)) in violations.iter().enumerate() {
        let program = format!(
            concat!(
                "module top;\n",
                "  int x;\n",
                "  int n;\n",
                "  initial begin\n",
                "    n = 0;\n",
                "    {statement}\n",
                "    $display(\"n=%0d\", n);\n",
                "  end\n",
                "endmodule\n",
            ),
            statement = statement
        );
        assert_eq!(
            lowered_statements(&program),
            [format!(
                "begin n = 0; {statement} $display(\"n=%0d\", n); end"
            )]
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &program).expect("the source");
        let case = statement.contains("case");
        for (simulator, _path, version) in &references {
            if *simulator == "iverilog" {
                let model = work.path().join(format!("case{index}.vvp"));
                let flags = reference_flags(simulator, Language::SystemVerilog);
                let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
                if !case {
                    assert!(
                        !accepted && printed.contains("syntax error"),
                        "Icarus Verilog {version} reads `{statement}` otherwise than \
                         docs/elaboration-coverage.md records: {printed}"
                    );
                    continue;
                }
                assert!(accepted, "Icarus Verilog {version}: {printed}");
                assert_eq!(
                    printed.contains("Case unique/unique0 qualities are ignored"),
                    statement.contains("unique"),
                    "Icarus Verilog {version} reports `{statement}` at compile time \
                     otherwise than docs/elaboration-coverage.md records: {printed}"
                );
                let printed = run_iverilog(&source, work.path(), index)
                    .unwrap_or_else(|error| panic!("iverilog {version}: {error}"));
                let unhandled = printed.contains("value is unhandled");
                assert_eq!(
                    unhandled,
                    warned.is_some(),
                    "Icarus Verilog {version} reads `{statement}` otherwise than \
                     docs/elaboration-coverage.md records: {printed}"
                );
                assert!(
                    printed.contains(&format!("n={}\n", if warned.is_some() { 0 } else { 1 })),
                    "Icarus Verilog {version} does not run past `{statement}`: {printed}"
                );
            } else {
                let (clean, printed) = verilator_model(&source, work.path(), index);
                match stopped {
                    Some(stopped) => assert!(
                        !clean && printed.contains(stopped) && printed.contains("Verilog $stop"),
                        "verilator {version} reads `{statement}` otherwise than \
                         docs/elaboration-coverage.md records: {printed}"
                    ),
                    None => assert!(
                        clean && printed.contains("n=0"),
                        "verilator {version} reads `{statement}` otherwise than \
                         docs/elaboration-coverage.md records: {printed}"
                    ),
                }
            }
        }
    }
}

/// The qualifiers are of IEEE 1800 (§12.4.2, §12.5.3) and not of Verilog-2005,
/// whose `unique` and `priority` are identifiers: the parser reports a
/// syntax error here, and both references refuse the statements read as
/// 1364-2005.
#[test]
fn a_qualified_statement_requires_systemverilog() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "qualified-verilog");
    let verilog = concat!(
        "module top;\n",
        "  integer x, n;\n",
        "  initial begin\n",
        "    unique if (x == 1) n = 1; else n = 2;\n",
        "    priority case (x) 1: n = 3; endcase\n",
        "  end\n",
        "endmodule\n",
    );
    assert!(
        !Language::Verilog2005.parse(verilog).is_ok(),
        "read as Verilog-2005, `unique` and `priority` are identifiers"
    );
    let source = work.path().join("case0.v");
    let model = work.path().join("case0.vvp");
    fs::write(&source, verilog).expect("the source");
    for (simulator, _path, version) in &references {
        let flags = reference_flags(simulator, Language::Verilog2005);
        let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
        assert!(
            !accepted && printed.contains("syntax error"),
            "{simulator} {version} reads a qualified statement as Verilog-2005 otherwise than \
             docs/elaboration-coverage.md records; make the record again: {printed}"
        );
    }
}

/// `edge` in an event control is a posedge or a negedge, detected on the
/// least significant bit of the expression (IEEE 1800 §9.4.2). Icarus
/// Verilog 13.0 and Verilator 5.054 read it alike, and elaboration holds
/// the item with its edge.
#[test]
fn edge_events_trigger_on_a_posedge_or_a_negedge_as_the_references_do() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "edge-events");
    let program = concat!(
        "module top;\n",
        "  logic clk = 0;\n",
        "  int n = 0, p = 0, c = 0;\n",
        "  always #5 clk = ~clk;\n",
        "  always @(edge clk) n = n + 1;\n",
        "  always @(posedge clk) p = p + 1;\n",
        "  always @(clk) c = c + 1;\n",
        "  initial begin\n",
        "    #52 $display(\"edge=%0d posedge=%0d plain=%0d\", n, p, c);\n",
        "    $finish(0);\n",
        "  end\n",
        "endmodule\n",
    );
    let lowered = lowered_statements(program);
    let controls: Vec<&str> = lowered
        .iter()
        .filter(|body| body.starts_with("@("))
        .map(String::as_str)
        .collect();
    assert_eq!(
        controls,
        [
            "@(edge clk) n = n + 1;",
            "@(posedge clk) p = p + 1;",
            "@(clk) c = c + 1;",
        ]
    );
    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _path, version) in &references {
        let printed = if *simulator == "iverilog" {
            run_iverilog(&source, work.path(), 0)
        } else {
            run_verilator(&source, work.path(), 0)
        }
        .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(
            lines(&printed),
            ["edge=10 posedge=5 plain=10"],
            "{simulator} {version} reads `edge` otherwise than docs/elaboration-coverage.md \
             records; make the record again"
        );
    }
}

/// Both references distinguish a real edge operand (IEEE 1800 §6.12.1)
/// from a change of a real variable or an edge on a comparison result.
#[test]
fn edge_controls_agree_with_the_references_on_real_expressions() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "real-edge-operands");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    for (event, valid) in [
        ("edge r", false),
        ("edge (r + 1.0)", false),
        ("r", true),
        ("edge (r > 0.0)", true),
    ] {
        let program = format!("module top; real r; logic q; always @({event}) q = 1; endmodule");
        let result = ours(&program, Language::SystemVerilog);
        assert_eq!(result.is_ok(), valid, "@({event}): {result:?}");
        fs::write(&source, program).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
            assert_eq!(
                accepted, valid,
                "{simulator} {version}: @({event}): {stderr}"
            );
        }
    }
}

/// The `iff` qualifier of an event control (IEEE 1800 §9.4.2.3): the
/// expression triggers only while the expression after `iff` is true,
/// which is evaluated when the qualified expression changes and not when
/// it changes itself, and `iff` has precedence over `or`, qualifying the
/// item it follows. Verilator 5.054 reads it so, and elaboration holds the
/// condition on that item. Icarus Verilog 13.0 refuses every `iff` with a
/// syntax error, which `elaboration-coverage.md` records.
#[test]
fn iff_qualifies_the_item_it_follows_as_verilator_reads_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "iff-qualifier");
    // A program, the control elaboration holds, and what Verilator 5.054 prints.
    let programs: [(&str, &str, &[&str]); 3] = [
        (
            concat!(
                "module top;\n",
                "  logic [31:0] a = 0;\n",
                "  logic enable = 0;\n",
                "  logic [31:0] y = 0;\n",
                "  int n = 0;\n",
                "  always @(a iff enable == 1) begin y <= a; n = n + 1; end\n",
                "  initial begin\n",
                "    #5 a = 1;\n",
                "    #5 enable = 1;\n",
                "    #5 a = 2;\n",
                "    #5 enable = 0;\n",
                "    #5 a = 3;\n",
                "    #5 $display(\"y=%0d n=%0d\", y, n);\n",
                "    $finish(0);\n",
                "  end\n",
                "endmodule\n",
            ),
            "@(a iff enable == 1) begin y <= a; n = n + 1; end",
            &["y=2 n=1"],
        ),
        (
            concat!(
                "module top;\n",
                "  logic clk = 0, en = 0;\n",
                "  int n = 0;\n",
                "  always #5 clk = ~clk;\n",
                "  always @(posedge clk iff en) n = n + 1;\n",
                "  initial begin\n",
                "    #12 en = 1;\n",
                "    #40 en = 0;\n",
                "    #20 $display(\"n=%0d\", n);\n",
                "    $finish(0);\n",
                "  end\n",
                "endmodule\n",
            ),
            "@(posedge clk iff en) n = n + 1;",
            &["n=4"],
        ),
        (
            concat!(
                "module top;\n",
                "  logic a = 0, b = 0, c = 0;\n",
                "  int n = 0;\n",
                "  always @(a or b iff c) n = n + 1;\n",
                "  initial begin\n",
                "    #5 a = 1;\n",
                "    #5 $display(\"t=%0t n=%0d\", $time, n);\n",
                "    #5 b = 1;\n",
                "    #5 $display(\"t=%0t n=%0d\", $time, n);\n",
                "    #5 c = 1;\n",
                "    #5 a = 0;\n",
                "    #5 $display(\"t=%0t n=%0d\", $time, n);\n",
                "    $finish(0);\n",
                "  end\n",
                "endmodule\n",
            ),
            "@(a or b iff c) n = n + 1;",
            &["t=10 n=1", "t=20 n=1", "t=35 n=2"],
        ),
    ];
    for (index, (program, held, expected)) in programs.iter().enumerate() {
        let lowered = lowered_statements(program);
        let controls: Vec<&str> = lowered
            .iter()
            .filter(|body| body.starts_with("@("))
            .map(String::as_str)
            .collect();
        assert_eq!(
            controls,
            [*held],
            "elaboration does not hold the control as it is written"
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            let read = || {
                if *simulator == "iverilog" {
                    run_iverilog(&source, work.path(), index)
                } else {
                    run_verilator(&source, work.path(), index)
                }
            };
            if *simulator == "iverilog" {
                let error = read().unwrap_err();
                assert!(
                    error.starts_with("iverilog rejected the program")
                        && error.contains("syntax error"),
                    "Icarus Verilog {version} reads an `iff` qualifier otherwise than \
                     docs/elaboration-coverage.md records: {error}"
                );
                continue;
            }
            let printed = read().unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(
                lines(&printed),
                *expected,
                "{simulator} {version} reads an `iff` qualifier otherwise than \
                 docs/elaboration-coverage.md records; make the record again"
            );
        }
    }
}

/// `edge` in an event control and the `iff` qualifier are of IEEE 1800
/// (§9.4.2, A.6.5). An edge keyword or `iff` in an unparenthesized
/// event control and the `edge [01]` of a timing check are syntax errors
/// here. Icarus Verilog 13.0 and Verilator 5.054 refuse the misplaced
/// forms read as IEEE 1800 and refuse `iff` read as 1364-2005.
/// In 1364-2005 mode Icarus Verilog refuses `@(edge clk)` and
/// Verilator accepts it, as recorded in `elaboration-coverage.md`.
#[test]
fn edge_and_iff_require_systemverilog_and_their_misplaced_forms_are_refused_as_the_references_refuse_them(
) {
    let references = references();
    let work = Scratch::new("iapyx-elab", "edge-and-iff-syntax");
    let mut failures = Vec::new();
    // The language, the program, how it is written, the error iapyx
    // reports, and what Icarus Verilog 13.0 and Verilator 5.054 print.
    let cases = [
        (
            Language::Verilog2005,
            concat!(
                "module top;\n",
                "  reg clk, en;\n",
                "  integer n;\n",
                "  initial clk = 0;\n",
                "  always #5 clk = ~clk;\n",
                "  always @(posedge clk iff en) n = n + 1;\n",
                "  initial begin\n",
                "    en = 0; n = 0;\n",
                "    #12 en = 1;\n",
                "    #40 en = 0;\n",
                "    #20 $display(\"n=%0d\", n);\n",
                "    $finish(0);\n",
                "  end\n",
                "endmodule\n",
            ),
            "`@(posedge clk iff en)` read as Verilog-2005",
            "top.sv:6:24: error: expected `)`, found `iff`",
            "syntax error",
            "syntax error, unexpected IDENTIFIER-for-type",
        ),
        (
            Language::SystemVerilog,
            concat!(
                "module top;\n",
                "  logic clk, en, x;\n",
                "  always @clk iff en x = 1;\n",
                "endmodule\n",
            ),
            "`@clk iff en`",
            "top.sv:3:15: error: expected a statement, found `iff`",
            "syntax error",
            "syntax error, unexpected iff",
        ),
        (
            Language::SystemVerilog,
            "module top;\n  logic clk, q;\n  always @edge clk q = 1;\nendmodule\n",
            "`@edge clk`",
            "top.sv:3:11: error: an edge keyword in an event control requires parentheses",
            "syntax error",
            "syntax error, unexpected edge",
        ),
        (
            Language::SystemVerilog,
            concat!(
                "module top;\n",
                "  logic clk, x;\n",
                "  always @(edge [01] clk) x = 1;\n",
                "endmodule\n",
            ),
            "`@(edge [01] clk)`",
            "top.sv:3:17: error: expected an expression, found `[`",
            "syntax error",
            "syntax error, unexpected '['",
        ),
    ];
    for (index, (language, program, written, reported, icarus, verilator)) in
        cases.into_iter().enumerate()
    {
        match ours(program, language) {
            Err(error) if error.contains(reported) => {}
            Err(error) => failures.push(format!("{written}: iapyx reports otherwise: {error}")),
            Ok(lines) => failures.push(format!("{written}: iapyx accepted the program: {lines:?}")),
        }
        let source = work.path().join(format!(
            "case{index}.{}",
            if language == Language::Verilog2005 {
                "v"
            } else {
                "sv"
            }
        ));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            let expected = if *simulator == "iverilog" {
                icarus
            } else {
                verilator
            };
            let model = work.path().join(format!("case{index}.vvp"));
            let flags = reference_flags(simulator, language);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            if accepted || !printed.contains(expected) {
                failures.push(format!(
                    "{written} read as {language:?}: {simulator} {version} reads the program \
                     otherwise than docs/elaboration-coverage.md records, which expects \
                     `{expected}`; make the record again: {printed}"
                ));
            }
        }
    }

    // Read as 1364-2005, `edge` is where the references disagree.
    let program = concat!(
        "module top;\n",
        "  reg clk;\n",
        "  integer n;\n",
        "  initial clk = 0;\n",
        "  always #5 clk = ~clk;\n",
        "  always @(edge clk) n = n + 1;\n",
        "  initial begin\n",
        "    n = 0;\n",
        "    #52 $display(\"n=%0d\", n);\n",
        "    $finish(0);\n",
        "  end\n",
        "endmodule\n",
    );
    match ours(program, Language::Verilog2005) {
        Err(error)
            if error.contains("top.sv:6:12: error: expected an expression, found `edge`") => {}
        Err(error) => failures.push(format!(
            "`@(edge clk)` read as Verilog-2005: iapyx reports otherwise: {error}"
        )),
        Ok(lines) => failures.push(format!(
            "`@(edge clk)` read as Verilog-2005: iapyx accepted the program: {lines:?}"
        )),
    }
    let source = work.path().join("edge.v");
    fs::write(&source, program).expect("the source");
    for (simulator, _path, version) in &references {
        if *simulator == "iverilog" {
            let model = work.path().join("edge.vvp");
            let flags = reference_flags(simulator, Language::Verilog2005);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            if accepted || !printed.contains("Edge event requires SystemVerilog.") {
                failures.push(format!(
                    "`@(edge clk)` read as Verilog-2005: Icarus Verilog {version} reads it \
                     otherwise than docs/elaboration-coverage.md records, which expects \
                     `Edge event requires SystemVerilog.`; make the record again: {printed}"
                ));
            }
        } else {
            let printed = run_verilator_as(Some("1364-2005"), &source, work.path(), 7)
                .unwrap_or_else(|error| panic!("verilator {version}: {error}"));
            if lines(&printed) != ["n=10"] {
                failures.push(format!(
                    "`@(edge clk)` read as Verilog-2005: verilator {version} reads it otherwise \
                     than docs/elaboration-coverage.md records, which expects `n=10`; make the \
                     record again: {printed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A `for` header lists two or more assignments in its initialization and
/// in its step (IEEE 1800 Annex A.6.8): each is lowered in order, and two
/// or more of a clause are the statements of a block without a name.
/// Verilator 5.054 runs the loops as written. Icarus Verilog 13.0 refuses
/// the header with a syntax error under `-g2012` as under `-g2005`, which
/// `elaboration-coverage.md` records. Read as Verilog-2005, which gives
/// each clause one assignment, a second is an error here at the comma
/// before it: Icarus Verilog 13.0 refuses it under `-g2005`, and Verilator
/// 5.054 reads it as 1364-2005.
#[test]
fn for_headers_with_two_assignments_in_a_clause_read_as_verilator_reads_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "for-header-assignments");
    let program = concat!(
        "module top;\n",
        "  int i, j, c;\n",
        "  initial begin\n",
        "    for (i = 0, j = 10; i < j; i = i + 1, j = j - 1) c = c + 1;\n",
        "    $display(\"first c=%0d i=%0d j=%0d\", c, i, j);\n",
        "    c = 0;\n",
        "    for (int k = 0, m = 10; k < m; k++, m--) c = c + 1;\n",
        "    $display(\"second c=%0d\", c);\n",
        "    for (i = 0, j = 0; i < 3; i++, j += i) c = c + j;\n",
        "    $display(\"third c=%0d i=%0d j=%0d\", c, i, j);\n",
        "  end\n",
        "endmodule\n",
    );
    let statements = [
        "for (begin i = 0; j = 10; end; i < j; begin i = i + 1; j = j - 1; end) c = c + 1;",
        "$display(\"first c=%0d i=%0d j=%0d\", c, i, j);",
        "c = 0;",
        "for (begin k = 0; m = 10; end; k < m; begin k = k + 1; m = m - 1; end) c = c + 1;",
        "$display(\"second c=%0d\", c);",
        "for (begin i = 0; j = 0; end; i < 3; begin i = i + 1; j = j + i; end) c = c + j;",
        "$display(\"third c=%0d i=%0d j=%0d\", c, i, j);",
    ];
    assert_eq!(
        lowered_statements(program),
        [format!("begin {} end", statements.join(" ")).as_str()]
    );
    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _path, version) in &references {
        if *simulator == "iverilog" {
            let error = run_iverilog(&source, work.path(), 0).unwrap_err();
            assert!(
                error.starts_with("iverilog rejected the program")
                    && error.contains("syntax error"),
                "Icarus Verilog {version} reads a `for` header with two assignments in a \
                 clause otherwise than docs/elaboration-coverage.md records: {error}"
            );
        } else {
            let printed = run_verilator(&source, work.path(), 0)
                .unwrap_or_else(|error| panic!("verilator {version}: {error}"));
            assert_eq!(
                lines(&printed),
                ["first c=5 i=5 j=5", "second c=5", "third c=9 i=3 j=6"],
                "verilator {version} reads a `for` header with two assignments in a clause \
                 otherwise than docs/elaboration-coverage.md records"
            );
        }
    }

    // Read as Verilog-2005, a second assignment in a clause is an error at
    // the comma before it (IEEE 1364-2005 Annex A.6.8). Icarus Verilog
    // 13.0 refuses the header under `-g2005` as under `-g2012`; Verilator
    // 5.054 reads it as 1364-2005 and runs the loop as written.
    let verilog = concat!(
        "module top;\n",
        "  integer i, j, c;\n",
        "  initial begin\n",
        "    for (i = 0, j = 10; i < j; i = i + 1, j = j - 1) c = c + 1;\n",
        "    $display(\"c=%0d i=%0d j=%0d\", c, i, j);\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::Verilog2005.parse(verilog);
    assert!(
        parsed.is_ok(),
        "the parser reports: {}",
        parsed.render("top.v")
    );
    let elaborated = elaborate(vec![SourceFile::new("top.v", parsed)], None);
    let syntax: Vec<&str> = elaborated
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == Code::Syntax)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        syntax,
        [
            "a second assignment in the initialization of a `for` header requires SystemVerilog",
            "a second assignment in the step of a `for` header requires SystemVerilog",
        ],
        "{}",
        elaborated.render()
    );
    assert_eq!(elaborated.diagnostics.len(), 2, "{}", elaborated.render());
    for diagnostic in &elaborated.diagnostics {
        assert_eq!(
            elaborated.design.sources().text(diagnostic.loc.unwrap()),
            Some(",")
        );
    }
    let source = work.path().join("case1.v");
    let model = work.path().join("case1.vvp");
    fs::write(&source, verilog).expect("the source");
    for (simulator, _path, version) in &references {
        if *simulator == "iverilog" {
            for generation in ["-g2005", "-g2012"] {
                let (accepted, printed) =
                    reference_stderr(simulator, &[generation, "-s", "top"], &source, &model);
                assert!(
                    !accepted && printed.contains("Incomprehensible for loop"),
                    "Icarus Verilog {version} reads a `for` header with two assignments as \
                     {generation} otherwise than docs/elaboration-coverage.md records: {printed}"
                );
            }
        } else {
            let printed = run_verilator_as(Some("1364-2005"), &source, work.path(), 1)
                .unwrap_or_else(|error| panic!("verilator {version}: {error}"));
            assert_eq!(
                lines(&printed),
                ["c=5 i=5 j=5"],
                "verilator {version} reads a `for` header with two assignments as 1364-2005 \
                 otherwise than docs/elaboration-coverage.md records"
            );
        }
    }
}

/// The initialization of a `for` statement is a list of variable
/// assignments, `variable_lvalue = expression` (IEEE 1800 Annex A.6.8); an
/// increment, a decrement and an operator assignment are `for_step_assignment`
/// alone. Icarus Verilog 13.0 and Verilator each refuse `for (++i; i < 1; i =
/// i + 1)`, and `i++`, `--i`, `i--` and `i += 1` in its place, with a syntax
/// error, read as IEEE 1800 and as 1364-2005, and each is an error at the
/// operator here. The verdicts were measured with Verilator 5.050, the
/// unpinned local release, on 2026-12-20; `tools/oracle/pins.toml` pins
/// 5.054, which the `pinned-oracles` job runs. The same header with `=` is
/// read by both.
#[test]
fn a_for_initialization_with_an_operator_assignment_is_a_syntax_error_as_the_references_refuse_it()
{
    let references = references();
    let work = Scratch::new("iapyx-elab", "for-header-initialization-operator");
    let mut failures = Vec::new();
    // Each header with `@` before the operator of its initialization, and
    // that operator. The step assigns with `=`.
    let headers = [
        ("@++i; i < 1; i = i + 1", "++"),
        ("i@++; i < 1; i = i + 1", "++"),
        ("@--i; i < 1; i = i + 1", "--"),
        ("i@--; i < 1; i = i + 1", "--"),
        ("i @+= 1; i < 1; i = i + 1", "+="),
    ];
    let extension = |language: Language| {
        if language == Language::Verilog2005 {
            "v"
        } else {
            "sv"
        }
    };
    for (index, (header, operator)) in headers.into_iter().enumerate() {
        for language in [Language::SystemVerilog, Language::Verilog2005] {
            let marked =
                format!("module top;\n  integer i;\n  initial for ({header}) ;\nendmodule\n");
            let at = marked.find('@').unwrap();
            let line = marked[..at].matches('\n').count() + 1;
            // The operator stands where `@` does once it is removed.
            let column = at - marked[..at].rfind('\n').unwrap_or(0);
            let written = format!("`for ({})`", header.replace('@', ""));
            let program = marked.replace('@', "");
            // Both parsers report the operator. The SystemVerilog diagnostic
            // also names the rule for the initialization clause.
            let expected = if language == Language::SystemVerilog {
                format!(
                    "top.sv:{line}:{column}: error: an assignment in the initialization of a \
                     `for` header uses `=`, not `{operator}`"
                )
            } else {
                format!("top.sv:{line}:{column}: error:")
            };
            match ours(&program, language) {
                Err(reported) if reported.contains(&expected) => {}
                Err(reported) => failures.push(format!(
                    "{written} read as {language:?}: iapyx reports otherwise: {reported}"
                )),
                Ok(lines) => failures.push(format!(
                    "{written} read as {language:?}: iapyx accepted the program: {lines:?}"
                )),
            }
            let source = work
                .path()
                .join(format!("case{index}.{}", extension(language)));
            fs::write(&source, &program).expect("the source");
            for (simulator, _path, version) in &references {
                // What each reference prints for the program, so that a
                // moved pin which changes either reading makes the record
                // be written again. As 1364-2005 Verilator names the `+` or
                // the `-` alone.
                let expected = if *simulator == "iverilog" || language == Language::Verilog2005 {
                    "syntax error".to_owned()
                } else {
                    format!("syntax error, unexpected {operator}")
                };
                let model = work.path().join(format!("case{index}.vvp"));
                let flags = reference_flags(simulator, language);
                let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
                if accepted || !printed.contains(&expected) {
                    failures.push(format!(
                        "{written} read as {language:?}: {simulator} {version} reads the program \
                         otherwise than docs/elaboration-coverage.md records, which expects \
                         `{expected}`; make the record again: {printed}"
                    ));
                }
            }
        }
    }

    // The same header with `=` is read by both references in both languages.
    let control =
        "module top;\n  integer i;\n  initial for (i = 0; i < 1; i = i + 1) ;\nendmodule\n";
    for language in [Language::SystemVerilog, Language::Verilog2005] {
        let source = work.path().join(format!("control.{}", extension(language)));
        fs::write(&source, control).expect("the source");
        if let Err(reported) = ours(control, language) {
            failures.push(format!(
                "`for (i = 0; ...)` read as {language:?}: iapyx reports: {reported}"
            ));
        }
        for (simulator, _path, version) in &references {
            let model = work.path().join("control.vvp");
            let flags = reference_flags(simulator, language);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            if !accepted {
                failures.push(format!(
                    "`for (i = 0; ...)` read as {language:?}: {simulator} {version} refuses \
                     it: {printed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The step of a `for` header takes a subroutine call (IEEE 1800-2017
/// §12.7.1 and A.6.8), alone or in any position of the list: a system
/// function, and a task of the design, a `void` function and a system task,
/// which return no value. Each is lowered as the statement it is. Verilator
/// 5.054 runs the loops as written; Icarus Verilog 13.0 refuses each header
/// with a syntax error.
#[test]
fn subroutine_calls_in_for_steps_keep_their_position() {
    /// A program, its statements as lowered, the lines Icarus Verilog
    /// refuses and what Verilator prints, sorted.
    type Case<'a> = (&'a str, &'a [&'a str], &'a [usize], &'a [&'a str]);
    let functions = r#"module top;
        integer i;
        initial begin
            for (int k = 0; k < 1; $sscanf("3", "%d", i)) k++;
            for (int j = 0; j < 3; j++, $sscanf("7", "%d", i), i += j) $display("seen %0d %0d", j, i);
            $display("final %0d", i);
        end
    endmodule"#;
    let tasks = r#"module top;
        integer i;
        task automatic t(input int x); i = x + 1; endtask
        function automatic void v(input int x); i = x + 1; endfunction
        initial begin
            for (i = 0; i < 2; t(i)) $display("task %0d", i);
            for (i = 0; i < 2; v(i)) $display("void %0d", i);
            for (i = 0; i < 1; $display("step %0d", i)) i = i + 1;
            for (int j = 0; j < 2; j++, t(j)) $display("list %0d %0d", j, i);
            $display("final %0d", i);
        end
    endmodule"#;
    let cases: [Case; 2] = [
        (
            functions,
            &[
                "for (k = 0; k < 1; $sscanf(\"3\", \"%d\", i)) k = k + 1;",
                "for (j = 0; j < 3; begin j = j + 1; $sscanf(\"7\", \"%d\", i); i = i + j; end) $display(\"seen %0d %0d\", j, i);",
                "$display(\"final %0d\", i);",
            ],
            &[4, 5],
            &["final 10", "seen 0 3", "seen 1 8", "seen 2 9"],
        ),
        (
            tasks,
            &[
                "for (i = 0; i < 2; t(i)) $display(\"task %0d\", i);",
                "for (i = 0; i < 2; v(i)) $display(\"void %0d\", i);",
                "for (i = 0; i < 1; $display(\"step %0d\", i)) i = i + 1;",
                "for (j = 0; j < 2; begin j = j + 1; t(j); end) $display(\"list %0d %0d\", j, i);",
                "$display(\"final %0d\", i);",
            ],
            &[6, 7, 8, 9],
            &[
                "final 3", "list 0 1", "list 1 2", "step 1", "task 0", "task 1", "void 0",
                "void 1",
            ],
        ),
    ];

    let references = references();
    let work = Scratch::new("iapyx-elab", "for-step-calls");
    let path = work.path().join("top.sv");
    for (index, (source, steps, refused, printed)) in cases.into_iter().enumerate() {
        assert_eq!(
            lowered_statements(source),
            [format!("begin {} end", steps.join(" "))]
        );
        fs::write(&path, source).unwrap();
        for (simulator, _, version) in &references {
            if *simulator == "iverilog" {
                let error = run_iverilog(&path, work.path(), index).unwrap_err();
                assert!(
                    error.starts_with("iverilog rejected the program")
                        && refused
                            .iter()
                            .all(|line| error.contains(&format!("top.sv:{line}: syntax error"))),
                    "{version}: {error}"
                );
            } else {
                let output = run_verilator(&path, work.path(), index).unwrap();
                assert_eq!(lines(&output), printed, "{version}");
            }
        }
    }
}

/// A function calls no task (IEEE 1800-2017 §13.4), in the step of a `for`
/// header as anywhere in its body, whether or not the task waits; a
/// `fork ... join_none` block of the function may hold the loop (§13.4.4).
/// Elaboration reports the first at the call and reads the second, as
/// Verilator 5.054 does; Icarus Verilog 13.0 refuses any call in the step
/// with a syntax error.
#[test]
fn a_task_in_the_for_step_of_a_function_is_refused_as_the_references_are_pinned() {
    let program = |wait: &str, open: &str, close: &str| {
        format!(
            "module top;\n  integer q;\n  \
             task automatic t(input int x); {wait} q = x; endtask\n  \
             function automatic int f(input int x);\n    {open}\n      \
             for (int i = 0; i < 2; t(i)) i++;\n    {close}\n    return x;\n  \
             endfunction\n  initial $display(\"%0d\", f(1));\nendmodule\n"
        )
    };
    let references = references();
    let work = Scratch::new("iapyx-elab", "for-step-function");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    for (wait, open, close, read) in [
        ("", "", "", false),
        ("#1", "", "", false),
        ("", "fork", "join_none", true),
        ("#1", "fork", "join_none", true),
    ] {
        let program = program(wait, open, close);
        let error = "top.sv:6:30: error: `t` is a task and cannot be called in a function \
                     (IEEE 1800 §13.4)";
        match ours(&program, Language::SystemVerilog) {
            Ok(_) => assert!(read, "iapyx accepts {program}"),
            Err(reported) => assert!(
                !read && reported.matches(": error: ").count() == 1 && reported.contains(error),
                "{program}: {reported}"
            ),
        }
        fs::write(&source, &program).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (reads, prints) = if *simulator == "iverilog" {
                (false, "top.sv:6: syntax error")
            } else {
                (
                    read,
                    if read {
                        ""
                    } else {
                        "top.sv:6:30: Functions cannot invoke tasks"
                    },
                )
            };
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            assert!(
                accepted == reads && printed.contains(prints),
                "{simulator} {version} reads {program}: {printed}"
            );
        }
    }
}

#[test]
fn a_generate_case_with_a_later_real_item_uses_real_comparisons() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "case-later-real");
    let source = work.path().join("top.sv");
    for (later, expected) in [
        ("", "top.first"),
        (
            r#"0.5: begin : half initial $display("%m"); end"#,
            "top.fallback",
        ),
    ] {
        let program = format!(
            r#"module top;
            localparam signed [7:0] NEG = -1;
            case (NEG)
                8'hff: begin : first initial $display("%m"); end
                {later}
                default: begin : fallback initial $display("%m"); end
            endcase
        endmodule"#
        );
        fs::write(&source, &program).unwrap();
        assert_eq!(ours(&program, Language::SystemVerilog).unwrap(), [expected]);
        for (simulator, _, _) in &references {
            if *simulator == "iverilog" {
                let output = run_iverilog(&source, work.path(), 0).unwrap();
                assert_eq!(lines(&output), ["top.first"], "{program}");
            } else {
                let output = run_verilator(&source, work.path(), 0).unwrap();
                assert_eq!(lines(&output), [expected], "{program}");
            }
        }
    }
}

/// A `case` by its selector and its items, with the arm iapyx selects in
/// both forms, and the arms Icarus Verilog and Verilator select, each as
/// (generate construct, constant function).
type CaseArms<'a> = (&'a str, &'a [&'a str], u32, (u32, u32), (u32, u32));

/// The constants the headers of the `case` programs below name.
const CASE_CONSTANTS: &str = "localparam [3:0] A = 4'hF, B = 4'h1;
    localparam signed [3:0] SN = -1;
    localparam signed [7:0] S8 = -3;
    localparam [7:0] X = 8'hx5;
    localparam real R = 5.0, H = 2.5, N = -3.0;
    localparam string S = \"AB\", SB = \"B\";";

/// The `case` of index `index` as a generate construct, with a block named
/// for that index and the number of its item, 0 for the default, which
/// prints its own path.
fn generated_case(index: usize, selector: &str, items: &[&str]) -> String {
    let arms: String = (1..)
        .zip(items)
        .map(|(arm, item)| {
            format!("{item}: begin : g{index}_{arm} initial $display(\"%m\"); end\n")
        })
        .collect();
    format!("case ({selector})\n{arms}default: begin : g{index}_0 initial $display(\"%m\"); end\nendcase\n")
}

/// The same `case` in a constant function, with a line for the number of
/// the item the function returns.
fn called_case(index: usize, keyword: &str, selector: &str, items: &[&str]) -> String {
    let arms: String = (1..)
        .zip(items)
        .map(|(arm, item)| format!("{item}: return {arm};\n"))
        .collect();
    format!(
        "function automatic int f{index}();
           {keyword} ({selector})\n{arms}default: return 0;\nendcase
         endfunction
         localparam int F{index} = f{index}();
         initial $display(\"%m f{index}=%0d\", F{index});\n"
    )
}

/// The lines of a program of [`generated_case`] and [`called_case`], by the
/// arm each form selects, sorted.
fn case_lines(arms: impl IntoIterator<Item = (char, usize, u32)>) -> Vec<String> {
    let mut lines: Vec<_> = arms
        .into_iter()
        .map(|(form, index, arm)| match form {
            'g' => format!("top.g{index}_{arm}"),
            _ => format!("top {form}{index}={arm}"),
        })
        .collect();
    lines.sort();
    lines
}

/// The selector and the items of a `case` are made as long as the longest of
/// them, and unsigned when one is unsigned (IEEE 1800-2017 §12.5), and §27.5
/// gives the generate construct no other rule. Icarus Verilog 13.0 reads each
/// expression of a generate `case` on its own and extends a pair by the signs
/// of the two, and so selects another arm there than in a constant function.
/// Beside a string the references differ in the constant function too: where
/// two integral values equal one string and not each other, Icarus Verilog
/// takes the default and Verilator 5.054 the first item.
#[test]
fn a_generate_case_reads_its_expressions_at_one_width_and_sign_as_verilator_does() {
    let cases: [CaseArms<'_>; 18] = [
        ("A + B", &["8'h10"], 1, (0, 1), (1, 1)),
        ("8'h10", &["A + B"], 1, (0, 1), (1, 1)),
        ("A + B", &["5'h10", "4'h0"], 1, (2, 1), (1, 1)),
        ("~A", &["8'hF0", "8'h00"], 1, (2, 1), (1, 1)),
        ("-B", &["8'hFF", "8'h0F"], 1, (2, 1), (1, 1)),
        ("A << 1", &["8'h1E", "4'hE"], 1, (2, 1), (1, 1)),
        ("'1", &["8'hFF"], 1, (0, 1), (1, 1)),
        ("8'hFF", &["'1"], 1, (0, 1), (1, 1)),
        ("SN", &["8'shFF", "8'h00"], 0, (1, 0), (0, 0)),
        ("SN", &["-1", "4'hF"], 2, (1, 2), (2, 2)),
        ("SN >>> 1", &["8'shFF", "8'h0F"], 0, (1, 0), (0, 0)),
        ("SN", &["8'shFF", "8'sh00"], 1, (1, 1), (1, 1)),
        ("SN", &["8'hFF", "8'h0F"], 2, (2, 2), (2, 2)),
        ("A", &["4'hF", "8'h0F"], 1, (1, 1), (1, 1)),
        ("S", &["16'h4142"], 1, (1, 1), (1, 1)),
        ("SN", &["8'shFF", "S"], 0, (1, 0), (0, 0)),
        ("16'h0042", &["8'h42", "S"], 1, (1, 1), (1, 1)),
        ("24'h410042", &["16'h4142", "S"], 2, (0, 0), (1, 1)),
    ];
    let items: String = cases
        .iter()
        .enumerate()
        .map(|(index, (selector, items, ..))| {
            generated_case(index, selector, items) + &called_case(index, "case", selector, items)
        })
        .collect();
    let program = format!("module top;\n{CASE_CONSTANTS}\n{items}endmodule\n");
    let expected = |arms: fn(&CaseArms<'_>) -> (u32, u32)| {
        case_lines(cases.iter().enumerate().flat_map(|(index, case)| {
            let (generated, called) = arms(case);
            [('g', index, generated), ('f', index, called)]
        }))
    };
    assert_eq!(
        ours(&program, Language::SystemVerilog).unwrap(),
        expected(|case| (case.2, case.2))
    );
    let references = references();
    let work = Scratch::new("iapyx-elab", "case-width-sign");
    let source = work.path().join("top.sv");
    fs::write(&source, &program).unwrap();
    for (simulator, _, _) in &references {
        if *simulator == "iverilog" {
            let output = run_iverilog(&source, work.path(), 0).unwrap();
            assert_eq!(lines(&output), expected(|case| case.3), "{simulator}");
        } else {
            let output = run_verilator(&source, work.path(), 0).unwrap();
            assert_eq!(lines(&output), expected(|case| case.4), "{simulator}");
        }
    }
}

/// A `case`, a `casez` and a `casex` with a real among the expressions
/// compare them as reals in a constant function (IEEE 1364-2005 §9.5; IEEE
/// 1800-2017 §12.5), as the generate construct does: an integral expression
/// is read on its own and by its own sign, an unknown bit as 0, and a real
/// has no do-not-care bit.
#[test]
fn a_case_of_reals_in_a_constant_function_matches_both_references() {
    let cases: [(&str, &str, &[&str], u32); 17] = [
        ("case", "R", &["5.0"], 1),
        ("case", "R", &["4", "5"], 2),
        ("case", "H", &["5 / 2", "2.5"], 2),
        ("case", "5", &["R"], 1),
        ("case", "N", &["S8"], 1),
        ("case", "S8", &["8'hFD", "-3.0"], 2),
        ("case", "A + B", &["16.0", "0.0"], 2),
        ("case", "R", &["X"], 1),
        ("case", "X", &["5.0"], 1),
        ("case", "0.0 / 0.0", &["0.0 / 0.0"], 0),
        ("case", "65.0", &["\"A\""], 1),
        ("casez", "R", &["5.0"], 1),
        ("casex", "R", &["5.0"], 1),
        ("casez", "R", &["8'b0000z101"], 1),
        ("casez", "8'b0000z101", &["R"], 1),
        ("casez", "8'h15", &["2.5", "8'hz5"], 0),
        ("casex", "8'h15", &["2.5", "8'hx5"], 0),
    ];
    let items: String = cases
        .iter()
        .enumerate()
        .map(|(index, (keyword, selector, items, _))| called_case(index, keyword, selector, items))
        .collect();
    let program = format!("module top;\n{CASE_CONSTANTS}\n{items}endmodule\n");
    let expected = case_lines(
        cases
            .iter()
            .enumerate()
            .map(|(index, case)| ('f', index, case.3)),
    );
    assert_eq!(ours(&program, Language::SystemVerilog).unwrap(), expected);
    let references = references();
    let work = Scratch::new("iapyx-elab", "case-real-function");
    let source = work.path().join("top.sv");
    fs::write(&source, &program).unwrap();
    for (simulator, _, _) in &references {
        let output = if *simulator == "iverilog" {
            run_iverilog(&source, work.path(), 0)
        } else {
            run_verilator(&source, work.path(), 0)
        };
        assert_eq!(lines(&output.unwrap()), expected, "{simulator}");
    }
}

/// A `case` over type references takes the first arm that holds a type
/// matching the selector's (IEEE 1800-2017 §6.23), as a generate construct
/// and in a constant function, where a `casez` and a `casex` select alike.
/// Icarus Verilog 13.0 does not parse a type reference, so Verilator 5.054
/// alone gives the arms. The last two constructs have no default: a generate
/// construct makes no block, and a function goes on after the `case`.
#[test]
fn a_case_over_type_references_selects_the_arm_verilator_selects() {
    let cases: [(&str, &[&str], u32); 7] = [
        ("type(bus_t)", &["type(bit [12:0])", "type(real)"], 1),
        (
            "type(bus_t)",
            &[
                "type(real), type(int)",
                "type(logic [12:0]), type(bit [12:0])",
            ],
            2,
        ),
        ("type(bus_t)", &["type(real)"], 0),
        ("type(i)", &["type(int)", "type(bit signed [31:0])"], 1),
        ("type(i)", &["type(integer)", "type(i + i)"], 2),
        ("type(i)", &["type(bit signed [0:31])"], 0),
        ("type(i == 0)", &["type(logic)", "type(bit)"], 2),
    ];
    let items: String = cases
        .iter()
        .enumerate()
        .map(|(index, (selector, items, _))| {
            generated_case(index, selector, items)
                + &["case", "casez", "casex"]
                    .iter()
                    .enumerate()
                    .map(|(form, keyword)| {
                        called_case(10 * (form + 1) + index, keyword, selector, items)
                    })
                    .collect::<String>()
        })
        .collect();
    let program = format!(
        r#"module top;
           parameter type bus_t = bit [12:0];
           int i;
           {items}
           if (type(bus_t) === type(bit [12:0])) begin : same initial $display("%m"); end
           else begin : unlike initial $display("%m"); end
           if (type(bus_t) !== type(bit [12:0])) begin : differs initial $display("%m"); end
           else begin : alike initial $display("%m"); end
           case (type(bus_t)) type(real): begin : none initial $display("%m"); end endcase
           function automatic int after();
             case (type(bus_t)) type(real): return 1; endcase
             return 9;
           endfunction
           localparam int A = after();
           initial $display("%m after=%0d", A);
           endmodule
"#
    );
    let mut expected = case_lines(cases.iter().enumerate().flat_map(|(index, case)| {
        [
            ('g', index, case.2),
            ('f', 10 + index, case.2),
            ('f', 20 + index, case.2),
            ('f', 30 + index, case.2),
        ]
    }));
    expected.extend(["top.same", "top.alike", "top after=9"].map(str::to_owned));
    expected.sort();
    assert_eq!(ours(&program, Language::SystemVerilog).unwrap(), expected);
    let references = references();
    let work = Scratch::new("iapyx-elab", "case-types");
    let source = work.path().join("top.sv");
    fs::write(&source, &program).unwrap();
    for (simulator, _, _) in &references {
        if *simulator == "iverilog" {
            let error = run_iverilog(&source, work.path(), 0).unwrap_err();
            assert!(error.contains("syntax error"), "{simulator}: {error}");
        } else {
            let output = run_verilator(&source, work.path(), 0).unwrap();
            assert_eq!(lines(&output), expected, "{simulator}");
        }
    }
}

/// A type reference beside a value in a `case` is an error here whichever
/// item would match (IEEE 1800-2017 §6.23). Verilator 5.054 refuses each
/// too, but one: in a constant function whose selector is a value it reads
/// no item after the one that matches, and takes that one. A type after the
/// match that names nothing is not read in a generate construct, as a value
/// there is not; Verilator refuses it.
#[test]
fn a_type_reference_beside_a_value_in_a_case_is_refused_beside_verilator() {
    const NO_REFERENCE: &str = "is not a type reference";
    const NO_VALUE: &str = "is a type, not a value";
    let refused = "Case(type) statement requires items that have type() items";
    let references = references();
    let work = Scratch::new("iapyx-elab", "case-type-value");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let after = "Can't find definition of variable: 'missing'";
    for (case, ours_reports, verilator_reports) in [
        (
            generated_case(0, "type(int)", &["1"]),
            Some(NO_REFERENCE),
            Some(refused),
        ),
        (
            generated_case(0, "type(int)", &["type(int)", "1"]),
            Some(NO_REFERENCE),
            Some(refused),
        ),
        (
            called_case(0, "case", "type(int)", &["type(int)", "1"]),
            Some(NO_REFERENCE),
            Some(refused),
        ),
        (
            generated_case(0, "1", &["1", "type(int)"]),
            Some(NO_VALUE),
            Some("Generate Case item does not evaluate to constant"),
        ),
        (
            called_case(0, "case", "1", &["1", "type(int)"]),
            Some(NO_VALUE),
            None,
        ),
        (
            generated_case(0, "type(int)", &["type(int)", "type(missing)"]),
            None,
            Some(after),
        ),
    ] {
        let program = format!("module top;\n{case}endmodule\n");
        match (ours(&program, Language::SystemVerilog), ours_reports) {
            (Err(error), Some(message)) => {
                assert!(error.contains(message), "{program}: {error}");
            }
            (Ok(lines), None) => assert_eq!(lines, ["top.g0_1"], "{program}"),
            (read, _) => panic!("{program}: {read:?}"),
        }
        fs::write(&source, &program).unwrap();
        for (simulator, _, version) in &references {
            let (flags, reports): (&[&str], _) = if *simulator == "iverilog" {
                (&["-g2012"], Some("syntax error"))
            } else {
                (
                    &["--lint-only", "--timing", "-Wno-fatal"],
                    verilator_reports,
                )
            };
            let (accepted, printed) = reference_stderr(simulator, flags, &source, &model);
            assert!(
                accepted == reports.is_none() && printed.contains(reports.unwrap_or_default()),
                "{simulator} {version} reads {program}: {printed}"
            );
        }
    }
}

/// An `x` or a `z` bit of an integral expression equals no bit of a string,
/// so a `case` does not match the two (IEEE 1800-2017 §12.5, §6.16), and a
/// `casez` and a `casex` pass over the bits that are do-not-cares to them
/// (§12.5.1). Icarus Verilog 13.0 agrees; Verilator 5.054 stops with an
/// internal error on each function, and rejects the digits in a generate
/// construct.
#[test]
fn unknown_bits_beside_a_string_in_a_case_match_as_icarus_matches_them() {
    let cases: [(&str, &str, &[&str], u32); 9] = [
        ("case", "SB", &["16'hxx42"], 0),
        ("case", "SB", &["16'hxx42", "8'h42"], 2),
        ("case", "16'hxx42", &["SB"], 0),
        ("case", "16'hzz42", &["S", "16'hzz42"], 2),
        ("casez", "SB", &["16'hzz42"], 1),
        ("casex", "SB", &["16'hxx42"], 1),
        ("casez", "16'h4z42", &["S"], 1),
        ("casez", "8'h15", &["S", "8'hz5"], 2),
        ("casex", "8'h15", &["S", "8'hx5"], 2),
    ];
    let program_of = |chosen: &[(usize, char)]| {
        let items: String = chosen
            .iter()
            .map(|&(index, form)| {
                let (keyword, selector, items, _) = cases[index];
                if form == 'g' {
                    generated_case(index, selector, items)
                } else {
                    called_case(index, keyword, selector, items)
                }
            })
            .collect();
        format!("module top;\n{CASE_CONSTANTS}\n{items}endmodule\n")
    };
    // `casez` and `casex` are no generate construct.
    let forms: Vec<_> = (0..cases.len())
        .flat_map(|index| {
            let generated = (cases[index].0 == "case").then_some((index, 'g'));
            generated.into_iter().chain([(index, 'f')])
        })
        .collect();
    let program = program_of(&forms);
    let expected = case_lines(
        forms
            .iter()
            .map(|&(index, form)| (form, index, cases[index].3)),
    );
    assert_eq!(ours(&program, Language::SystemVerilog).unwrap(), expected);
    let references = references();
    let work = Scratch::new("iapyx-elab", "case-string-unknown");
    let source = work.path().join("top.sv");
    for (simulator, _, _) in &references {
        if *simulator == "iverilog" {
            fs::write(&source, &program).unwrap();
            let output = run_iverilog(&source, work.path(), 0).unwrap();
            assert_eq!(lines(&output), expected, "{simulator}");
            continue;
        }
        for &form in &forms {
            fs::write(&source, program_of(&[form])).unwrap();
            let error = run_verilator(&source, work.path(), 0).unwrap_err();
            let message = if form.1 == 'g' {
                "Use of x/? constant in generate case statement"
            } else {
                "Internal Error"
            };
            assert!(error.contains(message), "{form:?}: {error}");
        }
    }
}

/// No comparison reads a string beside a real, and the types of all the
/// expressions of a `case` determine how it compares them, so iapyx reports
/// the pair wherever the two stand, in both forms, as an error of the
/// program in the same words. Verilator 5.054 stops with an internal error
/// on each program. Icarus Verilog 13.0 looks no further than the item that
/// matches, and accepts them.
#[test]
fn a_string_beside_a_real_in_a_case_is_reported_where_verilator_stops() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "case-string-real");
    let source = work.path().join("top.sv");
    let cases: [(&str, &[&str]); 2] = [("S", &["\"AB\"", "1.5"]), ("5", &["5", "R", "S"])];
    for (selector, items) in cases {
        for (case, form, reported) in [
            (
                generated_case(0, selector, items),
                "top.g0_1",
                "an arm of a `case` beside a string shall be a string or an integral value, and this is a real",
            ),
            (
                called_case(0, "case", selector, items),
                "top f0=1",
                "an arm of a `case` beside a string shall be a string or an integral value, and this is a real",
            ),
        ] {
            let program = format!("module top;\n{CASE_CONSTANTS}\n{case}endmodule\n");
            let error = ours(&program, Language::SystemVerilog).unwrap_err();
            assert!(error.contains(reported), "{program}: {error}");
            fs::write(&source, &program).unwrap();
            for (simulator, _, _) in &references {
                if *simulator == "iverilog" {
                    let output = run_iverilog(&source, work.path(), 0).unwrap();
                    assert_eq!(lines(&output), [form], "{program}");
                } else {
                    let error = run_verilator(&source, work.path(), 0).unwrap_err();
                    assert!(error.contains("Internal Error"), "{program}: {error}");
                }
            }
        }
    }
}

/// An unpacked array, a call of a `void` function and a type parameter are
/// no values a `case` compares (IEEE 1800-2017 §12.5, §13.4, §6.20.3), and
/// iapyx refuses each as the selector and as an item of a generate `case`,
/// in the words the same `case` of a constant function is refused in.
/// Neither reference elaborates one: Icarus Verilog 13.0 does not read an
/// unpacked array parameter at all, and reports the other two at the call or
/// at the name; Verilator 5.054 reports the type of the operand, and stops
/// with an internal fault on the call.
#[test]
fn uncompared_expressions_of_a_generate_case_are_refused_as_the_references_refuse_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "case-uncompared");
    let source = work.path().join("top.sv");
    for (declarations, selector, item, reported, icarus, verilator) in [
        (
            "localparam int L[2] = '{1, 2};",
            "L",
            "1",
            "the selector of a `case` shall be integral, a real or a string, and this is a int $ [0:1]",
            "sorry: unpacked array parameters are not supported yet.",
            "Operator GENCASE expects a numeric Case",
        ),
        (
            "localparam int L[2] = '{1, 2};",
            "1",
            "L",
            "an arm of a `case` shall be integral, a real or a string, and this is a int $ [0:1]",
            "sorry: unpacked array parameters are not supported yet.",
            "Operator GENCASE expects a numeric Case",
        ),
        (
            "function automatic void v(); endfunction",
            "v()",
            "1",
            "the selector of a `case` shall be integral, a real or a string, and this is a void",
            "error: void function `v` can not be called in an expression.",
            "Cannot call a task/void-function as a function: 'v'",
        ),
        (
            "function automatic void v(); endfunction",
            "1",
            "v()",
            "an arm of a `case` shall be integral, a real or a string, and this is a void",
            "error: void function `v` can not be called in an expression.",
            "Cannot call a task/void-function as a function: 'v'",
        ),
        (
            "parameter type T = int;",
            "T",
            "1",
            "`int` is a type, not a value",
            "error: Type names are not valid expressions here.",
            "Data type used where a non-data type is expected: 'T'",
        ),
        (
            "parameter type T = int;",
            "1",
            "T",
            "`int` is a type, not a value",
            "error: Type names are not valid expressions here.",
            "Data type used where a non-data type is expected: 'T'",
        ),
    ] {
        let program = format!(
            "module top;\n  {declarations}\n  {}\nendmodule\n",
            generated_case(0, selector, &[item, "2"])
        );
        let error = ours(&program, Language::SystemVerilog).unwrap_err();
        assert!(error.contains(reported), "{program}: {error}");
        fs::write(&source, &program).unwrap();
        for (simulator, _, _) in &references {
            let error = if *simulator == "iverilog" {
                run_iverilog(&source, work.path(), 0)
            } else {
                run_verilator(&source, work.path(), 0)
            }
            .unwrap_err();
            let expected = if *simulator == "iverilog" { icarus } else { verilator };
            assert!(error.contains(expected), "{simulator}: {program}: {error}");
        }
    }
}

#[test]
fn real_generate_cases_with_unknown_bits_in_a_literal_or_localparam() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "case-real-unknown");
    let source = work.path().join("top.sv");
    for literal in ["8'hx5", "8'hz5"] {
        for (declaration, operand) in [
            (String::new(), literal),
            (format!("localparam [7:0] P = {literal};"), "P"),
        ] {
            for (selector, item) in [("5.0", operand), (operand, "5.0")] {
                let program = format!(
                    r#"module top;
                    {declaration}
                    case ({selector})
                        {item}: begin : matched initial $display("%m"); end
                        default: begin : fallback initial $display("%m"); end
                    endcase
                endmodule"#
                );
                fs::write(&source, &program).unwrap();
                assert_eq!(
                    ours(&program, Language::SystemVerilog).unwrap(),
                    ["top.matched"],
                    "{program}"
                );
                for (simulator, _, _) in &references {
                    if *simulator == "iverilog" {
                        let error = run_iverilog(&source, work.path(), 0).unwrap_err();
                        let expected = if selector == "5.0" {
                            "Cannot evaluate genvar case expression"
                        } else {
                            "Cannot evaluate  genvar case item expression"
                        };
                        assert!(error.contains(expected), "{program}: {error}");
                    } else {
                        let result = run_verilator(&source, work.path(), 0);
                        if operand == literal {
                            let error = result.unwrap_err();
                            assert!(
                                error.contains("Use of x/? constant in generate case statement"),
                                "{program}: {error}"
                            );
                        } else {
                            assert_eq!(lines(&result.unwrap()), ["top.matched"], "{program}");
                        }
                    }
                }
            }
        }
    }
}

/// A branch of a generate `if` or an item of a generate `case` may be a lone
/// `;` in Verilog-2005 (IEEE 1364-2005 A.4.2 `generate_block_or_null`). Both
/// references read each form in a generate region and number the scopes as
/// elaboration does, a null branch that is taken being an empty one, which
/// the value change dump of Icarus Verilog lists.
#[test]
fn a_null_generate_block_is_read_as_the_references_read_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "generate-null");
    let program = concat!(
        "module top;\n",
        "  generate\n",
        "    if (1) ;\n",
        "    if (1) initial $display(\"%m\");\n",
        "    if (0) ; else begin : g initial $display(\"%m\"); end\n",
        "    if (0) begin : p initial $display(\"%m\"); end else ;\n",
        "    if (0) ; else ;\n",
        "    if (0) ; else if (1) begin : h initial $display(\"%m\"); end\n",
        "    case (1) 0: begin : q initial $display(\"%m\"); end default: ; endcase\n",
        "    case (1) 1: ; default: begin : r initial $display(\"%m\"); end endcase\n",
        "    case (1) 0, 1: ; default: ; endcase\n",
        "    if (0) ;\n",
        "    if (1) initial $display(\"%m\");\n",
        "  endgenerate\n",
        "endmodule\n",
    );
    let printed = ["top.g", "top.genblk11", "top.genblk2", "top.h"];
    let blocks = [
        "g", "genblk1", "genblk11", "genblk2", "genblk4", "genblk5", "genblk7", "genblk8",
        "genblk9", "h",
    ];
    assert_eq!(ours(program, Language::Verilog2005).unwrap(), printed);
    let parsed = Language::Verilog2005.parse(program);
    let elaborated = elaborate(vec![SourceFile::new("top.v", parsed)], None);
    let mut scopes: Vec<_> = elaborated
        .design
        .scopes()
        .iter()
        .filter(|scope| scope.parent.is_some())
        .map(|scope| scope.name.as_str())
        .collect();
    scopes.sort_unstable();
    assert_eq!(scopes, blocks);

    let source = work.path().join("top.v");
    fs::write(&source, program).expect("the source");
    for (simulator, _path, version) in &references {
        let ran = match *simulator {
            "iverilog" => run_iverilog_as("-g2005", &source, work.path(), 0),
            _ => run_verilator_as(Some("1364-2005"), &source, work.path(), 0),
        };
        let output = ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(lines(&output), printed, "{simulator} {version}");
        if *simulator != "iverilog" {
            continue;
        }
        let dump = work.path().join("top.vcd");
        let dumped = program.replace(
            "  generate\n",
            &format!(
                "  initial begin $dumpfile(\"{}\"); $dumpvars; end\n  generate\n",
                dump.display()
            ),
        );
        let source = work.path().join("dumped.v");
        fs::write(&source, dumped).expect("the source");
        run_iverilog_as("-g2005", &source, work.path(), 1)
            .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        let dump = fs::read_to_string(&dump).expect("the dump");
        let mut scopes: Vec<_> = dump
            .lines()
            .filter_map(|line| line.strip_prefix("$scope begin ")?.strip_suffix(" $end"))
            .collect();
        scopes.sort_unstable();
        assert_eq!(scopes, blocks, "{simulator} {version}");
    }

    // The `else` belongs to the inner `if`. A conditional that is the whole
    // branch of another opens no scope of its own (IEEE 1800 §27.5), null
    // block or not; Verilator gives the outer one a scope.
    let nested = concat!(
        "module top;\n",
        "  generate if (1) if (0) ; else begin : h initial $display(\"%m\"); end endgenerate\n",
        "endmodule\n",
    );
    assert_eq!(ours(nested, Language::Verilog2005).unwrap(), ["top.h"]);
    let source = work.path().join("nested.v");
    fs::write(&source, nested).expect("the source");
    for (simulator, _path, version) in &references {
        let (ran, expected) = match *simulator {
            "iverilog" => (run_iverilog_as("-g2005", &source, work.path(), 2), "top.h"),
            _ => (
                run_verilator_as(Some("1364-2005"), &source, work.path(), 2),
                "top.genblk1.h",
            ),
        };
        let output = ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(lines(&output), [expected], "{simulator} {version}");
    }
}

/// Where a reference reads a lone `;` in a Verilog-2005 generate region
/// otherwise than iapyx: the colon after `default` is optional before a null
/// block as before any other, which Icarus Verilog 13.0 refuses, and a `;`
/// that is no branch of a conditional is no item (IEEE 1364-2005 A.4.2), which
/// both references read. What each does is pinned, so that a moved pin which
/// changes a reading makes the record in docs/elaboration-coverage.md be
/// written again.
#[test]
fn a_lone_semicolon_in_a_generate_region_has_recorded_reference_disagreements() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "generate-semicolon");
    let mut failures = Vec::new();
    // Each item of the region, then whether iapyx, Icarus Verilog and
    // Verilator read it.
    let programs = [
        (
            "case (1) 0: begin : g wire w; end default ; endcase",
            true,
            false,
            true,
        ),
        ("for (i = 0; i < 2; i = i + 1) ;", false, true, true),
        ("if (1) ; ;", false, true, true),
        ("if (1) begin : g ; end", false, true, true),
        ("wire a; ;", false, true, true),
        ("if (1) (* keep *) ;", false, false, true),
    ];
    for (index, (item, iapyx, icarus, verilator)) in programs.into_iter().enumerate() {
        let program =
            format!("module top;\n  genvar i;\n  generate {item} endgenerate\nendmodule\n");
        match ours(&program, Language::Verilog2005) {
            Ok(_) if iapyx => {}
            Err(error) if !iapyx && error.contains("expected a module item, found `;`") => {}
            read => failures.push(format!("`{item}`: iapyx reads otherwise: {read:?}")),
        }
        let source = work.path().join(format!("case{index}.v"));
        fs::write(&source, &program).expect("the source");
        for (simulator, _path, version) in &references {
            let expected = if *simulator == "iverilog" {
                icarus
            } else {
                verilator
            };
            let model = work.path().join(format!("case{index}.vvp"));
            let flags = reference_flags(simulator, Language::Verilog2005);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            if accepted != expected || (!accepted && !printed.contains("syntax error")) {
                failures.push(format!(
                    "`{item}`: {simulator} {version} reads the program otherwise than \
                     docs/elaboration-coverage.md records; make the record again: {printed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A loop generate construct takes one assignment in its initialization
/// and one in its step (IEEE 1364-2005 §12.4.1 and A.4.2
/// `genvar_assignment`; IEEE 1800 §27.4 and A.4.2 `genvar_initialization`,
/// `genvar_iteration`). Icarus Verilog 13.0 and Verilator 5.054 each refuse
/// a second assignment with a syntax error at its comma, in IEEE 1800 and
/// in a Verilog-2005 generate region, and the parser refuses it there too.
#[test]
fn a_second_assignment_in_a_loop_generate_header_is_a_syntax_error_as_the_references_refuse_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "generate-header-list");
    let mut failures = Vec::new();
    // Each program with `@` before the comma of the second assignment, the
    // language it is read as, and the clause of the header the list is in.
    let programs = [
        (
            concat!(
                "module top;\n",
                "  genvar i, j;\n",
                "  for (i = 0,@j = 0; i < 2; i++) wire w;\n",
                "  wire v;\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            "the initialization",
        ),
        (
            concat!(
                "module top;\n",
                "  for (genvar i = 0,@j = 0; i < 2; i++) wire w;\n",
                "  wire v;\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            "the initialization",
        ),
        (
            concat!(
                "module top;\n",
                "  genvar j;\n",
                "  for (genvar i = 0; i < 2; i++,@j++) wire w;\n",
                "  wire v;\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            "the step",
        ),
        (
            concat!(
                "module top;\n",
                "  for (genvar i = 0; i < 2; i = i + 1,@i = i + 1) wire w;\n",
                "  wire v;\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            "the step",
        ),
        (
            concat!(
                "module top;\n",
                "  genvar i, j;\n",
                "  generate\n",
                "    for (i = 0,@j = 0; i < 2; i = i + 1) wire w;\n",
                "  endgenerate\n",
                "  wire v;\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            "the initialization",
        ),
        (
            concat!(
                "module top;\n",
                "  genvar i, j;\n",
                "  generate\n",
                "    for (i = 0; i < 2; i = i + 1,@j = j + 1) wire w;\n",
                "  endgenerate\n",
                "  wire v;\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            "the step",
        ),
    ];
    for (index, (marked, language, clause)) in programs.into_iter().enumerate() {
        let at = marked.find('@').unwrap();
        let line = marked[..at].matches('\n').count() + 1;
        let column = at - marked[..at].rfind('\n').map_or(0, |newline| newline + 1);
        let program = marked.replace('@', "");
        let source = work.path().join(format!(
            "case{index}.{}",
            if language == Language::Verilog2005 {
                "v"
            } else {
                "sv"
            }
        ));
        fs::write(&source, &program).expect("the source");
        match ours(&program, language) {
            Err(error)
                if error.contains(&format!(
                "top.sv:{line}:{column}: error: {clause} of a loop generate construct takes one \
                 assignment, found `,`"
            )) => {}
            Err(error) => failures.push(format!(
                "generate header case {index}: iapyx reports otherwise: {error}"
            )),
            Ok(lines) => failures.push(format!(
                "generate header case {index}: iapyx accepted the program: {lines:?}"
            )),
        }
        for (simulator, _path, version) in &references {
            // What each reference prints for the program, so that a moved pin
            // which changes either reading makes the record be written again.
            let expected = if *simulator == "iverilog" {
                "syntax error"
            } else {
                "syntax error, unexpected ',', expecting"
            };
            let model = work.path().join(format!("case{index}.vvp"));
            let flags = reference_flags(simulator, language);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            if accepted || !printed.contains(expected) {
                failures.push(format!(
                    "generate header case {index}: {simulator} {version} reads the program \
                     otherwise than docs/elaboration-coverage.md records, which expects \
                     `{expected}`; make the record again: {printed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A case generate construct takes `case` alone (IEEE 1364-2005 §12.4.2
/// and Annex A.4.2; IEEE 1800 §27.5 and Annex A.4.2); `casez` and `casex`
/// belong to the `case` statement. Icarus Verilog 13.0 and Verilator 5.054
/// each refuse them in a generate construct with a syntax error, in the
/// body of a module read as either language and in a Verilog-2005 generate
/// region, and the parser refuses them at the keyword.
#[test]
fn a_casez_of_a_generate_case_is_a_syntax_error_as_the_references_refuse_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "generate-case-keyword");
    let mut failures = Vec::new();
    // Each program with `@` before the keyword of the case construct, the
    // language it is read as, and the keyword.
    let programs = [
        (
            concat!(
                "module top;\n",
                "  @casez (1) 1: wire w; default: wire v;\n",
                "  endcase\n",
                "  wire x;\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            "casez",
        ),
        (
            concat!(
                "module top;\n",
                "  @casex (1) 1: wire w; endcase\n",
                "  wire x;\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            "casex",
        ),
        (
            concat!(
                "module top;\n",
                "  generate\n",
                "    @casez (1) 1: wire w; endcase\n",
                "  endgenerate\n",
                "  wire x;\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            "casez",
        ),
        (
            concat!(
                "module top;\n",
                "  @casez (1) 1: wire w; endcase\n",
                "  wire x;\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            "casez",
        ),
        (
            concat!(
                "module top;\n",
                "  @casex (1) 1: wire w; endcase\n",
                "  wire x;\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            "casex",
        ),
    ];
    for (index, (marked, language, keyword)) in programs.into_iter().enumerate() {
        let at = marked.find('@').unwrap();
        let line = marked[..at].matches('\n').count() + 1;
        let column = at - marked[..at].rfind('\n').map_or(0, |newline| newline + 1) + 1;
        let program = marked.replace('@', "");
        let source = work.path().join(format!(
            "case{index}.{}",
            if language == Language::Verilog2005 {
                "v"
            } else {
                "sv"
            }
        ));
        fs::write(&source, &program).expect("the source");
        match ours(&program, language) {
            Err(error)
                if error.contains(&format!(
                    "top.sv:{line}:{column}: error: expected `case`, found `{keyword}`"
                )) => {}
            Err(error) => failures.push(format!(
                "generate case keyword case {index}: iapyx reports otherwise: {error}"
            )),
            Ok(lines) => failures.push(format!(
                "generate case keyword case {index}: iapyx accepted the program: {lines:?}"
            )),
        }
        for (simulator, _path, version) in &references {
            // What each reference prints for the program, so that a moved pin
            // which changes either reading makes the record be written again.
            let expected = if *simulator == "iverilog" {
                "syntax error"
            } else {
                &format!("syntax error, unexpected {keyword}")
            };
            let model = work.path().join(format!("case{index}.vvp"));
            let flags = reference_flags(simulator, language);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            if accepted || !printed.contains(expected) {
                failures.push(format!(
                    "generate case keyword case {index}: {simulator} {version} reads the program \
                     otherwise than docs/elaboration-coverage.md records, which expects \
                     `{expected}`; make the record again: {printed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A generate `if`, `case` and `for` directly in the body of a module read
/// as Verilog-2005: `module_or_generate_item` derives them (IEEE 1364-2005
/// A.1.4), and a generate region around them is optional and changes
/// nothing (§12.4). Both references print the same scopes for the direct
/// form, and elaboration gives them with a region around the constructs
/// and without one. An unnamed block takes its number from the place of
/// its construct in the module, in a region or not (§12.4.3).
#[test]
fn a_generate_construct_directly_in_a_body_of_verilog_2005_elaborates_as_the_references_do() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "generate-without-region");
    // Each program with its constructs between `[[` and `]]`, which are
    // dropped or become the keywords of a region, and what it prints.
    let programs: [(&str, &str, &[&str]); 2] = [
        (
            "the three constructs",
            concat!(
                "module top;\n",
                "  parameter P = 1;\n",
                "  genvar i, j;\n",
                "  [[\n",
                "  if (P) begin : named initial $display(\"%m\"); end\n",
                "  if (P == 2) initial $display(\"%m\");\n",
                "  else if (P) begin initial $display(\"%m\"); end\n",
                "  else begin : never initial $display(\"%m\"); end\n",
                "  case (P)\n",
                "    0: begin : zero initial $display(\"%m\"); end\n",
                "    1, 2: begin : one initial $display(\"%m\"); end\n",
                "    default: begin : other initial $display(\"%m\"); end\n",
                "  endcase\n",
                "  case (P) 3: initial $display(\"%m\"); default: initial $display(\"%m\"); endcase\n",
                "  for (i = 0; i < 2; i = i + 1) begin : outer\n",
                "    initial $display(\"%m\");\n",
                "    for (j = 0; j < 2; j = j + 1) begin : inner\n",
                "      if (i == j) begin : same initial $display(\"%m\"); end\n",
                "    end\n",
                "  end\n",
                "  for (i = 0; i < 1; i = i + 1) initial $display(\"%m\");\n",
                "  ]]\n",
                "endmodule\n",
            ),
            &[
                "top.genblk2",
                "top.genblk4",
                "top.genblk6[0]",
                "top.named",
                "top.one",
                "top.outer[0]",
                "top.outer[0].inner[0].same",
                "top.outer[1]",
                "top.outer[1].inner[1].same",
            ],
        ),
        (
            "unnamed blocks in a region and beside it",
            concat!(
                "module top;\n",
                "  [[ if (1) begin initial $display(\"%m first\"); end ]]\n",
                "  generate if (1) begin initial $display(\"%m second\"); end endgenerate\n",
                "  [[ if (1) begin initial $display(\"%m third\"); end ]]\n",
                "endmodule\n",
            ),
            &[
                "top.genblk1 first",
                "top.genblk2 second",
                "top.genblk3 third",
            ],
        ),
    ];
    for (index, (name, program, expected)) in programs.into_iter().enumerate() {
        let form = |open: &str, close: &str| program.replace("[[", open).replace("]]", close);
        let direct = form("", "");
        for source in [&direct, &form("generate", "endgenerate")] {
            let found = ours(source, Language::Verilog2005)
                .unwrap_or_else(|error| panic!("{name}: iapyx: {error}\n{source}"));
            assert_eq!(found, expected, "{name}: iapyx\n{source}");
        }
        let source = work.path().join(format!("case{index}.v"));
        fs::write(&source, &direct).expect("the source");
        for (simulator, _path, version) in &references {
            let printed = if *simulator == "iverilog" {
                run_iverilog_as("-g2005", &source, work.path(), index)
            } else {
                run_verilator_as(Some("1364-2005"), &source, work.path(), index)
            }
            .unwrap_or_else(|error| panic!("{name}: {simulator} {version}: {error}"));
            assert_eq!(lines(&printed), expected, "{name}: {simulator} {version}");
        }
    }
}

/// An attribute instance before a generate construct (IEEE 1364-2005 A.1.4
/// and IEEE 1800-2017 A.1.4: each item `module_or_generate_item` derives
/// takes one): Icarus Verilog 13.0 reports a syntax error for each
/// construct, and Verilator 5.054 reads it, in either language, in a
/// region and directly in a body. The standard is with Verilator, so
/// elaboration reads each, without a diagnostic.
#[test]
fn an_attribute_instance_before_a_generate_construct_is_read_as_verilator_reads_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "generate-attributes");
    let mut failures = Vec::new();
    let constructs = [
        ("if", "if (1) begin : g wire w; end"),
        ("case", "case (1) 1: begin : g wire w; end endcase"),
        ("for", "for (i = 0; i < 2; i = i + 1) begin : g wire w; end"),
    ];
    for (name, construct) in constructs {
        for (place, open, close) in [("body", "", ""), ("region", "generate", "endgenerate")] {
            let program = format!(
                "module top;\n  genvar i;\n  {open}\n  (* keep *) {construct}\n  {close}\nendmodule\n"
            );
            for language in [Language::Verilog2005, Language::SystemVerilog] {
                let case = format!("`{name}` in a {place}, {language:?}");
                let parsed = language.parse(&program);
                let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
                if !found.diagnostics.is_empty() {
                    failures.push(format!("{case}: iapyx reports: {}", found.render()));
                }
                let source = work.path().join(format!("{name}-{place}-{language:?}.v"));
                fs::write(&source, &program).expect("the source");
                let model = source.with_extension("vvp");
                for (simulator, _path, version) in &references {
                    let flags = reference_flags(simulator, language);
                    let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
                    let as_recorded = if *simulator == "iverilog" {
                        !accepted && printed.contains("syntax error")
                    } else {
                        accepted
                    };
                    if !as_recorded {
                        failures.push(format!(
                            "{case}: {simulator} {version} reads the program otherwise than \
                             docs/elaboration-coverage.md records; make the record again: {printed}"
                        ));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

const NESTED_REGION: &str =
    "a generate region may not stand inside another generate region or a generate block";

/// A generate region is an item of a body and not of a region or of a
/// generate block (IEEE 1364-2005 A.1.4, A.4.2; IEEE 1800 A.1.4, A.1.6,
/// A.4.2), and one that stands there is a syntax error at its `generate`.
/// Both references refuse a region in a region of a module or a program, and
/// in a block that stands in a region. They part on two shapes: Icarus
/// Verilog 13.0 reads a region in a block or a branch with no region around
/// it, and declares its items there, where Verilator 5.054 refuses it, and
/// Verilator reads a region in a region of an interface, where Icarus Verilog
/// refuses it. The grammar derives neither. It does derive a region nested in
/// a checker (IEEE 1800 A.1.8), which the parser reads as Verilator does.
#[test]
fn a_nested_generate_region_is_a_syntax_error_where_the_grammar_has_none() {
    /// What a reference prints of a program it refuses, or `None` when it
    /// reads it.
    type Reading = Option<&'static str>;
    const ICARUS: Reading = Some("generate/endgenerate regions cannot nest.");
    const VERILATOR: Reading = Some("syntax error, unexpected generate");
    const READS: Reading = None;
    use Language::{SystemVerilog, Verilog2005};
    // Each program with `@` before every `generate` that is an error.
    let cases: &[(&str, Language, Reading, Reading)] = &[
        // A region in a region, and in a block or a branch that stands in one.
        ("module top;\n  generate @generate wire t = 1; endgenerate endgenerate\nendmodule\n", Verilog2005, ICARUS, VERILATOR),
        ("module top;\n  generate @generate wire t = 1; endgenerate endgenerate\nendmodule\n", SystemVerilog, ICARUS, VERILATOR),
        ("module top;\n  generate @generate @generate wire t = 1; endgenerate endgenerate endgenerate\nendmodule\n", SystemVerilog, ICARUS, VERILATOR),
        ("module top;\n  generate if (1) begin : g @generate wire t = 1; endgenerate end endgenerate\nendmodule\n", Verilog2005, ICARUS, VERILATOR),
        ("module top;\n  generate if (0) @generate wire t = 1; endgenerate endgenerate\nendmodule\n", SystemVerilog, ICARUS, VERILATOR),
        ("program p;\n  generate @generate wire t = 1; endgenerate endgenerate\nendprogram\nmodule top; endmodule\n", SystemVerilog, ICARUS, VERILATOR),
        // A region in a block or a branch with no region around it.
        ("module top;\n  if (1) begin : g @generate wire t = 1; endgenerate wire u; assign u = t; end\nendmodule\n", SystemVerilog, READS, VERILATOR),
        ("module top;\n  if (0) begin : g @generate wire t = 1; endgenerate end\nendmodule\n", SystemVerilog, READS, VERILATOR),
        ("module top;\n  if (1) @generate wire t = 1; endgenerate\nendmodule\n", SystemVerilog, READS, VERILATOR),
        ("module top;\n  case (1) 1: begin : g @generate wire t = 1; endgenerate end endcase\nendmodule\n", SystemVerilog, READS, VERILATOR),
        ("module top;\n  for (genvar i = 0; i < 2; i++) begin : g @generate wire t = 1; endgenerate end\nendmodule\n", SystemVerilog, READS, VERILATOR),
        ("interface itf;\n  if (1) begin : g @generate wire t = 1; endgenerate end\nendinterface\nmodule top; endmodule\n", SystemVerilog, READS, VERILATOR),
        ("program p;\n  if (1) begin : g @generate wire t = 1; endgenerate end\nendprogram\nmodule top; endmodule\n", SystemVerilog, READS, VERILATOR),
        // A region in a region of an interface.
        ("interface itf;\n  generate @generate wire t = 1; endgenerate endgenerate\nendinterface\nmodule top; endmodule\n", SystemVerilog, ICARUS, READS),
        // What the grammar derives: a region nested in a checker, which Icarus
        // Verilog does not read at all, and two regions side by side.
        ("checker c;\n  generate generate logic t; endgenerate endgenerate\nendchecker\nmodule top; endmodule\n", SystemVerilog, Some("syntax error"), READS),
        ("checker c;\n  if (1) begin : g generate logic t; endgenerate end\nendchecker\nmodule top; endmodule\n", SystemVerilog, Some("syntax error"), READS),
        ("module top;\n  generate wire t = 1; endgenerate generate wire u = t; endgenerate\nendmodule\n", Verilog2005, READS, READS),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "nested-generate-region");
    let mut failures = Vec::new();
    for (index, (marked, language, icarus, verilator)) in cases.iter().enumerate() {
        let mut program = String::new();
        let mut expected = String::new();
        for (piece_index, piece) in marked.split('@').enumerate() {
            if piece_index > 0 {
                let line = program.matches('\n').count() + 1;
                let column =
                    program.len() - program.rfind('\n').map_or(0, |newline| newline + 1) + 1;
                expected.push_str(&format!("top.sv:{line}:{column}: error: {NESTED_REGION}\n"));
            }
            program.push_str(piece);
        }
        let reported = language.parse(&program).render("top.sv");
        if reported != expected {
            failures.push(format!(
                "nested generate region case {index}: iapyx reports otherwise than `{expected}`: \
                 {reported}"
            ));
        }
        let source = work.path().join(format!(
            "case{index}.{}",
            if *language == Verilog2005 { "v" } else { "sv" }
        ));
        fs::write(&source, &program).expect("the source");
        for (simulator, _path, version) in &references {
            // What each reference does with the program, so that a moved pin
            // which changes either reading makes the record be written again.
            let expected = if *simulator == "iverilog" {
                icarus
            } else {
                verilator
            };
            let flags = reference_flags(simulator, *language);
            let model = work.path().join(format!("case{index}.vvp"));
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            if accepted == expected.is_some() || !printed.contains(expected.unwrap_or("")) {
                failures.push(format!(
                    "nested generate region case {index}: {simulator} {version} reads the program \
                     otherwise than docs/elaboration-coverage.md records, which expects `{}`; \
                     make the record again: {printed}",
                    expected.unwrap_or("the program to be read")
                ));
            }
        }
    }
    // Icarus Verilog declares the items of a region it reads in the block.
    let source = work.path().join("declared.sv");
    fs::write(
        &source,
        "module top;\n  if (1) begin : g generate wire t = 1; endgenerate initial #1 $display(\"%m %b\", t); end\nendmodule\n",
    )
    .expect("the source");
    for (simulator, _path, version) in &references {
        if *simulator != "iverilog" {
            continue;
        }
        assert_eq!(
            run_iverilog(&source, work.path(), cases.len()),
            Ok("top.g 1\n".to_owned()),
            "{simulator} {version} reads the region otherwise than \
             docs/elaboration-coverage.md records; make the record again"
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A block that declares opens a scope, named or not, and a `for` header
/// that declares opens a scope for the loop (IEEE 1364-2005 §9.8.1; IEEE
/// 1800 §12.7.1). Both references print the named blocks a `$display`
/// stands in after the scope of its process, and each refuses a loop
/// variable or a variable of a block without a name that is named after
/// it, and a name a block declares twice; elaboration reads and refuses
/// each the same way. A variable a block declares is static: its
/// declaration assignment initializes it once, before the processes start,
/// and the initializer of a loop's variable is an assignment the loop
/// makes on each entry. A `parameter` or a `localparam` a block declares
/// is declared in the scope of the block, with its value read there for
/// each instance (IEEE 1364-2005 §9.8.1, §12.2.2; IEEE 1800 §9.8.1,
/// §6.20.1): both references print its value under a parameter of the
/// instance, a parameter of an enclosing block and the index of a generate
/// loop, under the type its declaration writes, and from a constant
/// function, and each refuses a variable of the block in its value, and a
/// name of the block used outside it; elaboration reads and refuses each
/// the same way. Two forms Verilator 5.054 reads and Icarus Verilog 13.0
/// refuses are pinned: a `for` header with two declarations, an unpacked
/// array parameter of a block, and, read as Verilog-2005, a declaration
/// assignment in a block and a declaration in a block without a name,
/// which are errors here as the standard reads them. A `localparam` in a
/// block without a name is one more: both references read it as
/// Verilog-2005, and it is an error here. A parameter of a block that
/// precedes a variable of the block with the name it reads is read as
/// Icarus Verilog reads it and refused by Verilator.
#[test]
fn block_and_loop_declarations_are_read_as_the_references_read_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "block-declarations");
    let accepted: [(&str, &str, Language, &[&str]); 11] = [
        (
            "a block parameter queries the width of a variable part-select",
            r#"module top;
                initial begin : blk
                    logic [7:0] data;
                    localparam N = $bits(data[3:0]);
                    $display("%m N=%0d", N);
                end
            endmodule"#,
            Language::SystemVerilog,
            &["top.blk N=4"],
        ),
        (
            "a constant function reads its actual in the block",
            r#"module top;
                logic [15:0] x;
                function automatic int same(input int n); return n; endfunction
                initial begin : b
                    logic [3:0] x;
                    logic [same($bits(x))-1:0] y;
                    $display("%m y=%0d", $bits(y));
                end
            endmodule"#,
            Language::SystemVerilog,
            &["top.b y=4"],
        ),
        (
            "a named block declares",
            concat!(
                "module top;\n",
                "  parameter P = 3;\n",
                "  initial begin : blk\n",
                "    int j = P, k;\n",
                "    logic [3:0] v;\n",
                "    event e;\n",
                "    $display(\"%m %0d\", P);\n",
                "  end\n",
                "  initial $display(\"%m %0d\", P);\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            &["top 3", "top.blk 3"],
        ),
        (
            "a block inside a block",
            concat!(
                "module top;\n",
                "  parameter P = 3;\n",
                "  initial begin : outer\n",
                "    int v, w;\n",
                "    fork : inner\n",
                "      int v;\n",
                "      $display(\"%m %0d\", P);\n",
                "    join\n",
                "  end\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            &["top.outer.inner 3"],
        ),
        (
            "the block declarations of Verilog-2005",
            concat!(
                "module top;\n",
                "  parameter P = 3;\n",
                "  initial begin : blk\n",
                "    reg [7:0] r; integer i; real x; time t; event e;\n",
                "    $display(\"%m %0d\", P);\n",
                "  end\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            &["top.blk 3"],
        ),
        (
            "a localparam and a parameter of a named block",
            concat!(
                "module top;\n",
                "  parameter W = 4;\n",
                "  initial begin : blk\n",
                "    localparam N = W + 1;\n",
                "    parameter q = 2;\n",
                "    reg [N-1:0] r;\n",
                "    r = q;\n",
                "    $display(\"%m N=%0d q=%0d %0d\", N, q, $bits(r));\n",
                "  end\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            &["top.blk N=5 q=2 5"],
        ),
        (
            "a parameter of a block in each instance and in each iteration of a loop generate block",
            concat!(
                "module sub;\n",
                "  parameter W = 1;\n",
                "  initial begin : blk\n",
                "    localparam N = W * 2;\n",
                "    $display(\"%m N=%0d\", N);\n",
                "  end\n",
                "endmodule\n",
                "module top;\n",
                "  parameter P = 2;\n",
                "  genvar i;\n",
                "  generate\n",
                "    for (i = 0; i < 2; i = i + 1) begin : g\n",
                "      initial begin : blk\n",
                "        localparam N = P + i;\n",
                "        $display(\"%m N=%0d\", N);\n",
                "      end\n",
                "    end\n",
                "  endgenerate\n",
                "  sub a();\n",
                "  defparam b.W = 5;\n",
                "  sub b();\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            &[
                "top.a.blk N=2",
                "top.b.blk N=10",
                "top.g[0].blk N=2",
                "top.g[1].blk N=3",
            ],
        ),
        (
            "a parameter of a block hides a parameter of the module, and a block inside reads it",
            concat!(
                "module top;\n",
                "  parameter N = 100, P = 2;\n",
                "  initial begin : outer\n",
                "    localparam N = P + 1;\n",
                "    begin : inner\n",
                "      localparam M = N * 2;\n",
                "      $display(\"%m M=%0d\", M);\n",
                "    end\n",
                "    $display(\"%m N=%0d\", N);\n",
                "  end\n",
                "  initial $display(\"%m %0d\", N);\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            &["top 100", "top.outer N=3", "top.outer.inner M=6"],
        ),
        (
            "a parameter of a block takes the type its declaration writes",
            concat!(
                "module top;\n",
                "  parameter N = 100;\n",
                "  localparam W = 3;\n",
                "  initial begin : blk\n",
                "    localparam N = 5;\n",
                "    localparam [W*2-1:0] T = 1;\n",
                "    localparam signed [W-1:0] S = -1;\n",
                "    localparam integer I = 7 / 2;\n",
                "    localparam [3:0] C = 20;\n",
                "    $display(\"%m N=%0d T=%0d S=%0d I=%0d C=%0d\", N, T, S, I, C);\n",
                "  end\n",
                "  initial $display(\"%m %0d\", N);\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            &["top 100", "top.blk N=5 T=1 S=-1 I=3 C=4"],
        ),
        (
            "a constant function called for a parameter of a block, and a type parameter of a block",
            concat!(
                "module top;\n",
                "  parameter W = 3;\n",
                "  parameter type T = int;\n",
                "  function automatic integer twice(input integer x); twice = x * 2; endfunction\n",
                "  initial begin : blk\n",
                "    localparam N = twice(W) + 1;\n",
                "    localparam type U = T;\n",
                "    localparam U V = 3;\n",
                "    $display(\"%m N=%0d V=%0d\", N, V);\n",
                "  end\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            &["top.blk N=7 V=3"],
        ),
        (
            "a for header that declares",
            concat!(
                "module top;\n",
                "  parameter P = 3;\n",
                "  int s;\n",
                "  initial begin : loop\n",
                "    for (int j = 0; j < P; j++) s = s + j;\n",
                "    $display(\"%m %0d\", P);\n",
                "  end\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            &["top.loop 3"],
        ),
    ];
    for (index, (name, program, language, expected)) in accepted.iter().enumerate() {
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        let ours = ours(program, *language);
        if let Err(error) = &ours {
            panic!("{name}: iapyx: {error}");
        }
        assert_eq!(ours.as_ref().unwrap(), expected, "{name}: iapyx");
        for (simulator, _path, version) in &references {
            let reference = if *simulator == "iverilog" {
                run_iverilog(&source, work.path(), index)
            } else {
                run_verilator(&source, work.path(), index)
            };
            let printed =
                reference.unwrap_or_else(|error| panic!("{name}: {simulator} {version}: {error}"));
            assert_eq!(lines(&printed), *expected, "{name}: {simulator} {version}");
        }
    }

    let refused = [
        (
            "a data type initializes a block value parameter",
            "module top; initial begin : blk localparam int N = real; end endmodule",
        ),
        (
            "a runtime variable passed to a constant function",
            r#"module top;
                parameter N = 16;
                function automatic int same(input int n); return n; endfunction
                initial begin : b int N; logic [same(N)-1:0] y; end
            endmodule"#,
        ),
        (
            "two named blocks declared by one anonymous block",
            r#"module top;
                initial begin
                    int counter;
                    begin : step counter = 1; end
                    begin : step counter = 2; end
                end
            endmodule"#,
        ),
        (
            "a block label duplicates a module variable",
            "module top; int x; initial begin : x int v; end endmodule",
        ),
        (
            "a generate variable duplicates a preceding block label",
            "module top; if (1) begin : g initial begin : x int v; end int x; end endmodule",
        ),
        (
            "a loop variable named after its loop",
            concat!(
                "module top;\n  initial begin\n    for (int j = 0; j < 2; j++) ;\n",
                "    j = 1;\n  end\nendmodule\n"
            ),
        ),
        (
            "a name declared twice in a block",
            "module top;\n  initial begin : b\n    integer i;\n    int i;\n  end\nendmodule\n",
        ),
        (
            "a variable of the block in the value of a parameter of the block",
            concat!(
                "module top;\n",
                "  initial begin : blk\n",
                "    integer v;\n",
                "    localparam N = v + 1;\n",
                "    v = 1;\n",
                "  end\n",
                "endmodule\n",
            ),
        ),
        (
            "a parameter of a block named in a block beside it",
            concat!(
                "module top;\n",
                "  parameter W = 4;\n",
                "  initial begin : b1\n",
                "    localparam N = W + 1;\n",
                "  end\n",
                "  initial begin : b2\n",
                "    localparam M = N;\n",
                "    $display(\"%m M=%0d\", M);\n",
                "  end\n",
                "endmodule\n",
            ),
        ),
        (
            "a parameter of a block named after its block",
            concat!(
                "module top;\n",
                "  parameter W = 4;\n",
                "  initial begin : blk\n",
                "    localparam N = W + 1;\n",
                "  end\n",
                "  initial $display(\"top N=%0d\", N);\n",
                "endmodule\n",
            ),
        ),
        (
            "a write to a parameter of a block",
            concat!(
                "module top;\n",
                "  initial begin : blk\n",
                "    localparam N = 1;\n",
                "    N = 2;\n",
                "  end\n",
                "endmodule\n",
            ),
        ),
        (
            "a parameter of a block declared twice in it",
            concat!(
                "module top;\n",
                "  initial begin : blk\n",
                "    localparam N = 1;\n",
                "    localparam N = 2;\n",
                "    $display(\"%m N=%0d\", N);\n",
                "  end\n",
                "endmodule\n",
            ),
        ),
        (
            "a variable of a block without a name, named after the block",
            concat!(
                "module top;\n  initial begin\n    int i;\n    i = 1;\n  end\n",
                "  initial i = 2;\nendmodule\n"
            ),
        ),
        (
            "a variable of a `for` header without an initializer",
            "module top;\n  initial for (int i; i < 2; i++) ;\nendmodule\n",
        ),
    ];
    for (index, (name, program)) in refused.iter().enumerate() {
        let source = work.path().join(format!("refused{index}.sv"));
        fs::write(&source, program).expect("the source");
        match ours(program, Language::SystemVerilog) {
            Err(error) if !error.starts_with("the parser") => {}
            Err(error) => panic!("{name}: iapyx reports a parse error: {error}"),
            Ok(lines) => panic!("{name}: iapyx accepted the program: {lines:?}"),
        }
        for (simulator, _path, version) in &references {
            if *simulator == "iverilog" {
                match run_iverilog(&source, work.path(), 10 + index) {
                    Ok(printed) => {
                        panic!("{name}: iverilog {version} accepted the program: {printed}")
                    }
                    Err(error) => assert!(
                        error.starts_with("iverilog rejected the program"),
                        "{name}: iverilog {version} did not reject the program: {error}"
                    ),
                }
            } else if let Err(error) = lint("verilator", &source) {
                panic!("{name}: verilator {version}: {error}");
            }
        }
    }

    // A variable a block declares is initialized once, and a loop makes
    // the assignment its header's declaration stands for on each entry.
    let once = concat!(
        "module top;\n  initial repeat (2) begin : b\n    int j = 5;\n",
        "    $display(\"g j=%0d\", j);\n    j = j + 1;\n  end\nendmodule\n"
    );
    let once_lowered = lowered_statements(once);
    assert_eq!(once_lowered.len(), 2);
    assert_eq!(once_lowered[0], "j = 5;");
    assert!(
        once_lowered[1].starts_with("repeat (2) begin : b "),
        "{}",
        once_lowered[1]
    );
    let each = concat!(
        "module top;\n  initial repeat (2) for (int j = 0; j < 2; j++) ",
        "$display(\"loop %0d\", j);\nendmodule\n"
    );
    assert_eq!(
        lowered_statements(each),
        ["repeat (2) for (j = 0; j < 2; j = j + 1) $display(\"loop %0d\", j);"]
    );
    for (index, (program, expected)) in [
        (once, &["g j=5", "g j=6"][..]),
        (each, &["loop 0", "loop 0", "loop 1", "loop 1"][..]),
    ]
    .into_iter()
    .enumerate()
    {
        let source = work.path().join(format!("again{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            let reference = if *simulator == "iverilog" {
                run_iverilog(&source, work.path(), 20 + index)
            } else {
                run_verilator(&source, work.path(), 20 + index)
            };
            let printed =
                reference.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(lines(&printed), expected, "{simulator} {version}");
        }
    }

    // Two declarations in the header of a `for`: Verilator 5.054 reads
    // each, Icarus Verilog 13.0 reports a syntax error.
    let two = concat!(
        "module top;\n  initial for (int i = 0, k = 10; i < k; i++) ",
        "$display(\"ik %0d %0d\", i, k);\nendmodule\n"
    );
    assert_eq!(
        lowered_statements(two),
        ["for (begin i = 0; k = 10; end; i < k; i = i + 1) $display(\"ik %0d %0d\", i, k);"]
    );
    let source = work.path().join("two.sv");
    fs::write(&source, two).expect("the source");
    for (simulator, _path, version) in &references {
        if *simulator == "iverilog" {
            let error = run_iverilog(&source, work.path(), 30).unwrap_err();
            assert!(
                error.starts_with("iverilog rejected the program")
                    && error.contains("syntax error"),
                "Icarus Verilog {version} reads a `for` header with two declarations: {error}"
            );
        } else {
            let printed = run_verilator(&source, work.path(), 30)
                .unwrap_or_else(|error| panic!("verilator {version}: {error}"));
            assert_eq!(
                lines(&printed),
                (0..10)
                    .map(|index| format!("ik {index} 10"))
                    .collect::<Vec<String>>(),
                "verilator {version}"
            );
        }
    }

    // Read as Verilog-2005, a declaration assignment in a block and a
    // declaration in a block without a name are errors (IEEE 1364-2005
    // §9.8.1): Icarus Verilog 13.0 refuses each under
    // `-g2005`, Verilator 5.054 reads each as 1364-2005.
    let verilog = [
        (
            "module top;\n  initial begin : b integer i = 1; i = i + 1; end\nendmodule\n",
            "a variable declaration assignment inside a block requires SystemVerilog",
            "Variable declaration assignments are only allowed at the module level.",
        ),
        (
            "module top;\n  initial begin integer i; i = 1; end\nendmodule\n",
            "a declaration in a block without a name requires SystemVerilog",
            "Variable declaration in unnamed block requires SystemVerilog.",
        ),
    ];
    for (index, (program, message, refusal)) in verilog.iter().enumerate() {
        let parsed = Language::Verilog2005.parse(program);
        assert!(
            parsed.is_ok(),
            "the parser reports: {}",
            parsed.render("top.v")
        );
        let elaborated = elaborate(vec![SourceFile::new("top.v", parsed)], None);
        let syntax: Vec<&str> = elaborated
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == Code::Syntax)
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert_eq!(syntax, [*message], "{}", elaborated.render());
        assert_eq!(elaborated.diagnostics.len(), 1, "{}", elaborated.render());
        let source = work.path().join(format!("verilog{index}.v"));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            let model = work.path().join(format!("verilog{index}.vvp"));
            let flags = reference_flags(simulator, Language::Verilog2005);
            if *simulator == "iverilog" {
                let (accepted, printed) = reference_stderr("iverilog", &flags, &source, &model);
                assert!(
                    !accepted && printed.contains(refusal),
                    "Icarus Verilog {version} reads a form of IEEE 1800 as Verilog-2005 \
                     otherwise: {printed}"
                );
            } else {
                let (accepted, printed) = reference_stderr("verilator", &flags, &source, &model);
                assert!(
                    accepted,
                    "Verilator {version} refuses a form as 1364-2005 that \
                     `elaboration-coverage.md` records it reads: {printed}"
                );
            }
        }
    }

    // An unpacked array parameter of a block (IEEE 1800 §6.20.2, §10.9):
    // Verilator 5.054 reads it; Icarus Verilog 13.0 reads no array
    // parameter, which is the disagreement `elaboration-coverage.md`
    // records.
    let array = concat!(
        "module top;\n",
        "  initial begin : blk\n",
        "    localparam A [1:0] = '{1, 0};\n",
        "    $display(\"%m A=%0d\", A[1]);\n",
        "  end\n",
        "endmodule\n",
    );
    assert_eq!(
        ours(array, Language::SystemVerilog).unwrap(),
        ["top.blk A=1"]
    );
    let source = work.path().join("array.sv");
    fs::write(&source, array).expect("the source");
    for (simulator, _path, version) in &references {
        if *simulator == "iverilog" {
            let error = run_iverilog(&source, work.path(), 40).unwrap_err();
            assert!(
                error.starts_with("iverilog rejected the program")
                    && error.contains("unpacked array parameters are not supported"),
                "Icarus Verilog {version} reads an array parameter of a block: {error}"
            );
        } else {
            let printed = run_verilator(&source, work.path(), 40)
                .unwrap_or_else(|error| panic!("verilator {version}: {error}"));
            assert_eq!(lines(&printed), ["top.blk A=1"], "verilator {version}");
        }
    }

    // A parameter of a block reads its names where it is written, as a
    // declaration range does (IEEE 1800 §6.5): Icarus Verilog 13.0 reads the
    // parameter of the module before a variable of the block of the same
    // name; Verilator 5.054 binds the name to the later variable and
    // refuses it, which `elaboration-coverage.md` records.
    let later = concat!(
        "module top;\n",
        "  parameter W = 4;\n",
        "  initial begin : b\n",
        "    localparam C = W + 1;\n",
        "    integer W;\n",
        "    W = 1;\n",
        "    $display(\"%m C=%0d\", C);\n",
        "  end\n",
        "endmodule\n",
    );
    assert_eq!(ours(later, Language::Verilog2005).unwrap(), ["top.b C=5"]);
    let source = work.path().join("later.v");
    fs::write(&source, later).expect("the source");
    for (simulator, _path, version) in &references {
        if *simulator == "iverilog" {
            let printed = run_iverilog(&source, work.path(), 41)
                .unwrap_or_else(|error| panic!("iverilog {version}: {error}"));
            assert_eq!(lines(&printed), ["top.b C=5"], "iverilog {version}");
        } else {
            let error = run_verilator(&source, work.path(), 41).unwrap_err();
            assert!(
                error.contains("Expecting expression to be constant"),
                "verilator {version} reads a parameter before a variable of its block: {error}"
            );
        }
    }

    // A `localparam` in a block without a name (IEEE 1364-2005 §9.8.1):
    // both references read it as Verilog-2005 too, and it is an error here
    // as the standard reads it; read as IEEE 1800 it is read. A block
    // without a name is no segment of a path here.
    let unnamed = concat!(
        "module top;\n",
        "  parameter P = 2;\n",
        "  initial begin\n",
        "    localparam N = P + 1;\n",
        "    $display(\"%m N=%0d\", N);\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::Verilog2005.parse(unnamed);
    assert!(
        parsed.is_ok(),
        "the parser reports: {}",
        parsed.render("top.v")
    );
    let elaborated = elaborate(vec![SourceFile::new("top.v", parsed)], None);
    assert_eq!(elaborated.diagnostics.len(), 1, "{}", elaborated.render());
    assert_eq!(elaborated.diagnostics[0].code, Code::Syntax);
    assert_eq!(
        elaborated.diagnostics[0].message,
        "a declaration in a block without a name requires SystemVerilog"
    );
    assert_eq!(ours(unnamed, Language::SystemVerilog).unwrap(), ["top N=3"]);
    let source = work.path().join("unnamed.v");
    fs::write(&source, unnamed).expect("the source");
    for (simulator, _path, version) in &references {
        if *simulator == "iverilog" {
            let printed = run_iverilog_as("-g2005", &source, work.path(), 42)
                    .unwrap_or_else(|error| {
                        panic!(
                            "Icarus Verilog {version} refuses a localparam in a block without a name as \
                             name as Verilog-2005, which `elaboration-coverage.md` records it \
                             reads: {error}"
                        )
                    });
            assert!(
                printed.contains("N=3"),
                "Icarus Verilog {version} prints otherwise: {printed}"
            );
        } else {
            let model = work.path().join("unnamed.vvp");
            let flags = reference_flags(simulator, Language::Verilog2005);
            let (accepted, printed) = reference_stderr("verilator", &flags, &source, &model);
            assert!(
                accepted,
                "Verilator {version} refuses a localparam in a block without a name as \
                     1364-2005, which `elaboration-coverage.md` records it reads: {printed}"
            );
        }
    }
}

/// An attribute instance before a declaration at the start of the body of
/// a task, a function or a named block (IEEE 1364-2005 A.2.6, A.2.7,
/// A.2.8; IEEE 1800-2017 A.2.6, A.2.7, A.2.8): Icarus Verilog 13.0
/// reports a syntax error at the instance under `-g2005` and under
/// `-g2012`, and Verilator 5.054 reads the declaration as 1364-2005 and as
/// 1800-2017. The standard is with Verilator, so elaboration reads each
/// program in both languages without a diagnostic and prints what
/// Verilator prints. An instance before the first statement of a body
/// belongs to the statement (IEEE 1364-2005 A.6.4; IEEE 1800-2017 A.6.3),
/// which both references read, and so does elaboration.
#[test]
fn an_attribute_instance_before_a_declaration_of_a_body_is_read_as_verilator_reads_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "body-attributes");
    // Each program, what it prints, and whether Icarus Verilog reads it.
    // A probe prints what elaboration reads too: the result of a constant
    // function, or the name of its scope.
    let programs: [(&str, &str, &[&str], bool); 6] = [
        (
            "a `reg` the body of a function declares",
            concat!(
                "module top;\n",
                "  function [15:0] f;\n",
                "    input [7:0] a;\n",
                "    (* keep *) reg [7:0] x;\n",
                "    begin x = a; f = x; end\n",
                "  endfunction\n",
                "  localparam [15:0] R = f(5);\n",
                "  initial $display(\"%m out=%0d\", R);\n",
                "endmodule\n",
            ),
            &["top out=5"],
            false,
        ),
        (
            "an `input` the body of a function declares",
            concat!(
                "module top;\n",
                "  function [15:0] f;\n",
                "    (* keep *) input [7:0] a;\n",
                "    reg [7:0] x;\n",
                "    begin x = a + 1; f = x; end\n",
                "  endfunction\n",
                "  localparam [15:0] R = f(5);\n",
                "  initial $display(\"%m out=%0d\", R);\n",
                "endmodule\n",
            ),
            &["top out=6"],
            false,
        ),
        (
            "the ports and a `reg` the body of a task declares",
            concat!(
                "module top;\n",
                "  task t;\n",
                "    (* keep *) input [7:0] a;\n",
                "    (* keep *) output [7:0] y;\n",
                "    (* keep *) reg [7:0] x;\n",
                "    begin x = a + 4; y = x; end\n",
                "  endtask\n",
                "  reg [7:0] y;\n",
                "  initial begin t(5, y); $display(\"%m\"); end\n",
                "endmodule\n",
            ),
            &["top"],
            false,
        ),
        (
            "a `reg` a named block declares",
            concat!(
                "module top;\n",
                "  initial begin : b\n",
                "    (* keep *) reg [7:0] x;\n",
                "    x = 3;\n",
                "    $display(\"%m\");\n",
                "  end\n",
                "endmodule\n",
            ),
            &["top.b"],
            false,
        ),
        (
            "an `input` of the header of a function",
            concat!(
                "module top;\n",
                "  function [15:0] f((* keep *) input [7:0] a);\n",
                "    f = a + 2;\n",
                "  endfunction\n",
                "  localparam [15:0] R = f(5);\n",
                "  initial $display(\"%m out=%0d\", R);\n",
                "endmodule\n",
            ),
            &["top out=7"],
            false,
        ),
        (
            "the first statement of the body of a function",
            concat!(
                "module top;\n",
                "  function [15:0] f;\n",
                "    input [7:0] a;\n",
                "    (* keep *) f = a;\n",
                "  endfunction\n",
                "  localparam [15:0] R = f(5);\n",
                "  initial $display(\"%m out=%0d\", R);\n",
                "endmodule\n",
            ),
            &["top out=5"],
            true,
        ),
    ];
    // What elaboration prints for a program read in a language, after no
    // diagnostic at all.
    let read = |program: &str, language: Language| -> Result<Vec<String>, String> {
        let parsed = language.parse(program);
        if !parsed.is_ok() {
            return Err(format!("the parser reports: {}", parsed.render("top.v")));
        }
        let files = vec![SourceFile::new("top.v", parsed)];
        let found = elaborate(files.clone(), None);
        if !found.diagnostics.is_empty() {
            return Err(format!("elaboration reports: {}", found.render()));
        }
        let mut lines = probe::lines(files, None)?;
        lines.sort();
        Ok(lines)
    };
    for (index, (name, program, expected, icarus_reads)) in programs.iter().enumerate() {
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let found = read(program, language)
                .unwrap_or_else(|error| panic!("{name}: iapyx, {language:?}: {error}"));
            assert_eq!(found, *expected, "{name}: iapyx, {language:?}");
        }
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        let printed = |run: Result<String, String>| match run {
            Ok(printed) => lines(&printed),
            Err(error) => panic!("{error}"),
        };
        for (simulator, _path, version) in &references {
            if *simulator == "iverilog" {
                for generation in ["-g2005", "-g2012"] {
                    let run = run_iverilog_as(generation, &source, work.path(), index);
                    if *icarus_reads {
                        assert_eq!(
                            printed(run),
                            *expected,
                            "{name}: iverilog {version} {generation}"
                        );
                    } else {
                        let error = run.unwrap_err();
                        assert!(
                            error.starts_with("iverilog rejected the program")
                                && error.contains("syntax error"),
                            "Icarus Verilog {version} {generation} reads `{name}`, which \
                             `elaboration-coverage.md` records it refuses: {error}"
                        );
                    }
                }
            } else {
                let run = run_verilator_as(Some("1364-2005"), &source, work.path(), index);
                assert_eq!(
                    printed(run),
                    *expected,
                    "{name}: verilator {version}, 1364-2005"
                );
                let run = run_verilator_as(None, &source, work.path(), index);
                assert_eq!(
                    printed(run),
                    *expected,
                    "{name}: verilator {version}, 1800-2017"
                );
            }
        }
    }
}

/// A `const ref` port declared in the body of an automatic task or
/// function, with and without an attribute instance before it (IEEE
/// 1800-2017 A.2.7: `tf_port_direction ::= port_direction | const ref`, and
/// a `tf_port_declaration` takes its attribute instances): Icarus Verilog
/// 13.0 reports a syntax error at the declaration under `-g2012`, and
/// Verilator 5.054 reads each program (`--lint-only --timing`). The standard
/// is with Verilator, so each form is parsed and elaborated here without a
/// diagnostic, and the design prints its top. The subroutine is not called:
/// a `const ref` actual is not elaborated yet. In a `begin`/`end` block,
/// which declares no port, all three refuse the line.
#[test]
fn a_const_ref_port_in_the_body_of_a_subroutine_is_read_as_verilator_reads_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "const-ref-ports");
    let programs: [(&str, &str); 4] = [
        (
            "the body of a task",
            concat!(
                "module top;\n",
                "  task automatic t;\n",
                "    const ref int r;\n",
                "    int x;\n",
                "    output int y;\n",
                "    begin x = r; y = x; end\n",
                "  endtask\n",
                "  initial $display(\"%m\");\n",
                "endmodule\n",
            ),
        ),
        (
            "the body of a task, after an attribute instance",
            concat!(
                "module top;\n",
                "  task automatic t;\n",
                "    (* keep *) const ref int r;\n",
                "    int x;\n",
                "    output int y;\n",
                "    begin x = r; y = x; end\n",
                "  endtask\n",
                "  initial $display(\"%m\");\n",
                "endmodule\n",
            ),
        ),
        (
            "the body of a function",
            concat!(
                "module top;\n",
                "  function automatic int f;\n",
                "    const ref int r;\n",
                "    int x;\n",
                "    input int a;\n",
                "    begin x = r + a; f = x; end\n",
                "  endfunction\n",
                "  initial $display(\"%m\");\n",
                "endmodule\n",
            ),
        ),
        (
            "the body of a function, after an attribute instance",
            concat!(
                "module top;\n",
                "  function automatic int f;\n",
                "    (* keep *) const ref int r;\n",
                "    int x;\n",
                "    input int a;\n",
                "    begin x = r + a; f = x; end\n",
                "  endfunction\n",
                "  initial $display(\"%m\");\n",
                "endmodule\n",
            ),
        ),
    ];
    for (index, (name, program)) in programs.iter().enumerate() {
        let parsed = Language::SystemVerilog.parse(program);
        assert!(
            parsed.is_ok(),
            "{name}: iapyx, the parser reports: {}",
            parsed.render("top.sv")
        );
        let files = vec![SourceFile::new("top.sv", parsed)];
        let found = elaborate(files.clone(), None);
        assert!(
            found.diagnostics.is_empty(),
            "{name}: iapyx, elaboration reports: {}",
            found.render()
        );
        let mut ours = probe::lines(files, None)
            .unwrap_or_else(|error| panic!("{name}: iapyx, the probe lines: {error}"));
        ours.sort();
        assert_eq!(ours, ["top"], "{name}: iapyx");
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            let model = work.path().join(format!("case{index}.vvp"));
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            if *simulator == "iverilog" {
                assert!(
                    !accepted && printed.contains("syntax error"),
                    "Icarus Verilog {version} reads a `const ref` port in {name}, which \
                     `docs/syntax.md` records it refuses: {printed}"
                );
            } else {
                assert!(
                    accepted,
                    "Verilator {version} refuses a `const ref` port in {name}, which \
                     `docs/syntax.md` records it reads: {printed}"
                );
            }
        }
    }
    // A `begin`/`end` block declares no port (A.2.8, A.6.3), so there the
    // line is a syntax error here and in both references.
    let block = concat!(
        "module top;\n",
        "  initial begin : b\n",
        "    const ref int r;\n",
        "    int x;\n",
        "    x = r;\n",
        "  end\n",
        "endmodule\n",
    );
    assert_eq!(
        Language::SystemVerilog.parse(block).render("top.sv"),
        "top.sv:3:11: error: expected a data type\n\
         top.sv:4:5: error: expected a statement, found `int`\n"
    );
    let source = work.path().join("block.sv");
    fs::write(&source, block).expect("the source");
    for (simulator, _path, version) in &references {
        let model = work.path().join("block.vvp");
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
        assert!(
            !accepted,
            "{simulator} {version} reads a `const ref` port in a `begin`/`end` block: {printed}"
        );
    }
}

/// An argument of a task or a function that writes neither a direction nor
/// a type takes both from the argument before it, and the first of a header
/// is an `input` of type `logic` (IEEE 1800-2017 §13.3, §13.4). Each program
/// prints a value that tells the type its argument has: what the references
/// print, and the types elaboration gives the arguments. An attribute
/// instance before the name is no part of the type (A.2.7): Verilator 5.054
/// inherits past it, and Icarus Verilog 13.0 reports a syntax error at it.
/// Icarus Verilog refuses a header without a direction under `-g2005`.
#[test]
fn an_argument_inherits_the_type_before_it_as_the_references_read_it() {
    use Language::{SystemVerilog, Verilog2005};
    struct Case {
        name: &'static str,
        program: &'static str,
        /// The languages iapyx and Verilator read the program in.
        languages: &'static [Language],
        printed: &'static [&'static str],
        /// The error of Icarus Verilog under `-g2005` and under `-g2012`,
        /// or `None` where it prints the same.
        icarus: [Option<&'static str>; 2],
        arguments: &'static [(&'static str, &'static [&'static str])],
    }
    const REFUSED: Option<&str> = Some("syntax error");
    let cases = [
        Case {
            name: "a name alone in a header and in a body",
            program: concat!(
                "module top;\n",
                "  function [15:0] f(input [7:0] a, b); f = b; endfunction\n",
                "  function [15:0] g; input [7:0] a, b; g = b; endfunction\n",
                "  task t(input [7:0] a, b, output integer c, d); d = b; endtask\n",
                "  integer x, y;\n",
                "  initial begin t(1, 200, x, y); ",
                "$display(\"%0d %0d %0d\", f(1, 200), g(1, 200), y); end\n",
                "endmodule\n",
            ),
            languages: &[Verilog2005, SystemVerilog],
            printed: &["200 200 200"],
            icarus: [None, None],
            arguments: &[
                ("f", &["input logic [7:0]", "input logic [7:0]"]),
                ("g", &["input logic [7:0]", "input logic [7:0]"]),
                (
                    "t",
                    &[
                        "input logic [7:0]",
                        "input logic [7:0]",
                        "output integer",
                        "output integer",
                    ],
                ),
            ],
        },
        Case {
            name: "a name after an attribute instance in a header",
            program: concat!(
                "module top;\n",
                "  function [15:0] f(input [7:0] a, (* keep *) b); f = b; endfunction\n",
                "  initial $display(\"%0d\", f(1, 16'hffff));\n",
                "endmodule\n",
            ),
            languages: &[Verilog2005, SystemVerilog],
            printed: &["255"],
            icarus: [REFUSED, REFUSED],
            arguments: &[("f", &["input logic [7:0]", "input logic [7:0]"])],
        },
        Case {
            name: "a name after an attribute instance for the types of IEEE 1800",
            program: concat!(
                "module top;\n",
                "  task automatic t(output real a, (* keep *) b); a = 1; b = 2.5; endtask\n",
                "  task automatic swap(ref int a, (* keep *) b);\n",
                "    int c; c = a; a = b; b = c;\n",
                "  endtask\n",
                "  task automatic u; input byte a, (* keep *) b; $display(\"%0d\", b); endtask\n",
                "  real x, y;\n",
                "  int p, q;\n",
                "  initial begin\n",
                "    t(x, y); p = 300; q = -5; swap(p, q);\n",
                "    $display(\"%0.1f %0d %0d\", y, p, q);\n",
                "    u(1, 200);\n",
                "  end\n",
                "endmodule\n",
            ),
            languages: &[SystemVerilog],
            printed: &["-56", "2.5 -5 300"],
            icarus: [REFUSED, REFUSED],
            arguments: &[
                ("t", &["output real", "output real"]),
                ("swap", &["ref int", "ref int"]),
                ("u", &["input byte", "input byte"]),
            ],
        },
        Case {
            name: "a first argument that writes only its name",
            program: concat!(
                "module top;\n",
                "  function automatic [15:0] f(a, b); f = {14'd0, a, b}; endfunction\n",
                "  initial $display(\"%0d %0d\", f(3, 3), f(2, 1));\n",
                "endmodule\n",
            ),
            languages: &[SystemVerilog],
            printed: &["3 1"],
            icarus: [Some("Missing task/function port direction"), None],
            arguments: &[("f", &["input logic", "input logic"])],
        },
    ];
    for case in &cases {
        for language in case.languages {
            let parsed = language.parse(case.program);
            let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
            assert!(
                found.diagnostics.is_empty(),
                "{}: iapyx, {language:?}: {}",
                case.name,
                found.render()
            );
            for (subroutine, expected) in case.arguments {
                let declared = found
                    .design
                    .subroutines()
                    .iter()
                    .find(|declared| declared.name == *subroutine)
                    .expect("the subroutine");
                let types: Vec<String> = declared
                    .arguments
                    .iter()
                    .map(|argument| {
                        let object = found.design.object(argument.object);
                        format!("{} {}", argument.direction, found.design.r#type(object.ty))
                    })
                    .collect();
                assert_eq!(
                    types, *expected,
                    "{}: iapyx, {language:?}, `{subroutine}`",
                    case.name
                );
            }
        }
    }
    let references = references();
    let work = Scratch::new("iapyx-elab", "inherited-arguments");
    for (index, case) in cases.iter().enumerate() {
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, case.program).expect("the source");
        for (simulator, _path, version) in &references {
            if *simulator == "iverilog" {
                for (generation, refused) in ["-g2005", "-g2012"].into_iter().zip(case.icarus) {
                    let run = run_iverilog_as(generation, &source, work.path(), index);
                    match (refused, run) {
                        (None, Ok(printed)) => assert_eq!(
                            lines(&printed),
                            case.printed,
                            "{}: iverilog {version} {generation}",
                            case.name
                        ),
                        (Some(message), Err(error)) => assert!(
                            error.starts_with("iverilog rejected the program")
                                && error.contains(message),
                            "{}: iverilog {version} {generation}: {error}",
                            case.name
                        ),
                        (_, run) => {
                            panic!("{}: iverilog {version} {generation}: {run:?}", case.name)
                        }
                    }
                }
            } else {
                for language in case.languages {
                    let named = (*language == Verilog2005).then_some("1364-2005");
                    let printed = run_verilator_as(named, &source, work.path(), index)
                        .unwrap_or_else(|error| panic!("{}: {error}", case.name));
                    assert_eq!(
                        lines(&printed),
                        case.printed,
                        "{}: verilator {version}, {language:?}",
                        case.name
                    );
                }
            }
        }
    }
}

#[test]
fn explicitly_typed_block_parameters_querying_their_own_width() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "block-parameter-self-width");
    for (index, ty) in ["int", "[7:0]"].into_iter().enumerate() {
        let program = format!(
            r#"module top;
                initial begin : blk
                    localparam {ty} N = $bits(N);
                    $display("%m N=%0d", N);
                end
            endmodule"#
        );
        let error = ours(&program, Language::SystemVerilog).unwrap_err();
        assert!(
            error.contains("`N` is defined in terms of itself"),
            "{error}"
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).unwrap();
        for (simulator, _, version) in &references {
            if *simulator == "iverilog" {
                let output = run_iverilog(&source, work.path(), index).unwrap();
                assert_eq!(
                    lines(&output),
                    ["top.blk N=0"],
                    "{simulator} {version}: {ty}"
                );
            } else {
                let error = run_verilator(&source, work.path(), index).unwrap_err();
                assert!(
                    error.starts_with("verilator rejected the program")
                        && error.contains("initial value is circular: 'N'"),
                    "{simulator} {version}: {ty}: {error}"
                );
            }
        }
    }
}

/// Icarus Verilog 13.0 and iapyx read block parameter initializers at
/// their source position. Verilator 5.054 instead binds to the later
/// block parameter, even when a module parameter is already visible.
#[test]
fn forward_references_to_block_parameters_have_recorded_reference_disagreements() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "block-parameter-forward");
    let forward = concat!(
        "module top;\n",
        "  initial begin : blk\n",
        "    localparam A = B;\n",
        "    localparam B = 1;\n",
        "    $display(\"%m A=%0d B=%0d\", A, B);\n",
        "  end\n",
        "endmodule\n",
    );
    let shadow = concat!(
        "module top;\n",
        "  parameter W = 4;\n",
        "  initial begin : blk\n",
        "    localparam C = W + 1;\n",
        "    localparam W = 7;\n",
        "    $display(\"%m C=%0d\", C);\n",
        "  end\n",
        "endmodule\n",
    );
    let error = ours(forward, Language::SystemVerilog).unwrap_err();
    assert!(
        error.contains("`B` is not a name this scope knows"),
        "{error}"
    );
    assert_eq!(
        ours(shadow, Language::SystemVerilog).unwrap(),
        ["top.blk C=5"]
    );
    let forward_source = work.path().join("forward.sv");
    let shadow_source = work.path().join("shadow.sv");
    fs::write(&forward_source, forward).expect("the source");
    fs::write(&shadow_source, shadow).expect("the source");
    for (simulator, _, version) in &references {
        if *simulator == "iverilog" {
            let error = run_iverilog(&forward_source, work.path(), 0).unwrap_err();
            assert!(
                error.starts_with("iverilog rejected the program")
                    && error.contains("Unable to bind parameter `B'"),
                "{simulator} {version}: {error}"
            );
            let printed = run_iverilog(&shadow_source, work.path(), 1)
                .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(lines(&printed), ["top.blk C=5"], "{simulator} {version}");
        } else {
            for (index, (source, expected)) in [
                (&forward_source, "top.blk A=1 B=1"),
                (&shadow_source, "top.blk C=8"),
            ]
            .into_iter()
            .enumerate()
            {
                let printed = run_verilator(source, work.path(), index)
                    .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
                assert_eq!(lines(&printed), [expected], "{simulator} {version}");
            }
        }
    }
}

/// A name a block declares hides the one of the module with its name, in
/// the arguments of a probe as in a declaration (IEEE 1800 §23.9): both
/// references print `top.b 8` for the width of the block's `P`. A block
/// without a name that declares is a scope the references name, Icarus
/// Verilog 13.0 `top.$unm_blk_1` and Verilator 5.054 `top.unnamedblk1`;
/// IEEE 1800 §9.3.5 gives it no name, so elaboration leaves it out of a
/// path, so the named block inside it is `top.b`.
#[test]
fn a_block_hides_the_names_of_the_module_and_an_unnamed_block_has_no_path_segment() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "block-names");
    let shadowing = concat!(
        "module top;\n",
        "  parameter P = 3;\n",
        "  initial begin : b\n",
        "    bit [7:0] P;\n",
        "    $display(\"%m %0d\", $bits(P));\n",
        "  end\n",
        "endmodule\n",
    );
    let unnamed = concat!(
        "module top;\n",
        "  initial begin\n",
        "    int i;\n",
        "    $display(\"%m\");\n",
        "    begin : b\n",
        "      int j;\n",
        "      $display(\"%m\");\n",
        "    end\n",
        "  end\n",
        "endmodule\n",
    );
    assert_eq!(
        ours(shadowing, Language::SystemVerilog).unwrap(),
        ["top.b 8"]
    );
    assert_eq!(
        ours(unnamed, Language::SystemVerilog).unwrap(),
        ["top", "top.b"]
    );
    let parsed = Language::SystemVerilog.parse(unnamed);
    let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let Some(Found::Scope(block)) = elaborated.design.find("top.b") else {
        panic!("no scope `top.b`: {}", elaborated.render());
    };
    assert_eq!(elaborated.design.scope_path(block), "top.b");
    let initializer = r#"module top;
        int x = 5;
        initial begin : b
            int y = x, x = 7;
            $display("%m %0d %0d", y, x);
        end
    endmodule"#;
    for (index, (program, expected)) in [
        (shadowing, [&["top.b 8"][..], &["top.b 8"][..]]),
        (initializer, [&["top.b 5 7"][..], &["top.b 0 7"][..]]),
        (
            unnamed,
            [
                &["top.$unm_blk_1", "top.$unm_blk_1.b"][..],
                &["top.unnamedblk1", "top.unnamedblk1.b"][..],
            ],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let source = work.path().join(format!("names{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            let (printed, expected) = if *simulator == "iverilog" {
                (run_iverilog(&source, work.path(), index), expected[0])
            } else {
                (run_verilator(&source, work.path(), index), expected[1])
            };
            let printed = printed.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(lines(&printed), expected, "{simulator} {version}");
        }
    }
}

/// A type query calls nothing: `$bits(f())` reads the type `f` returns and
/// runs none of it (IEEE 1800-2017 §20.6.2), so a function a query alone
/// names is no constant function and §13.4.3 does not keep it out of a
/// generate block. Both references run a range written with the query, in
/// the block and in a task of the block, and elaboration gives the variable
/// the seven bits. A call of the function for a value is the disagreement
/// `elaboration-coverage.md` records: Icarus Verilog 13.0 reads it and
/// Verilator 5.054 refuses it, as elaboration does at the call.
#[test]
fn a_type_query_of_a_function_in_a_generate_block_is_read_as_the_references_read_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "generate-function-query");
    let in_block = |items: &str| {
        format!(
            "module top;
  if (1) begin : g
    function automatic [6:0] f(input int a = 1); return a; endfunction
    {items}
  end
endmodule
"
        )
    };
    let simple_queries = [
        (
            r#"logic [$bits(f())-1:0] w;
    initial begin w = f(); $display("w=%0d b=%0d", w, $bits(w)); end"#,
            "top.g.w",
        ),
        (
            r#"task automatic t();
      logic [$bits(f())-1:0] w;
      w = f();
      $display("w=%0d b=%0d", w, $bits(w));
    endtask
    initial t();"#,
            "top.g.t.w",
        ),
    ]
    .into_iter()
    .map(|(items, variable)| (variable, in_block(items), "w=1 b=7"));
    let nested_queries = nested_function_query::cases()
        .into_iter()
        .map(|(variable, program)| (variable, program, "w=14 b=7"));
    for (index, (variable, program, expected)) in simple_queries.chain(nested_queries).enumerate() {
        let parsed = Language::SystemVerilog.parse(&program);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        let Some(Found::Object(w)) = found.design.find(variable) else {
            panic!("`{variable}` is not an object: {}", found.render());
        };
        assert_eq!(
            found.design.r#type(found.design.object(w).ty).packed,
            [Dim::new(6, 0)],
            "{variable}"
        );
        let source = work.path().join(format!("query{index}.sv"));
        fs::write(&source, &program).expect("the source");
        for (simulator, _, version) in &references {
            let printed = if *simulator == "iverilog" {
                run_iverilog(&source, work.path(), index)
            } else {
                run_verilator(&source, work.path(), index)
            };
            let printed = printed.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(
                lines(&printed),
                [expected],
                "{simulator} {version}: {program}"
            );
        }
    }

    let program = in_block(
        r#"localparam int P = f();
    initial $display("P=%0d", P);"#,
    );
    let Err(error) = ours(&program, Language::SystemVerilog) else {
        panic!("iapyx read a call of a function a generate block declares");
    };
    assert!(
        error.contains(
            "top.sv:4:24: error: a constant function may not be declared inside a generate block"
        ),
        "{error}"
    );
    let source = work.path().join("call.sv");
    fs::write(&source, &program).expect("the source");
    for (simulator, _, version) in &references {
        // What each reference does with the call, so that a moved pin which
        // changes either reading makes the record be written again.
        if *simulator == "iverilog" {
            let printed = run_iverilog(&source, work.path(), 2)
                .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(lines(&printed), ["P=1"], "{simulator} {version}");
        } else {
            let Err(error) = run_verilator(&source, work.path(), 2) else {
                panic!(
                    "{simulator} {version} reads the call otherwise than \
                     docs/elaboration-coverage.md records; make the record again"
                );
            };
            assert!(
                error.contains("Constant function may not be declared under generate"),
                "{simulator} {version}: {error}"
            );
        }
    }
}

/// The source order of a variable declaration determines what a range in a
/// procedural block reads. The references disagree when a generate block
/// declares a variable after the process that uses its name.
#[test]
fn procedural_block_ranges_follow_the_reference_position() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "block-range-order");
    for (index, (before, after, expected)) in [
        ("logic [3:0] x;", "", ["top.g.b 4", "top.g.b 4"]),
        ("", "logic [3:0] x;", ["top.g.b 16", "top.g.b 4"]),
    ]
    .into_iter()
    .enumerate()
    {
        let program = format!(
            r#"module top;
            logic [15:0] x;
            if (1) begin : g
                {before}
                initial begin : b
                    logic [$bits(x)-1:0] y;
                    $display("%m %0d", $bits(y));
                end
                {after}
            end
        endmodule"#
        );
        assert_eq!(
            ours(&program, Language::SystemVerilog).unwrap(),
            [expected[0]]
        );
        let source = work.path().join(format!("range{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _, version) in &references {
            let (printed, expected) = if *simulator == "iverilog" {
                (run_iverilog(&source, work.path(), index), expected[0])
            } else {
                (run_verilator(&source, work.path(), index), expected[1])
            };
            let printed = printed.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(lines(&printed), [expected], "{simulator} {version}");
        }
    }
}

#[test]
fn prefix_block_labels_and_display_order_match_the_recorded_references() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "prefix-and-display-order");
    for (index, (body, expected, icarus, verilator)) in [
        (
            r#"initial x: begin int v; $display("%m %0d", $bits(v)); end"#,
            "top.x 32",
            None,
            "top.x 32",
        ),
        (
            r#"initial x: fork int v; $display("%m %0d", $bits(v)); join"#,
            "top.x 32",
            None,
            "top.x 32",
        ),
        (
            r#"initial loop_label: for (int i = 0; i < 2; i++) begin : body
                int v; $display("%m %0d", $bits(v)); disable loop_label;
            end : body"#,
            "top.loop_label.body 32",
            None,
            "top.loop_label.unnamedblk1.body 32",
        ),
        (
            r#"initial begin
                left: if (1) begin : body
                    int v;
                    $display("%m %0d", $bits(v));
                end
                right: repeat (1) begin : body
                    byte v;
                    $display("%m %0d", $bits(v));
                end
                $finish;
            end"#,
            "top.left.body 32\ntop.right.body 8",
            None,
            "top.left.body 32\ntop.right.unnamedblk1_1.body 8",
        ),
        (
            r#"initial begin : \worker int v; $display("%m %0d", $bits(v)); end : worker"#,
            "top.worker 32",
            Some("top.worker 32"),
            "top.worker 32",
        ),
        (
            r#"parameter P = 12; if (1) begin : g
            initial begin : b int v; $display("%m %0d", P); end
            int P; end"#,
            "top.g.b 12",
            Some("top.g.b 12"),
            "top.g.b 0",
        ),
        (
            r#"parameter P = 12; if (1) begin : g
            initial $display("%m %0d", P);
            int P; end"#,
            "top.g 12",
            Some("top.g 12"),
            "top.g 0",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let program = format!("module top; {body} endmodule");
        assert_eq!(
            ours(&program, Language::SystemVerilog).unwrap(),
            expected.lines().collect::<Vec<_>>()
        );
        let source = work.path().join(format!("block{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _, version) in &references {
            let (printed, expected) = if *simulator == "iverilog" {
                (run_iverilog(&source, work.path(), index), icarus)
            } else {
                (run_verilator(&source, work.path(), index), Some(verilator))
            };
            if let Some(expected) = expected {
                let printed =
                    printed.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
                assert_eq!(
                    lines(&printed),
                    expected.lines().collect::<Vec<_>>(),
                    "{simulator} {version}"
                );
            } else {
                assert!(
                    printed
                        .unwrap_err()
                        .contains("iverilog rejected the program"),
                    "{simulator} {version}"
                );
            }
        }
    }
}

/// A variable of a nearer block is an invalid disable target, even when an
/// enclosing block has the same name. The references differ on this case.
#[test]
fn disable_and_automatic_block_lifetime_reference_disagreements() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "block-disable-lifetime");
    let escaped = r#"module top;
        initial begin : work
            begin : inner_b
                begin : \work
                    int v;
                    disable work;
                end
                $display("continued");
            end
        end
    endmodule"#;
    let shadowed = r#"module top;
        initial begin : work
            begin : inner_b
                int work;
                disable work;
            end
            $display("continued");
        end
    endmodule"#;
    let automatic = r#"module automatic top;
        initial begin
            repeat (2) begin : b
                int n = 5;
                $display("n=%0d", n);
                n = n + 1;
            end
        end
    endmodule"#;
    let diagnostics = |program| {
        elaborate(
            vec![SourceFile::new(
                "top.sv",
                Language::SystemVerilog.parse(program),
            )],
            None,
        )
    };
    assert!(diagnostics(escaped).diagnostics.is_empty());
    let found = diagnostics(shadowed);
    assert!(found.has_errors());
    assert!(found.render().contains("does not name a block or a task"));
    let found = diagnostics(automatic);
    assert!(!found.design.is_complete());
    assert!(found.render().contains("automatic module lifetime"));
    let static_module = automatic.replace("module automatic", "module static");
    assert!(diagnostics(&static_module).diagnostics.is_empty());
    for (index, program) in [escaped, shadowed, automatic, &static_module]
        .into_iter()
        .enumerate()
    {
        let source = work.path().join(format!("block{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _, version) in &references {
            let printed = if *simulator == "iverilog" {
                run_iverilog(&source, work.path(), index)
            } else {
                run_verilator(&source, work.path(), index)
            };
            if index == 1 && *simulator == "verilator" {
                assert!(
                    printed.unwrap_err().contains("rejected the program"),
                    "{simulator} {version}"
                );
                continue;
            }
            let printed = printed.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            match index {
                0 => assert_eq!(lines(&printed), ["continued"], "{simulator} {version}"),
                1 => {} // Icarus accepts a variable as a disable target.
                2 if *simulator == "verilator" => {
                    assert_eq!(lines(&printed), ["n=5", "n=5"], "{simulator} {version}")
                }
                _ => assert_eq!(lines(&printed), ["n=5", "n=6"], "{simulator} {version}"),
            }
        }
    }
}

/// A program without its `@`, the `line:column` where the `@` stood and the
/// dotted name it marked, up to the first character a name cannot hold.
fn unmark(program: &str) -> (String, usize, usize, String) {
    let at = program.find('@').unwrap();
    let line = program[..at].matches('\n').count() + 1;
    let column = at - program[..at].rfind('\n').map_or(0, |newline| newline + 1) + 1;
    let rest = &program[at + 1..];
    let end = rest
        .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
        .unwrap_or(rest.len());
    (
        program.replace('@', ""),
        line,
        column,
        rest[..end].to_owned(),
    )
}

const HIERARCHY_RULE: &str = "is a hierarchical name: a constant expression reads none \
                              (IEEE 1800-2017 §6.20.2, §11.2.1)";

/// A hierarchical name is no operand of a constant expression, and a value
/// parameter takes none (IEEE 1800-2017 §6.20.2): not in a parameter value,
/// an instance override or a defparam value, and not read downward, upward
/// or into a generate block. Both references refuse each, and elaboration
/// refuses it at the name.
#[test]
fn a_hierarchical_name_in_a_parameter_value_is_rejected_as_the_references_reject_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "hierarchical-constant");
    let mut failures = Vec::new();
    // Each program with `@` marking the hierarchical name, and the language
    // it is read as.
    let programs = [
        (
            concat!(
                "module leaf #(parameter W = 8);\n",
                "endmodule\n",
                "module top;\n",
                "  leaf #(.W(4)) u();\n",
                "  localparam T = @u.W;\n",
                "  initial $display(\"T %0d\", T);\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
        ),
        (
            concat!(
                "module top;\n",
                "  parameter P0 = 3;\n",
                "  localparam T = @top.P0;\n",
                "  initial $display(\"T %0d\", T);\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
        ),
        (
            concat!(
                "module top;\n",
                "  parameter P0 = 3;\n",
                "  if (1) begin : g\n",
                "    localparam U = @top.P0;\n",
                "    initial $display(\"%m U=%0d\", U);\n",
                "  end\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
        ),
        (
            concat!(
                "module top;\n",
                "  if (1) begin : g\n",
                "    localparam G = 5;\n",
                "    initial $display(\"%m G=%0d\", G);\n",
                "  end\n",
                "  localparam T = @g.G;\n",
                "  initial $display(\"T %0d\", T);\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
        ),
        (
            concat!(
                "module leaf #(parameter W = 8); endmodule\n",
                "module top;\n",
                "  leaf #(.W(4)) u();\n",
                "  leaf #(.W(@u.W)) u2();\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
        ),
        (
            concat!(
                "module leaf #(parameter W = 8); endmodule\n",
                "module top;\n",
                "  leaf #(.W(4)) u();\n",
                "  leaf #(@u.W) u2();\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
        ),
        (
            concat!(
                "module leaf #(parameter W = 8); endmodule\n",
                "module top;\n",
                "  leaf #(.W(4)) u();\n",
                "  leaf u2();\n",
                "  defparam u2.W = @u.W;\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
        ),
        (
            concat!(
                "module leaf #(parameter W = 8);\n",
                "endmodule\n",
                "module top;\n",
                "  localparam T = @u.W;\n",
                "  initial $display(\"T %0d\", T);\n",
                "  leaf #(.W(4)) u();\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
        ),
    ];
    for (index, (marked, language)) in programs.into_iter().enumerate() {
        let (program, line, column, name) = unmark(marked);
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &program).expect("the source");
        match ours(&program, language) {
            Err(error)
                if error.contains(&format!(
                    "top.sv:{line}:{column}: error: `{name}` {HIERARCHY_RULE}"
                )) => {}
            Err(error) => failures.push(format!(
                "hierarchical constant case {index}: iapyx reports otherwise than the rule: {error}"
            )),
            Ok(lines) => failures.push(format!(
                "hierarchical constant case {index}: iapyx accepted the program: {lines:?}"
            )),
        }
        for (simulator, _path, version) in &references {
            // What each reference prints for the program, so that a moved pin
            // which changes either reading makes the record be written again.
            let expected = match *simulator {
                "iverilog" => "is not allowed in a constant expression",
                _ => "Parameter values cannot use hierarchical values",
            };
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join(format!("case{index}.vvp"));
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            if accepted || !printed.contains(expected) {
                failures.push(format!(
                    "hierarchical constant case {index}: {simulator} {version} reads the program \
                     otherwise than docs/elaboration-coverage.md records, which expects `{expected}`; \
                     make the record again: {printed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// What a reference does with a program of the disagreements below.
#[derive(Clone, Copy)]
enum Reading {
    /// Refuses it, printing the text.
    Refuses(&'static str),
    /// Reads it and prints the lines.
    Prints(&'static [&'static str]),
}

/// A range bound, a generate condition, a case item and a loop bound are
/// constant expressions as well (IEEE 1800-2017 §11.2.1), and elaboration
/// computes parameter values before it resolves hierarchical names
/// (§23.10.4). Icarus Verilog 13.0 refuses a hierarchical name in each;
/// Verilator 5.054 reads an upward one there. A call of a function through a
/// hierarchy in a parameter value reads the other way round: Icarus Verilog
/// 13.0 runs it and Verilator 5.054 refuses it (§6.20.2). Elaboration
/// refuses each at the name, with the standard and Icarus Verilog 13.0; the
/// disagreements are recorded in `elaboration-coverage.md`.
#[test]
fn hierarchical_names_in_a_range_and_a_generate_condition_have_recorded_reference_disagreements() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "hierarchical-constant-readings");
    let mut failures = Vec::new();
    // Each program with `@` marking the hierarchical name, what Icarus
    // Verilog 13.0 does with it and what Verilator 5.054 does.
    let programs = [
        (
            concat!(
                "module top;\n",
                "  parameter P0 = 3;\n",
                "  wire [@top.P0:0] w;\n",
                "  initial $display(\"%0d\", $bits(w));\n",
                "endmodule\n",
            ),
            Reading::Refuses("is not allowed in a constant expression"),
            Reading::Prints(&["4"]),
        ),
        (
            concat!(
                "module top;\n",
                "  parameter P0 = 3;\n",
                "  if (@top.P0 > 2) begin : g\n",
                "    initial $display(\"%m\");\n",
                "  end\n",
                "endmodule\n",
            ),
            Reading::Refuses("is not allowed in a constant expression"),
            Reading::Prints(&["top.g"]),
        ),
        (
            concat!(
                "module top;\n",
                "  parameter P0 = 3;\n",
                "  case (P0)\n",
                "    @top.P0: begin : g initial $display(\"%m\"); end\n",
                "    default: begin : d initial $display(\"%m\"); end\n",
                "  endcase\n",
                "endmodule\n",
            ),
            Reading::Refuses("is not allowed in a constant expression"),
            Reading::Prints(&["top.g"]),
        ),
        (
            concat!(
                "module top;\n",
                "  parameter P0 = 2;\n",
                "  for (genvar i = 0; i < @top.P0; i = i + 1) begin : g\n",
                "    initial $display(\"%m\");\n",
                "  end\n",
                "endmodule\n",
            ),
            Reading::Refuses("is not allowed in a constant expression"),
            Reading::Prints(&["top.g[0]", "top.g[1]"]),
        ),
        (
            concat!(
                "module leaf;\n",
                "  function automatic integer f(input integer a); f = a + 1; endfunction\n",
                "endmodule\n",
                "module top;\n",
                "  leaf u();\n",
                "  localparam T = @u.f(1);\n",
                "  initial $display(\"T %0d\", T);\n",
                "endmodule\n",
            ),
            Reading::Prints(&["T 2"]),
            Reading::Refuses("Parameter values cannot call hierarchical functions"),
        ),
    ];
    for (index, (marked, icarus, verilator)) in programs.into_iter().enumerate() {
        let (program, line, column, name) = unmark(marked);
        match ours(&program, Language::SystemVerilog) {
            Err(error)
                if error.contains(&format!(
                    "top.sv:{line}:{column}: error: `{name}` {HIERARCHY_RULE}"
                )) => {}
            Err(error) => failures.push(format!(
                "hierarchical reading case {index}: iapyx reports otherwise than the rule: {error}"
            )),
            Ok(lines) => failures.push(format!(
                "hierarchical reading case {index}: iapyx accepted the program: {lines:?}"
            )),
        }
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &program).expect("the source");
        for (simulator, _path, version) in &references {
            let expected = if *simulator == "iverilog" {
                icarus
            } else {
                verilator
            };
            let ran = if *simulator == "iverilog" {
                run_iverilog(&source, work.path(), index)
            } else {
                run_verilator(&source, work.path(), index)
            };
            let read_otherwise = match (expected, &ran) {
                (Reading::Refuses(message), Err(error)) if error.contains(message) => None,
                (Reading::Refuses(message), _) => {
                    Some(format!("does not refuse it with `{message}`"))
                }
                (Reading::Prints(wanted), Ok(printed)) if lines(printed) == wanted => None,
                (Reading::Prints(wanted), _) => Some(format!("does not print {wanted:?}")),
            };
            if let Some(read_otherwise) = read_otherwise {
                failures.push(format!(
                    "hierarchical reading case {index}: {simulator} {version} {read_otherwise}, \
                     which docs/elaboration-coverage.md records; make the record again: {ran:?}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The default of an input port is the value the port takes in an instance
/// that leaves it unconnected (IEEE 1800-2017 §23.2.2.4): omitted from the
/// connection list, left out of a positional list or written empty, `.a()`.
/// Verilator 5.054 reads it so, for a default that names a parameter of the
/// instance, overridden or not, and for a default wider than the port,
/// which is cut to the port; elaboration lowers the same assignment in each
/// such instance and none where the port is connected. Icarus Verilog 13.0
/// agrees where the port is assigned as a whole, `y = a`, and leaves the
/// port at `z` where the port is an operand of an operator, `v | b`, where
/// a parameter makes the port narrower, `W = 3`, and where the default is
/// wider than the port, `32'd7`. What each prints is pinned beside the
/// elaborated assignments.
#[test]
fn input_port_defaults_drive_the_unconnected_ports_as_verilator_drives_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "port-default");
    let program = r#"module leaf #(parameter W = 4, parameter logic [W-1:0] D = '1)
             (input logic [W-1:0] a = D, input logic [3:0] b, output logic [W-1:0] y);
  assign y = a;
endmodule
module vleaf (input logic [3:0] v = 4'h6, input logic [3:0] b, output logic [3:0] y);
  assign y = v | b;
endmodule
module wide (input logic [3:0] a = 32'd7, output logic [3:0] y); assign y = a; endmodule
module top;
  logic [3:0] y0, y1, y2, y3, z0, z1, z2, q;
  leaf u0 (.b(4'h0), .y(y0));
  leaf #(.D(4'h5)) u1 (.b(4'h0), .y(y1));
  leaf u2 (.a(), .b(4'h0), .y(y2));
  leaf #(.W(3), .D(3'd3)) u3 (.y(y3), .b(4'h0));
  vleaf w0 (.b(4'h1), .y(z0));
  vleaf w1 (.v(), .b(4'h1), .y(z1));
  wide w2 (.y(z2));
  wide w3 (.a(4'h9), .y(q));
  initial $display("%m y0=%b y1=%b y2=%b y3=%b z0=%b z1=%b z2=%b q=%b", y0, y1, y2, y3, z0, z1, z2, q);
endmodule"#;
    let parsed = Language::SystemVerilog.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    // The ports a continuous assignment drives in each instance: the
    // default where the port is unconnected, and none where it is connected.
    let driven = |path: &str| -> Vec<String> {
        found
            .design
            .processes_of(match found.design.find(path) {
                Some(Found::Instance(instance)) => instance,
                other => panic!("`{path}` is {other:?}, not an instance"),
            })
            .filter_map(|process| match &found.design.process(process).kind {
                ProcessKind::Continuous { assigns, .. } => Some(assigns),
                _ => None,
            })
            .flatten()
            .filter(|assign| match &found.design.expr(assign.lhs).kind {
                iapyx::design::ExprKind::Ref(object) => {
                    found.design.object(*object).port == Some(iapyx::design::Direction::Input)
                }
                _ => false,
            })
            .map(|assign| found.design.expr_text(assign.lhs))
            .collect()
    };
    for (path, port) in [
        ("top.u0", "a"),
        ("top.u1", "a"),
        ("top.u2", "a"),
        ("top.u3", "a"),
        ("top.w0", "v"),
        ("top.w1", "v"),
        ("top.w2", "a"),
    ] {
        assert_eq!(driven(path), [port.to_owned()], "{path}");
    }
    assert!(driven("top.w3").is_empty(), "top.w3");
    // `a = D` names the parameter of its own instance: 15, 5 and 3.
    for (path, value, width) in [("top.u0", 15, 4), ("top.u1", 5, 4), ("top.u3", 3, 3)] {
        let parameter = match found.design.find(&format!("{path}.D")) {
            Some(Found::Object(object)) => found.design.object(object),
            other => panic!("`{path}.D` is {other:?}, not an object"),
        };
        let iapyx::design::ObjKind::Param { value: taken, .. } = &parameter.kind else {
            panic!("`{path}.D` is not a parameter");
        };
        assert_eq!(
            taken.as_ref(),
            Some(&Const::int(value, width, false)),
            "{path}.D"
        );
    }
    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _path, version) in &references {
        let changed = format!(
            "{simulator} {version} reads the default of an input port otherwise than \
             docs/elaboration-coverage.md records; make the record again"
        );
        let printed = if *simulator == "iverilog" {
            run_iverilog(&source, work.path(), 0)
        } else {
            run_verilator(&source, work.path(), 0)
        }
        .unwrap_or_else(|error| panic!("{changed}: {error}"));
        let wanted = if *simulator == "iverilog" {
            ["top y0=1111 y1=0101 y2=1111 y3=zzzz z0=zzzz z1=zzzz z2=zzzz q=1001"]
        } else {
            ["top y0=1111 y1=0101 y2=1111 y3=0011 z0=0111 z1=0111 z2=0111 q=1001"]
        };
        assert_eq!(lines(&printed), wanted, "{changed}: {:?}", lines(&printed));
    }
}

#[test]
fn input_port_defaults_drive_a_root_input_as_in_verilator() {
    let program = r#"module top(input logic [1:0] p = 2'b11);
  initial #1 $display("p=%b", p);
endmodule"#;
    let parsed = Language::SystemVerilog.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let design = &found.design;
    assert!(design.is_complete());
    let assigns = design
        .processes()
        .iter()
        .find_map(|process| match &process.kind {
            ProcessKind::Continuous { assigns, .. } => Some(assigns.as_ref()),
            _ => None,
        });
    let Some([assign]) = assigns else {
        panic!("expected a continuous assignment for the root input");
    };
    assert_eq!(design.expr_text(assign.lhs), "p");
    assert_eq!(
        design.expr(assign.rhs).kind,
        iapyx::design::ExprKind::Const(Const::int(3, 2, false))
    );

    let work = Scratch::new("iapyx-elab", "root-port-default");
    let source = work.path().join("top.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _, version) in references() {
        let (expected, output) = if simulator == "iverilog" {
            ("p=zz", run_iverilog(&source, work.path(), 0))
        } else {
            ("p=11", run_verilator(&source, work.path(), 0))
        };
        let printed = output.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(lines(&printed), [expected], "{simulator} {version}");
    }
}

/// The default of an input port is read where it is declared and must be
/// a constant expression (IEEE 1800-2017 §23.2.2.4), connected or not. A
/// `.*` connection that finds no name of a defaulted input in the
/// instantiating scope leaves the port to its default (§23.3.2.4): Icarus
/// Verilog 13.0 reads it so and prints the default, and Verilator 5.054
/// refuses the missing name. A port with no default is reported by
/// elaboration as by both references, and so is an implicit `.name` whose
/// name is missing, the default written or not.
#[test]
fn input_port_defaults_validate_names_and_report_unmatched_wildcards() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "port-default-binding");
    let program_of = |inputs: &str, actuals: &str| {
        format!(
            "module leaf({inputs}, output wire y); assign y = a; endmodule\n\
             module top; wire y; leaf u({actuals}); initial #1 $display(\"%b\", y); endmodule"
        )
    };
    let elaborate_program = |program: &str| {
        let parsed = Language::SystemVerilog.parse(program);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        elaborate(vec![SourceFile::new("top.sv", parsed)], None)
    };
    let drives_a = |found: &Elaborated| {
        let Some(Found::Instance(child)) = found.design.find("top.u") else {
            panic!("missing instance top.u");
        };
        found.design.processes_of(child).any(|process| {
            matches!(&found.design.process(process).kind, ProcessKind::Continuous { assigns, .. }
                if assigns.iter().any(|assign| found.design.expr_text(assign.lhs) == "a"))
        })
    };
    // What each reference reads in `program`.
    let read = |program: &str, icarus: Reading, verilator: Reading| {
        let source = work.path().join("top.sv");
        fs::write(&source, program).expect("the source");
        for (simulator, _, version) in &references {
            let (expected, result) = if *simulator == "iverilog" {
                (icarus, run_iverilog(&source, work.path(), 0))
            } else {
                (verilator, run_verilator(&source, work.path(), 0))
            };
            let agrees = match (expected, &result) {
                (Reading::Prints(wanted), Ok(output)) => lines(output) == wanted,
                (Reading::Refuses(message), Err(error)) => error.contains(message),
                _ => false,
            };
            assert!(agrees, "{simulator} {version}: {program} gave {result:?}");
        }
    };
    for (inputs, actuals, error, icarus, verilator) in [
        (
            "input logic a = MISSING",
            ".a(1'b0), .y(y)",
            "`MISSING` is not a name this scope knows",
            Reading::Prints(&["0"]),
            Reading::Refuses("Can't find definition of variable: 'MISSING'"),
        ),
        (
            "input wire signal, input wire a = signal",
            ".signal(1'b1), .y(y)",
            "`signal` is a variable: a constant expression may only read parameters, localparams, specparams, genvars and the members of enums",
            Reading::Refuses("is not allowed in a constant expression"),
            Reading::Prints(&["1"]),
        ),
        (
            "input logic a",
            ".*",
            "nothing declares `a`",
            Reading::Refuses("did not find a matching identifier for port 1 (a)"),
            Reading::Refuses("Can't find definition of variable: 'a'"),
        ),
    ] {
        let program = program_of(inputs, actuals);
        let found = elaborate_program(&program);
        let [diagnostic] = found.diagnostics.as_slice() else {
            panic!("unexpected diagnostics for {program}: {}", found.render());
        };
        assert_eq!(diagnostic.severity, Severity::Error);
        assert_eq!(diagnostic.message, error);
        assert!(!drives_a(&found), "{program}");
        read(&program, icarus, verilator);
    }

    // An implicit `.name` reads its name; the default does not stand in.
    let program = program_of("input logic a = 1'b1", ".y(y), .a");
    let found = elaborate_program(&program);
    let [diagnostic] = found.diagnostics.as_slice() else {
        panic!("unexpected diagnostics for {program}: {}", found.render());
    };
    assert_eq!(
        (diagnostic.severity, diagnostic.message.as_str()),
        (Severity::Error, "nothing declares `a`")
    );
    read(
        &program,
        Reading::Refuses("Unable to bind wire/reg/memory `a' in `top'"),
        Reading::Refuses("Can't find definition of variable: 'a'"),
    );

    let program = program_of("input logic a = 1'b1", ".*");
    let found = elaborate_program(&program);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    let Some(Found::Instance(child)) = found.design.find("top.u") else {
        panic!("missing instance top.u");
    };
    let connected: Vec<Option<String>> = found
        .design
        .instance(child)
        .connections
        .iter()
        .map(|connection| connection.expr.map(|expr| found.design.expr_text(expr)))
        .collect();
    assert_eq!(
        connected,
        [None, Some("y".to_owned())],
        "{}",
        found.render()
    );
    assert!(drives_a(&found), "{}", found.render());
    read(
        &program,
        Reading::Prints(&["1"]),
        Reading::Refuses("Can't find definition of variable: 'a'"),
    );
}

/// What Icarus Verilog does with a program.
#[derive(Clone, Copy)]
enum Icarus {
    /// Refuses it, printing this text.
    Rejects(&'static str),
    /// Accepts it and prints these lines.
    Prints(&'static str),
}

/// An `input`, an `inout` and an `output` net declared in the body of a module
/// whose header lists names take names alone (IEEE 1364-2005 A.2.1.2), and the
/// non-ANSI `input_declaration` takes none in IEEE 1800-2017 either
/// (A.2.1.2); an initializer belongs to an output variable, the declaration
/// assignment of a variable. Icarus Verilog 13.0 rejects an initializer of an
/// input, of an output net and of an inout, and reads one of an output
/// variable; Verilator 5.054 reads each as a default port value, except an
/// inout, which it refuses: the disagreement `elaboration-coverage.md`
/// records. Elaboration follows the standard and Icarus Verilog 13.0, and
/// lowers the initializer of an output variable as both references read it.
#[test]
fn an_initializer_of_a_non_ansi_port_is_rejected_as_icarus_rejects_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "nonansi-initializer");
    let cases = [
        (
            "an input",
            concat!(
                "module leaf(a, y);\n",
                "  input wire [3:0] a = 4'h6;\n",
                "  output wire [3:0] y;\n",
                "  assign y = a;\n",
                "endmodule\n",
                "module top; wire [3:0] z; leaf u(, z); initial #1 $display(\"z=%b\", z); endmodule\n",
            ),
            Err("top.sv:2:22: error: the non-ANSI `input` port `a` takes no initializer \
                 (IEEE 1364-2005 A.2.1.2; IEEE 1800 A.2.1.2)"),
            Icarus::Rejects("Invalid variable list in port declaration."),
            Verilator::Prints("z=0110"),
        ),
        (
            "an output net",
            concat!(
                "module leaf(y);\n",
                "  output wire [3:0] y = 4'h6;\n",
                "endmodule\n",
                "module top; wire [3:0] z; leaf u(z); initial #1 $display(\"z=%b\", z); endmodule\n",
            ),
            Err("top.sv:2:23: error: the non-ANSI `output` port `y` is a net and takes no \
                 initializer: only an output variable takes one (IEEE 1364-2005 A.2.1.2)"),
            Icarus::Rejects("Invalid variable list in port declaration."),
            Verilator::Prints("z=0110"),
        ),
        (
            "a scalar output net",
            concat!(
                "module leaf(y);\n",
                "  output y = 1;\n",
                "endmodule\n",
                "module top; wire [3:0] z; leaf u(z); initial #1 $display(\"z=%b\", z); endmodule\n",
            ),
            Err("top.sv:2:12: error: the non-ANSI `output` port `y` is a net and takes no \
                 initializer: only an output variable takes one (IEEE 1364-2005 A.2.1.2)"),
            Icarus::Rejects("Incomplete port declarations cannot be initialized."),
            Verilator::Prints("z=0001"),
        ),
        (
            "an inout",
            concat!(
                "module leaf(y);\n",
                "  inout wire y = 1'b0;\n",
                "endmodule\n",
                "module top; wire z; leaf u(z); initial #1 $display(\"z=%b\", z); endmodule\n",
            ),
            Err(
                "top.sv:2:16: error: the non-ANSI `inout` port `y` takes no initializer \
                 (IEEE 1364-2005 A.2.1.2)",
            ),
            Icarus::Rejects("Invalid variable list in port declaration."),
            Verilator::Refuses("Unsupported: Default value on module inout/ref/constref: 'y'"),
        ),
        (
            "an output variable",
            concat!(
                "module leaf(y);\n",
                "  output reg [3:0] y = 4'h6;\n",
                "endmodule\n",
                "module top; wire [3:0] z; leaf u(z); initial #1 $display(\"z=%b\", z); endmodule\n",
            ),
            Ok("y = 4'd6;"),
            Icarus::Prints("z=0110"),
            Verilator::Prints("z=0110"),
        ),
        (
            "an integer output variable",
            concat!(
                "module leaf(y);\n",
                "  output integer y = 6;\n",
                "endmodule\n",
                "module top; wire [3:0] z; leaf u(z); initial #1 $display(\"z=%b\", z); endmodule\n",
            ),
            Ok("y = 6;"),
            Icarus::Prints("z=0110"),
            Verilator::Prints("z=0110"),
        ),
    ];
    for (index, (what, program, ours, icarus, verilator)) in cases.iter().enumerate() {
        let source = work.path().join(format!("case{index}.sv"));
        let model = work.path().join(format!("case{index}.vvp"));
        fs::write(&source, program).expect("the source");
        let parsed = Language::SystemVerilog.parse(program);
        assert!(parsed.is_ok(), "{what}: {}", parsed.render("top.sv"));
        let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        match ours {
            Err(expected) => assert!(
                elaborated.render().contains(expected),
                "{what}: {expected} is not in:\n{}",
                elaborated.render()
            ),
            Ok(statement) => {
                assert!(!elaborated.has_errors(), "{what}: {}", elaborated.render());
                let Some(Found::Instance(leaf)) = elaborated.design.find("top.u") else {
                    panic!("{what}: `top.u` is not an instance");
                };
                let processes: Vec<String> = elaborated
                    .design
                    .processes_of(leaf)
                    .map(|process| match &elaborated.design.process(process).kind {
                        ProcessKind::Procedural { body, .. } => elaborated.design.stmt_text(*body),
                        ProcessKind::Continuous { .. } | ProcessKind::Gate { .. } => String::new(),
                    })
                    .collect();
                assert_eq!(
                    processes,
                    [statement.to_string()],
                    "{what}: iapyx reads the initializer otherwise"
                );
            }
        }
        for (simulator, _path, version) in &references {
            let changed = format!(
                "{simulator} {version} reads an initializer of {what} otherwise than \
                 docs/elaboration-coverage.md records; make the record again"
            );
            if *simulator == "iverilog" {
                match (icarus, run_iverilog(&source, work.path(), index)) {
                    (Icarus::Rejects(text), Err(error)) => {
                        assert!(error.contains(text), "{changed}: {error}");
                    }
                    (Icarus::Prints(expected), Ok(printed)) => {
                        assert_eq!(lines(&printed), lines(expected), "{changed}");
                    }
                    (_, other) => panic!("{changed}: {other:?}"),
                }
            } else {
                match verilator {
                    Verilator::Prints(expected) => {
                        let printed = run_verilator(&source, work.path(), index)
                            .unwrap_or_else(|error| panic!("{changed}: {error}"));
                        assert_eq!(
                            lines(&printed),
                            lines(expected),
                            "{changed}: {:?}",
                            lines(&printed)
                        );
                    }
                    Verilator::Refuses(text) => {
                        let flags = reference_flags(simulator, Language::SystemVerilog);
                        let (accepted, printed) =
                            reference_stderr(simulator, &flags, &source, &model);
                        assert!(!accepted && printed.contains(text), "{changed}: {printed}");
                    }
                }
            }
        }
    }
}

/// A port of a non-ANSI header written `.EXT(sig)` names the port apart from
/// the object it binds (IEEE 1364-2005 §12.3.2): an instance connects the port
/// as `EXT`, and the object is the `sig` the body declares. Icarus Verilog
/// 13.0 reads it so, and refuses the name `sig` in a connection, a
/// declaration of `EXT` in the body and a hierarchical reference to
/// `top.u.EXT`. Verilator reports `Unsupported: complex ports` for each
/// port of the form, so no reference compares values with elaboration;
/// what Icarus Verilog prints is pinned beside the connections elaboration
/// lowers, which are those of the header that repeats the names of the
/// objects.
#[test]
fn a_port_named_apart_from_its_object_binds_it_as_icarus_binds_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "port-alias");
    let program = r#"module leaf ( .EXT (sig), .OUT (reg_o), .DATA (w2) );
  input sig;
  output reg reg_o;
  input [3:0] w2;
  always @* reg_o = sig ^ w2[0] ^ w2[3];
  initial #1 $display("%m sig=%b reg_o=%b", sig, reg_o);
endmodule

module mid ( .UP (down_sig), .DN (up_sig) );
  input down_sig;
  output up_sig;
  assign up_sig = ~down_sig;
  initial #1 $display("%m down_sig=%b up_sig=%b", down_sig, up_sig);
endmodule

module top;
  reg [3:0] w;
  reg src;
  reg [3:0] d;
  leaf u ( .EXT (src), .OUT (w), .DATA (d) );
  leaf v ( .DATA (4'b0110), .EXT (1'b0), .OUT () );
  mid m ( .UP (w[0]), .DN () );
  initial begin
    src = 1; d = 4'b1001;
    #2 $display("%m w=%b", w);
  end
endmodule"#;
    let parsed = Language::SystemVerilog.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    // The same design with a header that repeats the names of the objects.
    let repeated = program
        .replacen(".EXT (sig), .OUT (reg_o), .DATA (w2)", "sig, reg_o, w2", 1)
        .replacen(".UP (down_sig), .DN (up_sig)", "down_sig, up_sig", 1)
        .replacen(".EXT (src), .OUT (w), .DATA (d)", "src, w, d", 1)
        .replacen(
            ".DATA (4'b0110), .EXT (1'b0), .OUT ()",
            "1'b0, , 4'b0110",
            1,
        )
        .replacen(".UP (w[0]), .DN ()", "w[0], ", 1);
    let parsed = Language::SystemVerilog.parse(&repeated);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let again = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(again.diagnostics.is_empty(), "{}", again.render());
    let lowered = |found: &iapyx::elab::Elaborated, path: &str| -> Vec<String> {
        let instance = found.design.instance(instance_of(found, path));
        let mut lines: Vec<String> = instance
            .connections
            .iter()
            .map(|connection| {
                format!(
                    "{}={}",
                    connection.port.unwrap_or(u32::MAX),
                    connection
                        .expr
                        .map_or("_".to_owned(), |expr| { found.design.expr_text(expr) })
                )
            })
            .collect();
        for object in found.design.objects_of(instance_of(found, path)) {
            let object = found.design.object(*object);
            lines.push(format!(
                "{} {:?} {} {:?}",
                object.name,
                object.kind,
                found.design.r#type(object.ty),
                object.port
            ));
        }
        lines
    };
    for path in ["top.u", "top.v", "top.m"] {
        assert_eq!(lowered(&found, path), lowered(&again, path), "{path}");
    }
    assert_eq!(
        found
            .design
            .instance(instance_of(&found, "top.u"))
            .connections
            .iter()
            .map(|connection| connection.expr.map(|expr| found.design.expr_text(expr)))
            .collect::<Vec<_>>(),
        [
            Some("src".to_owned()),
            Some("w".to_owned()),
            Some("d".to_owned())
        ]
    );

    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _, version) in &references {
        if *simulator == "iverilog" {
            let printed = run_iverilog(&source, work.path(), 0)
                .unwrap_or_else(|error| panic!("Icarus Verilog {version} reads the form: {error}"));
            assert_eq!(
                lines(&printed),
                [
                    "top w=0001",
                    "top.m down_sig=1 up_sig=0",
                    "top.u sig=1 reg_o=1",
                    "top.v sig=0 reg_o=0",
                ],
                "Icarus Verilog {version} binds a port named apart from its object otherwise; \
                 make the record in docs/elaboration-coverage.md again"
            );
        } else {
            let refused = run_verilator(&source, work.path(), 0)
                .expect_err("Verilator refuses a port named apart from its object");
            assert!(
                refused.contains("Unsupported: complex ports"),
                "Verilator {version} reads the form otherwise; make the record in \
                 docs/elaboration-coverage.md again: {refused}"
            );
        }
    }
}

/// The instance at `path`.
fn instance_of(found: &iapyx::elab::Elaborated, path: &str) -> iapyx::design::InstanceId {
    match found.design.find(path) {
        Some(Found::Instance(instance)) => instance,
        other => panic!("`{path}` is {other:?}, not an instance"),
    }
}

/// A program with an output of a variable type, its output ports by name
/// and element, and the line the references print.
type VariableOutput<'a> = (&'a str, &'a [(&'a str, Element)], &'a str);

/// An output whose type is `integer` or `time`, declared in the body of a
/// module whose header lists names (IEEE 1364-2005 A.2.1.2 `output
/// output_variable_type list_of_variable_port_identifiers ;`, A.2.2.1
/// `output_variable_type ::= integer | time`). Icarus Verilog 13.0 reads it
/// under `-g2005` and Verilator 5.054 as 1364-2005, each driving the nets
/// connected to the ports as an output variable of that type does; read as
/// Verilog-2005, elaboration declares each port an output variable of its
/// type. Measured on 2026-12-20.
#[test]
fn an_output_of_an_integer_or_a_time_type_is_read_as_the_references_read_it_in_verilog_2005() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "output-variable-type");
    let cases: [VariableOutput<'_>; 2] = [
        (
            concat!(
                "module leaf(y, t);\n",
                "  output integer y;\n",
                "  output time t;\n",
                "  initial begin y = -5; t = 7; end\n",
                "endmodule\n",
                "module top;\n",
                "  wire [63:0] z, w;\n",
                "  leaf u(z, w);\n",
                "  initial #1 $display(\"z=%0d w=%0d\", $signed(z), w);\n",
                "endmodule\n",
            ),
            &[("y", Element::Integer), ("t", Element::Time)],
            "z=-5 w=7",
        ),
        (
            concat!(
                "module leaf(y, t, a, b);\n",
                "  output integer y, a;\n",
                "  output time t, b;\n",
                "  initial begin y = -5; t = 7; a = 2; b = 3; end\n",
                "endmodule\n",
                "module top;\n",
                "  wire [63:0] z, w, p, q;\n",
                "  leaf u(z, w, p, q);\n",
                "  initial #1 $display(\"z=%0d w=%0d p=%0d q=%0d\", $signed(z), w, $signed(p), q);\n",
                "endmodule\n",
            ),
            &[
                ("y", Element::Integer),
                ("a", Element::Integer),
                ("t", Element::Time),
                ("b", Element::Time),
            ],
            "z=-5 w=7 p=2 q=3",
        ),
    ];
    for (index, (program, ports, printed)) in cases.iter().enumerate() {
        let source = work.path().join(format!("case{index}.v"));
        fs::write(&source, program).expect("the source");
        let parsed = Language::Verilog2005.parse(program);
        assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
        let elaborated = elaborate(vec![SourceFile::new("top.v", parsed)], None);
        assert!(!elaborated.has_errors(), "{}", elaborated.render());
        for (name, element) in ports.iter() {
            let Some(Found::Object(object)) = elaborated.design.find(&format!("top.u.{name}"))
            else {
                panic!("`top.u.{name}` is not an object: {}", elaborated.render());
            };
            let object = elaborated.design.object(object);
            assert_eq!(object.kind, ObjKind::Var, "top.u.{name}");
            assert_eq!(object.port, Some(Direction::Output), "top.u.{name}");
            assert_eq!(
                elaborated.design.r#type(object.ty).element,
                *element,
                "top.u.{name}"
            );
        }
        for (simulator, _path, version) in &references {
            let read = match *simulator {
                "iverilog" => run_iverilog_as("-g2005", &source, work.path(), index),
                _ => run_verilator_as(Some("1364-2005"), &source, work.path(), index),
            };
            let output = read.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(
                lines(&output),
                [printed.to_string()],
                "{simulator} {version} reads an output of a variable type as 1364-2005 \
                 otherwise"
            );
        }
    }
}

/// The part of its object each port of an instance binds, as Verilog writes
/// it.
fn port_selects(found: &iapyx::elab::Elaborated, path: &str) -> Vec<String> {
    let design = &found.design;
    let instance = instance_of(found, path);
    (0..design.def(design.instance(instance).def).ports.len())
        .map(|index| {
            let select = design
                .port_select(instance, index)
                .unwrap_or_else(|| panic!("`{path}` port {index} binds no select"));
            design.expr_text(select)
        })
        .collect()
}

/// A bit or part select in a port of a non-ANSI header binds that part of
/// the object (IEEE 1364-2005 §12.3.2), as Icarus Verilog 13.0 reads it: a
/// plain select port `bus[1]` has no name and connects by position, and a
/// select in the parentheses of a port, `.SEL(bus[3:2])`, connects by its
/// name. Verilator refuses the alias form with `Unsupported: complex ports`,
/// so no reference compares values with elaboration; what Icarus Verilog
/// prints is pinned beside the parts elaboration binds, which are the parts
/// the printed values go through.
#[test]
fn a_select_in_a_port_of_the_header_binds_the_bits_icarus_binds() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "port-select");
    let program = r#"module leaf(bus[1], .SEL(bus[3:2]), .OUT(y[1]), .IO(io[2:1]));
  input [3:0] bus;
  output reg [3:0] y;
  inout wire [3:0] io;
  always @* y = bus;
  assign io[0] = 1'b1;
  initial #1 $display("%m bus=%b y=%b io=%b", bus, y, io);
endmodule

module top;
  reg [3:0] x;
  wire [3:0] w;
  wire [1:0] t, s;
  assign t = 2'b01;
  assign s = 2'b10;
  leaf u(x[0], x, w, t);
  leaf v(1'b1, 4'bzz01, , s);
  initial begin
    x = 4'b1010;
    #1 $display("%m x=%b w=%b t=%b s=%b", x, w, t, s);
  end
endmodule"#;
    let parsed = Language::SystemVerilog.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    // `top.u bus=100z` is `x[0]` in bit 1 of `bus` and `x[1:0]` in bits 3
    // to 2, and `top.u io=z011` is `t` in bits 2 to 1 of `io`.
    for path in ["top.u", "top.v"] {
        assert_eq!(
            port_selects(&found, path),
            ["bus[1]", "bus[3:2]", "y[1]", "io[2:1]"],
            "{path}"
        );
    }
    let connected = |path: &str| -> Vec<Option<String>> {
        found
            .design
            .instance(instance_of(&found, path))
            .connections
            .iter()
            .map(|connection| connection.expr.map(|expr| found.design.expr_text(expr)))
            .collect()
    };
    let text = |written: [&str; 4]| written.map(|part| Some(part.to_owned()));
    assert_eq!(connected("top.u"), text(["x[0]", "x", "w", "t"]));
    assert_eq!(
        connected("top.v"),
        [
            Some("1'd1".to_owned()),
            Some("4'bzz01".to_owned()),
            None,
            Some("s".to_owned()),
        ]
    );

    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _, version) in &references {
        if *simulator == "iverilog" {
            let printed = run_iverilog(&source, work.path(), 0).unwrap_or_else(|error| {
                panic!("Icarus Verilog {version} reads the selects: {error}")
            });
            assert_eq!(
                lines(&printed),
                [
                    "top x=1010 w=0000 t=01 s=10",
                    "top.u bus=100z y=100z io=z011",
                    "top.v bus=011z y=011z io=z101",
                ],
                "Icarus Verilog {version} binds a select in a port of the header otherwise; \
                 make the record in docs/elaboration-coverage.md again"
            );
        } else {
            let refused = run_verilator(&source, work.path(), 0)
                .expect_err("Verilator refuses a select in the parentheses of a port");
            assert!(
                refused.contains("Unsupported: complex ports"),
                "Verilator {version} reads the form otherwise; make the record in \
                 docs/elaboration-coverage.md again: {refused}"
            );
        }
    }
}

/// A plain select port `bus[1]` binds one bit of the object in Icarus
/// Verilog 13.0, `top.u bus=zz0z`, and the whole object in Verilator 5.050,
/// `top.u bus=0000`, which reads no select of a non-ANSI header. Both are
/// pinned, and elaboration binds the bit with Icarus Verilog.
#[test]
fn a_plain_select_port_binds_one_bit_in_icarus_and_the_whole_object_in_verilator() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "port-select-plain");
    let program = r#"module leaf(bus[1], y[1]);
  input [3:0] bus;
  output reg [3:0] y;
  always @* y = bus;
  initial #1 $display("%m bus=%b", bus);
endmodule

module top;
  reg [3:0] x;
  wire [3:0] w;
  leaf u(x[0], w);
  initial begin
    x = 4'b1010;
    #1 $display("%m w=%b", w);
  end
endmodule"#;
    let parsed = Language::SystemVerilog.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    assert_eq!(port_selects(&found, "top.u"), ["bus[1]", "y[1]"]);

    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _, version) in &references {
        let icarus = *simulator == "iverilog";
        let printed = if icarus {
            run_iverilog(&source, work.path(), 0)
        } else {
            run_verilator(&source, work.path(), 0)
        }
        .unwrap_or_else(|error| panic!("{simulator} {version} reads the program: {error}"));
        let bus = if icarus { "zz0z" } else { "0000" };
        assert_eq!(
            lines(&printed),
            ["top w=0000", &format!("top.u bus={bus}")],
            "{simulator} {version} binds a plain select port of the header otherwise; \
             make the record in docs/elaboration-coverage.md again"
        );
    }
}

/// A select in a port of a non-ANSI header that the grammar does not give a
/// port reference, or that selects outside the object, is refused where it
/// stands. An indexed part select `d[1+:2]` is a syntax error in Icarus
/// Verilog 13.0 and in Verilator 5.050, and elaboration refuses it as the
/// grammar does (IEEE 1364-2005 §12.3.2). A second select `m[1][0]`, an
/// index out of range and a reversed part select are refused by Icarus
/// Verilog 13.0 alone, Verilator binding the whole object whatever the
/// header selects, and elaboration refuses each with Icarus Verilog.
#[test]
fn a_select_in_a_port_of_the_header_the_references_refuse_is_refused() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "port-select-refused");
    // The select of the header, the object it names, what elaboration
    // reports and what Icarus Verilog 13.0 prints.
    let programs = [
        (
            "d[1+:2]",
            "d",
            "an indexed part select in the port of the header for `d`: a port reference takes a bit select or a part select",
            "Invalid port bit select",
        ),
        (
            "m[1][0]",
            "m",
            "a second select in the port of the header for `m`: a port reference takes one",
            "syntax error",
        ),
        (
            "a[7]",
            "a",
            "the port `a[7]` of the header is out of range: `a` is declared `3:0`",
            "Index a[7] is out of range.",
        ),
        (
            "u[0:1]",
            "u",
            "the port `u[0:1]` of the header is reversed: `u` is declared `3:0` (IEEE 1800 §11.5.1)",
            "Part select u[0:1] indices reversed.",
        ),
    ];
    let mut failures = Vec::new();
    for (index, (select, name, rule, icarus)) in programs.into_iter().enumerate() {
        let program = format!(
            "module leaf({select});\n  input [3:0] {name};\nendmodule\nmodule top; reg r; leaf x(r); endmodule\n"
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &program).expect("the source");
        match ours(&program, Language::SystemVerilog) {
            Err(error) if error.contains(&format!("error: {rule}")) => {}
            Err(error) => failures.push(format!(
                "port select case {index}: iapyx reports otherwise than the rule: {error}"
            )),
            Ok(lines) => failures.push(format!(
                "port select case {index}: iapyx accepted the program: {lines:?}"
            )),
        }
        for (simulator, _, version) in &references {
            let expected = match *simulator {
                "iverilog" => Some(icarus),
                _ => (select == "d[1+:2]").then_some("syntax error, unexpected +:"),
            };
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join(format!("case{index}.vvp"));
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            let refused = !accepted && printed.contains(expected.unwrap_or(""));
            if refused != expected.is_some() {
                failures.push(format!(
                    "port select case {index}: {simulator} {version} reads the program otherwise \
                     than docs/elaboration-coverage.md records; make the record again: {printed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A concatenation of references in a port of a non-ANSI header, `{b[1], c}`
/// in the list or `.DATA({d, e})` in the parentheses of a port, binds the
/// port to the concatenation of its references (IEEE 1364-2005 §12.3.2), as
/// Icarus Verilog 13.0 reads it: the port is as wide as its references, a
/// port of the list has no name and connects by position alone, and a port
/// named in the header connects by that name, by position and with `.*`.
/// Verilator refuses each form with `Unsupported: complex ports`, so no
/// reference compares values with elaboration; what Icarus Verilog prints
/// is pinned beside the concatenations elaboration binds, which are those
/// the printed values go through.
#[test]
fn a_concatenation_in_a_port_of_the_header_binds_its_references_as_icarus_binds_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "port-concatenation");
    let program = r#"module leaf({b[1], c}, .DATA({d, e}), .OUT({y, z}), k);
  input [1:0] b, c, d, e;
  output reg [1:0] y;
  output wire z;
  input k;
  wire [2:0] first = {b[1], c};
  wire [3:0] data = {d, e};
  always @* y = data[3:2] ^ {k, k};
  assign z = first[0] ^ |c;
  initial #1 $display("%m first=%b data=%b y=%b z=%b", first, data, y, z);
endmodule

module bundle(.CX({p[1], q}), .Y(r));
  input [1:0] p, q;
  output reg [2:0] r;
  wire [2:0] cx = {p[1], q};
  always @* r = cx | {3{p[0]}};
endmodule

module top;
  reg [1:0] x, w;
  reg k;
  wire [1:0] outy;
  wire outz;
  reg [1:0] CX;
  wire [2:0] Y;
  leaf u(x, w, {outy, outz}, k);
  leaf named(.DATA(w), .OUT({outy, outz}), .k(k));
  bundle star(.Y(Y), .*);
  initial begin
    x = 2'b01; w = 2'b10; k = 1; CX = 2'b01;
    #2 $display("%m out=%b%b Y=%b", outy, outz, Y);
  end
endmodule"#;
    let parsed = Language::SystemVerilog.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    // `top.u first=001 data=0010 y=11 z=0` is `x` through `{b[1], c}` and
    // `w` through `{d, e}`; `top out=11x` is `{y, z}` of each instance on
    // `{outy, outz}`; `top Y=xx1` is `CX` through `{p[1], q}`.
    let bound = |path: &str| -> Vec<Option<String>> {
        let design = &found.design;
        let instance = instance_of(&found, path);
        (0..design.def(design.instance(instance).def).ports.len())
            .map(|index| {
                design
                    .port_select(instance, index)
                    .map(|expr| design.expr_text(expr))
            })
            .collect()
    };
    let bound_leaf = [
        Some("{b[1], c}".to_owned()),
        Some("{d, e}".to_owned()),
        Some("{y, z}".to_owned()),
        None,
    ];
    assert_eq!(bound("top.u"), bound_leaf);
    assert_eq!(bound("top.named"), bound_leaf);
    assert_eq!(bound("top.star"), [Some("{p[1], q}".to_owned()), None]);
    let connected = |path: &str| -> Vec<Option<String>> {
        found
            .design
            .instance(instance_of(&found, path))
            .connections
            .iter()
            .map(|connection| connection.expr.map(|expr| found.design.expr_text(expr)))
            .collect()
    };
    assert_eq!(
        connected("top.u"),
        [
            Some("x".to_owned()),
            Some("w".to_owned()),
            Some("{outy, outz}".to_owned()),
            Some("k".to_owned()),
        ]
    );
    assert_eq!(
        connected("top.named"),
        [
            None,
            Some("w".to_owned()),
            Some("{outy, outz}".to_owned()),
            Some("k".to_owned()),
        ]
    );
    assert_eq!(
        connected("top.star"),
        [Some("CX".to_owned()), Some("Y".to_owned())]
    );

    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _, version) in &references {
        if *simulator == "iverilog" {
            let printed = run_iverilog(&source, work.path(), 0).unwrap_or_else(|error| {
                panic!("Icarus Verilog {version} reads the concatenations: {error}")
            });
            assert_eq!(
                lines(&printed),
                [
                    "top out=11x Y=xx1",
                    "top.named first=zzz data=0010 y=11 z=x",
                    "top.u first=001 data=0010 y=11 z=0",
                ],
                "Icarus Verilog {version} binds a concatenation in a port of the header \
                 otherwise; make the record in docs/elaboration-coverage.md again"
            );
        } else {
            let refused = run_verilator(&source, work.path(), 0)
                .expect_err("Verilator refuses a concatenation in a port of the header");
            assert!(
                refused.contains("Unsupported: complex ports"),
                "Verilator {version} reads the form otherwise; make the record in \
                 docs/elaboration-coverage.md again: {refused}"
            );
        }
    }
}

/// A reference of a concatenation port that nothing declares a direction, and
/// a member of the concatenation that is not a port reference, are refused
/// where they stand, as Icarus Verilog 13.0 refuses each (IEEE 1364-2005
/// A.1.4 `port_reference`). A concatenation whose references are declared
/// with different directions Icarus Verilog reads, each reference with its
/// own; elaboration reports the port as not elaborated yet, and Verilator
/// refuses every form with `Unsupported: complex ports`.
#[test]
fn a_concatenation_port_the_references_refuse_is_refused_and_one_icarus_reads_is_reported() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "port-concatenation-refused");
    // The module, what elaboration reports, and what Icarus Verilog 13.0
    // prints: `None` when it reads the module.
    // Verilator refuses the alias form as complex ports, and a port of the
    // list as a declaration that is not in the port list.
    const COMPLEX: &str = "Unsupported: complex ports";
    const NOT_LISTED: &str = "does not appear in port list";
    let programs = [
        (
            "module leaf(.CX({b, c})); input [1:0] b; endmodule",
            "the port reference `c` of the concatenation port `CX` has no input, output or inout declaration",
            Some("is not declared within module"),
            COMPLEX,
        ),
        (
            "module leaf(.CX({b, c})); input [1:0] b; wire [1:0] c; endmodule",
            "the port reference `c` of the concatenation port `CX` has no input, output or inout declaration",
            Some("has no direction declaration"),
            COMPLEX,
        ),
        (
            "module leaf({b, c}); input [1:0] b; endmodule",
            "the port reference `c` of the concatenation port `{b, c}` has no input, output or inout declaration",
            Some("is not declared within module"),
            NOT_LISTED,
        ),
        (
            "module leaf(.CX({b, 1'b0})); input [1:0] b; endmodule",
            "a port reference must be a simple name with an optional bit or part select",
            Some("syntax error"),
            COMPLEX,
        ),
        (
            "module leaf(.CX({b, {c, d}})); input [1:0] b, c, d; endmodule",
            "a port reference must be a simple name with an optional bit or part select",
            Some("syntax error"),
            COMPLEX,
        ),
        (
            "module leaf(.CX({b, c})); input [1:0] b; output [1:0] c; endmodule",
            "the concatenation port `CX` whose references are declared with different directions",
            None,
            COMPLEX,
        ),
    ];
    let mut failures = Vec::new();
    for (index, (module, ours_reported, icarus, verilator)) in programs.into_iter().enumerate() {
        let program = format!("{module} module top; wire [1:0] r; leaf u(r); endmodule\n");
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &program).expect("the source");
        match ours(&program, Language::SystemVerilog) {
            Err(error) if error.contains(&format!("error: {ours_reported}")) => {}
            Err(error) => failures.push(format!(
                "concatenation port case {index}: iapyx reports otherwise than the rule: {error}"
            )),
            Ok(lines) => failures.push(format!(
                "concatenation port case {index}: iapyx accepted the program: {lines:?}"
            )),
        }
        for (simulator, _, version) in &references {
            // Icarus Verilog reads the module when `icarus` is `None` and
            // refuses it with that text otherwise; Verilator refuses each.
            let (read, wanted) = match *simulator {
                "iverilog" => (icarus.is_none(), icarus.unwrap_or("")),
                _ => (false, verilator),
            };
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join(format!("case{index}.vvp"));
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            let refused = !accepted && printed.contains(wanted);
            if accepted != read || (!read && !refused) {
                failures.push(format!(
                    "concatenation port case {index}: {simulator} {version} reads the program \
                     otherwise than docs/elaboration-coverage.md records; make the record again: \
                     {printed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// What an instance connects to each of its ports, as Verilog writes it,
/// or that it connects nothing.
fn connections_of(found: &iapyx::elab::Elaborated, path: &str) -> Vec<String> {
    let design = &found.design;
    design
        .instance(instance_of(found, path))
        .connections
        .iter()
        .map(|connection| {
            connection
                .expr
                .map_or_else(|| "<unconnected>".to_owned(), |expr| design.expr_text(expr))
        })
        .collect()
}

/// An actual of an instance array is as wide as the port, and every element
/// takes it whole, or as wide as the port times the elements, and each takes
/// its share from the left bound as written, whatever the bounds of the
/// array and the declared range of the actual (IEEE 1364-2005 clause 7,
/// §12.1; IEEE 1800 §23.3.3, §28.3.6). Icarus Verilog 13.0 and Verilator
/// 5.054 read a gate array and an array of modules so. What they print is
/// pinned beside the connections elaboration gives each element, which are
/// the bits the printed values go through. Measured on 2026-12-20.
#[test]
fn instance_arrays_bind_their_bits_as_the_references_bind_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "instance-arrays");
    let program = r#"module inv(input a, output y); assign y = ~a; endmodule
module pair(input [1:0] b, output [1:0] z); assign z = ~b; endmodule
module top;
  reg [3:0] a, b;
  reg en;
  wire [3:0] y1, y2, y3, y5, y7;
  wire [0:3] y4;
  wire [4:1] y6;
  wire [7:0] z;
  buf  b1[3:0] (y1, a);
  and  a1[3:0] (y2, a, {b[0], b[1], b[2], b[3]});
  not  n1[0:3] (y3, a);
  buf  b2[0:3] (y4, a);
  buf  b3[4:1] (y6, a);
  buf  b4[3:0] (y5, en);
  inv  m1[0:3] (.a({a[0], a[1], a[2], a[3]}), .y(y7));
  pair p[3:0] (.b({b[0], b[1], b[2], b[3], a[0], a[1], a[2], a[3]}), .z(z));
  initial begin
    a = 4'b1010; b = 4'b0110; en = 1;
    #1 $display("%m y1=%b y2=%b y3=%b y4=%b y5=%b y6=%b y7=%b z=%b", y1, y2, y3, y4, y5, y6, y7, z);
    $display("y4[0]=%b y4[3]=%b", y4[0], y4[3]);
  end
endmodule"#;
    let parsed = Language::Verilog2005.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
    let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    // `top y1=1010 y2=0010 y3=0101 y4=1010 y5=1111 y6=1010 y7=1010
    // z=10011010`: the element of the left bound as written takes the most
    // significant bit of each actual, and the most significant bit of
    // `[0:3] y4` is `y4[0]`.
    assert_eq!(connections_of(&found, "top.b1[3]"), ["y1[3]", "a[3]"]);
    assert_eq!(connections_of(&found, "top.b1[0]"), ["y1[0]", "a[0]"]);
    assert_eq!(
        connections_of(&found, "top.a1[3]"),
        ["y2[3]", "a[3]", "b[0]"]
    );
    assert_eq!(
        connections_of(&found, "top.a1[0]"),
        ["y2[0]", "a[0]", "b[3]"]
    );
    assert_eq!(connections_of(&found, "top.n1[0]"), ["y3[3]", "a[3]"]);
    assert_eq!(connections_of(&found, "top.n1[3]"), ["y3[0]", "a[0]"]);
    assert_eq!(connections_of(&found, "top.b2[0]"), ["y4[0]", "a[3]"]);
    assert_eq!(connections_of(&found, "top.b2[3]"), ["y4[3]", "a[0]"]);
    assert_eq!(connections_of(&found, "top.b3[4]"), ["y6[4]", "a[3]"]);
    assert_eq!(connections_of(&found, "top.b3[1]"), ["y6[1]", "a[0]"]);
    assert_eq!(connections_of(&found, "top.b4[2]"), ["y5[2]", "en"]);
    assert_eq!(connections_of(&found, "top.m1[0]"), ["a[0]", "y7[3]"]);
    assert_eq!(connections_of(&found, "top.m1[3]"), ["a[3]", "y7[0]"]);
    assert_eq!(
        connections_of(&found, "top.p[3]"),
        ["{b[0], b[1]}", "z[7:6]"]
    );
    assert_eq!(
        connections_of(&found, "top.p[1]"),
        ["{a[0], a[1]}", "z[3:2]"]
    );
    assert_eq!(
        connections_of(&found, "top.p[0]"),
        ["{a[2], a[3]}", "z[1:0]"]
    );

    let source = work.path().join("case0.v");
    fs::write(&source, program).expect("the source");
    for (simulator, _, version) in &references {
        let printed = match *simulator {
            "iverilog" => run_iverilog(&source, work.path(), 0),
            _ => run_verilator(&source, work.path(), 0),
        }
        .unwrap_or_else(|error| panic!("{simulator} {version} reads an instance array: {error}"));
        assert_eq!(
            lines(&printed),
            [
                "top y1=1010 y2=0010 y3=0101 y4=1010 y5=1111 y6=1010 y7=1010 z=10011010",
                "y4[0]=1 y4[3]=0",
            ],
            "{simulator} {version} binds an instance array otherwise; make the record in \
             docs/elaboration-coverage.md again"
        );
    }
}

/// Probe individual module inputs and ascending vector indices, so a
/// reversed binding cannot pass by printing a whole vector alone.
#[test]
fn instance_arrays_preserve_declared_bit_order_at_the_references() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "instance-array-bit-order");
    let program = r#"module leaf(input a); initial #1 $display("%m a=%b", a); endmodule
module pair(input [1:0] a, output [1:0] y);
  assign y = a;
  initial #1 $display("%m a=%b", a);
endmodule
module top;
  reg [1:0] a;
  reg [2:7] asc;
  reg [7:0] x;
  wire [1:0] y;
  wire [2:7] z;
  leaf u[2](a);
  buf b[2](y, a);
  leaf s[1:0](x[(2'd3 + 2'd1) +: 2]);
  leaf r[3:0]({(2'd3 + 2'd3){2'b10}});
  pair p[1:0](asc[3:6], z[3:6]);
  initial begin
    a = 2'b10; asc = 6'b010110; x = 8'b11010010;
    #1 $display("y=%b z[3]=%b z[6]=%b", y, z[3], z[6]);
  end
endmodule"#;
    let parsed = Language::SystemVerilog.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(connections_of(&found, "top.u[0]"), ["a[1]"]);
    assert_eq!(connections_of(&found, "top.u[1]"), ["a[0]"]);
    assert_eq!(connections_of(&found, "top.b[0]"), ["y[1]", "a[1]"]);
    assert_eq!(connections_of(&found, "top.b[1]"), ["y[0]", "a[0]"]);
    assert_eq!(connections_of(&found, "top.p[1]"), ["asc[3:4]", "z[3:4]"]);
    assert_eq!(connections_of(&found, "top.p[0]"), ["asc[5:6]", "z[5:6]"]);
    assert_eq!(connections_of(&found, "top.s[1]"), ["x[1]"]);
    assert_eq!(connections_of(&found, "top.s[0]"), ["x[0]"]);
    for (index, bit) in [(3, "1'd1"), (2, "1'd0"), (1, "1'd1"), (0, "1'd0")] {
        assert_eq!(connections_of(&found, &format!("top.r[{index}]")), [bit]);
    }
    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _, version) in &references {
        let printed = match *simulator {
            "iverilog" => run_iverilog(&source, work.path(), 0),
            _ => run_verilator(&source, work.path(), 0),
        }
        .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(
            lines(&printed),
            [
                "top.p[0] a=11",
                "top.p[1] a=10",
                "top.r[0] a=0",
                "top.r[1] a=1",
                "top.r[2] a=0",
                "top.r[3] a=1",
                "top.s[0] a=0",
                "top.s[1] a=1",
                "top.u[0] a=1",
                "top.u[1] a=0",
                "y=10 z[3]=1 z[6]=1",
            ],
            "{simulator} {version}"
        );
    }
}

#[test]
fn instance_array_string_literals_match_the_packed_reference_values() {
    let work = Scratch::new("iapyx-elab", "instance-array-string-literals");
    let program = r#"module leaf #(parameter W=8)(input [W-1:0] a, output [W-1:0] y);
  assign y = a;
endmodule
module top;
  wire [23:0] split;
  wire [15:0] whole, joined, repeated;
  wire [7:0] gates, empty;
  leaf #(12) u[0:1] ("\101\000\377", split);
  leaf w[1:0] ("A", whole);
  leaf #(4) e[1:0] ("", empty);
  leaf c[1:0] ({"A", "B"}, joined);
  leaf r[1:0] ({2{"X"}}, repeated);
  buf b[7:0] (gates, "R");
  initial #1 $display("split=%h whole=%h empty=%h joined=%h repeated=%h gates=%h", split, whole, empty, joined, repeated, gates);
endmodule"#;
    let parsed = Language::Verilog2005.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
    let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    for (path, expected) in [
        ("top.u[0]", "12'd1040"),
        ("top.u[1]", "12'd255"),
        ("top.w[1]", "\"A\""),
        ("top.w[0]", "\"A\""),
        ("top.e[1]", "4'd0"),
        ("top.e[0]", "4'd0"),
        ("top.c[1]", "8'd65"),
        ("top.c[0]", "8'd66"),
        ("top.r[1]", "8'd88"),
        ("top.r[0]", "8'd88"),
    ] {
        assert_eq!(connections_of(&found, path)[0], expected, "{path}");
    }
    for index in 0..8 {
        let bit = (b'R' >> index) & 1;
        assert_eq!(
            connections_of(&found, &format!("top.b[{index}]")),
            [format!("gates[{index}]"), format!("1'd{bit}")]
        );
    }

    let source = work.path().join("case0.v");
    fs::write(&source, program).expect("the source");
    for (simulator, _, version) in references() {
        let printed = match simulator {
            "iverilog" => run_iverilog_as("-g2005", &source, work.path(), 0),
            _ => run_verilator_as(Some("1364-2005"), &source, work.path(), 0),
        }
        .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(
            lines(&printed),
            ["split=4100ff whole=4141 empty=00 joined=4142 repeated=5858 gates=52"],
            "{simulator} {version}"
        );
    }
}

/// Both pinned references reject these multi-element width mismatches.
/// For a one-element module array Icarus warns and drops the high bits.
/// Elaboration follows Verilator's reading of IEEE 1800-2023 §23.3.3.
#[test]
fn instance_array_width_errors_match_the_recorded_reference_outcomes() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "instance-array-width");
    let cases = [
        (
            "module top; wire [3:0] y; buf b[3:0](y, \"\"); endmodule\n",
            "a terminal of a gate array of 4 gates takes `1` bit, to each gate, or `4` bits, \
             split between them, and `\"\"` has 8",
            (
                false,
                "Expression width 8 does not match width 4 of logic gate array port 2.",
            ),
            "Gate primitive connection expects 4 bits or 1 bit on the gate port, but the \
             connection generates 8 bits",
        ),
        (
            "module leaf(input a, output y); assign y = ~a; endmodule\n\
             module top; wire [3:0] a, y; leaf u[3:0] (a[1:0], y); endmodule\n",
            "the port `a` of an instance array of 4 elements takes `1` bits, to each element, \
             or `4` bits, split between them, and `a[1:0]` has 2",
            (
                false,
                "Port expression width 2 does not match expected width 4 or 1.",
            ),
            "Input port connection 'a' as part of a module instance array requires 1 or 4 bits, \
             but connection's SEL generates 2 bits. (IEEE 1800-2023 23.3.3)",
        ),
        (
            "module top; wire [3:0] y, a; buf b[3:0] (y, a[1:0]); endmodule\n",
            "a terminal of a gate array of 4 gates takes `1` bit, to each gate, or `4` bits, \
             split between them, and `a[1:0]` has 2",
            (
                false,
                "Expression width 2 does not match width 4 of logic gate array port 2.",
            ),
            "Gate primitive connection expects 4 bits or 1 bit on the gate port, but the \
             connection generates 2 bits (IEEE 1800-2023 28.3.6)",
        ),
        (
            "module leaf(input a); endmodule\n\
             module top; wire [2:0] x; leaf u[0:0](x); endmodule\n",
            "the port `a` of an instance array of 1 elements takes `1` bits, to each element, \
             or `1` bits, split between them, and `x` has 3",
            (true, "Pruning 2 high bits of the expression."),
            "Input port connection 'a' as part of a module instance array requires 1 or 1 bits",
        ),
    ];
    for (index, (program, ours, icarus, verilator)) in cases.into_iter().enumerate() {
        let parsed = Language::Verilog2005.parse(program);
        assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
        let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
        let errors: Vec<String> = found
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| diagnostic.message.clone())
            .collect();
        assert_eq!(errors, [ours], "{}", found.render());
        let source = work.path().join(format!("case{index}.v"));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join(format!("case{index}.vvp"));
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            let (expected_acceptance, message) = if *simulator == "iverilog" {
                icarus
            } else {
                (false, verilator)
            };
            assert!(
                accepted == expected_acceptance && printed.contains(message),
                "{simulator} {version} reads an actual of another width otherwise; make the \
                 record in docs/elaboration-coverage.md again: {printed}"
            );
        }
    }
}

/// Select indices and indexed part-select bases must have integral type
/// (IEEE 1364-2005 §5.2.1; IEEE 1800 §11.5.1).
#[test]
fn instance_array_input_selectors_must_be_integral() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "instance-array-input-select");
    for (connection, operand) in [
        ("leaf u[1:0](a[1.5]);", Some("1.5")),
        ("leaf u[1:0](a[r]);", Some("r")),
        ("leaf u[1:0](a[k + r]);", Some("k + r")),
        ("buf g[1:0](y, a[1.5 +: 2]);", Some("1.5")),
        ("buf g[1:0](y, a[r -: 2]);", Some("r")),
        ("leaf u[1:0](a[k]);", None),
        ("buf g[1:0](y, a[k +: 2]);", None),
        ("buf g[1:0](y, a[k -: 2]);", None),
    ] {
        let program = format!(
            "module leaf(input a); endmodule\n\
             module top(input [1:0] k, input [3:0] a, output wire [1:0] y);\n\
               real r;\n\
               {connection}\n\
             endmodule\n"
        );
        let source = work.path().join("top.v");
        fs::write(&source, &program).expect("the source");
        for (language, vl) in [
            (Language::Verilog2005, "1364-2005"),
            (Language::SystemVerilog, "1800-2017"),
        ] {
            let parsed = language.parse(&program);
            assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
            let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
            if let Some(operand) = operand {
                assert_eq!(found.diagnostics.len(), 1, "{}", found.render());
                let diagnostic = &found.diagnostics[0];
                assert_eq!(diagnostic.severity, Severity::Error);
                assert_eq!(diagnostic.code, Code::Connection);
                assert_eq!(
                    found
                        .design
                        .sources()
                        .text(diagnostic.loc.expect("index location")),
                    Some(operand)
                );
                assert!(
                    diagnostic.message.contains("integral index"),
                    "{}",
                    found.render()
                );
            } else {
                assert!(found.diagnostics.is_empty(), "{}", found.render());
            }

            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, language);
                let (ok, log) =
                    reference_stderr(simulator, &flags, &source, &work.path().join("top.vvp"));
                assert_eq!(
                    ok,
                    operand.is_none(),
                    "{simulator} {version} {vl} {connection}: {log}"
                );
            }
        }
    }
}

/// Both references accept specparam bases. For constant bounds, widths and
/// replication counts, array connections follow Icarus (IEEE 1800 §6.20.5).
#[test]
fn instance_array_specparam_operands_follow_the_recorded_references() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "instance-array-specparam");
    let source = work.path().join("top.v");
    let model = work.path().join("top.vvp");
    for (connection, bits, verilator_error) in [
        ("buf g[1:0](x[B +: 2], a[1:0]);", "10", None),
        ("buf g[1:0](x[B + 0 +: 2], a[1:0]);", "10", None),
        ("leaf u[1:0](a[1:0], x[B +: 2]);", "10", None),
        (
            "buf g[1:0](x[2:1], a[B:0]);",
            "10",
            Some("isn't a constant"),
        ),
        (
            "buf g[1:0](x[2:1], a[0 +: N]);",
            "10",
            Some("Expecting expression to be constant"),
        ),
        (
            "leaf u[1:0]({N{a[1]}}, x[2:1]);",
            "11",
            Some("Replication value isn't a constant"),
        ),
    ] {
        let program = format!(
            "module leaf(input a, output y); assign y = a; endmodule\n\
             module top; wire [3:0] a = 4'b0110; wire [3:0] x;\n\
               specparam [1:0] B = 1, N = 2; {connection}\n\
               initial #1 $display(\"%b\", x[2:1]); endmodule\n"
        );
        fs::write(&source, &program).expect("the source");
        for (language, iv, vl) in [
            (Language::Verilog2005, "-g2005", "1364-2005"),
            (Language::SystemVerilog, "-g2012", "1800-2017"),
        ] {
            let parsed = language.parse(&program);
            assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
            let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
            assert!(found.diagnostics.is_empty(), "{}", found.render());
            for (simulator, _, version) in &references {
                if *simulator == "iverilog" {
                    let printed =
                        run_iverilog_as(iv, &source, work.path(), 0).unwrap_or_else(|error| {
                            panic!("{simulator} {version} {iv} {connection}: {error}")
                        });
                    assert_eq!(lines(&printed), [bits], "{iv} {connection}");
                } else {
                    let flags = reference_flags(simulator, language);
                    let (ok, log) = reference_stderr(simulator, &flags, &source, &model);
                    assert_eq!(ok, verilator_error.is_none(), "{vl} {connection}: {log}");
                    if let Some(message) = verilator_error {
                        assert!(log.contains(message), "{vl} {connection}: {log}");
                    }
                }
            }
        }
    }
}

/// Icarus requires a constant bit index or indexed part-select base on a
/// driven net (IEEE 1800 Annex A.8.3). Verilator also accepts variable
/// selectors. Both accept variable selectors on inputs and constant
/// selectors on outputs.
#[test]
fn instance_array_driven_net_selects_follow_icarus() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "instance-array-driven-select");
    let bit_error = Some((
        "constant index",
        "Bit select expressions must be a constant integral value",
    ));
    let part_error = Some((
        "constant base",
        "Indexed part select base expression must be a constant integral value",
    ));
    for (connection, expected_error) in [
        ("buf g[1:0](x[k], a[1:0]);", bit_error),
        ("buf g[1:0](x[k +: 1], a[1:0]);", part_error),
        ("buf g[1:0](x[k +: 2], a[1:0]);", part_error),
        ("src u[1:0](x[k]);", bit_error),
        ("src u[1:0](x[k -: 2]);", part_error),
        ("bidir u[1:0](x[k]);", bit_error),
        ("bidir u[1:0](x[k +: 2]);", part_error),
        ("buf g[1:0]({x[k], x[0]}, a[1:0]);", bit_error),
        ("buf g[1:0](x[1], a[k]);", None),
        ("buf g[1:0](x[1 +: 2], a[k +: 2]);", None),
    ] {
        let program = format!(
            "module src(output p); assign p = 1'b0; endmodule\n\
             module bidir(inout p); endmodule\n\
             module top(input [2:0] k, input [5:0] a, output wire [5:0] x);\n\
               {connection}\n\
             endmodule\n"
        );
        let source = work.path().join("top.v");
        fs::write(&source, &program).expect("the source");
        for (language, vl) in [
            (Language::Verilog2005, "1364-2005"),
            (Language::SystemVerilog, "1800-2017"),
        ] {
            let parsed = language.parse(&program);
            assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
            let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
            if let Some((message, _)) = expected_error {
                assert_eq!(found.diagnostics.len(), 1, "{}", found.render());
                let diagnostic = &found.diagnostics[0];
                assert_eq!(diagnostic.severity, Severity::Error);
                assert_eq!(diagnostic.code, Code::Connection);
                assert!(diagnostic.message.contains(message), "{}", found.render());
            } else {
                assert!(found.diagnostics.is_empty(), "{}", found.render());
            }

            for (simulator, _, version) in &references {
                let icarus = *simulator == "iverilog";
                let flags = reference_flags(simulator, language);
                let (ok, log) =
                    reference_stderr(simulator, &flags, &source, &work.path().join("top.vvp"));
                if let Some((_, message)) = expected_error.filter(|_| icarus) {
                    assert!(
                        !ok && log.contains(message),
                        "{simulator} {version} {vl} {connection}: {log}"
                    );
                } else {
                    assert!(ok, "{simulator} {version} {vl} {connection}: {log}");
                }
            }
        }
    }
}

/// `disable fork` ends every descendant process of the process that runs
/// it, and no other process; `wait fork` blocks the process that runs it
/// until every descendant process has ended (IEEE 1800 clause 9). Icarus
/// Verilog 13.0 and Verilator 5.054 run two programs alike: a `disable
/// fork` in a nested branch ends the two branches below it and leaves its
/// sibling running, and a `wait fork` returns once nothing is left, at
/// once after a `disable fork`. Elaboration holds each statement as it is
/// written. Read as 1364-2005, Icarus Verilog refuses each with
/// `requires SystemVerilog` and Verilator reads each; each is a syntax
/// error here, as the standard gives neither to Verilog-2005.
#[test]
fn disable_fork_and_wait_fork_run_as_the_references_run_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "disable-and-wait-fork");
    // A program, the statements elaboration holds in it, and what both
    // references print, sorted.
    let programs: [(&str, &[&str], &[&str]); 2] = [
        (
            concat!(
                "module top;\n",
                "  int a = 0, b = 0, c = 0;\n",
                "  initial begin\n",
                "    fork\n",
                "      begin #5 a = a + 1; $display(\"t=%0t a=%0d first\", $time, a); end\n",
                "      begin #7 a = a + 10; $display(\"t=%0t a=%0d second\", $time, a); end\n",
                "    join_none\n",
                "    #3 disable fork;\n",
                "    $display(\"t=%0t a=%0d disabled\", $time, a);\n",
                "  end\n",
                "  initial begin\n",
                "    fork\n",
                "      begin #5 b = b + 1; $display(\"t=%0t b=%0d third\", $time, b); end\n",
                "      begin #7 b = b + 10; $display(\"t=%0t b=%0d fourth\", $time, b); end\n",
                "    join_none\n",
                "    wait fork;\n",
                "    $display(\"t=%0t b=%0d waited\", $time, b);\n",
                "  end\n",
                "  initial begin\n",
                "    fork\n",
                "      begin\n",
                "        fork\n",
                "          begin #6 c = c + 100; $display(\"t=%0t c=%0d nested\", $time, c); end\n",
                "          begin #9 c = c + 1000; $display(\"t=%0t c=%0d nested late\", $time, c); end\n",
                "        join_none\n",
                "        #2 disable fork;\n",
                "        $display(\"t=%0t c=%0d nested disabled\", $time, c);\n",
                "      end\n",
                "      begin #8 c = c + 1; $display(\"t=%0t c=%0d sibling\", $time, c); end\n",
                "    join_none\n",
                "    wait fork;\n",
                "    $display(\"t=%0t c=%0d outer waited\", $time, c);\n",
                "    $finish(0);\n",
                "  end\n",
                "endmodule\n",
            ),
            &[
                "#3 disable fork;",
                "wait fork;",
                "#2 disable fork;",
            ],
            &[
                "t=2 c=0 nested disabled",
                "t=3 a=0 disabled",
                "t=5 b=1 third",
                "t=7 b=11 fourth",
                "t=7 b=11 waited",
                "t=8 c=1 outer waited",
                "t=8 c=1 sibling",
            ],
        ),
        (
            concat!(
                "module top;\n",
                "  int n = 0;\n",
                "  initial begin\n",
                "    fork\n",
                "      begin #5 n = n + 1; $display(\"t=%0t n=%0d first\", $time, n); end\n",
                "      begin #7 n = n + 10; $display(\"t=%0t n=%0d second\", $time, n); end\n",
                "    join_none\n",
                "    wait fork;\n",
                "    $display(\"t=%0t n=%0d waited\", $time, n);\n",
                "    fork\n",
                "      begin #5 n = n + 100; $display(\"t=%0t n=%0d third\", $time, n); end\n",
                "    join_none\n",
                "    #3 disable fork;\n",
                "    $display(\"t=%0t n=%0d disabled\", $time, n);\n",
                "    wait fork;\n",
                "    $display(\"t=%0t n=%0d waited after disable\", $time, n);\n",
                "    $finish(0);\n",
                "  end\n",
                "endmodule\n",
            ),
            &["wait fork;", "#3 disable fork;"],
            &[
                "t=10 n=11 disabled",
                "t=10 n=11 waited after disable",
                "t=5 n=1 first",
                "t=7 n=11 second",
                "t=7 n=11 waited",
            ],
        ),
    ];
    for (index, (program, held, expected)) in programs.iter().enumerate() {
        let lowered = lowered_statements(program);
        let text = lowered.join("\n");
        for statement in held.iter() {
            assert!(
                text.contains(statement),
                "elaboration does not hold `{statement}` as it is written: {text}"
            );
        }
        assert!(
            lowered.iter().all(|body| !body.contains("<unsupported>")),
            "{text}"
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            let printed = if *simulator == "iverilog" {
                run_iverilog(&source, work.path(), index)
            } else {
                run_verilator(&source, work.path(), index)
            }
            .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(
                lines(&printed),
                *expected,
                "{simulator} {version} runs `disable fork` and `wait fork` otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {printed}"
            );
        }
    }

    // Read as 1364-2005: Icarus Verilog refuses each statement and
    // Verilator reads it; each is a syntax error here.
    let mut failures = Vec::new();
    for (index, statement) in ["disable fork;", "wait fork;"].iter().enumerate() {
        let program = format!(
            "module top;\n  integer n;\n  initial begin\n    fork begin #5 n = n + 1; end join\n    {statement}\n  end\nendmodule\n"
        );
        let parsed = Language::Verilog2005.parse(&program);
        if parsed.is_ok() {
            failures.push(format!(
                "`{statement}` read as Verilog-2005: iapyx reads it"
            ));
        }
        let source = work.path().join(format!("verilog{index}.v"));
        fs::write(&source, &program).expect("the source");
        for (simulator, _path, version) in &references {
            let model = work.path().join(format!("verilog{index}.vvp"));
            let flags = reference_flags(simulator, Language::Verilog2005);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            if *simulator == "iverilog" {
                if accepted || !printed.contains("requires SystemVerilog.") {
                    failures.push(format!(
                        "`{statement}` read as Verilog-2005: Icarus Verilog {version} reads it \
                         otherwise than docs/elaboration-coverage.md records, which expects \
                         `requires SystemVerilog.`; make the record again: {printed}"
                    ));
                }
                continue;
            }
            if !accepted {
                failures.push(format!(
                    "`{statement}` read as Verilog-2005: Verilator {version} refuses it, where \
                     docs/elaboration-coverage.md records that it reads it: {printed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The nonblocking event trigger `->>` (IEEE 1800 §15.5.1): the event is
/// triggered without blocking the process that runs it, after the delay or
/// event control written before the event when it has one. Verilator
/// 5.054 reads `->> ev;`, `->> #2 ev;` and `->> @(posedge clk) ready;`,
/// and the process goes on at once; the processes waiting on the events
/// resume in the time step of each trigger, where the control does not
/// delay the trigger as it delays a blocking `->`. Icarus Verilog 13.0
/// refuses each `->>`. Neither reads `->> repeat (2) @(posedge clk)
/// ready;`: Verilator reports `Unsupported: repeat event control` and
/// Icarus Verilog `->> with repeat event control is not currently
/// supported`, and elaboration holds it. Read as 1364-2005, Verilator
/// refuses each with a syntax error and Icarus Verilog stops with a fault
/// of the tool. Elaboration holds each trigger as it is written; whether
/// the kernel reads the control as the standard does is for the kernel.
#[test]
fn nonblocking_event_triggers_are_held_where_icarus_refuses_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "nonblocking-trigger");
    let program = concat!(
        "module top;\n",
        "  event ev, ready;\n",
        "  logic clk = 0;\n",
        "  int n = 0, m = 0;\n",
        "  always #5 clk = ~clk;\n",
        "  initial begin\n",
        "    #1;\n",
        "    ->> ev;\n",
        "    n = n + 1;\n",
        "    $display(\"t=%0t n=%0d after ->>\", $time, n);\n",
        "    ->> #2 ev;\n",
        "    n = n + 1;\n",
        "    $display(\"t=%0t n=%0d after ->> #2\", $time, n);\n",
        "    ->> @(posedge clk) ready;\n",
        "    n = n + 1;\n",
        "    $display(\"t=%0t n=%0d after ->> @(posedge clk)\", $time, n);\n",
        "    #20 $display(\"t=%0t n=%0d m=%0d end\", $time, n, m);\n",
        "    $finish(0);\n",
        "  end\n",
        "  initial begin\n",
        "    @(ev) m = m + 1;\n",
        "    $display(\"t=%0t m=%0d ev seen\", $time, m);\n",
        "  end\n",
        "  initial begin\n",
        "    @(ready) m = m + 10;\n",
        "    $display(\"t=%0t m=%0d ready seen\", $time, m);\n",
        "  end\n",
        "endmodule\n",
    );
    let lowered = lowered_statements(program);
    assert!(
        lowered.iter().any(|body| body.contains(concat!(
            "->> ev; n = n + 1; ",
            "$display(\"t=%0t n=%0d after ->>\", $time, n); ",
            "->> #2 ev; n = n + 1; ",
            "$display(\"t=%0t n=%0d after ->> #2\", $time, n); ",
            "->> @(posedge clk) ready; n = n + 1; "
        ))),
        "elaboration does not hold the triggers as they are written: {lowered:?}"
    );
    let source = work.path().join("nonblocking.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _path, version) in &references {
        if *simulator == "iverilog" {
            let error =
                run_iverilog(&source, work.path(), 0).expect_err("Icarus Verilog reads `->>`");
            assert!(
                error.starts_with("iverilog rejected the program")
                    && error.contains("->> is not currently supported.")
                    && error.contains("->> with event control is not currently supported."),
                "Icarus Verilog {version} reads `->>` otherwise than docs/elaboration-coverage.md \
                 records: {error}"
            );
            continue;
        }
        let printed = run_verilator(&source, work.path(), 0)
            .unwrap_or_else(|error| panic!("verilator {version}: {error}"));
        assert_eq!(
            lines(&printed),
            [
                "t=1 m=1 ev seen",
                "t=1 m=11 ready seen",
                "t=1 n=1 after ->>",
                "t=1 n=2 after ->> #2",
                "t=1 n=3 after ->> @(posedge clk)",
                "t=21 n=3 m=11 end",
            ],
            "Verilator {version} reads `->>` otherwise than docs/elaboration-coverage.md \
             records; make the record again: {printed}"
        );
    }

    // The `repeat` control of `->>`, which neither reference reads.
    let repeated = concat!(
        "module top;\n",
        "  event ready;\n",
        "  logic clk = 0;\n",
        "  int n = 0;\n",
        "  always #5 clk = ~clk;\n",
        "  initial begin\n",
        "    #1;\n",
        "    ->> repeat (2) @(posedge clk) ready;\n",
        "    n = n + 1;\n",
        "    $display(\"t=%0t n=%0d after ->> repeat\", $time, n);\n",
        "    #20 $finish(0);\n",
        "  end\n",
        "endmodule\n",
    );
    assert!(
        lowered_statements(repeated)
            .iter()
            .any(|body| body.contains("->> repeat (2) @(posedge clk) ready; n = n + 1;")),
        "elaboration does not hold the repeated trigger as it is written"
    );
    let source = work.path().join("repeated.sv");
    fs::write(&source, repeated).expect("the source");
    for (simulator, _path, version) in &references {
        let model = work.path().join("repeated.vvp");
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
        let expected = if *simulator == "iverilog" {
            "->> with repeat event control is not currently supported."
        } else {
            "Unsupported: repeat event control"
        };
        assert!(
            !accepted && printed.contains(expected),
            "{simulator} {version} reads `->> repeat (2) @(posedge clk) ready;` otherwise than \
             docs/elaboration-coverage.md records, which expects `{expected}`; make the record \
             again: {printed}"
        );
    }

    // The blocking trigger with the same controls, which both references
    // run alike: the process waits for each control before it triggers.
    let blocking = concat!(
        "module top;\n",
        "  event ev, ready;\n",
        "  logic clk = 0;\n",
        "  int n = 0, m = 0;\n",
        "  always #5 clk = ~clk;\n",
        "  initial begin\n",
        "    #1;\n",
        "    -> ev;\n",
        "    n = n + 1;\n",
        "    $display(\"t=%0t n=%0d after ->\", $time, n);\n",
        "    #1 -> ev;\n",
        "    n = n + 1;\n",
        "    $display(\"t=%0t n=%0d after #1 ->\", $time, n);\n",
        "    @(posedge clk) -> ready;\n",
        "    n = n + 1;\n",
        "    $display(\"t=%0t n=%0d after @(posedge clk) ->\", $time, n);\n",
        "    #20 $display(\"t=%0t n=%0d m=%0d end\", $time, n, m);\n",
        "    $finish(0);\n",
        "  end\n",
        "  initial begin\n",
        "    @(ev) m = m + 1;\n",
        "    $display(\"t=%0t m=%0d ev seen\", $time, m);\n",
        "  end\n",
        "  initial begin\n",
        "    @(ready) m = m + 10;\n",
        "    $display(\"t=%0t m=%0d ready seen\", $time, m);\n",
        "  end\n",
        "endmodule\n",
    );
    assert!(
        lowered_statements(blocking)
            .iter()
            .any(|body| body.contains(concat!(
                "-> ev; n = n + 1; ",
                "$display(\"t=%0t n=%0d after ->\", $time, n); ",
                "#1 -> ev; n = n + 1; ",
                "$display(\"t=%0t n=%0d after #1 ->\", $time, n); ",
                "@(posedge clk) -> ready; n = n + 1; "
            ))),
        "elaboration does not hold the blocking triggers as they are written"
    );
    let source = work.path().join("blocking.sv");
    fs::write(&source, blocking).expect("the source");
    for (simulator, _path, version) in &references {
        let printed = if *simulator == "iverilog" {
            run_iverilog(&source, work.path(), 1)
        } else {
            run_verilator(&source, work.path(), 1)
        }
        .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(
            lines(&printed),
            [
                "t=1 m=1 ev seen",
                "t=1 n=1 after ->",
                "t=2 n=2 after #1 ->",
                "t=25 n=3 m=11 end",
                "t=5 m=11 ready seen",
                "t=5 n=3 after @(posedge clk) ->",
            ],
            "{simulator} {version} runs `->` otherwise than docs/elaboration-coverage.md \
             records; make the record again: {printed}"
        );
    }

    // Read as 1364-2005: Verilator refuses each form with a syntax error,
    // and Icarus Verilog stops with a fault of the tool on each; each is a
    // syntax error here.
    let mut failures = Vec::new();
    for (index, statement) in ["->> ev;", "->> #2 ev;", "->> @(posedge en) ev;"]
        .iter()
        .enumerate()
    {
        let program = format!(
            "module top;\n  event ev;\n  reg en;\n  initial begin\n    #1 {statement}\n    $display(\"after\");\n  end\n  initial #10 $finish;\nendmodule\n"
        );
        let parsed = Language::Verilog2005.parse(&program);
        if parsed.is_ok() {
            failures.push(format!(
                "`{statement}` read as Verilog-2005: iapyx reads it"
            ));
        }
        let source = work.path().join(format!("verilog{index}.v"));
        fs::write(&source, &program).expect("the source");
        for (simulator, _path, version) in &references {
            let model = work.path().join(format!("verilog{index}.vvp"));
            let flags = reference_flags(simulator, Language::Verilog2005);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            // Icarus Verilog 13.0 stops with a fault of the tool on `->>`
            // read as 1364-2005, with its `sorry` for a control or with
            // nothing; only its refusal is compared.
            let expected = (*simulator != "iverilog").then_some("syntax error, unexpected '>'");
            if accepted || expected.is_some_and(|expected| !printed.contains(expected)) {
                failures.push(format!(
                    "`{statement}` read as Verilog-2005: {simulator} {version} reads it \
                     otherwise than docs/elaboration-coverage.md records, which expects \
                     `{}`; make the record again: {printed}",
                    expected.unwrap_or("a refusal")
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// An event trigger names a named event (IEEE 1364-2005 §9.7.2; IEEE 1800
/// §15.5.1). `->` and `->>` on a net, a variable or a constant, in the
/// scope of the operand and through a hierarchy, and on a whole array of
/// events, are errors here at the operand. Icarus Verilog 13.0 refuses the
/// first group with `is not a named event`, and gives no verdict on the
/// array, `sorry: event arrays are not supported`. Verilator 5.054 reads
/// the net, the variables and the hierarchical name, warns `REALCVT` on a
/// real and refuses the parameter as one stored to at run time.
/// Elaboration follows the standard and Icarus Verilog, and
/// `elaboration-coverage.md` records the disagreement. A named event, a
/// hierarchical named event and a formal argument of a task declared
/// `event` are read here and by Verilator 5.054; Icarus Verilog 13.0 reads
/// the first two and stops on the formal with a syntax error. An undeclared
/// operand is refused by the three. Read as Verilog-2005, the blocking
/// trigger is refused alike, where Verilator 5.054 reads it as 1364-2005.
#[test]
fn an_event_trigger_on_what_is_no_named_event_is_refused_as_icarus_refuses_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "trigger-operand");
    let changed = "reads an event trigger otherwise than docs/elaboration-coverage.md records; \
                   make the record again";
    let reads = (true, None);
    // The language, the program, how the trigger is written, the error
    // iapyx reports (`None` when it reads it), and whether each reference
    // reads the program, with what it prints (`None` for a bare reading).
    let cases = [
        (
            Language::SystemVerilog,
            concat!(
                "module top;\n",
                "  reg [3:0] x;\n",
                "  initial -> x;\n",
                "endmodule\n",
            ),
            "`-> x;`, `x` a `reg [3:0]`",
            Some("top.sv:3:14: error: `->` requires a named event, found `logic [3:0]`"),
            (false, Some("<x> is not a named event.")),
            reads,
        ),
        (
            Language::SystemVerilog,
            concat!(
                "module top;\n",
                "  wire w;\n",
                "  initial -> w;\n",
                "endmodule\n",
            ),
            "`-> w;`, `w` a `wire`",
            Some("top.sv:3:14: error: `->` requires a named event, found `logic`"),
            (false, Some("<w> is not a named event.")),
            reads,
        ),
        (
            Language::SystemVerilog,
            concat!(
                "module top;\n",
                "  integer n;\n",
                "  initial -> n;\n",
                "endmodule\n",
            ),
            "`-> n;`, `n` an `integer`",
            Some("top.sv:3:14: error: `->` requires a named event, found `integer`"),
            (false, Some("<n> is not a named event.")),
            reads,
        ),
        (
            Language::SystemVerilog,
            concat!(
                "module top;\n",
                "  real r;\n",
                "  initial -> r;\n",
                "endmodule\n",
            ),
            "`-> r;`, `r` a `real`",
            Some("top.sv:3:14: error: `->` requires a named event, found `real`"),
            (false, Some("<r> is not a named event.")),
            (true, Some("REALCVT")),
        ),
        (
            Language::SystemVerilog,
            concat!(
                "module top;\n",
                "  parameter P = 1;\n",
                "  initial -> P;\n",
                "endmodule\n",
            ),
            "`-> P;`, `P` a `parameter`",
            Some("top.sv:3:14: error: `->` requires a named event, found `logic signed [31:0]`"),
            (false, Some("<P> is not a named event.")),
            (false, Some("Storing to parameter variable 'P'")),
        ),
        (
            Language::SystemVerilog,
            concat!(
                "module top;\n",
                "  logic x;\n",
                "  initial ->> x;\n",
                "endmodule\n",
            ),
            "`->> x;`, `x` a `logic`",
            Some("top.sv:3:15: error: `->>` requires a named event, found `logic`"),
            (false, Some("<x> is not a named event.")),
            reads,
        ),
        (
            Language::SystemVerilog,
            concat!(
                "module leaf;\n",
                "  reg x;\n",
                "endmodule\n",
                "module top;\n",
                "  leaf u();\n",
                "  initial -> u.x;\n",
                "endmodule\n",
            ),
            "`-> u.x;`, `u.x` a `reg` of an instance",
            Some("top.sv:6:14: error: `->` requires a named event, found `logic`"),
            (false, Some("<u.x> is not a named event.")),
            reads,
        ),
        (
            Language::SystemVerilog,
            concat!(
                "module leaf;\n",
                "  event x;\n",
                "endmodule\n",
                "module top;\n",
                "  leaf u();\n",
                "  initial -> u.x;\n",
                "endmodule\n",
            ),
            "`-> u.x;`, `u.x` a named event of an instance",
            None,
            reads,
            reads,
        ),
        (
            Language::SystemVerilog,
            concat!(
                "module top;\n",
                "  event e [2];\n",
                "  initial -> e;\n",
                "endmodule\n",
            ),
            "`-> e;`, `e` an array of events",
            Some(
                "top.sv:3:14: error: `->` requires a named event, and `event $ [0:1]` is an \
                 array of them",
            ),
            (false, Some("sorry: event arrays are not supported.")),
            reads,
        ),
        (
            Language::SystemVerilog,
            concat!(
                "module top;\n",
                "  event ev;\n",
                "  task automatic t(input event a);\n",
                "    -> a;\n",
                "  endtask\n",
                "  initial t(ev);\n",
                "endmodule\n",
            ),
            "`-> a;`, `a` a formal argument of a task declared `event`",
            None,
            (false, Some("syntax error")),
            reads,
        ),
        (
            Language::SystemVerilog,
            concat!("module top;\n", "  initial -> nope;\n", "endmodule\n",),
            "`-> nope;`, `nope` declared nowhere",
            Some("top.sv:2:14: error: nothing declares `nope`"),
            (false, Some("event <nope> not found.")),
            (false, Some("Can't find definition of variable: 'nope'")),
        ),
        (
            Language::Verilog2005,
            concat!(
                "module top;\n",
                "  reg [3:0] x;\n",
                "  initial -> x;\n",
                "endmodule\n",
            ),
            "`-> x;`, `x` a `reg [3:0]`, read as Verilog-2005",
            Some("top.sv:3:14: error: `->` requires a named event, found `logic [3:0]`"),
            (false, Some("<x> is not a named event.")),
            reads,
        ),
        (
            Language::Verilog2005,
            concat!(
                "module top;\n",
                "  event ev;\n",
                "  initial -> ev;\n",
                "endmodule\n",
            ),
            "`-> ev;`, read as Verilog-2005",
            None,
            reads,
            reads,
        ),
    ];
    let mut failures = Vec::new();
    for (index, (language, program, written, reported, icarus, verilator)) in
        cases.into_iter().enumerate()
    {
        match (ours(program, language), reported) {
            (Ok(_), None) => {}
            (Err(error), None) => {
                failures.push(format!("{written}: iapyx refuses it: {error}"));
            }
            (Err(error), Some(reported)) if error.contains(reported) => {}
            (Err(error), Some(reported)) => failures.push(format!(
                "{written}: iapyx {changed}, which expects `{reported}`: {error}"
            )),
            (Ok(lines), Some(reported)) => failures.push(format!(
                "{written}: iapyx {changed}, which expects `{reported}`; it reads it: {lines:?}"
            )),
        }
        let source = work.path().join(format!(
            "case{index}.{}",
            if language == Language::Verilog2005 {
                "v"
            } else {
                "sv"
            }
        ));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            let (accepted, printed_of) = if *simulator == "iverilog" {
                icarus
            } else {
                verilator
            };
            let model = work.path().join(format!("case{index}.vvp"));
            let flags = reference_flags(simulator, language);
            let (ran, printed) = reference_stderr(simulator, &flags, &source, &model);
            let as_recorded =
                ran == accepted && printed_of.is_none_or(|text| printed.contains(text));
            if !as_recorded {
                failures.push(format!(
                    "{written} read as {language:?}: {simulator} {version} {changed}, which \
                     expects {}; it printed: {printed}",
                    match (accepted, printed_of) {
                        (true, None) => "to read it".to_owned(),
                        (true, Some(text)) => format!("to read it, printing `{text}`"),
                        (false, text) => format!(
                            "a refusal{}",
                            text.map_or_else(String::new, |text| format!(" printing `{text}`"))
                        ),
                    }
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn an_event_trigger_names_the_element_it_selects_as_the_references_do() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "selected-trigger");
    let sub = "module sub; event e; endmodule\n";
    let watchers = [
        "  always @(u[0].e) begin n0 = n0 + 1; $display(\"t=%0t u0 seen n0=%0d\", $time, n0); end\n",
        "  always @(u[1].e) begin n1 = n1 + 1; $display(\"t=%0t u1 seen n1=%0d\", $time, n1); end\n",
    ];
    let program = |body: &str| {
        format!(
            concat!(
                "{sub}module top;\n",
                "  sub u[2] ();\n",
                "  int n0 = 0, n1 = 0;\n",
                "  {first}",
                "  {second}",
                "  initial begin\n",
                "{body}",
                "    $finish(0);\n",
                "  end\n",
                "endmodule\n",
            ),
            sub = sub,
            first = watchers[0],
            second = watchers[1],
            body = body,
        )
    };
    let instance = program(concat!(
        "    #1 -> u[1].e;\n",
        "    #1 $display(\"t=%0t u0=%0d u1=%0d after -> u[1].e\", $time, n0, n1);\n",
        "    -> u[0].e;\n",
        "    #1 $display(\"t=%0t u0=%0d u1=%0d after -> u[0].e\", $time, n0, n1);\n",
    ));
    let rooted = program(concat!(
        "    #1 -> u[1].e;\n",
        "    #1 $display(\"t=%0t u0=%0d u1=%0d after -> u[1].e\", $time, n0, n1);\n",
        "    -> $root.top.u[0].e;\n",
        "    #1 $display(\"t=%0t u0=%0d u1=%0d after -> $root.top.u[0].e\", $time, n0, n1);\n",
    ));
    let array = concat!(
        "module top;\n",
        "  event e[2];\n",
        "  int n0 = 0, n1 = 0, i = 1;\n",
        "  always @(e[0]) begin n0 = n0 + 1; $display(\"t=%0t e0 seen n0=%0d\", $time, n0); end\n",
        "  always @(e[1]) begin n1 = n1 + 1; $display(\"t=%0t e1 seen n1=%0d\", $time, n1); end\n",
        "  initial begin\n",
        "    #1 -> e[1];\n",
        "    #1 $display(\"t=%0t e0=%0d e1=%0d after -> e[1]\", $time, n0, n1);\n",
        "    -> e[0];\n",
        "    #1 $display(\"t=%0t e0=%0d e1=%0d after -> e[0]\", $time, n0, n1);\n",
        "    ->> #2 e[1];\n",
        "    #1 $display(\"t=%0t e0=%0d e1=%0d after ->> #2 e[1]\", $time, n0, n1);\n",
        "    -> e[i];\n",
        "    #1 $display(\"t=%0t e0=%0d e1=%0d after -> e[i]\", $time, n0, n1);\n",
        "    #2 $display(\"t=%0t e0=%0d e1=%0d end\", $time, n0, n1);\n",
        "    $finish(0);\n",
        "  end\n",
        "endmodule\n",
    );
    let verilog = concat!(
        "module top;\n",
        "  event e[2];\n",
        "  integer n0, n1;\n",
        "  always @(e[0]) begin n0 = n0 + 1; $display(\"t=%0t e0 seen n0=%0d\", $time, n0); end\n",
        "  always @(e[1]) begin n1 = n1 + 1; $display(\"t=%0t e1 seen n1=%0d\", $time, n1); end\n",
        "  initial begin\n",
        "    n0 = 0; n1 = 0;\n",
        "    #1 -> e[1];\n",
        "    #1 $display(\"t=%0t e0=%0d e1=%0d after -> e[1]\", $time, n0, n1);\n",
        "    -> e[0];\n",
        "    #1 $display(\"t=%0t e0=%0d e1=%0d after -> e[0]\", $time, n0, n1);\n",
        "    $finish(0);\n",
        "  end\n",
        "endmodule\n",
    );
    let held = |program: &str, written: &str| {
        let lowered = lowered_statements(program);
        assert!(
            lowered.iter().any(|body| body.contains(written)),
            "elaboration does not hold `{written}` as it is written: {lowered:?}"
        );
    };
    held(array, "after -> e[1]\", $time, n0, n1); -> e[0]; ");
    held(array, "after -> e[0]\", $time, n0, n1); ->> #2 e[1]; ");
    held(array, "after ->> #2 e[1]\", $time, n0, n1); -> e[i]; ");
    held(&instance, "after -> u[1].e\", $time, n0, n1); -> u[0].e; ");
    held(
        &rooted,
        "after -> u[1].e\", $time, n0, n1); -> $root.top.u[0].e; ",
    );
    let parsed = Language::Verilog2005.parse(verilog);
    assert!(parsed.is_ok(), "{}", parsed.render("top.v"));

    let compare = |index: usize,
                   name: &str,
                   program: &str,
                   as_verilog: bool,
                   refusal: Option<&str>,
                   expected: &[&str]| {
        let source = work
            .path()
            .join(format!("{name}.{}", if as_verilog { "v" } else { "sv" }));
        fs::write(&source, program).expect("the source");
        let generation = if as_verilog { "-g2005" } else { "-g2012" };
        for (simulator, _path, version) in &references {
            let printed = match (*simulator, refusal) {
                ("iverilog", Some(refusal)) => {
                    let error = run_iverilog_as(generation, &source, work.path(), index)
                        .expect_err("Icarus Verilog reads the program");
                    assert!(
                        error.starts_with("iverilog rejected the program")
                            && error.contains(refusal),
                        "Icarus Verilog {version} reads `{name}` otherwise than \
                         docs/elaboration-coverage.md records, which expects `{refusal}`; make \
                         the record again: {error}"
                    );
                    continue;
                }
                ("iverilog", None) => run_iverilog_as(generation, &source, work.path(), index),
                _ => run_verilator_as(
                    as_verilog.then_some("1364-2005"),
                    &source,
                    work.path(),
                    index,
                ),
            }
            .unwrap_or_else(|error| panic!("{simulator} {version} reads `{name}`: {error}"));
            assert_eq!(
                lines(&printed),
                expected,
                "{simulator} {version} runs `{name}` otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {printed}"
            );
        }
    };
    let event_arrays = "sorry: event arrays are not supported.";
    compare(
        0,
        "array",
        array,
        false,
        Some(event_arrays),
        &[
            "t=1 e1 seen n1=1",
            "t=2 e0 seen n0=1",
            "t=2 e0=0 e1=1 after -> e[1]",
            "t=3 e0=1 e1=1 after -> e[0]",
            "t=3 e1 seen n1=2",
            "t=4 e0=1 e1=2 after ->> #2 e[1]",
            "t=4 e1 seen n1=3",
            "t=5 e0=1 e1=3 after -> e[i]",
            "t=7 e0=1 e1=3 end",
        ],
    );
    compare(
        1,
        "instance",
        &instance,
        false,
        None,
        &[
            "t=1 u1 seen n1=1",
            "t=2 u0 seen n0=1",
            "t=2 u0=0 u1=1 after -> u[1].e",
            "t=3 u0=1 u1=1 after -> u[0].e",
        ],
    );
    compare(
        2,
        "rooted",
        &rooted,
        false,
        Some("syntax error"),
        &[
            "t=1 u1 seen n1=1",
            "t=2 u0 seen n0=1",
            "t=2 u0=0 u1=1 after -> u[1].e",
            "t=3 u0=1 u1=1 after -> $root.top.u[0].e",
        ],
    );
    compare(
        3,
        "verilog",
        verilog,
        true,
        Some(event_arrays),
        &[
            "t=1 e1 seen n1=1",
            "t=2 e0 seen n0=1",
            "t=2 e0=0 e1=1 after -> e[1]",
            "t=3 e0=1 e1=1 after -> e[0]",
        ],
    );
}

/// A delay of one value that is an expression prints in the parentheses
/// `delay_control` gives it (IEEE 1364-2005 A.2.2.3; IEEE 1800-2017
/// A.2.2.3): `delay_value` is a name, a number or a `min:typ:max`, and any
/// other expression is a delay only in parentheses. Both references refuse
/// the text the tree printed for `#(r + b) r = 1;` before, `#r + b r = 1;`,
/// and read each delay as it is printed now, of a statement and inside a
/// blocking and a nonblocking assignment. The delay of a `->>` prints the
/// same way: both refuse it without the parentheses, Verilator 5.054 reads
/// it with them, and Icarus Verilog 13.0 refuses every `->>`.
#[test]
fn a_delay_that_is_an_expression_is_printed_in_parentheses_as_the_references_read_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "delay-text");
    let declarations = concat!(
        "  reg r, b;\n",
        "  reg [3:0] a;\n",
        "  reg [7:0] m [1:0];\n",
        "  integer t;\n",
        "  event e;\n",
        "  parameter [7:0] P = 8'd5;\n",
        "  function [7:0] f;\n",
        "    input [7:0] x;\n",
        "    f = x;\n",
        "  endfunction\n",
    );
    let module = |body: &str| format!("module top;\n{declarations}{body}endmodule\n");
    let block = |statements: &[&str]| {
        statements
            .iter()
            .fold(String::from("  initial begin\n"), |block, statement| {
                format!("{block}    {statement}\n")
            })
            + "  end\n"
    };
    // Where a reference reads `source` as `language`, and whether it does.
    let read = |name: &str, language: Language, source: &str| {
        let path = work.path().join(format!(
            "{name}.{}",
            if language.is_systemverilog() {
                "sv"
            } else {
                "v"
            }
        ));
        fs::write(&path, source).expect("the source");
        references
            .iter()
            .map(|(simulator, _path, version)| {
                let model = work.path().join(format!("{name}.vvp"));
                let flags = reference_flags(simulator, language);
                let (accepted, output) = reference_stderr(simulator, &flags, &path, &model);
                (*simulator, version, accepted, output)
            })
            .collect::<Vec<_>>()
    };
    // Each delay as it is written, and as the design prints it.
    let verilog: &[(&str, &str)] = &[
        ("#(r + b) r = 1;", "#(r + b) r = 1;"),
        ("#(8'd5) r = 1;", "#(8'd5) r = 1;"),
        ("#(4'b1x) r = 1;", "#(4'b001x) r = 1;"),
        ("#(-1) r = 1;", "#(-1) r = 1;"),
        ("#(\"a\") r = 1;", "#(\"a\") r = 1;"),
        ("#(a[0]) r = 1;", "#(a[0]) r = 1;"),
        ("#(a[3:0]) r = 1;", "#(a[3:0]) r = 1;"),
        ("#(m[1]) r = 1;", "#(m[1]) r = 1;"),
        ("#({r, b}) r = 1;", "#({r, b}) r = 1;"),
        ("#(f(2)) r = 1;", "#(f(2)) r = 1;"),
        ("#((r ? 1 : 2)) r = 1;", "#(r ? 1 : 2) r = 1;"),
        ("#(2147483648) r = 1;", "#(32'sd2147483648) r = 1;"),
        ("#P r = 1;", "#P r = 1;"),
        ("#5 r = 1;", "#5 r = 1;"),
        ("#1.5 r = 1;", "#1.5 r = 1;"),
        ("#t r = 1;", "#t r = 1;"),
        ("#(1:2:3) r = 1;", "#(1:2:3) r = 1;"),
        ("r = #(r + b) b;", "r = #(r + b) b;"),
        ("r <= #(r + b) b;", "r <= #(r + b) b;"),
        ("r = #5 b;", "r = #5 b;"),
    ];
    let systemverilog: &[(&str, &str)] = &[
        ("#(r + b) r = 1;", "#(r + b) r = 1;"),
        ("#1ns r = 1;", "#1ns r = 1;"),
        ("#(1.5ns) r = 1;", "#1.5ns r = 1;"),
        ("#('1) r = 1;", "#('1) r = 1;"),
        ("r = #(r + b) b;", "r = #(r + b) b;"),
        ("r <= #(r + b) b;", "r <= #(r + b) b;"),
    ];
    // The text of each statement of the first process of `source`, read
    // as `language`.
    fn printed(language: Language, source: &str) -> Vec<String> {
        let parsed = language.parse(source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete());
        let top = found.design.roots()[0];
        found
            .design
            .processes_of(top)
            .filter_map(|process| match &found.design.process(process).kind {
                ProcessKind::Procedural { body, .. } => Some(*body),
                _ => None,
            })
            .flat_map(|body| match &found.design.stmt(body).kind {
                StmtKind::Block { stmts, .. } => stmts.to_vec(),
                _ => vec![body],
            })
            .map(|stmt| found.design.stmt_text(stmt))
            .collect()
    }
    for (name, language, cases) in [
        ("verilog", Language::Verilog2005, verilog),
        ("systemverilog", Language::SystemVerilog, systemverilog),
    ] {
        let written: Vec<&str> = cases.iter().map(|(written, _)| *written).collect();
        let expected: Vec<&str> = cases.iter().map(|(_, printed)| *printed).collect();
        assert_eq!(
            printed(language, &module(&block(&written))),
            expected,
            "elaboration prints the delays otherwise than pinned, read as {language:?}"
        );
        let source = module(&block(&expected));
        for (simulator, version, accepted, output) in read(name, language, &source) {
            assert!(
                accepted,
                "{simulator} {version} refuses a delay of an expression as printed:\n{source}{output}"
            );
        }
    }

    // The delay of a `->>`, which Icarus Verilog 13.0 refuses with or
    // without the parentheses of the delay.
    let triggers = ["->> #(r + b) e;", "->> #5 e;"];
    assert_eq!(
        printed(Language::SystemVerilog, &module(&block(&triggers))),
        triggers
    );
    for (simulator, version, accepted, output) in read(
        "trigger",
        Language::SystemVerilog,
        &module(&block(&triggers)),
    ) {
        if simulator == "iverilog" {
            assert!(
                !accepted,
                "Icarus Verilog {version} reads `->>`, which docs/elaboration-coverage.md \
                 records that it refuses: {output}"
            );
        } else {
            assert!(
                accepted,
                "verilator {version} refuses the delays of a `->>` as printed: {output}"
            );
        }
    }

    // Without the parentheses, as the tree printed each before: a syntax
    // error for both references.
    let bare = [
        (Language::Verilog2005, "#r + b r = 1;"),
        (Language::Verilog2005, "#8'd5 r = 1;"),
        (Language::Verilog2005, "#-1 r = 1;"),
        (Language::Verilog2005, "r = #r + b b;"),
        (Language::SystemVerilog, "->> #r + b e;"),
    ];
    for (index, (language, statement)) in bare.into_iter().enumerate() {
        let source = module(&block(&[statement]));
        for (simulator, version, accepted, output) in
            read(&format!("bare{index}"), language, &source)
        {
            assert!(
                !accepted && output.contains("syntax error"),
                "`{statement}`: {simulator} {version} reads a delay of an expression without \
                 its parentheses, where both refuse it: {output}"
            );
        }
    }
}

/// A program whose delays stand without parentheses, or, `written_out`, with
/// the delay each reference reads there in its parentheses.
fn bare_delay_program(language: Language, written_out: bool) -> String {
    let mut statements = vec![
        ("q <= #8'd5;", "q <= #(8) 'd5;"),
        ("q <= #D (x & y);", "q <= #(D) (x & y);"),
        ("q <= #D -x;", "q <= #(D) (-x);"),
        ("q <= #1 'b0;", "q <= #(1) 'b0;"),
        ("q = #D (x);", "q = #(D) (x);"),
        ("q <= #D ~^z;", "q <= #(D) (~^z);"),
        ("q <= #1.5 -x;", "q <= #(1.5) (-x);"),
        ("#D {q, z} = 9'd6;", "#(D) {q, z} = 9'd6;"),
        ("#D -> e;", "#(D) -> e;"),
    ];
    if language.is_systemverilog() {
        statements.extend([
            ("q <= #3ns -x;", "q <= #(3ns) (-x);"),
            ("#D ++q;", "#(D) ++q;"),
            ("q <= #D '1;", "q <= #(D) '1;"),
            ("#1 --q;", "#(1) --q;"),
        ]);
    }
    let mut text = String::from(concat!(
        "`timescale 1ns/1ns\n",
        "module top;\n",
        "  parameter D = 2;\n",
        "  reg x, y, z;\n",
        "  reg [7:0] q;\n",
        "  event e;\n",
        "  wire w, g;\n",
    ));
    text.push_str(if written_out {
        "  assign #(D) w = -x;\n  and #(D) (g, x, y);\n"
    } else {
        "  assign #D w = -x;\n  and #D (g, x, y);\n"
    });
    text.push_str(concat!(
        "  always @(q) if ($time > 0) $display(\"q %0d %0d\", $time, q);\n",
        "  always @(w) if ($time > 0) $display(\"w %0d %b\", $time, w);\n",
        "  always @(g) if ($time > 0) $display(\"g %0d %b\", $time, g);\n",
        "  always @(e) $display(\"e %0d\", $time);\n",
        "  initial begin\n",
        "    x = 1;\n    y = 1;\n    z = 1;\n",
    ));
    for (bare, parenthesized) in statements {
        let statement = if written_out { parenthesized } else { bare };
        // Each statement ends before the next starts.
        text.push_str(&format!("    {statement}\n    #20;\n"));
    }
    text.push_str("    $finish(0);\n  end\nendmodule\n");
    text
}

/// A delay without parentheses is a `delay_value`, a number or a name that is
/// complete by itself (IEEE 1364-2005 A.2.2.3; IEEE 1800-2017 A.2.2.3), so
/// what follows it is the value, the terminals or the statement: `q <= #D -x;`
/// assigns `-x`, and `q <= #8'd5;` assigns `'d5` after 8. Both references run
/// each form so, and elaboration reads it as it reads the delay in its
/// parentheses.
#[test]
fn an_operand_after_a_bare_delay_is_read_as_the_references_read_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "bare-delay");
    // What each statement prints, the statements 20 apart after the time the
    // one before took itself: the first at 0, `q = #D (x);` at 80.
    let verilog = [
        "w 2 1",
        "g 2 1",
        "q 8 5",
        "q 22 1",
        "q 42 255",
        "q 61 0",
        "q 82 1",
        "q 104 0",
        "q 124 255",
        "q 144 3",
        "e 166",
    ];
    let systemverilog = ["q 189 255", "q 208 0", "q 230 255", "q 249 254"];
    for (index, language, more) in [
        (0, Language::Verilog2005, &[][..]),
        (1, Language::SystemVerilog, &systemverilog[..]),
    ] {
        let source = bare_delay_program(language, false);
        assert_eq!(
            lowered_statements_as(language, &source),
            lowered_statements_as(language, &bare_delay_program(language, true)),
            "read as {language:?}"
        );
        let expected = lines(&[&verilog[..], more].concat().join("\n"));
        let path = work.path().join(format!("case{index}.sv"));
        fs::write(&path, &source).expect("the source");
        let (icarus, verilator) = if language.is_systemverilog() {
            ("-g2012", None)
        } else {
            ("-g2005", Some("1364-2005"))
        };
        let path = path.as_path();
        for (simulator, _path, version) in &references {
            let ran = if *simulator == "iverilog" {
                run_iverilog_as(icarus, path, work.path(), index)
            } else {
                run_verilator_as(verilator, path, work.path(), index)
            };
            let printed = ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(lines(&printed), expected, "{simulator} {version}: {source}");
        }
    }
}

/// An expression is a delay only in parentheses (IEEE 1364-2005 A.2.2.3;
/// IEEE 1800-2017 A.2.2.3). Both references refuse each form of the first
/// list and the parser reports it. They part on an unsized number and a
/// hierarchical name, which `delay_value` does not hold: Icarus Verilog 13.0
/// refuses them, as the parser does, and Verilator 5.054 reads them. A name
/// in a package is a `ps_identifier`, which `delay_value` holds, and the
/// parser reads it where both references refuse it. `docs/syntax.md` records
/// the disagreements.
#[test]
fn a_bare_delay_that_is_no_delay_value_is_refused_as_the_references_refuse_it() {
    use Language::{SystemVerilog, Verilog2005};
    let references = references();
    let work = Scratch::new("iapyx-elab", "refused-delay");
    let module = |language: Language, item: &str| {
        let package = if language.is_systemverilog() {
            "package pk;\n  parameter P = 3;\nendpackage\n"
        } else {
            ""
        };
        format!(
            "{package}module top;\n  parameter D = 2;\n  reg q, x, y, clk;\n  \
             reg [3:0] a;\n  integer t;\n  event e;\n  wire o;\n  \
             function [7:0] f;\n    input [7:0] v;\n    f = v;\n  endfunction\n  \
             {item}\nendmodule\n"
        )
    };
    // The item, whether the parser reads it, and whether Icarus Verilog and
    // Verilator do.
    let mut forms: Vec<(Language, String, bool, bool, bool)> = Vec::new();
    for delay in [
        "#x + y",
        "#1 + 2",
        "#-1",
        "#!x",
        "#\"a\"",
        "#a[0]",
        "#a[3:0]",
        "#{x, y}",
        "#f(2)",
        "#$time",
        "#x ? 1 : 2",
        "#8'd5",
        "#4'b1x",
    ] {
        for item in [
            format!("initial {delay} q = 1;"),
            format!("initial q <= {delay} x;"),
        ] {
            forms.push((Verilog2005, item, false, false, false));
        }
    }
    for item in [
        "wire #D + 1 w;",
        "wire #8'd5 w;",
        "wire #1:2:3 w;",
        "assign #D + 1 o = x;",
        "assign #8'd5 o = x;",
        "and #D + 1 g (o, x, y);",
        "and #8'd5 g (o, x, y);",
        "and #1:2:3 g (o, x, y);",
    ] {
        forms.push((Verilog2005, item.to_owned(), false, false, false));
    }
    // Icarus Verilog 13.0 refuses every `->>` and every clocking block, so
    // Verilator alone answers for the delay in these.
    for item in [
        "initial ->> #D + 1 e;",
        "initial ->> #8'd5 e;",
        "clocking cb @(posedge clk); input #D + 1 x; endclocking",
        "clocking cb @(posedge clk); input #8'd5 x; endclocking",
        "clocking cb @(posedge clk); input #-1 x; endclocking",
    ] {
        forms.push((SystemVerilog, item.to_owned(), false, false, false));
    }
    forms.push((
        SystemVerilog,
        "clocking cb @(posedge clk); input #1step x; output #D q; endclocking".to_owned(),
        true,
        false,
        true,
    ));
    for (language, item) in [
        (Verilog2005, "initial #'d5 q = 1;"),
        (Verilog2005, "initial #top.t q = 1;"),
        (SystemVerilog, "initial #'1 q = 1;"),
    ] {
        forms.push((language, item.to_owned(), false, false, true));
    }
    forms.push((
        SystemVerilog,
        "initial #pk::P q = 1;".to_owned(),
        true,
        false,
        false,
    ));

    let mut failures = Vec::new();
    for (index, (language, item, here, icarus, verilator)) in forms.iter().enumerate() {
        let source = module(*language, item);
        let parsed = language.parse(&source);
        if parsed.is_ok() != *here {
            failures.push(format!(
                "`{item}`: the parser {} it: {}",
                if *here { "refuses" } else { "reads" },
                parsed.render("top.sv")
            ));
        }
        let path = work.path().join(format!("form{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _path, version) in &references {
            let flags = reference_flags(simulator, *language);
            let model = work.path().join("form.vvp");
            let (accepted, output) = reference_stderr(simulator, &flags, &path, &model);
            let reads = if *simulator == "iverilog" {
                *icarus
            } else {
                *verilator
            };
            if accepted != reads || !reads && !output.contains("syntax error") {
                failures.push(format!(
                    "`{item}`: {simulator} {version} was recorded to {} it: {output}",
                    if reads { "read" } else { "refuse" }
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// An instance of a user-defined primitive takes a drive strength and a
/// `delay2` before its instances (IEEE 1364-2005 A.5; IEEE 1800-2017 A.5
/// `udp_instantiation`): a `delay_value` without parentheses, or one or two
/// expressions in parentheses, each possibly a `min:typ:max`. Both
/// references read a number and a real as the bare delay, one or two values
/// in parentheses, and several instances under the one delay. They disagree
/// on a name as the delay, which Icarus Verilog 13.0 refuses and Verilator
/// 5.054 reads, and on an instance without a name, which Icarus Verilog
/// reads and Verilator refuses: the parser reads both, as the grammar does.
/// Both references refuse a drive strength and a `min:typ:max`, which the
/// grammar gives the instantiation and the parser reads, and both refuse a
/// delay that is an expression without parentheses, which the parser
/// reports. `docs/syntax.md` records the disagreements.
#[test]
fn the_delay_and_the_strength_of_a_primitive_instance_are_read_as_the_references_read_them() {
    use Language::{SystemVerilog, Verilog2005};
    let references = references();
    let work = Scratch::new("iapyx-elab", "primitive-delay");
    let module = |language: Language, item: &str| {
        let package = if language.is_systemverilog() {
            "package pk;\n  parameter P = 3;\nendpackage\n"
        } else {
            ""
        };
        format!(
            "{package}primitive ud (o, x, y);\n  output o;\n  input x, y;\n  table\n    \
             0 0 : 0;\n    1 1 : 1;\n  endtable\nendprimitive\nmodule top;\n  \
             parameter d = 1;\n  wire o, o2, x, y;\n  \
             {item}\n  wire tail;\nendmodule\n"
        )
    };
    // The instantiation, whether the parser reads it, and whether Icarus
    // Verilog and Verilator do. The verdicts are the same in both languages.
    let forms = [
        ("ud #1 u1 (o, x, y);", true, true, true),
        ("ud #1.5 u1 (o, x, y);", true, true, true),
        ("ud #d u1 (o, x, y);", true, false, true),
        ("ud #1 u1 (o, x, y), u2 (o2, x, y);", true, true, true),
        ("ud #1 (o, x, y);", true, true, false),
        ("ud #(1) u1 (o, x, y);", true, true, true),
        ("ud #(1, 2) u1 (o, x, y);", true, true, true),
        ("ud #(1:2:3) u1 (o, x, y);", true, false, false),
        ("ud #(1:2:3, 4:5:6) u1 (o, x, y);", true, false, false),
        ("ud (strong0, strong1) u1 (o, x, y);", true, false, false),
        ("ud (strong0, strong1) #1 u1 (o, x, y);", true, false, false),
        (
            "ud (strong0, strong1) #(1, 2) u1 (o, x, y);",
            true,
            false,
            false,
        ),
        ("ud #1+1 u1 (o, x, y);", false, false, false),
        ("ud #-1 u1 (o, x, y);", false, false, false),
        ("ud #8'd5 u1 (o, x, y);", false, false, false),
        ("ud #1:2:3 u1 (o, x, y);", false, false, false),
    ];
    let mut all: Vec<(Language, String, bool, bool, bool)> = Vec::new();
    for language in [Verilog2005, SystemVerilog] {
        for (item, here, icarus, verilator) in forms {
            all.push((language, item.to_owned(), here, icarus, verilator));
        }
    }
    // A `ps_identifier` is a `delay_value` of IEEE 1800, which both
    // references refuse, as they refuse it before a statement.
    all.push((
        SystemVerilog,
        "ud #pk::P u1 (o, x, y);".to_owned(),
        true,
        false,
        false,
    ));

    let mut failures = Vec::new();
    for (index, (language, item, here, icarus, verilator)) in all.iter().enumerate() {
        let source = module(*language, item);
        let parsed = language.parse(&source);
        if parsed.is_ok() != *here {
            failures.push(format!(
                "`{item}`: the parser {} it: {}",
                if *here { "refuses" } else { "reads" },
                parsed.render("top.sv")
            ));
        }
        let path = work.path().join(format!("form{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _path, version) in &references {
            let flags = reference_flags(simulator, *language);
            let model = work.path().join("form.vvp");
            let (accepted, output) = reference_stderr(simulator, &flags, &path, &model);
            let reads = if *simulator == "iverilog" {
                *icarus
            } else {
                *verilator
            };
            if accepted != reads || !reads && !output.contains("syntax error") {
                failures.push(format!(
                    "`{item}`: {simulator} {version} was recorded to {} it: {output}",
                    if reads { "read" } else { "refuse" }
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A unary operator applies to a primary (IEEE 1364-2005 A.8.3, A.8.4;
/// IEEE 1800-2017 A.8.3, A.8.4), so a unary expression as the operand of
/// a unary operator prints in parentheses: `q = -(-1);`. Before, the tree
/// printed the two operators with nothing between them, `q = - -1;`,
/// which Icarus Verilog 13.0 refuses with a syntax error and Verilator
/// 5.054 reads. Both references read the text as it is printed now, read
/// as 1364-2005 and as IEEE 1800: every unary operator over a unary
/// expression, at any depth, inside a binary expression, and a primary as
/// the operand of a unary operator, which prints as before. Elaboration
/// reads each text without the parentheses, as Verilator does, and prints
/// it with them.
#[test]
fn a_unary_operator_over_a_unary_expression_is_printed_in_parentheses_as_the_references_read_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "unary-text");
    let declarations = "  reg [3:0] q, a, b;\n  real r;\n";
    let module = |body: &str| format!("module top;\n{declarations}{body}endmodule\n");
    let block = |statements: &[&str]| {
        statements
            .iter()
            .fold(String::from("  initial begin\n"), |block, statement| {
                format!("{block}    {statement}\n")
            })
            + "  end\n"
    };
    // Where a reference reads `source` as `language`, and whether it does.
    let read = |name: &str, language: Language, source: &str| {
        let path = work.path().join(format!(
            "{name}.{}",
            if language.is_systemverilog() {
                "sv"
            } else {
                "v"
            }
        ));
        fs::write(&path, source).expect("the source");
        references
            .iter()
            .map(|(simulator, _path, version)| {
                let model = work.path().join(format!("{name}.vvp"));
                let flags = reference_flags(simulator, language);
                let (accepted, output) = reference_stderr(simulator, &flags, &path, &model);
                (*simulator, version, accepted, output)
            })
            .collect::<Vec<_>>()
    };
    // The text of each statement of the first process of `source`, read
    // as `language`.
    fn printed(language: Language, source: &str) -> Vec<String> {
        let parsed = language.parse(source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete());
        let top = found.design.roots()[0];
        found
            .design
            .processes_of(top)
            .filter_map(|process| match &found.design.process(process).kind {
                ProcessKind::Procedural { body, .. } => Some(*body),
                _ => None,
            })
            .flat_map(|body| match &found.design.stmt(body).kind {
                StmtKind::Block { stmts, .. } => stmts.to_vec(),
                _ => vec![body],
            })
            .map(|stmt| found.design.stmt_text(stmt))
            .collect()
    }
    // Each expression as it is written, and as the design prints it.
    let cases: &[(&str, &str)] = &[
        ("q = -(-1);", "q = -(-1);"),
        ("r = -(+2.5);", "r = -(+2.5);"),
        ("q = ~(~a);", "q = ~(~a);"),
        ("q = &(~a);", "q = &(~a);"),
        ("q = -(-(-a));", "q = -(-(-a));"),
        ("q = +(-a);", "q = +(-a);"),
        ("q = !(!a);", "q = !(!a);"),
        ("q = |(~a);", "q = |(~a);"),
        ("q = ^(-a);", "q = ^(-a);"),
        ("q = ~&(-a);", "q = ~&(-a);"),
        ("q = ~|(-a);", "q = ~|(-a);"),
        ("q = ~^(-a);", "q = ~^(-a);"),
        ("r = -(!q);", "r = -(!q);"),
        ("q = ~(-1);", "q = ~(-1);"),
        ("q = ~(&(-a));", "q = ~(&(-a));"),
        ("q = a + -(-1);", "q = a + -(-1);"),
        ("q = a - -1;", "q = a - -1;"),
        ("q = a & &b;", "q = a & &b;"),
        ("q = a ** -1;", "q = a ** -1;"),
        ("q = -a ** b;", "q = -a ** b;"),
        ("q = -a[0];", "q = -a[0];"),
        ("q = -{a, b};", "q = -{a, b};"),
    ];
    for (name, language) in [
        ("verilog", Language::Verilog2005),
        ("systemverilog", Language::SystemVerilog),
    ] {
        let written: Vec<&str> = cases.iter().map(|&(written, _)| written).collect();
        let expected: Vec<&str> = cases.iter().map(|&(_, printed)| printed).collect();
        assert_eq!(
            printed(language, &module(&block(&written))),
            expected,
            "elaboration prints a unary operator over a unary expression otherwise than \
             pinned, read as {language:?}"
        );
        let source = module(&block(&expected));
        for (simulator, version, accepted, output) in read(name, language, &source) {
            assert!(
                accepted,
                "{simulator} {version} refuses a unary operator over a unary expression as \
                 printed:\n{source}{output}"
            );
        }
    }

    // Without the parentheses, as the tree printed each before: Icarus
    // Verilog refuses each with a syntax error, where Verilator reads it.
    // Elaboration reads each too, and prints it with the parentheses.
    let bare: &[(&str, &str)] = &[
        ("q = - -1;", "q = -(-1);"),
        ("r = - +2.5;", "r = -(+2.5);"),
        ("q = ~ ~a;", "q = ~(~a);"),
        ("q = ! !a;", "q = !(!a);"),
        ("q = & -1;", "q = &(-1);"),
        ("r = - !q;", "r = -(!q);"),
        ("q = ~ -1;", "q = ~(-1);"),
    ];
    for (name, language) in [
        ("verilog", Language::Verilog2005),
        ("systemverilog", Language::SystemVerilog),
    ] {
        for (index, (statement, parenthesized)) in bare.iter().enumerate() {
            let source = module(&block(&[statement]));
            assert_eq!(printed(language, &source), [*parenthesized], "{statement}");
            for (simulator, version, accepted, output) in
                read(&format!("{name}bare{index}"), language, &source)
            {
                if simulator == "iverilog" {
                    assert!(
                        !accepted && output.contains("syntax error"),
                        "`{statement}` read as {language:?}: Icarus Verilog {version} reads a \
                         unary operator over a unary expression without its parentheses, which \
                         it refuses: {output}"
                    );
                } else {
                    assert!(
                        accepted,
                        "`{statement}` read as {language:?}: verilator {version} refuses a \
                         unary operator over a unary expression without its parentheses, which \
                         it reads: {output}"
                    );
                }
            }
        }
    }
}

/// A string literal is a primary (IEEE 1364-2005 A.8.4; IEEE 1800-2017
/// A.8.4), and any operator takes one as an operand and reads it as the one
/// number of its characters, eight bits each (IEEE 1800-2017 §5.9, §11.10).
/// Elaboration read the operator with the literal on its right alone: with
/// the literal on its left, and under a unary operator, the operator was
/// reported as not elaborated yet. Both references read every form, read
/// as 1364-2005 and as IEEE 1800, and print the same for it as for the
/// operator over the sized number of the literal's characters, `8'd97` for
/// `"a"`. Elaboration prints what they print where the operands are
/// constants, and lowers each statement over variables to the text it is
/// written as.
#[test]
fn an_operator_reads_a_string_literal_on_its_left_as_the_references_read_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "string-operand");
    // An expression of constants with a string literal as an operand, and
    // its value: `P` is `"abc"` in 24 bits and `Q` is 5.
    let constants: &[(&str, &str, u32)] = &[
        ("add", "\"a\" + P", 6_382_276),
        ("eq", "\"abc\" == P", 1),
        ("lt", "\"abc\" < P", 0),
        ("gt", "\"abd\" > P", 1),
        ("land", "\"a\" && P", 1),
        ("neg", "-\"a\"", 159),
        ("plus", "+\"a\"", 97),
        ("not", "~\"a\"", 158),
        ("lnot", "!\"a\"", 0),
        ("rand", "&\"a\"", 0),
        ("chain", "\"a\" + P + Q", 6_382_281),
        ("both", "\"a\" + \"b\"", 195),
        ("shift", "\"ab\" << 4", 5664),
        // Three characters of eight bits each sum in eight bits.
        ("wrap", "{\"a\" + \"z\" + \"z\"}", 85),
    ];
    // An assignment over variables: what it assigns to, its right-hand side
    // with string literals, the same with each literal written as the sized
    // number of its characters, and the value assigned: `v` is `"abc"` and
    // `w` is 5, in 24 bits each.
    let assignments: &[(&str, &str, &str, &str, u32)] = &[
        ("right_add", "y", "v + \"a\"", "v + 8'd97", 6_382_276),
        ("right_eq", "b", "v == \"abc\"", "v == 24'd6382179", 1),
        ("add", "y", "\"a\" + v", "8'd97 + v", 6_382_276),
        ("eq", "b", "\"abc\" == v", "24'd6382179 == v", 1),
        ("lt", "b", "\"abc\" < v", "24'd6382179 < v", 0),
        ("gt", "b", "\"abd\" > v", "24'd6382180 > v", 1),
        ("land", "b", "\"a\" && v", "8'd97 && v", 1),
        ("neg", "y", "-\"a\"", "-8'd97", 16_777_119),
        ("plus", "y", "+\"a\"", "+8'd97", 97),
        ("not", "y", "~\"a\"", "~8'd97", 16_777_118),
        ("lnot", "b", "!\"a\"", "!8'd97", 0),
        ("rand", "b", "&\"a\"", "&8'd97", 0),
        ("chain", "y", "\"a\" + v + w", "8'd97 + v + w", 6_382_281),
        ("both", "y", "\"a\" + \"b\"", "8'd97 + 8'd98", 195),
        ("shift", "y", "\"ab\" << 4", "16'd24930 << 4", 398_880),
        (
            "wrap",
            "y",
            "{\"a\" + \"z\" + \"z\"}",
            "{8'd97 + 8'd122 + 8'd122}",
            85,
        ),
    ];
    // What is assigned beside `target`, for the number form.
    let twin = |target: &str| if target == "y" { "z" } else { "c" };
    let mut program = String::from(
        "module top;\n  parameter [23:0] P = \"abc\";\n  parameter [7:0] Q = 5;\n  \
         reg [23:0] v, w, y, z;\n  reg b, c;\n  initial begin\n",
    );
    // A probe elaboration prints as well: `%m` marks it.
    for (label, expression, _) in constants {
        program.push_str(&format!(
            "    $display(\"%m {label} %0d\", {expression});\n"
        ));
    }
    program.push_str("    v = \"abc\";\n    w = 5;\n");
    for (label, target, literal, number, _) in assignments {
        let twin = twin(target);
        program.push_str(&format!(
            "    {target} = {literal};\n    {twin} = {number};\n    \
             $display(\"{label} %0d %0d\", {target}, {twin});\n"
        ));
    }
    program.push_str("  end\nendmodule\n");

    let mut probes: Vec<String> = constants
        .iter()
        .map(|(label, _, value)| format!("top {label} {value}"))
        .collect();
    probes.sort();
    // With the literal and with its number, each reference prints one value.
    let mut printed = probes.clone();
    printed.extend(
        assignments
            .iter()
            .map(|(label, _, _, _, value)| format!("{label} {value} {value}")),
    );
    printed.sort();
    // The assignments of the block as elaboration prints them: each as it
    // is written, the literal form and the number form alike.
    let mut written = vec!["v = \"abc\";".to_owned(), "w = 5;".to_owned()];
    for (_, target, literal, number, _) in assignments {
        written.push(format!("{target} = {literal};"));
        written.push(format!("{} = {number};", twin(target)));
    }

    for (index, (language, icarus, verilator)) in [
        (Language::Verilog2005, "-g2005", "1364-2005"),
        (Language::SystemVerilog, "-g2012", "1800-2017"),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(ours(&program, language).unwrap(), probes, "{language:?}");
        let parsed = language.parse(&program);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete());
        let lowered: Vec<String> = found
            .design
            .processes_of(found.design.roots()[0])
            .filter_map(|process| match &found.design.process(process).kind {
                ProcessKind::Procedural { body, .. } => Some(*body),
                _ => None,
            })
            .flat_map(|body| match &found.design.stmt(body).kind {
                StmtKind::Block { stmts, .. } => stmts.to_vec(),
                _ => vec![body],
            })
            .filter(|stmt| matches!(found.design.stmt(*stmt).kind, StmtKind::Assign { .. }))
            .map(|stmt| found.design.stmt_text(stmt))
            .collect();
        assert_eq!(lowered, written, "{language:?}");

        let source = work.path().join(format!("case{index}.v"));
        fs::write(&source, &program).expect("the source");
        for (simulator, _path, version) in &references {
            let ran = if *simulator == "iverilog" {
                run_iverilog_as(icarus, &source, work.path(), index)
            } else {
                run_verilator_as(Some(verilator), &source, work.path(), index)
            };
            assert_eq!(
                lines(&ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"))),
                printed,
                "{simulator} {version} reads an operator over a string literal otherwise \
                 than over its number, read as {language:?}"
            );
        }
    }
}

/// A real literal that overflows reads as an infinity in both references,
/// and the tree printed it `inf`, a name neither reference binds: no
/// literal spells an infinity (IEEE 1364-2005 A.8.7). An infinite real
/// prints as `1e999`, and an infinite time literal in its digits, `10^309`
/// and its unit, since an exponent before a unit is a syntax error in both
/// references. Each prints as it is written here, and both references read
/// it: in the initializer of a declaration, as an operand, under a unary
/// minus, and as the delay of a statement and inside an assignment. The
/// text printed before, `inf` and `infs`, is refused by both.
#[test]
fn an_infinite_real_or_time_literal_is_printed_as_the_references_read_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "infinite-text");
    let digits = format!("1{}", "0".repeat(309));
    // A module of the initializers of its declarations `v0`, `v1`, ... and
    // the statements of its `initial` block.
    let module = |initializers: &[String], statements: &[String]| {
        let mut text = String::from("module top;\n  real r;\n");
        for (index, initializer) in initializers.iter().enumerate() {
            text.push_str(&format!("  real v{index} = {initializer};\n"));
        }
        text.push_str("  initial begin\n");
        for statement in statements {
            text.push_str(&format!("    {statement}\n"));
        }
        text.push_str("  end\nendmodule\n");
        text
    };
    // What elaboration prints for `source`: the initializer of each of its
    // declarations and each statement of its block.
    let printed = |language: Language, source: &str| {
        let parsed = language.parse(source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete());
        let top = found.design.roots()[0];
        let mut initializers = Vec::new();
        let mut statements = Vec::new();
        for process in found.design.processes_of(top) {
            match &found.design.process(process).kind {
                ProcessKind::Procedural {
                    construct: Construct::VariableInit,
                    body,
                } => {
                    let StmtKind::Assign { rhs, .. } = &found.design.stmt(*body).kind else {
                        panic!("a variable initializer is an assignment");
                    };
                    initializers.push(found.design.expr_text(*rhs));
                }
                ProcessKind::Procedural { body, .. } => {
                    let StmtKind::Block { stmts, .. } = &found.design.stmt(*body).kind else {
                        panic!("the body of an `initial` is a block");
                    };
                    statements.extend(stmts.iter().map(|stmt| found.design.stmt_text(*stmt)));
                }
                _ => {}
            }
        }
        (initializers, statements)
    };
    // Where a reference reads `source` as `language`, and whether it does.
    let read = |name: &str, language: Language, source: &str| {
        let path = work.path().join(format!(
            "{name}.{}",
            if language.is_systemverilog() {
                "sv"
            } else {
                "v"
            }
        ));
        fs::write(&path, source).expect("the source");
        references
            .iter()
            .map(|(simulator, _path, version)| {
                let model = work.path().join(format!("{name}.vvp"));
                let flags = reference_flags(simulator, language);
                let (accepted, output) = reference_stderr(simulator, &flags, &path, &model);
                (*simulator, version, accepted, output)
            })
            .collect::<Vec<_>>()
    };
    let reals: Vec<String> = ["1e999", "-1e999"].map(String::from).into();
    let times: Vec<String> = [format!("{digits}s"), format!("-{digits}ns")].into();
    let real_statements: Vec<String> = [
        "r = 1e999;",
        "r = -1e999;",
        "r = v0 + 1e999;",
        "#1e999;",
        "#(-1e999) r = 1;",
        "r = #1e999 1;",
    ]
    .map(String::from)
    .into();
    let time_statements: Vec<String> = [
        format!("r = {digits}us;"),
        format!("r = -{digits}ps;"),
        format!("#{digits}ms;"),
        format!("#{digits}fs r = 1;"),
    ]
    .into();
    for (name, language, initializers, statements) in [
        (
            "verilog",
            Language::Verilog2005,
            reals.clone(),
            real_statements.clone(),
        ),
        (
            "systemverilog",
            Language::SystemVerilog,
            [reals.clone(), times].concat(),
            [real_statements.clone(), time_statements].concat(),
        ),
    ] {
        let source = module(&initializers, &statements);
        assert_eq!(
            printed(language, &source),
            (initializers.clone(), statements.clone()),
            "elaboration prints an infinite literal otherwise than as pinned, read as {language:?}"
        );
        for (simulator, version, accepted, output) in read(name, language, &source) {
            assert!(
                accepted,
                "{simulator} {version} refuses an infinite literal as printed:\n{source}{output}"
            );
        }
    }

    // As the tree printed each before: a name neither reference binds.
    for (index, (language, initializer, statement)) in [
        (Language::Verilog2005, "inf", "r = inf;"),
        (Language::SystemVerilog, "infs", "#infns r = 1;"),
    ]
    .into_iter()
    .enumerate()
    {
        let source = module(&[initializer.to_owned()], &[statement.to_owned()]);
        for (simulator, version, accepted, output) in
            read(&format!("name{index}"), language, &source)
        {
            assert!(
                !accepted,
                "`{statement}`: {simulator} {version} reads a name `inf`, which both refuse: \
                 {output}"
            );
        }
    }
}

/// The number of a time literal is an integer or a fixed-point number
/// (IEEE 1800-2017 §5.8, A.8.4), so a number with an exponent takes no unit:
/// `1e3ns` is the number `1e3` and the name `ns`. Both references refuse it
/// with a syntax error where one number is read, as each is an error here,
/// and both read `#1e3ns = 1;` as a delay of `1e3` before an assignment to a
/// variable `ns`, which elaboration holds as they run it.
#[test]
fn a_number_with_an_exponent_takes_no_time_unit_as_the_references_read_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "exponent-unit");
    let module = |items: &str| {
        format!(
            "module top;\n  timeunit 1ns; timeprecision 1ps;\n  real x;\n  logic b;\n  \
             wire a;\n  logic ns = 0;\n{items}endmodule\n"
        )
    };
    let mut failures = Vec::new();
    // Each item, and whether both references read it. The ones they read
    // show that the module around the others is not what is refused.
    for (index, (item, read)) in [
        ("initial x = 1e3ns;", false),
        ("initial x = 1e999s;", false),
        ("initial x = 1.5e3ns;", false),
        ("initial x = 1e-3us;", false),
        ("localparam real P = 1E2ps;", false),
        ("initial #1e3ns x = 1.0;", false),
        ("assign #1e3ns a = b;", false),
        ("initial #1ns = 1;", false),
        ("initial #1e3ns = 1;", true),
        ("initial x = 1ns;", true),
        ("initial x = 2.1ms;", true),
        ("initial x = 1.5e3;", true),
        ("initial #1e3 x = 1.0;", true),
        ("initial #1ns x = 1.0;", true),
        ("assign #1ns a = b;", true),
    ]
    .into_iter()
    .enumerate()
    {
        let program = module(&format!("  {item}\n"));
        let parsed = Language::SystemVerilog.parse(&program);
        if read {
            let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
            if !found.diagnostics.is_empty() || !found.design.is_complete() {
                failures.push(format!("`{item}`: iapyx refuses it: {}", found.render()));
            }
        } else if parsed.is_ok() {
            failures.push(format!("`{item}`: iapyx reads it"));
        }
        let source = work.path().join(format!("item{index}.sv"));
        fs::write(&source, &program).expect("the source");
        for (simulator, _path, version) in &references {
            let model = work.path().join(format!("item{index}.vvp"));
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            if accepted != read || (!read && !printed.contains("syntax error")) {
                failures.push(format!(
                    "`{item}`: {simulator} {version} was expected to {}: {printed}",
                    if read {
                        "read it"
                    } else {
                        "refuse it with a syntax error"
                    }
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));

    // The delay is the whole of `1e3`, and `ns` is assigned after it.
    let program = module(concat!(
        "  initial #1e3ns = 1;\n",
        "  initial begin\n",
        "    #999 $display(\"t=%0d ns=%b\", $time, ns);\n",
        "    #2 $display(\"t=%0d ns=%b\", $time, ns);\n",
        "    $finish(0);\n",
        "  end\n",
    ));
    let held = lowered_statements(&program);
    assert!(
        held.iter().any(|body| body == "#1000.0 ns = 1;"),
        "elaboration holds the delay and the assignment otherwise: {held:?}"
    );
    let source = work.path().join("delay.sv");
    fs::write(&source, &program).expect("the source");
    for (simulator, _path, version) in &references {
        let printed = if *simulator == "iverilog" {
            run_iverilog(&source, work.path(), 0)
        } else {
            run_verilator(&source, work.path(), 0)
        }
        .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(
            lines(&printed),
            ["t=1001 ns=1", "t=999 ns=0"],
            "{simulator} {version} runs `#1e3ns = 1;` otherwise: {printed}"
        );
    }
}

/// Each fixture pairs a loop with a `break` or a `continue` (IEEE 1800
/// §12.8) with the same loop written without it: a named block a `disable`
/// leaves, for a `continue`, a condition of the loop or a block around it,
/// for a `break`. A `disable` of the body of a loop leaves that pass and
/// lets the loop go on, so it stands for a `continue` alone.
fn jump_loop_forms() -> [(&'static str, &'static str); 8] {
    [
        (
            "for (i = 0; i < 6; i = i + 1) begin if (i == 2) continue; n = n + 1; end",
            "for (i = 0; i < 6; i = i + 1) begin : pass_a if (i == 2) disable pass_a; n = n + 1; end",
        ),
        (
            "for (i = 0; i < 6; i = i + 1) begin if (i == 3) break; n = n + 1; end",
            "for (i = 0; i < 6 && n < 3; i = i + 1) begin n = n + 1; end",
        ),
        (
            "while (i < 6) begin i = i + 1; if (i % 2 == 0) continue; n = n + 1; end",
            "while (i < 6) begin : pass_c i = i + 1; if (i % 2 == 0) disable pass_c; n = n + 1; end",
        ),
        (
            "do begin i = i + 1; n = n + 1; if (i == 4) break; end while (i < 6);",
            "do begin i = i + 1; n = n + 1; end while (i < 4);",
        ),
        (
            "repeat (4) begin i = i + 1; if (i == 2) continue; n = n + 1; end",
            "repeat (4) begin : pass_e i = i + 1; if (i == 2) disable pass_e; n = n + 1; end",
        ),
        (
            "forever begin i = i + 1; if (i == 3) break; end",
            "begin : exit_f forever begin i = i + 1; if (i == 3) disable exit_f; end end",
        ),
        (
            "for (i = 0; i < 3; i = i + 1) begin \
             for (j = 0; j < 3; j = j + 1) begin if (j == 1) break; n = n + 1; end \
             if (i == 1) continue; n = n + 10; end",
            "for (i = 0; i < 3; i = i + 1) begin : outer \
             begin : inner_exit for (j = 0; j < 3; j = j + 1) begin \
             if (j == 1) disable inner_exit; n = n + 1; end end \
             if (i == 1) disable outer; n = n + 10; end",
        ),
        (
            "for (int k = 0; k < 10; k++) begin if (k % 2) continue; n = n + k; end",
            "for (int k = 0; k < 10; k++) begin : pass_h if (k % 2) disable pass_h; n = n + k; end",
        ),
    ]
}

/// What both references print for `jump_loop_program`, in either writing.
const JUMP_LOOP_LINES: [&str; 9] = [
    "a n=5 i=6",
    "b n=3 i=3",
    "c n=3 i=6",
    "d n=4 i=4",
    "e n=3 i=4",
    "f n=0 i=3",
    "g n=23 i=3",
    "h n=20 i=3",
    "i n=4 i=3",
];

/// Builds the program of the `jump_loop_forms` pairs. With `call`, a
/// function with a loop that a `break` ends is called too: elaboration
/// reports a call of a function in a process as not elaborated yet, so
/// the program elaboration reads omits it.
fn jump_loop_program(written_out: bool, call: bool) -> String {
    let forms = jump_loop_forms();
    let pick = |index: usize| {
        if written_out {
            forms[index].1
        } else {
            forms[index].0
        }
    };
    let mut text = format!(
        concat!(
            "module top;\n",
            "  int i, n, j;\n",
            "  initial begin\n",
            "    n = 0; i = 0;\n",
            "    {a}\n",
            "    $display(\"a n=%0d i=%0d\", n, i);\n",
            "    n = 0; i = 0;\n",
            "    {b}\n",
            "    $display(\"b n=%0d i=%0d\", n, i);\n",
            "    n = 0; i = 0;\n",
            "    {c}\n",
            "    $display(\"c n=%0d i=%0d\", n, i);\n",
            "    n = 0; i = 0;\n",
            "    {d}\n",
            "    $display(\"d n=%0d i=%0d\", n, i);\n",
            "    n = 0; i = 0;\n",
            "    {e}\n",
            "    $display(\"e n=%0d i=%0d\", n, i);\n",
            "    n = 0; i = 0;\n",
            "    {f}\n",
            "    $display(\"f n=%0d i=%0d\", n, i);\n",
            "    n = 0; i = 0; j = 0;\n",
            "    {g}\n",
            "    $display(\"g n=%0d i=%0d\", n, i);\n",
            "    n = 0;\n",
            "    {h}\n",
            "    $display(\"h n=%0d i=%0d\", n, i);\n",
        ),
        a = pick(0),
        b = pick(1),
        c = pick(2),
        d = pick(3),
        e = pick(4),
        f = pick(5),
        g = pick(6),
        h = pick(7),
    );
    if call {
        let body = if written_out {
            "begin : exit\n\
             for (int q = 0; q < 10; q++) begin if (q == a) disable exit; c = c + 1; end\n\
             end\n"
        } else {
            "for (int q = 0; q < 10; q++) begin if (q == a) break; c = c + 1; end\n"
        };
        text.push_str(
            "    n = f(4);\n    $display(\"i n=%0d i=%0d\", n, i);\n  end\n\
             function automatic int f(int a);\n    int c;\n",
        );
        text.push_str(body);
        text.push_str("    return c;\n  endfunction\n");
    } else {
        text.push_str("  end\n");
    }
    text.push_str("endmodule\n");
    text
}

/// `break` jumps out of the enclosing loop, and `continue` to the end of
/// its statement and on to the control of the loop (IEEE 1800 §12.8).
/// Icarus Verilog 13.0 and Verilator 5.054 print the same for each loop
/// with its jump as for the loop written without it, in a `for`, a `while`,
/// a `do` loop, a `repeat` and a `forever`, in loops one inside another
/// and in a function. Elaboration holds each statement as it is written.
#[test]
fn break_and_continue_run_as_the_references_run_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "jump-loops");
    let sources = [false, true].map(|written_out| {
        let source = jump_loop_program(written_out, true);
        let path = work
            .path()
            .join(format!("case{}.sv", usize::from(written_out)));
        fs::write(&path, &source).expect("the source");
        path
    });
    let lowered = lowered_statements(&jump_loop_program(false, false));
    let [init, ..] = lowered.as_slice() else {
        panic!("one process, found {lowered:?}")
    };
    // What the design holds for each fixture: a header that declares and
    // an increment are lowered to the assignments they stand for.
    for (r#loop, _) in jump_loop_forms() {
        let held = if r#loop.starts_with("for (int k") {
            "for (k = 0; k < 10; k = k + 1) begin if (k % 2) continue; n = n + k; end"
        } else {
            r#loop
        };
        assert!(
            init.contains(held),
            "the design does not hold `{held}` as written: {init}"
        );
    }
    for (simulator, _path, version) in &references {
        let read = |index: usize| {
            let ran = if *simulator == "iverilog" {
                run_iverilog(&sources[index], work.path(), index)
            } else {
                run_verilator(&sources[index], work.path(), index)
            };
            lines(&ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}")))
        };
        let jump = read(0);
        let written_out = read(1);
        assert_eq!(jump, written_out, "{simulator} {version}");
        assert_eq!(
            jump, JUMP_LOOP_LINES,
            "{simulator} {version} reads a `break` or a `continue` otherwise than \
             docs/elaboration-coverage.md records; make the record again"
        );
    }
}

/// A program of the jump comparisons: its text, the statements elaboration
/// holds in it, what Verilator prints and what Icarus Verilog prints,
/// `None` where `vvp` stops with a fault of the tool.
type JumpProgram<'a> = (&'a str, &'a [&'a str], &'a [&'a str], Option<&'a [&'a str]>);

/// A `break` and a `continue` as items of a `case` that is the body of a
/// loop, `for (...) case (i) 2: continue; 5: break; default: ...; endcase`.
const CASE_BODY: &str = concat!(
    "module top;\n",
    "  int i, n;\n",
    "  initial begin\n",
    "    n = 0;\n",
    "    for (i = 0; i < 10; i = i + 1)\n",
    "      case (i)\n",
    "        2: continue;\n",
    "        5: break;\n",
    "        default: n = n + 1;\n",
    "      endcase\n",
    "    $display(\"case-body n=%0d i=%0d\", n, i);\n",
    "  end\n",
    "endmodule\n",
);

/// A `break` inside a block of the body of a loop, beside a statement
/// that follows the block.
const NESTED_BLOCK: &str = concat!(
    "module top;\n",
    "  int i, n;\n",
    "  initial begin\n",
    "    n = 0;\n",
    "    for (i = 0; i < 10; i = i + 1) begin\n",
    "      begin int k; k = i; if (k == 5) break; n = n + 1; end\n",
    "      n = n + 100;\n",
    "    end\n",
    "    $display(\"b n=%0d i=%0d\", n, i);\n",
    "  end\n",
    "endmodule\n",
);

/// A `continue` and a `break` in a block that is the branch of an `if`
/// in the body of a loop.
const IF_BLOCK: &str = concat!(
    "module top;\n",
    "  int i, n;\n",
    "  initial begin\n",
    "    n = 0;\n",
    "    for (i = 0; i < 10; i = i + 1) begin\n",
    "      if (i == 2) begin continue; end\n",
    "      if (i == 5) begin break; end\n",
    "      n = n + 1;\n",
    "    end\n",
    "    $display(\"if-block n=%0d i=%0d\", n, i);\n",
    "  end\n",
    "endmodule\n",
);

/// A `break` and a `continue` read as the standard says wherever they
/// stand in the loop that encloses them (IEEE 1800 §12.8). Verilator 5.054
/// reads a `case` item, a block of the body and a branch of an `if` alike.
/// Icarus Verilog 13.0 reads the branch of an `if`, prints the statement
/// after the loop at the jump and again at the end for a `break` in a block
/// of the body, as the loop goes on to its end, and stops with a fault of
/// the tool, an assertion of `vvp`, for a `case` item. Elaboration holds
/// each statement as it is written.
#[test]
fn a_jump_in_a_case_item_or_a_nested_block_is_read_where_icarus_faults() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "jump-blocks");
    // A program, the statements elaboration holds in it, what Verilator
    // prints and what Icarus Verilog prints, `None` where `vvp` stops.
    let programs: [JumpProgram<'_>; 3] = [
        (
            CASE_BODY,
            &["case (i) 2: continue; 5: break; default: n = n + 1; endcase"],
            &["case-body n=4 i=5"],
            None,
        ),
        (
            NESTED_BLOCK,
            &["begin k = i; if (k == 5) break; n = n + 1; end n = n + 100;"],
            &["b n=505 i=5"],
            Some(&["b n=1009 i=10", "b n=505 i=5"]),
        ),
        (
            IF_BLOCK,
            &[
                "if (i == 2) begin continue; end",
                "if (i == 5) begin break; end",
            ],
            &["if-block n=4 i=5"],
            Some(&["if-block n=4 i=5"]),
        ),
    ];
    for (index, (program, held, verilator, icarus)) in programs.iter().enumerate() {
        let lowered = lowered_statements(program);
        let text = lowered.join("\n");
        for statement in held.iter() {
            assert!(
                text.contains(statement),
                "elaboration does not hold `{statement}` as it is written: {text}"
            );
        }
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            let ran = if *simulator == "iverilog" {
                run_iverilog(&source, work.path(), index)
            } else {
                run_verilator(&source, work.path(), index)
            };
            let expected = if *simulator == "iverilog" {
                *icarus
            } else {
                Some(*verilator)
            };
            match (expected, ran) {
                (Some(expected), Ok(printed)) => assert_eq!(
                    lines(&printed),
                    expected,
                    "{simulator} {version} reads a jump in a loop otherwise than \
                     docs/elaboration-coverage.md records; make the record again: {printed}"
                ),
                (None, Err(error)) => assert!(
                    error.contains("vthread.cc"),
                    "{simulator} {version} does not stop with the fault of the tool \
                     docs/elaboration-coverage.md records: {error}"
                ),
                (expected, ran) => {
                    panic!("{simulator} {version}: expected {expected:?}, got {ran:?}")
                }
            }
        }
    }
}

/// A `break` inside a fork-join block, written to end the loop the block
/// stands in.
const BREAK_ACROSS_A_FORK: &str = concat!(
    "module top;\n",
    "  int i, n;\n",
    "  initial begin\n",
    "    n = 0;\n",
    "    for (i = 0; i < 5; i = i + 1) begin\n",
    "      fork\n",
    "        if (i == 3) break;\n",
    "        n = n + 1;\n",
    "      join\n",
    "      n = n + 100;\n",
    "    end\n",
    "    $display(\"fork-in-loop n=%0d i=%0d\", n, i);\n",
    "  end\n",
    "  initial #50 $display(\"done t=%0t\", $time);\n",
    "endmodule\n",
);

/// A loop inside a fork-join block, with a `break` in the loop.
const BREAK_INSIDE_A_FORK: &str = concat!(
    "module top;\n",
    "  int i, n;\n",
    "  initial begin\n",
    "    fork\n",
    "      begin\n",
    "        for (i = 0; i < 10; i = i + 1) begin\n",
    "          if (i == 3) break;\n",
    "          n = n + 1;\n",
    "        end\n",
    "        $display(\"in-block n=%0d i=%0d\", n, i);\n",
    "      end\n",
    "    join\n",
    "    $display(\"after n=%0d i=%0d\", n, i);\n",
    "  end\n",
    "  initial #50 $display(\"done t=%0t\", $time);\n",
    "endmodule\n",
);

/// The continue and break statements cannot be used inside a fork-join
/// block to control a loop outside the block (IEEE 1800 §12.8): a `break`
/// written so is an error at the keyword, and the design holds it where it
/// stands. Neither reference refuses it. Verilator 5.054 breaks the loop,
/// which the standard does not allow; Icarus Verilog 13.0 ends the branch
/// alone and prints the statement after the loop twice. A loop inside the
/// block is controlled from inside it, and the three read it alike.
#[test]
fn a_break_inside_a_fork_join_block_may_not_control_the_loop_outside() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "jump-fork");
    let parsed = Language::SystemVerilog.parse(BREAK_ACROSS_A_FORK);
    assert!(
        parsed.is_ok(),
        "the parser reports: {}",
        parsed.render("top.sv")
    );
    let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let errors: Vec<String> = elaborated
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .map(|diagnostic| {
            let position = diagnostic
                .loc
                .and_then(|loc| elaborated.design.position(loc));
            format!(
                "{}: {}",
                position.map_or_else(|| "<design>".to_owned(), |position| position.to_string()),
                diagnostic.message
            )
        })
        .collect();
    assert_eq!(
        errors,
        ["top.sv:7:21: `break` cannot be used inside a fork-join block to control a loop outside the block (IEEE 1800 §12.8)"],
        "{}",
        elaborated.render()
    );
    assert!(elaborated.has_errors());
    assert!(elaborated.design.is_complete());
    let [root] = elaborated.design.roots() else {
        panic!(
            "one top-level instance, found {:?}",
            elaborated.design.roots()
        )
    };
    let held: Vec<String> = elaborated
        .design
        .processes_of(*root)
        .filter_map(|process| match &elaborated.design.process(process).kind {
            ProcessKind::Procedural { body, .. } => Some(elaborated.design.stmt_text(*body)),
            _ => None,
        })
        .collect();
    assert!(
        held.iter()
            .any(|body| body.contains("fork if (i == 3) break; n = n + 1; join n = n + 100;")),
        "the design does not hold the `break` as it is written: {held:?}"
    );

    // A program, and what Icarus Verilog and Verilator print, sorted.
    let programs: [(&str, &[&str], &[&str]); 2] = [
        (
            BREAK_ACROSS_A_FORK,
            &[
                "done t=50",
                "fork-in-loop n=304 i=3",
                "fork-in-loop n=505 i=5",
            ],
            &["done t=50", "fork-in-loop n=303 i=3"],
        ),
        (
            BREAK_INSIDE_A_FORK,
            &["after n=3 i=3", "done t=50", "in-block n=3 i=3"],
            &["after n=3 i=3", "done t=50", "in-block n=3 i=3"],
        ),
    ];
    for (index, (program, icarus, verilator)) in programs.iter().enumerate() {
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            let ran = if *simulator == "iverilog" {
                run_iverilog(&source, work.path(), index)
            } else {
                run_verilator(&source, work.path(), index)
            };
            let printed = ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            let expected = if *simulator == "iverilog" {
                *icarus
            } else {
                *verilator
            };
            assert_eq!(
                lines(&printed),
                expected,
                "{simulator} {version} runs a `break` beside a fork-join block otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {printed}"
            );
        }
    }
    let text = lowered_statements(BREAK_INSIDE_A_FORK).join("\n");
    assert!(
        text.contains("for (i = 0; i < 10; i = i + 1) begin if (i == 3) break; n = n + 1; end"),
        "elaboration does not hold the `break` inside the block as it is written: {text}"
    );
}

/// The continue and break statements can only be used in a loop (IEEE 1800
/// §12.8). Outside one, each is an error at the keyword, and both
/// references refuse the program: Icarus Verilog 13.0 with ``'break' not
/// in a loop?!`` and Verilator 5.054 with `break isn't underneath a loop`.
/// Read as Verilog-2005, `break` and `continue` are identifiers, and each
/// statement a call of a task nothing declares: Icarus Verilog 13.0
/// refuses ``Enable of unknown task ``break``.`` and Verilator 5.054
/// `Can't find definition of task/function: 'break'`; elaboration reports
/// the call of a task as not elaborated yet.
#[test]
fn a_break_and_a_continue_outside_a_loop_are_refused_as_the_references_refuse_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "jump-outside");
    let outside = concat!(
        "module top;\n",
        "  int n;\n",
        "  initial begin\n",
        "    break;\n",
        "    n = 1;\n",
        "  end\n",
        "  initial begin\n",
        "    continue;\n",
        "    n = 2;\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(outside);
    assert!(
        parsed.is_ok(),
        "the parser reports: {}",
        parsed.render("top.sv")
    );
    let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let errors: Vec<String> = elaborated
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .map(|diagnostic| {
            let position = diagnostic
                .loc
                .and_then(|loc| elaborated.design.position(loc));
            format!(
                "{}: {}",
                position.map_or_else(|| "<design>".to_owned(), |position| position.to_string()),
                diagnostic.message
            )
        })
        .collect();
    assert_eq!(
        errors,
        [
            "top.sv:4:5: `break` can only be used in a loop (IEEE 1800 §12.8)",
            "top.sv:8:5: `continue` can only be used in a loop (IEEE 1800 §12.8)",
        ],
        "{}",
        elaborated.render()
    );
    assert!(elaborated.design.is_complete());
    let source = work.path().join("case0.sv");
    let model = work.path().join("case0.vvp");
    fs::write(&source, outside).expect("the source");
    for (simulator, _path, version) in &references {
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
        let refused: &[&str] = match *simulator {
            "iverilog" => &["'break' not in a loop?!"],
            _ => &[
                "break isn't underneath a loop",
                "continue isn't underneath a loop",
            ],
        };
        assert!(
            !accepted && refused.iter().all(|message| printed.contains(message)),
            "{simulator} {version} reads a `break` outside a loop otherwise than \
             docs/elaboration-coverage.md records; make the record again: {printed}"
        );
    }

    // Read as Verilog-2005, each is a call of a task nothing declares.
    let verilog = concat!(
        "module top;\n",
        "  integer i, n;\n",
        "  initial begin\n",
        "    n = 0;\n",
        "    for (i = 0; i < 10; i = i + 1) begin\n",
        "      if (i == 6) break;\n",
        "      n = n + 1;\n",
        "    end\n",
        "    n = 0;\n",
        "    for (i = 0; i < 10; i = i + 1) begin\n",
        "      if (i == 6) continue;\n",
        "      n = n + 1;\n",
        "    end\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::Verilog2005.parse(verilog);
    assert!(
        parsed.is_ok(),
        "read as Verilog-2005, `break;` and `continue;` are calls of tasks: {}",
        parsed.render("top.v")
    );
    let unit = iapyx::design::SourceUnit::file("top.v", std::sync::Arc::from(verilog));
    let found = elaborate(vec![SourceFile::with_source(parsed, unit)], None);
    assert!(found.has_errors(), "{}", found.render());
    let errors: Vec<&str> = found
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        errors,
        ["nothing declares `break`", "nothing declares `continue`"],
        "{}",
        found.render()
    );
    let source = work.path().join("verilog0.v");
    let model = work.path().join("verilog0.vvp");
    fs::write(&source, verilog).expect("the source");
    for (simulator, _path, version) in &references {
        let flags = reference_flags(simulator, Language::Verilog2005);
        let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
        let refused: &[&str] = match *simulator {
            "iverilog" => &[
                "Enable of unknown task ``break''.",
                "Enable of unknown task ``continue''.",
            ],
            _ => &[
                "Can't find definition of task/function: 'break'",
                "Can't find definition of task/function: 'continue'",
            ],
        };
        assert!(
            !accepted && refused.iter().all(|message| printed.contains(message)),
            "{simulator} {version} reads a `break` as Verilog-2005 otherwise than \
             docs/elaboration-coverage.md records; make the record again: {printed}"
        );
    }
}

/// The loops of the `foreach` comparison: every form both references run.
const FOREACH_LOOPS: &str = concat!(
    "module child #(parameter W = 2, parameter D = 1) ();\n",
    "  logic [W-1:0] m [D:0];\n",
    "  int n;\n",
    "  initial begin\n",
    "    n = 0;\n",
    "    foreach (m[i, j]) n = n + 1;\n",
    "    $display(\"%m n=%0d\", n);\n",
    "  end\n",
    "endmodule\n",
    "module top;\n",
    "  int A [2][3];\n",
    "  bit [3:0][2:1] B [5:1][4];\n",
    "  logic [7:4] v;\n",
    "  int up [1:3];\n",
    "  wire [3:0] w [1:2];\n",
    "  int i = 77;\n",
    "  int n;\n",
    "  child u0 ();\n",
    "  child #(.W(4), .D(2)) u1 ();\n",
    "  initial begin\n",
    "    foreach (A[i, j]) $display(\"A %0d %0d\", i, j);\n",
    "    n = 0;\n",
    "    foreach (B[q, r, , s]) begin\n",
    "      if (n < 6) $display(\"B %0d %0d %0d\", q, r, s);\n",
    "      n = n + 1;\n",
    "    end\n",
    "    $display(\"B count %0d\", n);\n",
    "    foreach (v[k]) $display(\"v %0d\", k);\n",
    "    foreach (up[k]) $display(\"up %0d\", k);\n",
    "    n = 0;\n",
    "    foreach (B[q]) n = n * 10 + q;\n",
    "    $display(\"B outer %0d\", n);\n",
    "    n = 0;\n",
    "    foreach (B[, r]) n = n * 10 + r;\n",
    "    $display(\"B second %0d\", n);\n",
    "    n = 0;\n",
    "    foreach (A[]) n = n + 1;\n",
    "    $display(\"A none %0d\", n);\n",
    "    foreach (n[b]) if (b > 29 || b < 2) $display(\"atom %0d\", b);\n",
    "    n = 0;\n",
    "    foreach (w[a, b]) n = n * 10 + a + b;\n",
    "    $display(\"net %0d\", n);\n",
    "    n = 0;\n",
    "    foreach (A[i]) foreach (A[i]) n = n * 10 + i + 1;\n",
    "    $display(\"nested %0d\", n);\n",
    "    n = 0;\n",
    "    foreach (up[i]) #1 n = n * 10 + i;\n",
    "    $display(\"timed %0d at %0t\", n, $time);\n",
    "    fork\n",
    "      foreach (up[i]) #2 n = n + i;\n",
    "      foreach (up[i]) #3 n = n + 10 * i;\n",
    "    join\n",
    "    $display(\"forked %0d at %0t i=%0d\", n, $time, i);\n",
    "  end\n",
    "endmodule\n",
);

/// What Icarus Verilog 13.0 and Verilator 5.054 both print for
/// `FOREACH_LOOPS`, in the order `lines` sorts them.
const FOREACH_LINES: &[&str] = &[
    "A 0 0",
    "A 0 1",
    "A 0 2",
    "A 1 0",
    "A 1 1",
    "A 1 2",
    "A none 0",
    "B 5 0 1",
    "B 5 0 2",
    "B 5 1 1",
    "B 5 1 2",
    "B 5 2 1",
    "B 5 2 2",
    "B count 40",
    "B outer 54321",
    "B second 123",
    "atom 0",
    "atom 1",
    "atom 30",
    "atom 31",
    "forked 189 at 12 i=77",
    "nested 1212",
    "net 43215432",
    "timed 123 at 3",
    "top.u0 n=4",
    "top.u1 n=12",
    "up 1",
    "up 2",
    "up 3",
    "v 4",
    "v 5",
    "v 6",
    "v 7",
];

/// The `foreach` loops the design holds in the processes of one instance,
/// in the order they are written, a loop inside another after it: the
/// header of each as the design prints it, and the dimension of each slot
/// of its header, `None` for an empty one.
fn foreach_loops(
    found: &iapyx::elab::Elaborated,
    instance: InstanceId,
) -> Vec<(String, Vec<Option<Dim>>)> {
    let design = &found.design;
    let mut loops = Vec::new();
    for process in design.processes_of(instance) {
        let ProcessKind::Procedural { body, .. } = &design.process(process).kind else {
            continue;
        };
        let mut pending = vec![*body];
        while let Some(id) = pending.pop() {
            let statement = design.stmt(id);
            if let StmtKind::Foreach { vars, .. } = &statement.kind {
                let text = design.stmt_text(id);
                let header = text
                    .split_once(") ")
                    .map_or(text.as_str(), |(header, _)| header);
                loops.push((
                    format!("{header})"),
                    vars.iter().map(|var| var.map(|var| var.dim)).collect(),
                ));
            }
            pending.extend(statement.children().into_iter().rev());
        }
    }
    loops
}

/// The indices the loop variables of a `foreach` take, in the order the
/// statement runs: each dimension from its left bound to its right bound,
/// the first loop variable the outermost loop, an empty slot left out
/// (IEEE 1800 §12.7.3). A header that names no loop variable gives none.
fn foreach_indices(slots: &[Option<Dim>]) -> Vec<Vec<i64>> {
    let dims: Vec<Dim> = slots.iter().flatten().copied().collect();
    if dims.is_empty() {
        return Vec::new();
    }
    let mut indices = vec![Vec::new()];
    for dim in dims {
        let step = if dim.left <= dim.right { 1 } else { -1 };
        let count = dim.size() as i64;
        indices = indices
            .into_iter()
            .flat_map(|outer: Vec<i64>| {
                (0..count).map(move |pass| {
                    let mut inner = outer.clone();
                    inner.push(dim.left + step * pass);
                    inner
                })
            })
            .collect();
    }
    indices
}

/// A `foreach` runs its statement once for each combination of the indices
/// its loop variables take, in nested loops, the first variable the
/// outermost, each dimension from its left bound to its right bound (IEEE
/// 1800 §12.7.3). The arrays `A` and `B` are declared with the dimensions
/// of the example of that clause, whose text gives the indices `q`, `r`
/// and `s` take. Icarus Verilog 13.0 and Verilator 5.054 print the same
/// for unpacked and packed dimensions, an empty slot, a header with no loop
/// variable, an integer atom, a net, a loop inside another whose variable
/// hides the outer one, loops with delays, two loops with a variable of one
/// name in the branches of a `fork`, and the arrays of two instances.
/// Elaboration holds each loop with the dimension of each loop variable,
/// and the lines the references print are the ones those dimensions give.
#[test]
fn foreach_loops_run_as_the_references_run_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "foreach-loops");
    let parsed = Language::SystemVerilog.parse(FOREACH_LOOPS);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let instance = |path: &str| match found.design.find(path) {
        Some(Found::Instance(instance)) => instance,
        other => panic!("`{path}` is {other:?}, not an instance"),
    };
    let top = foreach_loops(&found, instance("top"));
    let headers: Vec<&str> = top.iter().map(|(header, _)| header.as_str()).collect();
    assert_eq!(
        headers,
        [
            "foreach (A[i, j])",
            "foreach (B[q, r, , s])",
            "foreach (v[k])",
            "foreach (up[k])",
            "foreach (B[q])",
            "foreach (B[, r])",
            "foreach (A[])",
            "foreach (n[b])",
            "foreach (w[a, b])",
            "foreach (A[i])",
            "foreach (A[i])",
            "foreach (up[i])",
            "foreach (up[i])",
            "foreach (up[i])",
        ]
    );
    let indices = |position: usize| foreach_indices(&top[position].1);
    let digits = |values: &mut dyn Iterator<Item = i64>| values.fold(0, |n, value| n * 10 + value);
    // What the dimensions the design holds make each loop print.
    let mut expected = Vec::new();
    expected.extend(
        indices(0)
            .iter()
            .map(|index| format!("A {} {}", index[0], index[1])),
    );
    let skipped = indices(1);
    expected.extend(
        skipped
            .iter()
            .take(6)
            .map(|index| format!("B {} {} {}", index[0], index[1], index[2])),
    );
    expected.push(format!("B count {}", skipped.len()));
    expected.extend(indices(2).iter().map(|index| format!("v {}", index[0])));
    expected.extend(indices(3).iter().map(|index| format!("up {}", index[0])));
    expected.push(format!(
        "B outer {}",
        digits(&mut indices(4).iter().map(|index| index[0]))
    ));
    expected.push(format!(
        "B second {}",
        digits(&mut indices(5).iter().map(|index| index[0]))
    ));
    expected.push(format!("A none {}", indices(6).len()));
    expected.extend(
        indices(7)
            .iter()
            .filter(|index| index[0] > 29 || index[0] < 2)
            .map(|index| format!("atom {}", index[0])),
    );
    expected.push(format!(
        "net {}",
        digits(&mut indices(8).iter().map(|index| index[0] + index[1]))
    ));
    // The statement of the outer loop is the inner loop, whose variable
    // hides the outer one: each pass of the outer loop adds the digits of
    // the inner one.
    let (outer, inner) = (indices(9), indices(10));
    expected.push(format!(
        "nested {}",
        digits(
            &mut outer
                .iter()
                .flat_map(|_| inner.iter().map(|index| index[0] + 1))
        )
    ));
    // A pass of the loop with a delay takes one time unit, and the two
    // loops of the `fork` end after three passes of three time units.
    let timed = indices(11);
    let passes = timed.len() as i64;
    let counted = digits(&mut timed.iter().map(|index| index[0]));
    expected.push(format!("timed {counted} at {passes}"));
    let forked: i64 = indices(12).iter().map(|index| index[0]).sum::<i64>()
        + 10 * indices(13).iter().map(|index| index[0]).sum::<i64>();
    expected.push(format!(
        "forked {} at {} i=77",
        counted + forked,
        passes + 3 * indices(13).len() as i64
    ));
    for path in ["top.u0", "top.u1"] {
        let loops = foreach_loops(&found, instance(path));
        let [(header, slots)] = loops.as_slice() else {
            panic!("one loop in `{path}`, found {loops:?}");
        };
        assert_eq!(header, "foreach (m[i, j])");
        expected.push(format!("{path} n={}", foreach_indices(slots).len()));
    }
    expected.sort();
    assert_eq!(
        expected, FOREACH_LINES,
        "the dimensions elaboration holds do not give the lines the references print"
    );
    let source = work.path().join("case0.sv");
    fs::write(&source, FOREACH_LOOPS).expect("the source");
    for (simulator, _path, version) in &references {
        let ran = if *simulator == "iverilog" {
            run_iverilog(&source, work.path(), 0)
        } else {
            run_verilator(&source, work.path(), 0)
        };
        let printed = lines(&ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}")));
        assert_eq!(
            printed, FOREACH_LINES,
            "{simulator} {version} runs a `foreach` otherwise than \
             docs/elaboration-coverage.md records; make the record again"
        );
    }
}

/// A `foreach` is a loop a `break` and a `continue` control (IEEE 1800
/// §12.8), and the scope it opens for its loop variables has no name
/// (§12.7.3, §9.3.5). Icarus Verilog 13.0 and Verilator 5.054 print the
/// same for a jump that is the statement of the loop and for one in a
/// block of it. Each names the scope of the loop, Icarus Verilog
/// `$ivl_foreach<n>` and Verilator `unnamedblk<n>`; elaboration leaves it
/// out of a path, and tells the second of two blocks of one name apart by
/// the `unnamedblk<n>` segment of its loop, as for a block without a name.
/// A statement label before the loop Icarus Verilog refuses with a syntax
/// error; Verilator and elaboration read it as a block around the loop.
#[test]
fn a_foreach_is_a_loop_whose_scope_the_references_name_apart() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "foreach-scope");
    let jumps = concat!(
        "module top;\n",
        "  int up [1:5];\n",
        "  int n;\n",
        "  initial begin\n",
        "    n = 0;\n",
        "    foreach (up[i]) if (i == 2) continue; else if (i == 4) break; else n = n * 10 + i;\n",
        "    $display(\"plain %0d\", n);\n",
        "    n = 0;\n",
        "    foreach (up[i]) begin\n",
        "      if (i == 2) continue;\n",
        "      if (i == 4) break;\n",
        "      n = n * 10 + i;\n",
        "    end\n",
        "    $display(\"block %0d\", n);\n",
        "  end\n",
        "endmodule\n",
    );
    let names = concat!(
        "module top;\n",
        "  int A [1];\n",
        "  initial begin\n",
        "    foreach (A[i]) begin : b $display(\"%m\"); end\n",
        "    foreach (A[i]) begin : b $display(\"%m\"); end\n",
        "    foreach (A[i]) begin : c $display(\"%m\"); end\n",
        "  end\n",
        "endmodule\n",
    );
    let held = lowered_statements(jumps).join("\n");
    for statement in [
        "foreach (up[i]) if (i == 2) continue; else if (i == 4) break; else n = n * 10 + i;",
        "foreach (up[i]) begin if (i == 2) continue; if (i == 4) break; n = n * 10 + i; end",
    ] {
        assert!(
            held.contains(statement),
            "elaboration does not hold `{statement}` as it is written: {held}"
        );
    }
    assert_eq!(
        ours(names, Language::SystemVerilog).unwrap(),
        ["top.b", "top.c", "top.unnamedblk2.b"]
    );
    for (index, (program, icarus, verilator)) in [
        (
            jumps,
            &["block 13", "plain 13"][..],
            &["block 13", "plain 13"][..],
        ),
        (
            names,
            &[
                "top.$ivl_foreach0.b",
                "top.$ivl_foreach1.b",
                "top.$ivl_foreach2.c",
            ][..],
            &[
                "top.unnamedblk1.b",
                "top.unnamedblk2.b",
                "top.unnamedblk3.c",
            ][..],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            let (ran, expected) = if *simulator == "iverilog" {
                (run_iverilog(&source, work.path(), index), icarus)
            } else {
                (run_verilator(&source, work.path(), index), verilator)
            };
            let printed =
                lines(&ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}")));
            assert_eq!(
                printed, expected,
                "{simulator} {version} runs a `foreach` otherwise than \
                 docs/elaboration-coverage.md records; make the record again"
            );
        }
    }
    // A statement label before the loop, which IEEE 1800 §12.7.3 has name
    // the block of the loop: Icarus Verilog refuses the label, Verilator
    // names the scope of the loop inside the block of the label, and
    // elaboration leaves it out of the path, as for a label before a `for`.
    let labelled = concat!(
        "module top;\n",
        "  int A [1];\n",
        "  initial begin\n",
        "    lbl: foreach (A[i]) begin : b $display(\"%m\"); end\n",
        "  end\n",
        "endmodule\n",
    );
    assert_eq!(
        ours(labelled, Language::SystemVerilog).unwrap(),
        ["top.lbl.b"]
    );
    let source = work.path().join("case2.sv");
    let model = work.path().join("case2.vvp");
    fs::write(&source, labelled).expect("the source");
    for (simulator, _path, version) in &references {
        let (as_recorded, printed) = if *simulator == "iverilog" {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            (!accepted && printed.contains("syntax error"), printed)
        } else {
            let ran = run_verilator(&source, work.path(), 2);
            let printed =
                lines(&ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}")));
            (printed == ["top.lbl.unnamedblk1.b"], printed.join("\n"))
        };
        assert!(
            as_recorded,
            "{simulator} {version} reads a label before a `foreach` otherwise than \
             docs/elaboration-coverage.md records; make the record again: {printed}"
        );
    }
}

/// A header of the `foreach` comparison: its name, its text, what
/// elaboration reports for it, and what each reference does with it,
/// Icarus Verilog 13.0 then Verilator 5.054: `Ok` when it reads the
/// program, and the message it refuses it with.
type ForeachHeader<'a> = (
    &'a str,
    &'a str,
    &'a [&'a str],
    Result<(), &'a str>,
    Result<(), &'a str>,
);

/// What the header of a `foreach` may write (IEEE 1800 §12.7.3). Both
/// references refuse a loop variable past the dimensions of the array, on
/// an array and on a scalar, and a loop variable named twice, as
/// elaboration does. A `real` has no dimension: Verilator 5.054 refuses the
/// loop and Icarus Verilog 13.0 reads it. The identifier designates an
/// array whatever the header names, and what has no dimension is an error
/// at its name here: with no loop variable, both refuse a scalar and an
/// event, and over a `real` Verilator refuses the loop and Icarus Verilog
/// stops with a fault of the tool. An array of `real` is read by all
/// three. The characters of a string are one dimension, counted once: a
/// loop variable past them, also past an empty slot that skips them, is
/// past the dimensions of the array here and to Verilator, and Icarus
/// Verilog refuses each header of more than one slot over a string as not
/// supported. Both read a statement that writes
/// its loop variable, by an assignment or as the actual of an output
/// argument, and a loop variable with the name of the array, where
/// the standard makes a loop variable read-only and the last an error,
/// and each is an error here. A select of an array and an array through a
/// hierarchy as the array are read by Verilator and refused by Icarus
/// Verilog with a syntax error, and both read a loop over a string, whose
/// characters Verilator iterates where Icarus Verilog runs the statement
/// once; elaboration reports the three as not elaborated yet. Read as
/// 1364-2005, `foreach` is an identifier: Icarus
/// Verilog refuses the statement under `-g2005`, and Verilator reads it.
#[test]
fn a_foreach_header_is_checked_as_the_standard_gives_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "foreach-headers");
    let rule = "a `foreach` names no more loop variables than its array has dimensions \
                (IEEE 1800 §12.7.3)";
    let statements = "(IEEE 1800 §9.4.2, clause 12, clause 14, clause 15, clause 16, clause 18) \
                      is not elaborated yet";
    let past_an_array = format!(
        "top.sv:4:25: `j` is the loop variable of dimension 2 and `L` has 1 dimension: {rule}"
    );
    let array = "the array of a `foreach` is an identifier that designates an array \
                 (IEEE 1800 §12.7.3)";
    let a_scalar = format!("top.sv:4:20: `s` has no dimension: {array}");
    let a_real = format!("top.sv:4:20: `r` has no dimension: {array}");
    let an_event = format!("top.sv:4:20: `e` has no dimension: {array}");
    let past_the_characters = format!(
        "top.sv:4:31: `k` is the loop variable of dimension 3 and `names` has 2 dimensions: {rule}"
    );
    let past_skipped_characters = format!(
        "top.sv:4:26: `j` is the loop variable of dimension 2 and `str` has 1 dimension: {rule}"
    );
    let select = format!("top.sv:4:20: a `foreach` over a select of an array {statements}");
    let string = format!("top.sv:4:24: a `foreach` over the characters of a string {statements}");
    let headers: [ForeachHeader<'_>; 16] = [
        (
            "a loop variable past the dimensions of an array",
            "module top;\n  logic L [2];\n  int n;\n  initial foreach (L[i, j]) n = n + 1;\nendmodule\n",
            &[past_an_array.as_str()],
            Err("Number of foreach loop variables(2) must not exceed number of array dimensions (1)."),
            Err("Illegal 'foreach' loop on BASICDTYPE 'logic' data type"),
        ),
        (
            "a loop variable of a scalar",
            "module top;\n  logic s;\n  int n;\n  initial foreach (s[i]) n = n + 1;\nendmodule\n",
            &[a_scalar.as_str()],
            Err("Number of foreach loop variables(1) must not exceed number of array dimensions (0)."),
            Err("Illegal 'foreach' loop on BASICDTYPE 'logic' data type"),
        ),
        (
            "a loop variable of a real",
            "module top;\n  real r;\n  int n;\n  initial foreach (r[i]) n = n + 1;\nendmodule\n",
            &[a_real.as_str()],
            Ok(()),
            Err("Illegal 'foreach' loop on BASICDTYPE 'real' data type"),
        ),
        (
            "a scalar with no loop variable",
            "module top;\n  logic s;\n  int n;\n  initial foreach (s[]) n = n + 1;\nendmodule\n",
            &[a_scalar.as_str()],
            Err("Number of foreach loop variables(1) must not exceed number of array dimensions (0)."),
            Err("Illegal 'foreach' loop on BASICDTYPE 'logic' data type"),
        ),
        (
            // Icarus Verilog 13.0 stops with a fault of the tool and prints
            // nothing of its own; only its refusal is compared.
            "a real with no loop variable",
            "module top;\n  real r;\n  int n;\n  initial foreach (r[]) n = n + 1;\nendmodule\n",
            &[a_real.as_str()],
            Err(""),
            Err("Illegal 'foreach' loop on BASICDTYPE 'real' data type"),
        ),
        (
            "an event with no loop variable",
            "module top;\n  event e;\n  int n;\n  initial foreach (e[]) n = n + 1;\nendmodule\n",
            &[an_event.as_str()],
            Err("Unable to find foreach array e"),
            Err("Illegal 'foreach' loop on BASICDTYPE 'event' data type"),
        ),
        (
            "a loop variable of an array of real",
            "module top;\n  real r [2];\n  int n;\n  initial foreach (r[i]) n = n + 1;\nendmodule\n",
            &[],
            Ok(()),
            Ok(()),
        ),
        (
            "a loop variable past the characters of a string",
            "module top;\n  string names [2];\n  int n;\n  initial foreach (names[i, , k]) n = n + 1;\nendmodule\n",
            &[past_the_characters.as_str()],
            Err("Multi-index foreach loops not supported."),
            Err("foreach loop variables exceed number of indices of array"),
        ),
        (
            "a loop variable past the skipped characters of a string",
            "module top;\n  string str;\n  int n;\n  initial foreach (str[, j]) n = n + 1;\nendmodule\n",
            &[past_skipped_characters.as_str()],
            Err("Multi-index foreach loops not supported."),
            Err("foreach loop variables exceed number of indices of array"),
        ),
        (
            "a loop variable named twice",
            "module top;\n  int m [2][3];\n  int n;\n  initial foreach (m[i, i]) n = n + 1;\nendmodule\n",
            &["top.sv:4:25: `i` is declared twice in one scope"],
            Err("'i' has already been declared in this scope."),
            Err("Duplicate declaration of variable: 'i'"),
        ),
        (
            "a loop variable that is written",
            "module top;\n  int A [2];\n  int n;\n  initial foreach (A[i]) begin n = n + 1; i = i; end\nendmodule\n",
            &["top.sv:4:43: `i` is a loop variable of a `foreach` and cannot be written"],
            Ok(()),
            Ok(()),
        ),
        (
            "a loop variable that an output argument writes",
            "module top;\n  int A [2];\n  task o(output int v); v = 1; endtask\n  initial foreach (A[i]) o(i);\nendmodule\n",
            &["top.sv:4:28: `i` is a loop variable of a `foreach` and cannot be written"],
            Ok(()),
            Ok(()),
        ),
        (
            "a loop variable with the name of the array",
            "module top;\n  int A [2];\n  int n;\n  initial foreach (A[A]) n = n + 1;\nendmodule\n",
            &["top.sv:4:22: `A` is a loop variable with the name of the array of its `foreach` (IEEE 1800 §12.7.3)"],
            Ok(()),
            Ok(()),
        ),
        (
            "a select of an array as the array",
            "module top;\n  int m [2][3];\n  int n;\n  initial foreach (m[1][j]) n = n + j;\nendmodule\n",
            &[select.as_str()],
            Err("Errors in foreach loop variables list."),
            Ok(()),
        ),
        (
            "an array through a hierarchy",
            "module child; int a [3]; endmodule\nmodule top;\n  child u ();\n  int n;\n  initial foreach (u.a[j]) n = n + j;\nendmodule\n",
            &["top.sv:5:20: a `foreach` over an array named through a hierarchy (IEEE 1800 §9.4.2, clause 12, clause 14, clause 15, clause 16, clause 18) is not elaborated yet"],
            Err("syntax error"),
            Ok(()),
        ),
        (
            "the characters of a string",
            "module top;\n  string str = \"abc\";\n  int n;\n  initial foreach (str[i]) n = n + i;\nendmodule\n",
            &[string.as_str()],
            Ok(()),
            Ok(()),
        ),
    ];
    for (index, (name, program, reported, icarus, verilator)) in headers.iter().enumerate() {
        let parsed = Language::SystemVerilog.parse(program);
        assert!(parsed.is_ok(), "{name}: {}", parsed.render("top.sv"));
        let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let errors: Vec<String> = elaborated
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| {
                let position = diagnostic
                    .loc
                    .and_then(|loc| elaborated.design.position(loc));
                format!(
                    "{}: {}",
                    position.map_or_else(|| "<design>".to_owned(), |position| position.to_string()),
                    diagnostic.message
                )
            })
            .collect();
        assert_eq!(errors, *reported, "{name}: {}", elaborated.render());
        let source = work.path().join(format!("case{index}.sv"));
        let model = work.path().join(format!("case{index}.vvp"));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            let expected = match *simulator {
                "iverilog" => icarus,
                _ => verilator,
            };
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            let as_recorded = match expected {
                Ok(()) => accepted,
                Err(message) => !accepted && printed.contains(message),
            };
            assert!(
                as_recorded,
                "{simulator} {version} reads {name} otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {printed}"
            );
        }
    }
    // What each reference makes of the loop over a string it reads:
    // Verilator runs the statement once for each character, and Icarus
    // Verilog once, printing that it cannot find the bounds.
    let characters = concat!(
        "module top;\n",
        "  string str = \"abc\";\n",
        "  int n;\n",
        "  initial begin\n",
        "    n = 0;\n",
        "    foreach (str[i]) n = n * 10 + i + 1;\n",
        "    $display(\"string %0d\", n);\n",
        "  end\n",
        "endmodule\n",
    );
    let source = work.path().join("string0.sv");
    fs::write(&source, characters).expect("the source");
    for (simulator, _path, version) in &references {
        let ran = if *simulator == "iverilog" {
            run_iverilog(&source, work.path(), headers.len())
        } else {
            run_verilator(&source, work.path(), headers.len())
        };
        let printed = lines(&ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}")));
        let (sorry, printed): (Vec<String>, Vec<String>) = printed
            .into_iter()
            .partition(|line| line.starts_with("SORRY:"));
        let as_recorded = match *simulator {
            "iverilog" => !sorry.is_empty() && printed == ["string 1"],
            _ => sorry.is_empty() && printed == ["string 123"],
        };
        assert!(
            as_recorded,
            "{simulator} {version} runs a `foreach` over a string otherwise than \
             docs/elaboration-coverage.md records; make the record again: {sorry:?} {printed:?}"
        );
    }
    // Read as Verilog-2005, `foreach` is an identifier, and the statement
    // a call of a task followed by a syntax error.
    let verilog = concat!(
        "module top;\n",
        "  reg [3:0] A;\n",
        "  integer c;\n",
        "  initial begin\n",
        "    c = 0;\n",
        "    foreach (A[i]) c = c + 1;\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::Verilog2005.parse(verilog);
    assert!(
        !parsed.is_ok(),
        "read as Verilog-2005, a `foreach` statement is a syntax error"
    );
    let source = work.path().join("verilog0.v");
    let model = work.path().join("verilog0.vvp");
    fs::write(&source, verilog).expect("the source");
    for (simulator, _path, version) in &references {
        let flags = reference_flags(simulator, Language::Verilog2005);
        let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
        let as_recorded = match *simulator {
            "iverilog" => !accepted && printed.contains("syntax error"),
            _ => accepted,
        };
        assert!(
            as_recorded,
            "{simulator} {version} reads a `foreach` as Verilog-2005 otherwise than \
             docs/elaboration-coverage.md records; make the record again: {printed}"
        );
    }
}

/// A task and a function declared in a module are held in the design with
/// their arguments and the body a call reaches, and each call names the
/// subroutine with its actuals in the order the declaration lists its
/// arguments (IEEE 1364-2005 clause 10; IEEE 1800 clause 13). With the
/// pinned references, both run the two programs alike; the lines are the
/// values the bodies compute.
#[test]
fn tasks_and_functions_run_as_the_references_run_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "tasks-functions");
    // A program, its language, the generation Icarus Verilog reads it as,
    // the lines both references print, and the statements iapyx lowers.
    type Program<'a> = (&'a str, Language, &'a str, &'a [&'a str], &'a [&'a str]);
    let programs: [Program; 2] = [
        (
            concat!(
                "module top;\n",
                "  reg [7:0] r;\n",
                "  reg q;\n",
                "  function [7:0] f;\n",
                "    input [7:0] a;\n",
                "    input b;\n",
                "    reg [3:0] c;\n",
                "    begin c = a[3:0]; f = a + b + c; end\n",
                "  endfunction\n",
                "  function integer g(input integer x, input integer y);\n",
                "    g = x * y;\n",
                "  endfunction\n",
                "  task t;\n",
                "    input [3:0] p;\n",
                "    output q;\n",
                "    reg q;\n",
                "    integer i;\n",
                "    begin\n",
                "      q = p == 5;\n",
                "      for (i = 0; i < 2; i = i + 1) $display(\"t %0d %0d\", i, p);\n",
                "    end\n",
                "  endtask\n",
                "  task nop;\n",
                "    begin end\n",
                "  endtask\n",
                "  initial begin\n",
                "    r = f(1, 2) + g(3, 4);\n",
                "    t(4'd5, q);\n",
                "    nop;\n",
                "    $display(\"top %0d %0d\", r, q);\n",
                "  end\n",
                "endmodule\n",
            ),
            Language::Verilog2005,
            "-g2005",
            &["t 0 5", "t 1 5", "top 14 1"],
            &[
                "begin r = f(1, 2) + g(3, 4); t(4'd5, q); nop(); $display(\"top %0d %0d\", r, q); end",
            ],
        ),
        (
            concat!(
                "module top;\n",
                "  int r;\n",
                "  function automatic int add(input int x, input int y); return x + y; endfunction\n",
                "  task automatic double(output int q, input int a);\n",
                "    q = a * 2;\n",
                "    return;\n",
                "  endtask\n",
                "  function void show(int n); $display(\"v %0d\", n); endfunction\n",
                "  initial begin\n",
                "    r = add(.y(20), .x(3));\n",
                "    double(.a(r), .q(r));\n",
                "    show(r);\n",
                "    $display(\"top %0d\", r);\n",
                "  end\n",
                "endmodule\n",
            ),
            Language::SystemVerilog,
            "-g2012",
            &["v 46", "top 46"],
            &[
                "begin r = add(3, 20); double(r, r); show(r); $display(\"top %0d\", r); end",
            ],
        ),
    ];
    let mut failures = Vec::new();
    for (index, (source, language, generation, expected, lowered)) in programs.iter().enumerate() {
        let parsed = language.parse(source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        if found.has_errors() || !found.design.is_complete() {
            failures.push(format!("case {index}: iapyx reports: {}", found.render()));
        }
        let statements = found
            .design
            .roots()
            .iter()
            .flat_map(|root| found.design.processes_of(*root))
            .filter_map(|process| match &found.design.process(process).kind {
                ProcessKind::Procedural { body, .. } => Some(found.design.stmt_text(*body)),
                _ => None,
            })
            .collect::<Vec<_>>();
        let lowered: Vec<String> = lowered
            .iter()
            .map(|statement| statement.to_string())
            .collect();
        if statements != lowered {
            failures.push(format!(
                "case {index}: lowered {statements:?}, wanted {lowered:?}"
            ));
        }
        let path = work.path().join(format!("case{index}.v"));
        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            let output = match *simulator {
                "iverilog" => run_iverilog_as(generation, &path, work.path(), index),
                _ => run_verilator_as(
                    Some(if *generation == "-g2005" {
                        "1364-2005"
                    } else {
                        "1800-2017"
                    }),
                    &path,
                    work.path(),
                    index,
                ),
            }
            .unwrap_or_else(|error| {
                failures.push(format!("case {index}, {simulator}: {error}"));
                String::new()
            });
            // `lines` sorts and drops the report a simulator prints.
            let mut expected: Vec<String> = expected.iter().map(|line| line.to_string()).collect();
            expected.sort();
            if lines(&output) != expected {
                failures.push(format!(
                    "case {index}, {simulator} {version}: printed {output:?}, wanted {expected:?}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A default value of an input argument (IEEE 1800 §13.5.4) is used by a
/// call that omits the argument: by position, `f(5)`, by name, `f(.c(7))`,
/// with an empty argument, `f(, 6)`, an empty named argument, `f(1, .b())`,
/// or a comma that ends the list, `f(5, 6,)`; a default names a parameter
/// or a variable of the instance. With the pinned references, both run the
/// program alike, and each call lowers with the default as its actual.
/// Both refuse an argument with no default that a call omits, and a comma
/// after a full list; each is an error at the call here. A comma after a
/// named argument Icarus Verilog reads and Verilator refuses. Read as
/// Verilog-2005, a default value is a syntax error here and in Icarus
/// Verilog, and Verilator reads it. A default that names an argument
/// declared before it Verilator reads and Icarus Verilog faults on, and
/// one that names a variable declared after it is refused here as both
/// refuse it. The disagreements are recorded in `elaboration-coverage.md`.
#[test]
fn default_argument_values_run_as_the_references_run_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "default-arguments");
    let source = concat!(
        "module top;\n",
        "  parameter W = 8;\n",
        "  int m;\n",
        "  function automatic int f(input int a = 1, input int b = 2, input int c = 3);\n",
        "    return a * 100 + b * 10 + c;\n",
        "  endfunction\n",
        "  function automatic int p(input int a = W);\n",
        "    return a;\n",
        "  endfunction\n",
        "  function automatic int v(input int a = m);\n",
        "    return a;\n",
        "  endfunction\n",
        "  task automatic t(output int q, input int n = 7);\n",
        "    q = n;\n",
        "  endtask\n",
        "  int r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, q1, q2;\n",
        "  initial begin\n",
        "    m = 3;\n",
        "    r1 = f();\n",
        "    r2 = f(5);\n",
        "    r3 = f(.c(7));\n",
        "    r4 = f(4, .b(6));\n",
        "    r5 = f(, 6);\n",
        "    r6 = f(5, , 7);\n",
        "    r7 = f(1, .b());\n",
        "    r8 = f(5, 6,);\n",
        "    r9 = p();\n",
        "    r10 = v();\n",
        "    t(q1);\n",
        "    t(q2, 9);\n",
        "    $display(\"f %0d %0d %0d %0d %0d %0d %0d %0d\", r1, r2, r3, r4, r5, r6, r7, r8);\n",
        "    $display(\"p %0d v %0d t %0d %0d\", r9, r10, q1, q2);\n",
        "  end\n",
        "endmodule\n",
    );
    let expected = ["f 123 523 127 463 163 527 123 563", "p 8 v 3 t 7 9"];
    let lowered = [
        "begin m = 3; r1 = f(1, 2, 3); r2 = f(5, 2, 3); r3 = f(1, 2, 7); r4 = f(4, 6, 3); \
         r5 = f(1, 6, 3); r6 = f(5, 2, 7); r7 = f(1, 2, 3); r8 = f(5, 6, 3); r9 = p(W); \
         r10 = v(m); t(q1, 7); t(q2, 9); \
         $display(\"f %0d %0d %0d %0d %0d %0d %0d %0d\", r1, r2, r3, r4, r5, r6, r7, r8); \
         $display(\"p %0d v %0d t %0d %0d\", r9, r10, q1, q2); end",
    ];
    let mut failures = Vec::new();
    let parsed = Language::SystemVerilog.parse(source);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    if found.has_errors() || !found.design.is_complete() {
        failures.push(format!("the program: iapyx reports: {}", found.render()));
    }
    let statements = found
        .design
        .roots()
        .iter()
        .flat_map(|root| found.design.processes_of(*root))
        .filter_map(|process| match &found.design.process(process).kind {
            ProcessKind::Procedural { body, .. } => Some(found.design.stmt_text(*body)),
            _ => None,
        })
        .collect::<Vec<_>>();
    if statements != lowered {
        failures.push(format!(
            "the program: lowered {statements:?}, wanted {lowered:?}"
        ));
    }
    let path = work.path().join("program.sv");
    fs::write(&path, source).expect("the source");
    let mut wanted: Vec<String> = expected.iter().map(|line| line.to_string()).collect();
    wanted.sort();
    for (simulator, _, version) in &references {
        let output = match *simulator {
            "iverilog" => run_iverilog_as("-g2012", &path, work.path(), 0),
            _ => run_verilator_as(Some("1800-2017"), &path, work.path(), 0),
        }
        .unwrap_or_else(|error| {
            failures.push(format!("the program, {simulator}: {error}"));
            String::new()
        });
        // `lines` sorts and drops the report a simulator prints.
        if lines(&output) != wanted {
            failures.push(format!(
                "the program, {simulator} {version}: printed {output:?}, wanted {wanted:?}"
            ));
        }
    }
    // A call that omits an argument with no default, or gives a comma
    // after its last argument: both references refuse each.
    const DECLARATIONS: &str = concat!(
        "  function automatic int f(input int a = 1, input int b = 2, input int c = 3);\n",
        "    return a + b + c;\n",
        "  endfunction\n",
        "  function automatic int h(input int a, input int b = 2, input int c);\n",
        "    return a + b + c;\n",
        "  endfunction\n",
        "  int r;\n",
    );
    let cases: [(&str, &str, &str); 4] = [
        (
            "r = h();",
            "top.sv:10:9: error: the argument `a` of the function `h` is not given by the call",
            "has been called with missing/empty parameters",
        ),
        (
            "r = h(, 2, 3);",
            "top.sv:10:9: error: the argument `a` of the function `h` is not given by the call",
            "has been called with missing/empty parameters",
        ),
        (
            "r = h(1, .c());",
            "top.sv:10:9: error: the argument `c` of the function `h` is not given by the call",
            "has been called with missing/empty parameters",
        ),
        (
            "r = f(1, 2, 3,);",
            "top.sv:10:9: error: the function `f` takes 3 arguments, and the call gives 4",
            "Too many arguments (4, expecting 3)",
        ),
    ];
    for (index, (statement, error, icarus)) in cases.iter().enumerate() {
        let source = format!(
            "module top;\n{DECLARATIONS}  initial begin\n    {statement}\n  end\nendmodule\n"
        );
        let Err(reported) = ours(&source, Language::SystemVerilog) else {
            failures.push(format!("case {index}: iapyx accepted `{statement}`"));
            continue;
        };
        if !reported.contains(error) {
            failures.push(format!(
                "case {index}: iapyx reports {reported:?}, wanted `{error}`"
            ));
        }
        let path = work.path().join(format!("case{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            // `lint` is `Ok` when Verilator refuses the program.
            let printed = match *simulator {
                "iverilog" => run_iverilog(&path, work.path(), index).unwrap_err(),
                _ => match lint("verilator", &path) {
                    Ok(()) => String::new(),
                    Err(error) => {
                        failures.push(format!("case {index}, verilator: {error}"));
                        String::new()
                    }
                },
            };
            if *simulator == "iverilog" && !printed.contains(icarus) {
                failures.push(format!(
                    "case {index}, {simulator} {version}: printed {printed:?}, wanted `{icarus}`; \
                     make the record in docs/elaboration-coverage.md again"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // A comma that ends a list of named arguments: Icarus Verilog reads it
    // as an argument left out, Verilator refuses it with a syntax error,
    // and elaboration refuses it as an argument with no name after a
    // named one, as it refuses a written one. The disagreement is recorded
    // in `elaboration-coverage.md`.
    let source = format!("module top;\n{DECLARATIONS}  initial r = f(.c(7), );\nendmodule\n");
    let Err(reported) = ours(&source, Language::SystemVerilog) else {
        panic!("iapyx reads `f(.c(7), )`");
    };
    assert!(
        reported.contains(
            "an argument with no name follows a named one in the call of the function `f`"
        ),
        "{reported}"
    );
    let path = work.path().join("comma.sv");
    fs::write(&path, &source).expect("the source");
    for (simulator, _, version) in &references {
        let read = match *simulator {
            "iverilog" => run_iverilog(&path, work.path(), 9).is_ok(),
            _ => lint("verilator", &path).is_err(),
        };
        assert!(
            read == (*simulator == "iverilog"),
            "{simulator} {version} reads `f(.c(7), )` otherwise than docs/elaboration-coverage.md \
             records; make the record again"
        );
    }
    // Read as Verilog-2005, a default value is a syntax error here, as
    // Icarus Verilog 13.0 refuses it; Verilator reads it. The disagreement
    // is recorded in `elaboration-coverage.md`.
    let verilog = concat!(
        "module top;\n",
        "  reg [7:0] r;\n",
        "  function [7:0] f(input [7:0] a = 8'd1, input [7:0] b = 8'd2);\n",
        "    f = a + b;\n",
        "  endfunction\n",
        "  initial begin\n",
        "    r = f();\n",
        "    $display(\"r=%0d\", r);\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::Verilog2005.parse(verilog);
    assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
    let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
    let rendered = found.render();
    assert!(found.has_errors(), "read as Verilog-2005: {rendered}");
    assert!(
        rendered.contains("a default value of an argument requires SystemVerilog"),
        "read as Verilog-2005: {rendered}"
    );
    let path = work.path().join("verilog.v");
    fs::write(&path, verilog).expect("the source");
    for (simulator, _, version) in &references {
        if *simulator != "iverilog" {
            let output = run_verilator_as(Some("1364-2005"), &path, work.path(), 10)
                .unwrap_or_else(|error| {
                    panic!("{simulator} {version} refuses a default read as 1364-2005: {error}")
                });
            assert_eq!(
                lines(&output),
                ["r=3"],
                "{simulator} {version} runs a default read as 1364-2005 otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {output:?}"
            );
            continue;
        }
        let printed = run_iverilog_as("-g2005", &path, work.path(), 10).unwrap_err();
        assert!(
            printed.contains("Task/function default argument requires SystemVerilog"),
            "{simulator} {version} reads a default as Verilog-2005 otherwise than \
             docs/elaboration-coverage.md records; make the record again: {printed}"
        );
    }
    // A default that names an argument declared before it: Verilator reads
    // it, and Icarus Verilog stops with a fault of the tool as it runs.
    // Elaboration lowers it in the scope of the subroutine, as Verilator
    // reads it. No reference value compares for Icarus Verilog.
    let source = concat!(
        "module top;\n",
        "  function automatic int fa(input int a = 1, input int b = a + 1);\n",
        "    return a * 100 + b;\n",
        "  endfunction\n",
        "  int r1, r2;\n",
        "  initial begin\n",
        "    r1 = fa();\n",
        "    r2 = fa(3);\n",
        "    $display(\"r1=%0d r2=%0d\", r1, r2);\n",
        "  end\n",
        "endmodule\n",
    );
    let path = work.path().join("argument.sv");
    fs::write(&path, source).expect("the source");
    assert!(
        ours(source, Language::SystemVerilog).is_ok(),
        "iapyx refuses a default that names an argument declared before it"
    );
    for (simulator, _, version) in &references {
        let outcome = match *simulator {
            "iverilog" => run_iverilog(&path, work.path(), 11),
            _ => run_verilator(&path, work.path(), 11),
        };
        let as_recorded = match *simulator {
            "iverilog" => outcome.is_err(),
            _ => matches!(&outcome, Ok(output) if lines(output) == ["r1=102 r2=304"]),
        };
        assert!(
            as_recorded,
            "{simulator} {version} reads a default that names an argument otherwise than \
             docs/elaboration-coverage.md records; make the record again: {outcome:?}"
        );
    }
    // A default that names a variable declared after it: both refuse a
    // variable of the body, and Icarus Verilog one of the module declared
    // after the function too, where Verilator reads it. Elaboration
    // refuses each as a read before a declaration, as a process does.
    let cases: [(&str, bool); 2] = [
        (
            "  function automatic int f(input int a = c);\n    int c;\n    return a;\n  endfunction\n",
            true,
        ),
        (
            "  function automatic int f(input int a = c);\n    return a;\n  endfunction\n  int c = 5;\n",
            false,
        ),
    ];
    for (index, (declarations, verilator_refuses)) in cases.iter().enumerate() {
        let source =
            format!("module top;\n  int r;\n{declarations}  initial r = f();\nendmodule\n");
        let Err(reported) = ours(&source, Language::SystemVerilog) else {
            panic!("iapyx reads `{declarations}`")
        };
        assert!(
            reported.contains("`c` is used before its declaration"),
            "{declarations}: {reported}"
        );
        let path = work.path().join(format!("later{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            if *simulator == "iverilog" {
                let printed = run_iverilog(&path, work.path(), 12 + index).unwrap_err();
                assert!(
                    printed.contains("Check for declaration after use"),
                    "{simulator} {version} reads a default that names a later variable otherwise \
                     than docs/elaboration-coverage.md records; make the record again: {printed}"
                );
            } else {
                // `lint` is `Ok` when Verilator refuses the program.
                assert_eq!(
                    lint(simulator, &path).is_ok(),
                    *verilator_refuses,
                    "{simulator} {version} reads a default that names a later variable otherwise \
                     than docs/elaboration-coverage.md records; make the record again"
                );
            }
        }
    }
}

/// A comma that ends the list of arguments of a call in a constant
/// expression is an argument the call leaves out, as both references read
/// it, where the typing layer counted none. Before the last argument the
/// function takes, it takes the default of its port, and a parameter it
/// initializes has one value in elaboration, in Icarus Verilog and in
/// Verilator. After the last argument, both references refuse the call, in
/// a parameter initializer, in an arm that is not run and inside a constant
/// function, and so does elaboration, at the call; each refuses as well an
/// argument left out whose port has no default. After a named argument,
/// Icarus Verilog refuses a full list as too many arguments and reads a
/// shorter one as the argument left out, and Verilator refuses each with a
/// syntax error; elaboration refuses each, as a statement does. The
/// disagreements are recorded in `elaboration-coverage.md`.
#[test]
fn a_trailing_comma_in_a_constant_function_call_is_read_as_the_references_read_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "constant-trailing-comma");
    let source = concat!(
        "module top;\n",
        "  function automatic int f(input int a, input int b = 2, input int c = 3);\n",
        "    return a + b + c;\n",
        "  endfunction\n",
        "  function automatic int g(input int a);\n",
        "    return f(5, 6,);\n",
        "  endfunction\n",
        "  parameter P1 = f(5, 6,);\n",
        "  parameter P2 = 1 ? 42 : f(5, 6,);\n",
        "  parameter P3 = g(1);\n",
        "  initial $display(\"%m %0d %0d %0d\", P1, P2, P3);\n",
        "endmodule\n",
    );
    let expected = ["top 14 42 14"];
    assert_eq!(ours(source, Language::SystemVerilog).unwrap(), expected);
    let path = work.path().join("program.sv");
    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in &references {
        let printed = match *simulator {
            "iverilog" => run_iverilog(&path, work.path(), 0),
            _ => run_verilator(&path, work.path(), 0),
        }
        .unwrap_or_else(|error| panic!("the program, {simulator}: {error}"));
        assert_eq!(
            lines(&printed),
            expected,
            "{simulator} {version} runs a trailing comma in a constant expression otherwise than \
             docs/elaboration-coverage.md records; make the record again: {printed:?}"
        );
    }
    // A comma after the last argument the function takes, and an argument
    // left out whose port has no default: both references refuse each,
    // wherever the call stands, and elaboration refuses each at the call.
    const DECLARATIONS: &str = concat!(
        "  function automatic int f(input int a, input int b, input int c);\n",
        "    return a + b + c;\n",
        "  endfunction\n",
        "  function automatic int g(input int a);\n",
        "    return f(5, 6, 7,);\n",
        "  endfunction\n",
    );
    let cases: [(&str, &str, &str, &str); 4] = [
        (
            "  parameter P = f(5, 6, 7,);\n",
            "top.sv:8:17: error: `f` takes at most 3 arguments",
            "Too many arguments (4, expecting 3)",
            "Too many arguments in call to function 'f'",
        ),
        (
            "  parameter P = 1 ? 42 : f(5, 6, 7,);\n",
            "top.sv:8:26: error: `f` takes at most 3 arguments",
            "Too many arguments (4, expecting 3)",
            "Too many arguments in call to function 'f'",
        ),
        (
            "  parameter P = g(1);\n",
            "top.sv:6:12: error: `f` takes at most 3 arguments",
            "Too many arguments (4, expecting 3)",
            "Too many arguments in call to function 'f'",
        ),
        (
            "  parameter P = f(5, 6,);\n",
            "top.sv:8:17: error: the argument `c` of `f` has no default value",
            "has been called with missing/empty parameters",
            "Missing argument on non-defaulted argument 'c'",
        ),
    ];
    for (index, (parameter, error, icarus, verilator)) in cases.iter().enumerate() {
        let source = format!("module top;\n{DECLARATIONS}{parameter}endmodule\n");
        let Err(reported) = ours(&source, Language::SystemVerilog) else {
            panic!("case {index}: iapyx accepts `{parameter}`");
        };
        assert!(
            reported.contains(error),
            "case {index}: iapyx reports {reported:?}, wanted `{error}`"
        );
        let path = work.path().join(format!("case{index}.sv"));
        fs::write(&path, &source).expect("the source");
        let model = work.path().join(format!("case{index}.vvp"));
        for (simulator, _, version) in &references {
            let refusal = if *simulator == "iverilog" {
                *icarus
            } else {
                *verilator
            };
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(simulator, &flags, &path, &model);
            assert!(
                !accepted && printed.contains(refusal),
                "{simulator} {version}, case {index} reads `{parameter}` otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {printed}"
            );
        }
    }
    // A comma that ends a list of named arguments: Icarus Verilog refuses
    // a full list and reads a shorter one as the argument left out, and
    // Verilator refuses each with a syntax error. Elaboration refuses the
    // full list at the call and the shorter one at the comma, as a
    // statement does.
    const DEFAULTS: &str = concat!(
        "  function automatic int f(input int a, input int b = 2, input int c = 3);\n",
        "    return a + b + c;\n",
        "  endfunction\n",
    );
    let full =
        format!("module top;\n{DEFAULTS}  parameter P = f(.a(5), .b(6), .c(7),);\nendmodule\n");
    let Err(reported) = ours(&full, Language::SystemVerilog) else {
        panic!("iapyx reads `f(.a(5), .b(6), .c(7),)` in a constant expression");
    };
    assert!(
        reported.contains("top.sv:5:17: error: `f` takes at most 3 arguments"),
        "{reported}"
    );
    let path = work.path().join("named-full.sv");
    fs::write(&path, &full).expect("the source");
    let model = work.path().join("named.vvp");
    for (simulator, _, version) in &references {
        let refusal = if *simulator == "iverilog" {
            "Too many arguments (4, expecting 3)"
        } else {
            "syntax error, unexpected ')', expecting '.'"
        };
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, printed) = reference_stderr(simulator, &flags, &path, &model);
        assert!(
            !accepted && printed.contains(refusal),
            "{simulator} {version} reads `f(.a(5), .b(6), .c(7),)` otherwise than \
             docs/elaboration-coverage.md records; make the record again: {printed}"
        );
    }
    let shorter = format!(
        "module top;\n{DEFAULTS}  parameter P = f(.a(5), .b(6),);\n  initial $display(\"%m %0d\", P);\nendmodule\n"
    );
    let Err(reported) = ours(&shorter, Language::SystemVerilog) else {
        panic!("iapyx reads `f(.a(5), .b(6),)` in a constant expression");
    };
    assert!(
        reported
            .contains("top.sv:5:31: error: a positional argument cannot follow a named argument"),
        "{reported}"
    );
    let path = work.path().join("named-shorter.sv");
    fs::write(&path, &shorter).expect("the source");
    for (simulator, _, version) in &references {
        // `lint` is `Ok` when Verilator refuses the program.
        let read = match *simulator {
            "iverilog" => match run_iverilog(&path, work.path(), 9) {
                Ok(printed) => lines(&printed) == ["top 14"],
                Err(error) => panic!("{simulator} {version} refuses `f(.a(5), .b(6),)`: {error}"),
            },
            _ => lint(simulator, &path).is_err(),
        };
        assert!(
            read == (*simulator == "iverilog"),
            "{simulator} {version} reads `f(.a(5), .b(6),)` otherwise than docs/elaboration-coverage.md \
             records; make the record again"
        );
    }
}

/// An initializer of a variable a task or a function declares, `int b = 0`,
/// is the blocking assignment the declaration stands for, lowered in the
/// scope of the subroutine and held with it. With the pinned references,
/// both run the initializers alike: an `automatic` subroutine applies them
/// at each call, reading its arguments and the variables of the instance,
/// and a `static` one once, keeping what its variables hold between calls.
/// Read as Verilog-2005, the `=` is a syntax error here and in Icarus
/// Verilog, and Verilator reads it. A `static` initializer that reads a
/// module variable Icarus Verilog reads as 0 and Verilator as the value of
/// the variable, and one that reads an argument Verilator refuses and
/// Icarus Verilog reads; elaboration lowers each in the scope of the
/// subroutine. The disagreements are recorded in `elaboration-coverage.md`.
#[test]
fn subroutine_variable_initializers_run_as_the_references_run_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "subroutine-initializers");
    let source = concat!(
        "module leaf(output wire q);\n",
        "  assign q = 1'b1;\n",
        "endmodule\n",
        "module top;\n",
        "  leaf u(implicit_q);\n",
        "  function automatic logic wired();\n",
        "    logic x = implicit_q;\n",
        "    return x;\n",
        "  endfunction\n",
        "  initial #1 $display(\"implicit %0d\", wired());\n",
        "  parameter W = 8;\n",
        "  int m, r1, r2, r3, r4, r5, r6, q1, q2;\n",
        "  function automatic int fa(input int a);\n",
        "    int b = a * 10;\n",
        "    int c = b + W;\n",
        "    return c;\n",
        "  endfunction\n",
        "  function automatic int fv;\n",
        "    int b = m + 1;\n",
        "    return b;\n",
        "  endfunction\n",
        "  function int fs;\n",
        "    int count = 0;\n",
        "    count = count + 1;\n",
        "    return count;\n",
        "  endfunction\n",
        "  task automatic tt(input int n, output int o);\n",
        "    int acc = 1;\n",
        "    for (int i = 1; i <= n; i++) acc = acc * i;\n",
        "    o = acc;\n",
        "  endtask\n",
        "  task automatic separate;\n",
        "    output q;\n",
        "    reg q = 1;\n",
        "  endtask\n",
        "  reg v;\n",
        "  function automatic int forward();\n",
        "    int x = later();\n",
        "    return x;\n",
        "  endfunction\n",
        "  function automatic int later(input int n = 3);\n",
        "    return n + 1;\n",
        "  endfunction\n",
        "  function automatic int recurse(input int n);\n",
        "    int x = n == 0 ? 0 : recurse(n-1);\n",
        "    return x + 1;\n",
        "  endfunction\n",
        "  initial begin\n",
        "    m = 3;\n",
        "    r1 = fa(3);\n",
        "    r2 = fa(4);\n",
        "    r3 = fv();\n",
        "    r4 = fs();\n",
        "    r5 = fs();\n",
        "    r6 = fs();\n",
        "    tt(3, q1);\n",
        "    tt(5, q2);\n",
        "    $display(\"fa %0d %0d fv %0d fs %0d %0d %0d tt %0d %0d\", r1, r2, r3, r4, r5, r6, q1, q2);\n",
        "    $display(\"calls %0d %0d\", forward(), recurse(3));\n",
        "    separate(v);\n",
        "    $display(\"v=%b\", v);\n",
        "  end\n",
        "endmodule\n",
    );
    let expected = [
        "fa 38 48 fv 4 fs 1 2 3 tt 6 120",
        "calls 4 4",
        "implicit 1",
        "v=1",
    ];
    let held: [(&str, Vec<(&str, &str)>); 9] = [
        ("wired", vec![("top.wired.x", "implicit_q")]),
        ("fa", vec![("top.fa.b", "a * 10"), ("top.fa.c", "b + W")]),
        ("fv", vec![("top.fv.b", "m + 1")]),
        ("fs", vec![("top.fs.count", "0")]),
        ("tt", vec![("top.tt.acc", "1")]),
        ("separate", vec![("top.separate.q", "1")]),
        ("forward", vec![("top.forward.x", "later(3)")]),
        ("later", vec![]),
        (
            "recurse",
            vec![("top.recurse.x", "n == 0 ? 0 : recurse(n - 1)")],
        ),
    ];
    let mut failures = Vec::new();
    let parsed = Language::SystemVerilog.parse(source);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    if found.has_errors() || !found.design.is_complete() {
        failures.push(format!("the program: iapyx reports: {}", found.render()));
    }
    let mut lowered: Vec<(String, Vec<(String, String)>)> = found
        .design
        .subroutines()
        .iter()
        .map(|subroutine| {
            (
                subroutine.name.clone(),
                subroutine
                    .initializers
                    .iter()
                    .map(|initializer| {
                        (
                            found.design.object_path(initializer.object),
                            found.design.expr_text(initializer.value),
                        )
                    })
                    .collect(),
            )
        })
        .collect();
    lowered.sort_by(|a, b| a.0.cmp(&b.0));
    let lowered: Vec<(&str, Vec<(&str, &str)>)> = lowered
        .iter()
        .map(|(name, initializers)| {
            (
                name.as_str(),
                initializers
                    .iter()
                    .map(|(object, value)| (object.as_str(), value.as_str()))
                    .collect(),
            )
        })
        .collect();
    let mut wanted: Vec<(&str, Vec<(&str, &str)>)> = held.to_vec();
    wanted.sort_by(|a, b| a.0.cmp(b.0));
    if lowered != wanted {
        failures.push(format!("the program: held {lowered:?}, wanted {wanted:?}"));
    }
    let path = work.path().join("program.sv");
    fs::write(&path, source).expect("the source");
    let mut wanted: Vec<String> = expected.iter().map(|line| line.to_string()).collect();
    wanted.sort();
    for (simulator, _, version) in &references {
        let output = match *simulator {
            "iverilog" => run_iverilog_as("-g2012", &path, work.path(), 20),
            _ => run_verilator_as(Some("1800-2017"), &path, work.path(), 20),
        }
        .unwrap_or_else(|error| {
            failures.push(format!("the program, {simulator}: {error}"));
            String::new()
        });
        // `lines` sorts and drops the report a simulator prints.
        if lines(&output) != wanted {
            failures.push(format!(
                "the program, {simulator} {version}: printed {output:?}, wanted {wanted:?}"
            ));
        }
    }
    // The separate declaration of an inout also initializes its formal.
    // Icarus and Verilator differ on the order of initialization and copy-in.
    let source = concat!(
        "module top;\n",
        "  task automatic t;\n",
        "    inout q;\n",
        "    reg q = 1;\n",
        "  endtask\n",
        "  reg v = 0;\n",
        "  initial begin t(v); $display(\"inout=%b\", v); end\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(
        !found.has_errors() && found.design.is_complete(),
        "{}",
        found.render()
    );
    let task = &found.design.subroutines()[0];
    assert_eq!(task.initializers.len(), 1);
    assert_eq!(task.initializers[0].object, task.arguments[0].object);
    let path = work.path().join("inout.sv");
    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in &references {
        let output = match *simulator {
            "iverilog" => run_iverilog_as("-g2012", &path, work.path(), 25),
            _ => run_verilator_as(Some("1800-2017"), &path, work.path(), 25),
        }
        .unwrap_or_else(|error| panic!("{simulator} {version} refuses it: {error}"));
        let expected = match *simulator {
            "iverilog" => "inout=1",
            _ => "inout=0",
        };
        assert_eq!(lines(&output), [expected], "{simulator} {version}");
    }
    // The return variable and a separately declared input take their own
    // initializer too. The references differ on an input: Icarus prints the
    // initializer and Verilator the actual.
    let source = concat!(
        "module top;\n",
        "  function automatic f; reg f = 1; endfunction\n",
        "  task automatic t; input q; reg q = 1; $display(\"q=%b\", q); endtask\n",
        "  reg v = 0;\n",
        "  initial begin $display(\"f=%b\", f()); t(v); end\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(
        !found.has_errors() && found.design.is_complete(),
        "{}",
        found.render()
    );
    for subroutine in found.design.subroutines() {
        assert_eq!(subroutine.initializers.len(), 1, "{}", subroutine.name);
    }
    let path = work.path().join("input.sv");
    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in &references {
        let output = match *simulator {
            "iverilog" => run_iverilog_as("-g2012", &path, work.path(), 26),
            _ => run_verilator_as(Some("1800-2017"), &path, work.path(), 26),
        }
        .unwrap_or_else(|error| panic!("{simulator} {version} refuses it: {error}"));
        let expected = match *simulator {
            "iverilog" => ["f=1", "q=1"],
            _ => ["f=1", "q=0"],
        };
        assert_eq!(lines(&output), expected, "{simulator} {version}");
    }
    // Read as Verilog-2005, a variable declaration assignment in a task or
    // a function is a syntax error at the `=` here and in Icarus Verilog,
    // and Verilator reads it. The disagreement is recorded in
    // `elaboration-coverage.md`.
    let verilog = concat!(
        "module top;\n",
        "  reg [7:0] r;\n",
        "  function [7:0] f;\n",
        "    reg [7:0] a = 8'd3;\n",
        "    f = a;\n",
        "  endfunction\n",
        "  initial begin\n",
        "    r = f();\n",
        "    $display(\"r=%0d\", r);\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::Verilog2005.parse(verilog);
    assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
    let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
    let rendered = found.render();
    assert!(found.has_errors(), "read as Verilog-2005: {rendered}");
    assert!(
        rendered.contains(
            "a variable declaration assignment inside a task or a function requires SystemVerilog"
        ),
        "read as Verilog-2005: {rendered}"
    );
    let path = work.path().join("verilog.v");
    fs::write(&path, verilog).expect("the source");
    for (simulator, _, version) in &references {
        if *simulator != "iverilog" {
            let output = run_verilator_as(Some("1364-2005"), &path, work.path(), 21)
                .unwrap_or_else(|error| {
                    panic!(
                        "{simulator} {version} refuses an initializer read as 1364-2005: {error}"
                    )
                });
            assert_eq!(
                lines(&output),
                ["r=3"],
                "{simulator} {version} runs an initializer read as 1364-2005 otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {output:?}"
            );
            continue;
        }
        let printed = run_iverilog_as("-g2005", &path, work.path(), 21).unwrap_err();
        assert!(
            printed
                .contains("Variable declaration assignments are only allowed at the module level"),
            "{simulator} {version} reads an initializer as Verilog-2005 otherwise than \
             docs/elaboration-coverage.md records; make the record again: {printed}"
        );
    }
    // A `static` initializer that reads a module variable: Icarus Verilog
    // reads 0 and Verilator the value of the variable; elaboration lowers
    // it in the scope of the subroutine, naming the variable of the instance.
    let source = concat!(
        "module top;\n",
        "  integer m = 3;\n",
        "  function int f;\n",
        "    int c = m + 1;\n",
        "    return c;\n",
        "  endfunction\n",
        "  initial $display(\"static %0d\", f());\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(
        !found.has_errors() && found.design.is_complete(),
        "iapyx refuses a `static` initializer that reads a module variable: {}",
        found.render()
    );
    let path = work.path().join("module.sv");
    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in &references {
        let output = match *simulator {
            "iverilog" => run_iverilog(&path, work.path(), 22),
            _ => run_verilator(&path, work.path(), 22),
        }
        .unwrap_or_else(|error| panic!("{simulator} {version} refuses it: {error}"));
        let printed = match *simulator {
            "iverilog" => "static 0",
            _ => "static 4",
        };
        assert_eq!(
            lines(&output),
            [printed],
            "{simulator} {version} reads a `static` initializer of a module variable otherwise \
             than docs/elaboration-coverage.md records; make the record again: {output:?}"
        );
    }
    // A `static` initializer that reads an argument: Verilator refuses it,
    // and Icarus Verilog reads 0. Elaboration lowers it in the scope of
    // the subroutine, naming the argument.
    let source = concat!(
        "module top;\n",
        "  function int f(input int a);\n",
        "    int b = a * 10;\n",
        "    return b;\n",
        "  endfunction\n",
        "  initial $display(\"arg %0d\", f(3));\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(
        !found.has_errors() && found.design.is_complete(),
        "iapyx refuses a `static` initializer that reads an argument: {}",
        found.render()
    );
    let path = work.path().join("argument.sv");
    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in &references {
        match *simulator {
            "iverilog" => {
                let output = run_iverilog(&path, work.path(), 23)
                    .unwrap_or_else(|error| panic!("{simulator} {version} refuses it: {error}"));
                assert_eq!(
                    lines(&output),
                    ["arg 0"],
                    "{simulator} {version} reads a `static` initializer of an argument otherwise \
                     than docs/elaboration-coverage.md records; make the record again: {output:?}"
                );
            }
            _ => assert!(
                lint(simulator, &path).is_ok(),
                "{simulator} {version} reads a `static` initializer of an argument otherwise than \
                 docs/elaboration-coverage.md records; make the record again"
            ),
        }
    }
    // Static initializers run even if a call never reaches their subroutine.
    let source = concat!(
        "module top;\n",
        "  function int unused();\n",
        "    int x = missing;\n",
        "    return x;\n",
        "  endfunction\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(
        found.has_errors()
            && found
                .render()
                .contains("top.sv:3:13: error: nothing declares `missing`"),
        "{}",
        found.render()
    );
    let path = work.path().join("uncalled-static.sv");
    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in &references {
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, stderr) =
            reference_stderr(simulator, &flags, &path, &work.path().join("case24.vvp"));
        assert!(
            !accepted && stderr.contains("missing"),
            "{simulator} {version}: {stderr}"
        );
    }
    // A startup initializer's type query requires the argument or return
    // type even if the function is never called.
    for (index, (header, operand, column)) in [
        ("int f(input logic [MISSING:0] data)", "data", 38),
        ("logic [MISSING:0] f()", "f", 26),
    ]
    .into_iter()
    .enumerate()
    {
        let source = format!(
            "module top;\n  function static {header};\n    int width = $bits({operand});\n    return width;\n  endfunction\nendmodule\n"
        );
        let Err(rendered) = ours(&source, Language::SystemVerilog) else {
            failures.push(format!("iapyx accepted an invalid type in `{header}`"));
            continue;
        };
        let expected =
            format!("top.sv:2:{column}: error: `MISSING` is not a name this scope knows");
        assert!(rendered.contains(&expected), "{rendered}");
        let path = work.path().join(format!("invalid-type{index}.sv"));
        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, stderr) = reference_stderr(
                simulator,
                &flags,
                &path,
                &work.path().join(format!("invalid-type{index}.vvp")),
            );
            assert!(
                !accepted && stderr.contains("MISSING"),
                "{simulator} {version}: {stderr}"
            );
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Read as Verilog-2005, a default value of an argument and a variable
/// declaration assignment in a task, a function or a named block are refused
/// by Icarus Verilog 13.0 wherever the declaration stands: in the module, in
/// a branch of a generate construct the design does not take and in a module
/// only such a branch instantiates, called or not. Verilator reads each. The
/// disagreements are recorded in `elaboration-coverage.md`.
#[test]
fn verilog_2005_defaults_and_initializers_are_refused_wherever_icarus_refuses_them() {
    const ASSIGNMENT: &str =
        "Variable declaration assignments are only allowed at the module level";
    let forms = [
        (
            "function f(input a, input b = 1); f = a; endfunction",
            "a default value of an argument requires SystemVerilog",
            "Task/function default argument requires SystemVerilog",
        ),
        (
            "task t; input a; integer c = 0; ; endtask",
            "a variable declaration assignment inside a task or a function requires SystemVerilog",
            ASSIGNMENT,
        ),
        (
            "task t; input a; begin : k integer c = 0; c = 1; end endtask",
            "a variable declaration assignment inside a block requires SystemVerilog",
            ASSIGNMENT,
        ),
        (
            "initial begin : k integer c = 0; c = 1; end",
            "a variable declaration assignment inside a block requires SystemVerilog",
            ASSIGNMENT,
        ),
    ];
    let places = [
        "module top;\nFORM\nendmodule\n",
        "module top;\ngenerate if (0) begin : g\nFORM\nend endgenerate\nendmodule\n",
        "module leaf;\nFORM\nendmodule\nmodule top;\n\
         generate if (0) begin : g leaf u(); end endgenerate\nendmodule\n",
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "verilog-2005-placement");
    for (row, (form, message, refusal)) in forms.iter().enumerate() {
        for (column, around) in places.iter().enumerate() {
            let program = around.replace("FORM", form);
            let error = ours(&program, Language::Verilog2005).unwrap_err();
            assert_eq!(error.matches(message).count(), 1, "{program}\n{error}");
            let source = work.path().join(format!("case{row}{column}.v"));
            fs::write(&source, &program).expect("the source");
            let model = work.path().join(format!("case{row}{column}.vvp"));
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, Language::Verilog2005);
                let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
                if *simulator == "iverilog" {
                    assert!(
                        !accepted && printed.contains(refusal),
                        "Icarus Verilog {version} reads this as Verilog-2005 otherwise than \
                         docs/elaboration-coverage.md records; make the record again:\n\
                         {program}\n{printed}"
                    );
                } else {
                    assert!(
                        accepted,
                        "Verilator {version} reads this as 1364-2005 otherwise than \
                         docs/elaboration-coverage.md records; make the record again:\n\
                         {program}\n{printed}"
                    );
                }
            }
        }
    }
}

/// Read as Verilog-2005, a declaration in a block without a name is refused
/// by Icarus Verilog 13.0 wherever the block stands: in the module, in a
/// branch of a generate construct the design does not take and in a module
/// only such a branch instantiates, in a process and in the body of a task
/// or a function, called or not, and in a function only a constant
/// expression calls. Verilator reads each. An `event`, a `parameter` and a
/// `localparam` of the form are the one disagreement: Icarus Verilog reads
/// the three under `-g2005`, where it refuses a variable, and elaboration
/// keeps the reading of the standard, as `elaboration-coverage.md` records.
#[test]
fn a_declaration_in_a_block_without_a_name_is_refused_wherever_icarus_refuses_it() {
    const REFUSAL: &str = "Variable declaration in unnamed block requires SystemVerilog.";
    const MESSAGE: &str = "a declaration in a block without a name requires SystemVerilog";
    let references = references();
    let work = Scratch::new("iapyx-elab", "unnamed-block-placement");
    // Elaboration reports the declaration once. Icarus Verilog refuses the
    // program under `-g2005`, or reads it where `read` says the standard
    // disagrees with it; Verilator reads it as 1364-2005.
    let check = |name: &str, program: &str, read: bool| {
        let error = ours(program, Language::Verilog2005).unwrap_err();
        assert_eq!(error.matches(MESSAGE).count(), 1, "{program}\n{error}");
        let source = work.path().join(format!("{name}.v"));
        fs::write(&source, program).expect("the source");
        let model = work.path().join(format!("{name}.vvp"));
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::Verilog2005);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            if *simulator != "iverilog" {
                assert!(
                    accepted,
                    "Verilator {version} reads this as 1364-2005 otherwise than \
                     docs/elaboration-coverage.md records; make the record again:\n\
                     {program}\n{printed}"
                );
            } else if read {
                assert!(
                    accepted,
                    "Icarus Verilog {version} refuses this as Verilog-2005, which \
                     docs/elaboration-coverage.md records it reads; make the record \
                     again:\n{program}\n{printed}"
                );
            } else {
                assert!(
                    !accepted && printed.contains(REFUSAL),
                    "Icarus Verilog {version} reads this as Verilog-2005 otherwise than \
                     docs/elaboration-coverage.md records; make the record again:\n\
                     {program}\n{printed}"
                );
            }
        }
    };
    let forms = [
        "initial begin integer i; i = 1; end",
        "initial fork integer i; i = 1; join",
        "task t; begin integer i; i = 1; end endtask",
        "function f; input a; begin integer i; i = a; f = i; end endfunction",
        "task t; begin integer i; i = 1; end endtask initial t;",
    ];
    let places = [
        "module top;\nFORM\nendmodule\n",
        "module top;\ngenerate if (0) begin : g\nFORM\nend endgenerate\nendmodule\n",
        "module leaf;\nFORM\nendmodule\nmodule top;\n\
         generate if (0) begin : g leaf u(); end endgenerate\nendmodule\n",
    ];
    for (row, form) in forms.iter().enumerate() {
        for (column, around) in places.iter().enumerate() {
            check(
                &format!("case{row}{column}"),
                &around.replace("FORM", form),
                false,
            );
        }
    }
    // A function only a constant expression calls, which is not lowered.
    check(
        "constant",
        "module top;\nfunction f; input a; begin integer i; i = a; f = i; end endfunction\n\
         localparam P = f(1);\nendmodule\n",
        false,
    );
    // The disagreement: Icarus Verilog 13.0 reads an `event`, a `parameter`
    // and a `localparam` of the form under `-g2005`, in a process and in a
    // branch the design does not take, where it refuses a variable.
    let declarations = ["event e;", "parameter N = 1;", "localparam N = 1;"];
    let arounds = [("", ""), ("generate if (0) begin : g ", " end endgenerate")];
    for (row, declaration) in declarations.iter().enumerate() {
        for (column, (before, after)) in arounds.iter().enumerate() {
            let program = format!(
                "module top;\n{before}initial begin {declaration} end{after}\n\
                                   endmodule\n"
            );
            check(&format!("read{row}{column}"), &program, true);
        }
    }
}

/// Fixed unpacked slices in initializer expressions (IEEE 1800 §7.4.6,
/// §7.6, §13.5). Icarus 13.0 rejects even the compatible array forms.
#[test]
fn subroutine_initializer_slice_expressions_match_verilator() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "initializer-slice-expressions");
    let path = work.path().join("top.sv");
    let call = |arguments| {
        format!(
        "function automatic int sum(input int a[2], input int b[2]); return a[0] + b[0]; endfunction
         task automatic t(input bit n);
           int w[4]; int b[2]; int x = sum({arguments}); $display(x);
         endtask initial t(1);"
    )
    };
    // An array query reads the bounds a slice writes (§20.7).
    let query = |array, declaration| {
        format!(
            "task automatic q(); {array}; {declaration}; $display(res[0]); endtask initial q();"
        )
    };
    for (items, compatible) in [
        (call("w[0:1], b"), true),
        (call("w[0:1], w"), false),
        (call("n ? w[0:1] : 0, b"), false),
        (
            query("int arr[8]", "int res[2] = arr[0 +: $left(arr[2:4])]"),
            true,
        ),
        (
            query("int arr[8]", "int res[3] = arr[0 +: $right(arr[2:4]) + 1]"),
            false,
        ),
        (
            query("int arr[7:0]", "int res[4] = arr[0 +: $left(arr[4:2])]"),
            true,
        ),
        (
            query("int arr[8]", "int res[2] = arr[0 +: $left(arr[2 +: 3])]"),
            true,
        ),
        (
            query(
                "int arr[8]",
                "int res[3] = arr[0 +: $right(arr[2 +: 3]) + 1]",
            ),
            false,
        ),
        (
            query("int arr[7:0]", "int res[4] = arr[0 +: $left(arr[4 -: 3])]"),
            true,
        ),
        (
            "function automatic bit f(input bit n);
            int w[4]; int a[2] = w[0 +: $bits(f(n)) + 1]; return n;
          endfunction initial $display(f(1));"
                .to_owned(),
            true,
        ),
    ] {
        let source = format!("module top; {items} endmodule");
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert_eq!(
            !found.has_errors(),
            compatible,
            "{items}: {}",
            found.render()
        );
        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, stderr) =
                reference_stderr(simulator, &flags, &path, &work.path().join("case.vvp"));
            assert_eq!(
                accepted,
                *simulator == "verilator" && compatible,
                "{simulator} {version}: {items}: {stderr}"
            );
        }
    }
}

/// A non-ANSI ref argument gets its type from its variable declaration
/// (IEEE 1800 §13.3, §13.5.2). An initializer that reads it follows the
/// unpacked array assignment rules (§7.6).
#[test]
fn a_local_initializer_uses_the_declared_type_of_a_ref_argument() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "ref-argument-initializer");
    let path = work.path().join("top.sv");
    for (local, display, expected_error) in [
        ("a[2]", r#"$display("copied=%0d,%0d", a[0], a[1]);"#, None),
        ("a", "$display(a);", Some(Code::Assignment)),
    ] {
        let source = format!(
            "module top;
               task automatic t;
                 ref q;
                 int q[2];
                 int {local} = q;
                 {display}
               endtask
               int v[2];
               initial begin v[0] = 3; v[1] = 7; t(v); $finish; end
             endmodule"
        );
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let codes: Vec<_> = found.diagnostics.iter().map(|d| d.code).collect();
        assert_eq!(
            codes,
            expected_error.as_slice(),
            "{local}: {}",
            found.render()
        );

        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            if *simulator == "verilator" && expected_error.is_none() {
                let output = run_verilator(&path, work.path(), 0).expect("run the array copy");
                assert_eq!(lines(&output), ["copied=3,7"], "{simulator} {version}");
            } else {
                let flags = reference_flags(simulator, Language::SystemVerilog);
                let (accepted, stderr) =
                    reference_stderr(simulator, &flags, &path, &work.path().join("case.vvp"));
                let reason = if *simulator == "iverilog" {
                    "Reference ports not supported"
                } else {
                    "not assignment compatible"
                };
                assert!(
                    !accepted && stderr.contains(reason),
                    "{simulator} {version}, {local}: {stderr}"
                );
            }
        }
    }
}

/// The type of a port reads the type of an argument declared before it
/// (IEEE 1800 §13.3, §13.4, §20.6.2): `input logic [$bits(a)-1:0] b` after
/// `input int a` is 32 bits wide in a constant call, in a call that runs,
/// in a task and in a non-ANSI declaration, where `input a; integer a;`
/// makes the argument an integer for the port between the two. Both
/// references read the argument where the module declares the name too.
#[test]
fn a_port_type_that_reads_the_type_of_an_argument_is_read_as_the_references_read_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "port-type-argument");
    let path = work.path().join("top.sv");
    let functions = "function automatic int f(input int a, input logic [$bits(a)-1:0] b = 0);
             return b;
           endfunction
           function automatic int w(input int a, input logic [$bits(a)-1:0] b = '1);
             return $bits(b);
           endfunction
           function automatic int n;
             input int a; input logic [$bits(a)-1:0] b;
             return b;
           endfunction
           function automatic int c;
             input a; input [$bits(a)-1:0] b; integer a;
             return $bits(b);
           endfunction";
    let constant = format!(
        "module shadow;
           localparam byte a = 0;
           function automatic int w(input int a, input logic [$bits(a)-1:0] b = '1);
             return $bits(b);
           endfunction
           localparam int W = w(4);
           initial $display(\"%m w=%0d\", W);
         endmodule
         module top;
           {functions}
           shadow s();
           localparam int F1 = f(4);
           localparam int F2 = f(4, 1);
           localparam int W = w(4);
           localparam int N = n(4, 1);
           localparam int C = c(4, 1);
           initial $display(\"%m f=%0d,%0d\", F1, F2);
           initial $display(\"%m w=%0d n=%0d c=%0d\", W, N, C);
         endmodule"
    );
    let running = format!(
        "module shadow;
           localparam byte a = 0;
           function automatic int w(input int a, input logic [$bits(a)-1:0] b = '1);
             return $bits(b);
           endfunction
           localparam int W = w(4);
           int x; initial begin x = w(4); $display(\"shadow=%0d,%0d\", W, x); end
         endmodule
         module top;
           {functions}
           shadow s();
           task automatic t(input int a, input logic [$bits(a)-1:0] b = 0);
             $display(\"b=%0d bits=%0d\", b, $bits(b));
           endtask
           task automatic r();
             int x = f(4);
             int y = f(4, 1);
             $display(\"x=%0d y=%0d\", x, y);
             x = w(4);
             y = n(4, 1);
             $display(\"w=%0d n=%0d c=%0d\", x, y, c(4, 1));
           endtask
           initial begin t(4); r(); end
         endmodule"
    );
    assert_eq!(
        ours(&constant, Language::SystemVerilog),
        Ok(vec![
            "top f=0,1".to_owned(),
            "top w=32 n=1 c=32".to_owned(),
            "top.s w=32".to_owned()
        ])
    );
    let parsed = Language::SystemVerilog.parse(&running);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (index, (source, expected)) in [
        (
            &constant,
            &["top f=0,1", "top w=32 n=1 c=32", "top.s w=32"][..],
        ),
        (
            &running,
            &["b=0 bits=32", "shadow=32,32", "w=32 n=1 c=32", "x=0 y=1"],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            let output = match *simulator {
                "iverilog" => run_iverilog(&path, work.path(), index),
                _ => run_verilator(&path, work.path(), index),
            };
            assert_eq!(
                output.map(|output| lines(&output)).as_deref(),
                Ok(&expected
                    .iter()
                    .map(|line| (*line).to_owned())
                    .collect::<Vec<_>>()[..]),
                "{simulator} {version}"
            );
        }
    }
}

/// A port type reads an argument whose type is known where the port stands,
/// whatever the declaration that completes the argument reads: one no
/// declaration completes, and one written with a range, which the later
/// declaration repeats (IEEE 1800 §13.3, §13.4). It reads past a query of
/// an argument in an operand it does not evaluate (§11.3.5, §11.4.11).
#[test]
fn a_port_type_that_does_not_need_a_later_declaration_is_read_as_the_references_read_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "port-type-argument-known");
    let path = work.path().join("top.sv");
    let bodies = [
        (
            "input [7:0] x; input [7:0] a; input [$bits(a)-1:0] b; reg [$bits(x)-1:0] a;",
            "1, 1, 1",
            8,
        ),
        (
            "input [7:0] a; input [$bits(a)-1:0] b; localparam N = 8; reg [N-1:0] a;",
            "1, 1",
            8,
        ),
        (
            "input [7:0] x; input [7:0] a; input [$bits(a)-1:0] b; localparam N = 8; \
             reg [$bits(x)-1:0] a; reg [N-1:0] x;",
            "1, 1, 1",
            8,
        ),
        (
            "input [7:0] a; input [(1 ? 4 : $bits(a))-1:0] b; localparam N = 8; reg [N-1:0] a;",
            "1, 1",
            4,
        ),
        (
            "input [7:0] a; input [(0 && $bits(a)) + 3:0] b; localparam N = 8; reg [N-1:0] a;",
            "1, 1",
            4,
        ),
    ];
    let functions: String = bodies
        .iter()
        .enumerate()
        .map(|(index, (body, _, _))| {
            format!(
                "  function automatic int f{index};\n    {body}\n    f{index} = $bits(b);\n  \
                 endfunction\n"
            )
        })
        .collect();
    let calls: String = bodies
        .iter()
        .enumerate()
        .map(|(index, (_, arguments, _))| {
            format!("    $display(\"f{index}=%0d\", f{index}({arguments}));\n")
        })
        .collect();
    let expected: Vec<String> = bodies
        .iter()
        .enumerate()
        .map(|(index, (_, _, width))| format!("f{index}={width}"))
        .collect();
    // Each function reads its own `a` and not the module's, of 32 bits.
    let source = format!(
        "module top;\n  localparam int a = 0;\n{functions}  initial begin\n{calls}  end\nendmodule\n"
    );
    let parsed = Language::SystemVerilog.parse(&source);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (index, (body, _, width)) in bodies.iter().enumerate() {
        let name = format!("f{index}");
        let function = found
            .design
            .subroutines()
            .iter()
            .find(|subroutine| subroutine.name == name)
            .expect("the function");
        let last = function.arguments.last().expect("an argument").object;
        assert_eq!(
            found
                .design
                .r#type(found.design.object(last).ty)
                .to_string(),
            format!("logic [{}:0]", width - 1),
            "{body}"
        );
    }
    fs::write(&path, &source).expect("the source");
    for (simulator, _, version) in &references {
        let output = match *simulator {
            "iverilog" => run_iverilog(&path, work.path(), 0),
            _ => run_verilator(&path, work.path(), 0),
        };
        assert_eq!(
            output.map(|output| lines(&output)).as_ref(),
            Ok(&expected),
            "{simulator} {version}"
        );
    }
}

/// A port type that reads the value of an argument before it is refused in
/// a constant call, in a call that runs and in a task alike: a range bound
/// is a constant expression (IEEE 1800 §6.9.1), and an argument is a
/// variable (§11.2.1), also where the module declares a parameter of the
/// name. The references part where the bound does not
/// evaluate the argument, `1 ? 8 : a`, which Verilator reads as iapyx reads
/// any range, and where the argument is completed by a declaration that
/// names a parameter of the body, which Verilator reads and Icarus Verilog
/// refuses as a scalar port with a vectored declaration.
#[test]
fn a_port_type_that_reads_the_value_of_an_argument_is_refused_as_the_references_refuse_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "port-type-argument-value");
    let path = work.path().join("top.sv");
    let value = "function automatic int f(input int a, input logic [a-1:0] b = 0); return b; \
                 endfunction";
    let shadowed = "localparam int a = 8; function automatic int f(input int a, \
                    input logic [a-1:0] b = 0); return b; endfunction";
    let task = "task automatic t(input int a, input logic [a-1:0] b = 0); $display(b); endtask";
    let untaken = "function automatic int f(input int a, input logic [(1 ? 8 : a)-1:0] b = '1); \
                   return $bits(b); endfunction";
    let completed = "function automatic int f; input a; input [$bits(a)-1:0] b; \
                     localparam N = 2; reg [N-1:0] a; return $bits(b); endfunction";
    let query = "function automatic int f; input a; input [(1 ? 8 : $bits(a))-1:0] b; \
                 localparam N = 2; reg [N-1:0] a; return $bits(b); endfunction";
    let width = "function automatic int f; input a; input [(1 ? 8 : a)-1:0] b; \
                 localparam N = 2; reg [N-1:0] a; return $bits(b); endfunction";
    let variable = "`a` is a variable: a constant expression may only read";
    let not_constant = Err("is not allowed in a constant expression");
    let not_const = Err("Expecting expression to be constant, but variable isn't const: 'a'");
    // What iapyx says of each program, `None` where it reads it, and what
    // each of Icarus Verilog and Verilator prints, or why it refuses it.
    for (index, (subroutine, user, refusal, icarus, verilator)) in [
        (
            value,
            "localparam int Q = f(4); initial $display(\"q=%0d\", Q);",
            Some(variable),
            not_constant,
            not_const,
        ),
        (
            value,
            "int x; initial begin x = f(4); $display(\"q=%0d\", x); end",
            Some(variable),
            not_constant,
            not_const,
        ),
        (
            shadowed,
            "localparam int Q = f(4); initial $display(\"q=%0d\", Q);",
            Some(variable),
            not_constant,
            not_const,
        ),
        (
            task,
            "initial t(4);",
            Some(variable),
            not_constant,
            not_const,
        ),
        (
            untaken,
            "localparam int Q = f(4); initial $display(\"q=%0d\", Q);",
            None,
            not_constant,
            Ok("q=8"),
        ),
        (
            completed,
            "int x; initial begin x = f(4, 1); $display(\"q=%0d\", x); end",
            None,
            Err("has a vectored net declaration"),
            Ok("q=2"),
        ),
        (
            query,
            "int x; initial begin x = f(4, 1); $display(\"q=%0d\", x); end",
            None,
            Err("has a vectored net declaration"),
            Ok("q=8"),
        ),
        (
            width,
            "int x; initial begin x = f(4, 1); $display(\"q=%0d\", x); end",
            None,
            Err("has a vectored net declaration"),
            Ok("q=8"),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let source = format!("module top;\n  {subroutine}\n  {user}\nendmodule\n");
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let rendered = found.render();
        match refusal {
            Some(refusal) => assert!(
                found.has_errors() && rendered.contains(refusal),
                "{source}: {rendered}"
            ),
            None => assert!(found.diagnostics.is_empty(), "{source}: {rendered}"),
        }

        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let (outcome, expected) = match *simulator {
                "iverilog" => (run_iverilog(&path, work.path(), index), icarus),
                _ => (run_verilator(&path, work.path(), index), verilator),
            };
            let as_recorded = match (&outcome, expected) {
                (Ok(output), Ok(expected)) => lines(output) == [expected],
                (Err(error), Err(reason)) => error.contains(reason),
                _ => false,
            };
            assert!(
                as_recorded,
                "{simulator} {version} reads `{subroutine}` otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {outcome:?}"
            );
        }
    }
}

/// A port type that needs the type of an argument whose completing
/// declaration reads what the body declares above it (IEEE 1800 §13.3,
/// §13.4, §6.20): a type the module declares by a type parameter, a type
/// and parameters the body declares, a parameter the body declares through
/// others, a variable, a port after the one being read, and a type
/// parameter that reads them. Both references read the first program.
/// Verilator alone reads the second, of an argument completed from a
/// parameter the body declares: Icarus Verilog refuses it as a scalar port
/// with a vectored declaration, and it refuses the third, of a variable of
/// the body, the same way. The order of the body is kept against Verilator
/// in the last function of the second and in the two of the third that read
/// `c` below the declaration of `a`: Icarus Verilog reads the module's
/// there too. Both references read the fourth program, where a type
/// parameter of the body completes `a` through a variable, a port and a
/// type parameter above it, in a function, in a task and in a static
/// function with an initializer. Where the variable stands below, Icarus
/// Verilog reads the module's `c`, as elaboration does, and Verilator the
/// body's. In the two functions whose port names `c` itself, above its
/// declaration, Icarus Verilog and elaboration read the module's, and
/// Verilator the body's, which it had declared for the type of `a`. A body
/// that is circular, through two arguments, through a parameter, through a
/// type and through two variables, both references refuse, and elaboration
/// reports an error, as it does for a range that reads the value of a
/// variable.
#[test]
fn a_port_type_that_needs_what_the_body_declares_above_it_is_read_as_the_references_read_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "port-type-body-declarations");
    let path = work.path().join("top.sv");
    let read = "input a; input [$bits(a)-1:0] b;";
    // The ports of each function, what its body declares after them, the
    // width Verilator gives `b`, and the width elaboration gives it.
    let declared = [
        (read, "T0 a;", 32, 32),
        (read, "T1 a;", 8, 8),
        (read, "T2 a; localparam type U = int;", 8, 8),
        (read, "localparam type T = int; T a;", 32, 32),
        (read, "localparam type T = logic [7:0]; T a;", 8, 8),
        (
            read,
            "localparam N = 4; localparam M = N * 2; localparam type T = logic [M-1:0]; T a;",
            8,
            8,
        ),
        (
            read,
            "localparam N = 8; localparam type T = logic [N-1:0]; T a;",
            8,
            8,
        ),
    ];
    let completed = [
        (read, "localparam N = 2; reg [N-1:0] a;", 2, 2),
        (
            "input a; input [(1 ? 8 : a)-1:0] b;",
            "localparam N = 2; reg [N-1:0] a;",
            8,
            8,
        ),
        (
            "input a; input [(0 ? 4 : $bits(a))-1:0] b;",
            "localparam N = 8; reg [N-1:0] a;",
            8,
            8,
        ),
        (
            "input a; input [($bits(a) > 1 ? 8 : 4)-1:0] b;",
            "localparam N = 8; reg [N-1:0] a;",
            8,
            8,
        ),
        (
            "input a; input [(1 && $bits(a)) + 3:0] b;",
            "localparam N = 8; reg [N-1:0] a;",
            5,
            5,
        ),
        (
            "input a; input [(1 ? 4 : a)-1:0] b;",
            "localparam N = 8; reg [N-1:0] a;",
            4,
            4,
        ),
        (read, "reg [N-1:0] a; localparam N = 8;", 8, 3),
        // A parameter above the declaration of `a` reads the type of `x`.
        (
            "input x; input a; input [$bits(a)-1:0] b;",
            "reg [3:0] x; localparam N = $bits(x); reg [N-1:0] a;",
            4,
            4,
        ),
        (
            "input x; input a; input [$bits(a)-1:0] b;",
            "localparam N = $bits(x); reg [N-1:0] a; reg [3:0] x;",
            4,
            4,
        ),
        (
            "input x; input a; input [$bits(a)-1:0] b;",
            "localparam M = 4; reg [M-1:0] x; localparam N = $bits(x); reg [N-1:0] a;",
            4,
            4,
        ),
    ];
    // A variable of the body completes `a` from what stands above its
    // declaration: another variable, through a parameter, a port after the
    // port being read, and a port a variable declaration completes. Where
    // it stands below, `c` is the module's, and Verilator reads the body's.
    let variables = [
        (read, "reg [7:0] c; reg [$bits(c)-1:0] a;", 8, 8),
        (read, "reg [3:0] c; reg [$bits(c)-1:0] a;", 4, 4),
        (read, "reg [$bits(c)-1:0] a; reg [7:0] c;", 8, 32),
        (
            read,
            "reg [7:0] c; localparam N = $bits(c); reg [N-1:0] a;",
            8,
            8,
        ),
        (
            read,
            "localparam N = $bits(c); reg [N-1:0] a; reg [7:0] c;",
            8,
            32,
        ),
        (read, "input [7:0] c; reg [$bits(c)-1:0] a;", 8, 8),
        (
            read,
            "reg [7:0] d; reg [$bits(d)-1:0] c; reg [$bits(c)-1:0] a;",
            8,
            8,
        ),
        (read, "input c; reg [7:0] c; reg [$bits(c)-1:0] a;", 8, 8),
    ];
    // The program of `rows`, each function beside a display of what it
    // returns, and the lines Verilator prints for it.
    let program = |header: &str, rows: &[(&str, &str, u32, u32)], prefix: &str| {
        let functions: String = rows
            .iter()
            .enumerate()
            .map(|(index, (ports, body, _, _))| {
                format!(
                    "  function automatic int {prefix}{index};\n    {ports}\n    {body}\n    \
                     {prefix}{index} = $bits(b);\n  endfunction\n"
                )
            })
            .collect();
        let calls: String = rows
            .iter()
            .enumerate()
            .map(|(index, (ports, body, _, _))| {
                let arguments =
                    vec!["1"; ports.matches("input ").count() + body.matches("input ").count()]
                        .join(", ");
                format!("    $display(\"{prefix}{index}=%0d\", {prefix}{index}({arguments}));\n")
            })
            .collect();
        (
            format!(
                "module top;\n  {header}\n{functions}  initial begin\n{calls}  end\nendmodule\n"
            ),
            rows.iter()
                .enumerate()
                .map(|(index, (_, _, verilator, _))| format!("{prefix}{index}={verilator}"))
                .collect::<Vec<_>>(),
        )
    };
    let (types, types_printed) = program(
        "localparam type T0 = int; parameter type T1 = logic [7:0]; \
         localparam type T2 = byte; localparam int N = 3;",
        &declared,
        "f",
    );
    let (parameters, parameters_printed) = program(
        "localparam int a = 0; localparam int N = 3;",
        &completed,
        "g",
    );
    let (found_variables, variables_printed) = program("localparam int c = 0;", &variables, "h");
    // `vectored` says that Icarus Verilog refuses the program, as a scalar
    // port with a vectored declaration.
    for (index, (source, rows, prefix, printed, vectored)) in [
        (&types, &declared[..], "f", &types_printed[..], false),
        (
            &parameters,
            &completed[..],
            "g",
            &parameters_printed[..],
            true,
        ),
        (
            &found_variables,
            &variables[..],
            "h",
            &variables_printed[..],
            true,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let parsed = Language::SystemVerilog.parse(source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{source}: {}", found.render());
        for (index, (_, _, _, width)) in rows.iter().enumerate() {
            let function = found
                .design
                .subroutines()
                .iter()
                .find(|subroutine| subroutine.name == format!("{prefix}{index}"))
                .expect("the function");
            let last = function.arguments.last().expect("an argument").object;
            assert_eq!(
                found
                    .design
                    .r#type(found.design.object(last).ty)
                    .to_string(),
                format!("logic [{}:0]", width - 1),
                "{prefix}{index}: {}",
                source
            );
        }

        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            let outcome = match *simulator {
                "iverilog" => run_iverilog(&path, work.path(), index),
                _ => run_verilator(&path, work.path(), index),
            };
            let as_recorded = match (&outcome, *simulator) {
                (Ok(output), _) => lines(output) == printed[..],
                (Err(error), "iverilog") if vectored => {
                    error.contains("has a vectored net declaration")
                }
                _ => false,
            };
            assert!(
                as_recorded,
                "{simulator} {version} reads program {index} otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {outcome:?}"
            );
        }
    }

    // A type parameter of the body completes `a` through what stands above
    // its declaration: a variable, in a function, in a task and in a static
    // function that initializes it; a port; and a port a type parameter of
    // the body completes. Where the variable stands below, and in the two
    // functions whose port names `c` itself, Icarus Verilog reads the
    // module's `c` and Verilator the body's. Each prints what it reads for
    // `a` and for `b`: what Icarus Verilog prints, what Verilator prints,
    // and the widths elaboration gives.
    let unit = "localparam type U = logic [$bits(c)-1:0];";
    let names = "input a; input [$bits(a)+$bits(c)-1:0] b;";
    let through = [
        (
            "function automatic int k0",
            read,
            format!("reg [7:0] c; {unit} U a;"),
            "808",
            "808",
            [8, 8],
        ),
        (
            "task automatic k1",
            read,
            format!("reg [7:0] c; {unit} U a;"),
            "808",
            "808",
            [8, 8],
        ),
        (
            "function int k2",
            read,
            format!("reg [7:0] c = 5; {unit} U a;"),
            "808",
            "808",
            [8, 8],
        ),
        (
            "function automatic int k3",
            read,
            format!("input [7:0] c; {unit} U a;"),
            "808",
            "808",
            [8, 8],
        ),
        (
            "function automatic int k4",
            read,
            format!("input c; localparam type V = logic [7:0]; V c; {unit} U a;"),
            "808",
            "808",
            [8, 8],
        ),
        (
            "function automatic int k5",
            read,
            format!("{unit} U a; reg [7:0] c;"),
            "3232",
            "808",
            [32, 32],
        ),
        (
            "function automatic int k6",
            names,
            format!("reg [7:0] c; {unit} U a;"),
            "840",
            "816",
            [8, 40],
        ),
        (
            "function automatic int k7",
            names,
            format!("input [7:0] c; {unit} U a;"),
            "840",
            "816",
            [8, 40],
        ),
    ];
    let items: String = through
        .iter()
        .map(|(header, ports, body, ..)| {
            let name = header.rsplit(' ').next().expect("the name");
            let task = header.starts_with("task");
            let statement = if task {
                format!("$display(\"{name}=%0d\", $bits(a) * 100 + $bits(b));")
            } else {
                format!("{name} = $bits(a) * 100 + $bits(b);")
            };
            let arguments =
                vec!["1"; ports.matches("input ").count() + body.matches("input ").count()]
                    .join(", ");
            let call = if task {
                format!("{name}({arguments});")
            } else {
                format!("$display(\"{name}=%0d\", {name}({arguments}));")
            };
            format!(
                "  {header};\n    {ports}\n    {body}\n    {statement}\n  {}\n  initial {call}\n",
                if task { "endtask" } else { "endfunction" }
            )
        })
        .collect();
    let source = format!("module top;\n  localparam int c = 3;\n{items}endmodule\n");
    let parsed = Language::SystemVerilog.parse(&source);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    for (index, (_, _, _, _, _, [a, b])) in through.iter().enumerate() {
        let subroutine = found
            .design
            .subroutines()
            .iter()
            .find(|subroutine| subroutine.name == format!("k{index}"))
            .expect("the subroutine");
        for (argument, width) in subroutine.arguments.iter().zip([a, b]) {
            assert_eq!(
                found
                    .design
                    .r#type(found.design.object(argument.object).ty)
                    .to_string(),
                format!("logic [{}:0]", width - 1),
                "k{index}.{}: {}",
                argument.name,
                source
            );
        }
    }
    fs::write(&path, &source).expect("the source");
    for (simulator, _, version) in &references {
        let outcome = match *simulator {
            "iverilog" => run_iverilog(&path, work.path(), 3),
            _ => run_verilator(&path, work.path(), 3),
        };
        let printed: Vec<String> = through
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let width = if *simulator == "iverilog" {
                    row.3
                } else {
                    row.4
                };
                format!("k{index}={width}")
            })
            .collect();
        assert!(
            matches!(&outcome, Ok(output) if lines(output) == printed[..]),
            "{simulator} {version} reads a type parameter of the body otherwise than \
             docs/elaboration-coverage.md records; make the record again: {outcome:?}"
        );
    }

    let refusal = "a port type that names an argument whose later declaration reads a name of \
                   the body";
    for (index, (ports, body, arguments, icarus, verilator, ours)) in [
        (
            "input x; input a; input [$bits(a)-1:0] b;",
            "reg [$bits(x)-1:0] a; reg [$bits(a)-1:0] x;",
            "1, 1, 1",
            "Circular dependency detected in declaration of 'a'",
            "circular, but without value",
            refusal,
        ),
        (
            read,
            "localparam N = $bits(b); reg [N-1:0] a;",
            "1, 1",
            "Recursive parameter reference found involving N",
            "Variable's initial value is circular",
            refusal,
        ),
        (
            read,
            "localparam type T = logic [$bits(b)-1:0]; T a;",
            "1, 1",
            "Circular type definition found involving",
            "circular, but without value",
            refusal,
        ),
        (
            read,
            "localparam N = $bits(a) + 1; reg [N-1:0] a;",
            "1, 1",
            "Recursive parameter reference found involving N",
            "Variable's initial value is circular",
            refusal,
        ),
        // Two variables of the body that read each other's width, one
        // through the port being read.
        (
            read,
            "reg [$bits(b)-1:0] c; reg [$bits(c)-1:0] a;",
            "1, 1",
            "Circular dependency detected in declaration of 'a'",
            "circular, but without value",
            refusal,
        ),
        (
            read,
            "reg [$bits(a)-1:0] c; reg [$bits(c)-1:0] a;",
            "1, 1",
            "Circular dependency detected in declaration of 'a'",
            "circular, but without value",
            refusal,
        ),
        // A range that reads the value of a variable.
        (
            read,
            "reg [7:0] c; reg [c-1:0] a;",
            "1, 1",
            "A reference to a net or variable (`c') is not allowed in a constant expression",
            "Expecting expression to be constant, but variable isn't const: 'c'",
            "`c` is a variable",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let source = format!(
            "module top;\n  localparam int a = 0;\n  function automatic int f;\n    {ports}\n    \
              {body}\n    f = $bits(b);\n  endfunction\n  \
              initial $display(\"f=%0d\", f({arguments}));\nendmodule\n"
        );
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let rendered = found.render();
        assert!(
            found.has_errors() && rendered.contains(ours),
            "{source}: {rendered}"
        );

        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let outcome = match *simulator {
                "iverilog" => run_iverilog(&path, work.path(), index + 4),
                _ => run_verilator(&path, work.path(), index + 4),
            };
            let reason = if *simulator == "iverilog" {
                icarus
            } else {
                verilator
            };
            assert!(
                matches!(&outcome, Err(error) if error.contains(reason)),
                "{simulator} {version} reads a circular body otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {outcome:?}"
            );
        }
    }
}

/// A call in a local initializer that leaves an argument out reads the
/// default among the arguments before it (IEEE 1800 §13.5.3): `b = a + 1`
/// is 5 in `f(4)`, in the initializer and in the width of a slice.
#[test]
fn a_local_initializer_call_reads_a_default_that_names_an_argument() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "default-argument-initializer");
    let path = work.path().join("top.sv");
    for (index, (declaration, display, expected, icarus_reads)) in [
        ("int x = f(4);", r#"$display("x=%0d", x);"#, "x=5", true),
        ("int x = f(.a(4));", r#"$display("x=%0d", x);"#, "x=5", true),
        (
            "int arr[8]; int x[2] = arr[0 +: $bits(f(4))/16];",
            r#"$display("n=%0d", $size(x));"#,
            "n=2",
            false,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let source = format!(
            "module top;
               function automatic int f(input int a, input int b = a + 1);
                 return b;
               endfunction
               task automatic t();
                 {declaration}
                 {display}
               endtask
               initial begin t(); $finish; end
             endmodule"
        );
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(
            found.diagnostics.is_empty(),
            "{declaration}: {}",
            found.render()
        );

        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            if *simulator == "verilator" {
                let output = run_verilator(&path, work.path(), index).expect("run the call");
                assert_eq!(
                    lines(&output),
                    [expected],
                    "{simulator} {version}, {declaration}"
                );
            } else if icarus_reads {
                // Icarus Verilog compiles the call; it does not read a
                // slice of an unpacked array.
                let flags = reference_flags(simulator, Language::SystemVerilog);
                let (accepted, stderr) =
                    reference_stderr(simulator, &flags, &path, &work.path().join("case.vvp"));
                assert!(accepted, "{simulator} {version}, {declaration}: {stderr}");
            }
        }
    }
}

/// A constant call that leaves an argument out does not read a default
/// that names an earlier argument (IEEE 1800 §13.4.3, §11.2.1): both
/// references refuse `localparam int Q = f(4);` for `b = a + 1`, with the
/// argument by position or by name, and for `c = b` where the call
/// supplies `b`. Both read a default that names a parameter of the module,
/// `K + 1`, and one that reads the type of the argument alone, `$bits(a)`.
/// They part on a function another constant function calls, and on an
/// operand the default does not evaluate, `0 && a`: Icarus Verilog refuses
/// each, and Verilator reads each.
#[test]
fn a_constant_call_does_not_read_a_default_that_names_an_argument() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "default-argument-constant-call");
    let path = work.path().join("top.sv");
    let earlier = "function automatic int f(input int a, input int b = a + 1); return b; \
                   endfunction";
    let supplied = "function automatic int f(input int a, input int b = 2, input int c = b); \
                    return c; endfunction";
    let nested = "function automatic int g(input int a, input int b = a + 1); return b; \
                  endfunction\n  \
                  function automatic int f(input int x); return g(x); endfunction";
    let skipped = "function automatic int f(input int a, input int b = 0 && a); return b; \
                   endfunction";
    let constant = "function automatic int f(input int a, input int b = K + 1); return b; \
                    endfunction";
    let query = "function automatic int f(input int a, input int b = $bits(a)); return b; \
                 endfunction";
    // What each of Icarus Verilog and Verilator prints, `None` where it
    // refuses the program. Elaboration refuses where Icarus Verilog does.
    for (index, (functions, call, icarus, verilator)) in [
        (earlier, "f(4)", None, None),
        (earlier, "f(.a(4))", None, None),
        (supplied, "f(4, 5)", None, None),
        (nested, "f(4)", None, Some("q=5")),
        (skipped, "f(4)", None, Some("q=0")),
        (constant, "f(4)", Some("q=5"), Some("q=5")),
        (query, "f(4)", Some("q=32"), Some("q=32")),
    ]
    .into_iter()
    .enumerate()
    {
        let source = format!(
            "module top;\n  localparam int K = 4;\n  {functions}\n  localparam int Q = {call};\n  \
             initial $display(\"q=%0d\", Q);\nendmodule\n"
        );
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let rendered = found.render();
        if icarus.is_some() {
            assert!(
                found.diagnostics.is_empty(),
                "{functions}, {call}: {rendered}"
            );
        } else {
            assert!(
                found.has_errors() && rendered.contains("is a variable: a constant expression"),
                "{functions}, {call}: {rendered}"
            );
        }

        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            let (outcome, expected, refusal) = match *simulator {
                "iverilog" => (
                    run_iverilog(&path, work.path(), index),
                    icarus,
                    "is not allowed in a constant expression",
                ),
                _ => (
                    run_verilator(&path, work.path(), index),
                    verilator,
                    "Expecting expression to be constant",
                ),
            };
            let as_recorded = match (&outcome, expected) {
                (Ok(output), Some(expected)) => lines(output) == [expected],
                (Err(error), None) => error.contains(refusal),
                _ => false,
            };
            assert!(
                as_recorded,
                "{simulator} {version} reads `{call}` of `{functions}` otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {outcome:?}"
            );
        }
    }
}

/// A constant call that supplies its argument still checks the default it
/// does not use (IEEE 1800 §13.4.3, §11.2.1): both references refuse
/// `localparam int Q = f(4, 9);` for `b = v`, a variable of the module, by
/// position and by name, for a later default and for the default of a
/// function a constant function calls. For `b = a + 1`, an argument of the
/// function, they part: Icarus Verilog refuses the call and Verilator
/// prints `q=9`. Where the call is the operand of `&&` that the other
/// operand leaves unread, Icarus Verilog refuses each default and Verilator
/// reads each; both refuse that operand when the call omits the argument.
/// Both print `q=9` for a default that names a parameter, `K + 1`. A call
/// that is typed and not run, in an arm a known condition does not take or
/// read for its type alone, keeps its unread default in all three, where
/// Icarus Verilog refuses still, and so does one after a `return` the
/// function takes. In the index of a select and in an operand the function
/// skips, Icarus Verilog refuses the default and Verilator refuses only the
/// index it computes. Where the call runs, `int x = f(4, 9);`
/// in a task, both references read it whatever its default reads.
#[test]
fn a_constant_call_checks_a_default_it_does_not_use_as_the_references_do() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "default-argument-unused");
    let path = work.path().join("top.sv");
    let module_variable =
        "int v; function automatic int f(input int a, input int b = v); return b; endfunction";
    let argument = "function automatic int f(input int a, input int b = a + 1); return b; \
                    endfunction";
    let later = "function automatic int f(input int a, input int b, input int c = a + 1); \
                 return c; endfunction";
    let nested = "int v; function automatic int g(input int a, input int b = v); return b; \
                  endfunction\n  \
                  function automatic int f(input int x); return g(x, 9); endfunction";
    let constant = "function automatic int f(input int a, input int b = K + 1); return b; \
                    endfunction";
    let deep = "function automatic int g(input int n);
                    if (n == 0) return 0; return 1 + g(n - 1);
                endfunction
                function automatic int f(input int a, input int b = g(100)); return a; endfunction";
    let with_g = |body: &str| {
        format!(
            "int v; function automatic int g(input int x = v); return x; endfunction\n  \
             function automatic int f(input int a); {body} endfunction"
        )
    };
    let indexed = &with_g("return a[g(0)];");
    let skipped = &with_g("return 0 && g(a);");
    let returned = &with_g("if (a) return 3; return g(a);");
    let recursive = &with_g("if (a == 0) return 1; if (a < 0) return g(a); return 0 && f(a - 1);");
    let with_h = |body: &str| {
        format!(
            "int v; function automatic int h(); {body} endfunction\n  \
             function automatic int f(input int a = h()); return a; endfunction"
        )
    };
    let computed_index = &with_h("return K[v];");
    let unreached_index = &with_h("if (1) return 1; return K[v];");
    // What a reference printed, `Err` where it refused the program, against
    // what `docs/elaboration-coverage.md` records for it.
    let as_recorded =
        |outcome: &Result<String, String>, expected: Option<&str>, refusal: &str| match (
            outcome, expected,
        ) {
            (Ok(output), Some(expected)) => lines(output) == [expected],
            (Err(error), None) => error.contains(refusal),
            _ => false,
        };
    // What Icarus Verilog says of a default a constant expression reads, and
    // of a name the body of a constant function reads.
    let in_expression = "is not allowed in a constant expression";
    let in_function = "is not allowed in a constant function";
    let icarus_refusal = |functions: &str| {
        if functions.contains("K[v]") {
            in_function
        } else {
            in_expression
        }
    };
    // What each of Icarus Verilog and Verilator prints, `None` where it
    // refuses the program. Elaboration refuses where Icarus Verilog does.
    let programs = [
        (deep, "f(4, 9)", Some("q=4"), Some("q=4")),
        (deep, "0 && f(4, 9)", Some("q=0"), Some("q=0")),
        (module_variable, "f(4, 9)", None, None),
        (module_variable, "f(.a(4), .b(9))", None, None),
        (argument, "f(4, 9)", None, Some("q=9")),
        (argument, "f(.a(4), .b(9))", None, Some("q=9")),
        (later, "f(4, 5, 6)", None, Some("q=6")),
        (nested, "f(4)", None, None),
        (nested, "0 && f(4)", None, Some("q=0")),
        (indexed, "f(1)", None, None),
        (indexed, "0 && f(1)", None, Some("q=0")),
        (skipped, "f(1)", None, Some("q=0")),
        (skipped, "0 && f(1)", None, Some("q=0")),
        (recursive, "0 && f(-1)", None, Some("q=0")),
        (computed_index, "f(9)", None, None),
        (computed_index, "0 && f(9)", None, Some("q=0")),
        (module_variable, "0 && f(4, 9)", None, Some("q=0")),
        (module_variable, "0 && f(4)", None, None),
        (argument, "0 && f(4, 9)", None, Some("q=0")),
        (argument, "0 && f(4)", None, None),
        (constant, "f(4, 9)", Some("q=9"), Some("q=9")),
        (constant, "0 && f(4, 9)", Some("q=0"), Some("q=0")),
    ];
    let mut index = 0;
    for (functions, call, icarus, verilator) in &programs {
        let source = format!(
            "module top;\n  localparam int K = 4;\n  {functions}\n  localparam int Q = {call};\n  \
             initial $display(\"q=%0d\", Q);\nendmodule\n"
        );
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let rendered = found.render();
        if icarus.is_some() {
            assert!(
                found.diagnostics.is_empty(),
                "{functions}, {call}: {rendered}"
            );
        } else {
            assert!(
                found.has_errors() && rendered.contains("is a variable: a constant expression"),
                "{functions}, {call}: {rendered}"
            );
        }

        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            let (outcome, expected, refusal) = match *simulator {
                "iverilog" => (
                    run_iverilog(&path, work.path(), index),
                    *icarus,
                    icarus_refusal(functions),
                ),
                _ => (
                    run_verilator(&path, work.path(), index),
                    *verilator,
                    "Expecting expression to be constant",
                ),
            };
            assert!(
                as_recorded(&outcome, expected, refusal),
                "{simulator} {version} reads `{call}` of `{functions}` otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {outcome:?}"
            );
        }
        index += 1;
    }
    // A call that is typed and not run is read as before: in an arm a
    // known condition does not take, read for its type alone, and after a
    // `return` the function has taken. Icarus Verilog refuses there too,
    // and Verilator reads it.
    for (functions, call, verilator) in [
        (module_variable, "P ? f(4, 9) : 1", "q=1"),
        (argument, "P ? f(4, 9) : 1", "q=1"),
        (module_variable, "$bits(f(4, 9))", "q=32"),
        (argument, "$bits(f(4, 9))", "q=32"),
        (returned, "f(1)", "q=3"),
        (returned, "0 && f(1)", "q=0"),
        (recursive, "f(1)", "q=0"),
        (recursive, "0 && f(1)", "q=0"),
        (unreached_index, "f(9)", "q=9"),
        (unreached_index, "0 && f(9)", "q=0"),
    ] {
        let source = format!(
            "module top;\n  localparam int K = 4;\n  {functions}\n  localparam int P = 0;\n  \
             localparam int Q = {call};\n  \
             initial $display(\"q=%0d\", Q);\nendmodule\n"
        );
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(
            found.diagnostics.is_empty(),
            "{functions}, {call}: {}",
            found.render()
        );

        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            let (outcome, expected, refusal) = match *simulator {
                "iverilog" => (
                    run_iverilog(&path, work.path(), index),
                    None,
                    icarus_refusal(functions),
                ),
                _ => (
                    run_verilator(&path, work.path(), index),
                    Some(verilator),
                    "Expecting expression to be constant",
                ),
            };
            assert!(
                as_recorded(&outcome, expected, refusal),
                "{simulator} {version} reads `{call}` of `{functions}` otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {outcome:?}"
            );
        }
        index += 1;
    }
    // A function declared `void` gives a default no value, in a branch of a
    // conditional and in a cast, whether or not the call is read.
    for value in ["1 ? h() : 0", "int'(h())"] {
        for call in ["f(9)", "0 && f(9)"] {
            let source = format!(
                "module top;\n  function automatic void h(); endfunction\n  \
                 function automatic int f(input int a = {value}); return a; endfunction\n  \
                 localparam int Q = {call};\n  initial $display(\"q=%0d\", Q);\nendmodule\n"
            );
            let parsed = Language::SystemVerilog.parse(&source);
            assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
            let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
            assert!(
                found.has_errors() && found.render().contains("void"),
                "{value}, {call}: {}",
                found.render()
            );

            fs::write(&path, source).expect("the source");
            for (simulator, _, version) in &references {
                let (outcome, refusal) = match *simulator {
                    "iverilog" => (
                        run_iverilog(&path, work.path(), index),
                        "void function `h` can not be called in an expression",
                    ),
                    _ => (
                        run_verilator(&path, work.path(), index),
                        "Cannot call a task/void-function as a function: 'h'",
                    ),
                };
                assert!(
                    as_recorded(&outcome, None, refusal),
                    "{simulator} {version} reads `{call}` with the default `{value}` otherwise \
                     than docs/elaboration-coverage.md records; make the record again: {outcome:?}"
                );
            }
            index += 1;
        }
    }
    // Where the call runs, neither reference reads a default the call does
    // not use, and neither does elaboration.
    for functions in [module_variable, argument] {
        let source = format!(
            "module top;\n  {functions}\n  task automatic t();\n    int x = f(4, 9);\n    \
             $display(\"x=%0d\", x);\n  endtask\n  initial t();\nendmodule\n"
        );
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(
            found.diagnostics.is_empty(),
            "{functions}: {}",
            found.render()
        );

        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            let output = match *simulator {
                "iverilog" => run_iverilog(&path, work.path(), index),
                _ => run_verilator(&path, work.path(), index),
            }
            .unwrap_or_else(|error| panic!("{simulator} {version} reads the call: {error}"));
            assert_eq!(
                lines(&output),
                ["x=9"],
                "{simulator} {version} reads `{functions}` otherwise than \
                 docs/elaboration-coverage.md records; make the record again"
            );
        }
        index += 1;
    }
}

/// A call of a function declared `void` is no operand of an expression (IEEE
/// 1800-2017 §13.4.1), and the clause makes no exception where `$bits` reads
/// the type of the expression alone. There the references part: Icarus
/// Verilog gives the expression a width, and Verilator and elaboration
/// refuse the call.
#[test]
fn a_void_operand_read_for_its_type_alone_is_refused_where_icarus_reads_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "void-operand-type");
    let path = work.path().join("top.sv");
    // The operand of `$bits`, what Icarus Verilog prints for it and what
    // elaboration says of it.
    let operands = [
        (
            "{h()}",
            "q=0",
            "an operand of a concatenation shall be integral, and this is a void",
        ),
        (
            "1 ? h() : 2",
            "q=32",
            "the branches of `?:` are `void` and `logic signed [31:0]`",
        ),
        (
            "1 ? 2 : h()",
            "q=32",
            "the branches of `?:` are `logic signed [31:0]` and `void`",
        ),
        (
            "int'(h())",
            "q=32",
            "the operand of a cast to `int` shall be an integral value, a real or a string, and \
             this is a void",
        ),
        ("h()", "q=0", "and this is a void"),
        (
            "h() + 1",
            "q=32",
            "`+` needs integral or real operands, not `void`",
        ),
        (
            "-h()",
            "q=0",
            "`-` needs an integral or a real operand, and this is a void",
        ),
    ];
    for (index, (operand, printed, refusal)) in operands.into_iter().enumerate() {
        let source = format!(
            "module top;\n  function automatic void h(); endfunction\n  \
             localparam int Q = $bits({operand});\n  initial $display(\"q=%0d\", Q);\nendmodule\n"
        );
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(
            found.has_errors() && found.render().contains(refusal),
            "{operand}: {}",
            found.render()
        );

        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            let (outcome, as_recorded) = match *simulator {
                "iverilog" => {
                    let outcome = run_iverilog(&path, work.path(), index);
                    let read = matches!(&outcome, Ok(output) if lines(output) == [printed]);
                    (outcome, read)
                }
                _ => {
                    let outcome = run_verilator(&path, work.path(), index);
                    let refused = matches!(&outcome, Err(error)
                        if error.contains("Cannot call a task/void-function as a function: 'h'"));
                    (outcome, refused)
                }
            };
            assert!(
                as_recorded,
                "{simulator} {version} reads `$bits({operand})` otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {outcome:?}"
            );
        }
    }
}

#[test]
fn pattern_defaults_with_a_variable_fallback_against_the_references() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "pattern-port-default");
    let path = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    for bit_one in ["1: 1'b1,", ""] {
        for call in ["f(2'b01)", "0 && f(2'b01)"] {
            let source = format!(
                "module top; int v;\n\
                 function automatic int f(input logic [1:0] x = '{{0: 1'b0, {bit_one} default: v}});\n\
                 return x; endfunction\nlocalparam int Q = {call}; endmodule"
            );
            fs::write(&path, source).expect("write the pattern default");
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, Language::SystemVerilog);
                let (accepted, stderr) = reference_stderr(simulator, &flags, &path, &model);
                let refusal = match *simulator {
                    "iverilog" => Some("syntax error"),
                    "verilator" if bit_one.is_empty() && call == "f(2'b01)" => {
                        Some("Expecting expression to be constant")
                    }
                    _ => None,
                };
                assert_eq!(
                    accepted,
                    refusal.is_none(),
                    "{simulator} {version}, {bit_one} {call}: {stderr}"
                );
                if let Some(message) = refusal {
                    assert!(
                        stderr.contains(message),
                        "{simulator} {version}, {bit_one} {call}: {stderr}"
                    );
                }
            }
        }
    }
}

/// A default value names an argument declared before it by a name the
/// module declares too (IEEE 1800-2017 §13.5.3, §23.9): the name is the
/// argument, the local item of the function. Verilator 5.054 runs each
/// call so. Icarus Verilog 13.0 compiles it and stops with a fault of
/// `vvp` as it runs, so no value of Icarus Verilog compares. Both refuse
/// the function in a constant call, as does iapyx, because the default reads
/// the formal variable `P` (§13.4.3). A default that names an argument
/// declared after it reads the name of the module here and in Icarus
/// Verilog (§6.5), and the argument in Verilator. The disagreements are
/// recorded in `elaboration-coverage.md`.
#[test]
fn a_default_names_an_argument_declared_before_it_where_the_module_declares_the_name_too() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "default-argument-module-name");
    const EARLIER: &str =
        "function automatic int from_default(input int P = 2, input int b = P); return b; endfunction";
    const LATER: &str =
        "function automatic int later(input int a = b, input int b = 1); return a; endfunction";
    // The declaration of the module, the function, the call and the object
    // the default names here; then what Verilator prints, and what Icarus
    // Verilog prints where its run ends.
    let cases = [
        (
            "localparam P = 6;",
            EARLIER,
            "from_default(7)",
            "top.from_default.P",
            "r=7",
            None,
        ),
        (
            "int P [0:7];",
            EARLIER,
            "from_default(7)",
            "top.from_default.P",
            "r=7",
            None,
        ),
        (
            "localparam b = 9;",
            LATER,
            "later()",
            "top.b",
            "r=1",
            Some("r=9"),
        ),
    ];
    for (index, (declaration, function, call, named, verilator, icarus)) in
        cases.into_iter().enumerate()
    {
        let source = format!(
            "module top;\n  {declaration}\n  {function}\n  int r;\n  initial begin\n    \
             r = {call};\n    $display(\"r=%0d\", r);\n  end\nendmodule\n"
        );
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(
            found.diagnostics.is_empty(),
            "{declaration}: {}",
            found.render()
        );
        // The one default of the function that is a name.
        let names: Vec<String> = found
            .design
            .subroutines()
            .iter()
            .flat_map(|subroutine| &subroutine.arguments)
            .filter_map(
                |argument| match &found.design.expr(argument.default?).kind {
                    iapyx::design::ExprKind::Ref(object) => Some(found.design.object_path(*object)),
                    _ => None,
                },
            )
            .collect();
        assert_eq!(names, [named], "{declaration}");
        let path = work.path().join(format!("run{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let (outcome, wanted) = match *simulator {
                "iverilog" => (run_iverilog(&path, work.path(), index), icarus),
                _ => (run_verilator(&path, work.path(), index), Some(verilator)),
            };
            let as_recorded = match (wanted, &outcome) {
                (Some(wanted), Ok(output)) => lines(output) == [wanted],
                // Icarus Verilog compiles the program, and `vvp` stops.
                (None, Err(error)) => error.contains("vvp did not end cleanly"),
                _ => false,
            };
            assert!(
                as_recorded,
                "{simulator} {version} reads `{declaration}` with `{call}` otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {outcome:?}"
            );
        }
    }
    // The function in a constant call: both references refuse it, each
    // reading `P` as the argument, a variable. Elaboration diagnoses that same read.
    let source = format!(
        "module top;\n  localparam P = 6;\n  {EARLIER}\n  \
         localparam int Q = from_default(7);\n  initial $display(\"q=%0d\", Q);\nendmodule\n"
    );
    let parsed = Language::SystemVerilog.parse(&source);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.has_errors(), "{}", found.render());
    assert!(
        found
            .render()
            .contains("`P` is a variable: a constant expression"),
        "{}",
        found.render()
    );
    let path = work.path().join("constant.sv");
    fs::write(&path, &source).expect("the source");
    for (simulator, _, version) in &references {
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, stderr) =
            reference_stderr(simulator, &flags, &path, &work.path().join("constant.vvp"));
        let refusal = if *simulator == "iverilog" {
            "A reference to a net or variable (`P') is not allowed in a constant expression"
        } else {
            "variable isn't const: 'P'"
        };
        assert!(
            !accepted && stderr.contains(refusal),
            "{simulator} {version} reads the constant call otherwise than \
             docs/elaboration-coverage.md records; make the record again: {stderr}"
        );
    }
}

/// Both references check an omitted default even when the localparam
/// initializer never evaluates the call. iapyx checks it in the operand of
/// `&&` that is not read (§11.4.7, §13.4.3) and accepts the call that is
/// typed and not run, as `elaboration-coverage.md` records.
#[test]
fn an_unevaluated_call_with_a_nonconstant_default_is_refused_by_both_references() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "unevaluated-default");
    let path = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    for (declaration, default) in [("", "a"), ("localparam int a = 6;", "a"), ("", "3")] {
        for expression in ["$bits(k())", "1 ? 9 : k()", "0 && k()"] {
            let source = format!(
                "module top;
                   {declaration}
                   function automatic int k(input int a = 2, input int b = {default});
                     return b;
                   endfunction
                   localparam int Q = {expression};
                   initial $display(\"q=%0d\", Q);
                 endmodule"
            );
            let parsed = Language::SystemVerilog.parse(&source);
            assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
            let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
            if default == "a" && expression == "0 && k()" {
                assert!(
                    found.has_errors() && found.render().contains("`a` is a variable"),
                    "{source}\n{}",
                    found.render()
                );
            } else {
                assert!(found.diagnostics.is_empty(), "{source}\n{}", found.render());
            }

            fs::write(&path, &source).expect("the source");
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, Language::SystemVerilog);
                let (accepted, stderr) = reference_stderr(simulator, &flags, &path, &model);
                if default == "3" {
                    assert!(accepted, "{simulator} {version}: {source}\n{stderr}");
                } else {
                    let refusal = if *simulator == "iverilog" {
                        "A reference to a net or variable (`a') is not allowed in a constant expression"
                    } else {
                        "variable isn't const: 'a'"
                    };
                    assert!(
                        !accepted && stderr.contains(refusal),
                        "{simulator} {version}: {source}\n{stderr}"
                    );
                }
            }
        }
    }
}

/// A default value that names a genvar of the module, `b = gi`, is refused
/// by both references and here, at the genvar: the call that omits the
/// argument, one in an operand that is not read and one that supplies the
/// argument. A default that names an argument declared after it, `a = b`
/// before `input int b = 2` (IEEE 1800-2017 §6.5), is refused here as a
/// read before a declaration. Icarus Verilog 13.0 refuses each call and
/// names the rule. Verilator 5.054 refuses the call that uses the default,
/// and reads the call that supplies the argument: it binds the name to the
/// argument. Where the module declares the name, the default reads it
/// there, as Icarus Verilog reads it, and Verilator refuses it. The
/// disagreements are recorded in `elaboration-coverage.md`.
#[test]
fn a_default_that_names_a_genvar_or_a_later_argument_is_refused_as_the_references_refuse_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "default-argument-genvar-and-later");
    let path = work.path().join("top.sv");
    let genvar = "genvar gi;\n  \
                  function automatic int f(input int a, input int b = gi); return b; endfunction";
    let later = "function automatic int f(input int a = b, input int b = 2); return a; \
                 endfunction";
    let module = "localparam b = 7;\n  \
                  function automatic int f(input int a = b, input int b = 2); return a; \
                  endfunction";
    const GENVAR: &str =
        "`gi` names a genvar outside its generate loop and cannot be used as a value";
    const LATER: &str = "`b` is used before its declaration: the default of argument `a` reads \
                         an argument declared after it (IEEE 1800-2017 §6.5)";
    // What elaboration reports at the name, `None` where it reports nothing,
    // and what Icarus Verilog and Verilator print, `None` where they refuse.
    let programs = [
        (genvar, "f(4)", Some(GENVAR), None, None),
        (genvar, "0 && f(4)", Some(GENVAR), None, None),
        (genvar, "f(4, 9)", Some(GENVAR), None, None),
        (later, "f()", Some(LATER), None, None),
        (later, "f(.b(3))", Some(LATER), None, None),
        (later, "f(1)", Some(LATER), None, Some("q=1")),
        (later, "f(1, 2)", Some(LATER), None, Some("q=1")),
        (module, "f()", None, Some("q=7"), None),
    ];
    for (index, (functions, call, reported, icarus, verilator)) in programs.into_iter().enumerate()
    {
        let source = format!(
            "module top;\n  {functions}\n  localparam int Q = {call};\n  \
             initial $display(\"q=%0d\", Q);\nendmodule\n"
        );
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let rendered = found.render();
        if let Some(reported) = reported {
            assert!(
                found.has_errors() && rendered.contains(reported),
                "{functions}, {call}: {rendered}"
            );
        } else {
            assert!(
                found.diagnostics.is_empty(),
                "{functions}, {call}: {rendered}"
            );
        }

        fs::write(&path, source).expect("the source");
        // What a reference says of a default it refuses: Icarus Verilog
        // names the genvar, or the declaration after the use, and Verilator
        // names the genvar, or a value that is not constant.
        let refusal = |simulator: &str| {
            if functions.contains("genvar gi") {
                if simulator == "iverilog" {
                    "Unable to bind parameter `gi' in `top.f'"
                } else {
                    "Genvar 'gi' used outside generate for loop"
                }
            } else if simulator == "iverilog" {
                "Check for declaration after use"
            } else {
                "Expecting expression to be constant"
            }
        };
        for (simulator, _, version) in &references {
            let (outcome, expected) = match *simulator {
                "iverilog" => (run_iverilog(&path, work.path(), index), icarus),
                _ => (run_verilator(&path, work.path(), index), verilator),
            };
            let as_recorded = match (&outcome, expected) {
                (Ok(output), Some(expected)) => lines(output) == [expected],
                (Err(error), None) => error.contains(refusal(simulator)),
                _ => false,
            };
            assert!(
                as_recorded,
                "{simulator} {version} reads `{call}` of `{functions}` otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {outcome:?}"
            );
        }
    }
}

/// A function whose body reads, above the declaration that completes an
/// argument, the type that declaration gives it, and what each tool makes of
/// the constant call of it.
struct WaitingDeclaration {
    module: &'static str,
    ports: &'static str,
    body: &'static str,
    result: &'static str,
    /// What `Q` holds, or the message of the one error iapyx reports.
    ours: Result<u64, &'static str>,
    iverilog: Result<u64, &'static str>,
    verilator: Result<u64, &'static str>,
    /// The widths of names in the scope of the function iapyx lowers.
    lowered: &'static [(&'static str, u64)],
}

/// Holds each program to what `docs/elaboration-coverage.md` records: `Q`
/// of the constant call `f(1, 1)`; in iapyx an error is reported once, at
/// the body of the function; and the function iapyx lowers gives each name
/// of `lowered` its width.
fn check_waiting_declarations(name: &str, programs: &[WaitingDeclaration]) {
    let references = references();
    let work = Scratch::new("iapyx-elab", name);
    let path = work.path().join("top.sv");
    for (index, program) in programs.iter().enumerate() {
        let WaitingDeclaration {
            module,
            ports,
            body,
            result,
            ..
        } = program;
        let source = format!(
            "module top;\n  {module}\n  function automatic int f;\n    {ports}\n    {body}\n    \
             f = {result};\n  endfunction\n  localparam int Q = f(1, 1);\n  \
             initial $display(\"out=%0d\", Q);\nendmodule\n"
        );
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        match program.ours {
            Ok(expected) => {
                assert!(
                    !found.has_errors() && found.design.is_complete(),
                    "{module} {ports} {body}: {}",
                    found.render()
                );
                let parameter = match found.design.find("top.Q") {
                    Some(Found::Object(object)) => found.design.object(object),
                    other => panic!("`top.Q` is {other:?}, not an object"),
                };
                let ObjKind::Param { value, .. } = &parameter.kind else {
                    panic!("`top.Q` is not a parameter: {module} {ports} {body}");
                };
                assert_eq!(
                    value,
                    &Some(iapyx::design::Const::int(expected, 32, true)),
                    "{module} {ports} {body}"
                );
                let subroutine = found
                    .design
                    .subroutines()
                    .iter()
                    .find(|subroutine| subroutine.name == "f")
                    .expect("the function");
                for (name, width) in program.lowered {
                    let object = found
                        .design
                        .lookup(subroutine.own, name)
                        .unwrap_or_else(|| panic!("`f.{name}` in the function iapyx lowers"));
                    assert_eq!(
                        found.design.r#type(found.design.object(object).ty).width(),
                        Some(*width),
                        "{module} {ports} {body}: `{name}`"
                    );
                }
            }
            Err(message) => {
                let errors: Vec<_> = found
                    .diagnostics
                    .iter()
                    .filter(|diagnostic| diagnostic.severity == Severity::Error)
                    .collect();
                let [error] = errors.as_slice() else {
                    panic!(
                        "{module} {ports} {body}: one error, not {}:\n{}",
                        errors.len(),
                        found.render()
                    );
                };
                assert!(
                    error.message.contains(message),
                    "{module} {ports} {body}: {}",
                    found.render()
                );
                let rendered = error.render(&found.design.sources);
                assert!(
                    rendered.starts_with("top.sv:5:"),
                    "{module} {ports} {body}: the error is not at the body of the function: \
                     {rendered}"
                );
            }
        }

        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let (outcome, expected) = if *simulator == "iverilog" {
                (run_iverilog(&path, work.path(), index), program.iverilog)
            } else {
                (run_verilator(&path, work.path(), index), program.verilator)
            };
            let as_recorded = match (&outcome, expected) {
                (Ok(printed), Ok(expected)) => lines(printed) == [format!("out={expected}")],
                (Err(error), Err(message)) => error.contains(message),
                _ => false,
            };
            assert!(
                as_recorded,
                "{simulator} {version} reads {module} {ports} {body} otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {outcome:?}"
            );
        }
    }
}

const WIDTHS: &str = "$bits(a) + 100*$bits(b)";
const CIRCULAR_A: &str = "the argument `a` of the constant function is completed from a \
                          declaration that reads the type of `a` before it is complete";

/// A declaration of the body that reads an argument the body completes
/// below it is read once that declaration is, among the names declared
/// above it (IEEE 1800-2017 §13.4, §20.6.2): a variable, a variable through
/// another one, a localparam, a typedef and the variable of that type, the
/// type of a `var`, and an unpacked dimension. Before, each was refused
/// with `` `f(1, 1)` gave no value`` and nothing else. The last two rows
/// were read before, as the completing declaration names nothing the
/// reader above it needs. Verilator refuses the call of the typedef, and
/// Icarus Verilog does not parse `var type(a)`. The function iapyx lowers
/// reads a waiting declaration with the width of the port alone (#933), so
/// the widths of the lowered function are held only where they need no
/// completion.
#[test]
fn a_body_declaration_that_reads_an_argument_completed_below_it_is_read_once_it_is_complete() {
    check_waiting_declarations(
        "waiting-declaration",
        &[
            WaitingDeclaration {
                module: "",
                ports: "input [3:0] a; input b;",
                body: "reg [$bits(a)-1:0] v; localparam M = 4; reg [M-1:0] a;",
                result: WIDTHS,
                ours: Ok(104),
                iverilog: Ok(104),
                verilator: Ok(104),
                lowered: &[("a", 4), ("v", 4)],
            },
            // A scalar port completed from a vectored declaration: Icarus
            // Verilog refuses the port, and Verilator and iapyx read it. The
            // function iapyx lowers reads `v` above the completion (#933).
            WaitingDeclaration {
                module: "",
                ports: "input a; input b;",
                body: "reg [$bits(a)-1:0] v; localparam M = 4; reg [M-1:0] a;",
                result: WIDTHS,
                ours: Ok(104),
                iverilog: Err("vectored net declaration"),
                verilator: Ok(104),
                lowered: &[("a", 4)],
            },
            WaitingDeclaration {
                module: "",
                ports: "input [3:0] a; input b;",
                body: "reg [$bits(a)-1:0] v; reg [$bits(v)-1:0] w; localparam M = 4; \
                       reg [M-1:0] a;",
                result: "$bits(w)",
                ours: Ok(4),
                iverilog: Ok(4),
                verilator: Ok(4),
                lowered: &[("a", 4), ("v", 4), ("w", 4)],
            },
            WaitingDeclaration {
                module: "",
                ports: "input a; input [3:0] b;",
                body: "reg a; reg [$bits(b)-1:0] v; localparam M = 4; reg [M-1:0] b;",
                result: "$bits(v)",
                ours: Ok(4),
                iverilog: Ok(4),
                verilator: Ok(4),
                lowered: &[("b", 4), ("v", 4)],
            },
            WaitingDeclaration {
                module: "",
                ports: "input [3:0] a; input [3:0] b;",
                body: "reg [$bits(a)+$bits(b)-1:0] v; localparam M = 4; reg [M-1:0] a; \
                       localparam K = 4; reg [K-1:0] b;",
                result: "$bits(v)",
                ours: Ok(8),
                iverilog: Ok(8),
                verilator: Ok(8),
                lowered: &[("a", 4), ("b", 4), ("v", 8)],
            },
            WaitingDeclaration {
                module: "",
                ports: "input [3:0] a; input b;",
                body: "localparam N = $bits(a); localparam M = 4; reg [M-1:0] a;",
                result: "$bits(a) + 100*$bits(b) + 1000*N",
                ours: Ok(4104),
                iverilog: Ok(4104),
                verilator: Ok(4104),
                lowered: &[("a", 4)],
            },
            // Verilator refuses the call; the function iapyx lowers does not
            // read the width of `v` (#933).
            WaitingDeclaration {
                module: "",
                ports: "input [3:0] a; input b;",
                body: "typedef logic [$bits(a)-1:0] t; localparam M = 4; reg [M-1:0] a; t v;",
                result: "$bits(v)",
                ours: Ok(4),
                iverilog: Ok(4),
                verilator: Err("can't determine constant for FUNCREF 'f'"),
                lowered: &[("a", 4)],
            },
            WaitingDeclaration {
                module: "",
                ports: "input [3:0] a; input b;",
                body: "var type(a) v; localparam M = 4; reg [M-1:0] a;",
                result: "$bits(v)",
                ours: Ok(4),
                iverilog: Err("syntax error"),
                verilator: Ok(4),
                lowered: &[("a", 4)],
            },
            // The function iapyx lowers reads `v` above the completion (#933).
            WaitingDeclaration {
                module: "",
                ports: "input a; input b;",
                body: "reg [$bits(a)-1:0] v; localparam M = 4; integer a;",
                result: "$bits(v)",
                ours: Ok(32),
                iverilog: Ok(32),
                verilator: Ok(32),
                lowered: &[("a", 32)],
            },
            WaitingDeclaration {
                module: "",
                ports: "input [3:0] a; input b;",
                body: "reg v [$bits(a)-1:0]; localparam M = 4; reg [M-1:0] a;",
                result: "$size(v)",
                ours: Ok(4),
                iverilog: Ok(4),
                verilator: Ok(4),
                lowered: &[("a", 4)],
            },
        ],
    );
}

/// A second argument completed from the declaration that waited for the
/// first is read once that one is, and each waiting declaration is read
/// among the names declared above it, not below (IEEE 1800-2017 §6.5,
/// §23.9): a module's `v` or `N` is not read in place of the body's, and
/// `v`, above the body's `M`, reads the module's 9. Icarus Verilog reads
/// the last two rows so and refuses the conflicting width of the first;
/// Verilator reads the body's `M` for `v` in each.
#[test]
fn a_waiting_declaration_is_read_among_the_names_declared_above_it() {
    check_waiting_declarations(
        "waiting-declaration-order",
        &[
            WaitingDeclaration {
                module: "",
                ports: "input [3:0] a; input [3:0] b;",
                body: "reg [$bits(a)-1:0] v; localparam M = 4; reg [M-1:0] a; \
                       reg [$bits(v)-1:0] b;",
                result: WIDTHS,
                ours: Ok(404),
                iverilog: Ok(404),
                verilator: Ok(404),
                lowered: &[("a", 4), ("b", 4), ("v", 4)],
            },
            WaitingDeclaration {
                module: "localparam int v = 3;",
                ports: "input [3:0] a; input [3:0] b;",
                body: "reg [$bits(a)-1:0] v; localparam M = 4; reg [M-1:0] a; \
                       reg [$bits(v)-1:0] b;",
                result: WIDTHS,
                ours: Ok(404),
                iverilog: Ok(404),
                verilator: Ok(404),
                lowered: &[("a", 4), ("b", 4), ("v", 4)],
            },
            WaitingDeclaration {
                module: "",
                ports: "input [3:0] a; input [3:0] b;",
                body: "localparam N = $bits(a); localparam M = 4; reg [M-1:0] a; \
                       reg [N-1:0] b;",
                result: WIDTHS,
                ours: Ok(404),
                iverilog: Ok(404),
                verilator: Ok(404),
                lowered: &[("a", 4), ("b", 4)],
            },
            WaitingDeclaration {
                module: "localparam int N = 9;",
                ports: "input [3:0] a; input [3:0] b;",
                body: "localparam N = $bits(a); localparam M = 4; reg [M-1:0] a; \
                       reg [N-1:0] b;",
                result: WIDTHS,
                ours: Ok(404),
                iverilog: Ok(404),
                verilator: Ok(404),
                lowered: &[("a", 4), ("b", 4)],
            },
            WaitingDeclaration {
                module: "localparam int M = 9;",
                ports: "input [3:0] a; input [12:0] b;",
                body: "reg [$bits(a)+M-1:0] v; localparam M = 4; reg [M-1:0] a; \
                       reg [$bits(v)-1:0] b;",
                result: WIDTHS,
                ours: Ok(1304),
                iverilog: Ok(1304),
                verilator: Err("conflicts with type declaration: 'b'"),
                lowered: &[("a", 4), ("b", 13), ("v", 13)],
            },
            WaitingDeclaration {
                module: "localparam int M = 9;",
                ports: "input [3:0] a; input b;",
                body: "reg [$bits(a)+M-1:0] v; localparam M = 4; reg [M-1:0] a;",
                result: "$bits(v)",
                ours: Ok(13),
                iverilog: Ok(13),
                verilator: Ok(8),
                lowered: &[("a", 4), ("v", 13)],
            },
        ],
    );
}

/// An argument completed from a declaration that reads its type, directly
/// or through a declaration of the body, is refused with one error that
/// names an argument of the circle, where each was refused with
/// `` `f(1, 1)` gave no value`` and nothing else. Both references refuse
/// each. The errors reported before are neither lost nor repeated.
///
/// A circle through the type of a port is named as well: the declarations
/// of the body alone do not show it. Where a completion waits for a
/// declaration that is in error for another reason, as `w` of
/// `reg w [zz-1:0];` is, the one error is kept and no circle is reported
/// after it, directly or through a variable or a local parameter.
#[test]
fn an_argument_completed_from_a_declaration_that_reads_its_type_is_reported_by_name() {
    check_waiting_declarations(
        "waiting-declaration-circle",
        &[
            WaitingDeclaration {
                module: "",
                ports: "input a; input b;",
                body: "reg [$bits(a)-1:0] a; reg [7:0] b;",
                result: WIDTHS,
                ours: Err(CIRCULAR_A),
                iverilog: Err("Circular dependency detected in declaration of 'a'"),
                verilator: Err("circular, but without value"),
                lowered: &[],
            },
            WaitingDeclaration {
                module: "",
                ports: "input [3:0] a; input b;",
                body: "reg [$bits(a)-1:0] a;",
                result: WIDTHS,
                ours: Err(CIRCULAR_A),
                iverilog: Err("Circular dependency detected in declaration of 'a'"),
                verilator: Err("circular, but without value"),
                lowered: &[],
            },
            // The circle goes through a variable of the body: `v` waits for
            // `a`, and the declaration that completes `a` reads `v`.
            WaitingDeclaration {
                module: "",
                ports: "input a; input b;",
                body: "reg [$bits(a)-1:0] v; reg [$bits(v)-1:0] a;",
                result: WIDTHS,
                ours: Err(CIRCULAR_A),
                iverilog: Err("Circular dependency detected in declaration of 'a'"),
                verilator: Err("circular, but without value"),
                lowered: &[],
            },
            // The module's `v` is not read in place of the body's.
            WaitingDeclaration {
                module: "localparam int v = 3;",
                ports: "input a; input b;",
                body: "reg [$bits(a)-1:0] v; reg [$bits(v)-1:0] a;",
                result: WIDTHS,
                ours: Err(CIRCULAR_A),
                iverilog: Err("Circular dependency detected in declaration of 'a'"),
                verilator: Err("circular, but without value"),
                lowered: &[],
            },
            WaitingDeclaration {
                module: "",
                ports: "input a; input b;",
                body: "localparam N = $bits(a); reg [N-1:0] a;",
                result: WIDTHS,
                ours: Err(CIRCULAR_A),
                iverilog: Err("Recursive parameter reference found involving N"),
                verilator: Err("Variable's initial value is circular: 'N'"),
                lowered: &[],
            },
            // The module's `N` is not read in place of the body's.
            WaitingDeclaration {
                module: "localparam int N = 9;",
                ports: "input a; input b;",
                body: "localparam N = $bits(a); reg [N-1:0] a;",
                result: WIDTHS,
                ours: Err(CIRCULAR_A),
                iverilog: Err("Recursive parameter reference found involving N"),
                verilator: Err("Variable's initial value is circular: 'N'"),
                lowered: &[],
            },
            WaitingDeclaration {
                module: "",
                ports: "input a; input b;",
                body: "reg [$bits(b)-1:0] a; reg [$bits(a)-1:0] b;",
                result: WIDTHS,
                ours: Err(CIRCULAR_A),
                iverilog: Err("Circular dependency detected in declaration of 'a'"),
                verilator: Err("circular, but without value"),
                lowered: &[],
            },
            // The two declarations of the circle through `v`, the other way
            // round, are no circle: the declaration of `a` stands above the
            // body's `v`, and here names a `v` nothing declares.
            WaitingDeclaration {
                module: "",
                ports: "input a; input b;",
                body: "reg [$bits(v)-1:0] a; reg [$bits(v)-1:0] v;",
                result: WIDTHS,
                ours: Err("`v` is not a name this scope knows"),
                iverilog: Err("vectored net declaration"),
                verilator: Err("circular, but without value"),
                lowered: &[],
            },
            // The same under a module's `v`: the declaration of `a` reads
            // the module's, as Icarus Verilog does before it refuses
            // the vectored declaration of the scalar port. Verilator reads
            // the body's `v`, whose declaration reads its own type.
            WaitingDeclaration {
                module: "localparam int v = 3;",
                ports: "input a; input b;",
                body: "reg [$bits(v)-1:0] a; reg [$bits(v)-1:0] v;",
                result: WIDTHS,
                ours: Ok(132),
                iverilog: Err("vectored net declaration [31:0]"),
                verilator: Err("circular, but without value"),
                lowered: &[("a", 32), ("v", 32)],
            },
            // Reported before, once each.
            WaitingDeclaration {
                module: "",
                ports: "input [3:0] a; input b;",
                body: "reg [a:0] v; localparam M = 4; reg [M-1:0] a;",
                result: WIDTHS,
                ours: Err("`a` is a variable: a constant expression may only read parameters"),
                iverilog: Err(
                    "A reference to a net or variable (`a') is not allowed in a constant \
                     expression",
                ),
                verilator: Err("variable isn't const: 'a'"),
                lowered: &[],
            },
            WaitingDeclaration {
                module: "",
                ports: "input [3:0] a; input b;",
                body: "reg [$bits(a)+zz-1:0] v; localparam M = 4; reg [M-1:0] a;",
                result: WIDTHS,
                ours: Err("`zz` is not a name this scope knows"),
                iverilog: Err("Unable to bind parameter `zz'"),
                verilator: Err("Can't find definition of variable: 'zz'"),
                lowered: &[],
            },
            // The declaration of `w` is in error, so `w` holds the error
            // type and the completion of `a` waits for it. The circle is
            // not there, and the one error is reported alone.
            WaitingDeclaration {
                module: "",
                ports: "input a; input b;",
                body: "reg w [zz-1:0]; reg [$bits(w)-1:0] a;",
                result: WIDTHS,
                ours: Err("`zz` is not a name this scope knows"),
                iverilog: Err("Unable to bind parameter `zz'"),
                verilator: Err("Can't find definition of variable: 'zz'"),
                lowered: &[],
            },
            // Icarus Verilog reads the range as `[2:0]` and refuses only
            // the scalar port.
            WaitingDeclaration {
                module: "",
                ports: "input a; input b;",
                body: "reg w [1.5:0]; reg [$bits(w)-1:0] a;",
                result: WIDTHS,
                ours: Err("`real` is not an integer"),
                iverilog: Err("vectored net declaration [2:0]"),
                verilator: Err("Value too wide for 32-bits expected in this context 1.5"),
                lowered: &[],
            },
            WaitingDeclaration {
                module: "",
                ports: "input a; input b;",
                body: "reg w [zz-1:0]; reg [$size(w)-1:0] a;",
                result: WIDTHS,
                ours: Err("`zz` is not a name this scope knows"),
                iverilog: Err("Unable to bind parameter `zz'"),
                verilator: Err("Can't find definition of variable: 'zz'"),
                lowered: &[],
            },
            // Through a variable of the body, and through a local parameter.
            WaitingDeclaration {
                module: "",
                ports: "input a; input b;",
                body: "reg w [zz-1:0]; reg [$bits(w)-1:0] v; reg [$bits(v)-1:0] a;",
                result: WIDTHS,
                ours: Err("`zz` is not a name this scope knows"),
                iverilog: Err("Unable to bind parameter `zz'"),
                verilator: Err("Can't find definition of variable: 'zz'"),
                lowered: &[],
            },
            WaitingDeclaration {
                module: "",
                ports: "input a; input b;",
                body: "reg w [zz-1:0]; localparam N = $bits(w); reg [N-1:0] a;",
                result: WIDTHS,
                ours: Err("`zz` is not a name this scope knows"),
                iverilog: Err("Unable to bind parameter `zz'"),
                verilator: Err("Can't find definition of variable: 'zz'"),
                lowered: &[],
            },
            WaitingDeclaration {
                module: "",
                ports: "input a; input b;",
                body: "reg w [zz-1:0]; reg [$bits(w)-1:0] a; localparam M = 4; reg [M-1:0] b;",
                result: WIDTHS,
                ours: Err("`zz` is not a name this scope knows"),
                iverilog: Err("Unable to bind parameter `zz'"),
                verilator: Err("Can't find definition of variable: 'zz'"),
                lowered: &[],
            },
            // The circle goes through the type of the port `b`, which no
            // declaration that waits shows, so the first argument not
            // complete is named, as both references name `a`.
            WaitingDeclaration {
                module: "",
                ports: "input a; input [$bits(a)-1:0] b;",
                body: "reg [$bits(b)-1:0] a;",
                result: WIDTHS,
                ours: Err(CIRCULAR_A),
                iverilog: Err("Circular dependency detected in declaration of 'a'"),
                verilator: Err("circular, but without value"),
                lowered: &[],
            },
        ],
    );
}

/// A circle that stands beside a declaration in error keeps its error:
/// `b` is completed from a declaration that reads its own type, and is
/// named after the error of `w` that made the completion of `a` wait.
/// Both references refuse the program for `zz` alone.
#[test]
fn a_circle_beside_a_declaration_in_error_is_still_named() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "waiting-declaration-circle-beside-error");
    let path = work.path().join("top.sv");
    let source = "module top;\n  function automatic int f;\n    input a; input b;\n    \
                  reg w [zz-1:0]; reg [$bits(w)-1:0] a; reg [$bits(b)-1:0] b;\n    \
                  f = $bits(a) + 100*$bits(b);\n  endfunction\n  \
                  localparam int Q = f(1, 1);\n  \
                  initial $display(\"out=%0d\", Q);\nendmodule\n";
    let parsed = Language::SystemVerilog.parse(source);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let errors: Vec<_> = found
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect();
    let [error, circle] = errors.as_slice() else {
        panic!("two errors, not {}:\n{}", errors.len(), found.render());
    };
    assert!(
        error
            .message
            .contains("`zz` is not a name this scope knows"),
        "{}",
        found.render()
    );
    assert!(
        circle.message.contains(
            "the argument `b` of the constant function is completed from a declaration \
             that reads the type of `b` before it is complete"
        ),
        "{}",
        found.render()
    );
    for diagnostic in [error, circle] {
        assert!(
            diagnostic
                .render(&found.design.sources)
                .starts_with("top.sv:4:"),
            "an error is not at the body of the function: {}",
            found.render()
        );
    }

    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in &references {
        let (outcome, message) = if *simulator == "iverilog" {
            (
                run_iverilog(&path, work.path(), 0),
                "Unable to bind parameter `zz'",
            )
        } else {
            (
                run_verilator(&path, work.path(), 0),
                "Can't find definition of variable: 'zz'",
            )
        };
        match outcome {
            Err(error) if error.contains(message) => {}
            outcome => panic!(
                "{simulator} {version} reads the program otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {outcome:?}"
            ),
        }
    }
}

/// The declaration that completes a non-ANSI argument is read where the
/// body declares it (IEEE 1364-2005 §10.3.1; IEEE 1800-2017 §13.3): its
/// range names a local parameter of the function and reads that one, not a
/// parameter of the module with the same name. Both references read `a` as
/// eight bits and print `out=8` for the constant call and for the call that
/// runs, with and without `N = 3` in the module. A port type that reads
/// such an argument reads it completed: the references part on a scalar
/// port, which Icarus Verilog refuses.
#[test]
fn a_completed_argument_reads_the_local_parameters_of_its_function() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "completed-argument-scope");
    let path = work.path().join("top.sv");
    let function = "function automatic int f;
       input [7:0] a; input b; localparam N = 8; reg [N-1:0] a;
       f = $bits(a);
     endfunction";
    for (index, (module, call, constant)) in [
        (
            "",
            "localparam int Q = f(1, 1); initial $display(\"out=%0d\", Q);",
            true,
        ),
        (
            "localparam int N = 3;",
            "localparam int Q = f(1, 1); initial $display(\"out=%0d\", Q);",
            true,
        ),
        ("", "initial $display(\"out=%0d\", f(1, 1));", false),
        (
            "localparam int N = 3;",
            "initial $display(\"out=%0d\", f(1, 1));",
            false,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let source = format!("module top;\n  {module}\n  {function}\n  {call}\nendmodule\n");
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(
            !found.has_errors() && found.design.is_complete(),
            "{module} {call}: {}",
            found.render()
        );
        // `a` has the eight bits the declaration of the body gives it.
        let subroutine = found
            .design
            .subroutines()
            .iter()
            .find(|subroutine| subroutine.name == "f")
            .expect("the function");
        let a = found.design.object(subroutine.arguments[0].object);
        assert_eq!(
            found.design.r#type(a.ty).width(),
            Some(8),
            "{module} {call}"
        );
        if constant {
            // The constant call reads `a` as eight bits too.
            let parameter = match found.design.find("top.Q") {
                Some(Found::Object(object)) => found.design.object(object),
                other => panic!("`top.Q` is {other:?}, not an object"),
            };
            let ObjKind::Param {
                value: Some(value), ..
            } = &parameter.kind
            else {
                panic!("`top.Q` holds no value: {module}");
            };
            assert_eq!(value, &Const::int(8, 32, true), "{module}");
        }

        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            let printed = if *simulator == "iverilog" {
                run_iverilog(&path, work.path(), index)
            } else {
                run_verilator(&path, work.path(), index)
            }
            .unwrap_or_else(|error| panic!("{simulator} {version}, {module} {call}: {error}"));
            assert_eq!(
                lines(&printed),
                ["out=8"],
                "{simulator} {version}, {module} {call}"
            );
        }
    }
    // A scalar port completed from a parameter of the body: Icarus Verilog
    // refuses the vectored declaration of a scalar port, and Verilator and
    // iapyx read `b` as wide as the two bits of `a`.
    let source = "module top;\n  function automatic int f;\n    input a; input [$bits(a)-1:0] b; \
                  localparam N = 2; reg [N-1:0] a;\n    return $bits(b);\n  endfunction\n  \
                  localparam int Q = f(4, 1);\n  initial $display(\"q=%0d\", Q);\nendmodule\n";
    let parsed = Language::SystemVerilog.parse(source);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(
        !found.has_errors() && found.design.is_complete(),
        "{}",
        found.render()
    );
    let parameter = match found.design.find("top.Q") {
        Some(Found::Object(object)) => found.design.object(object),
        other => panic!("`top.Q` is {other:?}, not an object"),
    };
    let ObjKind::Param { value, .. } = &parameter.kind else {
        panic!("`top.Q` is not a parameter");
    };
    assert_eq!(value, &Some(Const::int(2, 32, true)));

    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in &references {
        let outcome = if *simulator == "iverilog" {
            run_iverilog(&path, work.path(), 4)
        } else {
            run_verilator(&path, work.path(), 4)
        };
        let as_recorded = match *simulator {
            "iverilog" => outcome
                .as_deref()
                .is_err_and(|error| error.contains("vectored net declaration")),
            _ => outcome
                .as_deref()
                .is_ok_and(|printed| lines(printed) == ["q=2"]),
        };
        assert!(
            as_recorded,
            "{simulator} {version} reads a scalar port completed from a parameter of the body \
             otherwise than docs/elaboration-coverage.md records; make the record again: \
             {outcome:?}"
        );
    }
}

/// Both inputs are in scope when the body queries the second one's type
/// (IEEE 1800-2017 §13.4, §20.6.2), even while completing the first.
#[test]
fn a_completed_argument_can_use_the_width_of_a_later_argument() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "later-argument-width");
    let path = work.path().join("top.sv");
    for (index, (module, inputs, completion, result, expected, icarus_rejects)) in [
        (
            "",
            "input [3:0] a; input [7:0] b;",
            "reg [3:0] a;",
            "100*$bits(a) + N",
            408,
            false,
        ),
        (
            "localparam int b = 3;",
            "input a; input [7:0] b;",
            "reg [N-1:0] a;",
            "$bits(a)",
            8,
            true,
        ),
        (
            "",
            "input [3:0] a; input b;",
            "reg [3:0] a; integer b;",
            "100*$bits(a) + N",
            432,
            false,
        ),
        (
            "",
            "input a; input [$bits(a)-1:0] b;",
            "integer a;",
            "N",
            32,
            false,
        ),
        (
            "localparam int W = 3;",
            "input a; input [$bits(a)-1:0] b; localparam W = 8;",
            "reg [W-1:0] a;",
            "N",
            8,
            true,
        ),
        (
            "localparam int W = 3;",
            "parameter W = 4; input a; input [W-1:0] b;",
            "reg [N-1:0] a;",
            "100*$bits(a) + N",
            404,
            true,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let source = format!(
            "module top;\n  {module}\n  function automatic int f;\n    {inputs}\n    \
             localparam N = $bits(b);\n    {completion}\n    f = {result};\n  endfunction\n  \
             localparam int Q = f(1, 1);\n  initial $display(\"out=%0d\", Q);\nendmodule\n"
        );
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(
            !found.has_errors() && found.design.is_complete(),
            "{}",
            found.render()
        );
        let Some(Found::Object(q)) = found.design.find("top.Q") else {
            panic!("missing top.Q");
        };
        let ObjKind::Param { value, .. } = &found.design.object(q).kind else {
            panic!("top.Q is not a parameter");
        };
        assert_eq!(value, &Some(Const::int(expected, 32, true)), "{source}");

        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let outcome = if *simulator == "iverilog" {
                run_iverilog(&path, work.path(), index)
            } else {
                run_verilator(&path, work.path(), index)
            };
            if *simulator == "iverilog" && icarus_rejects {
                assert!(
                    outcome
                        .as_ref()
                        .is_err_and(|e| e.contains("vectored net declaration")),
                    "{simulator} {version}: {outcome:?}"
                );
            } else {
                let printed = outcome.unwrap_or_else(|err| panic!("{simulator} {version}: {err}"));
                assert_eq!(
                    lines(&printed),
                    [format!("out={expected}")],
                    "{simulator} {version}"
                );
            }
        }
    }
}

/// A function whose body completes several non-ANSI arguments, and what each
/// tool makes of the constant call of it.
struct CompletedArguments {
    module: &'static str,
    body: &'static str,
    /// The sum of the widths of the arguments, or the message of the refusal.
    ours: Result<u64, &'static str>,
    iverilog: Result<u64, &'static str>,
    verilator: Result<u64, &'static str>,
}

/// Holds each program to what `docs/elaboration-coverage.md` records: `Q`,
/// the constant call that adds up the widths of the arguments, and in iapyx
/// the widths of the function it lowers, which are the same.
fn check_completed_arguments(name: &str, programs: &[CompletedArguments]) {
    let references = references();
    let work = Scratch::new("iapyx-elab", name);
    let path = work.path().join("top.sv");
    for (index, program) in programs.iter().enumerate() {
        let CompletedArguments { module, body, .. } = program;
        let names: Vec<&str> = ["a", "b", "c"]
            .into_iter()
            .filter(|name| body.contains(&format!(" {name};")))
            .collect();
        let widths: Vec<String> = names.iter().map(|name| format!("$bits({name})")).collect();
        let source = format!(
            "module top;\n  {module}\n  function automatic int f;\n    {body}\n    f = {};\n  \
             endfunction\n  localparam int Q = f({});\n  initial $display(\"out=%0d\", Q);\n\
             endmodule\n",
            widths.join(" + "),
            vec!["1"; names.len()].join(", "),
        );
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        match program.ours {
            Ok(expected) => {
                assert!(
                    !found.has_errors() && found.design.is_complete(),
                    "{module} {body}: {}",
                    found.render()
                );
                let parameter = match found.design.find("top.Q") {
                    Some(Found::Object(object)) => found.design.object(object),
                    other => panic!("`top.Q` is {other:?}, not an object"),
                };
                let ObjKind::Param { value, .. } = &parameter.kind else {
                    panic!("`top.Q` is not a parameter: {module} {body}");
                };
                assert_eq!(
                    value,
                    &Some(iapyx::design::Const::int(expected, 32, true)),
                    "{module} {body}"
                );
                let subroutine = found
                    .design
                    .subroutines()
                    .iter()
                    .find(|subroutine| subroutine.name == "f")
                    .expect("the function");
                let lowered: u64 = subroutine
                    .arguments
                    .iter()
                    .map(|argument| {
                        let object = found.design.object(argument.object);
                        let width = found.design.r#type(object.ty).width();
                        width.expect("the width of an argument")
                    })
                    .sum();
                assert_eq!(lowered, expected, "{module} {body}");
            }
            Err(message) => assert!(
                found.has_errors() && found.render().contains(message),
                "{module} {body}: {}",
                found.render()
            ),
        }

        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            let (outcome, expected) = if *simulator == "iverilog" {
                (run_iverilog(&path, work.path(), index), program.iverilog)
            } else {
                (run_verilator(&path, work.path(), index), program.verilator)
            };
            let as_recorded = match (&outcome, expected) {
                (Ok(printed), Ok(sum)) => lines(printed) == [format!("out={sum}")],
                (Err(error), Err(message)) => error.contains(message),
                _ => false,
            };
            assert!(
                as_recorded,
                "{simulator} {version} reads {module} {body} otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {outcome:?}"
            );
        }
    }
}

/// Every declaration that completes an argument is read among the
/// declarations of the body before it (IEEE 1800-2017 §6.5, §23.9), and not
/// only the first: one that stands earlier in the body than the one before it in
/// the order of the arguments, and one that completes two arguments, leave
/// what follows them in the scope of the next. The last program has a
/// parameter of the module that the constant call must not read in place of
/// the function's own; Icarus Verilog refuses its scalar port.
#[test]
fn every_completing_declaration_reads_the_names_declared_before_it() {
    check_completed_arguments(
        "completed-arguments-before",
        &[
            CompletedArguments {
                module: "",
                body: "input [7:0] a; input [7:0] b; input [3:0] c; reg [7:0] b; \
                       localparam N = 8; reg [N-1:0] a; localparam M = 4; reg [M-1:0] c;",
                ours: Ok(20),
                iverilog: Ok(20),
                verilator: Ok(20),
            },
            CompletedArguments {
                module: "",
                body: "input [7:0] a; input [7:0] b; input [2:0] c; reg [7:0] a, b; \
                       localparam Z = 3; reg [Z-1:0] c;",
                ours: Ok(19),
                iverilog: Ok(19),
                verilator: Ok(19),
            },
            CompletedArguments {
                module: "",
                body: "input [7:0] a; input [7:0] b; input [2:0] c; reg [7:0] a, b; \
                       reg [2:0] v; reg [$bits(v)-1:0] c;",
                ours: Ok(19),
                iverilog: Ok(19),
                verilator: Ok(19),
            },
            CompletedArguments {
                module: "localparam int Z = 2;",
                body: "input [7:0] a; input [7:0] b; input c; reg [7:0] a, b; \
                       localparam Z = 4; reg [Z-1:0] c;",
                ours: Ok(20),
                iverilog: Err("vectored net declaration"),
                verilator: Ok(20),
            },
        ],
    );
}

/// A declaration that completes an argument does not read a name the body
/// declares after it, whichever argument it completes: data is declared before
/// it is used (IEEE 1800-2017 §6.5), so `N` is the module's three, or no name
/// at all. The later argument that
/// `a_completed_argument_can_use_the_width_of_a_later_argument` reads is later
/// among the arguments only: its `input` stands above what reads it. Icarus Verilog reads the port with a range so
/// and refuses the scalar one; Verilator reads the later `N`, and refuses
/// the range that conflicts with it.
#[test]
fn a_completing_declaration_reads_no_name_declared_after_it() {
    check_completed_arguments(
        "completed-arguments-after",
        &[
            CompletedArguments {
                module: "localparam int N = 3;",
                body: "input [7:0] a; input [2:0] b; reg [N-1:0] b; localparam N = 8; \
                       reg [N-1:0] a;",
                ours: Ok(11),
                iverilog: Ok(11),
                verilator: Err("conflicts with type declaration: 'b'"),
            },
            CompletedArguments {
                module: "localparam int N = 3;",
                body: "input [7:0] a; input b; reg [N-1:0] b; localparam N = 8; reg [N-1:0] a;",
                ours: Ok(11),
                iverilog: Err("vectored net declaration"),
                verilator: Ok(16),
            },
            CompletedArguments {
                module: "",
                body: "input [7:0] a; input b; reg [N-1:0] b; localparam N = 8; reg [N-1:0] a;",
                ours: Err("`N` is not a name this scope knows"),
                iverilog: Err("Unable to bind parameter `N'"),
                verilator: Ok(16),
            },
        ],
    );
}

/// A call in a local initializer reads the default and the return range of
/// a function a generate block declares in the block (IEEE 1800 §13.4.1,
/// §13.5.3, §27.2): `K` is a parameter of the block, which the module does
/// not declare. The default is 7, and the return range keeps 7 bits of 200.
#[test]
fn a_local_initializer_call_reads_a_function_of_its_generate_block() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "generate-function-initializer");
    let path = work.path().join("top.sv");
    let default = "function automatic int f(input int a = K); return a; endfunction";
    let range = "function automatic [K-1:0] f(input int a); return a; endfunction";
    for (index, (function, declaration, display, expected, icarus_reads)) in [
        (
            default,
            "int x = f();",
            r#"$display("x=%0d", x);"#,
            "x=7",
            true,
        ),
        (
            default,
            "int x = f(.a());",
            r#"$display("x=%0d", x);"#,
            "x=7",
            true,
        ),
        (
            range,
            "int x = f(200);",
            r#"$display("x=%0d", x);"#,
            "x=72",
            true,
        ),
        (
            default,
            "int arr[8]; int x[2] = arr[0 +: $bits(f())/16];",
            r#"$display("n=%0d", $size(x));"#,
            "n=2",
            false,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let source = format!(
            "module top;
               if (1) begin : g
                 localparam int K = 7;
                 {function}
                 task automatic t();
                   {declaration}
                   {display}
                 endtask
                 initial t();
               end
             endmodule"
        );
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(
            found.diagnostics.is_empty(),
            "{declaration}: {}",
            found.render()
        );

        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            // Icarus Verilog does not read a slice of an unpacked array.
            let printed = match *simulator {
                "iverilog" if icarus_reads => run_iverilog(&path, work.path(), index),
                "iverilog" => continue,
                _ => run_verilator(&path, work.path(), index),
            }
            .unwrap_or_else(|error| panic!("{simulator} {version}, {declaration}: {error}"));
            assert_eq!(
                lines(&printed),
                [expected],
                "{simulator} {version}, {declaration}"
            );
        }
    }
}

/// Separate formal declarations and declaration assignments agree with the
/// references on both legal types and conflicting types.
#[test]
fn subroutine_initializer_type_checks_agree_with_references() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "subroutine-initializer-types");
    let source = concat!(
        "module top;\n",
        "  localparam W = 3;\n",
        "  task static out_task;\n",
        "    output [7:0] q; localparam W = 8; reg [W-1:0] q = 7;\n",
        "    $display(\"output=%0d\", $bits(q));\n",
        "  endtask\n",
        "  task static io_task;\n",
        "    inout [7:0] q; localparam W = 8; reg [W-1:0] q = 7;\n",
        "    $display(\"inout=%0d\", $bits(q));\n",
        "  endtask\n",
        "  task automatic array_element();\n",
        "    int a[2]; int b = a[0]; $display(\"element=%0d\", $bits(b));\n",
        "  endtask\n",
        "  reg [7:0] v;\n",
        "  initial begin out_task(v); io_task(v); array_element(); end\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(
        !found.has_errors() && found.design.is_complete(),
        "{}",
        found.render()
    );
    for name in ["out_task", "io_task"] {
        let task = found
            .design
            .subroutines()
            .iter()
            .find(|task| task.name == name)
            .unwrap();
        let object = found.design.object(task.arguments[0].object);
        assert_eq!(found.design.r#type(object.ty).width(), Some(8));
        assert_eq!(task.initializers[0].object, task.arguments[0].object);
    }
    let path = work.path().join("accepted.sv");
    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in &references {
        let printed = match *simulator {
            "iverilog" => run_iverilog(&path, work.path(), 0),
            _ => run_verilator(&path, work.path(), 0),
        }
        .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(
            lines(&printed),
            ["element=32", "inout=8", "output=8"],
            "{simulator} {version}"
        );
    }
    for (declarations, actual, code) in [
        ("output int q; int q = 1;", "v", Code::Duplicate),
        ("input reg q; reg q = 1;", "v[0]", Code::Duplicate),
        ("inout reg q; reg q = 1;", "v[0]", Code::Duplicate),
        ("output [7:0] q; reg [3:0] q = 1;", "v[7:0]", Code::Port),
        ("int a[2] = 1;", "", Code::Assignment),
        ("int a[2]; int b = a;", "", Code::Assignment),
        ("int a[2]; int b[3] = a;", "", Code::Assignment),
        ("real r = 1.0; int a = r[0];", "", Code::Assignment),
        ("real r = 1.0; int a = r[1:0];", "", Code::Assignment),
        (
            "localparam K = 1; int w[4]; int a[3] = w[0:K];",
            "",
            Code::Assignment,
        ),
        ("int w[4]; int n; int a[2] = w[n:n+1];", "", Code::Range),
        ("int w[4]; int n; int a[2] = w[0 +: n];", "", Code::Range),
        ("int w[3]; int a[2] = w[1:0];", "", Code::Range),
        (
            "int w[3]; real r; int a[2] = w[r[0] +: 2];",
            "",
            Code::Range,
        ),
        (
            "int w[4]; int n; int a[2] = n ? w[0:1] : w[0:2];",
            "",
            Code::Assignment,
        ),
        (
            "int w[4]; int n; int a[2] = n ? w[0:1] : 0;",
            "",
            Code::Assignment,
        ),
        (
            "int w[4]; bit n; int a[2] = n ? w[0:1] : $bits(n);",
            "",
            Code::Assignment,
        ),
    ] {
        let source = format!("module top;\n  task automatic t;\n    {declarations}\n  endtask\n  int v; initial t({actual});\nendmodule\n");
        let parsed = Language::SystemVerilog.parse(&source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(
            found.diagnostics.iter().any(|d| d.code == code),
            "{declarations}: {}",
            found.render()
        );
        let path = work.path().join("rejected.sv");
        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, stderr) =
                reference_stderr(simulator, &flags, &path, &work.path().join("rejected.vvp"));
            assert!(
                !accepted,
                "{simulator} {version} accepted {declarations}: {stderr}"
            );
        }
    }
    // The references disagree about these two declaration forms.
    for (declarations, actual, accepted_by_icarus, code) in [
        ("output var q; reg q = 1;", "v", true, Some(Code::Duplicate)),
        ("int a[2]; int b[2] = a;", "", false, None),
        ("int a[3]; int b[2] = a[0:1];", "", false, None),
    ] {
        let source = format!("module top;\n  task automatic t;\n    {declarations}\n    $display(\"called\");\n  endtask\n  reg v; initial t({actual});\nendmodule\n");
        let parsed = Language::SystemVerilog.parse(&source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        match code {
            Some(code) => assert!(
                found.diagnostics.iter().any(|d| d.code == code),
                "{}",
                found.render()
            ),
            None => assert!(!found.has_errors(), "{}", found.render()),
        }
        let path = work.path().join("disagreement.sv");
        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, stderr) = reference_stderr(
                simulator,
                &flags,
                &path,
                &work.path().join("disagreement.vvp"),
            );
            assert_eq!(
                accepted,
                if *simulator == "iverilog" {
                    accepted_by_icarus
                } else {
                    !accepted_by_icarus
                },
                "{simulator} {version}: {declarations}: {stderr}"
            );
        }
    }
    // Braces give the elements of an unpacked array (§10.10). Verilator
    // reads them; Icarus Verilog 13.0 reports an internal error and leaves
    // the elements zero.
    let source = concat!(
        "module top;\n",
        "  task automatic t;\n",
        "    int a[2] = {32'd1, 32'd2}; $display(\"values=%0d,%0d\", a[0], a[1]);\n",
        "  endtask\n",
        "  initial t();\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(
        found
            .diagnostics
            .iter()
            .any(|d| d.code == Code::Unsupported),
        "{}",
        found.render()
    );
    let path = work.path().join("concatenation.sv");
    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in &references {
        let (printed, expected) = match *simulator {
            "iverilog" => (run_iverilog(&path, work.path(), 0), "values=0,0"),
            _ => (run_verilator(&path, work.path(), 0), "values=1,2"),
        };
        let printed = printed.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(lines(&printed), [expected], "{simulator} {version}");
    }
}

/// A call that does not fit the task or the function it names: the wrong
/// number of arguments, an argument it does not have, an actual of an
/// output argument that is no lvalue, a task or a function declared `void`
/// called in an expression, a function read as a value, and a `return`
/// that stands outside a subroutine, inside a fork-join block of one, or
/// with a value a task does not return (IEEE 1364-2005 §10.2.2, §10.3.3;
/// IEEE 1800 §13.4.1, §13.5.1, §13.5.2). Both references refuse each, and
/// each is an error at the call or at the keyword here.
#[test]
fn calls_that_do_not_fit_their_subroutine_are_refused_as_the_references_refuse_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "bad-calls");
    const DECLARATIONS: &str = concat!(
        "  reg [7:0] r;\n",
        "  function [7:0] f(input [7:0] a, input [7:0] b); f = a + b; endfunction\n",
        "  task t(input [7:0] a, output [7:0] q); q = a; endtask\n",
        "  function void v(); ; endfunction\n",
    );
    let cases: [(&str, &str, &str); 10] = [
        ("r = f(1);", "top.sv:7:9: error: the argument `b` of the function `f` is not given by the call", "missing"),
        ("t(1, r, 3);", "top.sv:7:5: error: the task `t` takes 2 arguments, and the call gives 3", "Too many"),
        ("r = f(1, .c(2));", "top.sv:7:14: error: the function `f` has no argument `c`", "No argument called `c`"),
        (
            "t(1, 2);",
            "top.sv:7:10: error: the actual of an output argument `q` of the task `t` shall be an lvalue",
            "l-value",
        ),
        ("r = t(1, r) + 1;", "top.sv:7:9: error: `t` is a task and cannot be called in an expression", "No function named `t'"),
        ("r = f + 1;", "top.sv:7:9: error: `f` names a function and cannot be used as a value", "Unable to bind wire/reg/memory `f'"),
        ("r = v() + 1;", "top.sv:7:9: error: `v` is a function declared `void` and cannot be called in an expression", "void"),
        ("return;", "top.sv:7:5: error: `return` can only be used in the body of a task or a function", "\"return\""),
        (
            "r = forked(); r = bare();",
            "top.sv:7:30: error: a function returns a value: `return expression;` (IEEE 1800 §13.4.1)",
            "Return",
        ),
        (
            "looped();",
            "top.sv:6:57: error: `return` cannot be used inside a fork-join block",
            "Return",
        ),
    ];
    let mut failures = Vec::new();
    for (index, (statement, error, icarus)) in cases.iter().enumerate() {
        let extra = if statement.starts_with("r = forked") {
            "  function int forked(); fork return 1; join_none endfunction\n  function int bare(); begin return; end endfunction\n"
        } else if statement.starts_with("looped") {
            "  task looped(); fork for (int i = 0; i < 2; i++) begin return; end join_none endtask\n"
        } else {
            ""
        };
        let source = format!("module top;\n{DECLARATIONS}{extra}  initial begin\n    {statement}\n  end\nendmodule\n");
        let Err(reported) = ours(&source, Language::SystemVerilog) else {
            failures.push(format!("case {index}: iapyx accepted `{statement}`"));
            continue;
        };
        if !reported.contains(error) {
            failures.push(format!(
                "case {index}: iapyx reports {reported:?}, wanted `{error}`"
            ));
        }
        let path = work.path().join(format!("case{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            // `lint` is `Ok` when Verilator refuses the program.
            let printed = match *simulator {
                "iverilog" => run_iverilog(&path, work.path(), index).unwrap_err(),
                _ => match lint("verilator", &path) {
                    Ok(()) => String::new(),
                    Err(error) => {
                        failures.push(format!("case {index}, verilator: {error}"));
                        String::new()
                    }
                },
            };
            let wanted = if *simulator == "iverilog" {
                *icarus
            } else {
                ""
            };
            if !wanted.is_empty() && !printed.contains(wanted) {
                failures.push(format!(
                    "case {index}, {simulator} {version}: printed {printed:?}, wanted `{wanted}`; \
                     make the record in docs/elaboration-coverage.md again"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// An actual of an output or an inout argument is an expression a procedural
/// assignment can write (IEEE 1364-2005 §10.2.2; IEEE 1800 §13.5), which a
/// parameter and a localparam are not (IEEE 1800 §6.20). Both references
/// refuse each as the actual of a task, by itself, in a select and in a
/// concatenation, in both languages, and each is the error of an assignment
/// here. A specparam is refused by Icarus Verilog 13.0 and read by Verilator
/// 5.054, as `elaboration-coverage.md` records. A localparam that an index
/// of the actual reads is not written, and the three read the call.
#[test]
fn an_actual_that_cannot_be_written_is_refused_as_the_references_refuse_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "written-actuals");
    // The call, the name refused in it with its column and what it is, or
    // `None` where the call is read, and whether Verilator refuses it.
    let cases = [
        ("o(P);", Some((7, "P", "parameter")), true),
        ("o(Q);", Some((7, "Q", "localparam")), true),
        ("io(P);", Some((8, "P", "parameter")), true),
        ("io(Q);", Some((8, "Q", "localparam")), true),
        ("o(Q[0]);", Some((7, "Q", "localparam")), true),
        ("io({y[3:0], Q[3:0]});", Some((17, "Q", "localparam")), true),
        ("o(D);", Some((7, "D", "specparam")), false),
        ("o(y[Q]);", None, false),
    ];
    let mut failures = Vec::new();
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        for (index, (call, refused, by_verilator)) in cases.into_iter().enumerate() {
            let program = format!(
                concat!(
                    "module top;\n",
                    "  reg [7:0] y;\n",
                    "  parameter [7:0] P = 2;\n",
                    "  localparam [7:0] Q = 3;\n",
                    "  specparam D = 4;\n",
                    "  task o; output [7:0] v; v = 1; endtask\n",
                    "  task io; inout [7:0] v; v = v + 1; endtask\n",
                    "  initial begin\n",
                    "    {}\n",
                    "  end\n",
                    "endmodule\n",
                ),
                call
            );
            let parsed = language.parse(&program);
            assert!(parsed.is_ok(), "{call}: {}", parsed.render("top"));
            let found = elaborate(vec![SourceFile::new("top", parsed)], None);
            let errors: Vec<String> = found
                .diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.severity == Severity::Error)
                .map(|diagnostic| {
                    let position = diagnostic.loc.and_then(|loc| found.design.position(loc));
                    format!("{}: {}", position.unwrap(), diagnostic.message)
                })
                .collect();
            let wanted: Vec<String> = refused
                .iter()
                .map(|(column, name, kind)| {
                    format!("top:9:{column}: `{name}` is a {kind} and cannot be written")
                })
                .collect();
            if errors != wanted {
                failures.push(format!(
                    "{language:?}, `{call}`: iapyx reports {errors:?}, wanted {wanted:?}"
                ));
            }
            let extension = match language {
                Language::Verilog2005 => "v",
                Language::SystemVerilog => "sv",
            };
            let source = work.path().join(format!("case{index}.{extension}"));
            let model = work.path().join(format!("case{index}.vvp"));
            fs::write(&source, &program).expect("the source");
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, language);
                let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
                let message = refused.and_then(|(_, name, _)| match *simulator {
                    "iverilog" => Some(format!("Could not find variable ``{name}")),
                    _ => by_verilator.then(|| format!("Storing to parameter variable '{name}'")),
                });
                let as_recorded = match message {
                    Some(message) => !accepted && printed.contains(&message),
                    None => accepted,
                };
                if !as_recorded {
                    failures.push(format!(
                        "{simulator} {version} reads `{call}` as {language:?} otherwise than \
                         docs/elaboration-coverage.md records; make the record again: {printed}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A port the body of a task or a function declares when the header lists
/// its ports in parentheses. The production with a list is followed by
/// block item declarations alone (IEEE 1800-2017 A.2.6, A.2.7), so each
/// program is a syntax error here at the body port, in both languages.
/// Icarus Verilog 13.0 refuses each with a syntax error on that line.
/// Verilator 5.054 adds the port to the ones the header lists: it refuses
/// a call that leaves the port out, reads one that gives it a value, reads
/// a function nothing calls, and refuses a body port with the name of a
/// listed one. The disagreement is recorded in `elaboration-coverage.md`.
#[test]
fn a_port_declared_in_the_body_beside_a_port_list_is_refused_as_icarus_refuses_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "body-ports");
    const MISSING: Option<&str> = Some("Missing argument on non-defaulted argument 'b'");
    let both: &[Language] = &[Language::Verilog2005, Language::SystemVerilog];
    let sv: &[Language] = &[Language::SystemVerilog];
    // The items of the module, the line of the body port, the languages
    // the program is read as, and the error Verilator gives, `None` where
    // it reads the program.
    type Case<'a> = (&'a str, u32, &'a [Language], Option<&'a str>);
    let cases: [Case<'_>; 17] = [
        (
            "  function [7:0] f(input [3:0] a);\n    input [7:0] b;\n    f = a;\n  endfunction\n  \
             initial r = f(3);\n",
            4,
            both,
            MISSING,
        ),
        (
            "  task t(input [3:0] a);\n    input [7:0] b;\n    r = a;\n  endtask\n  \
             initial t(3);\n",
            4,
            both,
            MISSING,
        ),
        // After a variable of the body.
        (
            "  function [7:0] f(input [3:0] a);\n    reg [7:0] c;\n    input [7:0] b;\n    \
             f = a;\n  endfunction\n  initial r = f(3);\n",
            5,
            &[Language::Verilog2005],
            MISSING,
        ),
        (
            "  task t(input [3:0] a);\n    reg [7:0] c;\n    input [7:0] b;\n    r = a;\n  \
             endtask\n  initial t(3);\n",
            5,
            &[Language::Verilog2005],
            MISSING,
        ),
        // A list with no port in it.
        (
            "  task t();\n    input [7:0] b;\n    r = 1;\n  endtask\n  initial t();\n",
            4,
            sv,
            MISSING,
        ),
        // The call gives the port beside an empty list a value.
        (
            "  task t();\n    input [7:0] b;\n    r = b;\n  endtask\n  initial t(1);\n",
            4,
            sv,
            None,
        ),
        (
            "  function [7:0] f();\n    input [7:0] b;\n    f = b;\n  endfunction\n  \
             localparam P = f(1);\n",
            4,
            sv,
            None,
        ),
        // The call gives the body port a value.
        (
            "  function [7:0] f(input [3:0] a);\n    input [7:0] b;\n    f = a + b;\n  \
             endfunction\n  initial r = f(3, 4);\n",
            4,
            both,
            None,
        ),
        // Nothing calls the function.
        (
            "  function [7:0] f(input [3:0] a);\n    input [7:0] b;\n    f = a;\n  \
             endfunction\n",
            4,
            both,
            None,
        ),
        // The body declares the name the header lists again.
        (
            "  function [7:0] f(input [3:0] a);\n    input [7:0] a;\n    f = a;\n  \
             endfunction\n  initial r = f(3);\n",
            4,
            both,
            Some("Duplicate declaration of signal: 'a'"),
        ),
        // A constant expression calls the function.
        (
            "  function [7:0] f(input [3:0] a);\n    input [7:0] b;\n    f = a;\n  \
             endfunction\n  localparam P = f(3);\n",
            4,
            sv,
            MISSING,
        ),
        (
            "  function [7:0] f(input [3:0] a);\n    input [7:0] b;\n    f = a;\n  \
             endfunction\n  localparam Q = f(3, 4);\n",
            4,
            sv,
            None,
        ),
        // In a generate block, whether or not the design takes the branch.
        (
            "  generate if (0) begin : g\n  function f(input a);\n    input b;\n    f = a;\n  \
             endfunction\n  end endgenerate\n",
            5,
            both,
            None,
        ),
        (
            "  generate if (1) begin : g\n  function f(input a);\n    input b;\n    f = a;\n  \
             endfunction\n  end endgenerate\n",
            5,
            both,
            None,
        ),
        (
            "  generate if (0) begin : g\n  task t(input a);\n    input b;\n    ;\n  \
             endtask\n  end endgenerate\n",
            5,
            both,
            None,
        ),
        (
            "  generate if (1) begin : g\n  task t(input a);\n    input b;\n    ;\n  \
             endtask\n  end endgenerate\n",
            5,
            both,
            None,
        ),
        // In a module no instance reaches.
        (
            "endmodule\nmodule leaf;\n  task t(input a);\n    input b;\n    ;\n  endtask\n\
             endmodule\nmodule other;\n  generate if (0) begin : g leaf u(); end endgenerate\n",
            6,
            both,
            None,
        ),
    ];
    let mut failures = Vec::new();
    for (index, (items, line, languages, verilator)) in cases.iter().enumerate() {
        let source = format!("module top;\n  reg [7:0] r;\n{items}endmodule\n");
        for language in *languages {
            let at = format!("case {index}, read as {language:?}");
            let parsed = language.parse(&source);
            assert!(parsed.is_ok(), "{at}: {}", parsed.render("top.sv"));
            let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
            let reported = found
                .diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.code == Code::Syntax)
                .count();
            let rendered = found.render();
            if reported != 1 || !rendered.contains(&format!("top.sv:{line}:5: error: ")) {
                failures.push(format!("{at}: iapyx reports {rendered:?}"));
            }
            let ending = match language {
                Language::Verilog2005 => "v",
                Language::SystemVerilog => "sv",
            };
            let path = work.path().join(format!("case{index}.{ending}"));
            fs::write(&path, &source).expect("the source");
            let model = work.path().join(format!("case{index}.vvp"));
            for (simulator, _path, version) in &references {
                let flags = reference_flags(simulator, *language);
                let (accepted, printed) = reference_stderr(simulator, &flags, &path, &model);
                let as_recorded = if *simulator == "iverilog" {
                    !accepted && printed.contains(&format!(":{line}: syntax error"))
                } else {
                    match verilator {
                        Some(error) => !accepted && printed.contains(error),
                        None => accepted,
                    }
                };
                if !as_recorded {
                    failures.push(format!(
                        "{at}: {simulator} {version} accepted: {accepted}, printed {printed:?}; \
                         make the record in docs/elaboration-coverage.md again"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The rules of the body of a function that need neither a type nor a
/// scope are the same for a function only a constant expression calls,
/// whose body the constant-function reader runs, and for one only a process
/// calls, whose body elaboration lowers (IEEE 1800 §12.8, §13.4,
/// §13.4.1). Both references refuse each form from whichever caller the
/// function has, and each is one error at the statement here.
#[test]
fn a_function_body_refuses_the_same_statements_whichever_the_caller() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "body-rules");
    let cases: [(&str, &str, &str, &str, &str); 8] = [
        (
            "break;",
            "",
            "localparam int P = f(1);",
            "a `break` outside a loop in a constant function",
            "Unable to evaluate parameter P value",
        ),
        (
            "continue;",
            "",
            "localparam int P = f(1);",
            "a `continue` outside a loop in a constant function",
            "Unable to evaluate parameter P value",
        ),
        (
            "if (n == 0) break;",
            "",
            "localparam int P = f(1);",
            "a `break` outside a loop in a constant function",
            "'break' not in a loop",
        ),
        (
            "if (n == 1) return;",
            "",
            "localparam int P = f(1);",
            "a `return` without a value in a constant function",
            "Return from top.f requires a return value expression",
        ),
        (
            "if (n == 0) return;",
            "",
            "localparam int P = f(1);",
            "a `return` without a value in a constant function",
            "Return from top.f requires a return value expression",
        ),
        (
            "#1 s = 1;",
            "logic clk;",
            "int r; initial r = f(1);",
            "a function shall not contain a delay control",
            "functions cannot have delay statements",
        ),
        (
            "@(clk) s = 1;",
            "logic clk;",
            "int r; initial r = f(1);",
            "a function shall not contain an event control",
            "functions cannot have event statements",
        ),
        (
            "wait (clk) s = 1;",
            "logic clk;",
            "int r; initial r = f(1);",
            "a function shall not contain a `wait` statement",
            "functions cannot have wait statements",
        ),
    ];
    let mut failures = Vec::new();
    for (index, (statement, declarations, caller, error, icarus)) in cases.iter().enumerate() {
        let source = format!(
            "module top;\n  {declarations}\n  function automatic int f(input int n);\n    int s;\n    \
             s = 0;\n    {statement}\n    return s;\n  endfunction\n  {caller}\nendmodule\n"
        );
        let Err(reported) = ours(&source, Language::SystemVerilog) else {
            failures.push(format!("case {index}: iapyx accepted `{statement}`"));
            continue;
        };
        if !reported.contains(error) {
            failures.push(format!(
                "case {index}: iapyx reports {reported:?}, wanted `{error}`"
            ));
        }
        let path = work.path().join(format!("case{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            // `lint` is `Ok` when Verilator refuses the program.
            let printed = match *simulator {
                "iverilog" => run_iverilog(&path, work.path(), index).unwrap_err(),
                _ => match lint("verilator", &path) {
                    Ok(()) => String::new(),
                    Err(error) => {
                        failures.push(format!("case {index}, verilator: {error}"));
                        String::new()
                    }
                },
            };
            let wanted = if *simulator == "iverilog" {
                *icarus
            } else {
                ""
            };
            if !wanted.is_empty() && !printed.contains(wanted) {
                failures.push(format!(
                    "case {index}, {simulator} {version}: printed {printed:?}, wanted `{wanted}`; \
                     make the record in docs/elaboration-coverage.md again"
                ));
            }
        }
    }
    // A form the references part on: a control written inside an
    // assignment of the function. Icarus Verilog 13.0 compiles the program
    // and Verilator 5.054 refuses it. Elaboration lowers it, and
    // `docs/elaboration-coverage.md` records the stand.
    let within = "module top;\n  int r;\n  function automatic int f(input int n); int s; s = #5 1; return s; \
                  endfunction\n  initial r = f(1);\nendmodule\n";
    if let Err(reported) = ours(within, Language::SystemVerilog) {
        failures.push(format!(
            "a control inside an assignment: iapyx refuses: {reported}"
        ));
    }
    let path = work.path().join("within.sv");
    fs::write(&path, within).expect("the source");
    for (simulator, _, version) in &references {
        // Icarus Verilog compiles and runs the program; `lint` is `Ok` when
        // Verilator refuses it.
        let outcome = match *simulator {
            "iverilog" => run_iverilog(&path, work.path(), 8).map(|_| ()),
            _ => lint("verilator", &path),
        };
        if let Err(error) = outcome {
            failures.push(format!(
                "a control inside an assignment, {simulator} {version}: {error}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The name of a block is declared in the scope the block stands in, and a
/// block without a name that declares nothing opens none (IEEE 1800-2017
/// §9.3.4), nor does a loop that declares no variable. A label before a
/// statement names a block too (§9.3.5). So a function that reads the name as
/// a value, or declares it twice, is refused whether a constant expression
/// or a process calls it. The name is declared for the whole of that scope,
/// before the block as after it (§3.13 f), §23.9): a read that stands before
/// the block is refused the same, in the body of the function, in an arm
/// that is not taken, in the index of a select, in a named block the name
/// reaches through and in the body of a loop that opens a scope. Both
/// references refuse each program; Icarus Verilog 13.0 has no syntax for a
/// label before a statement, and it alone reads `$bits(W)`, which Verilator
/// 5.054 refuses as it refuses a value read.
#[test]
fn a_block_name_of_a_function_is_declared_in_one_scope_whichever_the_caller() {
    use Language::{SystemVerilog, Verilog2005};
    const BOTH: &[Language] = &[Verilog2005, SystemVerilog];
    const SV: &[Language] = &[SystemVerilog];
    const UNBOUND: &str = "Unable to bind wire/reg/memory `W' in `top.f'";
    const DECLARED: &str = "has already been declared in this scope";
    const UNREAD: &str = "syntax error";
    const NO_VALUE: &str = "Found definition of 'W' as a BEGIN but expected a variable";
    const TWO_BLOCKS: &str = "Duplicate declaration of block: 'x'";
    const VARIABLE: &str = "Block has the same name as variable: 'v'";
    const ARGUMENT: &str = "Block has the same name as port: 'n'";
    // The statements of the function, the languages the program is read as,
    // the name iapyx reports, and what Icarus Verilog and Verilator report.
    let cases = [
        (
            "begin begin : W r = 1; end end r = W;",
            BOTH,
            "W",
            UNBOUND,
            NO_VALUE,
        ),
        ("W: r = 1; r = W;", SV, "W", UNREAD, NO_VALUE),
        (
            "begin begin : x r = 1; end end begin : x r = 2; end",
            BOTH,
            "x",
            DECLARED,
            TWO_BLOCKS,
        ),
        (
            "for (i = 0; i < 2; i = i + 1) begin begin : x r = 1; end end begin : x r = 2; end",
            BOTH,
            "x",
            DECLARED,
            TWO_BLOCKS,
        ),
        ("x: r = 1; x: r = 2;", SV, "x", UNREAD, TWO_BLOCKS),
        (
            "begin begin : v r = 1; end end",
            BOTH,
            "v",
            DECLARED,
            VARIABLE,
        ),
        ("v: r = 1;", SV, "v", UNREAD, VARIABLE),
        (
            "begin begin : n r = 1; end end",
            BOTH,
            "n",
            DECLARED,
            ARGUMENT,
        ),
        ("n: r = 1;", SV, "n", UNREAD, ARGUMENT),
        // A read of the name that stands before the block.
        (
            "r = W; begin : W r = r + 1; end",
            BOTH,
            "W",
            UNBOUND,
            NO_VALUE,
        ),
        (
            "if (n == 0) r = W; begin : W r = r + 1; end",
            BOTH,
            "W",
            UNBOUND,
            NO_VALUE,
        ),
        (
            "r = n[W]; begin : W r = 1; end",
            BOTH,
            "W",
            UNBOUND,
            NO_VALUE,
        ),
        ("r = W; W: r = 1;", SV, "W", UNREAD, NO_VALUE),
        (
            "begin : a r = W; end begin : W r = r + 1; end",
            BOTH,
            "W",
            "Unable to bind wire/reg/memory `W' in `top.f.a'",
            NO_VALUE,
        ),
        (
            "begin : b integer z; z = W; r = z; begin : W r = r + 1; end end",
            BOTH,
            "W",
            "Unable to bind wire/reg/memory `W' in `top.f.b'",
            NO_VALUE,
        ),
        (
            "for (int i = 0; i < 1; i++) begin r = W; begin : W r = r + 1; end end",
            SV,
            "W",
            "Unable to bind wire/reg/memory `W' in `top.f.$ivl_for_loop0'",
            NO_VALUE,
        ),
    ];
    // Each caller, with what iapyx says of a name read and of one declared
    // twice: the constant-function reader and elaboration word it apart.
    let callers = [
        (
            "localparam P = f(3);",
            "names a block, not a value",
            "is declared twice in this scope",
        ),
        (
            "integer p; initial p = f(3);",
            "names a block and cannot be used as a value",
            "is declared twice in one scope",
        ),
    ];
    let program = |body: &str, caller: &str| {
        format!(
            "module top;\n  localparam W = 9;\n  function automatic integer f(input integer n);\n    \
             integer r, i, v;\n    begin\n      {body}\n      f = r;\n    end\n  endfunction\n  \
             {caller}\nendmodule\n"
        )
    };
    let references = references();
    let work = Scratch::new("iapyx-elab", "block-name-scope");
    let mut failures = Vec::new();
    for (index, (body, languages, name, icarus, verilator)) in cases.iter().enumerate() {
        for (language, (caller, read, twice)) in languages
            .iter()
            .flat_map(|language| callers.iter().map(move |caller| (*language, *caller)))
        {
            let source = program(body, caller);
            let at = format!("case {index}, read as {language:?}, `{caller}`");
            let error = format!("`{name}` {}", if *name == "W" { read } else { twice });
            match ours(&source, language) {
                Err(reported) if reported.contains(&error) => {}
                outcome => failures.push(format!("{at}: wanted `{error}`, iapyx: {outcome:?}")),
            }
            let ending = match language {
                Verilog2005 => "v",
                SystemVerilog => "sv",
            };
            let path = work.path().join(format!("case{index}.{ending}"));
            let model = work.path().join(format!("case{index}.vvp"));
            fs::write(&path, &source).expect("the source");
            for (simulator, _, version) in &references {
                let wanted = if *simulator == "iverilog" {
                    icarus
                } else {
                    verilator
                };
                let flags = reference_flags(simulator, language);
                let (accepted, printed) = reference_stderr(simulator, &flags, &path, &model);
                if accepted || !printed.contains(wanted) {
                    failures.push(format!(
                        "{at}, {simulator} {version}: accepted {accepted}, printed {printed:?}, \
                         wanted `{wanted}`"
                    ));
                }
            }
        }
    }
    // A type query of the name before the block: Icarus Verilog 13.0 reads
    // the program, and Verilator 5.054 refuses it as a value read.
    const BITS: &str = "r = $bits(W); begin : W r = r + 1; end";
    for (language, (caller, read, _)) in BOTH
        .iter()
        .flat_map(|language| callers.iter().map(move |caller| (*language, *caller)))
    {
        let source = program(BITS, caller);
        let at = format!("`$bits(W)` read as {language:?}, `{caller}`");
        let error = format!("`W` {read}");
        match ours(&source, language) {
            Err(reported) if reported.contains(&error) => {}
            outcome => failures.push(format!("{at}: wanted `{error}`, iapyx: {outcome:?}")),
        }
        let ending = match language {
            Verilog2005 => "v",
            SystemVerilog => "sv",
        };
        let path = work.path().join(format!("bits.{ending}"));
        let model = work.path().join("bits.vvp");
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, language);
            let (accepted, printed) = reference_stderr(simulator, &flags, &path, &model);
            match (*simulator == "iverilog", accepted) {
                (true, true) => {}
                (true, false) => {
                    failures.push(format!("{at}, {simulator} {version}: refused {printed:?}"))
                }
                _ if printed.contains(NO_VALUE) => {}
                _ => failures.push(format!(
                    "{at}, {simulator} {version}: accepted {accepted}, printed {printed:?}, \
                     wanted `{NO_VALUE}`"
                )),
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A function shall not contain a time-controlled statement (IEEE 1800
/// §13.4), "with exceptions noted in 13.4.4": a `fork ... join_none` block of
/// a function may hold any statement a task may, and the first program here is
/// the shape of the example the clause gives. Verilator 5.054 reads a control
/// in such a block and Icarus Verilog 13.0 refuses it as it refuses any
/// control of a function; elaboration follows the standard, and
/// `docs/elaboration-coverage.md` records the split. A control in a block that
/// ends with `join` or `join_any` all three refuse, and so do they a function
/// with the block that a constant expression calls.
#[test]
fn a_join_none_block_of_a_function_may_wait_as_verilator_reads_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "function-join-none");
    const PROCESS: &str = "int r; initial r = f(1);";
    const CONSTANT: &str = "localparam int P = f(1);";
    // The statement of the function, its caller, what iapyx reports, or
    // nothing when it reads the program, what Icarus Verilog reports, and what
    // Verilator does, or nothing when it reads the program.
    let cases = [
        (
            "fork forever @(clk) begin if (q == 0) $display(\"zero\"); end join_none",
            PROCESS,
            None,
            "functions cannot have event statements",
            None,
        ),
        (
            "fork #1 q = 1; join_none",
            PROCESS,
            None,
            "functions cannot have delay statements",
            None,
        ),
        (
            "fork wait (clk) q = 1; join_none",
            PROCESS,
            None,
            "functions cannot have wait statements",
            None,
        ),
        (
            "fork fork #1 q = 1; join join_none",
            PROCESS,
            None,
            "functions cannot have delay statements",
            None,
        ),
        (
            "fork #1 q = 1; join",
            PROCESS,
            Some("a function shall not contain a delay control"),
            "functions cannot have delay statements",
            Some("Only fork .. join_none is legal in functions"),
        ),
        (
            "fork #1 q = 1; join_any",
            PROCESS,
            Some("a function shall not contain a delay control"),
            "functions cannot have delay statements",
            Some("Only fork .. join_none is legal in functions"),
        ),
        (
            "fork #1 q = 1; join_none",
            CONSTANT,
            Some("a parallel block in a constant function"),
            "functions cannot have delay statements",
            Some("Expecting expression to be constant"),
        ),
    ];
    let mut failures = Vec::new();
    for (index, (statement, caller, error, icarus, verilator)) in cases.iter().enumerate() {
        let source = format!(
            "module top;\n  logic clk;\n  int q;\n  function automatic int f(input int n);\n    \
             int s;\n    s = 0;\n    {statement}\n    return s;\n  endfunction\n  {caller}\n\
             endmodule\n"
        );
        match (ours(&source, Language::SystemVerilog), error) {
            (Ok(_), None) => {}
            (Err(reported), Some(error)) if reported.contains(error) => {}
            (Ok(_), Some(error)) => failures.push(format!(
                "case {index}: iapyx accepted `{statement}`, wanted `{error}`"
            )),
            (Err(reported), _) => failures.push(format!(
                "case {index}: iapyx reports {reported:?}, wanted {error:?}"
            )),
        }
        let path = work.path().join(format!("case{index}.sv"));
        let model = work.path().join(format!("case{index}.vvp"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let wanted = if *simulator == "iverilog" {
                Some(*icarus)
            } else {
                *verilator
            };
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(simulator, &flags, &path, &model);
            let as_recorded = match wanted {
                None => accepted,
                Some(wanted) => !accepted && printed.contains(wanted),
            };
            if !as_recorded {
                failures.push(format!(
                    "case {index}, {simulator} {version}: accepted {accepted}, printed \
                     {printed:?}, wanted {wanted:?}; make the record in \
                     docs/elaboration-coverage.md again"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A function shall not contain a `fork ... join` or a `fork ... join_any`
/// block (IEEE 1800 §13.4): the block holds the process that calls the
/// function until its branches end, as a delay control holds it. A `fork ...
/// join_none` block is the exception §13.4.4 gives, and so is a block that
/// ends with `join` or `join_any` inside one. Verilator 5.054 refuses the
/// block, once at the outermost one, and Icarus Verilog 13.0 reads it;
/// elaboration follows the standard, reports each block, and
/// `docs/elaboration-coverage.md` records the split. Read as Verilog-2005,
/// where `fork ... join` is the only block of the three, the rule was not
/// checked: elaboration reports nothing there, as Icarus Verilog reads the
/// block and Verilator refuses it.
#[test]
fn a_fork_join_block_of_a_function_is_refused_as_verilator_reads_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "function-fork-join");
    const PROCESS: &str = "int r; initial r = f(1);";
    const JOINED: &str =
        "a function shall not contain a `fork ... join` or a `fork ... join_any` block";
    const VERILATOR: &str = "Only fork .. join_none is legal in functions";
    // The statement of the function, the language its source is read as,
    // what iapyx reports, or nothing when it reads the program, what Icarus
    // Verilog reports, and what Verilator does, or nothing when it reads the
    // program.
    let cases = [
        (
            "fork q = 1; join",
            Language::SystemVerilog,
            Some(JOINED),
            None,
            Some(VERILATOR),
        ),
        (
            "fork q = 1; join_any",
            Language::SystemVerilog,
            Some(JOINED),
            None,
            Some(VERILATOR),
        ),
        (
            "fork fork q = 1; join q = 2; join",
            Language::SystemVerilog,
            Some(JOINED),
            None,
            Some(VERILATOR),
        ),
        (
            "fork fork #1 q = 1; join_none join",
            Language::SystemVerilog,
            Some(JOINED),
            Some("functions cannot have delay statements"),
            Some(VERILATOR),
        ),
        (
            "fork begin fork q = 1; join fork q = 2; join_any end join_none",
            Language::SystemVerilog,
            None,
            None,
            None,
        ),
        (
            "fork q = 1; join",
            Language::Verilog2005,
            None,
            None,
            Some(VERILATOR),
        ),
    ];
    let mut failures = Vec::new();
    for (index, (statement, language, error, icarus, verilator)) in cases.iter().enumerate() {
        let source = match language {
            Language::SystemVerilog => format!(
                "module top;\n  int q;\n  function automatic int f(input int n);\n    \
                 {statement}\n    return n;\n  endfunction\n  {PROCESS}\nendmodule\n"
            ),
            Language::Verilog2005 => format!(
                "module top;\n  integer q;\n  integer r;\n  function f;\n    input n;\n    \
                 begin\n      {statement}\n      f = n;\n    end\n  endfunction\n  \
                 initial r = f(1);\nendmodule\n"
            ),
        };
        match (ours(&source, *language), error) {
            (Ok(_), None) => {}
            (Err(reported), Some(error)) if reported.contains(error) => {}
            (Ok(_), Some(error)) => failures.push(format!(
                "case {index}: iapyx accepted `{statement}`, wanted `{error}`"
            )),
            (Err(reported), _) => failures.push(format!(
                "case {index}: iapyx reports {reported:?}, wanted {error:?}"
            )),
        }
        let path = work.path().join(format!("case{index}.sv"));
        let model = work.path().join(format!("case{index}.vvp"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let wanted = if *simulator == "iverilog" {
                *icarus
            } else {
                *verilator
            };
            let flags = reference_flags(simulator, *language);
            let (accepted, printed) = reference_stderr(simulator, &flags, &path, &model);
            let as_recorded = match wanted {
                None => accepted,
                Some(wanted) => !accepted && printed.contains(wanted),
            };
            if !as_recorded {
                failures.push(format!(
                    "case {index}, {simulator} {version}: accepted {accepted}, printed \
                     {printed:?}, wanted {wanted:?}; make the record in \
                     docs/elaboration-coverage.md again"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A function calls no task (IEEE 1800 §13.4), whether or not the task
/// waits, and what a `fork ... join_none` block of it holds may call one
/// (§13.4.4). Both references refuse the call as a statement of a function,
/// in each language, and elaboration reports it once, at the call. They part
/// on two forms, where the standard is with Verilator 5.054: Icarus Verilog
/// 13.0 refuses the call inside a `fork ... join_none` block, and reads it
/// inside a block that opens a scope, `begin : b t(x); end`. Where a
/// parameter calls the function as well, Icarus Verilog stops with an
/// internal error and Verilator refuses the parameter. A system task and a
/// `void` function called as a statement of a function all three read.
/// `docs/elaboration-coverage.md` records the forms.
#[test]
fn a_task_called_as_a_statement_of_a_function_is_refused_as_the_references_are_pinned() {
    use Language::{SystemVerilog, Verilog2005};
    const BOTH: &[Language] = &[Verilog2005, SystemVerilog];
    const SV: &[Language] = &[SystemVerilog];
    const PROCESS: &str = "initial r = f(1);";
    // Declared by the one case that calls each: the references check the
    // body of a function nothing calls as well.
    const CALLS_VOID: &str = "function void v(input int x); t(x); endfunction initial r = f(1);";
    const READ_VOID: &str = "function void v(input int x); q = x; endfunction initial r = f(1);";
    const TASK: &str = "`t` is a task and cannot be called in a function (IEEE 1800 §13.4)";
    const ICARUS: Option<&str> = Some("Functions cannot enable/call tasks.");
    const VERILATOR: Option<&str> = Some("Functions cannot invoke tasks");
    /// The statement of the function, the items that call it, the languages
    /// the program is read as, what iapyx reports, and what Icarus Verilog
    /// and Verilator do, each nothing for a program it reads.
    type Case<'a> = (
        &'a str,
        &'a str,
        &'a [Language],
        Option<&'a str>,
        Option<&'a str>,
        Option<&'a str>,
    );
    let cases: [Case; 11] = [
        ("t(x);", PROCESS, BOTH, Some(TASK), ICARUS, VERILATOR),
        ("if (x) t(x);", PROCESS, BOTH, Some(TASK), ICARUS, VERILATOR),
        ("v(x);", CALLS_VOID, SV, Some(TASK), ICARUS, VERILATOR),
        // The disagreements: a block that opens a scope, and `join_none`.
        (
            "begin : b t(x); end",
            PROCESS,
            BOTH,
            Some(TASK),
            None,
            VERILATOR,
        ),
        ("fork t(x); join_none", PROCESS, SV, None, ICARUS, None),
        (
            "fork begin fork t(x); join end join_none",
            PROCESS,
            SV,
            None,
            ICARUS,
            None,
        ),
        // One error each here, from the constant evaluator and from the
        // check of the arguments.
        (
            "t(x);",
            "parameter P = f(1); initial r = f(2);",
            BOTH,
            Some("`t` is not a function this scope knows"),
            Some("internal error: task t doesn't have a definition in top.f."),
            Some("Expecting expression to be constant"),
        ),
        (
            "if (x) t(x);",
            "parameter P = f(0); initial r = f(1);",
            BOTH,
            Some("`t` is not a function this scope knows"),
            Some("internal error: task t doesn't have a definition in top.f."),
            VERILATOR,
        ),
        (
            "t(x, x);",
            PROCESS,
            BOTH,
            Some("the task `t` takes 1 argument, and the call gives 2"),
            ICARUS,
            Some("Too many arguments in call to task 't'"),
        ),
        ("$display(x);", PROCESS, BOTH, None, None, None),
        ("v(x);", READ_VOID, SV, None, None, None),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "function-calls-task");
    let mut failures = Vec::new();
    for (index, (statement, caller, languages, error, icarus, verilator)) in
        cases.iter().enumerate()
    {
        for language in *languages {
            for wait in ["", "#1"] {
                let source = format!(
                    "module top;\n  integer q, r;\n  \
                     task t; input x; integer x; begin {wait} q = x; end endtask\n  \
                     function integer f; input x; integer x;\n    begin\n      {statement}\n      \
                     f = x;\n    end\n  endfunction\n  {caller}\nendmodule\n"
                );
                let at = format!("case {index}, `{statement}` read as {language:?}, `{wait}`");
                match (ours(&source, *language), error) {
                    (Ok(_), None) => {}
                    (Err(reported), Some(error))
                        if reported.matches(": error: ").count() == 1
                            && reported.contains(error) => {}
                    (Ok(_), Some(error)) => {
                        failures.push(format!("{at}: iapyx accepted it, wanted `{error}`"));
                    }
                    (Err(reported), _) => failures.push(format!(
                        "{at}: iapyx reports {reported:?}, wanted {error:?} alone"
                    )),
                }
                let path = work.path().join("top.sv");
                let model = work.path().join("top.vvp");
                fs::write(&path, &source).expect("the source");
                for (simulator, _, version) in &references {
                    let wanted = if *simulator == "iverilog" {
                        *icarus
                    } else {
                        *verilator
                    };
                    let flags = reference_flags(simulator, *language);
                    let (accepted, printed) = reference_stderr(simulator, &flags, &path, &model);
                    let as_recorded = match wanted {
                        None => accepted,
                        Some(wanted) => !accepted && printed.contains(wanted),
                    };
                    if !as_recorded {
                        failures.push(format!(
                            "{at}: {simulator} {version} accepted {accepted}, printed \
                             {printed:?}, wanted {wanted:?}; make the record in \
                             docs/elaboration-coverage.md again"
                        ));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Read as Verilog-2005, a function cannot be called as a statement: the
/// grammar gives the statement to a task alone (IEEE 1364-2005 A.6.3).
/// Icarus Verilog 13.0 refuses it and Verilator 5.054 reads it; elaboration
/// follows the standard with Icarus Verilog, and read as IEEE 1800 the call
/// stands (A.6.9). The disagreement is recorded in `elaboration-coverage.md`.
#[test]
fn a_function_called_as_a_statement_read_as_verilog_2005_follows_icarus() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "function-statement");
    let source = concat!(
        "module top;\n",
        "  reg r;\n",
        "  function f(input a); f = a; endfunction\n",
        "  initial begin r = 1; f(r); $display(\"done %0d\", r); end\n",
        "endmodule\n",
    );
    for (language, wanted) in [
        (
            Language::Verilog2005,
            "a function called as a statement requires SystemVerilog",
        ),
        (Language::SystemVerilog, ""),
    ] {
        let parsed = language.parse(source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
        let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
        let rendered = found.render();
        assert_eq!(
            !found.has_errors(),
            wanted.is_empty(),
            "read as {language:?}: {rendered}"
        );
        assert!(
            rendered.contains(wanted),
            "read as {language:?}: {rendered}"
        );
    }
    let path = work.path().join("top.v");
    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in &references {
        let error = match *simulator {
            "iverilog" => run_iverilog_as("-g2005", &path, work.path(), 0).unwrap_err(),
            _ => String::new(),
        };
        let _ = &version;
        if *simulator != "iverilog" {
            assert!(
                lint("verilator", &path).is_err(),
                "{simulator} {version} refuses a function called as a statement otherwise than \
                 docs/elaboration-coverage.md records"
            );
            continue;
        }
        assert!(
            error.contains("Enable of unknown task ``f''"),
            "{simulator} {version} reads the statement otherwise than docs/elaboration-coverage.md \
             records; make the record again: {error}"
        );
    }
}

/// A task nothing calls, whose body reads a name nothing declares:
/// `task automatic bad(input int a); undeclared_name = a; endtask`. The body
/// is lowered where a call the design lowers reaches it, and none does, so
/// elaboration holds the task without a body and reads the design whole,
/// reporting nothing, read as IEEE 1800 and as Verilog-2005. Icarus Verilog
/// 13.0 and Verilator 5.054 refuse the program at the assignment: a
/// procedural assignment declares no implicit net (IEEE 1364-2005 §4.5;
/// IEEE 1800 §6.10), and the name is searched in the name spaces of the
/// task and of the module around it,
/// which declare it nowhere (IEEE 1364-2005 §12.7; IEEE 1800 §23.9). With a
/// call, `initial bad(1);`, the body is lowered and the assignment is an
/// error at the name here as well. The disagreement is recorded in
/// `elaboration-coverage.md`.
#[test]
fn an_uncalled_task_with_an_undeclared_name_in_its_body_is_read_where_the_references_refuse_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "uncalled-task");
    let sv = concat!(
        "module top;\n",
        "  task automatic bad(input int a);\n",
        "    undeclared_name = a;\n",
        "  endtask\n",
    );
    let verilog = concat!(
        "module top;\n",
        "  task bad;\n",
        "    input a;\n",
        "    begin undeclared_name = a; end\n",
        "  endtask\n",
    );
    // The task with the module around it, the language the program is read
    // as, and the ending of the file.
    let programs: [(&str, Language, &str); 2] = [
        (sv, Language::SystemVerilog, ".sv"),
        (verilog, Language::Verilog2005, ".v"),
    ];
    // The statement after the task; `called` tells whether it reaches it.
    let statements = [(false, "$display(\"hi\")"), (true, "bad(1)")];
    let changed = "reads a task whose body reads a name nothing declares otherwise than \
                   docs/elaboration-coverage.md records; make the record again";
    for (program, (task, language, ending)) in programs.into_iter().enumerate() {
        for (variant, (called, statement)) in statements.into_iter().enumerate() {
            let index = program * statements.len() + variant;
            let source = format!("{task}  initial {statement};\nendmodule\n");
            let parsed = language.parse(&source);
            assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
            let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
            let rendered = found.render();
            assert!(
                found.design.is_complete(),
                "iapyx, read as {language:?}, {changed}: {rendered}"
            );
            // The body is in the design only where a call reaches it.
            let lowered: Vec<bool> = found
                .design
                .subroutines()
                .iter()
                .map(|subroutine| subroutine.body.is_some())
                .collect();
            assert_eq!(lowered, [called], "iapyx, read as {language:?}, {changed}");
            if called {
                assert!(
                    rendered.contains("error: nothing declares `undeclared_name`"),
                    "iapyx, read as {language:?}, {changed}: {rendered}"
                );
            } else {
                assert!(
                    found.diagnostics.is_empty(),
                    "iapyx, read as {language:?}, {changed}: {rendered}"
                );
            }
            let path = work.path().join(format!("case{index}{ending}"));
            fs::write(&path, &source).expect("the source");
            let model = work.path().join(format!("case{index}.vvp"));
            for (simulator, _path, version) in &references {
                let refusal = if *simulator == "iverilog" {
                    "Could not find variable ``undeclared_name'' in ``top.bad''"
                } else {
                    "Can't find definition of variable: 'undeclared_name'"
                };
                let flags = reference_flags(simulator, language);
                let (accepted, printed) = reference_stderr(simulator, &flags, &path, &model);
                assert!(
                    !accepted && printed.contains(refusal),
                    "{simulator} {version}, case {index}, {changed}: {printed}"
                );
            }
        }
    }
}

/// A variable takes a value assignment-compatible with its type (IEEE 1800
/// §6.22, §7.6), in a blocking and a nonblocking assignment and in a
/// variable initializer. With the pinned references, both refuse a select
/// of a `real`, a slice of two elements into an array of three, a scalar
/// into an unpacked array, an array or a slice into a scalar and three
/// values into an array of two. Each is an error here at the value. Both
/// references read an element of an array into a scalar, as does
/// elaboration. Icarus Verilog 13.0 refuses a slice assigned to an array
/// of the same length and an assignment of a whole array. Verilator 5.054
/// and elaboration read both. Verilator reads an unpacked array as an
/// operand of a concatenation, which elaboration refuses. Verilator reads
/// an unpacked array concatenation (§10.10), Icarus Verilog 13.0 stops
/// with an internal error, and elaboration reports it as not elaborated
/// yet. The disagreements are recorded in `elaboration-coverage.md`.
#[test]
fn assignment_types_agree_with_the_references() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "assignment-types");
    let mut failures = Vec::new();
    // Both references refuse each program, and elaboration reports `code`.
    let mut refused = Vec::new();
    for (declarations, statement, code) in [
        ("real v = 1.0; int a;", "a = v[0];", Code::Assignment),
        ("real v = 1.0; int a;", "a <= v[0];", Code::Assignment),
        ("int w[3]; int a3[3];", "a3 = w[0:1];", Code::Assignment),
        ("int w[3]; int a3[3];", "a3 <= w[0:1];", Code::Assignment),
        ("int a[2];", "a = {32'd1, 32'd2, 32'd3};", Code::Unsupported),
        (
            "int a[2];",
            "a <= {32'd1, 32'd2, 32'd3};",
            Code::Unsupported,
        ),
        ("int a[2]; int b;", "b = a;", Code::Assignment),
        ("int w[3]; int s;", "s = w[0:1];", Code::Assignment),
        ("int a[2];", "a = 1;", Code::Assignment),
    ] {
        refused.push((
            format!("module top;\n  {declarations}\n  initial {statement}\nendmodule\n"),
            code,
        ));
    }
    for (declarations, code) in [
        ("real v = 1.0; int a = v[0];", Code::Assignment),
        ("int w[3]; int a3[3] = w[0:1];", Code::Assignment),
        ("int d[2] = 1;", Code::Assignment),
    ] {
        refused.push((format!("module top;\n  {declarations}\nendmodule\n"), code));
    }
    for (index, (source, code)) in refused.iter().enumerate() {
        let parsed = Language::SystemVerilog.parse(source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(
            found
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == *code),
            "{source}: {}",
            found.render()
        );
        let path = work.path().join(format!("refused{index}.sv"));
        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, stderr) = reference_stderr(
                simulator,
                &flags,
                &path,
                &work.path().join(format!("refused{index}.vvp")),
            );
            if accepted {
                failures.push(format!("{simulator} {version} accepted {source}: {stderr}"));
            }
        }
    }
    // Both references read each program and print the same, and so does
    // elaboration.
    let source = concat!(
        "module top;\n",
        "  int a[2]; int b = a[0]; int c; int w[3];\n",
        "  initial begin\n",
        "    a[0] = 3; a[1] = 4; w[1] = a[0]; c = a[1] + w[1];\n",
        "    $display(\"b=%0d c=%0d w=%0d,%0d,%0d\", b, c, w[0], w[1], w[2]);\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    if found.has_errors() || !found.design.is_complete() {
        failures.push(format!("the program: iapyx reports: {}", found.render()));
    }
    let path = work.path().join("accepted.sv");
    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in &references {
        let printed = match *simulator {
            "iverilog" => run_iverilog(&path, work.path(), 0),
            _ => run_verilator(&path, work.path(), 0),
        }
        .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        let printed = lines(&printed).join("\n");
        if printed != "b=0 c=7 w=0,3,0" {
            failures.push(format!("{simulator} {version} printed `{printed}`"));
        }
    }
    // The references disagree on these: `icarus` and `verilator` say
    // whether each reads the program; elaboration reads it or reports
    // `code`.
    let mut disagreements = Vec::new();
    // A slice of an unpacked array of fixed size (IEEE 1800 §7.6).
    for source in [
        "module top;\n  int w[3]; int y2[2];\n  initial y2 = w[0:1];\nendmodule\n",
        "module top;\n  int w[3]; int y2[2] = w[0:1];\nendmodule\n",
    ] {
        disagreements.push((source, false, true, None));
    }
    // A whole unpacked array of an equivalent type (IEEE 1800 §7.6).
    for source in [
        "module top;\n  int a[2]; int b[2];\n  initial b = a;\nendmodule\n",
        "module top;\n  int a[2]; int b[2] = a;\nendmodule\n",
    ] {
        disagreements.push((source, false, true, None));
    }
    disagreements.extend([
        // An unpacked array as an operand of a concatenation (§11.4.12).
        (
            "module top;\n  int a[4]; int x;\n  initial x = {a, 1};\nendmodule\n",
            false,
            true,
            Some(Code::Assignment),
        ),
        // An unpacked array concatenation (IEEE 1800 §10.10).
        (
            "module top;\n  int c[2] = {32'd1, 32'd2};\nendmodule\n",
            false,
            true,
            Some(Code::Unsupported),
        ),
        (
            "module top;\n  int c[2];\n  initial c = {32'd1, 32'd2};\nendmodule\n",
            false,
            true,
            Some(Code::Unsupported),
        ),
    ]);
    for (index, (source, icarus, verilator, code)) in disagreements.into_iter().enumerate() {
        let parsed = Language::SystemVerilog.parse(source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let read = code.is_none();
        let accepted = !found.has_errors();
        if accepted != read {
            failures.push(format!("iapyx read {source}: {}", found.render()));
        }
        if let Some(code) = code {
            assert!(
                found
                    .diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.code == code),
                "{source}: {}",
                found.render()
            );
        }
        let path = work.path().join(format!("disagreement{index}.sv"));
        fs::write(&path, source).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, stderr) = reference_stderr(
                simulator,
                &flags,
                &path,
                &work.path().join(format!("disagreement{index}.vvp")),
            );
            let expected = if *simulator == "iverilog" {
                icarus
            } else {
                verilator
            };
            if accepted != expected {
                failures.push(format!(
                    "{simulator} {version} read {source} as {accepted}, wanted {expected}: {stderr}"
                ));
            }
            // Icarus Verilog stops with an internal error on the braces.
            if *simulator == "iverilog"
                && source.contains("{32'd1")
                && !stderr.contains("internal error")
            {
                failures.push(format!(
                    "{simulator} {version} read {source} without its internal error: {stderr}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The packed widths are observable through truncation of 21 (10101).
/// Group independent calls in a single model per language and reference.
#[test]
fn subroutine_body_ports_match_the_references() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "mixed-subroutine-declarations");
    let path = work.path().join("top.v");
    let common = r#"
module top;
    localparam K = 2;
    function [7:0] first; parameter N=8; input [N-1:0] a; first=a; endfunction
    task t; reg [7:0] x; input [7:0] a; begin x=a; $display("task=%0d", x); end endtask
    function [7:0] last; input [7:0] a; parameter N=8; reg [N-1:0] x;
        begin x=a; last=x; end endfunction
    function [15:0] f1; parameter N=4; input [N-1:0] a; f1=a; endfunction
    function [15:0] f2; parameter K=4; input [K-1:0] a; f2=a; endfunction
    function [15:0] f3; parameter N=2; localparam M=N*2; input [M-1:0] a; f3=a; endfunction
    task narrow; parameter N=4; input [N-1:0] a; $display("narrow=%0d",a); endtask
    function [K-1:0] ret; parameter K=4; input [7:0] a; ret=a; endfunction
    function [15:0] later; input [K-1:0] a; parameter K=4; later=a; endfunction
    localparam C1=f1(21), C2=f2(21);
    initial begin
        $display("constant=%0d,%0d",C1,C2);
        $display("original=%0d,%0d",first(5),last(5)); t(5); narrow(21);
        $display("ports=%0d,%0d,%0d",f1(21),f2(21),f3(21));
        $display("order=%0d,%0d",ret(21),later(21));
    end
endmodule"#;
    let sizes = r#"
module top;
    function [15:0] f4; input [3:0] a; localparam N=$bits(a); input [N-1:0] b; f4=b; endfunction
    function [15:0] f5; input a; integer a; localparam N=$bits(a)/8; input [N-1:0] b; f5=b; endfunction
    function [15:0] f6; input a; localparam N=$bits(a)+3; integer a; input [N-1:0] b; f6=b; endfunction
    function [15:0] f7; reg [3:0] x; localparam N=$bits(x); input [N-1:0] a; f7=a; endfunction
    function [15:0] f8; input a; localparam N=$bits(a)+3; integer a; reg [N-1:0] x;
        begin x=21; f8=x; end endfunction
    localparam C7=f7(21);
    initial $display("sizes=%0d,%0d,%0d,%0d,%0d constant=%0d",f4(1,21),f5(1,21),f6(1,21),f7(21),f8(1),C7);
endmodule"#;
    let duplicate = r#"module top; function [15:0] f; parameter a=4; input [3:0] a;
        f=a; endfunction initial $display("f=%0d", f(21)); endmodule"#;
    for (index, source) in [common, sizes, duplicate].into_iter().enumerate() {
        fs::write(&path, source).unwrap();
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let parsed = language.parse(source);
            assert!(parsed.is_ok(), "{}", parsed.render("top.v"));
            let found = elaborate(vec![SourceFile::new("top.v", parsed)], None);
            if source == duplicate {
                assert_eq!(found.diagnostics.len(), 1, "{}", found.render());
                assert!(found.render().contains("`a` is declared twice"));
            } else {
                assert!(found.diagnostics.is_empty(), "{}", found.render());
            }
            let sv = language.is_systemverilog();
            for (simulator, _, version) in &references {
                let icarus = *simulator == "iverilog";
                if !icarus && !sv && source == sizes {
                    continue;
                } // Verilator requires SV for $bits.
                let output = if icarus {
                    run_iverilog_as(
                        if sv { "-g2012" } else { "-g2005" },
                        &path,
                        work.path(),
                        index,
                    )
                } else {
                    run_verilator_as(
                        Some(if sv { "1800-2023" } else { "1364-2005" }),
                        &path,
                        work.path(),
                        index,
                    )
                };
                if icarus && source == duplicate {
                    let error = output.unwrap_err();
                    assert!(error.contains("'a' has already been declared"), "{error}");
                    continue;
                }
                let printed = output
                    .unwrap_or_else(|error| panic!("{simulator} {version}, {language:?}: {error}"));
                let expected = match index {
                    0 => vec![
                        "constant=5,5",
                        "narrow=5",
                        if icarus { "order=1,1" } else { "order=5,5" },
                        "original=5,5",
                        "ports=5,5,5",
                        "task=5",
                    ],
                    1 => vec!["sizes=5,5,21,5,21 constant=5"],
                    _ => vec!["f=5"],
                };
                assert_eq!(
                    lines(&printed),
                    expected,
                    "{simulator} {version}, {language:?}"
                );
            }
        }
    }
}

/// Objects with a value of their own each, read through every kind of path
/// both references read: down through instances, an instance array, a loop
/// generate construct, a named block, a task and a function; up by the name
/// of an enclosing module, of an enclosing instance and of an instance
/// beside one; and by an escaped name. `own` and `inner` have an instance of
/// their own name beside and inside them.
const HIERARCHICAL_READS: &str = r#"module leaf(input wire i);
  parameter P = 1;
  integer x, written;
  initial x = P;
  initial begin : k
    integer v;
    begin begin : n integer w; w = 41; end end
    v = 42;
  end
endmodule

module up(input wire i);
  integer z;
  initial z = 20;
  initial #2 $display("up.mid %0d", mid.x);
  initial #2 $display("up.m %0d", m.x);
  initial #2 $display("up.s %0d", s.x);
  initial #2 $display("up.up %0d", up.z);
  initial #2 $display("up.top %0d", top.x);
  initial #2 $display("up.top.u %0d", top.u.x);
endmodule

module mid(input wire i);
  integer x, forced;
  initial x = 21;
  up u(i);
endmodule

module own(input wire i);
  integer x;
  initial x = 22;
  initial #2 $display("own %0d", own.x);
endmodule

module inner(input wire i);
  integer x;
  initial x = 23;
  leaf #(24) inner(i);
  initial #2 $display("inner %0d", inner.x);
endmodule

module top;
  integer x;
  wire i;
  initial x = 25;
  task t; integer r; r = 43; endtask
  function integer f; input integer a; integer z; begin z = 44; f = a; end endfunction
  initial t;
  integer got;
  initial got = f(0);
  initial #2 $display("top.later %0d", u.x);
  leaf #(26) u(i);
  leaf #(27) s(i);
  leaf #(28) a[1:0](i);
  leaf #(29) \e.1 (i);
  leaf #(30) \plain (i);
  mid m(i);
  own o(i);
  leaf #(31) own(i);
  inner n(i);
  genvar g;
  generate
    for (g = 0; g < 3; g = g + 1) begin : gen
      leaf #(100 + g) l(i);
      if (g > 0) begin : prev
        initial #2 $display("prev %0d", gen[g - 1].l.x);
      end
    end
  endgenerate
  initial begin : b
    integer v;
    v = 32;
    #2 $display("top.b %0d %0d", b.v, top.b.v);
  end
  initial begin
    u.written = 33;
    s.written <= 34;
    a[0].written = 35;
    force m.forced = 36;
  end
  initial begin
    #2;
    $display("top.u %0d %0d", u.x, top.u.x);
    $display("top.a %0d %0d", a[0].x, a[1].x);
    $display("top.gen %0d %0d", gen[0].l.x, gen[2].l.x);
    $display("top.escaped %0d %0d", \e.1 .x, plain.\x );
    $display("top.m %0d %0d", m.x, m.forced);
    $display("top.inner %0d %0d", n.x, n.inner.x);
    $display("top.k %0d %0d", u.k.v, u.k.n.w);
    $display("top.t %0d", t.r);
    $display("top.f %0d", f.z);
    $display("top.written %0d %0d %0d", u.written, s.written, a[0].written);
    $display("top.P %0d", s.P);
  end
endmodule
"#;

/// The value each object of `design` is given: that of the one statement
/// that assigns it a constant or a parameter, or forces it to one.
fn values_given(found: &Elaborated) -> std::collections::HashMap<ObjectId, i64> {
    let design = &found.design;
    let constant = |value: &Const| match value {
        Const::Int { value, .. } => value.to_u64().map(|value| value as i64),
        _ => None,
    };
    let mut given = std::collections::HashMap::new();
    for object in (0..design.objects().len() as u32).map(ObjectId::from) {
        if let ObjKind::Param {
            value: Some(value), ..
        } = &design.object(object).kind
        {
            given.extend(constant(value).map(|value| (object, value)));
        }
    }
    let parameters = given.clone();
    for statement in design.stmts() {
        let (StmtKind::Assign { lhs, rhs, .. }
        | StmtKind::ProceduralAssign {
            lhs,
            rhs: Some(rhs),
            ..
        }) = &statement.kind
        else {
            continue;
        };
        let ExprKind::Ref(target) = design.expr(*lhs).kind else {
            continue;
        };
        let value = match &design.expr(*rhs).kind {
            ExprKind::Const(value) => constant(value),
            ExprKind::Ref(object) => parameters.get(object).copied(),
            _ => None,
        };
        given.extend(value.map(|value| (target, value)));
    }
    given
}

/// What each `$display` of `design` prints when each `%0d` takes the value
/// the object of its argument is given.
fn displayed_values(found: &Elaborated) -> Vec<String> {
    let design = &found.design;
    let given = values_given(found);
    let mut lines = Vec::new();
    for expression in design.exprs() {
        let ExprKind::Call {
            callee: Callee::System(name),
            args,
        } = &expression.kind
        else {
            continue;
        };
        assert_eq!(name, "display");
        let (format, values) = args.split_first().expect("a format");
        let ExprKind::Const(Const::Str(text)) = &design.expr(*format).kind else {
            panic!("the format is a string");
        };
        let mut line = String::from_utf8(text.clone()).expect("the format");
        for &value in values {
            let text = design.expr_text(value);
            let ExprKind::Ref(object) = design.expr(value).kind else {
                panic!("`{text}` names no object: {}", found.render());
            };
            let value = given.get(&object).copied();
            let value = value.unwrap_or_else(|| panic!("`{text}` is given no value"));
            line = line.replacen("%0d", &value.to_string(), 1);
        }
        lines.push(line);
    }
    lines.sort();
    lines
}

/// Each hierarchical name of an expression refers to the object both
/// references read there (IEEE 1364-2005 §12.5 to §12.7; IEEE 1800 §23.6 to
/// §23.8): the objects have a value of their own each, and the value of the
/// object elaboration resolves a name to is the value both print.
#[test]
fn hierarchical_names_refer_to_the_objects_the_references_read() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "hierarchical-names");
    for (index, language) in [Language::Verilog2005, Language::SystemVerilog]
        .into_iter()
        .enumerate()
    {
        let parsed = language.parse(HIERARCHICAL_READS);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete());
        let printed = displayed_values(&found);
        assert_eq!(printed.len(), 23, "{printed:?}");
        let source = work.path().join(format!("top{index}.sv"));
        fs::write(&source, HIERARCHICAL_READS).expect("the source");
        for (simulator, _, version) in &references {
            let (icarus, verilator) = match language {
                Language::Verilog2005 => ("-g2005", "1364-2005"),
                Language::SystemVerilog => ("-g2012", "1800-2017"),
            };
            let ran = if *simulator == "iverilog" {
                run_iverilog_as(icarus, &source, work.path(), index)
            } else {
                run_verilator_as(Some(verilator), &source, work.path(), index)
            };
            let ran = ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(lines(&ran), printed, "{simulator} {version}");
        }
    }
}

/// The hierarchical names a reference refuses, or reads where the standard
/// has no name: what elaboration reports for each, and what each reference
/// does, pinned. The first both references refuse, as elaboration does; the
/// others are the disagreements `docs/elaboration-coverage.md` records.
#[test]
fn hierarchical_names_the_references_refuse_or_read_apart_are_recorded() {
    const CONSTANT: &str = "is a hierarchical name: a constant expression reads none (IEEE \
                            1800-2017 §6.20.2, §11.2.1)";
    const EXTERNAL: &str = "`genblk1` is the external name of a generate block without a name: \
                            no hierarchical name reads it (IEEE 1800 §23.6, §27.6)";
    const AUTOMATIC: &str = "`r` is declared in the automatic task `t`: no hierarchical name \
                             reaches it (IEEE 1800 §6.21, §23.6)";
    type Read = Result<(), &'static str>;
    let leaf = "module leaf #(parameter P = 2); reg [3:0] x; endmodule\n";
    let rows: Vec<(&str, String, Vec<String>, Read, Read)> = vec![
        (
            "a name the module does not declare",
            "module top; leaf u(); reg [3:0] y; initial y = u.nope; endmodule\n".to_owned(),
            vec!["2:50: the module `leaf` declares no `nope`".to_owned()],
            Err("u.nope"),
            Err("nope"),
        ),
        (
            "a scope nothing declares",
            "module top; leaf u(); reg [3:0] y; initial y = nope.x; endmodule\n".to_owned(),
            vec!["2:48: no scope `nope` is found from here (IEEE 1800 §23.6, §23.8)".to_owned()],
            Err("nope.x"),
            Err("nope"),
        ),
        (
            "an instance as a value",
            "module top; leaf u(); reg [3:0] y; initial y = top.u; endmodule\n".to_owned(),
            vec!["2:48: `top.u` names an instance and cannot be used as a value".to_owned()],
            Err("top.u"),
            Err("u"),
        ),
        (
            "an instance array without an index",
            "module top; leaf u[1:0](); reg [3:0] y; initial y = u.x; endmodule\n".to_owned(),
            vec!["2:53: `u` is an array: a hierarchical name selects one element of it with an index (IEEE 1800 §23.6)".to_owned()],
            Err("u.x"),
            Err("u"),
        ),
        (
            "an element past an instance array",
            "module top; leaf u[1:0](); reg [3:0] y; initial y = u[2].x; endmodule\n".to_owned(),
            vec!["2:53: `u` has no element 2".to_owned()],
            Err("u['sd2].x"),
            Err("u"),
        ),
        (
            "an index that is no constant",
            "module top; leaf u[1:0](); reg [3:0] y; integer i; initial y = u[i].x; endmodule\n".to_owned(),
            vec!["2:66: `i` is a variable: a constant expression may only read parameters, localparams, specparams, genvars and the members of enums".to_owned()],
            Err("not constant"),
            Err("i"),
        ),
        (
            "an index of one instance",
            "module top; leaf u(); reg [3:0] y; initial y = u[0].x; endmodule\n".to_owned(),
            vec!["2:48: `u` is no array and takes no index".to_owned()],
            Err("u['sd0].x"),
            Err("u"),
        ),
        (
            "a variable that hides an instance",
            "module top; leaf u(); reg [3:0] y; initial begin : b reg u; y = u.x; end endmodule\n".to_owned(),
            vec!["2:67: `u` is a variable of type `logic` and has no member `x` (IEEE 1800 §23.7)".to_owned()],
            Err("x"),
            Err("Unsupported: Member call on object"),
        ),
        (
            "a parameter that is written",
            "module top; leaf u(); initial u.P = 1; endmodule\n".to_owned(),
            vec!["2:31: `P` is a parameter and cannot be written".to_owned()],
            Err("u.P"),
            Err("P"),
        ),
        (
            "a generate block without a name, from inside the module",
            "module top; reg [3:0] y; if (1) begin reg [3:0] q; end initial y = genblk1.q; endmodule\n".to_owned(),
            vec![format!("2:68: {EXTERNAL}")],
            Ok(()),
            Ok(()),
        ),
        (
            "a scope beside an enclosing one that declares no such name",
            concat!(
                "module none; endmodule\n",
                "module user; reg [3:0] y; initial y = s.x; endmodule\n",
                "module mid; none s(); user u(); endmodule\n",
                "module top; mid m(); leaf s(); endmodule\n",
            )
            .to_owned(),
            Vec::new(),
            Err("s.x"),
            Err("x"),
        ),
        (
            "a bound of a part-select",
            "module top; leaf u(); reg [3:0] y; initial y[u.P:0] = 1; endmodule\n".to_owned(),
            vec![format!("2:46: `u.P` {CONSTANT}")],
            Err("A hierarchical reference (`u.P') is not allowed in a constant expression"),
            Ok(()),
        ),
        (
            "a replication count",
            "module top; leaf u(); reg [3:0] y; initial y = {u.P{1'b1}}; endmodule\n".to_owned(),
            vec![format!("2:49: `u.P` {CONSTANT}")],
            Err("A hierarchical reference (`u.P') is not allowed in a constant expression"),
            Ok(()),
        ),
        (
            "the type of an object in a replication count",
            "module top; leaf u(); reg [3:0] y; initial y = {$bits(u.x){1'b1}}; endmodule\n".to_owned(),
            Vec::new(),
            Ok(()),
            Ok(()),
        ),
        (
            "a path from `$root`",
            "module top; leaf u(); reg [3:0] y; initial y = $root.top.u.x; endmodule\n".to_owned(),
            Vec::new(),
            Err("syntax error"),
            Ok(()),
        ),
        (
            "a path from `$root` as the target of each assignment and as the event of a trigger",
            concat!(
                "module top; reg [3:0] y; event e; leaf u();\n",
                "  assign $root.top.u.x = 1;\n",
                "  initial begin\n",
                "    $root.top.u.x <= 2; force $root.top.u.x = 3; release $root.top.u.x;\n",
                "    assign $root.top.u.x = 4; deassign $root.top.u.x; {$root.top.u.x, y} = 8;\n",
                "    $root.top.u.x[2] = 1; $root.top.u.x += 3; $root.top.u.x++; --$root.top.u.x;\n",
                "    -> $root.top.e; ->> $root.top.e;\n",
                "  end\n",
                "endmodule\n",
            )
            .to_owned(),
            Vec::new(),
            Err("syntax error"),
            Ok(()),
        ),
        (
            "a task called and a block disabled from `$root`",
            "module top; task b; endtask leaf u(); initial begin $root.top.b(); disable $root.top.b; end endmodule\n".to_owned(),
            vec![
                format!("2:53: a call of a function through a scope or a hierarchy, `$root.top.b` ({}) is not elaborated yet", Section::TasksFunctions.citation()),
                format!("2:68: a hierarchical reference in a disable ({}) is not elaborated yet", Section::Names.citation()),
            ],
            Err("syntax error"),
            Ok(()),
        ),
        (
            "a path from `$root` in the initialization of a `for` header",
            "module top; integer i; initial for ($root.top.i = 0; $root.top.i < 2; $root.top.i++) ; endmodule\n".to_owned(),
            Vec::new(),
            Err("syntax error"),
            Err("syntax error, unexpected $root, expecting ';'"),
        ),
        (
            "a path from `$root` as the target of a `defparam`",
            "module top; leaf u(); defparam $root.top.u.P = 3; endmodule\n".to_owned(),
            vec![format!(
                "2:32: a defparam target that starts at `$root` ({}) is not elaborated yet",
                Section::Parameters.citation()
            )],
            Err("syntax error"),
            Err("syntax error, unexpected $root"),
        ),
        (
            "the genvar of a block of a loop",
            "module top; genvar i; for (i = 0; i < 2; i = i + 1) begin : g end reg [3:0] y; initial y = g[1].i; endmodule\n".to_owned(),
            Vec::new(),
            Ok(()),
            Err("i"),
        ),
        (
            "a variable of a task of an instance",
            "module user; task t; reg r; r = 1; endtask initial t; endmodule\nmodule top; user u(); reg y; initial y = u.t.r; endmodule\n".to_owned(),
            Vec::new(),
            Ok(()),
            Err("Can't find definition of 'r' in dotted signal"),
        ),
        (
            "a variable of an automatic task, from outside",
            "module top; reg [3:0] y; task automatic t; reg r; r = 1; endtask initial begin t; y = t.r; end endmodule\n".to_owned(),
            vec![format!("2:89: {AUTOMATIC}")],
            Err("automatic"),
            Err("internal fault"),
        ),
        (
            "a variable of an automatic task, from inside it",
            "module top; task automatic t; reg r; t.r = 1; endtask initial t; endmodule\n".to_owned(),
            vec![format!("2:40: {AUTOMATIC}")],
            Err("automatic"),
            Ok(()),
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "hierarchical-names-apart");
    let mut failures = Vec::new();
    for (index, (name, program, reported, icarus, verilator)) in rows.iter().enumerate() {
        let program = format!("{leaf}{program}");
        let parsed = Language::SystemVerilog.parse(&program);
        assert!(parsed.is_ok(), "{name}: {}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let errors: Vec<String> = found
            .diagnostics
            .iter()
            .map(|diagnostic| {
                let position = diagnostic.loc.and_then(|loc| found.design.position(loc));
                let position = position.expect("a position").to_string();
                let place = position.strip_prefix("top.sv:").unwrap_or(&position);
                format!("{place}: {}", diagnostic.message)
            })
            .collect();
        assert_eq!(errors, *reported, "{name}: {}", found.render());
        let source = work.path().join(format!("case{index}.sv"));
        let model = work.path().join(format!("case{index}.vvp"));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            let expected = match *simulator {
                "iverilog" => icarus,
                _ => verilator,
            };
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            let as_recorded = match expected {
                Ok(()) => accepted,
                Err(message) => !accepted && printed.contains(message),
            };
            if !as_recorded {
                failures.push(format!(
                    "{simulator} {version} reads {name} otherwise than recorded: {printed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A hierarchical name that starts at `$root` is the target of an
/// assignment as one that starts with an identifier is (IEEE 1800-2017
/// A.9.3 `hierarchical_identifier` in the `variable_lvalue` of A.8.5): a
/// continuous assignment, a blocking and a nonblocking one, a `force`, a
/// procedural `assign`, a `release`, a `deassign` and the event of a
/// trigger. Verilator 5.054 writes the objects of the top-level instance
/// the path leads to, and elaboration resolves each name to the same
/// objects with the same values. Icarus Verilog 13.0 has no `$root` and
/// refuses the program with a syntax error.
#[test]
fn root_paths_are_targets_of_assignments_as_verilator_writes_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "root-targets");
    let program = concat!(
        "module leaf;\n",
        "  logic [3:0] a, b, c, d;\n",
        "  wire [3:0] n;\n",
        "  event e;\n",
        "endmodule\n",
        "module top;\n",
        "  wire [3:0] y;\n",
        "  leaf u();\n",
        "  assign $root.top.u.n = 1;\n",
        "  assign y = $root.top.u.n;\n",
        "  initial begin\n",
        "    $root.top.u.a = 1;\n",
        "    $root.top.u.b <= 2;\n",
        "    force $root.top.u.c = 3;\n",
        "    assign $root.top.u.d = 4;\n",
        "    #1 $display(\"root %0d %0d %0d %0d\", $root.top.u.a, $root.top.u.b, $root.top.u.c, $root.top.u.d);\n",
        "    release $root.top.u.c;\n",
        "    deassign $root.top.u.d;\n",
        "    -> $root.top.u.e;\n",
        "    #1 $display(\"root done\");\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let printed = displayed_values(&found);
    assert_eq!(printed, ["root 1 2 3 4", "root done"]);
    let source = work.path().join("top.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _path, version) in &references {
        let ran = if *simulator == "iverilog" {
            run_iverilog(&source, work.path(), 0)
        } else {
            run_verilator(&source, work.path(), 0)
        };
        if *simulator == "iverilog" {
            let Err(refused) = ran else {
                panic!("{simulator} {version} reads a program with `$root`")
            };
            assert!(
                refused.contains("syntax error"),
                "{simulator} {version}: {refused}"
            );
        } else {
            let ran = ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(lines(&ran), printed, "{simulator} {version}");
        }
    }
}

/// "It is not possible to have two nested loop generate constructs that use
/// the same genvar" (IEEE 1800-2017 §27.4): the index of a loop is an
/// implicit localparam inside each block of it. The nesting is a property of
/// the source, so elaboration refuses a loop around one of no iteration
/// before it runs, for a genvar declared before it and for one its header
/// declares, and makes no block of it. Verilator 5.054 refuses each program
/// at the loop around, and Icarus Verilog 13.0 accepts each: the loop around
/// runs no iteration, so it never reads the nested one. The disagreement is
/// recorded in `docs/elaboration-coverage.md`.
#[test]
fn a_nested_loop_over_one_genvar_in_a_loop_of_no_iteration_is_refused_as_verilator_refuses_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "nested-loop-no-iteration");
    let changed = "reads a loop nested in a loop of no iteration otherwise than \
                   docs/elaboration-coverage.md records; make the record again";
    for (index, (program, at)) in [
        (
            concat!(
                "module top;\n",
                "  genvar i;\n",
                "  for (i = 0; i < 0; i = i + 1) begin : g\n",
                "    for (i = 0; i < 2; i = i + 1) begin : h reg q; end\n",
                "  end\n",
                "endmodule\n",
            ),
            "4:10",
        ),
        (
            concat!(
                "module top;\n",
                "  for (genvar i = 0; i < 0; i = i + 1) begin : g\n",
                "    for (i = 0; i < 2; i = i + 1) begin : h reg q; end\n",
                "  end\n",
                "endmodule\n",
            ),
            "3:10",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let source = work.path().join(format!("case{index}.sv"));
        let model = work.path().join(format!("case{index}.vvp"));
        fs::write(&source, program).expect("the source");
        let parsed = Language::SystemVerilog.parse(program);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert_eq!(
            elaborated.render(),
            format!(
                "top.sv:{at}: error: `i` is the index of an enclosing loop generate construct: \
                 two nested loop generate constructs cannot use the same genvar (IEEE 1800 §27.4)\n"
            ),
            "iapyx {changed}"
        );
        assert!(
            elaborated.design.find("top.g[0]").is_none(),
            "iapyx {changed}"
        );
        for (simulator, _path, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            let as_recorded = if *simulator == "iverilog" {
                accepted
            } else {
                !accepted && printed.contains("For loop doesn't have genvar index, or is malformed")
            };
            assert!(as_recorded, "{simulator} {version} {changed}: {printed}");
        }
    }
}

/// What each argument of the `$printtimescale` calls of `design` names, by
/// its path: an instance, the scope of a block or of a task, or an object.
fn scope_paths(found: &Elaborated) -> Vec<String> {
    let design = &found.design;
    design
        .exprs()
        .iter()
        .filter_map(|expression| {
            let ExprKind::Call {
                callee: Callee::System(name),
                args,
            } = &expression.kind
            else {
                return None;
            };
            assert_eq!(name, "printtimescale");
            let [argument] = &args[..] else {
                panic!("`$printtimescale` takes one argument");
            };
            Some(match &design.expr(*argument).kind {
                ExprKind::Scope(Found::Instance(instance)) => design.instance_path(*instance),
                ExprKind::Scope(Found::Scope(scope)) => design.scope_path(*scope),
                ExprKind::Scope(_) => panic!("an object is held as a scope"),
                ExprKind::Ref(object) => design.object_path(*object),
                kind => panic!("{kind:?} names nothing"),
            })
        })
        .collect()
}

/// A design whose `$printtimescale` calls name an instance by its name and
/// through a hierarchy, a named block, a task, a generate block and an
/// object, as the system tasks that take a module read them (IEEE
/// 1364-2005 §17.3.1; IEEE 1800 §20.4.1, §23.6).
const PRINTED_TIMESCALES: &str = concat!(
    "module leaf; reg [3:0] q; initial q = 1; endmodule\n",
    "module mid; reg m; initial m = 1; leaf u0(); endmodule\n",
    "module top; reg t; initial t = 1; mid a(); mid b();\n",
    "  generate if (1) begin : h leaf u(); end endgenerate\n",
    "  task tk; begin end endtask\n",
    "  initial begin : blk\n",
    "    reg bv;\n",
    "    $printtimescale(top);\n",
    "    $printtimescale(a);\n",
    "    $printtimescale(top.a);\n",
    "    $printtimescale(b.u0);\n",
    "    $printtimescale(blk);\n",
    "    $printtimescale(top.blk);\n",
    "    $printtimescale(tk);\n",
    "    $printtimescale(h);\n",
    "    $printtimescale(h.u);\n",
    "    $printtimescale(top.h.u);\n",
    "    $printtimescale(t);\n",
    "    $printtimescale(top.a.m);\n",
    "    $printtimescale(top.b.u0.q);\n",
    "  end\n",
    "endmodule\n",
);

/// The scope an argument of a system task names is the one Icarus Verilog
/// names for it: `$printtimescale` prints the path of the module instance,
/// the block, the task or the object its argument names, and elaboration
/// holds the scope of the same path (IEEE 1364-2005 §17.3.1, §12.5; IEEE
/// 1800 §20.4.1, §23.6). Verilator 5.054 reads the call without looking at
/// its argument, so the program is one it accepts.
#[test]
fn scopes_as_arguments_of_system_tasks_name_what_icarus_verilog_names() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "scope-arguments");
    for (index, language) in [Language::Verilog2005, Language::SystemVerilog]
        .into_iter()
        .enumerate()
    {
        let parsed = language.parse(PRINTED_TIMESCALES);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert!(found.design.is_complete());
        let held = scope_paths(&found);
        assert_eq!(held.len(), 13, "{held:?}");
        let source = work.path().join(format!("top{index}.v"));
        fs::write(&source, PRINTED_TIMESCALES).expect("the source");
        for (simulator, _, version) in &references {
            let (icarus, verilator) = match language {
                Language::Verilog2005 => ("-g2005", "1364-2005"),
                Language::SystemVerilog => ("-g2012", "1800-2017"),
            };
            let ran = if *simulator == "iverilog" {
                run_iverilog_as(icarus, &source, work.path(), index)
            } else {
                run_verilator_as(Some(verilator), &source, work.path(), index)
            };
            let ran = ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            if *simulator != "iverilog" {
                continue;
            }
            let printed: Vec<String> = ran
                .lines()
                .filter_map(|line| {
                    line.split_once("Time scale of (")
                        .and_then(|(_, rest)| rest.split_once(") is"))
                        .map(|(path, _)| path.to_owned())
                })
                .collect();
            assert_eq!(printed, held, "{simulator} {version}");
        }
    }
}

/// A scope is read where the syntax of a system task gives it a module, and
/// is no value where a system task reads an expression (IEEE 1364-2005
/// §17.1.1.2, §17.3.1; IEEE 1800 §20.4.1, §21.7.1.2, §21.7.3.1, §32.9,
/// §23.6, A.2.2.2): what elaboration reports for each program, and what each
/// reference does with it, pinned. The rows are the disagreements
/// `docs/elaboration-coverage.md` records.
#[test]
fn a_scope_is_read_where_a_system_task_takes_one_and_refused_where_one_reads_an_expression() {
    const VALUE: &str = "names an instance and cannot be used as a value";
    const BIND: &str = "Unable to bind";
    const VARIABLE: &str = "expected a variable";
    let modules = concat!(
        "module leaf; reg [3:0] q; endmodule\n",
        "module mid; reg m; leaf u0(); leaf u1 [1:0](); endmodule\n",
    );
    // A program: what it shows, the item of its one statement, the report
    // elaboration makes for it, the text the report points at, and what
    // each reference does with it.
    type Row<'a> = (
        &'a str,
        &'a str,
        Option<(&'a str, String)>,
        Result<(), &'static str>,
        Result<(), &'static str>,
    );
    let rows: Vec<Row<'_>> = vec![
        (
            "an instance given to `$display`",
            "$display(a);",
            Some(("a", format!("`a` {VALUE}"))),
            Ok(()),
            Err(VARIABLE),
        ),
        (
            "an instance given to `$monitor`",
            "$monitor(a);",
            Some(("a", format!("`a` {VALUE}"))),
            Ok(()),
            Err(VARIABLE),
        ),
        (
            "an instance `$deposit` is to write",
            "$deposit(a, 1);",
            Some(("a", format!("`a` {VALUE}"))),
            Ok(()),
            Err(VARIABLE),
        ),
        (
            "an instance as the levels of `$dumpvars`",
            "$dumpvars(a);",
            Some(("a", format!("`a` {VALUE}"))),
            Ok(()),
            Err(VARIABLE),
        ),
        (
            "the name of a module definition, which is no scope",
            "$dumpvars(0, mid);",
            Some(("mid", "nothing declares `mid`".to_owned())),
            Err(BIND),
            Ok(()),
        ),
        (
            "a name nothing declares",
            "$dumpvars(0, missing);",
            Some(("missing", "nothing declares `missing`".to_owned())),
            Err(BIND),
            Ok(()),
        ),
        (
            "an instance array without an index",
            "$dumpvars(0, a.u1);",
            Some((
                "u1",
                "`u1` is an array: a hierarchical name selects one element of it with an index \
                 (IEEE 1800 §23.6)"
                    .to_owned(),
            )),
            Err(BIND),
            Ok(()),
        ),
        (
            "an index of one instance",
            "$dumpvars(0, a.u0[0]);",
            Some(("u0", "`u0` is no array and takes no index".to_owned())),
            Err(BIND),
            Ok(()),
        ),
        (
            "an element past an instance array",
            "$dumpvars(0, a.u1[2]);",
            Some(("u1", "`u1` has no element 2".to_owned())),
            Err(BIND),
            Ok(()),
        ),
        (
            "an index that is no constant",
            "$dumpvars(0, a.u1[i]);",
            Some((
                "i",
                "`i` is a variable: a constant expression may only read parameters, localparams, \
                 specparams, genvars and the members of enums"
                    .to_owned(),
            )),
            Err("Scope index expression is not constant: i"),
            Ok(()),
        ),
        (
            "an element of an instance array",
            "$dumpvars(0, a.u1[1]);",
            None,
            Err("Assertion"),
            Ok(()),
        ),
        (
            "the scope list of `$dumpports`",
            "$dumpports(a, \"p.dump\");",
            None,
            Ok(()),
            Ok(()),
        ),
        (
            "the module instance of `$sdf_annotate`",
            "$sdf_annotate(\"a.sdf\", a);",
            None,
            Ok(()),
            Ok(()),
        ),
        (
            "a path from `$root`",
            "$dumpvars(0, $root.top);",
            None,
            Err("syntax error"),
            Ok(()),
        ),
        (
            "the name of a module definition, which is no scope, given to `$printtimescale`",
            "$printtimescale(mid);",
            Some(("mid", "nothing declares `mid`".to_owned())),
            Err(BIND),
            Ok(()),
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "scope-arguments-apart");
    let mut failures = Vec::new();
    const STATEMENT: &str = "module top; mid a(); integer i; initial begin ";
    let line = format!("{modules}{STATEMENT}");
    for (index, (name, item, report, icarus, verilator)) in rows.iter().enumerate() {
        let program = format!("{line}{item} end endmodule\n");
        let parsed = Language::SystemVerilog.parse(&program);
        assert!(parsed.is_ok(), "{name}: {}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let errors: Vec<String> = found
            .diagnostics
            .iter()
            .map(|diagnostic| {
                let position = diagnostic.loc.and_then(|loc| found.design.position(loc));
                let position = position.expect("a position").to_string();
                let place = position.strip_prefix("top.sv:").unwrap_or(&position);
                format!("{place}: {}", diagnostic.message)
            })
            .collect();
        // The column of `at`, a name among the arguments of the call, in the
        // third line of the program, where the item stands after `STATEMENT`.
        let reported = report.as_ref().map_or_else(Vec::new, |(at, message)| {
            let arguments = item.find('(').expect("a call") + 1;
            let column = STATEMENT.len()
                + arguments
                + item[arguments..]
                    .find(at)
                    .expect("`at` is an argument of the item")
                + 1;
            vec![format!("3:{column}: {message}")]
        });
        assert_eq!(errors, reported, "{name}: {}", found.render());
        assert!(found.design.is_complete(), "{name}");
        let source = work.path().join(format!("case{index}.sv"));
        let model = work.path().join(format!("case{index}.vvp"));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            let expected = match *simulator {
                "iverilog" => icarus,
                _ => verilator,
            };
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            let as_recorded = match expected {
                Ok(()) => accepted,
                Err(message) => !accepted && printed.contains(message),
            };
            if !as_recorded {
                failures.push(format!(
                    "{simulator} {version} reads {name} otherwise than recorded: {printed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
