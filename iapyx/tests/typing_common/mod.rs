//! The fixtures of the typing tests: a scope built from the declarations of
//! one module, alone or with what building it reports, and readers for an
//! expression's type and value.
#![allow(dead_code)]

use iapyx::typing::{DataType, Diagnostics, Evaluator, MapScope, Sign, Value};
use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::{Language, SyntaxKind, SyntaxNode};

/// The scope of the Verilog-2005 declarations `decls` make, in a module's
/// body: parameters keep their values, a variable or net with an initial
/// value is bound with no value (a constant expression may not read it), and
/// a function, a typedef or an enum is registered under its name.
pub fn scope_of(decls: &str) -> MapScope {
    fixture_with_header("", "", decls, Language::Verilog2005)
}

/// [`scope_of`] for declarations read as IEEE 1800.
pub fn scope_of_sv(decls: &str) -> MapScope {
    fixture_with_header("", "", decls, Language::SystemVerilog)
}

/// [`scope_of`] for a module whose header lists `ports` (IEEE 1364-2005
/// §12.3.3): the ports are declared in the scope before the items of the body.
pub fn scope_of_ports(ports: &str, decls: &str) -> MapScope {
    fixture_with_header("", ports, decls, Language::Verilog2005)
}

/// [`scope_of_sv`] for a module whose header lists `ports` (IEEE 1800-2017
/// §23.2.2): the ports are declared in the scope before the items of the body.
pub fn scope_of_sv_ports(ports: &str, decls: &str) -> MapScope {
    fixture_with_header("", ports, decls, Language::SystemVerilog)
}

/// [`scope_of`] for a module whose header lists `params` in its `#( ... )`
/// (IEEE 1364-2005 §12.2.1) and `ports` (§12.3.3): the parameters and the
/// ports are declared in the scope before the items of the body.
pub fn scope_of_params(params: &str, ports: &str, decls: &str) -> MapScope {
    fixture_with_header(params, ports, decls, Language::Verilog2005)
}

/// [`scope_of_sv`] for a module whose header lists `params` in its `#( ... )`
/// (IEEE 1800-2017 §A.1.3.1) and `ports` (§23.2.2): the parameters and the
/// ports are declared in the scope before the items of the body.
pub fn scope_of_sv_params(params: &str, ports: &str, decls: &str) -> MapScope {
    fixture_with_header(params, ports, decls, Language::SystemVerilog)
}

fn fixture_with_header(params: &str, ports: &str, decls: &str, language: Language) -> MapScope {
    let mut header = String::new();
    if !params.is_empty() {
        header.push_str(&format!("#({params})"));
    }
    if !ports.is_empty() {
        header.push_str(&format!("({ports})"));
    }
    let source = format!("module m{header};\n{decls}\nendmodule\n");
    let parse = language.parse(&source);
    assert!(
        parse.is_ok(),
        "the declarations do not parse:\n{}",
        parse.render("fixture.v")
    );
    let (scope, diagnostics) = header_reporting_of(&parse);
    assert!(
        !diagnostics.has_errors(),
        "the declarations do not elaborate:\n{}",
        diagnostics.render("fixture.v", parse.source(), parse.line_index())
    );
    scope
}

/// The scope `source` makes, the whole source of one module read in
/// `language`, with what building it reports: the builder of a test that
/// reads a diagnostic, where [`scope_of`] and its siblings assert that there
/// is no error. Nothing is added to `source`, so a reported range indexes the
/// text the test holds. The source shall parse; a test that reads its parse
/// again, or whose source does not parse, calls [`scope_reporting_of`].
pub fn module_reporting_in(language: Language, source: &str) -> (MapScope, Diagnostics) {
    let parse = language.parse(source);
    assert!(
        parse.is_ok(),
        "{source}\ndoes not parse:\n{}",
        parse.render("fixture.v")
    );
    scope_reporting_of(&parse)
}

/// [`module_reporting_in`] for a source read as IEEE 1800.
pub fn module_reporting_sv(source: &str) -> (MapScope, Diagnostics) {
    module_reporting_in(Language::SystemVerilog, source)
}

/// The scope the body of the module in `parse` makes, with what building it
/// reports: its items and its timeunit declarations, in source order. The
/// ports of the header are not declared; [`header_reporting_of`] declares
/// them first.
pub fn scope_reporting_of(parse: &iapyx_syntax::Parse) -> (MapScope, Diagnostics) {
    reporting(parse, false)
}

/// [`scope_reporting_of`] for a module whose header declares parameters or
/// ports (IEEE 1800-2017 §23.2.2): they are declared in the scope before the
/// items of the body.
pub fn header_reporting_of(parse: &iapyx_syntax::Parse) -> (MapScope, Diagnostics) {
    reporting(parse, true)
}

/// How every typing test gets from a parsed module to a scope: the header,
/// where `header` asks for it, then the body.
fn reporting(parse: &iapyx_syntax::Parse, header: bool) -> (MapScope, Diagnostics) {
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    if header {
        scope.add_ports(&module_decl(parse), &mut diagnostics);
    }
    for item in module_items(parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    (scope, diagnostics)
}

pub(super) fn module_decl(parse: &iapyx_syntax::Parse) -> ast::ModuleDecl {
    ast::ModuleDecl::cast(
        parse
            .syntax()
            .child_node(SyntaxKind::MODULE_DECL)
            .expect("a module"),
    )
    .expect("a module declaration")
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
    let module = module_decl(parse);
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
        Value::Array(_) | Value::Struct(_) | Value::Tagged(..) | Value::Assoc(..) => {
            value.to_string()
        }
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

/// Copies between queues with different bounds. Verilator can run these
/// functions when the enclosing array, if any, has a fixed size.
pub const QUEUE_BOUNDS: &str = r#"
    function automatic int copy_rows();
      int b[2][$];
      int a[2][$:1];
      b[0].push_back(1); b[0].push_back(2); b[0].push_back(3);
      a = b;
      return a[0].size();
    endfunction
    function automatic int extend_rows();
      int a[2][$:1];
      int b[2][$];
      a[0] = '{1, 2};
      b = a;
      b[0].push_back(3);
      return 1000 * b[0].size() + 100 * b[0][0] + 10 * b[0][1] + b[0][2];
    endfunction
    function automatic int bounded_input(input int x[2][$:1]);
      return 100 * x[0].size() + 10 * x[0][0] + x[0][1];
    endfunction
    function automatic int pass_rows();
      int b[2][$];
      b[0] = '{1, 2, 3};
      return bounded_input(b);
    endfunction
    function automatic int choose_queue(input bit c);
      int a[$:1] = '{9};
      int b[$] = '{1, 2, 3};
      int r[$];
      int s[$:1];
      r = c ? a : b;
      s = c ? a : b;
      return 10 * r.size() + s.size();
    endfunction
    function automatic int choose_rows(input bit c);
      int a[2][$:1];
      int b[2][$];
      int r[2][$];
      a[0] = '{9};
      b[0] = '{1, 2, 3};
      r = c ? a : b;
      return r[0].size();
    endfunction"#;

/// `extend_rows` and `pass_rows` give the row length followed by its elements.
/// `choose_queue` gives the lengths of the unbounded and bounded copies.
pub const QUEUE_BOUND_RESULTS: [(&str, i128); 7] = [
    ("copy_rows()", 2),
    ("extend_rows()", 3123),
    ("pass_rows()", 212),
    ("choose_queue(0)", 32),
    ("choose_queue(1)", 11),
    ("choose_rows(0)", 3),
    ("choose_rows(1)", 1),
];

/// The functions whose bodies call a method that writes a dynamic array or
/// a queue. `fold` folds what a queue holds into one number, its size
/// first: 41234 is four elements 1, 2, 3 and 4.
pub const ARRAY_METHODS: &str = r#"typedef struct { int x; int y; } rec_t;
           typedef struct { int q[$]; int z; } holder_t;
           typedef struct { holder_t s; } outer_t;
           function automatic int fold(input int q[$]);
             int n = 0;
             foreach (q[i]) n = n * 10 + q[i];
             return q.size() * 10000 + n;
           endfunction
           function automatic int push_back();
             int q[$] = '{1, 2};
             q.push_back(3); q.push_back(4);
             return fold(q);
           endfunction
           function automatic int push_front();
             int q[$] = '{1, 2};
             q.push_front(3);
             return fold(q);
           endfunction
           function automatic int pop_front_value();
             int q[$] = '{1, 2, 3};
             int x = q.pop_front();
             return x * 100000 + fold(q);
           endfunction
           function automatic int pop_back_value();
             int q[$] = '{1, 2, 3};
             int x = q.pop_back();
             return x * 100000 + fold(q);
           endfunction
           function automatic int pop_empty();
             int q[$];
             int x = q.pop_front();
             int y = q.pop_back();
             return fold(q) * 100 + x * 10 + y;
           endfunction
           function automatic int insert_middle();
             int q[$] = '{1, 2, 3};
             q.insert(1, 9);
             return fold(q);
           endfunction
           function automatic int insert_end();
             int q[$] = '{1, 2, 3};
             q.insert(3, 9);
             return fold(q);
           endfunction
           function automatic int insert_out_of_range();
             int q[$] = '{1, 2, 3};
             q.insert(7, 9);
             return fold(q);
           endfunction
           function automatic int insert_negative();
             int q[$] = '{1, 2, 3};
             q.insert(-1, 9);
             return fold(q);
           endfunction
           function automatic int pop_into_stale_append();
             int q[$] = '{1, 2};
             q[2] = q.pop_back();
             return fold(q);
           endfunction
           function automatic int pop_into_stale_member_append();
             holder_t s;
             s.q.push_back(1); s.q.push_back(2);
             s.q[2] = s.q.pop_back();
             return fold(s.q);
           endfunction
           function automatic int pop_into_stale_bounded_append();
             int q[$:3] = '{1, 2};
             q[2] = q.pop_back();
             return fold(q);
           endfunction
           function automatic int pop_into_stale_compound_append();
             int q[$] = '{1, 2};
             q[2] += q.pop_back();
             return fold(q);
           endfunction
           function automatic int pop_into_other_queue_append();
             int q[$] = '{1, 2};
             int other[$] = '{3};
             q[2] = other.pop_back();
             return fold(q) * 10 + other.size();
           endfunction
           function automatic int delete_all();
             int q[$] = '{1, 2};
             q.delete();
             return fold(q);
           endfunction
           function automatic int delete_index();
             int q[$] = '{1, 2, 3};
             q.delete(1);
             return fold(q);
           endfunction
           function automatic int delete_out_of_range();
             int q[$] = '{1, 2, 3};
             q.delete(9);
             return fold(q);
           endfunction
           function automatic int delete_negative();
             int q[$] = '{1, 2, 3};
             q.delete(-1);
             return fold(q);
           endfunction
           function automatic int dynamic_delete();
             int d[] = '{1, 2};
             d.delete();
             return d.size() * 10 + d[0];
           endfunction
           function automatic int bounded_push_back_full();
             int q[$:1] = '{1, 2};
             q.push_back(3);
             return fold(q);
           endfunction
           function automatic int bounded_push_front_full();
             int q[$:1] = '{1, 2};
             q.push_front(3);
             return fold(q);
           endfunction
           function automatic int bounded_insert_front_full();
             int q[$:1] = '{1, 2};
             q.insert(0, 3);
             return fold(q);
           endfunction
           function automatic int bounded_insert_middle_full();
             int q[$:1] = '{1, 2};
             q.insert(1, 3);
             return fold(q);
           endfunction
           function automatic int bounded_insert_end_full();
             int q[$:1] = '{1, 2};
             q.insert(2, 3);
             return fold(q);
           endfunction
           function automatic int bounded_pop_push();
             int q[$:1] = '{1, 2};
             int x = q.pop_front();
             q.push_back(3);
             return x * 100000 + fold(q);
           endfunction
           function automatic int conversions();
             byte q[$];
             q.push_back(300); q.push_back(-1);
             return q.size() * 10000 + q[0] * 100 + (q[1] + 100);
           endfunction
           function automatic int compound_pop();
             int q[$] = '{1, 2, 3};
             int s = 5;
             s += q.pop_back();
             return s * 100000 + fold(q);
           endfunction
           function automatic int string_pop();
             string q[$] = '{"a", "bc"};
             string s = q.pop_front();
             return s.len() * 100 + q.size() * 10 + q[0].len();
           endfunction
           function automatic int rec_pop();
             rec_t q[$];
             rec_t r;
             r = '{3, 4};
             q.push_back(r);
             r = '{1, 2};
             q.push_front(r);
             r = q.pop_front();
             return r.x * 1000 + r.y * 100 + q.size() * 10 + q[0].x;
           endfunction
           function automatic int foreach_after_push();
             int q[$];
             int n = 0;
             q.push_back(3); q.push_front(2); q.push_back(4);
             foreach (q[i]) n = n * 10 + q[i];
             return n;
           endfunction
           function automatic int insert_index_expr();
             int q[$] = '{1, 2, 3};
             int i = 1;
             q.insert(i + 1, 9);
             return q.size() * 10000 + q[0] * 1000 + q[1] * 100 + q[2] * 10 + q[3];
           endfunction
           function automatic int push_expr_arg();
             int q[$] = '{1, 2};
             q.push_back(q[0] + q[1]);
             return q.size() * 100 + q[0] * 10 + q[2];
           endfunction
           function automatic int push_self_element();
             int q[$] = '{1, 2};
             q.push_back(q[0]);
             return q.size() * 100 + q[2];
           endfunction
           function automatic int pop_statement();
             int q[$] = '{1, 2};
             q.pop_front();
             return q.size() * 10 + q[0];
           endfunction
           function automatic int void_cast();
             int q[$] = '{1, 2};
             void'(q.push_back(3));
             return q.size() * 100 + q[2];
           endfunction
           function automatic int sum_loop();
             int q[$] = '{1, 2, 3, 4};
             int s = 0;
             int x;
             while (q.size() > 0) begin x = q.pop_front(); s = s * 10 + x; end
             return s;
           endfunction
           function automatic int pop_condition();
             int q[$] = '{0, 5};
             int n = 0;
             int x;
             while (q.size() > 0) begin if (q.pop_front()) n++; end
             x = q.pop_front();
             return n * 10 + x;
           endfunction
           function automatic int pop_return(input int q[$]);
             return q.pop_back();
           endfunction
           function automatic int arg_queue(input int q[$]);
             q.push_back(9);
             return q.size() * 10 + q[3];
           endfunction
           function automatic int nested_member();
             outer_t o;
             int x;
             o.s.q.push_back(1); o.s.q.push_back(2);
             x = o.s.q.pop_front();
             return x * 100000 + fold(o.s.q);
           endfunction
           function automatic int nested_fixed();
             int a[2][$];
             int r = 0;
             a[0].push_back(4);
             a[1].push_back(5); a[1].push_front(6);
             r = a[0].size() * 1000 + a[0][0] * 100 + a[1].size() * 10 + a[1][0];
             a[1].delete(0);
             return r * 100 + a[1][0];
           endfunction"#;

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

/// The functions that find a key of an associative array with `first`,
/// `last`, `next` and `prev`, and iterate one with `foreach` (IEEE 1800-2017
/// §7.8, §12.7.5).
pub const ASSOCIATIVE_ITERATORS: &str = r#"typedef struct { int a[string]; string s; } holder_t;
  typedef enum int { E0, E1, E2, E3 } e_t;
  function automatic int first_last_strings();
    int a[string]; string k = "zz"; int r;
    r = a.first(k) * 10 + k.len();
    a["y"] = 2; a["x"] = 1; a["ab"] = 3;
    r = r * 10 + a.first(k);
    r = r * 100 + a[k] * 10 + k.len();
    r = r * 10 + a.last(k);
    r = r * 10 + a[k];
    return r * 10 + k.len();
  endfunction
  function automatic int next_prev_strings();
    int a[string]; string k; int r;
    a["y"] = 2; a["x"] = 1; a["ab"] = 3;
    r = a.last(k);
    r = r * 10 + a.next(k);
    r = r * 10 + k.len();
    r = r * 10 + a.prev(k);
    r = r * 10 + a.prev(k);
    r = r * 100 + a[k] * 10 + k.len();
    r = r * 10 + a.prev(k);
    return r * 100 + k.len() * 10 + a.num();
  endfunction
  function automatic int ints();
    int a[int]; int k = 100; int r;
    a[9] = 90; a[1] = 10; a[5] = 50;
    r = a.first(k) * 10 + k;
    r = r * 100 + a.next(k) * 10 + k;
    r = r * 100 + a.next(k) * 10 + k;
    r = r * 10 + a.next(k);
    r = r * 10 + a.prev(k);
    r = r * 10 + a.prev(k);
    return r * 10 + a.prev(k);
  endfunction
  function automatic int bytes();
    int a[byte]; byte k; int r;
    a[120] = 9; a[3] = 7;
    r = a.first(k);
    r = r * 100 + a[k] * 10 + k;
    r = r * 10 + a.next(k);
    r = r * 100 + a[k] * 10 + k;
    r = r * 10 + a.last(k);
    r = r * 10 + a.prev(k);
    return r * 100 + a[k] * 10 + k;
  endfunction
  function automatic int enums();
    int a[e_t]; e_t k; int r;
    a[E3] = 3; a[E1] = 1;
    r = a.first(k);
    r = r * 10 + int'(k);
    r = r * 10 + a.next(k);
    r = r * 10 + a.next(k);
    r = r * 10 + a.last(k);
    r = r * 10 + a.prev(k);
    r = r * 10 + a.prev(k);
    return r * 100 + int'(k) * 10 + a[k];
  endfunction
  function automatic int member();
    holder_t h; int r;
    h.a["y"] = 2; h.a["x"] = 1;
    r = h.a.first(h.s);
    r = r * 100 + h.a[h.s] * 10 + h.s.len();
    r = r * 10 + h.a.next(h.s);
    r = r * 100 + h.a[h.s] * 10 + h.s.len();
    return r * 10 + h.s[0];
  endfunction
  function automatic int through(input int a[string], input string from);
    string k = from; int r;
    r = a.next(k);
    return r * 10 + k.len();
  endfunction
  function automatic int through_call();
    int a[string];
    a["a"] = 1; a["b"] = 2;
    return through(a, "a");
  endfunction
  function automatic int walked();
    int a[string]; string k; int n = 0; string t = "";
    a["c"] = 3; a["a"] = 1; a["b"] = 2;
    if (a.first(k)) do begin n++; t = {t, k}; end while (a.next(k));
    return n * 100 + t.len() * 10 + a.last(k);
  endfunction
  function automatic int fe_strings();
    int a[string]; int n = 0; string t = "";
    foreach (a[i]) n++;
    a["b"] = 2; a["a"] = 1; a["c"] = 3;
    foreach (a[i]) begin n = n * 10 + a[i]; t = {t, i}; end
    foreach (a[i]) n = n * 10 + i.len();
    return n * 10 + t.len();
  endfunction
  function automatic int fe_ints();
    int a[int]; int n = 0;
    a[30] = 3; a[3] = 1; a[100] = 2;
    foreach (a[i]) n = n * 10 + a[i];
    return n;
  endfunction
  function automatic int fe_assigned();
    int a[int]; int n = 0;
    a[1] = 1; a[2] = 2; a[3] = 3; a[4] = 4;
    foreach (a[i]) begin n = n * 10 + i; if (i == 2) i = 3; end
    return n;
  endfunction
  function automatic int fe_break();
    int a[int]; int n = 0;
    a[1] = 1; a[2] = 2; a[3] = 3; a[4] = 4;
    foreach (a[i]) begin if (i == 3) break; n = n * 10 + i; end
    foreach (a[i]) begin if (i == 2) continue; n = n * 10 + i; end
    return n;
  endfunction
  function automatic int fe_nested();
    int a[string][2]; int n = 0;
    a["x"][0] = 1; a["x"][1] = 2; a["y"][0] = 3; a["y"][1] = 4;
    foreach (a[i, j]) n = n * 10 + a[i][j];
    return n;
  endfunction
  function automatic int fe_member();
    holder_t h; int n = 0;
    h.a["y"] = 2; h.a["x"] = 1;
    foreach (h.a[i]) n = n * 10 + h.a[i];
    return n;
  endfunction
  function automatic int fe_bytes();
    int a[byte]; int n = 0;
    a[100] = 5; a[7] = 7; a[2] = 2;
    foreach (a[i]) n = n * 10 + a[i];
    return n;
  endfunction
  function automatic int fe_enums();
    int a[e_t]; int n = 0;
    a[E3] = 3; a[E1] = 1;
    foreach (a[i]) n = n * 10 + a[i];
    return n;
  endfunction
  function automatic int fe_argument(input int a[string]);
    int n = 0;
    foreach (a[i]) n = n * 10 + a[i];
    return n;
  endfunction
  function automatic int fe_call();
    int a[string];
    a["k"] = 7; a["j"] = 6;
    return fe_argument(a) * 10 + a.num();
  endfunction
  function automatic int fe_shadow();
    int a[string]; string i = "outer"; int n = 0;
    a["k"] = 4;
    foreach (a[i]) n = i.len();
    return n * 10 + i.len();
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

/// The functions that count the entries of an associative array with `size`
/// (IEEE 1800-2017 §7.9.1), which gives what `num` gives: of a string, an
/// `int`, a `byte` and a `longint` index type and of the wildcard `*`, over a
/// local, an argument, a member of a struct, an element of an array and an
/// entry that is a queue, with and without its parentheses, after a write, a
/// `delete` and a pattern, and in a condition. Verilator 5.054 reads the same
/// bodies at run time.
pub const ASSOCIATIVE_SIZES: &str = r#"typedef struct { int a[string]; int z; } sz_holder_t;
function automatic int sz_strings();
  int a[string]; int r;
  r = a.size();
  a["x"] = 1; a["y"] = 2; a["x"] = 5;
  return r * 100 + a.size() * 10 + a.num();
endfunction
function automatic int sz_wildcard();
  int a[*];
  a[3] = 1; a[8'd3] = 2; a[100] = 5;
  return a.size() * 10 + a.num();
endfunction
function automatic int sz_bare();
  int a[int];
  a[3] = 1; a[4] = 2;
  return a.size * 10 + a.num;
endfunction
function automatic int sz_deleted();
  int a[int]; int r;
  a[3] = 1; a[4] = 2; a[9] = 3;
  a.delete(4);
  r = a.size();
  a.delete();
  return r * 10 + a.size();
endfunction
function automatic int sz_member();
  sz_holder_t h;
  h.a["p"] = 1; h.a["q"] = 2; h.a["r"] = 3;
  return h.a.size();
endfunction
function automatic int sz_nested();
  int a[2][string];
  a[1]["x"] = 1; a[1]["y"] = 2; a[0]["z"] = 3;
  return a[0].size() * 10 + a[1].size();
endfunction
function automatic int sz_pattern();
  int a[string] = '{"x": 1, "y": 2, default: 9};
  return a.size();
endfunction
function automatic int sz_argument(input int a[string]);
  return a.size();
endfunction
function automatic int sz_call();
  int a[string];
  a["k"] = 7; a["j"] = 6;
  return sz_argument(a) * 10 + a.size();
endfunction
function automatic int sz_width();
  int a[longint];
  a[64'h1_0000_0000] = 1; a[0] = 2;
  return $bits(a.size()) * 10 + a.size();
endfunction
function automatic int sz_condition();
  int a[byte]; int n = 0;
  while (a.size() < 3) begin a[n] = n; n++; end
  if (a.size() == 3) n += 10;
  return n;
endfunction
function automatic int sz_queue_entry();
  int a[string][$];
  a["x"].push_back(3); a["x"].push_back(4); a["y"].push_back(5);
  return a.size() * 10 + a["x"].size();
endfunction
"#;

/// What each function of [`ASSOCIATIVE_SIZES`] gives.
pub const ASSOCIATIVE_SIZE_RESULTS: [(&str, i128); 11] = [
    ("sz_strings()", 22),
    ("sz_wildcard()", 22),
    ("sz_bare()", 22),
    ("sz_deleted()", 20),
    ("sz_member()", 3),
    ("sz_nested()", 12),
    ("sz_pattern()", 2),
    ("sz_call()", 22),
    ("sz_width()", 322),
    ("sz_condition()", 13),
    ("sz_queue_entry()", 22),
];

/// The functions that call a method that writes an array without its
/// parentheses (IEEE 1800-2017 Annex A.8.2, §7.5.3, §7.9.2, §7.10.2):
/// `delete` of a queue, a dynamic array and an associative array as a
/// statement, and `pop_front` and `pop_back` as a statement, as the whole of
/// the value an assignment, an initializer, a `return`, a compound assignment
/// or a condition takes, and as an operand of a larger expression, over a
/// local, an argument, a member of a struct, an element of an array and an
/// entry of an associative array. Verilator 5.054 reads the same bodies at
/// run time; [`BARE_ARRAY_WRITES_BOTH`] holds what Icarus Verilog 13.0 runs
/// too. No expression pops twice: the references part on which of two pops
/// of one expression comes first.
pub const BARE_ARRAY_WRITES: &str = r#"typedef struct { int q[$]; int a[int]; } bw_rec_t;
function automatic int bw_q_delete();
  int q[$] = '{1, 2, 3};
  q.delete;
  return 10 + q.size();
endfunction
function automatic int bw_d_delete();
  int d[] = '{1, 2, 3};
  d.delete;
  return 10 + d.size();
endfunction
function automatic int bw_a_delete();
  int a[string];
  a["k"] = 1; a["m"] = 2;
  a.delete;
  return 10 + a.num();
endfunction
function automatic int bw_pop_front_stmt();
  int q[$] = '{1, 2, 3};
  q.pop_front;
  return 10 * q.size() + q[0];
endfunction
function automatic int bw_pop_back_stmt();
  int q[$] = '{1, 2, 3};
  q.pop_back;
  return 10 * q.size() + q[$];
endfunction
function automatic int bw_pop_front_value();
  int q[$] = '{4, 5, 6};
  int x;
  x = q.pop_front;
  return 100 * x + 10 * q.size() + q[0];
endfunction
function automatic int bw_pop_back_init();
  int q[$] = '{4, 5, 6};
  int x = q.pop_back;
  return 100 * x + 10 * q.size() + q[0];
endfunction
function automatic int bw_pop_return();
  int q[$] = '{7, 8};
  return q.pop_back;
endfunction
function automatic int bw_pop_compound();
  int q[$] = '{7, 8};
  int n = 1;
  n += q.pop_front;
  return 10 * n + q.size();
endfunction
function automatic int bw_pop_operand();
  int q[$] = '{4, 5, 6};
  int x;
  x = q.pop_front + 10;
  return 100 * x + q.size();
endfunction
function automatic int bw_pop_condition();
  int q[$] = '{0, 5};
  if (q.pop_front) return 1;
  return 20 + q.size();
endfunction
function automatic int bw_pop_loop();
  int q[$] = '{3, 4, 5};
  int n = 0;
  while (q.size() > 0) n += q.pop_back;
  return n;
endfunction
function automatic int bw_pop_empty();
  int q[$];
  int x = 9;
  x = q.pop_front;
  return x;
endfunction
function automatic int bw_member();
  bw_rec_t r;
  r.q.push_back(1); r.q.push_back(2); r.a[3] = 4; r.a[5] = 6;
  r.q.pop_front;
  r.a.delete;
  return 100 * r.q.size() + 10 * r.q[0] + r.a.num();
endfunction
function automatic int bw_element();
  int qs[2][$];
  int x;
  qs[1].push_back(5); qs[1].push_back(6); qs[0].push_back(7);
  x = qs[1].pop_front;
  qs[1].pop_back;
  qs[0].delete;
  return 100 * x + 10 * qs[1].size() + qs[0].size();
endfunction
function automatic int bw_entry();
  int a[string][$];
  int x;
  a["x"].push_back(3); a["x"].push_back(4); a["y"].push_back(5);
  x = a["x"].pop_back;
  a["y"].delete;
  return 100 * x + 10 * a["x"].size() + a["y"].size();
endfunction
function automatic int bw_nested_assoc();
  int a[2][string];
  a[0]["p"] = 1; a[1]["q"] = 2; a[1]["r"] = 3;
  a[1].delete;
  return 10 * a[0].num() + a[1].num();
endfunction
function automatic int bw_argument(input int q[$]);
  q.pop_front;
  return q.pop_front;
endfunction
function automatic int bw_call();
  int q[$] = '{4, 5, 6};
  return 10 * bw_argument(q) + q.size();
endfunction
function automatic int bw_void();
  int q[$] = '{1, 2, 3};
  void'(q.pop_front);
  return q.size();
endfunction
function automatic int bw_index();
  int a[3] = '{10, 20, 30};
  int q[$] = '{2, 1};
  int x;
  x = a[q.pop_front];
  return x + q.size();
endfunction
function automatic int bw_conditional(input bit c);
  int q[$] = '{4, 5, 6};
  int x;
  x = c ? q.pop_front : q.pop_back;
  return 10 * x + q.size();
endfunction
function automatic int bw_short_circuit();
  int q[$] = '{4, 5, 6};
  int x = 0;
  if (0 && q.pop_front) x = 1;
  if (1 || q.pop_front) x += 2;
  return 10 * x + q.size();
endfunction
function automatic int bw_untaken(input bit c);
  int q[$] = '{4, 5, 6};
  if (c) q.delete;
  else q.pop_back;
  return q.size();
endfunction
function automatic int bw_string_pop();
  string q[$] = '{"ab", "cde"};
  string s;
  s = q.pop_back;
  return 10 * s.len() + q.size();
endfunction
"#;

/// What each function of [`BARE_ARRAY_WRITES`] gives.
pub const BARE_ARRAY_WRITE_RESULTS: [(&str, i128); 26] = [
    ("bw_q_delete()", 10),
    ("bw_d_delete()", 10),
    ("bw_a_delete()", 10),
    ("bw_pop_front_stmt()", 22),
    ("bw_pop_back_stmt()", 22),
    ("bw_pop_front_value()", 425),
    ("bw_pop_back_init()", 624),
    ("bw_pop_return()", 8),
    ("bw_pop_compound()", 81),
    ("bw_pop_operand()", 1402),
    ("bw_pop_condition()", 21),
    ("bw_pop_loop()", 12),
    ("bw_pop_empty()", 0),
    ("bw_member()", 120),
    ("bw_element()", 500),
    ("bw_entry()", 410),
    ("bw_nested_assoc()", 10),
    ("bw_call()", 53),
    ("bw_void()", 2),
    ("bw_index()", 31),
    ("bw_conditional(1)", 42),
    ("bw_conditional(0)", 62),
    ("bw_short_circuit()", 23),
    ("bw_untaken(1)", 0),
    ("bw_untaken(0)", 2),
    ("bw_string_pop()", 31),
];

/// The functions of a queue and a dynamic array that both references run
/// at run time, each calling a method that writes the array without its
/// parentheses (IEEE 1800-2017 Annex A.8.2, §7.5.3, §7.10.2). Icarus
/// Verilog 13.0 aborts on an assertion where it runs such a body in an
/// automatic function, so each function has the static lifetime and gives
/// its variables their values by assignments; it reads no associative array
/// and no unpacked struct, which [`BARE_ARRAY_WRITES`] holds.
pub const BARE_ARRAY_WRITES_BOTH: &str = r#"function int bs_q_delete();
  int q[$];
  q = '{1, 2, 3};
  q.delete;
  return 10 + q.size();
endfunction
function int bs_d_delete();
  int d[];
  d = new[3];
  d.delete;
  return 10 + d.size();
endfunction
function int bs_pop_front_stmt();
  int q[$];
  q = '{1, 2, 3};
  q.pop_front;
  return 10 * q.size() + q[0];
endfunction
function int bs_pop_back_stmt();
  int q[$];
  q = '{1, 2, 3};
  q.pop_back;
  return 10 * q.size() + q[$];
endfunction
function int bs_pop_front_value();
  int q[$];
  int x;
  q = '{4, 5, 6};
  x = q.pop_front;
  return 100 * x + 10 * q.size() + q[0];
endfunction
function int bs_pop_back_value();
  int q[$];
  int x;
  q = '{4, 5, 6};
  x = q.pop_back;
  return 100 * x + 10 * q.size() + q[0];
endfunction
function int bs_pop_return();
  int q[$];
  q = '{7, 8};
  return q.pop_back;
endfunction
function int bs_pop_operand();
  int q[$];
  int x;
  q = '{4, 5, 6};
  x = q.pop_front + 10;
  return 100 * x + q.size();
endfunction
function int bs_pop_condition();
  int q[$];
  q = '{0, 5};
  if (q.pop_front) return 1;
  return 20 + q.size();
endfunction
function int bs_pop_loop();
  int q[$];
  int n;
  q = '{3, 4, 5};
  n = 0;
  while (q.size() > 0) n += q.pop_back;
  return n;
endfunction
"#;

/// What each function of [`BARE_ARRAY_WRITES_BOTH`] gives.
pub const BARE_ARRAY_WRITE_BOTH_RESULTS: [(&str, i128); 10] = [
    ("bs_q_delete()", 10),
    ("bs_d_delete()", 10),
    ("bs_pop_front_stmt()", 22),
    ("bs_pop_back_stmt()", 22),
    ("bs_pop_front_value()", 425),
    ("bs_pop_back_value()", 624),
    ("bs_pop_return()", 8),
    ("bs_pop_operand()", 1402),
    ("bs_pop_condition()", 21),
    ("bs_pop_loop()", 12),
];

/// The functions that give an associative array its entries by an
/// assignment pattern (IEEE 1800-2017 §10.9.2, §7.8), in a constant
/// function: each entry `key: value` gives its key an entry, the key read in
/// the index type as an index is and the value in the element type.
/// Verilator 5.050 reads the same bodies at run time. Each key is a
/// literal, an enum member or a parameter: Verilator 5.050 parses no other
/// expression before a key's colon. It gives an entry to the last of two
/// entries of one key, refuses a type key and does not compile an entry
/// that is an array of a fixed size; none of those is written here, and
/// `tests/typing_sv.rs` and `docs/typing-coverage.md` record what this
/// crate does with each. [`ASSOCIATIVE_DEFAULTS`] holds the patterns with a
/// `default` entry.
pub const ASSOCIATIVE_PATTERNS: &str = r#"typedef struct { int x; int y; } ap_rec_t;
typedef struct { int a[string]; int z; } ap_holder_t;
typedef enum int { AP_E0, AP_E1 } ap_e_t;
function automatic int ap_strings();
  int a[string];
  a = '{"x": 1, "y": 2};
  return a.num() * 100 + a["x"] * 10 + a["y"];
endfunction
function automatic int ap_initialized();
  int a[string] = '{"x": 1, "y": 2};
  return a.num() * 100 + a["x"] * 10 + a["y"];
endfunction
function automatic int ap_ints();
  int a[int];
  a = '{5: 50, -3: 7};
  return a.num() * 100 + a[5] + a[-3];
endfunction
function automatic int ap_bytes();
  int a[byte];
  a = '{200: 5, -1: 6};
  return a.num() * 100 + a[-56] * 10 + a[-1];
endfunction
function automatic int ap_enums();
  int a[ap_e_t];
  a = '{AP_E1: 5};
  return a[AP_E1] * 10 + a.num();
endfunction
function automatic int ap_wildcard();
  int a[*];
  a = '{8'd200: 5, -1: 7};
  return a.num() * 100 + a[200] * 10 + a[32'd4294967295];
endfunction
function automatic int ap_empty();
  int a[string];
  a = '{"x": 1};
  a = '{};
  return a.num() * 10 + a["x"];
endfunction
function automatic int ap_structs();
  ap_rec_t a[string];
  a = '{"x": '{1, 2}, "y": '{3, 4}};
  return a["y"].y * 10 + a["x"].x;
endfunction
function automatic int ap_member();
  ap_holder_t h;
  h.a = '{"y": 2, "x": 1};
  return h.a.num() * 10 + h.a["y"];
endfunction
function automatic int ap_argument(input int a[string]);
  return a.num() * 10 + a["k"];
endfunction
function automatic int ap_through_call();
  int a[string];
  a = '{"k": 7, "j": 6};
  return ap_argument(a) * 10 + a.num();
endfunction
function automatic int ap_then_written();
  int a[string]; string k; int n = 0;
  a = '{"x": 1, "y": 2}; a["z"] = 3;
  if (a.first(k)) n = n * 10 + a[k];
  if (a.next(k)) n = n * 10 + a[k];
  if (a.next(k)) n = n * 10 + a[k];
  return n;
endfunction
function automatic int ap_looped();
  int a[string]; int n = 0;
  a = '{"x": 1, "y": 2};
  foreach (a[i]) n = n * 10 + a[i];
  return n;
endfunction
function automatic int ap_converted();
  int a[string];
  a = '{"x": 1.9, "y": 8'h12};
  return a["x"] * 10 + a["y"];
endfunction
function automatic int ap_replaced();
  int a[string];
  a = '{"x": 1, "y": 2}; a = '{"z": 9};
  return a.num() * 10 + a["z"];
endfunction
function automatic int ap_in_a_branch(input int c);
  int a[string];
  if (c) a = '{"x": 1, "y": 2}; else a = '{"z": 9};
  return a.num() * 10 + a["x"] + a["z"];
endfunction
function automatic int ap_in_a_loop();
  int a[int]; int b[string];
  for (int i = 0; i < 3; i++) begin b = '{"k": 1}; a[i] = b.num(); end
  return a.num() * 10 + a[2];
endfunction
function automatic int ap_element();
  int a[2][string];
  a[0] = '{"x": 1, "y": 2}; a[1] = '{"z": 3};
  return a[0].num() * 100 + a[0]["y"] * 10 + a[1]["z"];
endfunction
function automatic int ap_string_elements();
  string a[string];
  a = '{"x": "ab", "y": "c"};
  return a.num() * 100 + a["x"].len() * 10 + a["y"].len();
endfunction
function automatic int ap_deleted();
  int a[string];
  a = '{"x": 1, "y": 2, "z": 3}; a.delete("y");
  return a.num() * 100 + a["x"] * 10 + a["z"];
endfunction
function automatic int ap_parameter_key();
  parameter int K = 3;
  int a[byte];
  a = '{K: 5, 303: 6};
  return a.num() * 100 + a[K] * 10 + a[47];
endfunction
"#;

/// The functions that give an associative array a `default` by an
/// assignment pattern (IEEE 1800-2017 §10.9, §7.8), in a constant function:
/// the entry `default: value` gives no key an entry, and its value, read
/// in the element type, is what a read of a key without an entry takes
/// from then on. A write to a part of an element the key has none of
/// starts from it, `delete` leaves it, a copy of the array takes it, and a
/// pattern without one ends it. Verilator 5.050 reads the same bodies at
/// run time. No function asks how many entries its array holds after it
/// read a key without one, since a read gives the key an entry there, and
/// none writes an entry that is an array of a fixed size, which Verilator
/// 5.050 does not compile.
pub const ASSOCIATIVE_DEFAULTS: &str = r#"typedef struct { int x; int y; } ad_rec_t;
typedef struct { int a[string]; int z; } ad_holder_t;
function automatic int ad_alone();
  int a[string] = '{default: 9};
  return a["x"];
endfunction
function automatic int ad_beside_entries();
  int a[string];
  a = '{"x": 1, default: 9};
  return a["x"] * 100 + a["q"];
endfunction
function automatic int ad_written_first();
  int a[string] = '{default: 9, "x": 1};
  return a["x"] * 10 + a["y"];
endfunction
function automatic int ad_counted();
  int a[string] = '{"x": 1, default: 9};
  return a.exists("q") * 10 + a.num();
endfunction
function automatic int ad_iterated();
  int a[string] = '{default: 9};
  int n = 0;
  foreach (a[k]) n++;
  return n;
endfunction
function automatic int ad_first();
  int a[string] = '{"x": 1, default: 9};
  string s;
  int r = a.first(s);
  return r * 10 + a.num();
endfunction
function automatic int ad_incremented();
  int a[string] = '{"x": 1, default: 9};
  a["z"]++;
  return a["z"] * 10 + a.num();
endfunction
function automatic int ad_compound();
  int a[string] = '{"x": 1, default: 9};
  a["z"] += 5;
  return a["z"];
endfunction
function automatic int ad_member_written();
  ad_rec_t a[int] = '{default: '{3, 4}};
  a[7].x = 1;
  return a[7].x * 10 + a[7].y;
endfunction
function automatic int ad_bits_written();
  logic [7:0] a[int] = '{default: 8'hA5};
  a[7][3:0] = 4'h1;
  return a[7];
endfunction
function automatic int ad_queues();
  int a[string][$] = '{default: '{1, 2, 3}};
  a["k"].push_back(4);
  return a["k"].size() * 10 + a["j"].size();
endfunction
function automatic int ad_pop_default_queue();
  int a[string][$] = '{default: '{1, 2, 3}};
  int first = a["k"].pop_front();
  return first * 100 + a["k"].size() * 10 + a["k"][0];
endfunction
function automatic int ad_write_last();
  int a[string][$] = '{default: '{1, 2, 3}};
  a["k"][$] = 9;
  return a["k"][0] * 100 + a["k"][2] * 10 + a["other"][2];
endfunction
function automatic int ad_deleted();
  int a[string] = '{"x": 1, default: 9};
  int n;
  a.delete();
  n = a.num();
  return n * 100 + a["x"];
endfunction
function automatic int ad_key_deleted();
  int a[string] = '{"x": 1, default: 9};
  a.delete("x");
  return a["x"];
endfunction
function automatic int ad_copied();
  int a[string] = '{"x": 1, default: 9};
  int b[string];
  int n;
  b = a;
  b["y"] = 2;
  n = b.num() * 10 + a.num();
  return n * 100 + b["q"];
endfunction
function automatic int ad_read(input int a[string]); return a["none"]; endfunction
function automatic int ad_argument();
  int a[string] = '{default: 7};
  return ad_read(a);
endfunction
function automatic int ad_pattern_argument();
  return ad_read('{"k": 1, default: 6});
endfunction
function automatic int ad_replaced();
  int a[string] = '{default: 9};
  a = '{"x": 1};
  return a["q"];
endfunction
function automatic int ad_emptied();
  int a[string] = '{default: 9};
  a = '{};
  return a["q"];
endfunction
function automatic int ad_nested();
  int a[2][string] = '{default: '{default: 3}};
  int entries = a[0].num() + a[1].num();
  return entries * 100 + a[0]["k"] * 10 + a[1]["j"];
endfunction
function automatic int ad_member();
  ad_holder_t h;
  h.a = '{"x": 2, default: 5};
  h.z = 1;
  return h.a["x"] * 100 + h.a["w"] * 10 + h.z;
endfunction
function automatic int ad_converted();
  byte a[int] = '{default: 300};
  return a[0];
endfunction
function automatic int ad_wildcard();
  int a[*] = '{default: 3, 1: 1};
  return a[1] * 10 + a[5];
endfunction
function automatic int ad_strings();
  string a[int] = '{default: "hi"};
  return a[3].len();
endfunction
function automatic int ad_reals();
  real a[string] = '{default: 1.5};
  return int'(a["k"] * 10);
endfunction
function automatic int ad_structs();
  ad_rec_t a[int] = '{default: '{3, 4}};
  return a[1].x * 10 + a[2].y;
endfunction
function automatic int ad_compared();
  int a[string] = '{"x": 1, default: 9};
  int b[string] = '{"x": 1, default: 8};
  int c[string] = '{"x": 1};
  int d[string] = '{default: 9};
  int e[string] = '{"x": 9, default: 9};
  return (a == b) * 100 + (a == c) * 10 + (d == e);
endfunction
function automatic int ad_in_a_loop();
  int a[int] = '{default: 2};
  int n = 0;
  for (int i = 0; i < 4; i++) begin
    if (i == 2) a[i] = 7;
    n = n * 10 + a[i];
  end
  return n;
endfunction
"#;

/// A call of each function of [`ASSOCIATIVE_DEFAULTS`] and the value it
/// gives, which Verilator 5.050 gives of the same body at run time.
pub const ASSOCIATIVE_DEFAULT_RESULTS: [(&str, i128); 29] = [
    ("ad_alone()", 9),
    ("ad_beside_entries()", 109),
    ("ad_written_first()", 19),
    ("ad_counted()", 1),
    ("ad_iterated()", 0),
    ("ad_first()", 11),
    ("ad_incremented()", 102),
    ("ad_compound()", 14),
    ("ad_member_written()", 14),
    ("ad_bits_written()", 161),
    ("ad_queues()", 43),
    ("ad_pop_default_queue()", 122),
    ("ad_write_last()", 193),
    ("ad_deleted()", 9),
    ("ad_key_deleted()", 9),
    ("ad_copied()", 2109),
    ("ad_argument()", 7),
    ("ad_pattern_argument()", 6),
    ("ad_replaced()", 0),
    ("ad_emptied()", 0),
    ("ad_nested()", 33),
    ("ad_member()", 251),
    ("ad_converted()", 44),
    ("ad_wildcard()", 13),
    ("ad_strings()", 2),
    ("ad_reals()", 15),
    ("ad_structs()", 34),
    ("ad_compared()", 110),
    ("ad_in_a_loop()", 2272),
];

/// The functions whose calls pass an assignment pattern as an argument
/// (IEEE 1800-2017 §10.9, §13.5): the pattern takes the type of the formal
/// argument it is passed to. Each function gives a small number made of the
/// elements its argument holds, read by the callee.
pub const PATTERN_ARGUMENTS: &str = r#"typedef struct { int x; int y; } pa_pair_t;
function automatic int pa_fixed(input int a[2]); return a[0] * 10 + a[1]; endfunction
function automatic int pa_member(input pa_pair_t p); return p.x * 10 + p.y; endfunction
function automatic int pa_rows(input int a[2][2]);
  return a[0][0] * 1000 + a[0][1] * 100 + a[1][0] * 10 + a[1][1];
endfunction
function automatic int pa_sized(input int a[]); int t = 0; foreach (a[i]) t = t * 10 + a[i]; return t; endfunction
function automatic int pa_line(input int q[$]); int t = 0; foreach (q[i]) t = t * 10 + q[i]; return t; endfunction
function automatic int pa_lookup(input int a[string]); return a.num() * 100 + a["x"]; endfunction
function automatic int pa_nibble(input logic [3:0] v); return v; endfunction
function automatic int pa_two_state(input bit b[2]); return b[0] * 10 + b[1]; endfunction
function automatic int pa_small(input byte b[2]); return b[0] * 10 + b[1]; endfunction
function automatic int pa_by_default(input int a[2] = '{3, 4}); return a[0] * 10 + a[1]; endfunction
function automatic int pa_keyed_default(input int a[2] = '{0: 5, default: 1}); return a[0] * 10 + a[1]; endfunction
function automatic int pa_twice(input int a[2]); return pa_fixed(a) + pa_fixed('{7, 8}) * 100; endfunction
function automatic int pa_positional(); return pa_fixed('{3, 4}); endfunction
function automatic int pa_keyed(); return pa_fixed('{1: 8, default: 7}); endfunction
function automatic int pa_pair(); return pa_member('{y: 6, x: 5}); endfunction
function automatic int pa_pair_default(); return pa_member('{y: 9, default: 2}); endfunction
function automatic int pa_nested(); return pa_rows('{'{1, 2}, '{3, 4}}); endfunction
function automatic int pa_nested_keyed(); return pa_rows('{1: '{5, 6}, default: 0}); endfunction
function automatic int pa_unpacked(); return pa_sized('{1, 2, 3}); endfunction
function automatic int pa_queue(); return pa_line('{1, 2}); endfunction
function automatic int pa_table(); return pa_lookup('{"x": 5, "y": 6}); endfunction
function automatic int pa_vector(); return pa_nibble('{1'b1, 1'b0, 1'b1, 1'b1}); endfunction
function automatic int pa_bits(); return pa_two_state('{1, 1}); endfunction
function automatic int pa_bytes(); return pa_small('{-1, 2}); endfunction
function automatic int pa_omitted(); return pa_by_default(); endfunction
function automatic int pa_omitted_keyed(); return pa_keyed_default(); endfunction
function automatic int pa_through(); return pa_twice('{1, 2}); endfunction
function automatic int pa_replicated(); return pa_fixed('{2{9}}); endfunction
function automatic int pa_converted(); return pa_fixed('{1.9, 8'h12}); endfunction
function automatic int pa_in_a_loop(); int t = 0;
  for (int i = 0; i < 3; i++) t = t + pa_fixed('{i, i + 1});
  return t;
endfunction
function automatic int pa_in_a_branch(input int c); int r = 0;
  if (c) r = pa_fixed('{1, 2}); else r = pa_fixed('{3, 4});
  return r;
endfunction
function automatic int pa_by_name(); return pa_fixed(.a('{4, 5})); endfunction
"#;

/// A constant of two dynamic dimensions and the functions of a `foreach`
/// whose loop variable takes the elements of a dynamic array or a queue
/// nested in another dimension of its array (IEEE 1800-2017 §12.7.5). A
/// function whose result is a count of passes returns small numbers; one
/// that reads the elements returns `1000 * passes + their sum` or a
/// product of digits of them. `resized_before`, `bound_at_start` and
/// `outer_replaced` change the size of an array while a loop over it runs,
/// of which IEEE 1800-2017 §12.7.5 leaves the results undefined, and
/// Verilator reads them differently: they are compared with nothing.
pub const NESTED_ROWS: &str = r#"localparam int A[][] = '{'{1, 2}, '{3}};
           typedef struct { int d[][]; } rows_t;
           function automatic int passes();
             int d[][]; int n = 0;
             d = new[3];
             foreach (d[i]) d[i] = new[i + 1];
             foreach (d[i, j]) n++;
             return n;
           endfunction
           function automatic int written();
             int d[][]; int s = 0;
             d = new[3];
             foreach (d[i]) d[i] = new[i + 1];
             foreach (d[i, j]) d[i][j] = 10 * i + j;
             foreach (d[i, j]) s += d[i][j];
             return 1000 * d[2].size() + s;
           endfunction
           function automatic int fixed_outer();
             int a[3][]; int n = 0; int s = 0;
             foreach (a[i]) a[i] = new[i + 1];
             foreach (a[i, j]) begin n++; a[i][j] = 10 * i + j; end
             foreach (a[i, j]) s += a[i][j];
             return 1000 * n + s;
           endfunction
           function automatic int fixed_offset();
             int a[4:5][]; int n = 0;
             a[4] = new[1]; a[5] = new[2];
             foreach (a[i, j]) n = 10 * n + i + 1;
             return n;
           endfunction
           function automatic int fixed_negative();
             int q[-2:-1][$]; int n = 0;
             q[-2] = '{1}; q[-1] = '{2, 3};
             foreach (q[i, j]) n = 10 * n + i + 3;
             return n;
           endfunction
           function automatic int fixed_descending();
             int a[1:0][]; int n = 0;
             a[1] = new[1]; a[0] = new[2];
             foreach (a[i, j]) n = 10 * n + i + 1;
             return n;
           endfunction
           function automatic int fixed_middle();
             int a[][3:2][]; int n = 0;
             a = new[2];
             a[0][3] = new[1]; a[0][2] = new[2]; a[1][3] = new[3];
             foreach (a[i, j, k]) n = 10 * n + i * 3 + j - 1;
             return n;
           endfunction
           function automatic int queue_rows();
             int q[$][$]; int t[$]; int n = 0; int s = 0;
             t = '{1, 2}; q.push_back(t);
             t = '{1, 2, 3}; q.push_back(t);
             foreach (q[i, j]) begin n++; q[i][j] = 10 * i + j; end
             foreach (q[i, j]) s += q[i][j];
             return 1000 * n + s;
           endfunction
           function automatic int fixed_inner();
             int d[][3]; int n = 0; int s = 0;
             d = new[2];
             foreach (d[i, j]) begin n++; d[i][j] = 10 * i + j; end
             foreach (d[i, j]) s += d[i][j];
             return 100 * n + s;
           endfunction
           function automatic int three_levels();
             int d[][][]; int n = 0; int s = 0;
             d = new[2];
             foreach (d[i]) begin d[i] = new[2]; foreach (d[i][k]) d[i][k] = new[k + 1]; end
             foreach (d[i, j, k]) begin n++; d[i][j][k] = 100 * i + 10 * j + k; end
             foreach (d[i, j, k]) s += d[i][j][k];
             return 1000 * n + s;
           endfunction
           function automatic int of_member();
             rows_t h; int n = 0; int s = 0;
             h.d = new[2];
             foreach (h.d[i]) h.d[i] = new[i + 2];
             foreach (h.d[i, j]) begin n++; h.d[i][j] = 10 * i + j; end
             foreach (h.d[i, j]) s += h.d[i][j];
             return 100 * n + s;
           endfunction
           function automatic int over_argument(input int a[][]);
             int n = 0; int s = 0;
             foreach (a[i, j]) begin n++; a[i][j] = 10 * i + j; end
             foreach (a[i, j]) s += a[i][j];
             return 100 * n + s;
           endfunction
           function automatic int of_constant();
             int n = 0; int s = 0;
             foreach (A[i, j]) begin n++; s = s * 10 + A[i][j]; end
             return 100 * n + s;
           endfunction
           function automatic int keyed_outer();
             int a[int][]; int n = 0; int s = 0;
             a[5] = '{1, 2};
             a[2] = '{3};
             foreach (a[i, j]) begin n++; s = s * 100 + 10 * i + j; end
             return 100 * n + s;
           endfunction
           function automatic int none();
             int d[][]; int n = 7;
             foreach (d[i, j]) n++;
             return n;
           endfunction
           function automatic int empty_rows();
             int d[][]; int n = 7;
             d = new[3];
             foreach (d[i, j]) n++;
             return n;
           endfunction
           function automatic int resized_before();
             int d[][]; int n = 0;
             d = new[3];
             foreach (d[i]) d[i] = new[2];
             foreach (d[i, j]) begin n++; if (i == 0 && j == 0) d[1] = new[4]; end
             return n;
           endfunction
           function automatic int bound_at_start();
             int d[][]; int n = 0;
             d = new[3];
             foreach (d[i]) d[i] = new[2];
             foreach (d[i, j]) begin n++; if (j == 0) d[i] = new[5]; end
             return n;
           endfunction
           function automatic int outer_replaced();
             int d[][]; int n = 0;
             d = new[3];
             foreach (d[i]) d[i] = new[2];
             foreach (d[i, j]) begin n++; if (i == 0 && j == 0) d = new[1]; end
             return n;
           endfunction
           function automatic int assigned_variable();
             int d[][]; int n = 0;
             d = new[3];
             foreach (d[i]) d[i] = new[5];
             foreach (d[i, j]) begin n++; if (j == 1) j = 3; end
             return n;
           endfunction
           function automatic int leaves();
             int d[][]; int n = 0;
             d = new[3];
             foreach (d[i]) d[i] = new[3];
             foreach (d[i, j]) begin
               if (j == 1) continue;
               if (i == 1) break;
               n++;
             end
             return n;
           endfunction
           function automatic int leaves_with_return();
             int d[][]; int n = 0;
             d = new[3];
             foreach (d[i]) d[i] = new[3];
             foreach (d[i, j]) begin
               n++;
               if (10 * i + j == 21) return 100 + n;
             end
             return n;
           endfunction
           function automatic int untaken(input int c);
             int d[][]; int n = 0;
             d = new[2];
             foreach (d[i]) d[i] = new[2];
             if (c) foreach (d[i, j]) n += d[i][j];
             return n;
           endfunction
           function automatic int fixed_queue();
             int q[2][$]; int n = 0; int s = 0;
             foreach (q[i]) q[i] = '{1, 2, 3, 4};
             q[1].delete();
             foreach (q[i, j]) begin n++; q[i][j] = 10 * i + j; end
             foreach (q[i, j]) s += q[i][j];
             return 100 * n + s;
           endfunction
           function automatic int dyn_queue();
             int d[][$]; int n = 0; int s = 0;
             d = new[2];
             d[0] = '{1, 2};
             d[1] = '{1, 2, 3};
             foreach (d[i, j]) begin n++; d[i][j] = 10 * i + j; end
             foreach (d[i, j]) s += d[i][j];
             return 100 * n + s;
           endfunction
           function automatic int packed_after();
             logic [3:0] d[][]; int n = 0;
             d = new[2];
             foreach (d[i]) d[i] = new[i + 1];
             foreach (d[i, j, k]) n++;
             return n;
           endfunction"#;

/// An associative array in a dimension after the first the loop variables
/// of a `foreach` name, and the functions that iterate its keys (IEEE
/// 1800-2017 §12.7.5, §7.8). A function that reads the elements gives
/// their digits in the order their keys are visited, or `10 * i + j` for
/// each; `passes` counts them. `negative_keys`, `negative_bytes` and
/// `deleted` are compared with nothing: Verilator orders the negative keys
/// of an associative array after its other keys, and ends a loop over the
/// keys after a pass that deletes an entry.
pub const NESTED_KEYS: &str = r#"typedef enum { E1, E2, E3 } e_t;
           typedef struct { int a[2][string]; } keys_t;
           typedef int row_t[string];
           function automatic int passes();
             int a[2][string]; int n = 0;
             a[0]["x"] = 1; a[0]["y"] = 2; a[1]["z"] = 3;
             foreach (a[i, j]) n++;
             return n;
           endfunction
           function automatic int read();
             int a[2][string]; int n = 0;
             a[0]["x"] = 1; a[0]["y"] = 2; a[1]["z"] = 3;
             foreach (a[i, j]) n = n * 10 + a[i][j];
             return n;
           endfunction
           function automatic int written();
             int a[2][string]; int n = 0;
             a[0]["x"] = 1; a[0]["y"] = 2; a[1]["z"] = 3;
             foreach (a[i, j]) a[i][j] = 10 * i + a[i][j];
             foreach (a[i, j]) n = n * 100 + a[i][j];
             return n;
           endfunction
           function automatic int fixed_offset();
             int a[4:5][string]; int n = 0;
             a[4]["y"] = 2; a[5]["x"] = 1;
             foreach (a[i, j]) n = n * 100 + 10 * i + a[i][j];
             return n;
           endfunction
           function automatic int queue_rows();
             int a[$][string]; int r[string]; int n = 0;
             r["x"] = 1; r["y"] = 2; a.push_back(r);
             r.delete(); r["z"] = 3; a.push_back(r);
             foreach (a[i, j]) n = n * 10 + a[i][j];
             return n;
           endfunction
           function automatic int dynamic_rows();
             int a[][string]; int r[string]; int n = 0;
             a = new[2];
             r["z"] = 9; a[1] = r;
             r.delete(); r["a"] = 1; r["b"] = 2; a[0] = r;
             foreach (a[i, j]) n = n * 10 + a[i][j];
             return n;
           endfunction
           function automatic int keyed_outer();
             int a[string][string]; int n = 0;
             a["k"]["b"] = 2; a["k"]["a"] = 1; a["m"]["c"] = 3;
             foreach (a[i, j]) n = n * 10 + a[i][j];
             return n;
           endfunction
           function automatic int three_levels();
             int a[2][2][string]; int n = 0;
             a[1][0]["z"] = 9; a[0][1]["a"] = 1; a[0][1]["b"] = 2;
             foreach (a[i, j, k]) n = n * 10 + a[i][j][k];
             return n;
           endfunction
           function automatic int middle();
             int a[string][2][int]; int n = 0;
             a["k"][0][5] = 5; a["k"][1][2] = 2; a["k"][1][7] = 7;
             foreach (a[i, j, k]) n = n * 10 + a[i][j][k];
             return n;
           endfunction
           function automatic int packed_after();
             logic [3:0] a[2][string]; int n = 0;
             a[1]["z"] = 4'b1010;
             foreach (a[i, j, k]) n = n * 10 + a[i][j][k];
             return n;
           endfunction
           function automatic int string_keys();
             int a[2][string]; int n = 0; string t = "";
             a[0]["yy"] = 2; a[0]["a"] = 1;
             foreach (a[i, j]) begin n = n * 10 + j.len(); t = {t, j}; end
             return n * 10 + t.len();
           endfunction
           function automatic int int_keys();
             int a[2][int]; int n = 0;
             a[0][30] = 3; a[0][3] = 1; a[1][100] = 5; a[1][7] = 7;
             foreach (a[i, j]) n = n * 10 + a[i][j];
             return n;
           endfunction
           function automatic int byte_keys();
             int a[2][byte]; int n = 0;
             a[1][100] = 5; a[1][7] = 7; a[1][2] = 2;
             foreach (a[i, j]) n = n * 10 + a[i][j];
             return n;
           endfunction
           function automatic int enum_keys();
             int a[2][e_t]; int n = 0;
             a[1][E3] = 3; a[1][E1] = 1;
             foreach (a[i, j]) n = n * 10 + a[i][j];
             return n;
           endfunction
           function automatic int negative_keys();
             int a[2][int]; int n = 0;
             a[0][-9] = 9; a[0][-1] = 1; a[0][7] = 7; a[1][0] = 0; a[1][-5] = 5;
             foreach (a[i, j]) n = n * 100 + j + 10;
             return n;
           endfunction
           function automatic int negative_bytes();
             int a[2][byte]; int n = 0;
             a[1][-56] = 5; a[1][7] = 7; a[1][2] = 2;
             foreach (a[i, j]) n = n * 10 + a[i][j];
             return n;
           endfunction
           function automatic int of_member();
             keys_t s; int n = 0;
             s.a[0]["x"] = 1; s.a[1]["y"] = 2;
             foreach (s.a[i, j]) n = n * 10 + s.a[i][j];
             return n;
           endfunction
           function automatic int over_argument(input int a[2][string]);
             int n = 0;
             foreach (a[i, j]) n = n * 10 + a[i][j];
             return n;
           endfunction
           function automatic int through_call();
             int a[2][string];
             a[1]["z"] = 3; a[0]["x"] = 1;
             return over_argument(a) * 10 + a[1].num();
           endfunction
           function automatic int of_element();
             int holder[2][2][string]; int n = 0;
             holder[1][0]["z"] = 9; holder[1][1]["a"] = 1; holder[1][1]["b"] = 2;
             foreach (holder[1][i, j]) n = n * 10 + holder[1][i][j];
             return n;
           endfunction
           function automatic int through_typedef();
             row_t a[2]; int n = 0;
             a[0]["y"] = 2; a[0]["x"] = 1; a[1]["z"] = 3;
             foreach (a[i, j]) n = n * 10 + a[i][j];
             return n;
           endfunction
           function automatic int none();
             int a[2][string]; int n = 7;
             foreach (a[i, j]) n++;
             return n;
           endfunction
           function automatic int some_empty();
             int a[3][string]; int n = 0;
             a[0]["z"] = 3; a[2]["a"] = 1;
             foreach (a[i, j]) n = n * 10 + a[i][j];
             return n;
           endfunction
           function automatic int leaves();
             int a[2][int]; int n = 0;
             a[0][1] = 1; a[0][2] = 2; a[0][3] = 3; a[1][1] = 11; a[1][2] = 12; a[1][3] = 13;
             foreach (a[i, j]) begin
               if (j == 2) continue;
               if (i == 1) break;
               n = n * 10 + a[i][j];
             end
             return n;
           endfunction
           function automatic int leaves_with_return();
             int a[2][int]; int n = 0;
             a[0][1] = 1; a[0][2] = 2; a[1][3] = 3;
             foreach (a[i, j]) begin
               n++;
               if (10 * i + j == 13) return 100 + n;
             end
             return n;
           endfunction
           function automatic int assigned_variable();
             int a[2][int]; int n = 0;
             a[0][1] = 1; a[0][2] = 2; a[1][3] = 3;
             foreach (a[i, j]) begin n = n * 10 + j; if (j == 1) j = 5; end
             return n;
           endfunction
           function automatic int shadowed();
             int a[2][int]; int j = 7; int n = 0;
             a[0][1] = 1; a[1][2] = 2;
             foreach (a[i, j]) n = n * 10 + j;
             return n * 10 + j;
           endfunction
           function automatic int shadowed_selector(input bit outer);
             int a[2][1][bit]; bit p = outer; int n = 0;
             a[0][0][0] = 1; a[1][0][1] = 1;
             foreach (a[p][i, p]) n += 1 + p;
             return n * 10 + p;
           endfunction
           function automatic int shadowed_selector_rows();
             int a[2][2][bit]; bit p = 0; int n = 0;
             a[0][0][1] = 1; a[0][1][0] = 1;
             a[1][0][0] = 1; a[1][1][1] = 1;
             foreach (a[p][i, p]) n = n * 10 + 2 + p;
             return n;
           endfunction
           function automatic int selector_without_outer();
             int a[2][1][bit]; int n = 0;
             a[0][0][0] = 1; a[1][0][1] = 1;
             foreach (a[p][i, p]) n += 1 + p;
             return n;
           endfunction
           function automatic int string_selector();
             int a[string][1][string]; int p = 5; int n = 0;
             a[""][0]["xx"] = 1;
             foreach (a[p][i, p]) n += p.len();
             return n * 10 + p;
           endfunction
           function automatic int deleted();
             int a[1][int]; int n = 0;
             a[0][1] = 1; a[0][2] = 2; a[0][3] = 3; a[0][4] = 4;
             foreach (a[i, j]) begin if (j == 2) a[i].delete(3); n = n * 100 + j * 10 + a[i][j]; end
             return n;
           endfunction
           function automatic int added_before();
             int a[2][int]; int n = 0;
             a[0][1] = 1;
             foreach (a[i, j]) begin n = n * 10 + a[i][j]; if (i == 0) a[1][j + 5] = 9; end
             return n;
           endfunction
           function automatic int added_inside();
             int a[1][int]; int n = 0;
             a[0][1] = 1;
             foreach (a[i, j]) begin n = n * 10 + a[i][j]; if (j == 1) a[i][2] = 9; end
             return n * 10 + a[0].num();
           endfunction
           function automatic int untaken(input int c);
             int a[2][string]; int n = 0;
             if (c) foreach (a[i, j]) n += a[i][j];
             return n;
           endfunction"#;
