//! The primitives the tests of `iapyx::udp` evaluate: original fixtures,
//! one of each kind the clause gives, as the references read them too.
#![allow(dead_code)]

use iapyx::design::Udp;
use iapyx::elab::{elaborate, Elaborated, SourceFile};
use iapyx_syntax::parse;
use iapyx_value::Bit;

/// The value a table reads: `z` as `x`.
#[must_use]
pub fn read(bit: Bit) -> Bit {
    if bit == Bit::Z {
        Bit::X
    } else {
        bit
    }
}

/// A combinational multiplexer: `sel` at 0 gives `a`, at 1 gives `b`, and
/// at `x` gives `a` where `a` and `b` agree (IEEE 1364-2005 §8.2).
pub const MUX: &str = "primitive mux (out, a, b, sel);\n  output out;\n  input a, b, sel;\n  table\n    0 ? 0 : 0 ;\n    1 ? 0 : 1 ;\n    ? 0 1 : 0 ;\n    ? 1 1 : 1 ;\n    0 0 x : 0 ;\n    1 1 x : 1 ;\n  endtable\nendprimitive\n";

/// A level-sensitive latch, open while `en` is 1 and holding the value
/// `en` leaves when it goes to `x` (IEEE 1364-2005 §8.3). No `initial`
/// statement: the output starts from `x`.
pub const LATCH: &str = "primitive latch (q, d, en);\n  output q; reg q;\n  input d, en;\n  table\n    0 1 : ? : 0 ;\n    1 1 : ? : 1 ;\n    ? 0 : ? : - ;\n    0 x : 0 : 0 ;\n    1 x : 1 : 1 ;\n  endtable\nendprimitive\n";

/// A flip-flop with an asynchronous reset: `rst` at 1 holds the output at
/// 0 over a clock edge, the rows with an edge on the clock capture `d`, and
/// the output holds on every other change while the clock is known (IEEE
/// 1364-2005 §8.4). No two rows of one kind that give different outputs
/// match the same event. The output starts from 1.
pub const DFF: &str = "primitive dff (q, clk, d, rst);\n  output q; reg q;\n  input clk, d, rst;\n  initial q = 1'b1;\n  table\n    (01) 0 ? : ? : 0 ;\n    (01) 1 ? : ? : 1 ;\n    (01) x 0 : ? : - ;\n    b * 0 : ? : - ;\n    (0x) ? 0 : ? : - ;\n    (?0) ? 0 : ? : - ;\n    (x1) ? 0 : ? : - ;\n    (1?) ? 0 : ? : - ;\n    b ? (?0) : ? : - ;\n    ? ? 1 : ? : 0 ;\n  endtable\nendprimitive\n";

/// A flip-flop whose third input is the notifier of a timing check: a
/// change of the notifier drives the output to `x` with no clock edge,
/// and the clock is the second input (IEEE 1364-2005 §8.4; §15.5). The
/// output starts from 0.
pub const NOTIFIER: &str = "primitive dff_n (q, d, clk, notifier);\n  output q; reg q;\n  input d, clk, notifier;\n  initial q = 1'b0;\n  table\n    0 (01) ? : ? : 0 ;\n    1 (01) ? : ? : 1 ;\n    x (01) ? : ? : - ;\n    * b ? : ? : - ;\n    ? (?0) ? : ? : - ;\n    ? (x1) ? : ? : - ;\n    ? (1?) ? : ? : - ;\n    ? (0x) ? : ? : - ;\n    ? ? * : ? : x ;\n  endtable\nendprimitive\n";

/// The primitive `dominant`: a flip-flop whose clock rising to 1 matches
/// an edge-sensitive row that gives 1 whatever `d` is and, with `d` at 1,
/// a level-sensitive row that gives 0: the level-sensitive row decides
/// (IEEE 1364-2005 §8.7, §8.8). With
/// `reversed`, the two rows are written in the other order.
#[must_use]
pub fn priority(reversed: bool) -> String {
    let edge = "    (01) ? : ? : 1 ;\n";
    let level = "    1 1 : ? : 0 ;\n";
    let rows = if reversed {
        format!("{edge}{level}")
    } else {
        format!("{level}{edge}")
    };
    format!("primitive dominant (q, c, d);\n  output q; reg q;\n  input c, d;\n  initial q = 1'b0;\n  table\n{rows}    0 ? : ? : - ;\n  endtable\nendprimitive\n")
}

/// A flip-flop with edge-sensitive rows alone, after the example of IEEE
/// 1364-2005 §8.4: a change of `d` while the clock stands matches no
/// row, and the output goes to `x`.
pub const EDGES_ONLY: &str = "primitive edges (q, clk, d);\n  output q; reg q;\n  input clk, d;\n  table\n    (01) 0 : ? : 0 ;\n    (01) 1 : ? : 1 ;\n    (01) x : ? : - ;\n    (0x) ? : ? : - ;\n    (?0) ? : ? : - ;\n    (x1) ? : ? : - ;\n    (1?) ? : ? : - ;\n  endtable\nendprimitive\n";

/// Elaborates `text`, read as Verilog-2005 from one file, into a design
/// with no diagnostic, and gives the first primitive it holds.
#[must_use]
pub fn primitive(text: &str) -> Udp {
    let found = elaborated(text);
    let udp = found.design.udps().first().expect("a primitive").clone();
    assert_eq!(found.design.udps().len(), 1, "one primitive in {text}");
    udp
}

/// Elaborates `text`, read as Verilog-2005 from one file, with no
/// diagnostic.
#[must_use]
pub fn elaborated(text: &str) -> Elaborated {
    let text = format!("{text}module top; endmodule\n");
    let unit = iapyx::design::SourceUnit::file("top.v", std::sync::Arc::from(text.as_str()));
    let found = elaborate(vec![SourceFile::with_source(parse(&text), unit)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    found
}
