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
pub fn expr(_scope: &MapScope, text: &str) -> SyntaxNode {
    expr_in(Language::Verilog2005, text)
}

/// The `EXPR` node of `text`, read as IEEE 1800.
pub fn expr_sv(_scope: &MapScope, text: &str) -> SyntaxNode {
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
    let node = expr(scope, text);
    with_scope(scope, &mut Diagnostics::new(), |evaluator| {
        evaluator.type_of(&node)
    })
}

/// The self-determined type of `text` read as IEEE 1800.
pub fn typed_sv(scope: &MapScope, text: &str) -> DataType {
    let node = expr_sv(scope, text);
    with_scope(scope, &mut Diagnostics::new(), |evaluator| {
        evaluator.type_of(&node)
    })
}

/// The self-determined type of `text`, with the diagnostics it reports.
pub fn typed_diags(scope: &MapScope, text: &str, diagnostics: &mut Diagnostics) -> DataType {
    let node = expr(scope, text);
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
    evaluate(scope, &expr(scope, text), None, text)
}

/// The value of the constant expression `text` read as IEEE 1800.
pub fn eval_sv(scope: &MapScope, text: &str) -> Value {
    evaluate(scope, &expr_sv(scope, text), None, text)
}

/// The value of `text` read as IEEE 1800, if it has one, with the
/// diagnostics the evaluation reports.
pub fn eval_sv_diags(scope: &MapScope, text: &str, diagnostics: &mut Diagnostics) -> Option<Value> {
    let node = expr_sv(scope, text);
    with_scope(scope, diagnostics, |evaluator| {
        evaluator.evaluate(&node, None)
    })
}

/// The value of `text` assigned to a target declared `target`, a
/// declaration without its `;`, as in `reg [15:0] u`.
pub fn eval_in(scope: &MapScope, text: &str, target: &str) -> Value {
    let node = value_expression(Language::Verilog2005, text, |text| {
        format!("module m;\n{target} = {text};\nendmodule\n")
    });
    let item = declaration(Language::Verilog2005, target);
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

/// The value of `text` evaluated in a context of `width` bits and `sign`.
pub fn value_of(scope: &MapScope, text: &str, width: u32, sign: Sign) -> String {
    evaluate(
        scope,
        &expr(scope, text),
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
        Value::Array(_) | Value::Struct(_) => value.to_string(),
    }
}

/// The value of `text` assigned to a target declared `target` (without its
/// `;`), read as IEEE 1800.
pub fn eval_in_sv(scope: &MapScope, text: &str, target: &str) -> Value {
    let node = value_expression(Language::SystemVerilog, text, |text| {
        format!("module m;\n{target} = {text};\nendmodule\n")
    });
    let item = declaration(Language::SystemVerilog, target);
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

/// The `EXPR` node of `text` read as IEEE 1800, with every diagnostic it
/// reports: the type it has when it is not an error, and the messages.
pub fn typed_sv_diags(scope: &MapScope, text: &str, diagnostics: &mut Diagnostics) -> DataType {
    let node = expr_sv(scope, text);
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
