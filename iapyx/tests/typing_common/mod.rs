//! The fixtures of the typing tests: a scope built from the declarations of
//! one module, and readers for an expression's type and value.
#![allow(dead_code)]

use iapyx::typing::{DataType, Diagnostics, Evaluator, MapScope, Sign, Value};
use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::{Language, SyntaxKind, SyntaxNode};

/// A module body and the scope its top-level declarations make.
pub struct Fixture {
    pub scope: MapScope,
    pub language: Language,
}

/// The scope of the Verilog-2005 declarations `decls` make, in a module's
/// body: parameters keep their values, a variable or net with an initial
/// value is bound with no value (a constant expression may not read it), and
/// a function, a typedef or an enum is registered under its name.
pub fn scope_of(decls: &str) -> MapScope {
    fixture(decls, Language::Verilog2005).scope
}

/// [`scope_of`] for declarations read as IEEE 1800.
pub fn scope_of_sv(decls: &str) -> MapScope {
    fixture(decls, Language::SystemVerilog).scope
}

fn fixture(decls: &str, language: Language) -> Fixture {
    let parse = language.parse(&format!("module m;\n{decls}\nendmodule\n"));
    assert!(
        parse.is_ok(),
        "the declarations do not parse:\n{}",
        parse.render("fixture.v")
    );
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(
        !diagnostics.has_errors(),
        "the declarations do not elaborate:\n{}",
        diagnostics.render("fixture.v", parse.source(), parse.line_index())
    );
    Fixture { scope, language }
}

/// The type `Evaluator::type_of_declaration` gives the declaration `text`,
/// a declaration without its `;`, read in `language` over `scope`.
pub fn declared_in(scope: &MapScope, language: Language, text: &str) -> DataType {
    let item = declaration(language, text);
    with_scope(scope, &mut Diagnostics::new(), |evaluator| {
        evaluator.type_of_declaration(&item)
    })
}

pub(super) fn module_items(parse: &iapyx_syntax::Parse) -> Vec<ast::Item> {
    let module = ast::ModuleDecl::cast(
        parse
            .syntax()
            .child_node(SyntaxKind::MODULE_DECL)
            .expect("a module"),
    )
    .expect("a module declaration");
    // The items of the body and its timeunit declarations, in source order.
    module
        .syntax()
        .children()
        .filter_map(|node| match node.kind() {
            SyntaxKind::MODULE_ITEM => Some(ast::Item::from_node(node)),
            SyntaxKind::TIMEUNIT_DECL => ast::TimeunitDecl::cast(node).map(ast::Item::Timeunit),
            _ => None,
        })
        .collect()
}

fn value_expression(language: Language, text: &str, wrap: impl Fn(&str) -> String) -> SyntaxNode {
    let parse = language.parse(&wrap(text));
    assert!(
        parse.is_ok(),
        "`{text}` does not parse:\n{}",
        parse.render("expr.v")
    );
    let item = parse
        .syntax()
        .descendant(SyntaxKind::DECL_ITEM)
        .unwrap_or_else(|| panic!("`{text}` declares no value"));
    let expr = ast::DeclItem::cast(item)
        .and_then(|declared| declared.value())
        .unwrap_or_else(|| panic!("`{text}` has no value expression"));
    expr
}

/// The `EXPR` node of `text` written as the initial value of a net.
pub fn expr_in(language: Language, text: &str) -> SyntaxNode {
    value_expression(language, text, |text| {
        format!("module m;\nwire w = {text};\nendmodule\n")
    })
}

/// The `EXPR` node of `text`, read as Verilog-2005.
pub fn expr(text: &str) -> SyntaxNode {
    expr_in(Language::Verilog2005, text)
}

/// The `EXPR` node of `text`, read as IEEE 1800.
pub fn expr_sv(text: &str) -> SyntaxNode {
    expr_in(Language::SystemVerilog, text)
}

fn declaration(language: Language, text: &str) -> ast::Item {
    let parse = language.parse(&format!("module m;\n{text};\nendmodule\n"));
    assert!(
        parse.is_ok(),
        "`{text}` does not parse:\n{}",
        parse.render("decl.v")
    );
    module_items(&parse).into_iter().next().expect("an item")
}

/// Runs `body` with an evaluator over `scope`.
pub fn with_scope<T>(
    scope: &MapScope,
    diagnostics: &mut Diagnostics,
    body: impl FnOnce(&mut Evaluator<'_>) -> T,
) -> T {
    let mut evaluator = Evaluator::new(scope, diagnostics);
    body(&mut evaluator)
}

/// The self-determined type of `text`: its bit length and signedness.
pub fn typed(scope: &MapScope, text: &str) -> DataType {
    let node = expr(text);
    with_scope(scope, &mut Diagnostics::new(), |evaluator| {
        evaluator.type_of(&node)
    })
}

/// The self-determined type of `text` read as IEEE 1800.
pub fn typed_sv(scope: &MapScope, text: &str) -> DataType {
    let node = expr_sv(text);
    with_scope(scope, &mut Diagnostics::new(), |evaluator| {
        evaluator.type_of(&node)
    })
}

/// The self-determined type of `text`, with the diagnostics it reports.
pub fn typed_diags(scope: &MapScope, text: &str, diagnostics: &mut Diagnostics) -> DataType {
    let node = expr(text);
    with_scope(scope, diagnostics, |evaluator| evaluator.type_of(&node))
}

fn evaluate(scope: &MapScope, node: &SyntaxNode, target: Option<&DataType>, what: &str) -> Value {
    let value = with_scope(scope, &mut Diagnostics::new(), |evaluator| {
        evaluator.evaluate(node, target)
    });
    value.unwrap_or_else(|| panic!("`{what}` does not evaluate to a constant"))
}

/// The value of the constant expression `text`, evaluated on its own.
pub fn eval(scope: &MapScope, text: &str) -> Value {
    evaluate(scope, &expr(text), None, text)
}

/// The value of the constant expression `text` read as IEEE 1800.
pub fn eval_sv(scope: &MapScope, text: &str) -> Value {
    evaluate(scope, &expr_sv(text), None, text)
}

/// The value of `text` read as IEEE 1800, if it has one, with the
/// diagnostics the evaluation reports.
pub fn eval_sv_diags(scope: &MapScope, text: &str, diagnostics: &mut Diagnostics) -> Option<Value> {
    let node = expr_sv(text);
    with_scope(scope, diagnostics, |evaluator| {
        evaluator.evaluate(&node, None)
    })
}

fn eval_in_language(language: Language, scope: &MapScope, text: &str, target: &str) -> Value {
    let node = value_expression(language, text, |text| {
        format!("module m;\n{target} = {text};\nendmodule\n")
    });
    let item = declaration(language, target);
    let mut diagnostics = Diagnostics::new();
    let ty = with_scope(scope, &mut diagnostics, |evaluator| {
        evaluator.type_of_declaration(&item)
    });
    let value = with_scope(scope, &mut diagnostics, |evaluator| {
        evaluator.evaluate(&node, Some(&ty))
    });
    assert!(
        !diagnostics.has_errors(),
        "`{text}` for `{target}`: {}",
        diagnostics.messages().join("; ")
    );
    value.unwrap_or_else(|| panic!("`{text}` does not evaluate to a constant"))
}

/// The value of `text` assigned to a target declared `target`, a
/// declaration without its `;`, as in `reg [15:0] u`.
pub fn eval_in(scope: &MapScope, text: &str, target: &str) -> Value {
    eval_in_language(Language::Verilog2005, scope, text, target)
}

/// The value of `text` evaluated in a context of `width` bits and `sign`.
pub fn value_of(scope: &MapScope, text: &str, width: u32, sign: Sign) -> String {
    evaluate(
        scope,
        &expr(text),
        Some(&DataType::vector(width, sign)),
        text,
    )
    .to_string()
}

/// The value as `%b` prints it: `width'b` and its bits.
pub fn bin(value: &Value) -> String {
    value.to_string()
}

/// The value as `%h` prints it inside its width: `width'h` and its digits.
pub fn hex(value: &Value) -> String {
    let Value::Int(bits, _) = value else {
        return value.to_string();
    };
    let text = bits.to_string();
    let pad = match text.len() % 4 {
        0 => 0,
        rest => 4 - rest,
    };
    let padded = format!("{}{text}", "0".repeat(pad));
    let digits: String = padded
        .as_bytes()
        .chunks(4)
        .map(|nibble| {
            let nibble = std::str::from_utf8(nibble).expect("ascii digits");
            match u8::from_str_radix(nibble, 2) {
                Ok(digit) => format!("{digit:x}"),
                Err(_) => {
                    let first = nibble.chars().next().expect("four digits");
                    if nibble.chars().all(|c| c == first) {
                        first.to_string()
                    } else {
                        "x".to_string()
                    }
                }
            }
        })
        .collect();
    format!("{}'h{digits}", bits.width())
}

/// The value as `%0d` prints it: an integral value by its own sign.
pub fn dec(value: &Value) -> String {
    match value {
        Value::Int(_, _) => match value.to_i128() {
            Some(number) => number.to_string(),
            None => "x".to_string(),
        },
        Value::Real(number) => format!("{number}"),
        Value::Str(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        Value::Array(_) | Value::Struct(_) | Value::Assoc(_) => value.to_string(),
    }
}

/// The value of `text` assigned to a target declared `target` (without its
/// `;`), read as IEEE 1800.
pub fn eval_in_sv(scope: &MapScope, text: &str, target: &str) -> Value {
    eval_in_language(Language::SystemVerilog, scope, text, target)
}

/// The `EXPR` node of `text` read as IEEE 1800, with every diagnostic it
/// reports: the type it has when it is not an error, and the messages.
pub fn typed_sv_diags(scope: &MapScope, text: &str, diagnostics: &mut Diagnostics) -> DataType {
    let node = expr_sv(text);
    with_scope(scope, diagnostics, |evaluator| evaluator.type_of(&node))
}

/// The source of a fixture in IEEE 1800 with its tree, to find a line.
pub fn sv_position(decls: &str, needle: &str) -> iapyx_syntax::Span {
    let parse = Language::SystemVerilog.parse(&format!("module m;\n{decls}\nendmodule\n"));
    assert!(parse.is_ok(), "{}", parse.render("fixture.sv"));
    let offset = parse
        .source()
        .find(needle)
        .unwrap_or_else(|| panic!("{needle} is not in the fixture"));
    parse
        .line_index()
        .span(parse.source(), iapyx_syntax::TextSize::of(offset))
}

/// The functions whose bodies write a pop of a queue as an operand of a
/// larger expression. `fold` folds what a queue holds into one number, its
/// size first: 41234 is four elements 1, 2, 3 and 4.
pub const POP_OPERANDS: &str = r#"typedef struct { int q[$]; int z; } holder_t;
        function automatic int fold(input int q[$]);
          int n = 0;
          foreach (q[i]) n = n * 10 + q[i];
          return q.size() * 10000 + n;
        endfunction
        function automatic int twice(input int v);
          return 2 * v;
        endfunction
        function automatic int first_of(input int q[$]);
          return q.pop_front() * 10 + q.size();
        endfunction
        function automatic int sum();
          int q[$] = '{3, 7};
          int x = q.pop_front() + 1;
          return x * 100000 + fold(q);
        endfunction
        function automatic int product();
          int q[$] = '{3, 7};
          int x = 2 * q.pop_back();
          return x * 100000 + fold(q);
        endfunction
        function automatic int return_sum();
          int q[$] = '{3, 7};
          return q.pop_back() + q.pop_front();
        endfunction
        function automatic int both_ends();
          int q[$] = '{3, 7, 9};
          int x = q.pop_back() + q.pop_back();
          return x * 100000 + fold(q);
        endfunction
        function automatic int with_size();
          int q[$] = '{3, 7, 9};
          int x = 100 * q.pop_back() + q.size();
          return x * 1000 + fold(q);
        endfunction
        function automatic int then_element();
          int q[$] = '{3, 7, 9};
          int x = q.pop_front() * 10 + q[0];
          return x * 100000 + fold(q);
        endfunction
        function automatic int compared();
          int q[$] = '{3, 7};
          return 10 * (q.pop_back() == 7) + (q.pop_front() == 3);
        endfunction
        function automatic int empty();
          int q[$];
          return q.pop_back() + 5 * q.pop_front();
        endfunction
        function automatic int empty_four_state();
          logic [7:0] q[$];
          logic [7:0] x = q.pop_back() + 8'd1;
          return $isunknown(x);
        endfunction
        function automatic int narrowed();
          byte q[$];
          int x;
          q.push_back(300); q.push_back(-1);
          x = q.pop_back() + q.pop_front();
          return x;
        endfunction
        function automatic int condition();
          int q[$] = '{0, 5};
          int n = 0;
          while (q.size() > 0) begin if (q.pop_front() + 1) n++; end
          return n;
        endfunction
        function automatic int taken_branch();
          int q[$] = '{3, 7, 9};
          int x = q.size() > 2 ? q.pop_back() : 0;
          return x * 100000 + fold(q);
        endfunction
        function automatic int untaken_branch();
          int q[$] = '{3, 7, 9};
          int x = q.size() > 5 ? q.pop_back() : 0;
          return x * 100000 + fold(q);
        endfunction
        function automatic int as_argument();
          int q[$] = '{3, 7, 9};
          int x = twice(q.pop_back());
          return x * 100000 + fold(q);
        endfunction
        function automatic int through_argument();
          int q[$] = '{3, 7};
          int r = first_of(q);
          return r * 100 + q.size();
        endfunction
        function automatic int as_index();
          int d[] = '{5, 6};
          int q[$] = '{1, 0};
          int x = d[q.pop_front()];
          return x * 10 + d[q.pop_back()];
        endfunction
        function automatic int in_loop();
          int q[$] = '{1, 2, 3, 4};
          int s = 0;
          while (q.size() > 0) s = s * 10 + q.pop_front();
          return s;
        endfunction
        function automatic int member();
          holder_t s;
          int x;
          s.q.push_back(3); s.q.push_back(7);
          x = s.q.pop_back() + 1;
          return x * 100000 + fold(s.q);
        endfunction
        function automatic int element();
          int a[2][$];
          int x;
          a[0].push_back(3); a[0].push_back(7); a[1].push_back(9);
          x = a[0].pop_front() * 10 + a[1].pop_back();
          return x * 1000 + a[0].size() * 100 + a[0][0] * 10 + a[1].size();
        endfunction
        function automatic int queue_of_queues();
          int q[$] = '{3, 7};
          int qq[$][$];
          int x;
          qq.push_back(q);
          x = qq[0].pop_back() * 10 + q.size();
          return x * 100 + qq[0].size() * 10 + qq[0][0];
        endfunction
        function automatic int string_element();
          string q[$] = '{"bc"};
          string s = {"x", q.pop_back()};
          return s.len() * 10 + q.size();
        endfunction
        function automatic int bits_operand();
          byte q[$];
          q.push_back(3); q.push_back(7);
          return {q.pop_back(), q.pop_front()};
        endfunction
        function automatic int into_stale_slot();
          int q[$] = '{1, 2, 3};
          q[2] = q.pop_back() + 1;
          return fold(q);
        endfunction
        function automatic int into_stale_compound();
          int q[$] = '{1, 2, 3};
          q[2] += q.pop_back() + 1;
          return fold(q);
        endfunction
        function automatic int or_skips_the_pop();
          int q[$] = '{3, 7};
          int x = 1 || q.pop_back();
          return 10 * x + q.size();
        endfunction
        function automatic int and_skips_the_pop();
          int q[$] = '{3, 7};
          int x = 0 && q.pop_back();
          return 10 * x + q.size();
        endfunction
        function automatic int or_reads_the_pop();
          int q[$] = '{3, 7};
          int x = 0 || q.pop_back();
          return 10 * x + q.size();
        endfunction
        function automatic int and_reads_the_pop();
          int q[$] = '{3, 7};
          int x = 1 && q.pop_back();
          return 10 * x + q.size();
        endfunction
        function automatic int index_of_the_same_queue();
          int q[$] = '{1, 3, 7};
          int x = q[q.pop_front()];
          return x * 10 + q.size();
        endfunction
        function automatic int index_of_member_queue();
          holder_t s;
          int x;
          s.q = '{1, 3, 7};
          x = s.q[s.q.pop_front()];
          return x * 10 + s.q.size();
        endfunction
        function automatic int index_of_inner_queue();
          int a[2][$];
          int x;
          a[0] = '{1, 3, 7};
          x = a[0][a[0].pop_front()];
          return x * 10 + a[0].size();
        endfunction
        function automatic int pop_in_both_indices();
          int a[2][$];
          int rows[$] = '{0, 1};
          int x;
          a[0] = '{1, 3, 7};
          x = a[rows.pop_front()][a[0].pop_front()];
          return 100 * rows.size() + 10 * x + a[0].size();
        endfunction
        function automatic int first_element(input int q[$]);
          return q[0];
        endfunction
        function automatic int last_inner_queue();
          int q[$][$] = '{'{0, 4}, '{1, 7}};
          int x = q[$][first_element(q.pop_front())];
          return 10 * x + q.size();
        endfunction
        function automatic int slice_after_pop();
          int q[$] = '{1, 3, 7};
          int r[$] = q[q.pop_front():$];
          return 100 * r.size() + 10 * r[0] + q.size();
        endfunction
        function automatic int const_queue_in_a_query();
          const string q[$] = '{"abc"};
          int n = $bits(q.pop_front());
          return n * 10 + q.size();
        endfunction
        function automatic int compound_destination();
          int q[$] = '{1, 2, 3};
          int s = 10;
          s += q.pop_back() * 2;
          return s * 100000 + fold(q);
        endfunction"#;

/// Functions that exercise wildcard key identity and side effects in an `exists` key.
pub const ASSOCIATIVE_KEYS: &str = r#"function automatic int wildcard_key(input bit reverse_order);
  int a[*];
  if (reverse_order) begin a[-1] = 2; a[8'hff] = 1; end
  else begin a[8'hff] = 1; a[-1] = 2; end
  if (a[8'shff] != 1) return -1;
  a[8'shff] = 3;
  if (a.num() != 2 || a[8'hff] != 3 || a[-1] != 2) return -2;
  a.delete(8'shff);
  return a.num() == 1 && !a.exists(8'shff) && !a.exists(8'hff)
         && a.exists(-1) && a[-1] == 2;
endfunction

function automatic int inline_key();
  int a[int][$]; int found;
  found = a.exists(a[0].pop_back());
  return 10*found + a.num();
endfunction

function automatic int temporary_key();
  int a[int][$]; int key; int found;
  key = a[0].pop_back(); found = a.exists(key);
  return 10*found + a.num();
endfunction
"#;
