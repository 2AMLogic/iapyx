/// A type query reaches a second function through a body, an omitted
/// argument's default, or a call from a nested generate block (§23.9).
pub fn cases() -> [(&'static str, String); 3] {
    const BODY: &str = "function automatic [6:0] f(); return inner(); endfunction";
    const DEFAULT: &str =
        "function automatic [6:0] f(input int a = inner()); return a; endfunction";
    const QUERY: &str = r#"logic [$bits(f())-1:0] w;
    initial begin w = f(); $display("w=%0d b=%0d", w, $bits(w)); end"#;
    [
        ("top.g.w", format!("{BODY}\n    {QUERY}")),
        ("top.g.w", format!("{DEFAULT}\n    {QUERY}")),
        (
            "top.g.h.w",
            format!("if (1) begin : h\n    {BODY}\n    {QUERY}\n    end"),
        ),
    ]
    .map(|(variable, items)| {
        let program = format!(
            "module top;
  if (1) begin : g
    localparam int W = 7;
    function automatic [W-1:0] inner(input int a = W); return a + W; endfunction
    {items}
  end
endmodule"
        );
        (variable, program)
    })
}
