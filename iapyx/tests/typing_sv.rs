//! The rules of IEEE 1800-2017 that Verilog-2005 does not have, one test per
//! rule: the integer atom types and two-state values (§6.3), the packed
//! structs, unions and enums (§7.2, §7.3, §6.19), typedefs (§6.18), unpacked
//! arrays and their query functions (§7.4 to §7.10, §20.7), the assignment
//! patterns that give array and struct constants their values (§10.9),
//! unbased literals (§5.7.1), time literals (§5.8), casts (§6.24), `inside` (§11.4.13), the
//! streaming concatenation (§11.4.14), the logical implication (§11.4.7),
//! wildcard equality (§11.4.4), and what a constant function may be in
//! IEEE 1800 (§13.4). The rows of `docs/typing-coverage.md` name these
//! tests.

#[path = "typing_common/mod.rs"]
mod common;

use common::{
    declared_in, eval, eval_in_sv, eval_sv, eval_sv_diags, expr_sv, hex, scope_of, scope_of_sv,
    typed_diags, typed_sv, typed_sv_diags, ARRAY_METHODS, ASSOCIATIVE_ITERATORS,
};
use iapyx::typing::{
    ArrayDimension, ArrayType, Binding, DataType, Diagnostics, ElementType, EnumName, EnumType,
    Evaluator, MapScope, Member, Options, PackedArrayType, Range, Sign, StructType, Value,
    VectorType,
};
use iapyx_syntax::Language;
use iapyx_value::Vec4;

fn vector(element: ElementType, sign: Sign, dims: &[Range]) -> DataType {
    DataType::Vector(VectorType {
        element,
        sign,
        dims: dims.to_vec(),
    })
}

// ---- data types (IEEE 1800-2017 §6.3, §6.18) -----------------------------------

/// The integer atom types have their fixed widths and signedness, `bit` and
/// `logic` are one bit, and a signing after an atom type overrides its own.
#[test]
fn integer_atom_types_have_their_widths_and_signs() {
    let scope = scope_of_sv(
        "byte b; shortint s; int i; longint l; integer n; time t; bit k; logic v; int unsigned u; \
         longint unsigned lu; byte signed sb; logic [7:0] byte_sized; int [1:0] pair;",
    );
    let ty = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    assert_eq!(ty("b"), vector(ElementType::Byte, Sign::Signed, &[]));
    assert_eq!(ty("s"), vector(ElementType::Shortint, Sign::Signed, &[]));
    assert_eq!(ty("i"), DataType::int());
    assert_eq!(ty("l"), vector(ElementType::Longint, Sign::Signed, &[]));
    assert_eq!(ty("n"), DataType::integer());
    assert_eq!(ty("t"), DataType::time());
    assert_eq!(ty("k"), DataType::bit());
    assert_eq!(ty("v"), DataType::logic());
    assert_eq!(ty("u"), vector(ElementType::Int, Sign::Unsigned, &[]));
    assert_eq!(ty("lu"), vector(ElementType::Longint, Sign::Unsigned, &[]));
    assert_eq!(ty("sb"), ty("b"));
    assert_eq!(ty("byte_sized"), DataType::vector(8, Sign::Unsigned));
    assert_eq!(
        ty("pair"),
        vector(ElementType::Int, Sign::Signed, &[Range::new(1, 0)])
    );
    assert_eq!(ty("i").bit_width(), Some(32));
    assert_eq!(ty("l").bit_width(), Some(64));
    assert_eq!(ty("t").to_string(), "time");
    assert_eq!(ty("u").to_string(), "int unsigned");
    assert_eq!(ty("pair").to_string(), "int [1:0]");
    assert_eq!(typed_sv(&scope, "k + v"), DataType::logic());
    // The result of an operator over two-state operands is two-state, and
    // over a two-state and a four-state operand four-state.
    assert_eq!(
        typed_sv(&scope, "b + s"),
        vector(ElementType::Bit, Sign::Signed, &[Range::new(15, 0)])
    );
    assert_eq!(
        typed_sv(&scope, "u + i"),
        vector(ElementType::Bit, Sign::Unsigned, &[Range::new(31, 0)])
    );
}

#[test]
fn type_references_use_the_operand_type_without_reading_its_value() {
    let scope = scope_of_sv(
        "bit signed [2:6] sample; logic signed [7:0] offset; int index; \
         typedef type(sample) sample_t; localparam sample_t P = '1; \
         var type(sample + offset) sum; var type(sample[index]) selected; \
         var type(\"abc\") literal; string text; var type(text) copy; \
         var type(logic signed [4:1]) nibble; var type(sample_t) copied; \
         wire type(nibble) line; localparam type T = type(sample_t [3:2]); T rows; \
         function automatic byte unused(input int n); return $random; endfunction \
         var type(unused(index)) result; var type(type(nibble)) nested;",
    );
    let ty = |name: &str| scope.get(name).unwrap().ty().unwrap();
    assert_eq!(ty("P"), ty("sample"));
    assert_eq!(ty("copied"), ty("sample"));
    assert_eq!(eval_sv(&scope, "P").to_i128(), Some(-1));
    assert_eq!(*ty("sum"), DataType::vector(8, Sign::Signed));
    assert_eq!(*ty("selected"), DataType::bit());
    assert_eq!(ty("literal").bit_width(), Some(24));
    assert_eq!(*ty("copy"), DataType::String);
    assert_eq!(
        *ty("nibble"),
        vector(ElementType::Logic, Sign::Signed, &[Range::new(4, 1)])
    );
    assert_eq!(ty("line"), ty("nibble"));
    assert_eq!(ty("nested"), ty("nibble"));
    assert_eq!(eval_sv(&scope, "$left(type(sample))").to_i128(), Some(2));
    assert_eq!(eval_sv(&scope, "$left(rows)").to_i128(), Some(3));
    assert_eq!(eval_sv(&scope, "$right(rows, 2)").to_i128(), Some(6));
    assert_eq!(ty("result").bit_width(), Some(8));
    assert_eq!(eval_sv(&scope, "type(sample)'(63)").to_i128(), Some(-1));
}

#[test]
fn type_references_preserve_array_bounds_members_and_enum_identity() {
    let scope = scope_of_sv(
        "typedef enum bit [1:0] { OFF, ON } state_t; \
         typedef struct { state_t state; int x; } cell_t; cell_t cells[4:2]; \
         typedef type(cells) array_t; localparam array_t A = '{'{ON, 1}, '{OFF, 2}, '{ON, 3}}; \
         int i; var type(cells[i]) item; localparam type(item.state) S = ON; \
         int queue[$]; var type(queue) copy; \
         function automatic int f(); var type(cells[i].state) s = ON; return s; endfunction \
         localparam P = f();",
    );
    let ty = |name: &str| scope.get(name).unwrap().ty().unwrap();
    assert_eq!(ty("cells"), ty("A"));
    assert_eq!(ty("queue"), ty("copy"));
    assert_eq!(ty("S"), ty("ON"));
    assert_eq!(eval_sv(&scope, "$left(A)").to_i128(), Some(4));
    assert_eq!(eval_sv(&scope, "A[2].x").to_i128(), Some(3));
    assert_eq!(eval_sv(&scope, "P").to_i128(), Some(1));
}

#[test]
fn a_type_reference_distinguishes_scope_resolution_from_hierarchy() {
    struct Scope;
    impl iapyx::typing::Resolver for Scope {
        fn lookup(&self, path: &[&str]) -> Option<Binding> {
            (path == ["p", "N"]).then(|| Binding::variable(DataType::int()))
        }
    }
    let mut diagnostics = Diagnostics::new();
    let mut evaluator = Evaluator::new(&Scope, &mut diagnostics);
    assert_eq!(
        evaluator.type_of(&expr_sv("type(p::N)'(1)")),
        DataType::int()
    );
    assert_eq!(
        evaluator.type_of(&expr_sv("type(p.N)'(1)")),
        DataType::Error
    );
    assert_eq!(diagnostics.errors().len(), 1);
    assert!(diagnostics.errors()[0].message.contains("hierarchical"));
}

/// A hierarchical name is no operand of a constant expression (IEEE 1800-2017
/// §6.20.2, §11.2.1). Where the scope reads a receiver through the
/// hierarchy, as an instance is read, a member of it is an error at the
/// name, in a taken arm and in an untaken one, in an operand, in a
/// concatenation and in an argument of a constant function. The scope binds
/// such a receiver as a variable of no type, and neither the variable rule
/// nor the rule of a constant function is reported for it.
#[test]
fn a_hierarchical_receiver_is_reported_as_a_hierarchical_name() {
    use iapyx::typing::scope::{ConstantName, FunctionReturnTypes};
    use iapyx::typing::Resolver;
    struct Scope(MapScope);
    impl Resolver for Scope {
        fn lookup(&self, path: &[&str]) -> Option<Binding> {
            (path == ["u"])
                .then(|| Binding::variable(DataType::Error))
                .or_else(|| self.0.lookup(path))
        }
        fn constant_name(&self, name: &str) -> ConstantName {
            if name == "u" {
                ConstantName::Other
            } else {
                self.0.constant_name(name)
            }
        }
        fn function(&self, path: &[&str]) -> Option<iapyx_syntax::ast::FunctionDecl> {
            // Even a known function cannot be called through an instance
            // in a constant expression.
            match path {
                ["u", "f"] => self.0.function(&["f"]),
                _ => self.0.function(path),
            }
        }
        fn function_return_types(&self) -> Option<&FunctionReturnTypes> {
            self.0.function_return_types()
        }
        fn is_hierarchical_receiver(&self, name: &str) -> bool {
            name == "u"
        }
    }
    let scope = Scope(scope_of_sv(
        "function automatic int f(input int a); return a; endfunction",
    ));
    for (expression, path) in [
        ("u.P", "u.P"),
        ("1 ? 42 : u.P", "u.P"),
        ("{u.P}", "u.P"),
        ("1 ? 42 : {u.P}", "u.P"),
        ("f(u.P)", "u.P"),
        ("1 ? 42 : f(u.P)", "u.P"),
        ("u.f(1)", "u.f"),
        ("1 ? 42 : u.f(1)", "u.f"),
    ] {
        let source = format!("module m;\nwire w = {expression};\nendmodule\n");
        let mut diagnostics = Diagnostics::new();
        let mut evaluator = Evaluator::new(&scope, &mut diagnostics);
        evaluator.evaluate(&expr_sv(expression), None);
        let errors = diagnostics.errors();
        assert_eq!(
            errors.len(),
            1,
            "{expression}: {:?}",
            diagnostics.messages()
        );
        let (start, end) = errors[0].range.as_usize();
        assert_eq!(&source[start..end], path, "{expression}");
        assert_eq!(
            errors[0].message,
            format!(
                "`{path}` is a hierarchical name: a constant expression reads none \
                 (IEEE 1800-2017 §6.20.2, §11.2.1)"
            ),
            "{expression}"
        );
    }
    // A receiver the scope does not read through the hierarchy keeps the
    // rule of its own declaration: a variable of a type is one, and a
    // member it does not have is reported by that type.
    let scope = Scope(scope_of_sv("int v;"));
    let mut diagnostics = Diagnostics::new();
    let ty = Evaluator::new(&scope, &mut diagnostics).type_of(&expr_sv("1 ? 42 : {v.x}"));
    assert_eq!(ty, DataType::Error);
    assert_eq!(diagnostics.messages(), ["`int` has no member `x`"]);
}

/// A select of a value whose type is none adds no report of its own: the
/// read that gave the type its `error` reported already, and no diagnostic
/// names that placeholder as the receiver of a member or of a bit.
#[test]
fn a_select_of_a_receiver_of_no_type_names_no_placeholder() {
    let mut scope = scope_of_sv("localparam P = 1;");
    scope.insert("broken", Binding::variable(DataType::Error));
    for expression in [
        "1 ? 42 : broken.x",
        "1 ? 42 : {broken.x}",
        "1 ? 42 : broken[0]",
        "1 ? 42 : {broken[0]}",
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, expression, &mut diagnostics),
            DataType::Error,
            "{expression}"
        );
        assert!(
            diagnostics.is_empty(),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }
    // A value read of the variable still reports the variable.
    let mut diagnostics = Diagnostics::new();
    assert_eq!(eval_sv_diags(&scope, "{broken.x}", &mut diagnostics), None);
    assert_eq!(diagnostics.messages().len(), 1);
    assert!(diagnostics.messages()[0].starts_with("`broken` is a variable"));
}

/// `type(a) == type(b)` and `type(a) != type(b)` give one `bit` by the
/// matching rules of IEEE 1800-2017 §6.22.1 (§6.23): `1` when the two types
/// match as a type key of an assignment pattern matches a slot, and `0`
/// when they do not.
#[test]
fn type_references_compare_by_the_matching_rules() {
    let scope = scope_of_sv(
        "int i; int unsigned u; integer n; time t; longint l; bit [7:0] bw; \
         bit signed [31:0] sb; bit [31:0] b; logic signed [31:0] ls; logic [7:0] l8; \
         logic [3:0][7:0] p; logic [31:0] p32; \
         real r; realtime rt; shortreal sr; string s; chandle ch; \
         typedef struct { int a; byte b; } s_t; typedef struct { int a; byte b; } s2_t; typedef s_t s3_t; \
         s_t x; s2_t y; s3_t z; \
         typedef enum { A, B } e_t; typedef enum { C, D } f_t; typedef e_t g_t; e_t e; f_t fh; g_t gg; \
         typedef logic [7:0] t1_t; typedef logic [7:0] t2_t; typedef t1_t t3_t; t1_t v1; t2_t v2; t3_t v3; \
         int a2[2]; int a02[0:1]; int a20[1:0]; int a3[3]; byte b2[2]; int a23[2][3]; int a32[3][2]; \
         typedef int row_t[3]; row_t ra[2]; int ad[]; int bd[]; int q[$]; int rq[$:4]; \
         int aa[string]; int ab[string]; int ax[*];",
    );
    let same = |text: &str| eval_sv(&scope, text).to_i128();
    for text in [
        "type(i) == type(int)",
        "type(i) == type(sb)",
        "type(u) == type(b)",
        "type(b) == type(u)",
        "type(b) == type(bit [31:0])",
        "type(l8) == type(logic [7:0])",
        "type(p) == type(logic [3:0][7:0])",
        "type(r) == type(realtime)",
        "type(s) == type(string)",
        "type(x) == type(z)",
        "type(x) == type(s_t)",
        "type(e) == type(gg)",
        "type(e) == type(e_t)",
        "type(v1) == type(v2)",
        "type(v1) == type(v3)",
        "type(a2) == type(a02)",
        "type(ra) == type(a23)",
        "type(ad) == type(bd)",
        "type(q) == type(rq)",
        "type(aa) == type(ab)",
        "type(ch) == type(chandle)",
        "type(l) == type(bit signed [63:0])",
        "type(t) == type(time)",
        "type(logic signed [6:2]) == type(logic signed [6:2])",
    ] {
        assert_eq!(same(text), Some(1), "`{text}`");
    }
    for text in [
        "type(i) == type(n)",
        "type(i) == type(ls)",
        "type(sb) == type(bit signed [0:31])",
        "type(b) == type(i)",
        "type(t) == type(bit unsigned [63:0])",
        "type(p) == type(p32)",
        "type(l8) == type(logic signed [7:0])",
        "type(r) == type(sr)",
        "type(r) == type(i)",
        "type(x) == type(y)",
        "type(e) == type(fh)",
        "type(x) == type(e)",
        "type(a2) == type(a20)",
        "type(a2) == type(a3)",
        "type(a2) == type(b2)",
        "type(a23) == type(a32)",
        "type(a2) == type(ad)",
        "type(q) == type(ad)",
        "type(aa) == type(ax)",
        "type(ch) == type(i)",
        "type(logic signed [6:2]) == type(logic [5:0])",
    ] {
        assert_eq!(same(text), Some(0), "`{text}`");
    }
    // `!=` is the other way round, and the result is one `bit`.
    assert_eq!(same("type(i) != type(n)"), Some(1));
    assert_eq!(same("type(i) != type(int)"), Some(0));
    assert_eq!(typed_sv(&scope, "type(i) == type(int)"), DataType::bit());
    assert_eq!(typed_sv(&scope, "type(i) != type(int)"), DataType::bit());
    assert_eq!(same("type(type(i) == type(int)) == type(bit)"), Some(1));
    assert_eq!(same("type(type(i) == type(int)) == type(logic)"), Some(0));
    assert_eq!(same("type(type(i) != type(int)) == type(bit)"), Some(1));
    // Grouping parentheses change nothing.
    assert_eq!(same("(type(i)) == (type(int))"), Some(1));
    assert_eq!(same("(type(n)) != type(int)"), Some(1));
    // A number literal is of a four-state type whatever its digits (§5.7),
    // so a sum with one is four-state where Verilator 5.054 gives `bit`.
    assert_eq!(same("type(bw + 8'd0) == type(logic [7:0])"), Some(1));
    assert_eq!(same("type(bw + 8'd0) == type(bit [7:0])"), Some(0));
    assert_eq!(same("type(bw + bw) == type(bit [7:0])"), Some(1));
}

#[test]
fn type_comparisons_preserve_function_return_declarations() {
    let scope = scope_of_sv(
        "function automatic struct packed { bit b; } f(); return '0; endfunction \
         function automatic struct packed { bit b; } g(); return '0; endfunction \
         function automatic union packed { bit b; } u(); return '0; endfunction \
         function automatic enum { E } e(); return E; endfunction \
         typedef type(f()) result_t;",
    );
    for (expr, expected) in [
        ("type(f()) == type(f())", 1),
        ("type(u()) == type(u())", 1),
        ("type(e()) == type(e())", 1),
        ("type(f()) == type(g())", 0),
        ("type(result_t) == type(f())", 1),
    ] {
        assert_eq!(eval_sv(&scope, expr).to_i128(), Some(expected), "{expr}");
    }
}

#[test]
fn type_comparisons_count_grouping_towards_expression_depth() {
    let scope = scope_of_sv("int i;");
    for (expr, needed) in [
        ("(((type(int)))) == type(int)", 5),
        ("type(int) != ((type(bit)))", 4),
        ("(type(i)) == type(int)", 4),
    ] {
        let node = expr_sv(expr);
        for limit in [2, needed - 1, needed] {
            let options = Options {
                max_depth: limit,
                ..Options::default()
            };
            let mut diagnostics = Diagnostics::new();
            let value =
                Evaluator::with_options(&scope, &mut diagnostics, options).evaluate(&node, None);
            if limit == needed {
                assert_eq!(value.and_then(|v| v.to_i128()), Some(1), "{expr}");
                assert!(diagnostics.messages().is_empty());
            } else {
                assert_eq!(value, None, "{expr} at depth {limit}");
                assert_eq!(
                    diagnostics.messages(),
                    [format!("the expression nests deeper than {limit} levels")]
                );
            }
        }
    }
}

/// A type comparison takes the type of each operand and reads no value: a
/// variable, a call that is not made and a data type stand as its operand,
/// here and in a constant function. It stands in a constant expression as
/// one `bit` does (IEEE 1800-2017 §6.23).
#[test]
fn a_type_comparison_reads_no_value_and_stands_in_a_constant_expression() {
    let scope = scope_of_sv(
        "int i; int j; typedef logic [7:0] byte_t; \
         function automatic int reads(); return i; endfunction \
         function automatic int f(input int n); int k; logic [7:0] m; \
         if (type(k) == type(int)) k += 1; \
         if (type(m) != type(int)) k += 2; \
         return (type(i) == type(int)) ? k + 10 : k + 20; endfunction \
         localparam A = type(i) == type(j); \
         localparam B = (type(i) != type(byte_t)) ? 5 : 6; \
         localparam C = (type(i) == type(int)) + 3; \
         localparam [7:0] D = type(i) == type(int); \
         localparam E = f(0); \
         localparam F = $bits(type(i) == type(int)); \
         int V = type(i) == type(int);",
    );
    let value = |name: &str| eval_sv(&scope, name).to_i128();
    assert_eq!(value("A"), Some(1));
    assert_eq!(value("B"), Some(5));
    assert_eq!(value("C"), Some(4));
    assert_eq!(value("D"), Some(1));
    assert_eq!(value("E"), Some(13));
    assert_eq!(value("F"), Some(1));
    // A call in the operand gives its return type and is not made: `reads`
    // would report reading the variable `i`.
    for text in [
        "type(reads()) == type(int)",
        "type(i[3:0]) == type(bit [3:0])",
        "type(i + j) == type(int)",
        "type(i == j) == type(bit)",
        "type(i + j) != type(logic [31:0])",
        "type(i[3:0]) != type(logic [3:0])",
    ] {
        let mut diagnostics = Diagnostics::new();
        let compared = eval_sv_diags(&scope, text, &mut diagnostics);
        assert_eq!(
            compared.map(|value| value.to_i128()),
            Some(Some(1)),
            "{text}"
        );
        assert!(
            diagnostics.messages().is_empty(),
            "{text}: {:?}",
            diagnostics.messages()
        );
    }
    assert_eq!(typed_sv(&scope, "type(i) == type(int)"), DataType::bit());
    assert_eq!(*scope.get("V").unwrap().ty().unwrap(), DataType::int());
}

/// A type reference is compared with another by `==` or `!=` (IEEE 1800-2017
/// §6.23): beside another operator it is an error at the type references,
/// beside an operand that is not a type reference an error at that operand,
/// and anywhere else in an expression an error at itself. An operand that
/// breaks a rule of §6.23 is reported there, once.
#[test]
fn a_type_reference_is_compared_with_another_by_equality_alone() {
    for (declarations, place, message) in [
        (
            "localparam P = type(i) == 3;",
            "3",
            "`3` is not a type reference: `type ( expression )` is compared with another by `==` or `!=`",
        ),
        (
            "localparam P = 3 == type(int);",
            "3",
            "`3` is not a type reference",
        ),
        (
            "localparam P = i == type(int);",
            "i",
            "`i` is not a type reference",
        ),
        (
            "localparam P = (type(i)) == (3);",
            "(3)",
            "`(3)` is not a type reference",
        ),
        (
            "localparam P = type(i) === type(int);",
            "type(i) === type(int)",
            "a type reference is compared with another by `==` or `!=`, not with `===`",
        ),
        (
            "localparam P = type(i) ==? type(int);",
            "type(i) ==? type(int)",
            "not with `==?`",
        ),
        (
            "localparam P = type(i) < type(int);",
            "type(i) < type(int)",
            "not with `<`",
        ),
        (
            "localparam P = type(i) && type(int);",
            "type(i) && type(int)",
            "not with `&&`",
        ),
        (
            "localparam P = type(i) + 1;",
            "type(i)",
            "not with `+`",
        ),
        (
            "localparam P = 1 + type(i);",
            "type(i)",
            "not with `+`",
        ),
        (
            "localparam P = !type(i);",
            "type(i)",
            "`type ( expression )` is a type, not a value",
        ),
        (
            "localparam P = type(i) ? 1 : 0;",
            "type(i)",
            "is a type, not a value",
        ),
        (
            "localparam P = type(i);",
            "type(i)",
            "is a type, not a value",
        ),
        (
            "localparam P = type(missing) == type(int);",
            "missing",
            "`missing` is not a name this scope knows",
        ),
        (
            "localparam P = type(i) == type(missing);",
            "missing",
            "`missing` is not a name this scope knows",
        ),
        (
            "typedef int T; localparam P = type(T[2]) == type(int);",
            "[2]",
            "range",
        ),
    ] {
        let source = format!("module m;\nint i;\n{declarations}\nendmodule\n");
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(scope.get("P").is_none(), "{declarations}");
        let errors = diagnostics.errors();
        assert_eq!(errors.len(), 1, "{declarations}: {:?}", diagnostics.messages());
        assert!(
            errors[0].message.contains(message),
            "{declarations}: {}",
            errors[0].message
        );
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        let range = errors[0].range;
        assert_eq!(
            &source[range.start.as_usize()..range.end.as_usize()],
            place,
            "{declarations}: {}",
            errors[0].message
        );
    }
    // In the body of a constant function the same rules hold.
    for (function, place, message) in [
        (
            "function automatic int f(); int k; return type(k) === type(int); endfunction",
            "type(k) === type(int)",
            "not with `===`",
        ),
        (
            "function automatic int f(); int k; return type(k) == 1; endfunction",
            "1",
            "is not a type reference",
        ),
    ] {
        let source = format!("module m;\n{function};\nlocalparam P = f();\nendmodule\n");
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{function}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(scope.get("P").is_none(), "{function}");
        let errors = diagnostics.errors();
        assert_eq!(errors.len(), 1, "{function}: {:?}", diagnostics.messages());
        assert!(
            errors[0].message.contains(message),
            "{function}: {}",
            errors[0].message
        );
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{function}"
        );
        let range = errors[0].range;
        assert_eq!(
            &source[range.start.as_usize()..range.end.as_usize()],
            place,
            "{function}"
        );
    }
}

#[test]
fn type_reference_errors_point_to_the_invalid_operand_or_declaration() {
    for (declarations, place, message) in [
        ("typedef type(missing) t;", "missing", "not a name"),
        ("typedef type(top.u.N + 1) t;", "top.u.N", "hierarchical"),
        ("typedef type(top.u.f()) t;", "top.u.f", "hierarchical"),
        ("int q[$]; typedef type(q[0]) t;", "[0]", "dynamic object"),
        (
            "int a[][2]; typedef type(a[1][0]) t;",
            "[1]",
            "dynamic object",
        ),
        (
            "int a[int]; typedef type(1 + a[2]) t;",
            "[2]",
            "dynamic object",
        ),
        ("typedef int T; typedef type(T[2]) bad;", "[2]", "range"),
        ("int x; type(x) y;", "type(x)", "requires `var`"),
    ] {
        let source = format!("module m; {declarations} endmodule");
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let errors = diagnostics.errors();
        assert_eq!(
            errors.len(),
            1,
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert!(errors[0].message.contains(message), "{:?}", errors[0]);
        let range = errors[0].range;
        assert_eq!(&source[range.start.as_usize()..range.end.as_usize()], place);
    }
}

#[test]
fn variable_qualifiers_preserve_the_declared_type() {
    let scope = scope_of_sv(
        "var static logic [7:0] V; const var static bit signed [3:0] C = 0; var implicit_v;",
    );
    assert_eq!(typed_sv(&scope, "V"), DataType::vector(8, Sign::Unsigned));
    assert_eq!(
        typed_sv(&scope, "C"),
        vector(ElementType::Bit, Sign::Signed, &[Range::new(3, 0)])
    );
    assert_eq!(typed_sv(&scope, "implicit_v"), DataType::logic());
}

/// A net has the data type its declaration writes after the net type: the
/// element type, the signing and the packed dimensions, through
/// `type_of_declaration` and in its binding (IEEE 1800-2017 clause 6). A
/// net with no type is one bit of `logic`; a net of an array type has the
/// packed element type as its declaration type and its unpacked dimensions
/// in its binding.
#[test]
fn a_net_keeps_the_data_type_of_its_declaration() {
    let scope = scope_of_sv(
        "wire [3:0] w1; wire logic [3:0] w2; wire bit signed [3:0] w3; \
         wire logic [3:0] wb [2]; wire plain; wire int wi; \
         typedef logic [7:0] T; wire T wt [2]; wire vectored [3:0] v; reg [3:0] r;",
    );
    let bound = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    let declared = |text: &str| declared_in(&scope, Language::SystemVerilog, text);
    let four_bits = [Range::new(3, 0)];
    let logic4 = vector(ElementType::Logic, Sign::Unsigned, &four_bits);
    for (text, name, expected) in [
        ("wire [3:0] w1", "w1", logic4.clone()),
        ("wire logic [3:0] w2", "w2", logic4.clone()),
        (
            "wire bit signed [3:0] w3",
            "w3",
            vector(ElementType::Bit, Sign::Signed, &four_bits),
        ),
        ("wire plain", "plain", DataType::logic()),
        ("wire int wi", "wi", DataType::int()),
        ("wire vectored [3:0] v", "v", logic4.clone()),
        ("reg [3:0] r", "r", logic4),
    ] {
        assert_eq!(declared(text), expected, "the type of `{text}`");
        assert_eq!(bound(name), expected, "the binding of `{name}`");
    }
    let unpacked = || vec![ArrayDimension::Fixed(Range::new(0, 1))];
    for (text, name, element) in [
        (
            "wire logic [3:0] wb [2]",
            "wb",
            DataType::vector(4, Sign::Unsigned),
        ),
        ("wire T wt [2]", "wt", DataType::vector(8, Sign::Unsigned)),
    ] {
        assert_eq!(declared(text), element, "the type of `{text}`");
        assert_eq!(
            bound(name),
            DataType::Array(ArrayType {
                element: Box::new(element),
                dims: unpacked(),
            }),
            "the binding of `{name}`"
        );
    }
    assert_eq!(bound("wb").to_string(), "logic [3:0] $ [0:1]");
    assert_eq!(
        typed_sv(&scope, "w3 + 1"),
        DataType::vector(32, Sign::Signed)
    );
    assert_eq!(
        typed_sv(&scope, "w1 + 1"),
        DataType::vector(32, Sign::Unsigned)
    );
}

/// A packed range wider than the widest value a constant may be, 2^20
/// bits, is reported where it is declared and nothing of it is bound: no
/// value of it is allocated, neither one of `u32::MAX` bits nor one of a
/// width that narrowed. The element's width and every packed dimension
/// count, on a parameter, a net, a variable, a typedef, a packed struct, an
/// enum's base type, a function's return type and ports, and a named type
/// repeated by a dimension (IEEE 1364-2005 §3.3, §3.4; IEEE 1800-2017
/// §6.19, §7.2, §7.4.1). A span of 2^32 values or more is reported too,
/// where the width of a range saturates and before it narrowed. A packed
/// width of exactly 2^20 bits is a type still, and a value of it is read
/// still.
#[test]
fn a_packed_range_wider_than_the_widest_value_is_reported_not_allocated() {
    let sv = Language::SystemVerilog;
    let read = |language: Language, declarations: &str| {
        let source = format!("module m; {declarations} endmodule");
        let parse = language.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        (scope, diagnostics, parse)
    };
    let struct_t = "typedef struct packed { logic [1048575:0] a; logic b; } T;";
    let struct_v = format!("{struct_t} T V;");
    let wide = "the type is too wide";
    let rows: &[(Language, &str, &[&str], &str)] = &[
        (
            sv,
            "localparam logic [1048577:0] V = 1;",
            &["V"],
            "localparam logic [1048577:0] V = 1;",
        ),
        (
            sv,
            "localparam logic [1048577:0] A = 1, B = 2;",
            &["A", "B"],
            "localparam logic [1048577:0] A = 1, B = 2;",
        ),
        (sv, "logic [1048577:0] V;", &["V"], "logic [1048577:0] V;"),
        (
            sv,
            "var static logic [1048576:0] V;",
            &["V"],
            "var static logic [1048576:0] V;",
        ),
        (
            sv,
            "specparam [1048576:0] A = 1, B = A + 1;",
            &["A", "B"],
            "specparam [1048576:0] A = 1, B = A + 1;",
        ),
        (sv, "wire [1048577:0] W;", &["W"], "wire [1048577:0] W;"),
        (
            sv,
            "wire [1048577:0] W [2];",
            &["W"],
            "wire [1048577:0] W [2];",
        ),
        (
            sv,
            "bit signed [1048577:0] B;",
            &["B"],
            "bit signed [1048577:0] B;",
        ),
        (sv, "int [32768:0] P;", &["P"], "int [32768:0] P;"),
        (
            sv,
            "logic [1024:0][1024:0] M;",
            &["M"],
            "logic [1024:0][1024:0] M;",
        ),
        (
            sv,
            "typedef logic [1048577:0] T; T V;",
            &["V"],
            "typedef logic [1048577:0] T;",
        ),
        (
            sv,
            "typedef logic [1048576:0] T [2]; T V;",
            &["V"],
            "typedef logic [1048576:0] T [2];",
        ),
        (
            sv,
            "typedef logic [7:0] T; T [131072:0] V;",
            &["V"],
            "T [131072:0]",
        ),
        (
            sv,
            struct_v.as_str(),
            &["V"],
            "struct packed { logic [1048575:0] a; logic b; }",
        ),
        (
            sv,
            "typedef enum logic [1048577:0] { A } E;",
            &["A"],
            "logic [1048577:0]",
        ),
        (
            Language::Verilog2005,
            "reg [1048577:0] R;",
            &["R"],
            "reg [1048577:0] R;",
        ),
        (
            Language::Verilog2005,
            "localparam [1048577:0] P = 1;",
            &["P"],
            "localparam [1048577:0] P = 1;",
        ),
        (
            sv,
            "localparam logic [64'd4294967294:0] V = 1;",
            &["V"],
            "localparam logic [64'd4294967294:0] V = 1;",
        ),
        (
            sv,
            "localparam logic [64'd4294967296:0] V = 1;",
            &["V"],
            "localparam logic [64'd4294967296:0] V = 1;",
        ),
        (
            sv,
            "wire [64'd4294967296:0] W;",
            &["W"],
            "wire [64'd4294967296:0] W;",
        ),
        (
            sv,
            "typedef logic [7:0] T; T [64'd4294967296:0] V;",
            &["V"],
            "T [64'd4294967296:0]",
        ),
    ];
    for &(language, declarations, names, declared) in rows {
        let (scope, diagnostics, parse) = read(language, declarations);
        let [error] = diagnostics.errors() else {
            panic!("{declarations}: {:?}", diagnostics.all())
        };
        assert_eq!(error.message, wide, "{declarations}");
        assert_eq!(
            &parse.source()[error.range.start.as_usize()..error.range.end.as_usize()],
            declared,
            "{declarations}: the range is not `{declared}`"
        );
        for name in names {
            assert!(
                scope.get(name).is_none(),
                "{declarations}: `{name}` is bound"
            );
        }
    }
    let scope = scope_of_sv("function logic [1048577:0] f; f = 1; endfunction");
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_sv_diags(&scope, "f()", &mut diagnostics),
        DataType::Error
    );
    assert_eq!(diagnostics.messages(), [wide]);
    let scope = scope_of_sv("function void f(input logic [1048577:0] p); endfunction");
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_sv_diags(&scope, "f(1)", &mut diagnostics),
        DataType::Error
    );
    assert_eq!(diagnostics.messages(), [wide]);
    let scope = scope_of_sv(
        "logic [1048575:0] A; int [32767:0] B; logic [1023:0][1023:0] C; \
         typedef logic [7:0] T; T [131071:0] D; \
         typedef struct packed { logic [1048575:0] a; } S; \
         typedef union packed { logic [1048575:0] a; logic [1048575:0] b; } U; \
         localparam logic [1048575:0] V = 1;",
    );
    for name in ["A", "B", "C", "D", "V"] {
        assert_eq!(
            scope.get(name).unwrap().ty().unwrap().bit_width(),
            Some(1_048_576),
            "{name}"
        );
    }
    for name in ["S", "U"] {
        assert_eq!(
            eval_sv(&scope, &format!("$bits({name})")).to_i128(),
            Some(1_048_576)
        );
    }
    assert_eq!(eval_sv(&scope, "V").width(), Some(1_048_576));
}

/// A two-state type holds only `0` and `1`: an `x` or a `z` assigned to it
/// becomes `0` (§6.3.2).
#[test]
fn two_state_types_turn_x_and_z_into_zero() {
    let scope = scope_of_sv(
        "localparam int I = 'x; localparam byte B = 8'b00001x01; localparam bit [3:0] K = 4'b1z01; \
         localparam logic [3:0] L = 4'b1x01; localparam integer N = 'x;",
    );
    assert_eq!(eval_sv(&scope, "I").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "B").to_string(), "8'b00001001");
    assert_eq!(eval_sv(&scope, "K").to_string(), "4'b1001");
    assert_eq!(eval_sv(&scope, "L").to_string(), "4'b1x01");
    assert!(eval_sv(&scope, "N").is_unknown());
    assert_eq!(
        eval_sv(&scope, "int'(8'b1x01)").to_string(),
        "32'b00000000000000000000000000001001"
    );
    assert_eq!(eval_sv(&scope, "8'(8'b1x01)").to_string(), "8'b00001x01");
}

// ---- unbased literals (§5.7.1; Table 11-21) --------------------------------------

/// `'0`, `'1`, `'x` and `'z` are one bit by themselves, and fill the whole
/// width of their context when they have one.
#[test]
fn unbased_unsized_literals_fill_the_context() {
    let scope = scope_of_sv("localparam [3:0] a = 4'h3;");
    assert_eq!(typed_sv(&scope, "'1"), DataType::logic());
    assert_eq!(typed_sv(&scope, "'x"), DataType::logic());
    assert_eq!(eval_sv(&scope, "'1").to_string(), "1'b1");
    assert_eq!(eval_sv(&scope, "'x").to_string(), "1'bx");
    assert_eq!(eval_sv(&scope, "'z").to_string(), "1'bz");
    assert_eq!(eval_sv(&scope, "{8{'1}}").to_string(), "8'b11111111");
    assert_eq!(eval_sv(&scope, "{3{'0}}").to_string(), "3'b000");
    assert!(eval_sv(&scope, "{4{'x}}").is_unknown());
    assert_eq!(eval_sv(&scope, "a & '1").to_string(), "4'b0011");
    assert_eq!(eval_sv(&scope, "a | '0").to_string(), "4'b0011");
    assert!(eval_sv(&scope, "a & 'x").is_unknown());
    assert_eq!(
        eval_in_sv(&scope, "'1", "logic [15:0] x").to_string(),
        "16'b1111111111111111"
    );
    assert_eq!(
        eval_in_sv(&scope, "'0", "reg [15:0] x").to_string(),
        "16'b0000000000000000"
    );
    assert_eq!(eval_sv(&scope, "$bits('1)").to_i128(), Some(1));
    assert_eq!(
        typed_sv(&scope, "8'h03 & '1"),
        DataType::vector(8, Sign::Unsigned)
    );
    assert_eq!(
        eval_sv(&scope, "32'('1)").to_string(),
        "32'b11111111111111111111111111111111"
    );
    assert_eq!(eval_sv(&scope, "'1 + 8'h01").to_u128(), Some(0));
}

// ---- time literals (§5.8) ---------------------------------------------------------

/// A time literal is a realtime in the unit of the scope's scale of time,
/// rounded to its precision; an integer or `time` target rounds it again.
#[test]
fn time_literals_are_in_the_unit_of_the_scope() {
    let scope = scope_of_sv(
        "timeunit 1ns; timeprecision 1ps; localparam time T = 10ns; localparam time F = 2.5ps; \
         localparam realtime R = 1.5ns; localparam realtime Q = 2.5ps;",
    );
    assert_eq!(typed_sv(&scope, "10ns"), DataType::realtime());
    assert_eq!(eval_sv(&scope, "T").to_u128(), Some(10));
    assert_eq!(eval_sv(&scope, "F").to_u128(), Some(0));
    assert_eq!(eval_sv(&scope, "R"), Value::Real(1.5));
    assert_eq!(eval_sv(&scope, "Q"), Value::Real(0.003));
    assert_eq!(eval_sv(&scope, "10ns + 2.5ps"), Value::Real(10.003));
    assert_eq!(eval_sv(&scope, "1ps + 1ns"), Value::Real(1.001));
    assert!(scope.get("T").unwrap().ty() == Some(&DataType::time()));
    let scope =
        scope_of_sv("timeunit 10ns / 1ns; localparam time U = 10ns; localparam time H = 15ns;");
    assert_eq!(eval_sv(&scope, "U").to_u128(), Some(1));
    assert_eq!(eval_sv(&scope, "H").to_u128(), Some(2));
    let scope = scope_of_sv("timeunit 1us;");
    assert_eq!(eval_sv(&scope, "250ns"), Value::Real(0.0));
    assert_eq!(eval_sv(&scope, "500ns"), Value::Real(1.0));
    let scope = scope_of_sv("timeprecision 1ps; localparam time P = 1ns;");
    assert_eq!(eval_sv(&scope, "P").to_u128(), Some(1));
}

// ---- string literals (§5.9) --------------------------------------------------------

/// A string literal of zero characters is the one NUL character as an
/// integral constant (`tests/typing.rs`), and stays a string of zero bytes
/// where a string is wanted: a parameter of the `string` type, an element
/// of a pattern of strings and a cast to `string` (IEEE 1800-2017 §5.9,
/// §6.16, §6.24, §10.9).
#[test]
fn an_empty_string_literal_stays_empty_where_a_string_is_wanted() {
    let scope = scope_of_sv(
        "localparam string S = \"\"; localparam string T[2] = '{\"\", \"ab\"}; \
         localparam string C = string'(\"\"); localparam string N = \"ab\";",
    );
    assert_eq!(typed_sv(&scope, "S"), DataType::String);
    assert_eq!(eval_sv(&scope, "S"), Value::Str(Vec::new()));
    assert_eq!(eval_sv(&scope, "C"), Value::Str(Vec::new()));
    assert_eq!(eval_sv(&scope, "T[0]"), Value::Str(Vec::new()));
    assert_eq!(eval_sv(&scope, "T[1]").as_str(), Some("ab"));
    assert_eq!(eval_sv(&scope, "T").to_string(), "'{\"\", \"ab\"}");
    assert_eq!(eval_sv(&scope, "S == \"\""), Value::bit(true));
    assert_eq!(eval_sv(&scope, "N == \"\""), Value::bit(false));
    assert_eq!(eval_sv(&scope, "S == N"), Value::bit(false));
}

// ---- casts (§6.24; Table 11-21) ---------------------------------------------------

/// A cast converts the self-determined value to the type it names: a size is
/// a vector of that many bits with the signedness of the operand, a signing
/// keeps the width, and `const'` is the operand's own type.
///
/// A real operand of a size cast is outside what IEEE 1800-2017 §6.24.1
/// defines, as it casts an integral expression: Icarus Verilog 13.0 refuses
/// the cast, `Cast base expression must be a vector type.`, and Verilator
/// 5.054 rounds the real to the nearest integer (IEEE 1364-2005 §4.8.2) and
/// reads that integer signed. The cast is read as Verilator reads it, and
/// elaboration reads it through this evaluator
/// (`tests/elaboration.rs::size_casts_are_read_by_the_typing_layer_where_a_constant_is_read`).
#[test]
fn casts_convert_to_the_cast_type() {
    let scope = scope_of_sv(
        "typedef logic [7:0] byte_t; localparam real R = 3.7, NEGATIVE = -0.5; \
         localparam [7:0] V = 8'hA5; localparam signed [7:0] S = -8'sd1; localparam int I = -1;",
    );
    assert_eq!(typed_sv(&scope, "int'(R)"), DataType::int());
    assert_eq!(eval_sv(&scope, "int'(R)").to_i128(), Some(4));
    assert_eq!(eval_sv(&scope, "int'(NEGATIVE)").to_i128(), Some(-1));
    for (real, rounded, negative, half) in [("R", 4, false, 2), ("NEGATIVE", -1, true, 0)] {
        let cast = format!("4'({real})");
        assert_eq!(
            typed_sv(&scope, &cast),
            DataType::vector(4, Sign::Signed),
            "{real}"
        );
        assert_eq!(eval_sv(&scope, &cast).to_i128(), Some(rounded), "{real}");
        assert_eq!(
            eval_sv(&scope, &format!("{cast} < 0")),
            bit_value(negative),
            "{real}"
        );
        assert_eq!(
            eval_sv(&scope, &format!("{cast} / 2")).to_i128(),
            Some(half),
            "{real}"
        );
    }
    assert_eq!(
        typed_sv(&scope, "12'(NEGATIVE)"),
        DataType::vector(12, Sign::Signed)
    );
    assert_eq!(eval_sv(&scope, "12'(NEGATIVE)").to_i128(), Some(-1));
    assert_eq!(
        typed_sv(&scope, "4'(V)"),
        DataType::vector(4, Sign::Unsigned)
    );
    assert_eq!(eval_sv(&scope, "4'(V)").to_string(), "4'b0101");
    assert_eq!(typed_sv(&scope, "4'(S)"), DataType::vector(4, Sign::Signed));
    assert_eq!(eval_sv(&scope, "4'(S)").to_i128(), Some(-1));
    assert_eq!(
        typed_sv(&scope, "12'(S)"),
        DataType::vector(12, Sign::Signed)
    );
    assert_eq!(eval_sv(&scope, "12'(S)").to_string(), "12'b111111111111");
    assert_eq!(eval_sv(&scope, "8'(I)").to_i128(), Some(-1));
    assert_eq!(eval_sv(&scope, "4'(I) >>> 1").to_string(), "4'b1111");
    assert_eq!(eval_sv(&scope, "4'(I) * 2").to_i128(), Some(-2));
    assert_eq!(eval_sv(&scope, "4'(S) < 0"), bit_value(true));
    assert_eq!(eval_sv(&scope, "4'(V) < 0"), bit_value(false));
    assert_eq!(eval_sv(&scope, "4'(S - V) < 0"), bit_value(false));
    assert_eq!(eval_sv(&scope, "4'(S[7:4]) < 0"), bit_value(false));
    assert_eq!(
        typed_sv(&scope, "signed'(8'h80)"),
        DataType::vector(8, Sign::Signed)
    );
    assert_eq!(eval_sv(&scope, "signed'(8'h80)").to_i128(), Some(-128));
    assert_eq!(
        typed_sv(&scope, "unsigned'(S)"),
        DataType::vector(8, Sign::Unsigned)
    );
    assert_eq!(eval_sv(&scope, "unsigned'(S)").to_u128(), Some(255));
    assert_eq!(eval_sv(&scope, "byte'(300)").to_i128(), Some(44));
    assert_eq!(
        eval_sv(&scope, "20'('hA5)").to_string(),
        "20'b00000000000010100101"
    );
    assert_eq!(
        typed_sv(&scope, "byte_t'(1)"),
        DataType::vector(8, Sign::Unsigned)
    );
    assert_eq!(eval_sv(&scope, "byte_t'(I)").to_string(), "8'b11111111");
    assert_eq!(typed_sv(&scope, "const'(R)"), DataType::real());
    assert_eq!(eval_sv(&scope, "const'(R)"), real_value(3.7));
    assert_eq!(
        typed_sv(&scope, "const'(V)"),
        DataType::vector(8, Sign::Unsigned)
    );
    assert_eq!(eval_sv(&scope, "int'(I + 0.5)").to_i128(), Some(-1));
    assert_eq!(eval_sv(&scope, "int'(-1.5)").to_i128(), Some(-2));
    assert_eq!(eval_sv(&scope, "shortint'(I)").to_i128(), Some(-1));
    assert_eq!(eval_sv(&scope, "shortint'(70000)").to_i128(), Some(4464));
}

/// The text a diagnostic of the expression `expression` names, from the
/// expression's own start.
fn reported_text(expression: &str, range: iapyx_syntax::TextRange) -> String {
    let node = expr_sv(expression);
    let offset = node.text_range().start.as_usize();
    node.text()[range.start.as_usize() - offset..range.end.as_usize() - offset].to_owned()
}

/// A string cast to an integer type is the unsigned constant of its bytes:
/// the type keeps its low bytes when it is narrower, with the low bits of
/// the byte its width cuts, zeros extend it at the left when the type is
/// wider, and the cast's own signing reads the result (IEEE 1800-2017 §5.9,
/// §6.24.1). The bits are what Icarus Verilog 13.0 and Verilator 5.054 print
/// for `int'(S)` of a string parameter and with `%h` for the same string
/// literal given to a parameter of the same width; Icarus Verilog 13.0 reads
/// `longint'("a")` as 0. The operand of a size cast shall be an integral
/// expression (§6.24.1): a value of the string type is an error at the
/// operand, as Icarus Verilog 13.0 refuses `8'(S)`, and Verilator 5.054
/// stops on it; a string literal is the unsigned constant it stands for.
#[test]
fn a_string_cast_to_an_integral_type_keeps_its_low_bytes() {
    let scope = scope_of_sv("localparam string S = \"abcd\";");
    for (expression, expected) in [
        ("byte'(S)", Value::int(0x64, 8, Sign::Signed)),
        ("shortint'(S)", Value::int(0x6364, 16, Sign::Signed)),
        ("int'(S)", Value::int(0x61626364, 32, Sign::Signed)),
        ("longint'(S)", Value::int(0x61626364, 64, Sign::Signed)),
        ("12'(\"abcd\")", Value::int(0x364, 12, Sign::Unsigned)),
        ("64'(\"abcd\")", Value::int(0x61626364, 64, Sign::Unsigned)),
    ] {
        assert_eq!(eval_sv(&scope, expression), expected, "{expression}");
    }
    for (expression, at) in [("8'(S)", "(S)"), ("12'(S)", "(S)"), ("64'(S)", "(S)")] {
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, expression, &mut diagnostics).is_none(),
            "{expression}"
        );
        let [error] = diagnostics.errors() else {
            panic!("{expression}: {:?}", diagnostics.all())
        };
        assert_eq!(
            error.message,
            "the operand of a size cast shall be an integral value, and this is a string",
            "{expression}"
        );
        assert_eq!(reported_text(expression, error.range), at, "{expression}");
    }
}

/// Skipping the right operand of a logical operator leaves its reads
/// subject to the rules of constant expressions (IEEE 1800-2017 §11.2.1,
/// §11.4.7). A type query may name a runtime variable (§20.6.2).
#[test]
fn short_circuited_logical_operators_require_constant_operands() {
    let scope = scope_of_sv("logic signal;");
    for (left, operator, expected) in [(0, "&&", false), (1, "||", true), (0, "->", true)] {
        let mut diagnostics = Diagnostics::new();
        let expression = format!("{left} {operator} signal");
        assert_eq!(eval_sv_diags(&scope, &expression, &mut diagnostics), None);
        assert_eq!(diagnostics.errors().len(), 1, "{expression}");
        assert!(diagnostics.messages()[0].contains("`signal`"));
        let query = format!("{left} {operator} $bits(signal)");
        assert_eq!(eval_sv(&scope, &query), bit_value(expected), "{query}");
    }
}

/// Explicit real casts of strings read their packed unsigned bytes
/// (IEEE 1364-2005 §2.6.1, §4.8.2).
#[test]
fn a_string_cast_to_a_real_type_reads_its_packed_bytes() {
    let scope = scope_of_sv("localparam string S = \"abc\", EMPTY = \"\";");
    for (expression, expected) in [
        ("real'(S)", 6382179.0),
        ("realtime'(S)", 6382179.0),
        ("shortreal'(S)", 6382179.0),
        ("-real'(S)", -6382179.0),
        ("real'(S) + 1.0", 6382180.0),
        ("real'(EMPTY)", 0.0),
    ] {
        assert_eq!(
            eval_sv(&scope, expression),
            real_value(expected),
            "{expression}"
        );
    }
}

/// The size of a size cast is a constant expression (IEEE 1800-2017 §6.24.1,
/// Annex A.8.5): a literal, `4'(x)` or `4'bx'(x)`, one in parentheses,
/// `(W + 1)'(x)`, and the name of a parameter, `W'(x)`, where the name of a
/// type casts to the type. The cast is a vector of that many bits with the
/// signedness of its operand. A size that is zero, negative, real, a string,
/// unknown or wider than a value may be is an error at the size, and the
/// operand is not read: Icarus Verilog 13.0 refuses the first four with
/// `Cast size expression must be constant and greater than zero.`
#[test]
fn the_size_of_a_size_cast_is_a_constant_expression() {
    let scope = scope_of_sv(
        "localparam W = 4; localparam [7:0] V = 8'hA5; localparam signed [7:0] S = -8'sd1; \
         parameter type T = logic [3:0]; localparam real R = 2.5; localparam X = 4'bx010; \
         localparam string S4 = \"abcd\";",
    );
    for (expression, width, sign, value) in [
        ("(4)'(1)", 4, Sign::Signed, 1),
        ("(W)'(1)", 4, Sign::Signed, 1),
        ("(W + 1)'(1)", 5, Sign::Signed, 1),
        ("(2 + 2)'(1)", 4, Sign::Signed, 1),
        ("W'(V)", 4, Sign::Unsigned, 5),
        ("(W)'(S)", 4, Sign::Signed, -1),
        ("(W)'(R)", 4, Sign::Signed, 3),
        ("(W)'(\"AB\")", 4, Sign::Unsigned, 2),
    ] {
        assert_eq!(
            typed_sv(&scope, expression),
            DataType::vector(width, sign),
            "{expression}"
        );
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(value),
            "{expression}"
        );
    }
    // The size is the value of the name: `V` is 165.
    assert_eq!(
        typed_sv(&scope, "V'(0)"),
        DataType::vector(165, Sign::Signed)
    );
    assert_eq!(
        eval_sv(&scope, "V'(0)").to_string(),
        format!("165'b{}", "0".repeat(165))
    );
    // The name of a type casts to the type, not to a size.
    assert_eq!(
        typed_sv(&scope, "T'(19)"),
        DataType::vector(4, Sign::Unsigned)
    );
    assert_eq!(eval_sv(&scope, "T'(19)").to_i128(), Some(3));
    const RULE: &str = "the size of a cast shall be a positive constant integer";
    const UNKNOWN: &str = "a number with an `x` or a `z` bit";
    for (expression, at, message) in [
        ("0'(V)", "0", format!("{RULE}, and this is 0")),
        ("(-4)'(V)", "(-4)", format!("{RULE}, and this is -4")),
        ("(2.5)'(V)", "(2.5)", format!("{RULE}, and this is a real")),
        ("R'(V)", "R", format!("{RULE}, and this is a real")),
        ("(X)'(V)", "(X)", format!("{RULE}, and this is {UNKNOWN}")),
        ("4'bx'(V)", "4'bx", format!("{RULE}, and this is {UNKNOWN}")),
        ("S4'(V)", "S4", format!("{RULE}, and this is a string")),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, expression, &mut diagnostics).is_none(),
            "{expression}"
        );
        let [error] = diagnostics.errors() else {
            panic!("{expression}: {:?}", diagnostics.all())
        };
        assert_eq!(error.message, message, "{expression}");
        assert_eq!(reported_text(expression, error.range), at, "{expression}");
    }
    // A size wider than any value is an error of the same kind as a type
    // that is too wide.
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "(1 << 30)'(V)", &mut diagnostics).is_none());
    assert_eq!(
        diagnostics.messages(),
        ["the size of a cast would be 1073741824 bits wide: the widest a value may be is 1048576"]
    );
    // An invalid size is the one error: the operand is not read.
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "0'(NOPE)", &mut diagnostics).is_none());
    assert_eq!(diagnostics.messages(), [format!("{RULE}, and this is 0")]);
}

#[test]
fn a_wide_size_cast_parameter_is_checked_by_value() {
    let scope =
        scope_of_sv("localparam [255:0] W = 4, OVER = 1048577, HIGH = (256'd1 << 200) | 4;");
    assert_eq!(
        eval_sv(&scope, "W'(8'hAB)"),
        Value::int(11, 4, Sign::Unsigned)
    );
    for (name, message) in [
        ("OVER", "the size of a cast would be 1048577 bits wide"),
        ("HIGH", "the size of a cast is too large"),
    ] {
        let expression = format!("{name}'(NOPE)");
        let mut diagnostics = Diagnostics::new();
        assert!(eval_sv_diags(&scope, &expression, &mut diagnostics).is_none());
        let [error] = diagnostics.errors() else {
            panic!("{expression}: {:?}", diagnostics.all());
        };
        assert_eq!(
            error.message,
            format!("{message}: the widest a value may be is 1048576")
        );
        assert_eq!(reported_text(&expression, error.range), name);
    }
}

/// A cast to a real type reads an integral value by its known bits, an `x`
/// or a `z` reading 0 (IEEE 1364-2005 §4.8.2), and a string by its bytes,
/// the unsigned constant it stands for (IEEE 1364-2005 §2.6.1; IEEE
/// 1800-2017 §6.24.1). Icarus Verilog 13.0 and Verilator 5.054 print 1, 2
/// and 6382179 for `real'(8'hx1)`, `real'(X)` and `real'(S)`.
#[test]
fn a_cast_to_a_real_reads_the_known_bits_and_the_bytes_of_a_string() {
    let scope = scope_of_sv(
        "localparam X = 4'bx010; localparam string S = \"abc\"; localparam string E = \"\"; \
         localparam [7:0] U = 8'hx5;",
    );
    for (expression, expected) in [
        ("real'(8'hx1)", 1.0),
        ("real'(X)", 2.0),
        ("real'(U)", 5.0),
        ("real'(S)", 6382179.0),
        ("real'(E)", 0.0),
        ("real'(\"A\")", 65.0),
        ("realtime'(X)", 2.0),
        ("shortreal'(8'hx1)", 1.0),
    ] {
        assert_eq!(
            eval_sv(&scope, expression),
            real_value(expected),
            "{expression}"
        );
    }
    assert_eq!(typed_sv(&scope, "real'(X)"), DataType::real());
    assert_eq!(typed_sv(&scope, "shortreal'(X)"), DataType::shortreal());
    assert_eq!(typed_sv(&scope, "realtime'(X)"), DataType::realtime());
}

/// A cast to `string` gives a character for each byte of the operand that
/// is not zero (IEEE 1800-2017 §6.16), so a byte with an `x` or a `z` bit
/// names no character and is an error at the operand. Neither reference
/// reads the cast: Verilator 5.054 stops on it.
#[test]
fn a_cast_to_a_string_takes_no_unknown_bit() {
    let scope = scope_of_sv("localparam X = 4'bx010; localparam [15:0] Z = 16'h4100;");
    assert_eq!(eval_sv(&scope, "string'(65)"), Value::string("A"));
    assert_eq!(eval_sv(&scope, "string'(Z)"), Value::string("A"));
    for expression in ["string'(X)", "string'(8'h4x)", "string'(Z | X)"] {
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, expression, &mut diagnostics).is_none(),
            "{expression}"
        );
        let [error] = diagnostics.errors() else {
            panic!("{expression}: {:?}", diagnostics.all())
        };
        assert_eq!(
            error.message,
            "the operand of a cast to `string` holds an `x` or a `z` bit, which names no \
             character",
            "{expression}"
        );
    }
}

/// A real is neither string-assignment-compatible nor cast-compatible
/// with string (IEEE 1800-2017 §6.16, §6.22.4, §6.24.1). The operand is an
/// error even when only its type is needed.
#[test]
fn a_real_cannot_be_cast_to_a_string() {
    let scope = scope_of_sv(
        "localparam real R = 2.5; localparam shortreal SR = 2.5; typedef string text_t;",
    );
    for (expression, operand) in [
        ("string'(R)", "R"),
        ("string'(2.5)", "2.5"),
        ("text_t'(R)", "R"),
        ("string'(SR)", "SR"),
        ("1 ? string'(65) : string'(R)", "R"),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, expression, &mut diagnostics).is_none(),
            "{expression}"
        );
        let [error] = diagnostics.errors() else {
            panic!("{expression}: {:?}", diagnostics.all());
        };
        assert!(
            error.message.starts_with(
                "the operand of a cast to `string` shall be an integral value or a string"
            ),
            "{expression}: {}",
            error.message
        );
        assert_eq!(
            reported_text(expression, error.range),
            operand,
            "{expression}"
        );
    }
}

/// `$signed` and `$unsigned` are called by a bare system identifier, take
/// one argument, given by position, and no `with` clause (IEEE 1364-2005
/// §5.5.2; IEEE 1800-2017 §11.7, Annex A.8.2). Icarus Verilog 13.0 reports
/// ``The system function `$signed` has no argument called `x`.`` and Verilator
/// 5.054 a syntax error for `$signed(.x(1))`.
#[test]
fn the_signedness_functions_take_no_named_argument_no_scoped_name_and_no_with_clause() {
    let scope = scope_of_sv("localparam [7:0] V = 8'hA5;");
    for (expression, at, message) in [
        ("$signed(V,)", "$signed(V,)", "`$signed` takes one argument"),
        (
            "$unsigned(V,)",
            "$unsigned(V,)",
            "`$unsigned` takes one argument",
        ),
        (
            "$signed(.x(1))",
            ".x(1)",
            "`$signed` takes no named argument",
        ),
        (
            "$unsigned(.x(V))",
            ".x(V)",
            "`$unsigned` takes no named argument",
        ),
        (
            "$signed.x(1)",
            "$signed.x",
            "`$signed` requires a bare system function identifier",
        ),
        (
            "$unsigned::x(V)",
            "$unsigned::x",
            "`$unsigned` requires a bare system function identifier",
        ),
        (
            "$signed[0](V)",
            "$signed[0]",
            "`$signed` requires a bare system function identifier",
        ),
        (
            "$signed(V) with (item == 1)",
            "with (item == 1)",
            "`$signed` does not accept a `with` clause",
        ),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, expression, &mut diagnostics).is_none(),
            "{expression}"
        );
        let [error] = diagnostics.errors() else {
            panic!("{expression}: {:?}", diagnostics.all())
        };
        assert_eq!(error.message, message, "{expression}");
        assert_eq!(reported_text(expression, error.range), at, "{expression}");
    }
}

/// `$signed.with(1)` never reaches the typing layer: the parser reads a
/// name after the dot and refuses the keyword `with` there.
#[test]
fn a_with_clause_spelled_as_a_select_of_a_signedness_function_is_a_parse_error() {
    let parse = iapyx_syntax::Language::SystemVerilog
        .parse("module m;\nwire w = $signed.with(1);\nendmodule\n");
    assert!(!parse.is_ok());
    assert!(
        parse
            .render("expr.v")
            .contains("expr.v:2:18: error: expected a name"),
        "{}",
        parse.render("expr.v")
    );
}

/// An input of a constant function is a variable in the size of a size
/// cast, whatever value the call supplied (IEEE 1800-2017 §6.24.1,
/// §11.2.1): `n'(8'hAB)` and `(n + 1)'(8'hAB)` report the input alone and
/// give no value, as a formal does in the key of an assignment pattern, and
/// so do a local of the function and a formal read by a nested call, which
/// Icarus Verilog 13.0 and Verilator 5.050 refuse the same way. What the
/// function reads as a constant elsewhere, it reads as a size: a module
/// localparam, a localparam of its own, the type `$bits` sizes and a nested
/// call of constant arguments; and a formal stays legal as the operand of a
/// size cast (`tests/elaboration.rs::a_function_input_is_no_size_of_a_size_cast`).
#[test]
fn a_function_input_is_no_size_of_a_size_cast() {
    let decls = "localparam int N = 4, M = 3; \
         function automatic int step(input int x); return x + 1; endfunction \
         function automatic int size(input int n); return n'(8'hAB); endfunction \
         function automatic int sum(input int n); return (n + 1)'(8'hAB); endfunction \
         function automatic int from_local(input int n); int w = 4; return w'(8'hAB); endfunction \
         function automatic int nested(input int n); return step(n)'(8'hAB); endfunction \
         function automatic int by_name(); return N'(8'hAB); endfunction \
         function automatic int by_sum(); return (M + 1)'(8'hAB); endfunction \
         function automatic int by_localparam(); localparam int P = 4; return P'(8'hAB); endfunction \
         function automatic int by_bits(input int n); return $bits(n)'(8'hAB); endfunction \
         function automatic int by_call(); return step(3)'(8'hAB); endfunction \
         function automatic int operand(input int n); return 4'(n); endfunction";
    let scope = scope_of_sv(decls);
    let source = format!("module m;\n{decls}\nendmodule\n");
    for (call, name) in [
        ("size(4)", "n"),
        ("sum(3)", "n"),
        ("from_local(4)", "w"),
        ("nested(3)", "n"),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, call, &mut diagnostics).is_none(),
            "{call}"
        );
        let errors = diagnostics.errors();
        assert_eq!(errors.len(), 1, "{call}: {:?}", diagnostics.messages());
        assert_eq!(
            errors[0].message,
            format!(
                "`{name}` is a variable: a constant expression may only read parameters, \
                 localparams, specparams, genvars and the members of enums"
            ),
            "{call}"
        );
        let (start, end) = errors[0].range.as_usize();
        assert_eq!(&source[start..end], name, "{call}");
    }
    for (call, value) in [
        ("by_name()", 11),
        ("by_sum()", 11),
        ("by_localparam()", 11),
        ("by_bits(4)", 171),
        ("by_call()", 11),
        ("operand(8'hAB)", -5),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(value), "{call}");
    }
}

/// A size cast of a real rounds the real to the nearest integer, away from
/// zero at a half, and writes that integer in two's complement in the
/// cast's width (IEEE 1364-2005 §4.8.2, §5.4.1; IEEE 1800-2017 §6.24.1),
/// so a negative real is extended with ones above bit 127 as below it.
/// The bits are what Verilator 5.054 prints with `%h` for the same casts
/// and what Icarus Verilog 13.0 prints for the same reals given to a
/// parameter of 200 bits; Icarus Verilog 13.0 refuses a size cast whose
/// operand is a real, `Cast base expression must be a vector type.`
#[test]
fn a_size_cast_of_a_negative_real_is_extended_with_ones_beyond_128_bits() {
    let scope = scope_of_sv("localparam real R = -2.5; localparam real H = -0.5;");
    // The bits do not depend on the signedness, which
    // `casts_convert_to_the_cast_type` reads.
    assert_eq!(typed_sv(&scope, "200'(R)").bit_width(), Some(200));
    let hex_of = |text: &str| hex(&eval_sv(&scope, text));
    // All ones above the low bits of -3, of -2 and of -1.
    let extended = |low: &str| format!("200'h{}{low}", "f".repeat(50 - low.len()));
    assert_eq!(hex_of("200'(-2.5)"), extended("fd"));
    assert_eq!(hex_of("200'(R)"), extended("fd"));
    assert_eq!(hex_of("200'(-1.5)"), extended("fe"));
    assert_eq!(hex_of("200'(-0.5)"), extended("ff"));
    assert_eq!(hex_of("200'(H)"), extended("ff"));
    assert_eq!(hex_of("200'(2.5)"), format!("200'h{}3", "0".repeat(49)));
    assert_eq!(eval_sv(&scope, "$signed(200'(R)) == -3"), bit_value(true));
    assert_eq!(eval_sv(&scope, "$signed(200'(H)) == -1"), bit_value(true));
    // A width up to 128 bits holds the same integer.
    assert_eq!(hex_of("128'(-2.5)"), format!("128'h{}fd", "f".repeat(30)));
    assert_eq!(
        eval_sv(&scope, "65'(-2.5)").to_string(),
        format!("65'b{}01", "1".repeat(63))
    );
    assert_eq!(hex_of("8'(-2.5)"), "8'hfd");
}

/// A real whose integer does not fit in 128 bits keeps every bit of it in
/// a wider cast, and a narrower cast keeps the low bits: the integer is
/// taken from the real's significand, so it is exact at every width. The
/// bits are what Icarus Verilog 13.0 and Verilator 5.054 print with `%h`
/// for the same reals, as a size cast in Verilator 5.054 and given to a
/// parameter of the same width in both.
#[test]
fn a_size_cast_keeps_every_bit_of_a_real_beyond_128_bits() {
    let scope =
        scope_of_sv("localparam real BIG = 2.0**128; localparam real ODD = 4503599627370497.0;");
    let hex_of = |text: &str| hex(&eval_sv(&scope, text));
    let power = format!("200'h{}1{}", "0".repeat(17), "0".repeat(32));
    let negative = format!("200'h{}{}", "f".repeat(18), "0".repeat(32));
    assert_eq!(hex_of("200'(2.0**128)"), power);
    assert_eq!(hex_of("200'(BIG)"), power);
    assert_eq!(hex_of("200'(-(2.0**128))"), negative);
    assert_eq!(hex_of("200'(-BIG)"), negative);
    assert_eq!(
        hex_of("200'(1e40)"),
        format!("200'h{}1d6329f1c35ca5{}", "0".repeat(16), "0".repeat(20))
    );
    assert_eq!(
        hex_of("200'(-1e40)"),
        "200'hffffffffffffffffe29cd60e3ca35b00000000000000000000"
    );
    assert_eq!(
        hex_of("200'(ODD)"),
        format!("200'h{}1{}1", "0".repeat(36), "0".repeat(12))
    );
    // A cast narrower than the integer keeps its low bits.
    assert_eq!(hex_of("64'(BIG)"), "64'h0000000000000000");
    assert_eq!(hex_of("64'(-BIG)"), "64'h0000000000000000");
    assert_eq!(
        eval_sv(&scope, "129'(BIG)").to_string(),
        format!("129'b1{}", "0".repeat(128))
    );
}

/// A real that is a NaN or an infinity names no integer to round to: a
/// four-state cast is all `x`, as Icarus Verilog 13.0 prints the same real
/// given to a parameter of 200 bits, and a two-state cast all `0` (IEEE
/// 1800-2017 §6.11.2: a two-state type holds no `x`). Verilator 5.054
/// prints `0` for the four-state cast too, and Icarus Verilog 13.0 refuses
/// the size cast.
#[test]
fn a_nan_or_an_infinity_is_unknown_in_a_wide_size_cast() {
    let scope = scope_of_sv(
        "typedef bit [199:0] word_t; localparam real INF = 1.0/0.0; localparam real NAN = 0.0/0.0;",
    );
    let unknown = format!("200'b{}", "x".repeat(200));
    for text in [
        "200'(1.0/0.0)",
        "200'(-1.0/0.0)",
        "200'(0.0/0.0)",
        "200'(INF)",
        "200'(NAN)",
    ] {
        assert_eq!(eval_sv(&scope, text).to_string(), unknown, "{text}");
    }
    assert_eq!(eval_sv(&scope, "9'(INF)").to_string(), "9'bxxxxxxxxx");
    assert_eq!(
        eval_sv(&scope, "word_t'(INF)").to_string(),
        format!("200'b{}", "0".repeat(200))
    );
    assert_eq!(eval_sv(&scope, "longint'(INF)").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "int'(NAN)").to_i128(), Some(0));
}

/// In a width up to 128 bits the conversion reads as both references print
/// it, where the 128-bit conversion it replaces did not: a real of 2^128
/// or more keeps its low bits instead of reading as all zeros or all
/// ones, an odd integer from 2^52 to 2^53 is itself instead of the next
/// even integer, and a negative infinity is no integer, `x` in a
/// four-state type and `0` in a two-state one, instead of all ones. The
/// initializer cases are what both references print for the same
/// declarations; for a size cast and a two-state type, Verilator 5.054.
#[test]
fn a_real_in_a_width_up_to_128_bits_reads_as_the_references_print_it() {
    let scope = scope_of_sv("localparam real ODD = 4503599627370497.0;");
    for (text, target, printed) in [
        (
            "2.0**128 + 2.0**80",
            "logic [100:0] x",
            "101'h00000100000000000000000000",
        ),
        (
            "-(2.0**128 + 2.0**80)",
            "logic [100:0] x",
            "101'h1fffff00000000000000000000",
        ),
        (
            "2.0**128 + 2.0**100",
            "logic [127:0] x",
            "128'h00000010000000000000000000000000",
        ),
        (
            "-(2.0**128 + 2.0**100)",
            "logic [127:0] x",
            "128'hfffffff0000000000000000000000000",
        ),
    ] {
        assert_eq!(hex(&eval_in_sv(&scope, text, target)), printed, "{text}");
    }
    assert_eq!(
        hex(&eval_sv(&scope, "101'(2.0**128 + 2.0**80)")),
        "101'h00000100000000000000000000"
    );
    assert_eq!(
        eval_sv(&scope, "longint'(ODD)").to_i128(),
        Some(4_503_599_627_370_497)
    );
    assert_eq!(
        eval_sv(&scope, "longint'(9007199254740991.0)").to_i128(),
        Some(9_007_199_254_740_991)
    );
    assert_eq!(eval_sv(&scope, "int'(-1.0/0.0)").to_i128(), Some(0));
    assert_eq!(
        eval_sv(&scope, "101'(-1.0/0.0)").to_string(),
        format!("101'b{}", "x".repeat(101))
    );
}

/// A real that initializes an integral value takes the conversion of an
/// assignment, the one a cast to the target's width makes (IEEE 1364-2005
/// §5.4.1; IEEE 1800-2017 §10.8): rounded half away from zero and written
/// in two's complement in the target's width, beyond 128 bits too. The
/// bits are what Icarus Verilog 13.0 and Verilator 5.054 print with `%h`
/// for the same declarations, except `G`, where Verilator 5.054 prints
/// zeros, and `H`, where Icarus Verilog 13.0 prints `x`.
#[test]
fn a_real_that_initializes_a_wide_value_is_written_as_a_cast_writes_it() {
    let scope = scope_of_sv(
        "localparam real R = -2.5; localparam [199:0] A = -2.5; localparam [199:0] B = R; \
         localparam signed [199:0] C = -2.5; localparam [199:0] D = 2.0**128; \
         localparam [199:0] E = -(2.0**128); localparam [199:0] F = 1e40; \
         localparam [199:0] G = 1.0/0.0; localparam bit [199:0] H = 1.0/0.0; \
         localparam longint unsigned I = 2.0**128; \
         function automatic logic [199:0] from_real(input real v); return v; endfunction",
    );
    let bits = |text: &str| eval_sv(&scope, text).to_string();
    for (name, cast) in [
        ("A", "200'(-2.5)"),
        ("B", "200'(R)"),
        ("C", "200'(-2.5)"),
        ("D", "200'(2.0**128)"),
        ("E", "200'(-(2.0**128))"),
        ("F", "200'(1e40)"),
        ("G", "200'(1.0/0.0)"),
        ("from_real(R)", "200'(R)"),
        ("from_real(1e40)", "200'(1e40)"),
    ] {
        assert_eq!(bits(name), bits(cast), "{name}");
    }
    // The bits themselves, as both references print them with `%h`.
    assert_eq!(eval_sv(&scope, "$signed(A) == -3"), bit_value(true));
    assert_eq!(eval_sv(&scope, "C == -3"), bit_value(true));
    for (name, printed) in [
        (
            "D",
            "200'h00000000000000000100000000000000000000000000000000",
        ),
        (
            "E",
            "200'hffffffffffffffffff00000000000000000000000000000000",
        ),
        (
            "F",
            "200'h00000000000000001d6329f1c35ca500000000000000000000",
        ),
    ] {
        assert_eq!(hex(&eval_sv(&scope, name)), printed, "{name}");
    }
    assert_eq!(
        eval_sv(&scope, "H").to_string(),
        format!("200'b{}", "0".repeat(200))
    );
    assert_eq!(eval_sv(&scope, "I").to_u128(), Some(0));
    assert_eq!(
        eval_in_sv(&scope, "-2.5", "logic [199:0] v").to_string(),
        bits("200'(-2.5)")
    );
    assert_eq!(
        eval_in_sv(&scope, "1e40", "bit [199:0] v").to_string(),
        bits("200'(1e40)")
    );
}

fn real_value(real: f64) -> iapyx::typing::Value {
    iapyx::typing::Value::Real(real)
}

// ---- packed structs and unions (§7.2, §7.3) ---------------------------------------

/// A packed struct is one vector as wide as the sum of its members; a member
/// select has the member's type; `packed signed` makes the whole signed.
#[test]
fn packed_structs_sum_their_members() {
    let scope = scope_of_sv(
        "typedef struct packed { logic [3:0] hi; logic [3:0] lo; } pair_t; \
         typedef struct packed signed { logic [3:0] a; logic [3:0] b; } spair_t; \
         typedef struct packed { pair_t p; logic [1:0] tail; } outer_t; \
         localparam pair_t P = 8'hF5; localparam spair_t SP = 8'hF5; localparam outer_t O = 10'h3AB;",
    );
    let pair = DataType::Struct(StructType {
        packed: true,
        union: false,
        sign: Sign::Unsigned,
        members: vec![
            Member {
                name: "hi".to_owned(),
                ty: DataType::vector(4, Sign::Unsigned),
                offset: 4,
            },
            Member {
                name: "lo".to_owned(),
                ty: DataType::vector(4, Sign::Unsigned),
                offset: 0,
            },
        ]
        .into(),
    });
    let ty = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    assert_eq!(scope.get("pair_t"), Some(&Binding::Type(pair.clone())));
    assert_eq!(ty("P"), pair.clone());
    assert_eq!(ty("P").bit_width(), Some(8));
    assert!(ty("P").is_integral());
    assert_eq!(
        ty("P").to_string(),
        "struct packed { logic [3:0] hi, logic [3:0] lo }"
    );
    assert_eq!(typed_sv(&scope, "$bits(P)"), DataType::int());
    assert_eq!(eval_sv(&scope, "$bits(P)").to_i128(), Some(8));
    assert_eq!(
        typed_sv(&scope, "P.hi"),
        DataType::vector(4, Sign::Unsigned)
    );
    assert_eq!(eval_sv(&scope, "P.hi").to_u128(), Some(0xF));
    assert_eq!(eval_sv(&scope, "P.lo").to_u128(), Some(5));
    assert_eq!(eval_sv(&scope, "O.p.lo").to_u128(), Some(0xA));
    assert_eq!(eval_sv(&scope, "O.tail").to_u128(), Some(3));
    assert_eq!(eval_sv(&scope, "O.p").to_string(), "8'b11101010");
    assert_eq!(eval_sv(&scope, "$bits(O)").to_i128(), Some(10));
    assert_eq!(ty("SP").sign(), Some(Sign::Signed));
    assert_eq!(eval_sv(&scope, "SP < 0"), bit_value(true));
    assert_eq!(eval_sv(&scope, "P < 0"), bit_value(false));
    assert_eq!(
        typed_sv(&scope, "P + 1"),
        DataType::vector(32, Sign::Unsigned)
    );
    assert_eq!(
        eval_sv(&scope, "P + 1").to_string(),
        "32'b00000000000000000000000011110110"
    );
    assert_eq!(eval_sv(&scope, "P + 4'd1").to_string(), "8'b11110110");
    assert_eq!(eval_sv(&scope, "SP >>> 4").to_string(), "8'b11111111");
    assert_eq!(eval_sv(&scope, "P == 8'hF5"), bit_value(true));
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_sv_diags(&scope, "P.middle", &mut diagnostics),
        DataType::Error
    );
    assert!(
        diagnostics.messages()[0].contains("no member `middle`"),
        "{:?}",
        diagnostics.messages()
    );
}

fn bit_value(value: bool) -> iapyx::typing::Value {
    iapyx::typing::Value::bit(value)
}

/// An untagged packed union overlays equal-width members at bit zero.
#[test]
fn packed_unions_require_equal_member_widths() {
    let scope = scope_of_sv(
        "typedef struct packed { logic [3:0] hi; logic [3:0] lo; } pair_t; \
         typedef union packed { logic [7:0] whole; pair_t parts; } pu_t; \
         localparam pu_t U = 8'hAB;",
    );
    let ty = scope.get("U").unwrap().ty().unwrap();
    assert_eq!(ty.bit_width(), Some(8));
    assert_eq!(eval_sv(&scope, "$bits(U)").to_i128(), Some(8));
    assert_eq!(eval_sv(&scope, "U.whole").to_string(), "8'b10101011");
    assert_eq!(eval_sv(&scope, "U.parts.hi").to_u128(), Some(0xA));
    assert_eq!(eval_sv(&scope, "U.parts.lo").to_u128(), Some(0xB));
    use iapyx_syntax::ast::{AstNode, ModuleDecl};
    use iapyx_syntax::{Language, SyntaxKind};
    let source = "module m; typedef union packed { logic [7:0] hi; logic [1:0] lo; } ut; endmodule";
    let parse = Language::SystemVerilog.parse(source);
    assert!(parse.is_ok());
    let module =
        ModuleDecl::cast(parse.syntax().child_node(SyntaxKind::MODULE_DECL).unwrap()).unwrap();
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    scope.add_item(&module.items().next().unwrap(), &mut diagnostics);
    let errors = diagnostics.errors();
    assert_eq!(errors.len(), 1, "{:?}", diagnostics.messages());
    assert_eq!(
        &source[errors[0].range.start.as_usize()..errors[0].range.end.as_usize()],
        "lo"
    );
    assert!(errors[0].message.contains("8"), "{:?}", errors[0]);
    assert!(errors[0].message.contains("2"), "{:?}", errors[0]);
}

/// A packed array of a packed struct keeps the element type and the declared
/// bounds of its dimensions: the array query functions read the declared
/// range, and an index gives the element in its own type, with its members
/// (IEEE 1800-2017 §7.4.1, §11.5.1, §20.7). Icarus Verilog 13.0 and Verilator
/// 5.054 print `left=3 right=2 size=2` and read `a` and `5` for an array
/// variable of the same type and value.
#[test]
fn packed_struct_arrays_keep_their_element_and_bounds() {
    let scope = scope_of_sv(
        "typedef struct packed { logic [3:0] x; } A; typedef A [3:2] AA; \
         localparam AA V = 8'hA5;",
    );
    let Some(Binding::Type(element)) = scope.get("A") else {
        panic!("`A` is not a type");
    };
    let array = DataType::PackedArray(PackedArrayType {
        element: Box::new(element.clone()),
        sign: Sign::Unsigned,
        dims: vec![Range::new(3, 2)],
    });
    assert_eq!(scope.get("AA"), Some(&Binding::Type(array.clone())));
    assert_eq!(scope.get("V").unwrap().ty(), Some(&array));
    assert_eq!(array.bit_width(), Some(8));
    assert!(array.is_integral());
    for (expression, expected) in [("$left(V)", 3), ("$right(V)", 2), ("$size(V)", 2)] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    assert_eq!(typed_sv(&scope, "$left(V)"), DataType::int());
    assert_eq!(typed_sv(&scope, "V[3]"), *element);
    assert_eq!(eval_sv(&scope, "V[3]").to_string(), "4'b1010");
    assert_eq!(
        typed_sv(&scope, "V[2].x"),
        DataType::vector(4, Sign::Unsigned)
    );
    assert_eq!(eval_sv(&scope, "V[2].x").to_string(), "4'b0101");
}

/// A select of a packed array of structs counts elements of its first
/// dimension, as a select of any packed array does (IEEE 1800-2017
/// §11.5.1): an index gives the element with the dimensions after the first,
/// a part-select whole elements, and an indexed part-select counts elements.
/// An element has the signedness of its own type, and the array as a whole
/// is unsigned. A member named before any index is an error. Verilator 5.054
/// reads the same values and widths; Icarus Verilog 13.0 reads a part-select
/// of a signed struct's elements as signed, where a select is unsigned here.
#[test]
fn selects_of_packed_struct_arrays_count_elements() {
    let scope = scope_of_sv(
        "typedef struct packed { logic [3:0] x; logic [3:0] y; } cell_t; \
         typedef cell_t [1:0][3:2] grid_t; localparam grid_t W = 32'h12345678; \
         typedef cell_t [3:2] row_only_t; typedef row_only_t [1:0] rows_t; localparam rows_t N = 32'h12345678; \
         localparam cell_t [3:2] P = 8'h5A; \
         typedef struct packed signed { logic [3:0] x; } signed_t; typedef signed_t [1:0] signed_row_t; \
         localparam signed_row_t SV = 8'h80; \
         typedef struct packed { logic [1:0] tail; cell_t [1:0] inner; } outer_t; \
         localparam outer_t O = 18'h2A55A;",
    );
    let ty = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    let named = |name: &str| match scope.get(name) {
        Some(Binding::Type(ty)) => ty.clone(),
        _ => panic!("`{name}` is not a type"),
    };
    let cell = named("cell_t");
    let array = |dims: Vec<Range>| {
        DataType::PackedArray(PackedArrayType {
            element: Box::new(cell.clone()),
            sign: Sign::Unsigned,
            dims,
        })
    };
    let row = array(vec![Range::new(3, 2)]);
    assert_eq!(ty("W"), array(vec![Range::new(1, 0), Range::new(3, 2)]));
    // The same array through a typedef of its row, and through the
    // dimensions written after a type name in a declaration.
    assert_eq!(named("rows_t"), ty("W"));
    assert_eq!(ty("P"), row);
    assert_eq!(
        ty("W").to_string(),
        "struct packed { logic [3:0] x, logic [3:0] y } [1:0] [3:2]"
    );
    for (expression, expected) in [
        ("$left(W)", 1),
        ("$right(W)", 0),
        ("$size(W)", 2),
        ("$left(W, 2)", 3),
        ("$right(W, 2)", 2),
        ("$size(W, 2)", 2),
        ("$size(W, 3)", 8),
        ("$left(W, 3)", 7),
        ("$dimensions(W)", 3),
        ("$unpacked_dimensions(W)", 0),
        ("$dimensions(N)", 3),
        ("$left(P)", 3),
        ("$right(P)", 2),
        ("$size(P)", 2),
        ("$bits(W)", 32),
        ("$bits(W[0])", 16),
        ("$bits(W[0][3])", 8),
        ("$bits(SV[1])", 4),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    assert_eq!(typed_sv(&scope, "W[0]"), row);
    assert_eq!(typed_sv(&scope, "W[0][3]"), cell);
    assert_eq!(
        typed_sv(&scope, "W[0][3].x"),
        DataType::vector(4, Sign::Unsigned)
    );
    for (expression, expected) in [
        ("W[1]", "16'b0001001000110100"),
        ("W[0]", "16'b0101011001111000"),
        ("W[0][3]", "8'b01010110"),
        ("W[0][3].x", "4'b0101"),
        ("W[0][2].y", "4'b1000"),
        ("W[1][3].x", "4'b0001"),
        ("W[1][2].y", "4'b0100"),
        ("W[1:0]", "32'b00010010001101000101011001111000"),
        ("W[0][3:2]", "16'b0101011001111000"),
        ("W[1 +: 1]", "16'b0001001000110100"),
        ("W[0][2 +: 2]", "16'b0101011001111000"),
        ("W[0][3 -: 2]", "16'b0101011001111000"),
        ("W[0][2 -: 2]", "16'b01111000xxxxxxxx"),
        ("N[1][3]", "8'b00010010"),
        ("N[0][2].y", "4'b1000"),
        ("P[2]", "8'b01011010"),
        ("O.tail", "2'b10"),
        ("O.inner[1]", "8'b10100101"),
        ("O.inner[1].x", "4'b1010"),
        ("O.inner[0].y", "4'b1010"),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
    assert_eq!(typed_sv(&scope, "W[2]"), row);
    assert_eq!(eval_sv(&scope, "W[2]").to_string(), "16'bxxxxxxxxxxxxxxxx");
    let signed = named("signed_t");
    assert_eq!(signed.sign(), Some(Sign::Signed));
    assert_eq!(ty("SV").sign(), Some(Sign::Unsigned));
    assert_eq!(typed_sv(&scope, "SV[1]"), signed);
    assert_eq!(eval_sv(&scope, "SV[1]").to_i128(), Some(-8));
    assert_eq!(eval_sv(&scope, "SV[1] < 0"), bit_value(true));
    assert_eq!(eval_sv(&scope, "SV[0] < 0"), bit_value(false));
    assert_eq!(eval_sv(&scope, "SV < 0"), bit_value(false));
    assert_eq!(eval_sv(&scope, "$signed(SV) < 0"), bit_value(true));
    assert_eq!(
        typed_sv(&scope, "$signed(SV)"),
        ty("SV").with_sign(Sign::Signed)
    );
    assert_eq!(
        typed_sv(&scope, "SV[1:0] < 0"),
        DataType::vector(1, Sign::Unsigned)
    );
    assert_eq!(eval_sv(&scope, "SV[1:0] < 0"), bit_value(false));
    for expression in ["W.x", "SV.x", "O.inner.x"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, expression, &mut diagnostics),
            DataType::Error,
            "{expression}"
        );
        assert!(
            diagnostics.messages()[0].contains("has no member"),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }
}

#[test]
fn packed_struct_array_signing_casts_keep_the_array_type() {
    let scope = scope_of_sv(
        "typedef struct packed signed { logic [3:0] x; } S; typedef S [3:2] T; \
         localparam T V = 8'hA5;",
    );
    let array = scope.get("V").unwrap().ty().unwrap();
    for (cast, sign, expected) in [
        ("signed'(V)", Sign::Signed, -91),
        ("$signed(V)", Sign::Signed, -91),
        ("unsigned'(V)", Sign::Unsigned, 165),
        ("$unsigned(V)", Sign::Unsigned, 165),
    ] {
        assert_eq!(typed_sv(&scope, cast), array.with_sign(sign), "{cast}");
        assert_eq!(eval_sv(&scope, cast).to_i128(), Some(expected), "{cast}");
    }
    assert_eq!(eval_sv(&scope, "signed'(V) < 0"), bit_value(true));
}

#[test]
fn packed_struct_arrays_keep_separately_signed_inner_dimensions() {
    let mut scope = scope_of_sv(
        "typedef struct packed { logic [3:0] x; } S; typedef S [3:2] row_t; \
         localparam row_t R = 8'hA5;",
    );
    let row = typed_sv(&scope, "signed'(R)");
    scope.insert("signed_row_t", Binding::Type(row.clone()));
    let grid = declared_in(&scope, Language::SystemVerilog, "signed_row_t [5:4] grid");
    scope.insert(
        "G",
        Binding::constant(grid, Value::int(0xA512, 16, Sign::Unsigned)),
    );

    assert_eq!(typed_sv(&scope, "G[5]"), row);
    for (expression, expected) in [
        ("$dimensions(G)", 3),
        ("$left(G)", 5),
        ("$left(G, 2)", 3),
        ("$size(G, 3)", 4),
        ("G[5] < 0", 1),
        ("G[5:5] < 0", 0),
        ("G[5][2].x", 5),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
}

#[test]
fn packed_struct_array_slices_keep_the_selected_dimension() {
    let scope = scope_of_sv(
        "typedef struct packed signed { logic [3:0] x; } S; typedef S [3:2] T; \
         localparam T V = 8'hA5; typedef S [2:4] U; localparam U A = 12'hA51; int pos; \
         function automatic T shifted(input int i); T t; t = V; \
         t[i +: 1] >>>= 1; t[2:2] >>>= 1; return t; endfunction",
    );
    for (expression, expected) in [
        ("V[3] < 0", 1),
        ("V[3:3] < 0", 0),
        ("V[3 +: 1] < 0", 0),
        ("V[3 -: 1] < 0", 0),
        ("$size(V[3:3])", 1),
        ("$left(V[3:2])", 3),
        ("$right(V[3:2])", 2),
        ("$dimensions(V[3:3])", 2),
        ("$size(V[3:3], 2)", 4),
        ("$left(A[2:3])", 2),
        ("$right(A[2:3])", 3),
        ("A[2:3]", 0xA5),
        ("$size(V[3 +: 1])", 1),
        ("$left(V[(2 + 1) -: 1])", 3),
        ("$right(A[3 +: 2])", 4),
        ("$left(A[3 -: 2])", 2),
        ("$left(V[pos +: 1])", 2),
        ("$right(A[pos -: 2])", 4),
        ("shifted(3)", 0x52),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
}

#[test]
fn packed_struct_array_slice_types_allow_runtime_system_functions() {
    let scope = scope_of_sv(
        "typedef struct packed { logic [3:0] x; } S; typedef S [3:2] T; \
         localparam T V = 8'hA5;",
    );
    let expected = typed_sv(&scope, "V[2:2]");
    for (base, direction) in [("$time()", "+:"), ("$urandom()", "-:")] {
        let slice = format!("V[{base} {direction} 1]");
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, &slice, &mut diagnostics),
            expected,
            "{slice}: {diagnostics:?}"
        );
        assert!(diagnostics.is_empty(), "{slice}: {diagnostics:?}");
        assert_eq!(
            eval_sv(&scope, &format!("$bits({slice})")).to_i128(),
            Some(4)
        );

        assert!(eval_sv_diags(&scope, &slice, &mut diagnostics).is_none());
        assert!(
            diagnostics
                .errors()
                .iter()
                .any(|error| { error.message.contains("not a constant system function") }),
            "{slice}: {diagnostics:?}"
        );
    }
}

#[test]
fn packed_struct_array_slice_base_keeps_a_failing_constant_call() {
    let scope = scope_of_sv(
        "typedef struct packed { logic [3:0] x; } A; typedef A [3:2] AA; \
         localparam AA V = 8'hA5; int pos; localparam int values[2] = '{1, 2}; \
         function automatic int base(); return values.nothing(); endfunction \
         function automatic int runtime_base(); return pos; endfunction \
         function automatic int bad_width(); return V[2 +: $time()]; endfunction \
         function automatic int missing_base(); return missing; endfunction",
    );
    for (expression, message) in [
        ("$left(V[base() +: 1])", "not a method"),
        ("$left(V[base() -: 1])", "not a method"),
        ("$left(V[missing_base() +: 1])", "missing"),
        ("$bits(V[missing_base() + $time() +: 1])", "missing"),
        ("$bits(V[bad_width() -: 1])", "$time"),
        ("$bits(V[$urandom(missing) -: 1])", "missing"),
        ("$bits(V[$realtime() +: 1])", "not an integer"),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, expression, &mut diagnostics),
            DataType::Error,
            "{expression}"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|text| text.contains(message)),
            "{expression}: {diagnostics:?}"
        );
    }
    assert_eq!(eval_sv(&scope, "$left(V[pos +: 1])").to_i128(), Some(2));
    assert_eq!(
        eval_sv(&scope, "$left(V[runtime_base() +: 1])").to_i128(),
        Some(2)
    );
}

#[test]
fn packed_struct_array_compound_assignment_reads_a_signed_element() {
    let scope = scope_of_sv(
        "typedef struct packed signed { logic [3:0] x; } S; typedef S [3:2] T; \
         function automatic T compound(); T t = 8'hA5; t[3] /= 2.0; return t; endfunction \
         function automatic T expanded(); T t = 8'hA5; t[3] = t[3] / 2.0; return t; endfunction",
    );
    for expression in ["expanded()", "compound()"] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(0xD5),
            "{expression}"
        );
    }
}

#[test]
fn packed_struct_array_missing_bits_take_the_selected_type_default() {
    let scope = scope_of_sv(
        "typedef struct packed { bit [3:0] x; } B; typedef B [3:2] Bs; localparam Bs BV = 8'hA5; \
         typedef struct packed { logic [3:0] x; } L; typedef L [3:2] Ls; localparam Ls LV = 8'hA5; \
         function automatic Bs counted(); Bs t = BV; t[4:3]++; return t; endfunction",
    );
    for (expression, expected) in [
        ("$isunknown(BV[9])", "1'b0"),
        ("BV[2'bxx]", "4'b0000"),
        ("BV[4:3]", "8'b00001010"),
        ("$isunknown(LV[9])", "1'b1"),
        ("LV[2'bxx]", "4'bxxxx"),
        ("LV[4:3]", "8'bxxxx1010"),
        ("counted()", "8'b10110101"),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
}

/// A select of a two-state vector reads `0` for a bit outside the declared
/// range and for an unknown index; one of a four-state vector reads `x`
/// (IEEE 1800-2017 §11.5.1).
#[test]
fn two_state_selects_read_zero_outside_the_declared_range() {
    let scope = scope_of_sv("localparam bit [7:0] BB = 8'hA5; localparam logic [7:0] LL = 8'hA5;");
    for (expression, expected) in [
        ("BB[2]", "1'b1"),
        ("BB[7:4]", "4'b1010"),
        ("BB[9]", "1'b0"),
        ("BB[9:9]", "1'b0"),
        ("BB[9:6]", "4'b0010"),
        ("BB[6 +: 4]", "4'b0010"),
        ("BB[2'bxx]", "1'b0"),
        ("LL[9]", "1'bx"),
        ("LL[9:6]", "4'bxx10"),
        ("LL[6 +: 4]", "4'bxx10"),
        ("LL[2'bxx]", "1'bx"),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
}

/// A second select follows an element of an unpacked array, which is a
/// value of a type of its own, and a part select, which leaves a vector; a
/// bit select leaves one bit, which no select reads again (IEEE 1364-2005
/// §5.2.1, Annex A.8.4; IEEE 1800-2017 §11.5.1, Annex A.8.4). Verilator 5.054
/// rejects the last with `Illegal bit or array select; type does not have a
/// bit range`. Icarus Verilog 13.0 accepts the program and reads the last
/// select alone, `V[0]`, which `elaboration-coverage.md` records.
#[test]
fn a_bit_select_leaves_one_bit_which_no_select_reads_again() {
    let scope = scope_of_sv(
        "localparam [7:0] V = 8'hA5; localparam P = 1; localparam int A[2] = '{1, 2}; \
         localparam logic [1:0][3:0] K = 8'hA5;",
    );
    for (expression, expected) in [
        ("A[1][5]", "1'b0"),
        ("A[1][31]", "1'b0"),
        ("A[1][1:0]", "2'b10"),
        ("A[1][1+:2]", "2'b01"),
        ("V[3:1][1]", "1'b1"),
        ("V[3:1][1:0]", "2'b10"),
        ("K[1][2]", "1'b0"),
        ("K[1][1:0]", "2'b10"),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
    for expression in [
        "V[1][0]",
        "V[P][0]",
        "V[1][P]",
        "V[2 +: 1][0]",
        "A[1][5][0]",
        "V[3:1][1][0]",
        "K[1][2][0]",
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, expression, &mut diagnostics),
            None,
            "{expression}"
        );
        assert!(
            diagnostics.messages().iter().any(|message| message
                .contains("a bit select reads one bit, which no select reads again")),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }
    // What a constant function writes is selected as what it reads.
    let scope = scope_of_sv(
        "function automatic int put(); logic [7:0] L = 8'hA5; L[1][0] = 1'b1; return L; endfunction",
    );
    let mut diagnostics = Diagnostics::new();
    let call = expr_sv("put()");
    assert_eq!(
        common::with_scope(&scope, &mut diagnostics, |evaluator| {
            evaluator.evaluate(&call, None)
        }),
        None
    );
    assert!(
        diagnostics
            .messages()
            .iter()
            .any(|message| message.contains("a bit select reads one bit")),
        "{:?}",
        diagnostics.messages()
    );
}

/// A select is read up to the widest a value may be, an indexed part select
/// and a fixed part select alike, and one wider is reported where it is
/// written.
#[test]
fn a_select_is_read_up_to_the_widest_value() {
    let scope = scope_of_sv("localparam [7:0] V = 8'hA5;");
    let (Value::Int(indexed, _), Value::Int(fixed, _)) = (
        eval_sv(&scope, "V[0+:1048576]"),
        eval_sv(&scope, "V[1048575:0]"),
    ) else {
        panic!("a select gives an integral value");
    };
    assert_eq!(indexed.width(), 1 << 20);
    assert_eq!(indexed, fixed);
    assert_eq!(
        indexed.part_select(7, 0).map(|bits| bits.to_string()),
        Some("10100101".to_owned())
    );
    for expression in ["V[0+:1048577]", "V[1048576:0]", "V[0+:128'h1_0000_0000]"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, expression, &mut diagnostics),
            None,
            "{expression}"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains("the select is too wide")),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }
}

/// The same fill reads `0` in the two-state integer atom types and in a
/// packed array of a two-state element, and `x` in a four-state one
/// (IEEE 1800-2017 §11.5.1).
#[test]
fn two_state_atom_types_and_packed_arrays_read_zero_outside_the_declared_range() {
    let scope = scope_of_sv(
        "localparam byte BY = 8'hA5; localparam shortint SH = 16'hA5A5; \
         localparam int IN = 32'h5A5A5A5A; localparam longint LO = 64'h5A5A5A5A5A5A5A5A; \
         localparam integer N = 32'd1; localparam time T = 64'd1; \
         localparam bit [3:0][7:0] PA = 32'h12345678; localparam logic [3:0][7:0] PL = 32'h12345678;",
    );
    for (expression, expected) in [
        ("BY[7]", "1'b1"),
        ("BY[9]", "1'b0"),
        ("BY[9:8]", "2'b00"),
        ("SH[20]", "1'b0"),
        ("IN[40]", "1'b0"),
        ("IN[40:33]", "8'b00000000"),
        ("IN[1'bx]", "1'b0"),
        ("LO[70]", "1'b0"),
        ("N[40]", "1'bx"),
        ("N[1'bx]", "1'bx"),
        ("T[70]", "1'bx"),
        ("PA[3]", "8'b00010010"),
        ("PA[4]", "8'b00000000"),
        ("PA[5:3]", "24'b000000000000000000010010"),
        ("PA[2'bxx]", "8'b00000000"),
        ("PL[4]", "8'bxxxxxxxx"),
        ("PL[2'bxx]", "8'bxxxxxxxx"),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
}

/// A select after a concatenation or after a replication reads the operands
/// as one unsigned vector (IEEE 1800-2017 Annex A.8.1, A.8.4; §11.4.12), as
/// a select reads a constant of a name (§11.5.1): the result is unsigned,
/// takes the width of its select, and a position outside the vector reads
/// the default of a four-state type. Icarus Verilog 13.0 reports a syntax
/// error at each such select. Verilator 5.054 reads the ones inside the
/// vector as this crate does, `xxxx` for a select that reaches below bit
/// zero, `0` and another value where one reaches above the top, and stops
/// on an index with an `x`.
#[test]
fn a_select_after_a_concatenation_or_a_replication_reads_one_unsigned_vector() {
    let scope = scope_of_sv(
        "localparam [7:0] u8 = 8'hA5; localparam [3:0] u4 = 4'h3; \
         localparam signed [7:0] s8 = -8'sd3; localparam [3:0] x4 = 4'b1x01;",
    );
    for (expression, expected) in [
        ("{u8, u4}[7:4]", "4'b0101"),
        ("{u8, u4}[11:8]", "4'b1010"),
        ("{u8, u4}[5]", "1'b0"),
        ("{u8, u4}[7]", "1'b0"),
        ("{2{u4}}[6:3]", "4'b0110"),
        ("{2{s8}}[12:9]", "4'b1110"),
        ("{x4, u4}[6:3]", "4'bx010"),
        ("{ {u8, u4}[7:4], 1'b1 }", "5'b01011"),
        ("{u8, u4}[0-:4]", "4'b1xxx"),
        ("{u8, u4}[9+:4]", "4'bx101"),
        ("{u8, u4}[-2+:4]", "4'b11xx"),
        ("{u8, u4}[12]", "1'bx"),
        ("{u8, u4}[13:11]", "3'bxx1"),
        ("{u8, u4}[-1]", "1'bx"),
        ("{u8, u4}[1'bx]", "1'bx"),
        ("{u8, u4}[1'bx+:4]", "4'bxxxx"),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
    let four = [Range::new(3, 0)];
    for expression in ["{u8, u4}[7:4]", "{2{s8}}[12:9]"] {
        assert_eq!(
            typed_sv(&scope, expression),
            vector(ElementType::Logic, Sign::Unsigned, &four),
            "{expression}"
        );
    }
    assert_eq!(
        typed_sv(&scope, "{u8, u4}[5]"),
        vector(ElementType::Logic, Sign::Unsigned, &[])
    );
    // The select is unsigned, so a wider target extends it with zeros
    // whatever the target's signing.
    for target in ["logic [11:0] t", "logic signed [11:0] t"] {
        assert_eq!(
            eval_in_sv(&scope, "{u8, u4}[7:4]", target).to_string(),
            "12'b000000000101",
            "{target}"
        );
    }
    assert_eq!(eval_sv(&scope, "$bits({u8, u4}[7:4])").to_i128(), Some(4));
    assert_eq!(eval_sv(&scope, "$bits({2{u4}}[6:3])").to_i128(), Some(4));
    for (expression, message) in [
        (
            "{u8, u4}[2:9]",
            "the left bound of a part-select is on the wrong side of its right bound",
        ),
        (
            "{u8, u4}[2+:0]",
            "the width of an indexed part-select shall be positive",
        ),
        (
            "{2{ {0{u4}}[0], 1'b1 }}",
            "a select of a replication with a zero count",
        ),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, expression, &mut diagnostics),
            DataType::Error,
            "{expression}"
        );
        assert!(
            diagnostics.messages()[0].contains(message),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }
}

/// A replication with a count of zero has no bits, and is legal only
/// within a concatenation that has an operand of a positive size (IEEE
/// 1800-2017 §11.4.12.1). There the concatenation ignores it: it gives the
/// vector neither a width nor a state type, so a select reads `0` outside a
/// vector of two-state operands and `x` outside a four-state one (§11.3.4,
/// §11.5.1). Alone, alone in its own braces or in their parentheses, beside
/// operands that are all ignored, and as the list a replication repeats, it
/// is an error. Its own operands are still read, so a real among them is
/// reported, and a select of it names no bit. Icarus Verilog 13.0 reads the
/// concatenations with another operand and rejects the rest with
/// `Concatenation repeat may not be zero in this context`; Verilator 5.054
/// reads the same and rejects the rest with `Replication value of 0 is only
/// legal under a concatenation`.
#[test]
fn a_replication_with_a_count_of_zero_is_ignored_beside_an_operand_of_a_positive_size() {
    let scope = scope_of_sv(
        "localparam [7:0] u8 = 8'hA5; localparam [3:0] u4 = 4'h3; localparam bit [7:0] t8 = 8'hA5; \
         parameter N = 0;",
    );
    for (expression, width, expected) in [
        ("{ {0{u4}}, u8 }", 8, "10100101"),
        ("{u8, {0{u4}} }", 8, "10100101"),
        ("{ ({0{u4}}), u8 }", 8, "10100101"),
        ("{ {N{u4}}, u8 }", 8, "10100101"),
        ("{ {0{ {u4, u4} }}, u8 }", 8, "10100101"),
        ("{2{ {0{u4}}, u8 }}", 16, "1010010110100101"),
        ("{ {0{u4}}, {0{u4}}, u8, {0{u4}} }", 8, "10100101"),
        (
            "{3{ {0{u4}}, {0{u4}}, u8, {0{u4}} }}",
            24,
            "101001011010010110100101",
        ),
    ] {
        assert_eq!(
            typed_sv(&scope, expression),
            vector(
                ElementType::Logic,
                Sign::Unsigned,
                &[Range::new(i128::from(width) - 1, 0)]
            ),
            "{expression}"
        );
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            format!("{width}'b{expected}"),
            "{expression}"
        );
    }
    // Read the same in Verilog-2005.
    let verilog =
        scope_of("localparam [7:0] u8 = 8'hA5; localparam [3:0] u4 = 4'h3; parameter N = 0;");
    for expression in ["{ {0{u4}}, u8 }", "{ {N{u4}}, u8 }"] {
        assert_eq!(
            eval(&verilog, expression).to_string(),
            "8'b10100101",
            "{expression}"
        );
    }

    for (expression, expected) in [
        ("{ {0{t8}}, t8 }[8]", "1'b0"),
        ("{ {2{t8}}, t8 }[24]", "1'b0"),
        ("{ {0{t8}}, u8 }[8]", "1'bx"),
        ("{ {2{u8}}, t8 }[24]", "1'bx"),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }

    let alone = "a replication with a count of zero shall appear only in a concatenation with an \
                 operand of a positive size";
    for (expression, message) in [
        ("{0{u4}}", "a replication count shall be positive"),
        ("{ {0{u4}} }", alone),
        ("{ ({0{u4}}) }", alone),
        ("{ {0{u4}}, {0{u4}} }", alone),
        ("{3{ {0{u4}} }}", alone),
        ("{2{ {0{u4}}, {0{u4}} }}", alone),
        (
            "{ {0{1.5}}, 4'hF }",
            "an operand of a concatenation shall be integral, and this is a real",
        ),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, expression, &mut diagnostics),
            DataType::Error,
            "{expression}"
        );
        assert_eq!(diagnostics.messages(), [message], "{expression}");
    }
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_sv_diags(&scope, "{ {0{u4}}[3], 4'hF }", &mut diagnostics),
        DataType::Error
    );
    assert_eq!(
        diagnostics.unsupported_constructs()[0].message,
        "a select of a replication with a zero count is not supported yet"
    );
}

#[test]
fn concatenation_selects_preserve_the_state_type_of_the_operands() {
    let scope =
        scope_of_sv("localparam bit [3:0] A = 4'hA, B = 4'h3; localparam logic [3:0] L = 4'h3;");
    for (operand, element, outside, partial) in [
        ("{A, B}", ElementType::Bit, "1'b0", "3'b001"),
        ("{2{A}}", ElementType::Bit, "1'b0", "3'b001"),
        ("{A, L}", ElementType::Logic, "1'bx", "3'bxx1"),
        ("{L, A}", ElementType::Logic, "1'bx", "3'bxx0"),
        ("{1{A, L}}", ElementType::Logic, "1'bx", "3'bxx1"),
    ] {
        assert_eq!(
            typed_sv(&scope, &format!("{operand}[7:4]")),
            vector(element, Sign::Unsigned, &[Range::new(3, 0)]),
            "{operand}"
        );
        for (select, expected) in [("[8]", outside), ("[1'bx]", outside), ("[7+:3]", partial)] {
            let expression = format!("{operand}{select}");
            assert_eq!(
                eval_sv(&scope, &expression).to_string(),
                expected,
                "{expression}"
            );
        }
    }

    // A one-bit concatenation has no explicit packed dimension.
    assert_eq!(typed_sv(&scope, "{A[0]}[0]"), DataType::bit());
    assert_eq!(typed_sv(&scope, "{1{A[0]}}[0]"), DataType::bit());
}

/// An operand of a concatenation that an operator, a conditional or a cast
/// computes gives the vector the state type of its expression (IEEE
/// 1800-2017 §11.4.12, §11.5.1, §6.11.2). The elaborator's constant
/// evaluator reads the family through this evaluator (#519), so one
/// reading serves both. An
/// operator, a conditional (its predicate too) or a replication gives a
/// two-state type to the vector when each of its operands does and its
/// value holds no unknown bit. A data type cast uses the state of its type,
/// a signing cast keeps the operand's concatenation state, and a call
/// uses the state of its return type. A bare number literal in a
/// concatenation is four-state whatever its digits (§5.7). Inside an
/// operator it is two-state when its value holds no unknown bit. The first
/// eight rows are those of the issue, for `localparam bit [7:0] A = 8'h5A,
/// B = 8'hA5`; elaboration reads every row through this evaluator (#519),
/// and `tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family`
/// holds a parameter to it.
#[test]
fn computed_and_cast_operands_of_a_concatenation_have_the_state_type_of_their_operands() {
    let scope = scope_of_sv(
        "localparam bit [7:0] A = 8'h5A, B = 8'hA5, ZERO = 0; localparam logic [7:0] C = 8'h5A; \
         localparam logic [7:0] X = 8'hx0; localparam bit Y = 1'b1, N = 1'b0; \
         function automatic bit [7:0] mask(); mask = 8'h5A; endfunction \
         function automatic int tally(input int n); if (n == 0) return 0; return 1 + tally(n-1); endfunction \
         function automatic logic [7:0] wide(); wide = 8'h5A; endfunction",
    );
    let eight = [Range::new(7, 0)];
    for (expression, expected) in [
        ("{A + 8'd0, B}[9+:8]", "8'b00101101"),
        ("{A & 8'hFF, B}[9+:8]", "8'b00101101"),
        ("{A == B, B}[9+:8]", "8'b00000000"),
        ("{A ? B : A, B}[9+:8]", "8'b01010010"),
        ("{bit'(8'h5A), B}[9+:8]", "8'b00000000"),
        ("{~A, B}[9+:8]", "8'b01010010"),
        ("{A[7:0], B}[9+:8]", "8'b00101101"),
        ("{ {A, B} }[9+:8]", "8'b00101101"),
    ] {
        assert_eq!(
            typed_sv(&scope, expression),
            vector(ElementType::Bit, Sign::Unsigned, &eight),
            "{expression}"
        );
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }

    // Every class of operator, and a replication of computed operands.
    for (expression, expected) in [
        ("{A * 8'd1, B}[9+:8]", "8'b00101101"),
        ("{A - 8'd0, B}[9+:8]", "8'b00101101"),
        ("{A % 8'd3, B}[9+:8]", "8'b00000000"),
        ("{A | 8'd0, B}[9+:8]", "8'b00101101"),
        ("{A ^ 8'd0, B}[9+:8]", "8'b00101101"),
        ("{A ** 8'd1, B}[9+:8]", "8'b00101101"),
        ("{A << 8'd1, B}[9+:8]", "8'b01011010"),
        ("{A >> 8'd1, B}[9+:8]", "8'b00010110"),
        ("{A != B, B}[9+:8]", "8'b00000000"),
        ("{A < B, B}[8+:2]", "2'b01"),
        ("{A >= B, B}[8+:2]", "2'b00"),
        ("{(A == B) || (A != B), B}[8+:2]", "2'b01"),
        ("{!A, B}[8+:2]", "2'b00"),
        ("{|A, B}[8+:2]", "2'b01"),
        ("{&A, B}[8+:2]", "2'b00"),
        ("{^A, B}[8+:2]", "2'b00"),
        ("{A ? A : B, B}[9+:8]", "8'b00101101"),
        ("{A == B ? A : B, B}[9+:8]", "8'b01010010"),
        ("{2{A + 8'd0}}[17:9]", "9'b000101101"),
        ("{2{A == B}}[2:1]", "2'b00"),
        ("{ {A + 8'd0, B} }[9+:8]", "8'b00101101"),
        // Data type casts and calls use their result type. Signing casts
        // keep the state their operand would give a concatenation.
        ("{byte'(8'h5A), B}[9+:8]", "8'b00101101"),
        ("{byte'(C), B}[9+:8]", "8'b00101101"),
        ("{bit'(8'hx0), B}[9+:8]", "8'b00000000"),
        ("{int'(C), B}[40+:8]", "8'b00000000"),
        ("{unsigned'(A), B}[9+:8]", "8'b00101101"),
        ("{signed'(A + 8'd0), B}[9+:8]", "8'b00101101"),
        ("{signed'(A << 8'd1), B}[9+:8]", "8'b01011010"),
        ("{signed'(8'd1 + 8'd2), B}[9+:8]", "8'b00000001"),
        ("{unsigned'(A + 8'd0), B}[9+:8]", "8'b00101101"),
        ("{unsigned'(signed'(A + 8'd0)), B}[9+:8]", "8'b00101101"),
        ("{$bits(A), B}[40+:8]", "8'b00000000"),
        ("{$clog2(B), B}[40+:8]", "8'b00000000"),
        ("{$countones(A), B}[40+:8]", "8'b00000000"),
        ("{mask(), B}[9+:8]", "8'b00101101"),
        ("{$onehot(A), B}[8+:2]", "2'b00"),
    ] {
        let ty = typed_sv(&scope, expression);
        assert!(ty.is_two_state(), "{expression}: {ty}");
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
    for (expression, expected) in [
        ("{logic'(A), B}[9+:8]", "8'bxxxxxxxx"),
        ("{integer'(A), B}[40+:8]", "8'bxxxxxxxx"),
        ("{signed'(8'h5A), B}[9+:8]", "8'bx0101101"),
        ("{signed'(8'h5A) + 8'd0, B}[9+:8]", "8'bx0101101"),
        ("{signed'(A + C), B}[9+:8]", "8'bx1011010"),
        ("{wide(), B}[9+:8]", "8'bx0101101"),
    ] {
        let ty = typed_sv(&scope, expression);
        assert!(!ty.is_two_state(), "{expression}: {ty}");
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }

    // A literal standing as an operand and a four-state operand with known
    // bits stay four-state, in a select wholly, partly or not at all outside
    // the vector.
    for (expression, expected) in [
        ("{8'h5A, 8'hA5}[9+:8]", "8'bx0101101"),
        ("{A, C}[9+:8]", "8'bx0101101"),
        ("{C, B}[9+:8]", "8'bx0101101"),
        ("{A + C, B}[9+:8]", "8'bx1011010"),
        ("{A + 8'hx0, B}[9+:8]", "8'bxxxxxxxx"),
        ("{A & 8'hx0 & 8'd0, B}[9+:8]", "8'bx0000000"),
        ("{A, C}[33+:8]", "8'bxxxxxxxx"),
        ("{A, C}[15+:3]", "3'bxx0"),
        ("{A, C}[-2+:4]", "4'b10xx"),
        ("{A, C}[9:7]", "3'b100"),
        ("{(8'h5A), B}[9+:8]", "8'bx0101101"),
        ("{(8'h01:8'h5A:8'hFF), B}[9+:8]", "8'bx0101101"),
        ("{'1, A}[8+:2]", "2'bx1"),
        ("{A & 'x, B}[9+:8]", "8'bx0x0xx0x"),
        // An arm of a four-state type, selected or left.
        ("{Y ? A : C, B}[9+:8]", "8'bx0101101"),
        ("{N ? C : A, B}[9+:8]", "8'bx0101101"),
        ("{Y ? A : 8'hx0, B}[9+:8]", "8'bx0101101"),
    ] {
        let ty = typed_sv(&scope, expression);
        assert!(!ty.is_two_state(), "{expression}: {ty}");
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
    for (expression, expected) in [
        ("{A, B}[33+:8]", "8'b00000000"),
        ("{A + 8'd0, B}[33+:8]", "8'b00000000"),
        ("{A, B}[-2+:4]", "4'b0100"),
        ("{A, B}[9:7]", "3'b101"),
        ("{A, B}[9+:8]", "8'b00101101"),
        ("{(A:A:A), B}[9+:8]", "8'b00101101"),
        ("{A & '1, B}[9+:8]", "8'b00101101"),
        // The arm a known condition leaves is typed and not run (IEEE
        // 1800-2017 §11.4.11), so an unknown bit that only its evaluation
        // would produce, in an operator, in a nested concatenation or in a
        // call, is not seen. Elaboration reads these rows through this evaluator
        // (#518, #519).
        ("{Y ? A : (A / 8'd0), B}[9+:8]", "8'b00101101"),
        ("{Y ? A : {A / 8'd0}, B}[9+:8]", "8'b00101101"),
        ("{N ? (A / 8'd0) : A, B}[9+:8]", "8'b00101101"),
        ("{Y ? A : $clog2(X), B}[40+:8]", "8'b00000000"),
        ("{Y ? A : tally(64), B}[40+:8]", "8'b00000000"),
        ("{N ? tally(64) : A, B}[40+:8]", "8'b00000000"),
        ("{Y ? A : {tally(64)}, B}[39:32]", "8'b00000000"),
        ("{Y ? A : {tally(2){A}}, B}[23:16]", "8'b00000000"),
        ("{Y ? A : $signed($clog2(X)), B}[40+:8]", "8'b00000000"),
        ("{N ? $unsigned($clog2(X)) : A, B}[40+:8]", "8'b00000000"),
        ("{N ? $clog2(X) : A, B}[40+:8]", "8'b00000000"),
    ] {
        let ty = typed_sv(&scope, expression);
        assert!(ty.is_two_state(), "{expression}: {ty}");
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }

    // An unknown bit produced in the arm the condition selects is read,
    // although the types of the operands give the select a two-state type.
    for (expression, expected) in [
        ("{Y ? (A / 8'd0) : A, B}[9+:8]", "8'bxxxxxxxx"),
        ("{N ? A : (A / 8'd0), B}[9+:8]", "8'bxxxxxxxx"),
    ] {
        assert!(typed_sv(&scope, expression).is_two_state(), "{expression}");
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
    // The arm a known condition leaves is still typed (IEEE 1800-2017
    // §11.4.11): its width and signedness count for the conditional, the
    // select inside the vector reads the bits of the arm selected, and a
    // name the arm does not declare, or a branch of another kind, is
    // reported.
    let eight = [Range::new(7, 0)];
    assert_eq!(
        typed_sv(&scope, "{Y ? A : (A / 8'd0), B}[9+:8]"),
        vector(ElementType::Bit, Sign::Unsigned, &eight)
    );
    assert_eq!(
        typed_sv(&scope, "Y ? A : (A / 8'd0)"),
        vector(ElementType::Bit, Sign::Unsigned, &eight)
    );
    assert_eq!(
        typed_sv(&scope, "Y ? A : 16'h0000"),
        vector(ElementType::Bit, Sign::Unsigned, &[Range::new(15, 0)])
    );
    assert_eq!(
        typed_sv(&scope, "Y ? signed'(A) : signed'(A / 8'd0)"),
        vector(ElementType::Bit, Sign::Signed, &eight)
    );
    for (expression, expected) in [
        ("{Y ? A : (A / 8'd0), B}[9:2]", "8'b10101001"),
        ("{N ? (A / 8'd0) : A, B}[9:2]", "8'b10101001"),
        ("{Y ? (A / 8'd0) : A, B}[9:2]", "8'bxx101001"),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
    for (expression, reason) in [
        ("{Y ? A : missing, B}[9+:8]", "missing"),
        ("{N ? missing : A, B}[9+:8]", "missing"),
        (
            "{Y ? A : 1.5, B}[9+:8]",
            "an operand of a concatenation shall be integral",
        ),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, expression, &mut diagnostics),
            DataType::Error,
            "{expression}"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains(reason)),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }

    // An unknown bit that evaluation produces makes the operand four-state,
    // even when a later operator masks it. Typed without evaluation, these
    // follow the types of their operands, `$clog2` included, and read
    // two-state.
    for expression in [
        "{A / 8'd0, B}[9+:8]",
        "{(A / 8'd0) & 8'd0, B}[9+:8]",
        "{$clog2(X), B}[40+:8]",
    ] {
        assert!(typed_sv(&scope, expression).is_two_state(), "{expression}");
    }
    for (expression, expected) in [
        ("{$clog2(X), B}[40+:8]", "8'bxxxxxxxx"),
        ("{A / 8'd0, B}[9+:8]", "8'bxxxxxxxx"),
        ("{(A / 8'd0) & 8'd0, B}[9+:8]", "8'bx0000000"),
        ("{signed'((A / 8'd0) & 8'd0), B}[9+:8]", "8'bx0000000"),
        ("{signed'(A / ZERO), B}[9+:8]", "8'bxxxxxxxx"),
        ("{(A / 8'd0) ? A : A, B}[9+:8]", "8'bx0101101"),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
}

/// An operand of a process expression has no constant value, so it gives
/// the vector the state its types give. The type of an operator's result
/// follows the types of its operands alone (IEEE 1800-2017 §11.3.4): a
/// number literal is of a four-state type, so `a + 8'd0` is of a four-state
/// type where it is typed, and two-state operands give `a + b` a two-state
/// type.
#[test]
fn computed_operands_without_a_value_take_their_state_from_their_types() {
    let scope = scope_of_sv(
        "bit [7:0] a, b; logic [7:0] c; \
         wire [7:0] y = {a + 8'd0, b}[9+:8]; wire [7:0] z = {a + c, b}[9+:8];",
    );
    let eight = [Range::new(7, 0)];
    let bit_vector = vector(ElementType::Bit, Sign::Unsigned, &eight);
    for expression in [
        "{a + 8'd0, b}[9+:8]",
        "{a & 8'hFF, b}[9+:8]",
        "{a ** 8'd1, b}[9+:8]",
        "{a << 8'd1, b}[9+:8]",
        "{a == b, b}[9+:8]",
        "{a < b, b}[9+:8]",
        "{a && b, b}[9+:8]",
        "{a ? b : a, b}[9+:8]",
        "{~a, b}[9+:8]",
        "{&a, b}[9+:8]",
        "{bit'(a), b}[9+:8]",
        "{signed'(a + 8'd0), b}[9+:8]",
        "{unsigned'(a << 8'd1), b}[9+:8]",
    ] {
        assert_eq!(typed_sv(&scope, expression), bit_vector, "{expression}");
    }
    for expression in [
        "{a + c, b}[9+:8]",
        "{c, b}[9+:8]",
        "{8'h5A, b}[9+:8]",
        "{a + 8'hx0, b}[9+:8]",
        "{a & 8'hx0 & 8'd0, b}[9+:8]",
        "{logic'(a), b}[9+:8]",
        "{signed'(8'h5A), b}[9+:8]",
    ] {
        let ty = typed_sv(&scope, expression);
        assert!(!ty.is_two_state(), "{expression}: {ty}");
    }
    assert_eq!(typed_sv(&scope, "y"), DataType::vector(8, Sign::Unsigned));
    assert_eq!(typed_sv(&scope, "z"), DataType::vector(8, Sign::Unsigned));
    assert_eq!(
        typed_sv(&scope, "a + 8'd0"),
        DataType::vector(8, Sign::Unsigned)
    );
    assert_eq!(typed_sv(&scope, "a + b"), bit_vector);
    assert_eq!(
        typed_sv(&scope, "signed'(a + 8'd0)"),
        DataType::vector(8, Sign::Signed)
    );
    assert_eq!(typed_sv(&scope, "a == b"), DataType::bit());
    assert_eq!(typed_sv(&scope, "a ? b : a"), bit_vector);

    let scope = scope_of_sv(
        "bit [7:0] a, b; var type(a + b) sum; var type(a + 8'd0) shifted; var type(a == b) same;",
    );
    let ty = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    assert_eq!(ty("sum"), bit_vector);
    assert_eq!(ty("shifted"), DataType::vector(8, Sign::Unsigned));
    assert_eq!(ty("same"), DataType::bit());
}

/// An untyped parameter has the type of its value (IEEE 1364-2005 §3.11;
/// IEEE 1800-2017 §6.20.2), so one computed over two-state operands is of a
/// two-state type and a select of it reads `0` outside its range (§11.5.1).
/// A value that holds an unknown bit gives it a four-state type, whatever
/// two-state type the value's expression has, a `bit` vector, `int` or
/// another integer atom type: a two-state type would read the `x` of a
/// division by zero or of `$clog2` of an unknown as `0` (IEEE 1800-2017
/// §11.4.3, §6.11.2), where both references and elaboration keep the `x` in
/// the parameter. A number literal is of a four-state type, so a value
/// computed with one is of a four-state type.
/// `tests/elaboration.rs::an_untyped_parameter_takes_the_state_of_its_value_in_elaboration`
/// reads the same parameters in elaboration.
#[test]
fn an_untyped_parameter_takes_a_two_state_type_only_from_a_known_value() {
    let scope = scope_of_sv(
        "localparam bit [7:0] A = 8'h5A, B = 8'hA5, Z = 8'd0; localparam logic [7:0] C = 8'h5A, X = 8'hx0; \
         localparam bit Y = 1'b1; \
         localparam P = A + B; localparam Q = A / Z; localparam S = A + C; localparam T = A == B; \
         localparam P0 = A, PC = {A, B}, PW = A ? B : A, PT = Y ? A : (A / 8'd0); \
         localparam CC = {A + 8'd0, B}, CR = {2{A + 8'd0}}, CM = {(A / Z) & Z, B}; \
         localparam PS = $signed(A + 8'd0), PU = $unsigned(A + 8'd0); \
         localparam PL = A + 8'd0, N = $clog2(X), NI = int'(X); \
         specparam SP = A + B, SQ = A / Z, SN = $clog2(X);",
    );
    let ty = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    let eight = [Range::new(7, 0)];
    for (name, width) in [("P", 8), ("P0", 8), ("PC", 16), ("PW", 8), ("PT", 8)] {
        assert_eq!(
            ty(name),
            vector(
                ElementType::Bit,
                Sign::Unsigned,
                &[Range::new(width - 1, 0)]
            ),
            "{name}"
        );
    }
    assert_eq!(eval_sv(&scope, "P").to_string(), "8'b11111111");
    for (select, expected) in [
        ("P[9]", "1'b0"),
        ("P0[9]", "1'b0"),
        ("CC[16]", "1'b0"),
        ("CR[16]", "1'b0"),
        ("CM[16]", "1'b0"),
        ("PS[9]", "1'bx"),
        ("PU[9]", "1'bx"),
        ("PC[16]", "1'b0"),
        ("PW[9]", "1'b0"),
        ("PT[9]", "1'b0"),
    ] {
        assert_eq!(eval_sv(&scope, select).to_string(), expected, "{select}");
    }
    assert_eq!(ty("Q"), DataType::vector(8, Sign::Unsigned));
    assert_eq!(eval_sv(&scope, "Q").to_string(), "8'bxxxxxxxx");
    assert_eq!(ty("S"), DataType::vector(8, Sign::Unsigned));
    assert_eq!(ty("T"), DataType::bit());
    assert_eq!(eval_sv(&scope, "T").to_string(), "1'b0");
    assert_eq!(eval_sv(&scope, "T[2]").to_string(), "1'b0");
    // A literal is of a four-state type, so the sum with one is too.
    assert_eq!(ty("PL"), DataType::vector(8, Sign::Unsigned));
    assert_eq!(eval_sv(&scope, "PL[9]").to_string(), "1'bx");
    // An `int` result that holds an unknown bit keeps it in a four-state
    // type; one converted to two-state by its own type is two-state.
    let four_state_integer = |ty: &DataType| {
        !ty.is_two_state() && ty.bit_width() == Some(32) && ty.sign() == Some(Sign::Signed)
    };
    assert!(four_state_integer(&ty("N")), "{}", ty("N"));
    assert_eq!(
        eval_sv(&scope, "N").to_string(),
        "32'bxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"
    );
    assert_eq!(eval_sv(&scope, "N[40]").to_string(), "1'bx");
    assert_eq!(ty("NI"), DataType::int());
    assert_eq!(eval_sv(&scope, "NI[40]").to_string(), "1'b0");
    assert_eq!(ty("SP"), vector(ElementType::Bit, Sign::Unsigned, &eight));
    assert_eq!(ty("SQ"), DataType::vector(8, Sign::Unsigned));
    assert!(four_state_integer(&ty("SN")), "{}", ty("SN"));
    assert_eq!(
        eval_sv(&scope, "SN").to_string(),
        "32'bxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"
    );
}

#[test]
fn packed_struct_array_slice_queries_propagate_evaluation_limits() {
    let scope = scope_of_sv(
        "typedef struct packed { logic [3:0] x; } S; typedef S [3:2] T; localparam T V = 8'hA5; int pos; \
         function automatic int base(); int k; k = 3; return k; endfunction",
    );
    let query = "$left(V[base() +: 1])";
    assert_eq!(eval_sv(&scope, query).to_i128(), Some(3));

    for (options, message) in [
        (
            Options {
                max_steps: 1,
                ..Options::default()
            },
            "did not finish within 1 statements",
        ),
        (
            Options {
                max_call_depth: 0,
                ..Options::default()
            },
            "deeper than 0 levels",
        ),
        (
            Options {
                max_depth: 3,
                ..Options::default()
            },
            "the expression nests deeper than 3 levels",
        ),
    ] {
        let mut diagnostics = Diagnostics::new();
        let mut evaluator = Evaluator::with_options(&scope, &mut diagnostics, options);
        assert_eq!(
            evaluator.evaluate(&expr_sv("$left(V[pos +: 1])"), None),
            Some(Value::int(2, 32, Sign::Signed))
        );
        assert_eq!(evaluator.evaluate(&expr_sv(query), None), None);
        assert!(
            diagnostics.messages().iter().any(|m| m.contains(message)),
            "{diagnostics:?}"
        );
    }
}

/// A packed array keeps the element it repeats, whatever packed type that
/// is: an enum, a typedef'd vector, an integer atom type, a vector of
/// another signing or a packed union, as it keeps a packed struct (IEEE
/// 1800-2017 §7.4.1). The array query functions read the declared range of
/// the array first and the element's own after it, and an index gives the
/// element in its own type (§11.5.1, §20.7). A named vector of the array's
/// signing joins its dimensions to the array's, and reads the same bounds.
/// Icarus Verilog 13.0 and Verilator 5.054 print these bounds and element
/// values for variables of the same declared types. They part ways on
/// `$dimensions` of a union array: a packed union is one vector, whose bit
/// range is a dimension, so the count is 2 here and in Icarus Verilog. The
/// slices follow the packed struct arrays, whose note in
/// `docs/typing-coverage.md` records where each reference differs.
#[test]
fn packed_arrays_of_other_elements_keep_their_element_and_bounds() {
    let scope = scope_of_sv(
        "localparam logic [1:0][3:0] M = 8'hA5; localparam logic [3:0] N = 4'h5; \
         localparam bit [1:0][3:0] B = 8'hA5; \
         typedef enum logic [1:0] { E0, E1, E2 } E; typedef E [1:0] EA; localparam EA ev = 4'b1001; \
         typedef logic [7:0] T; typedef T [3:0] TA; localparam TA tv = 32'h12345678; \
         typedef union packed { logic [3:0] u; } U; typedef U [1:0] UA; localparam UA uv = 8'hA5; \
         typedef logic signed [3:0] snib_t; typedef snib_t [1:0] signed_elements_t; localparam signed_elements_t SE = 8'hA5; \
         typedef E [2:1][1:0] E2A; localparam E2A ev2 = 8'b10000110; \
         typedef E [0:1] EASC; localparam EASC easc = 4'b0110; \
         typedef int TI; typedef TI [1:0] TIA; localparam TIA tia = 64'h123456789; \
         typedef enum { EA0, EA1 } EI; typedef EI [1:0] EIA; \
         int pos;",
    );
    let ty = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    let named = |name: &str| match scope.get(name) {
        Some(Binding::Type(ty)) => ty.clone(),
        _ => panic!("`{name}` is not a type"),
    };
    let (enumeration, byte, union, signed_nibble) =
        (named("E"), named("T"), named("U"), named("snib_t"));
    assert_eq!(
        ty("M"),
        vector(
            ElementType::Logic,
            Sign::Unsigned,
            &[Range::new(1, 0), Range::new(3, 0)],
        )
    );
    assert_eq!(ty("N"), DataType::vector(4, Sign::Unsigned));
    // The dimensions written around a named vector of the same signing join
    // its own, and the array reads the bounds of both.
    assert_eq!(byte, DataType::vector(8, Sign::Unsigned));
    assert_eq!(
        ty("tv"),
        vector(
            ElementType::Logic,
            Sign::Unsigned,
            &[Range::new(3, 0), Range::new(7, 0)],
        )
    );
    for (name, element) in [
        ("ev", &enumeration),
        ("uv", &union),
        ("SE", &signed_nibble),
        ("tia", &DataType::int()),
    ] {
        assert_eq!(
            ty(name),
            DataType::PackedArray(PackedArrayType {
                element: Box::new(element.clone()),
                dims: vec![Range::new(1, 0)],
                sign: Sign::Unsigned,
            }),
            "{name}"
        );
    }
    assert_eq!(
        ty("ev2"),
        DataType::PackedArray(PackedArrayType {
            element: Box::new(enumeration.clone()),
            dims: vec![Range::new(2, 1), Range::new(1, 0)],
            sign: Sign::Unsigned,
        })
    );
    assert_eq!(
        ty("ev").to_string(),
        "enum logic [1:0] { E0, E1, E2 } [1:0]"
    );
    for (expression, expected) in [
        // A vector of several dimensions reads as it did.
        ("$left(M)", 1),
        ("$right(M)", 0),
        ("$size(M)", 2),
        ("$size(M, 2)", 4),
        ("$dimensions(M)", 2),
        ("$left(N)", 3),
        ("$size(N)", 4),
        ("$dimensions(N)", 1),
        // An enum alone reads as its base type.
        ("$left(E)", 1),
        ("$right(E)", 0),
        ("$size(E)", 2),
        ("$dimensions(E)", 1),
        // The array's range comes first, then the element's.
        ("$left(ev)", 1),
        ("$right(ev)", 0),
        ("$size(ev)", 2),
        ("$dimensions(ev)", 2),
        ("$left(ev, 2)", 1),
        ("$right(ev, 2)", 0),
        ("$size(ev, 2)", 2),
        ("$high(ev)", 1),
        ("$low(ev)", 0),
        ("$increment(ev)", 1),
        ("$unpacked_dimensions(ev)", 0),
        ("$bits(ev)", 4),
        ("$left(tv)", 3),
        ("$right(tv)", 0),
        ("$size(tv)", 4),
        ("$dimensions(tv)", 2),
        ("$left(tv, 2)", 7),
        ("$right(tv, 2)", 0),
        ("$size(tv, 2)", 8),
        ("$bits(tv)", 32),
        ("$left(uv)", 1),
        ("$right(uv)", 0),
        ("$size(uv)", 2),
        ("$dimensions(uv)", 2),
        ("$left(uv, 2)", 3),
        ("$right(uv, 2)", 0),
        ("$size(uv, 2)", 4),
        ("$bits(uv)", 8),
        ("$dimensions(U)", 1),
        ("$left(U)", 3),
        ("$size(U)", 4),
        ("$left(SE)", 1),
        ("$right(SE)", 0),
        ("$size(SE)", 2),
        ("$dimensions(SE)", 2),
        ("$left(SE, 2)", 3),
        ("$right(SE, 2)", 0),
        ("$size(SE, 2)", 4),
        // Each packed dimension counts, and an ascending range counts down.
        ("$left(ev2)", 2),
        ("$right(ev2)", 1),
        ("$size(ev2)", 2),
        ("$dimensions(ev2)", 3),
        ("$left(ev2, 2)", 1),
        ("$right(ev2, 2)", 0),
        ("$size(ev2, 2)", 2),
        ("$size(ev2, 3)", 2),
        ("$increment(ev2)", 1),
        ("$bits(ev2)", 8),
        ("$left(easc)", 0),
        ("$right(easc)", 1),
        ("$size(easc)", 2),
        ("$increment(easc)", -1),
        ("$dimensions(easc)", 2),
        // An integer atom element has its implicit bit range, as an `int`
        // does, and so has an enum whose base type is `int`.
        ("$left(tia)", 1),
        ("$right(tia)", 0),
        ("$size(tia)", 2),
        ("$dimensions(tia)", 2),
        ("$left(tia, 2)", 31),
        ("$right(tia, 2)", 0),
        ("$size(tia, 2)", 32),
        ("$bits(tia)", 64),
        ("$left(EIA)", 1),
        ("$size(EIA)", 2),
        ("$dimensions(EIA)", 2),
        ("$left(EIA, 2)", 31),
        ("$size(EIA, 2)", 32),
        ("$bits(EIA)", 64),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    assert_eq!(typed_sv(&scope, "$left(ev)"), DataType::int());
    // An index gives the element in its own type, with its own signedness.
    assert_eq!(typed_sv(&scope, "ev[1]"), enumeration);
    assert_eq!(typed_sv(&scope, "tv[1]"), byte);
    assert_eq!(typed_sv(&scope, "uv[1]"), union);
    assert_eq!(typed_sv(&scope, "SE[1]"), signed_nibble);
    assert_eq!(typed_sv(&scope, "tia[1]"), DataType::int());
    assert_eq!(typed_sv(&scope, "ev[pos]"), enumeration);
    for (expression, expected) in [
        ("ev[1]", "2'b10"),
        ("ev[0]", "2'b01"),
        ("tv[1]", "8'b01010110"),
        ("tv[0]", "8'b01111000"),
        ("tv[3]", "8'b00010010"),
        ("tv[2]", "8'b00110100"),
        ("uv[1]", "4'b1010"),
        ("uv[0]", "4'b0101"),
        ("SE[1]", "4'b1010"),
        ("SE[0]", "4'b0101"),
        ("tia[1]", "32'b00000000000000000000000000000001"),
        ("tia[0]", "32'b00100011010001010110011110001001"),
        ("ev2[2][0]", "2'b00"),
        ("ev2[1][1]", "2'b01"),
        ("easc[0]", "2'b01"),
        ("easc[1]", "2'b10"),
        // A slice gives an unsigned array of the selected elements, which
        // keeps the dimension, a slice of one element included (§7.4.6).
        ("ev[1:0]", "4'b1001"),
        ("tv[2:1]", "16'b0011010001010110"),
        ("ev[0 +: 1]", "2'b01"),
        ("ev[1 -: 1]", "2'b10"),
        ("uv[1 -: 1]", "4'b1010"),
        ("SE[1:0]", "8'b10100101"),
        ("SE[1:0][1]", "4'b1010"),
        // An index outside the range gives the element type, filled with `x`.
        ("ev[2]", "2'bxx"),
        ("uv[2]", "4'bxxxx"),
        ("SE[2]", "4'bxxxx"),
        ("tv[4]", "8'bxxxxxxxx"),
        // The elements read in their own signedness; the array as a whole
        // is unsigned.
        ("SE[1] >>> 1", "4'b1101"),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "tv[1]").to_i128(), Some(86));
    assert_eq!(eval_sv(&scope, "SE[1]").to_i128(), Some(-6));
    assert_eq!(
        typed_sv(&scope, "uv[1].u"),
        DataType::vector(4, Sign::Unsigned)
    );
    assert_eq!(eval_sv(&scope, "uv[1].u").to_string(), "4'b1010");
    assert_eq!(
        typed_sv(&scope, "easc"),
        DataType::PackedArray(PackedArrayType {
            element: Box::new(enumeration.clone()),
            dims: vec![Range::new(0, 1)],
            sign: Sign::Unsigned,
        })
    );
    assert_eq!(typed_sv(&scope, "SE[1] >>> 1"), signed_nibble);
    assert_eq!(typed_sv(&scope, "ev2[2]"), ty("ev"));
    for (expression, expected) in [
        ("$left(ev[1:0])", 1),
        ("$right(ev[1:0])", 0),
        ("$size(ev[1:0])", 2),
        ("$dimensions(ev[1:0])", 2),
        ("$bits(ev[1:0])", 4),
        ("$left(ev[0 +: 1])", 0),
        ("$right(ev[0 +: 1])", 0),
        ("$size(ev[0 +: 1])", 1),
        ("$dimensions(ev[0 +: 1])", 2),
        ("$bits(ev[0 +: 1])", 2),
        ("$left(ev[1 -: 1])", 1),
        ("$right(ev[1 -: 1])", 1),
        ("$size(ev[1 -: 1])", 1),
        ("$left(uv[1 -: 1])", 1),
        ("$size(uv[1 -: 1])", 1),
        ("$size(uv[1 -: 1], 2)", 4),
        ("$left(SE[1:0])", 1),
        ("$right(SE[1:0])", 0),
        ("$size(SE[1:0])", 2),
        ("$dimensions(SE[1:0])", 2),
        ("$bits(SE[1:0])", 8),
        ("$left(ev[pos +: 1])", 0),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    assert_eq!(typed_sv(&scope, "ev[1:0]"), ty("ev"));
    assert_eq!(typed_sv(&scope, "SE[1:0]"), ty("SE"));
    // A slice of one signed element is an unsigned array of it, by the same
    // rule as a slice of a packed struct array (§7.4.6).
    let one_signed_element = DataType::PackedArray(PackedArrayType {
        element: Box::new(signed_nibble.clone()),
        dims: vec![Range::new(1, 1)],
        sign: Sign::Unsigned,
    });
    assert_eq!(typed_sv(&scope, "SE[1:1]"), one_signed_element);
    assert_eq!(typed_sv(&scope, "SE[1 +: 1]"), one_signed_element);
    for expression in ["SE[1:0] < 0", "SE[1:1] < 0", "SE[1 +: 1] < 0", "SE < 0"] {
        assert_eq!(
            eval_sv(&scope, expression),
            bit_value(false),
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "SE[0] < 0"), bit_value(false));
    assert_eq!(eval_sv(&scope, "SE[1] < 0"), bit_value(true));
    assert_eq!(eval_sv(&scope, "tia[1] < 0"), bit_value(false));
    for (expression, expected) in [
        ("ev[1] + 1", 3),
        ("tv[1] + 1", 87),
        ("ev + 1", 10),
        ("uv + 1", 166),
        ("SE + 1", 166),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    assert_eq!(
        typed_sv(&scope, "ev[1] + 1"),
        DataType::vector(32, Sign::Unsigned)
    );
    assert_eq!(
        typed_sv(&scope, "ev + 1"),
        DataType::vector(32, Sign::Unsigned)
    );
    assert_eq!(
        typed_sv(&scope, "uv + 1"),
        DataType::vector(32, Sign::Unsigned)
    );
    assert_eq!(
        typed_sv(&scope, "tia[1] + 1"),
        DataType::vector(32, Sign::Signed)
    );
    // A vector of plain bits still reads as it did.
    assert_eq!(eval_sv(&scope, "M[1]").to_string(), "4'b1010");
    assert_eq!(eval_sv(&scope, "M[1:0]").to_string(), "8'b10100101");
    assert_eq!(eval_sv(&scope, "B[2]").to_string(), "4'b0000");
}

/// A struct or union that is not packed is an aggregate: it has no bits, and
/// its members keep their own types.
#[test]
fn unpacked_structs_are_aggregates() {
    let scope = scope_of_sv("typedef struct { int a; logic [7:0] b; } two_t; two_t t;");
    let ty = scope.get("t").unwrap().ty().unwrap();
    assert_eq!(ty.bit_width(), None);
    assert!(!ty.is_integral());
    assert_eq!(
        ty.member("b"),
        Some(&Member {
            name: "b".to_owned(),
            ty: DataType::vector(8, Sign::Unsigned),
            offset: 0
        })
    );
    assert_eq!(ty.to_string(), "struct { int a, logic [7:0] b }");
    assert_eq!(typed_sv(&scope, "$bits(t)"), DataType::int());
    assert_eq!(eval_sv(&scope, "$bits(t)").to_i128(), Some(40));
}

// ---- enums (§6.19) ---------------------------------------------------------------

/// An enum has its base type, `int` when none is written; the first name is
/// 0 and each name without a value is one more than the one before; a name
/// is a constant of the enum's type.
#[test]
fn enums_take_their_base_type_and_number_their_names() {
    let scope = scope_of_sv(
        "typedef enum logic [2:0] { A = 3'd0, B, C = 5, D } state_t; \
         typedef enum { X, Y, Z } plain_t; localparam state_t S = C;",
    );
    let state = DataType::Enum(EnumType {
        base: Box::new(DataType::vector(3, Sign::Unsigned)),
        names: vec![
            EnumName {
                name: "A".to_owned(),
                value: Vec4::zero(3),
            },
            EnumName {
                name: "B".to_owned(),
                value: Vec4::from_u128(3, 1),
            },
            EnumName {
                name: "C".to_owned(),
                value: Vec4::from_u128(3, 5),
            },
            EnumName {
                name: "D".to_owned(),
                value: Vec4::from_u128(3, 6),
            },
        ]
        .into(),
    });
    assert_eq!(scope.get("state_t"), Some(&Binding::Type(state.clone())));
    assert_eq!(scope.get("S").unwrap().ty(), Some(&state));
    assert_eq!(state.to_string(), "enum logic [2:0] { A, B, C, D }");
    assert_eq!(typed_sv(&scope, "A"), state);
    assert_eq!(eval_sv(&scope, "A").to_u128(), Some(0));
    assert_eq!(eval_sv(&scope, "B").to_u128(), Some(1));
    assert_eq!(eval_sv(&scope, "C").to_u128(), Some(5));
    assert_eq!(eval_sv(&scope, "D").to_u128(), Some(6));
    assert_eq!(eval_sv(&scope, "state_t::D").to_u128(), Some(6));
    assert_eq!(eval_sv(&scope, r"state_t::\D ").to_u128(), Some(6));
    assert_eq!(eval_sv(&scope, "S").to_u128(), Some(5));
    assert_eq!(eval_sv(&scope, "$bits(A)").to_i128(), Some(3));
    assert_eq!(eval_sv(&scope, "$bits(X)").to_i128(), Some(32));
    assert_eq!(
        scope.get("plain_t"),
        Some(&Binding::Type(DataType::Enum(EnumType {
            base: Box::new(DataType::int()),
            names: vec![
                EnumName {
                    name: "X".to_owned(),
                    value: Vec4::zero(32),
                },
                EnumName {
                    name: "Y".to_owned(),
                    value: Vec4::from_u128(32, 1),
                },
                EnumName {
                    name: "Z".to_owned(),
                    value: Vec4::from_u128(32, 2),
                },
            ]
            .into(),
        })))
    );
    assert_eq!(typed_sv(&scope, "X").sign(), Some(Sign::Signed));
    assert_eq!(eval_sv(&scope, "Z").to_i128(), Some(2));
    assert_eq!(
        typed_sv(&scope, "A + B"),
        DataType::vector(3, Sign::Unsigned)
    );
    // `plain_t` has the two-state base `int`, so a sum of its members is
    // two-state where `A + B` over `state_t` is not.
    assert_eq!(
        typed_sv(&scope, "X + Y"),
        vector(ElementType::Bit, Sign::Signed, &[Range::new(31, 0)])
    );
    assert_eq!(eval_sv(&scope, "A + B").to_u128(), Some(1));
    assert_eq!(eval_sv(&scope, "state_t'(7)").to_string(), "3'b111");
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_sv_diags(&scope, "state_t::Q", &mut diagnostics),
        DataType::Error
    );
    assert!(
        diagnostics.messages()[0].contains("`Q` is not a name of the enum"),
        "{:?}",
        diagnostics.messages()
    );
}

// ---- typedefs (§6.18) -------------------------------------------------------------

/// A typedef's name is its type; the dimensions after the name are the
/// type's unpacked dimensions.
#[test]
fn typedefs_resolve_through_the_scope() {
    let scope = scope_of_sv(
        "typedef logic [7:0] byte_t; typedef int int_t; typedef logic [1:0][3:0] nibbles_t; \
         typedef int int_array_t [0:3]; typedef byte_t byte_matrix_t [3][3]; \
         localparam byte_t B = 9; localparam nibbles_t N = 8'h5A; int_array_t arr; byte_matrix_t m; \
         typedef enum { E0, E1 } e_t; e_t e;",
    );
    assert_eq!(
        scope.get("byte_t"),
        Some(&Binding::Type(DataType::vector(8, Sign::Unsigned)))
    );
    assert_eq!(typed_sv(&scope, "B"), DataType::vector(8, Sign::Unsigned));
    assert_eq!(eval_sv(&scope, "B").to_u128(), Some(9));
    assert_eq!(typed_sv(&scope, "N").bit_width(), Some(8));
    assert_eq!(eval_sv(&scope, "$size(N)").to_i128(), Some(2));
    assert_eq!(eval_sv(&scope, "$size(N, 2)").to_i128(), Some(4));
    assert_eq!(eval_sv(&scope, "$left(N)").to_i128(), Some(1));
    assert_eq!(eval_sv(&scope, "$right(N)").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "$left(N, 2)").to_i128(), Some(3));
    assert_eq!(scope.get("int_t"), Some(&Binding::Type(DataType::int())));
    let ty = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    assert_eq!(
        ty("arr"),
        DataType::Array(ArrayType {
            element: Box::new(DataType::int()),
            dims: vec![ArrayDimension::Fixed(Range::new(0, 3))],
        })
    );
    assert_eq!(
        ty("m"),
        DataType::Array(ArrayType {
            element: Box::new(DataType::vector(8, Sign::Unsigned)),
            dims: vec![
                ArrayDimension::Fixed(Range::new(0, 2)),
                ArrayDimension::Fixed(Range::new(0, 2)),
            ],
        })
    );
    assert_eq!(ty("m").to_string(), "logic [7:0] $ [0:2] [0:2]");
    assert_eq!(eval_sv(&scope, "$dimensions(m)").to_i128(), Some(3));
    assert_eq!(
        eval_sv(&scope, "$unpacked_dimensions(m)").to_i128(),
        Some(2)
    );
    assert_eq!(eval_sv(&scope, "$size(m)").to_i128(), Some(3));
    assert!(ty("e").is_integral());
}

// ---- unpacked arrays (§7.4, §7.5, §7.8, §7.10; §20.7) -------------------------------

/// An unpacked array keeps its element type and its dimensions: fixed,
/// dynamic, a queue and an associative one.
#[test]
fn unpacked_arrays_keep_their_element_and_dimensions() {
    let scope = scope_of_sv(
        "int a [0:3]; int b [4]; int c [2][3]; logic [7:0] d [0:2]; int dyn []; int q [$]; \
         int qb [$:7]; int assoc [int]; int any [*]; logic [3:0][7:0] pk; int scalar;",
    );
    let ty = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    assert_eq!(ty("a").to_string(), "int $ [0:3]");
    assert_eq!(ty("b").to_string(), "int $ [0:3]");
    assert_eq!(ty("c").to_string(), "int $ [0:1] [0:2]");
    assert_eq!(ty("d").to_string(), "logic [7:0] $ [0:2]");
    assert_eq!(ty("dyn").to_string(), "int $ []");
    assert_eq!(ty("q").to_string(), "int $ [$]");
    assert_eq!(ty("qb").to_string(), "int $ [$:7]");
    assert_eq!(ty("assoc").to_string(), "int $ [int]");
    assert_eq!(ty("any").to_string(), "int $ [*]");
    assert_eq!(ty("pk").to_string(), "logic [3:0] [7:0]");
    assert_eq!(ty("pk").bit_width(), Some(32));
    assert!(!ty("a").is_integral());
    assert_eq!(
        ty("a").array().map(|array| array.element_count()),
        Some(Some(4))
    );
    assert_eq!(
        ty("c").array().map(|array| array.element_count()),
        Some(Some(6))
    );
    assert_eq!(
        ty("q").array().map(|array| array.element_count()),
        Some(None)
    );
    assert_eq!(
        ty("c").array().unwrap().element_type(),
        DataType::Array(ArrayType {
            element: Box::new(DataType::int()),
            dims: vec![ArrayDimension::Fixed(Range::new(0, 2))],
        })
    );
}

// ---- assignment patterns (§10.9) ---------------------------------------------------

/// A positional assignment pattern gives a constant of a fixed-size
/// unpacked array type one value per element, in order from the left bound
/// of the declared range whichever way it runs (IEEE 1800-2017 §10.9), and
/// an index reads the element stored there.
#[test]
fn positional_assignment_patterns_of_array_constants() {
    let scope = scope_of_sv(
        "localparam logic [3:0] D[3:0] = '{4, 3, 2, 1}; localparam logic [3:0] U[0:3] = '{4, 3, 2, 1}; \
         localparam int O[4:7] = '{10, 20, 30, 40}; localparam int P[7:4] = '{10, 20, 30, 40}; \
         localparam int A[2] = '{1, 2}; localparam int C[2] = A; \
         localparam int E = A[1] + A[0]; localparam int F = D[0] * 100 + U[0] * 10 + O[7] + P[4];",
    );
    assert_eq!(
        scope.get("A").unwrap().ty(),
        Some(&DataType::Array(ArrayType {
            element: Box::new(DataType::int()),
            dims: vec![ArrayDimension::Fixed(Range::new(0, 1))],
        }))
    );
    assert_eq!(
        typed_sv(&scope, "A"),
        scope.get("A").unwrap().ty().unwrap().clone()
    );
    for (expression, expected) in [
        ("D[3]", "4'b0100"),
        ("D[2]", "4'b0011"),
        ("D[1]", "4'b0010"),
        ("D[0]", "4'b0001"),
        ("U[0]", "4'b0100"),
        ("U[1]", "4'b0011"),
        ("U[2]", "4'b0010"),
        ("U[3]", "4'b0001"),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
    assert_eq!(typed_sv(&scope, "A[0]"), DataType::int());
    assert_eq!(
        typed_sv(&scope, "D[1]"),
        DataType::vector(4, Sign::Unsigned)
    );
    assert_eq!(eval_sv(&scope, "O[4]").to_i128(), Some(10));
    assert_eq!(eval_sv(&scope, "O[7]").to_i128(), Some(40));
    assert_eq!(eval_sv(&scope, "P[7]").to_i128(), Some(10));
    assert_eq!(eval_sv(&scope, "P[4]").to_i128(), Some(40));
    assert_eq!(eval_sv(&scope, "C[0]").to_i128(), Some(1));
    assert_eq!(eval_sv(&scope, "C[1]").to_i128(), Some(2));
    assert_eq!(eval_sv(&scope, "E").to_i128(), Some(3));
    assert_eq!(eval_sv(&scope, "F").to_i128(), Some(220));
    assert_eq!(eval_sv(&scope, "$size(A)").to_i128(), Some(2));
    assert_eq!(eval_sv(&scope, "$left(D)").to_i128(), Some(3));
    assert_eq!(eval_sv(&scope, "$right(D)").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "$size(D, 2)").to_i128(), Some(4));
    assert_eq!(
        eval_sv(&scope, "A").to_string(),
        format!(
            "'{{{}, {}}}",
            Value::int(1, 32, Sign::Signed),
            Value::int(2, 32, Sign::Signed)
        )
    );
    assert!(!eval_sv(&scope, "A").is_unknown());
    // An expression over a whole array is not an integral operand.
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_sv_diags(&scope, "A + 1", &mut diagnostics),
        DataType::Error
    );
    assert!(
        diagnostics.messages()[0].contains("integral"),
        "{:?}",
        diagnostics.messages()
    );
}

#[test]
fn aggregate_copies_check_declared_types_and_keep_element_order() {
    let scope = scope_of_sv(
        "typedef struct { int row[2]; } row_t; \
         localparam int A[3:2] = '{7, 9}; int B[2] = A; \
         localparam int M[1][2] = '{A}; localparam row_t R = '{A}; \
         row_t variable = R; localparam row_t copies[1] = '{R}; \
         localparam bit signed [31:0] bits[2] = A;",
    );
    assert_eq!(typed_sv(&scope, "variable.row[0]"), DataType::int());
    for (expr, expected) in [
        ("M[0][0]", 7),
        ("R.row[1]", 9),
        ("copies[0].row[1]", 9),
        ("bits[1]", 9),
    ] {
        assert_eq!(eval_sv(&scope, expr).to_i128(), Some(expected), "{expr}");
    }
}

#[test]
fn implicit_array_parameters_give_positional_patterns_a_type() {
    let scope = scope_of_sv(
        "localparam A[2] = '{1'b0, 1'b1}; \
         localparam signed B[3:2] = ('{1'b1, 1'b0}); \
         localparam P = A[0], Q = A[1];",
    );
    let binding = scope.get("A").unwrap();
    assert_eq!(
        binding.ty(),
        Some(&DataType::Array(ArrayType {
            element: Box::new(DataType::logic()),
            dims: vec![ArrayDimension::Fixed(Range::new(0, 1))],
        }))
    );
    assert_eq!(
        eval_sv(&scope, "A"),
        Value::Array(vec![
            Value::int(0, 1, Sign::Unsigned),
            Value::int(1, 1, Sign::Unsigned),
        ])
    );
    assert_eq!(eval_sv(&scope, "P").to_u128(), Some(0));
    assert_eq!(eval_sv(&scope, "Q").to_u128(), Some(1));
    assert_eq!(eval_sv(&scope, "B[3]").to_i128(), Some(-1));
    assert_eq!(eval_sv(&scope, "B[2]").to_i128(), Some(0));

    let parse =
        Language::SystemVerilog.parse("module m; localparam A[2] = '{1'b0, missing}; endmodule");
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert_eq!(diagnostics.errors().len(), 1, "{:?}", diagnostics.all());
    assert!(scope.get("A").is_none());
}

#[test]
fn conditional_of_array_values_keeps_the_array_type_in_patterns() {
    let scope = scope_of_sv(
        "localparam int A[2] = '{3, 9}; localparam int B[2] = '{5, 7}; \
         localparam int S[1][2] = '{1'b1 ? A : B}; \
         localparam int T[1][2] = '{1'b0 ? A : B}; \
         logic pick; int V[1][2] = '{pick ? A : B};",
    );
    let array = scope.get("A").unwrap().ty().unwrap();
    assert_eq!(&typed_sv(&scope, "pick ? A : B"), array);
    assert_eq!(eval_sv(&scope, "S[0][1]").to_i128(), Some(9));
    assert_eq!(eval_sv(&scope, "T[0][1]").to_i128(), Some(7));

    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_sv_diags(&scope, "pick ? A : S", &mut diagnostics),
        DataType::Error
    );
    assert_eq!(diagnostics.errors().len(), 1);
}

/// IEEE 1800-2017 §11.4.11 and Table 7-1 give two string arms their common
/// value if they agree and the empty string otherwise under an ambiguous
/// condition. A cast such as `string'(66)` makes the integral value a string
/// (§6.16). As an extension, iapyx also accepts a bare packed integral arm
/// beside a string and converts it before comparison.
#[test]
fn a_branch_of_the_string_type_makes_a_conditional_a_string() {
    let scope = scope_of_sv(
        "localparam bit P = 1, N = 0; localparam string S = \"abc\"; localparam [7:0] V = 8'hA5; \
         localparam logic X = 1'bx, Z = 1'bz; localparam string SAME = \"abc\", OTHER = \"cd\", \
         PART = \"ab\"; logic runtime_pick; string runtime_arm;",
    );
    assert_eq!(typed_sv(&scope, "P ? S : 66"), DataType::String);
    assert_eq!(typed_sv(&scope, "P ? V : S"), DataType::String);
    assert_eq!(eval_sv(&scope, "P ? S : 66"), Value::string("abc"));
    assert_eq!(eval_sv(&scope, "P ? 66 : S"), Value::string("B"));
    assert_eq!(eval_sv(&scope, "N ? S : 66"), Value::string("B"));
    assert_eq!(eval_sv(&scope, "N ? S : V"), Value::Str(vec![0xA5]));

    for condition in ["X", "Z"] {
        for arms in [
            "S : S",
            "S : SAME",
            "S : \"abc\"",
            "string'(32'h00616263) : S",
            "24'h616263 : S",
            "S : 24'h616263",
            // A byte that is 0 gives no character, so these agree as strings
            // though their vectors differ in width.
            "32'h00616263 : S",
            "S : 32'h00616263",
        ] {
            let expression = format!("{condition} ? {arms}");
            assert_eq!(typed_sv(&scope, &expression), DataType::String);
            assert_eq!(eval_sv(&scope, &expression), Value::string("abc"));
        }
        for arms in [
            "S : OTHER",
            "S : PART",
            "S : string'(66)",
            "S : 66",
            "66 : S",
            "V : S",
        ] {
            let expression = format!("{condition} ? {arms}");
            assert_eq!(typed_sv(&scope, &expression), DataType::String);
            assert_eq!(
                eval_sv(&scope, &expression),
                Value::string(""),
                "{expression}"
            );
        }
    }
    // A missing constant operand cannot supply a four-state value.
    for expression in ["runtime_pick ? S : OTHER", "X ? S : runtime_arm"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, expression, &mut diagnostics),
            None,
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "P ? S : 8'hx1"), Value::string("abc"));
    assert_eq!(eval_sv(&scope, "N ? 8'hz1 : S"), Value::string("abc"));
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        eval_sv_diags(&scope, "X ? S : 8'hx1", &mut diagnostics),
        None
    );
    assert_eq!(diagnostics.errors().len(), 1);

    assert_eq!(
        typed_sv(&scope, "P ? \"abc\" : 66"),
        DataType::vector(32, Sign::Unsigned)
    );
    assert_eq!(
        eval_sv(&scope, "P ? \"abc\" : 66").to_string(),
        "32'b00000000011000010110001001100011"
    );

    // An `x` or a `z` bit names no character, and a real is no string.
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        eval_sv_diags(&scope, "N ? S : 8'hx1", &mut diagnostics),
        None
    );
    assert_eq!(diagnostics.errors().len(), 1);
    let mut diagnostics = Diagnostics::new();
    assert_eq!(eval_sv_diags(&scope, "P ? S : 0.5", &mut diagnostics), None);
    assert!(
        diagnostics
            .messages()
            .iter()
            .any(|message| message.contains("the branches of `?:` are `string` and `real`")),
        "{diagnostics:?}"
    );
}

/// A real that is no number is no zero either: it takes the branch a
/// nonzero real takes (IEEE 1800-2017 §11.4.11), as Icarus Verilog 13.0 and
/// Verilator 5.054 read `NAN ? 1 : 2`, printing 1. An integral branch
/// beside a real one reads as a real by its known bits, an `x` or a `z` bit
/// reading 0 (IEEE 1364-2005 §4.8.2), as both references read
/// `1 ? 8'hx1 : 2.0`: 1.0.
#[test]
fn a_real_that_is_no_number_takes_the_branch_a_nonzero_real_takes() {
    let scope =
        scope_of_sv("localparam real NAN = 0.0 / 0.0; localparam [7:0] U = 8'hx1, V = 8'hxz;");
    assert_eq!(eval_sv(&scope, "NAN ? 1 : 2").to_i128(), Some(1));
    assert_eq!(eval_sv(&scope, "NAN ? 1.5 : 2.5"), Value::Real(1.5));
    assert_eq!(eval_sv(&scope, "1 ? U : 2.0"), Value::Real(1.0));
    assert_eq!(eval_sv(&scope, "0 ? 2.0 : U"), Value::Real(1.0));
    assert_eq!(eval_sv(&scope, "0 ? 2.0 : V"), Value::Real(0.0));
}

/// The element at `index` of an array value.
fn element(value: &Value, index: usize) -> &Value {
    let Value::Array(elements) = value else {
        panic!("not an array value: {value:?}")
    };
    &elements[index]
}

/// IEEE 1800-2017 §11.4.11 reads both arms of a conditional under an
/// ambiguous condition, `x` or `z`, and compares them for logical equality
/// (§11.4.5). Two arms of one unpacked type that agree give their common
/// value; two that differ give what Table 7-1 gives an aggregate, its default
/// members and elements (Table 6-7): `x` in a four-state part, 0 in a
/// two-state one, 0.0 in a real, the empty string and the first name of an
/// enumeration. An arm with an unknown bit compares unknown, which is not
/// equal, so two arms of one value that holds one give the default.
/// Verilator 5.054 takes the false arm for each ambiguous condition instead,
/// and Icarus Verilog 13.0 reads no array as an operand of `?:`;
/// `docs/typing-coverage.md` records the disagreement.
#[test]
fn an_ambiguous_condition_with_unpacked_branches_gives_the_common_value_or_the_default() {
    let scope = scope_of_sv(
        "typedef enum { ea, eb } e_t; \
         typedef struct { int a; byte b; } s_t; \
         typedef struct { logic [3:0] l; real r; string s; bit k; int m[2]; e_t e; } mix_t; \
         localparam int D[2] = '{5, 6}; localparam int E[2] = '{7, 8}; localparam int F[-1:0] = '{5, 6}; \
         localparam int M[2][2] = '{'{1, 2}, '{3, 4}}; localparam int N[2][2] = '{'{1, 2}, '{3, 5}}; \
         localparam s_t S = '{1, 2}, T = '{3, 4}; \
         localparam mix_t P = '{4'h5, 1.5, \"ab\", 1, '{7, 8}, eb}; \
         localparam mix_t Q = '{4'h5, 1.5, \"ab\", 1, '{7, 9}, eb}; \
         localparam logic L[2] = '{1, 0}; localparam logic U[2] = '{1'bx, 1'b0}; \
         localparam logic X = 1'bx, Z = 1'bz; localparam logic [1:0] X2 = 2'bx0; \
         localparam int CD[2] = X ? D : D; localparam int CE[2] = X ? D : E; \
         localparam int CZ[2] = Z ? E : D; localparam mix_t CP = Z ? P : P; \
         localparam mix_t CQ = X ? P : Q; localparam logic CU[2] = X ? U : U; \
         int RT[2]; logic runtime_pick; int V[2] = runtime_pick ? D : E;",
    );
    let ty = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    let ints = |a: i128, b: i128| {
        Value::Array(vec![
            Value::int(a, 32, Sign::Signed),
            Value::int(b, 32, Sign::Signed),
        ])
    };
    let zero = Value::int(0, 32, Sign::Signed);
    // A known condition reads the arm it selects, as before.
    assert_eq!(eval_sv(&scope, "1 ? D : E"), ints(5, 6));
    assert_eq!(eval_sv(&scope, "0 ? D : E"), ints(7, 8));
    for condition in ["X", "Z", "X2"] {
        let read = |arms: &str| eval_sv(&scope, &format!("{condition} ? {arms}"));
        assert_eq!(read("D : D"), ints(5, 6), "{condition}");
        // Fixed dimensions correspond by length (§6.22.2).
        assert_eq!(read("D : F"), ints(5, 6), "{condition}");
        assert_eq!(read("F : D"), ints(5, 6), "{condition}");
        assert_eq!(read("D : E"), ints(0, 0), "{condition}");
        assert_eq!(read("E : D"), ints(0, 0), "{condition}");
        let same = read("M : M");
        assert_eq!(element(&same, 1), &ints(3, 4), "{condition}");
        let other = read("M : N");
        assert_eq!(element(&other, 0), &ints(0, 0), "{condition}");
        assert_eq!(element(&other, 1), &ints(0, 0), "{condition}");
        assert_eq!(
            read("S : S"),
            Value::Struct(vec![
                Value::int(1, 32, Sign::Signed),
                Value::int(2, 8, Sign::Signed)
            ]),
            "{condition}"
        );
        assert_eq!(
            read("S : T"),
            Value::Struct(vec![zero.clone(), Value::int(0, 8, Sign::Signed)]),
            "{condition}"
        );
        // Each member takes the default of its own type.
        assert_eq!(
            eval_sv(&scope, &format!("{condition} ? P : P")),
            eval_sv(&scope, "P"),
            "{condition}"
        );
        let mixed = eval_sv(&scope, &format!("{condition} ? P : Q"));
        let Value::Struct(members) = &mixed else {
            panic!("{mixed:?}")
        };
        assert_eq!(members[0], Value::unknown(4, Sign::Unsigned), "{condition}");
        assert_eq!(members[1], Value::Real(0.0), "{condition}");
        assert_eq!(members[2], Value::string(""), "{condition}");
        assert_eq!(members[3], Value::int(0, 1, Sign::Unsigned), "{condition}");
        assert_eq!(members[4], ints(0, 0), "{condition}");
        assert_eq!(members[5], eval_sv(&scope, "ea"), "{condition}");
        // An unknown bit is not equal to itself under `==`, so two arms of
        // one value that holds one give the default.
        let bits = |a: u8, b: u8| {
            Value::Array(vec![
                Value::int(i128::from(a), 1, Sign::Unsigned),
                Value::int(i128::from(b), 1, Sign::Unsigned),
            ])
        };
        assert_eq!(read("L : L"), bits(1, 0), "{condition}");
        let unknown = read("U : U");
        assert!(
            [0, 1]
                .into_iter()
                .all(|index| element(&unknown, index).is_unknown()),
            "{condition}: {unknown:?}"
        );
        // The conditional has the type of its arms where no value is read.
        assert_eq!(typed_sv(&scope, &format!("{condition} ? D : E")), ty("D"));
    }
    assert_eq!(eval_sv(&scope, "CD[0]").to_i128(), Some(5));
    assert_eq!(eval_sv(&scope, "CE[1]").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "CZ[0]").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "CP.s"), Value::string("ab"));
    assert_eq!(eval_sv(&scope, "CP.m[1]").to_i128(), Some(8));
    assert_eq!(eval_sv(&scope, "CQ.r"), Value::Real(0.0));
    assert_eq!(eval_sv(&scope, "CQ.s"), Value::string(""));
    assert_eq!(eval_sv(&scope, "CQ.m[0]").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "CU[0]"), Value::unknown(1, Sign::Unsigned));
    assert_eq!(typed_sv(&scope, "runtime_pick ? D : E"), ty("D"));
    assert_eq!(ty("V"), ty("D"));
}

/// The same rule in a constant function: a local of an unpacked type takes
/// the conditional in a branch and in a loop, for a fixed-size array, a
/// struct, a dynamic array, a queue and an associative array, whose default
/// holds no element.
#[test]
fn an_ambiguous_condition_with_unpacked_branches_is_read_in_a_constant_function() {
    let scope = scope_of_sv(
        "typedef struct { int a; byte b; } s_t; \
         function automatic int same(); int d[2] = '{5, 6}; int e[2]; int f[2]; e = '{5, 6}; \
         f = 1'bx ? d : e; return f[0] * 10 + f[1]; endfunction \
         function automatic int differ(); int d[2] = '{5, 6}; int e[2] = '{7, 8}; int f[2]; \
         f = 1'bz ? d : e; return f[0] * 10 + f[1]; endfunction \
         function automatic int record(); s_t s = '{1, 2}; s_t t = '{1, 2}; s_t v = 1'bx ? s : t; \
         s_t u = 1'bx ? s : t; s_t w; v.a = 3; w = 1'bx ? s : v; \
         return u.a * 1000 + u.b * 100 + w.a * 10 + w.b; endfunction \
         function automatic int matrix(); int m[2][2] = '{'{1, 2}, '{3, 4}}; \
         int n[2][2] = '{'{1, 2}, '{3, 4}}; int r[2][2]; r = 1'bx ? m : n; return r[1][0] * 10 + r[1][1]; endfunction \
         function automatic int dynamic(input bit agree); int d[] = '{1, 2}; int e[]; int f[]; \
         if (agree) e = '{1, 2}; else e = '{3}; f = 1'bx ? d : e; return f.size(); endfunction \
         function automatic int queued(input bit agree); int q[$]; int r[$]; int s[$]; \
         q.push_back(1); q.push_back(2); if (agree) begin r.push_back(1); r.push_back(2); end else r.push_back(9); \
         s = 1'bx ? q : r; return s.size(); endfunction \
         function automatic int mapped(input bit agree); int a[string]; int b[string]; int c[string]; \
         a[\"k\"] = 1; b[\"k\"] = agree; c = 1'bx ? a : b; return c.num() * 10 + c.exists(\"k\"); endfunction \
         function automatic int in_loop(); int s = 0; int d[2] = '{1, 2}; \
         for (int i = 0; i < 2; i++) begin int e[2]; int f[2]; if (i) e = '{1, 2}; else e = '{3, 4}; \
         f = 1'bx ? d : e; s += f[0] + f[1]; end return s; endfunction \
         localparam int SAME = same(), DIFFER = differ(), RECORD = record(), MATRIX = matrix(); \
         localparam int DYNAMIC = dynamic(1), DYNAMIC_DIFFERS = dynamic(0); \
         localparam int QUEUED = queued(1), QUEUE_DIFFERS = queued(0); \
         localparam int MAPPED = mapped(1), MAPPED_DIFFERS = mapped(0), LOOP = in_loop();",
    );
    for (name, value) in [
        ("SAME", 56),
        ("DIFFER", 0),
        ("RECORD", 1200),
        ("MATRIX", 34),
        ("DYNAMIC", 2),
        ("DYNAMIC_DIFFERS", 0),
        ("QUEUED", 2),
        ("QUEUE_DIFFERS", 0),
        ("MAPPED", 11),
        ("MAPPED_DIFFERS", 0),
        ("LOOP", 3),
    ] {
        assert_eq!(eval_sv(&scope, name).to_i128(), Some(value), "{name}");
    }
}

/// Under an ambiguous condition both arms are read, as the arms of a real or
/// a string conditional are: each pops the queue its index reads, where a
/// known condition reads the selected arm alone. An arm that is no constant
/// supplies no value, where a known condition leaves the other arm unread.
#[test]
fn an_ambiguous_condition_with_unpacked_branches_reads_both_arms() {
    let scope = scope_of_sv(
        "function automatic int pops(input logic c); int idx[$]; int a[2][2] = '{'{5, 6}, '{7, 8}}; \
         int f[2]; idx.push_back(0); idx.push_back(1); \
         f = c ? a[idx.pop_front()] : a[idx.pop_front()]; return idx.size() * 100 + f[0] * 10 + f[1]; endfunction \
         function automatic int same_pops(); int idx[$]; int a[2][2] = '{'{5, 6}, '{7, 8}}; int f[2]; \
         idx.push_back(0); idx.push_back(0); \
         f = 1'bx ? a[idx.pop_front()] : a[idx.pop_front()]; return idx.size() * 100 + f[0] * 10 + f[1]; endfunction \
         localparam int AMBIGUOUS = pops(1'bx), KNOWN = pops(1'b1), BOTH = same_pops(); \
         localparam int D[2] = '{5, 6}; localparam logic X = 1'bx; int RT[2]; logic runtime_pick;",
    );
    assert_eq!(eval_sv(&scope, "AMBIGUOUS").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "KNOWN").to_i128(), Some(156));
    assert_eq!(eval_sv(&scope, "BOTH").to_i128(), Some(56));
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        eval_sv_diags(&scope, "1 ? D : RT", &mut diagnostics),
        Some(eval_sv(&scope, "D"))
    );
    assert!(diagnostics.messages().is_empty(), "{diagnostics:?}");
    assert_eq!(eval_sv_diags(&scope, "X ? D : RT", &mut diagnostics), None);
    assert_eq!(eval_sv_diags(&scope, "X ? RT : D", &mut diagnostics), None);
    assert_eq!(eval_sv_diags(&scope, "0 ? D : RT", &mut diagnostics), None);
    // The untaken arm of a known condition is still typed.
    let runtime = scope.get("RT").unwrap().ty().unwrap().clone();
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_sv_diags(&scope, "1 ? D : RT", &mut diagnostics),
        runtime
    );
    assert!(diagnostics.messages().is_empty(), "{diagnostics:?}");
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_sv_diags(&scope, "X ? D : 5", &mut diagnostics),
        DataType::Error
    );
    assert!(
        diagnostics
            .messages()
            .iter()
            .any(|message| message.contains("the branches of `?:`")),
        "{diagnostics:?}"
    );
}

/// IEEE 1800-2017 §11.4.6: `==` and `!=` compare two values of one unpacked
/// type, each pair of elements or members under `==`. A pair that differs
/// makes the whole differ, and otherwise a pair that is ambiguous makes the
/// whole ambiguous, so an `x` or a `z` bit is not equal to itself. The
/// operands shall be of equivalent types (§6.22.2), fixed dimensions
/// corresponding by length; the result is `bit` when each operand is of a
/// two-state type in every part and `logic` otherwise; and the other
/// comparison operators take no unpacked operand. Verilator 5.054 reads `x`
/// as 0, and Icarus Verilog 13.0 reads no unpacked array as an operand;
/// `docs/typing-coverage.md` records the disagreement.
#[test]
fn equality_of_unpacked_values_compares_each_part() {
    let scope = scope_of_sv(
        "typedef enum { ea, eb } e_t; \
         typedef struct { int a; byte b; } s_t; typedef struct { int a; byte b; } s2_t; \
         typedef struct { logic [3:0] l; real r; string s; bit k; int m[2]; e_t e; } mix_t; \
         localparam int D[2] = '{5, 6}; localparam int E[2] = '{7, 8}; localparam int F[2] = '{5, 6}; \
         localparam int G[3] = '{5, 6, 7}; localparam int H[-1:0] = '{5, 6}; \
         localparam int M[2][2] = '{'{1, 2}, '{3, 4}}; localparam int N[2][2] = '{'{1, 2}, '{3, 5}}; \
         localparam s_t S = '{1, 2}, T = '{1, 2}, U = '{1, 3}; localparam s2_t S2 = '{1, 2}; \
         localparam mix_t P = '{4'h5, 1.5, \"ab\", 1, '{7, 8}, eb}; \
         localparam mix_t Q = '{4'h5, 1.5, \"ab\", 1, '{7, 9}, eb}; \
         localparam logic L[2] = '{1'bx, 1'b0}, L2[2] = '{1'bx, 1'b0}, L3[2] = '{1'bx, 1'b1}, \
         L4[2] = '{1'b1, 1'b0}; localparam bit B[2] = '{1, 0}, B2[2] = '{1, 0}; \
         localparam int DD[] = '{5, 6}, EE[] = '{5, 6}, E3[] = '{5, 6, 7}; \
         localparam int QQ[$] = '{5, 6}, Q2[$] = '{5, 6}; \
         localparam int AA[string] = '{\"a\": 1, \"b\": 2}; localparam int AB[string] = '{\"b\": 2, \"a\": 1}; \
         localparam int AC[string] = '{\"a\": 1, \"c\": 2}; \
         localparam bit ONE = D == F, ZERO = D == E; localparam logic AMBIGUOUS = L == L2; \
         int RT[2]; logic runtime_pick;",
    );
    let one = || Value::int(1, 1, Sign::Unsigned);
    let zero = || Value::int(0, 1, Sign::Unsigned);
    let unknown = || Value::unknown(1, Sign::Unsigned);
    // Each pair of elements or members compares, in a fixed-size array of
    // one or two dimensions, a struct, a dynamic array, a queue and an
    // associative array, whose entries may stand in another order.
    for expression in [
        "D == F", "F == D", "D == H", "H == D", "M == M", "S == T", "P == P", "B == B2",
        "DD == EE", "QQ == Q2", "AA == AB", "D != E", "E != D", "M != N", "S != U", "P != Q",
        "DD != E3", "L != L3", "AA != AC",
    ] {
        assert_eq!(eval_sv(&scope, expression), one(), "{expression}");
    }
    for expression in [
        "D == E", "E == D", "M == N", "S == U", "P == Q", "DD == E3", "L == L3", "AA == AC",
        "D != F", "H != D", "S != T", "DD != EE", "QQ != Q2", "AB != AA",
    ] {
        assert_eq!(eval_sv(&scope, expression), zero(), "{expression}");
    }
    // An `x` or a `z` bit in either operand is ambiguous where no other
    // pair differs.
    for expression in ["L == L2", "L != L2", "L == L4", "L != L4", "L4 == L"] {
        assert_eq!(eval_sv(&scope, expression), unknown(), "{expression}");
    }
    // Read from a parameter of the type of the result.
    assert_eq!(eval_sv(&scope, "ONE"), one());
    assert_eq!(eval_sv(&scope, "ZERO"), zero());
    assert_eq!(eval_sv(&scope, "AMBIGUOUS"), unknown());
    assert_eq!(eval_sv(&scope, "(D == F) ? 3 : 4").to_i128(), Some(3));
    assert_eq!(eval_sv(&scope, "(D == E) ? 3 : 4").to_i128(), Some(4));
    assert!(eval_sv(&scope, "(L == L2) ? 3 : 4").is_unknown());
    assert_eq!(eval_sv(&scope, "$bits(D == F)").to_i128(), Some(1));
    // The bit is `bit` when each operand is of a two-state type in every
    // part, and `logic` otherwise, as it is for an integral operand.
    for expression in [
        "D == F",
        "S != U",
        "DD == EE",
        "QQ != Q2",
        "B == B2",
        "RT == D",
        "(D == F) != (B == B2)",
    ] {
        assert_eq!(
            typed_sv(&scope, expression),
            DataType::bit(),
            "{expression}"
        );
    }
    for expression in ["L == L2", "L != L2", "P == Q", "(D == F) == (L == L2)"] {
        assert_eq!(
            typed_sv(&scope, expression),
            DataType::logic(),
            "{expression}"
        );
    }
    assert_eq!(
        typed_sv(&scope, "{D == F, D == E}"),
        DataType::vector_of(2, Sign::Unsigned, true)
    );
    assert_eq!(
        typed_sv(&scope, "{D == F, L == L2}"),
        DataType::vector_of(2, Sign::Unsigned, false)
    );
    // An operand that is no constant gives no value, with the type of the
    // comparison.
    let mut diagnostics = Diagnostics::new();
    assert_eq!(eval_sv_diags(&scope, "RT == D", &mut diagnostics), None);
    // Operands of types that are not equivalent are an error at the
    // comparison, as is one operand of an unpacked type beside one that is
    // not.
    for (expression, left, right) in [
        ("D == G", "int $ [0:1]", "int $ [0:2]"),
        ("G != D", "int $ [0:2]", "int $ [0:1]"),
        ("D != M", "int $ [0:1]", "int $ [0:1] [0:1]"),
        ("L == B", "logic $ [0:1]", "bit $ [0:1]"),
        ("DD == D", "int $ []", "int $ [0:1]"),
        ("DD != QQ", "int $ []", "int $ [$]"),
        ("AA == D", "int $ [string]", "int $ [0:1]"),
        ("D == 5", "int $ [0:1]", "logic signed [31:0]"),
        ("5 != D", "logic signed [31:0]", "int $ [0:1]"),
        ("D == \"ab\"", "int $ [0:1]", "logic [15:0]"),
    ] {
        let operator = expression.split(' ').nth(1).unwrap();
        let expected = format!(
            "`{operator}` compares operands of equivalent types, not `{left}` and `{right}`"
        );
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, expression, &mut diagnostics),
            DataType::Error
        );
        let [error] = diagnostics.errors() else {
            panic!("{expression}: {:?}", diagnostics.all())
        };
        assert_eq!(error.message, expected, "{expression}");
        assert_eq!(reported_text(expression, error.range), expression);
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, expression, &mut diagnostics),
            None,
            "{expression}"
        );
        assert_eq!(diagnostics.messages(), [expected], "{expression}");
    }
    for (expression, left, right) in [
        ("D < F", "int $ [0:1]", "int $ [0:1]"),
        ("D <= F", "int $ [0:1]", "int $ [0:1]"),
        ("D > F", "int $ [0:1]", "int $ [0:1]"),
        ("D >= F", "int $ [0:1]", "int $ [0:1]"),
        ("D === F", "int $ [0:1]", "int $ [0:1]"),
        ("D !== F", "int $ [0:1]", "int $ [0:1]"),
        ("D ==? F", "int $ [0:1]", "int $ [0:1]"),
        ("D !=? F", "int $ [0:1]", "int $ [0:1]"),
        ("D < 5", "int $ [0:1]", "logic signed [31:0]"),
        ("5 === D", "logic signed [31:0]", "int $ [0:1]"),
    ] {
        let operator = expression.split(' ').nth(1).unwrap();
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, expression, &mut diagnostics),
            DataType::Error
        );
        let [error] = diagnostics.errors() else {
            panic!("{expression}: {:?}", diagnostics.all())
        };
        assert_eq!(
            error.message,
            format!("`{operator}` needs integral or real operands, not `{left}` and `{right}`"),
            "{expression}"
        );
        assert_eq!(reported_text(expression, error.range), expression);
    }
}

/// Two struct types of separate declarations are not equivalent, whatever
/// their members, and a typedef of one is (§6.22.1, §6.22.2). An integer atom
/// type and a vector of its width, signing and state are equivalent, as two
/// fixed dimensions of one length are; two bounded queues of other bounds and
/// two associative arrays of other index types are not.
#[test]
fn equality_of_unpacked_values_takes_equivalent_types_alone() {
    let scope = scope_of_sv(
        "typedef struct { int a; byte b; } s_t; typedef struct { int a; byte b; } s2_t; typedef s_t s3_t; \
         typedef int i32_t; localparam i32_t I[2] = '{5, 6}; \
         localparam s_t S = '{1, 2}, T = '{1, 2}; localparam s2_t S2 = '{1, 2}; localparam s3_t S3 = '{1, 2}; \
         localparam int D[2] = '{5, 6}; localparam bit signed [31:0] W[2] = '{5, 6}; localparam real R[2] = '{1.0, 2.0}; \
         localparam int Q[$:3] = '{1, 2}, U[$:3] = '{1, 2}, V[$:5] = '{1, 2}; \
         localparam int K[string] = '{\"a\": 1}, J[int] = '{5: 1}; int runtime_pick;",
    );
    let one = Value::int(1, 1, Sign::Unsigned);
    assert_eq!(eval_sv(&scope, "S == T"), one);
    assert_eq!(eval_sv(&scope, "S == S3"), one);
    assert_eq!(eval_sv(&scope, "Q == U"), one);
    assert_eq!(eval_sv(&scope, "S3 != T"), Value::int(0, 1, Sign::Unsigned));
    // `int` and `bit signed [31:0]` are of one width, signing and state.
    assert_eq!(eval_sv(&scope, "D == I"), one);
    assert_eq!(eval_sv(&scope, "I == W"), one);
    assert_eq!(eval_sv(&scope, "W == D"), one);
    assert_eq!(typed_sv(&scope, "I == W"), DataType::bit());
    for (expression, left, right) in [
        (
            "S == S2",
            "struct { int a, byte b }",
            "struct { int a, byte b }",
        ),
        (
            "S2 != S",
            "struct { int a, byte b }",
            "struct { int a, byte b }",
        ),
        ("D == R", "int $ [0:1]", "real $ [0:1]"),
        ("S == Q", "struct { int a, byte b }", "int $ [$:3]"),
        ("Q == V", "int $ [$:3]", "int $ [$:5]"),
        ("K == J", "int $ [string]", "int $ [int]"),
    ] {
        let operator = expression.split(' ').nth(1).unwrap();
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, expression, &mut diagnostics),
            DataType::Error
        );
        assert_eq!(
            diagnostics.messages(),
            [format!(
                "`{operator}` compares operands of equivalent types, not `{left}` and `{right}`"
            )],
            "{expression}"
        );
    }
}

/// The same in a constant function: the comparison of two locals, of an
/// argument, in a branch and in a loop, for a fixed-size array, a struct, a
/// dynamic array, a queue and an associative array, with an unknown bit
/// ambiguous.
#[test]
fn equality_of_unpacked_values_is_read_in_a_constant_function() {
    let scope = scope_of_sv(
        "typedef struct { int a; byte b; } s_t; \
         function automatic int fixed(); int d[2] = '{5, 6}; int e[2] = '{5, 6}; int f[2] = '{7, 8}; \
         int r = 0; if (d == e) r += 1; if (d != f) r += 10; if (f == d) r += 100; r += (d == f); \
         return r; endfunction \
         function automatic int record(); s_t s = '{1, 2}; s_t t = '{1, 2}; s_t u = '{1, 3}; \
         bit same; bit differs; same = s == t; differs = s != u; return same * 10 + differs; endfunction \
         function automatic int dynamic(input bit agree); int d[] = '{1, 2}; int e[]; int f[]; int r = 0; \
         if (agree) e = '{1, 2}; else e = '{1}; f = e; if (d == e) r += 1; if (d != f) r += 10; \
         return r * 10 + f.size(); endfunction \
         function automatic int queued(input bit agree); int q[$]; int r[$]; int s = 0; \
         q.push_back(1); q.push_back(2); if (agree) begin r.push_back(1); r.push_back(2); end \
         else r.push_back(1); if (q == r) s += 1; if (q != r) s += 10; return s; endfunction \
         function automatic int mapped(input bit agree); int a[string]; int b[string]; int r = 0; \
         a[\"k\"] = 1; if (agree) b[\"k\"] = 1; else b[\"k\"] = 2; if (a == b) r += 1; if (a != b) r += 10; \
         return r; endfunction \
         function automatic int ambiguous(); logic d[2] = '{1'bx, 1'b0}; logic e[2]; int r = 0; \
         e = d; if (d == e) r += 1; if (d != e) r += 10; if ((d == e) === 1'bx) r += 100; \
         return r + ((e != d) === 1'bx); endfunction \
         function automatic int in_loop(); int s = 0; int d[2] = '{1, 2}; \
         for (int i = 0; i < 2; i++) begin int e[2]; if (i) e = '{1, 2}; else e = '{3, 4}; \
         s += (d == e) + (d != e) * 2; end return s; endfunction \
         function automatic int argument(input int a[2], input int b[2]); return a == b; endfunction \
         localparam int D[2] = '{5, 6}, E[2] = '{7, 8}, F[2] = '{5, 6}; \
         localparam int FIXED = fixed(), RECORD = record(), AMBIGUOUS = ambiguous(), LOOP = in_loop(); \
         localparam int ARGUMENT = argument(D, F), ARGUMENT_DIFFERS = argument(D, E); \
         localparam int DYNAMIC = dynamic(1), DYNAMIC_DIFFERS = dynamic(0); \
         localparam int QUEUED = queued(1), QUEUE_DIFFERS = queued(0); \
         localparam int MAPPED = mapped(1), MAPPED_DIFFERS = mapped(0);",
    );
    for (name, value) in [
        ("FIXED", 11),
        ("RECORD", 11),
        ("AMBIGUOUS", 101),
        ("LOOP", 3),
        ("ARGUMENT", 1),
        ("ARGUMENT_DIFFERS", 0),
        ("DYNAMIC", 12),
        ("DYNAMIC_DIFFERS", 101),
        ("QUEUED", 1),
        ("QUEUE_DIFFERS", 10),
        ("MAPPED", 1),
        ("MAPPED_DIFFERS", 10),
    ] {
        assert_eq!(eval_sv(&scope, name).to_i128(), Some(value), "{name}");
    }
}

/// Both operands are read, each popping the queue its index selects: the
/// comparison of two rows of a two-dimensional array leaves the index queue
/// empty, whichever operand the comparison reads first.
#[test]
fn equality_of_unpacked_values_reads_both_operands() {
    let scope = scope_of_sv(
        "function automatic int rows_differ(); int idx[$]; int a[2][2] = '{'{5, 6}, '{7, 8}}; bit same; \
         idx.push_back(0); idx.push_back(1); same = a[idx.pop_front()] == a[idx.pop_front()]; \
         return idx.size() * 100 + same * 10; endfunction \
         function automatic int rows_agree(); int idx[$]; int a[2][2] = '{'{5, 6}, '{5, 6}}; bit same; \
         idx.push_back(0); idx.push_back(1); same = a[idx.pop_front()] == a[idx.pop_front()]; \
         return idx.size() * 100 + same * 10; endfunction \
         localparam int DIFFER = rows_differ(), AGREE = rows_agree();",
    );
    assert_eq!(eval_sv(&scope, "DIFFER").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "AGREE").to_i128(), Some(10));
}

#[test]
fn array_initializers_check_types_without_storing_runtime_arrays() {
    let scope = scope_of_sv(
        "int dynamic_source[]; int dynamic_copy[] = dynamic_source; \
         localparam int fixed_source[2] = '{3, 4}; \
         int from_fixed[] = fixed_source; int queue_copy[$:3] = fixed_source; \
         int from_queue[] = queue_copy; \
         int map_source[string]; int map_copy[string] = map_source; \
         int matrix[2][3][4]; typedef int row_t[3][4]; row_t dynamic_rows[] = matrix;",
    );
    for name in ["dynamic_copy", "from_fixed", "queue_copy", "from_queue"] {
        assert_eq!(typed_sv(&scope, &format!("{name}[0]")), DataType::int());
    }
    assert_eq!(typed_sv(&scope, "map_copy"), typed_sv(&scope, "map_source"));
    assert_eq!(typed_sv(&scope, "dynamic_rows[0][0][0]"), DataType::int());

    for declarations in [
        "int source[2]; byte target[] = source;",
        "int source[2]; int target[string] = source;",
        "int source[2][3]; int target[][2] = source;",
    ] {
        let parse = Language::SystemVerilog.parse(&format!("module m; {declarations} endmodule"));
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert_eq!(diagnostics.errors().len(), 1, "{declarations}");
        assert!(diagnostics.errors()[0]
            .message
            .contains("the target has type"));
    }
}

#[test]
fn packed_expressions_in_patterns_and_selections_of_their_elements() {
    let scope = scope_of_sv(
        "typedef struct packed { logic [3:0] hi, lo; } pair_t; \
         localparam pair_t T[2] = '{8'hab, {2{4'b0101}}}; \
         localparam logic [3:0] L[1] = '{{2{2'b01}}}; pair_t V[2]; int i;",
    );
    assert_eq!(
        typed_sv(&scope, "V[i].lo"),
        DataType::vector(4, Sign::Unsigned)
    );
    for (expr, expected) in [
        ("T[0].lo", 11),
        ("T[1].hi", 5),
        ("T[0].lo[1:0]", 3),
        ("L[0]", 5),
    ] {
        assert_eq!(eval_sv(&scope, expr).to_u128(), Some(expected), "{expr}");
    }
}

/// Each value of an assignment pattern is converted to the type the
/// declaration gives its element (IEEE 1800-2017 §10.8, §10.9): it is
/// resized and takes the element's signedness and number of states, and an
/// unbased literal fills the element's width.
#[test]
fn assignment_pattern_elements_convert_to_their_declared_types() {
    let scope = scope_of_sv(
        "localparam byte B[2] = '{300, -1}; localparam int unsigned W[2] = '{-1, 8'hFF}; \
         localparam shortint SH[2] = '{70000, -70000}; localparam longint LG[2] = '{1, -1}; \
         localparam string S[2] = '{\"ab\", 65}; localparam real R[2] = '{1, 2.5}; \
         localparam int I[2] = '{3.9, -3.9}; localparam logic [3:0] N[2] = '{'1, 'z}; \
         localparam logic [3:0] L[2] = '{15, -4'sd1}; localparam bit [3:0] K[2] = '{4'b1x01, 4'b1z10}; \
         localparam int SL[1] = '{\"A\"}; localparam logic signed [7:0] SG[1] = '{8'hFF};",
    );
    for (expression, width, bits) in [
        ("B[0]", 8, "00101100".to_owned()),
        ("B[1]", 8, "11111111".to_owned()),
        ("W[0]", 32, "1".repeat(32)),
        ("W[1]", 32, format!("{:032b}", 255)),
        ("SH[0]", 16, format!("{:016b}", 4_464)),
        ("SH[1]", 16, format!("{:016b}", 61_072)),
        ("LG[0]", 64, format!("{:064b}", 1)),
        ("LG[1]", 64, "1".repeat(64)),
        ("N[0]", 4, "1111".to_owned()),
        ("N[1]", 4, "zzzz".to_owned()),
        ("L[0]", 4, "1111".to_owned()),
        ("L[1]", 4, "1111".to_owned()),
        ("K[0]", 4, "1001".to_owned()),
        ("K[1]", 4, "1010".to_owned()),
        ("SL[0]", 32, format!("{:032b}", 65)),
        ("SG[0]", 8, "11111111".to_owned()),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            format!("{width}'b{bits}"),
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "B[1]").to_i128(), Some(-1));
    assert_eq!(eval_sv(&scope, "W[0]").to_i128(), Some(4_294_967_295));
    assert_eq!(eval_sv(&scope, "W[0]").sign(), Some(Sign::Unsigned));
    assert_eq!(eval_sv(&scope, "SH[0]").to_i128(), Some(4_464));
    assert_eq!(eval_sv(&scope, "SH[1]").to_i128(), Some(-4_464));
    assert_eq!(eval_sv(&scope, "SG[0]").to_i128(), Some(-1));
    assert_eq!(eval_sv(&scope, "S[0]").as_str(), Some("ab"));
    assert_eq!(eval_sv(&scope, "S[1]").as_str(), Some("A"));
    assert_eq!(eval_sv(&scope, "S[1] == \"A\""), Value::bit(true));
    assert_eq!(eval_sv(&scope, "R[0]"), Value::real(1.0));
    assert_eq!(eval_sv(&scope, "R[1]"), Value::real(2.5));
    assert_eq!(eval_sv(&scope, "R[1] * 2").as_real(), Some(5.0));
    assert_eq!(eval_sv(&scope, "I[0]").to_i128(), Some(4));
    assert_eq!(eval_sv(&scope, "I[1]").to_i128(), Some(-4));
    assert_eq!(eval_sv(&scope, "LG[1]").to_i128(), Some(-1));
    assert_eq!(eval_sv(&scope, "S").to_string(), "'{\"ab\", \"A\"}");
    assert_eq!(eval_sv(&scope, "R").to_string(), "'{1, 2.5}");
}

#[test]
fn assignment_pattern_elements_keep_the_declared_enum_type() {
    let enumeration = "typedef enum logic [1:0] { RED, BLUE } color_t;";
    let scope = scope_of_sv(&format!(
        "{enumeration} localparam color_t A[2] = '{{BLUE, color_t'(2'd3)}}; \
         color_t color; color_t colors[1] = '{{color}};",
    ));
    assert_eq!(typed_sv(&scope, "A[0]"), typed_sv(&scope, "BLUE"));
    assert_eq!(typed_sv(&scope, "colors[0]"), typed_sv(&scope, "BLUE"));
    assert_eq!(eval_sv(&scope, "A[0]").to_u128(), Some(1));
    assert_eq!(eval_sv(&scope, "A[1]").to_u128(), Some(3));

    for (declaration, item) in [
        ("localparam color_t A[1] = '{2'd3};", "2'd3"),
        ("logic [1:0] raw; color_t colors[1] = '{raw};", "raw"),
        (
            "typedef enum logic [1:0] { YELLOW, GREEN } other_t; \
             color_t colors[1] = '{GREEN};",
            "GREEN",
        ),
    ] {
        let source = format!("module m; {enumeration} {declaration} endmodule");
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declaration}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for node in common::module_items(&parse) {
            scope.add_item(&node, &mut diagnostics);
        }
        let errors = diagnostics.errors();
        assert_eq!(
            errors.len(),
            1,
            "{declaration}: {:?}",
            diagnostics.messages()
        );
        let error = &errors[0];
        assert!(error
            .message
            .contains("this element of the assignment pattern has type"));
        assert_eq!(
            &source[error.range.start.as_usize()..error.range.end.as_usize()],
            item
        );
    }
}

#[test]
fn assignment_pattern_converts_two_state_packed_struct_elements() {
    let scope = scope_of_sv(
        "typedef struct packed { bit [2:0] a; bit b; } pair_t; \
         typedef struct packed { logic [2:0] a; logic b; } four_state_t; \
         localparam pair_t A[1] = '{4'b1x1z}; \
         localparam four_state_t B[1] = '{4'b1x1z};",
    );
    assert_eq!(eval_sv(&scope, "A[0]").to_string(), "4'b1010");
    assert_eq!(eval_sv(&scope, "$isunknown(A[0])"), Value::bit(false));
    assert_eq!(eval_sv(&scope, "A[0] === 4'b1010"), Value::bit(true));
    assert_eq!(eval_sv(&scope, "B[0]").to_string(), "4'b1x1z");
}

#[test]
fn parenthesized_assignment_patterns_keep_the_initializer_type() {
    let scope = scope_of_sv(
        "typedef struct { int a; byte b; } pair_t; \
         localparam int A[2] = (('{5, 7})); localparam pair_t P = ('{3, 4}); \
         int runtime; int V[2] = (('{runtime, 8})); pair_t S = ('{runtime, 6});",
    );
    assert_eq!(eval_sv(&scope, "A[1]").to_i128(), Some(7));
    assert_eq!(eval_sv(&scope, "P.b").to_i128(), Some(4));
    assert_eq!(typed_sv(&scope, "V[0]"), DataType::int());
    assert_eq!(typed_sv(&scope, "S.a"), DataType::int());
}

/// A positional assignment pattern gives a constant of an unpacked struct
/// type one value per member, in the order of the declaration, each in the
/// member's type; a member read is the value stored for it (IEEE 1800-2017
/// §10.9, §7.2).
#[test]
fn positional_assignment_patterns_of_struct_constants() {
    let scope = scope_of_sv(
        "typedef struct { int a; byte b; logic [7:0] c; } s_t; localparam s_t S = '{300, -1, 8'hFF}; \
         typedef struct { real r; string s; logic [3:0] v; } t_t; localparam t_t T = '{1, \"x\", '1}; \
         typedef struct packed { logic [3:0] hi, lo; } pair_t; \
         typedef struct { pair_t p; int q; } outer_t; localparam outer_t O = '{8'hA5, 7}; \
         localparam s_t CS = S; localparam int SUM = S.b + S.c; localparam int Q = O.p.lo + O.q;",
    );
    assert_eq!(typed_sv(&scope, "S.a"), DataType::int());
    assert_eq!(
        typed_sv(&scope, "S.b"),
        vector(ElementType::Byte, Sign::Signed, &[])
    );
    assert_eq!(typed_sv(&scope, "S.c"), DataType::vector(8, Sign::Unsigned));
    assert_eq!(eval_sv(&scope, "S.a").to_i128(), Some(300));
    assert_eq!(eval_sv(&scope, "S.b").to_i128(), Some(-1));
    assert_eq!(eval_sv(&scope, "S.c").to_string(), "8'b11111111");
    assert_eq!(eval_sv(&scope, "S.c").to_u128(), Some(255));
    assert_eq!(eval_sv(&scope, "T.r"), Value::real(1.0));
    assert_eq!(eval_sv(&scope, "T.s").as_str(), Some("x"));
    assert_eq!(eval_sv(&scope, "T.v").to_string(), "4'b1111");
    assert_eq!(eval_sv(&scope, "O.p").to_string(), "8'b10100101");
    assert_eq!(eval_sv(&scope, "O.p.hi").to_string(), "4'b1010");
    assert_eq!(eval_sv(&scope, "O.p.lo").to_string(), "4'b0101");
    assert_eq!(eval_sv(&scope, "O.q").to_i128(), Some(7));
    assert_eq!(eval_sv(&scope, "Q").to_i128(), Some(12));
    assert_eq!(eval_sv(&scope, "CS.a").to_i128(), Some(300));
    assert_eq!(eval_sv(&scope, "CS.b").to_i128(), Some(-1));
    // The sum is evaluated in the 32 bits of its target, with both members
    // zero-extended, since one of them is unsigned (Table 11-21, §11.6.3).
    assert_eq!(eval_sv(&scope, "SUM").to_i128(), Some(510));
    assert_eq!(eval_sv(&scope, "$bits(S)").to_i128(), Some(48));
    assert_eq!(eval_sv(&scope, "$bits(O)").to_i128(), Some(40));
    assert_eq!(eval_sv(&scope, "T").to_string(), "'{1, \"x\", 4'b1111}");
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_sv_diags(&scope, "S.q", &mut diagnostics),
        DataType::Error
    );
    assert!(
        diagnostics.messages()[0].contains("has no member `q`"),
        "{:?}",
        diagnostics.messages()
    );
}

/// A constant function reads an element of an array: of a constant of the
/// scope the function was declared in, of a local it initializes with an
/// assignment pattern or assigns a whole array, of an argument, and of a
/// local it declares without an initializer, which holds the defaults
/// (IEEE 1364-2005 §10.3.5; IEEE 1800-2017 §13.4, Table 6-7).
#[test]
fn a_constant_function_reads_an_element_of_an_array() {
    let scope = scope_of_sv(
        "localparam int A[2] = '{5, 7}; localparam logic [3:0] D[3:0] = '{4, 3, 2, 1}; \
         function automatic int f(input int i); return A[i]; endfunction \
         function automatic int d(input int i); return D[i]; endfunction \
         function automatic int local_init(input int i); int L[3] = '{7, 8, 9}; return L[i]; endfunction \
         function automatic int local_whole(input int i); int L[3]; L = '{1, 2, 3}; return L[i]; endfunction \
         function automatic int local_copy(input int i); int L[3] = '{7, 8, 9}; int M[3]; M = L; return M[i]; endfunction \
         function automatic int local_default(); int L[3]; return L[1]; endfunction \
         function automatic int local_x(); logic L[2]; return L[1] === 1'bx; endfunction \
         function automatic int sum(input int a[2]); return a[0] + a[1]; endfunction \
         function automatic int pick(input logic [3:0] a[4], input int k); return a[k]; endfunction \
         function automatic int total(); int L[4] = '{1, 2, 3, 4}; int s = 0; \
         for (int i = 0; i < 4; i++) s += L[i]; return s; endfunction \
         typedef struct { int a; byte b; } s_t; localparam s_t S = '{20, 3}; \
         function automatic int read_s(); int v = S.a + S.b; return v; endfunction",
    );
    for (call, expected) in [
        ("f(0)", 5),
        ("f(1)", 7),
        ("f(1 + 0)", 7),
        ("f(2)", 0),
        ("f(-1)", 0),
        ("d(0)", 1),
        ("d(3)", 4),
        ("d(4)", 0),
        ("local_init(0)", 7),
        ("local_init(2)", 9),
        ("local_whole(0)", 1),
        ("local_whole(2)", 3),
        ("local_copy(1)", 8),
        ("local_default()", 0),
        ("local_x()", 1),
        ("sum(A)", 12),
        ("pick(D, 0)", 4),
        ("pick(D, 3)", 1),
        ("total()", 10),
        ("read_s()", 23),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
        assert_eq!(typed_sv(&scope, call), DataType::int(), "{call}");
    }
    // An array is passed element by element from the left bound, so the
    // port's first element is `D[3]` (IEEE 1800-2017 §6.22.1), and only to
    // a port of the same number of elements.
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "pick(A, 1)", &mut diagnostics).is_none());
    assert!(
        diagnostics.messages()[0].contains(
            "the argument `a` of `pick` is a value of type `int $ [0:1]`, and the port has type `logic [3:0] $ [0:3]`"
        ),
        "{:?}",
        diagnostics.messages()
    );
}

/// The containing variable's type governs writes through a packed select
/// (IEEE 1800-2017 §6.3.1, §6.8). Compare inside the function so converting its
/// return value cannot hide an unknown bit.
#[test]
fn packed_writes_to_two_state_locals_convert_unknowns() {
    for (ty, initial, select, value, expected) in [
        ("int", "32'h2f", "[3]", "1'bx", "32'h27"),
        ("int", "32'h2f", "[3:0]", "4'bx1z1", "32'h25"),
        ("byte", "8'h2f", "[2]", "1'bz", "8'h2b"),
        ("byte", "8'h2f", "[0 +: 4]", "4'bz1x1", "8'h25"),
        ("bit", "1'b1", "[0]", "1'bx", "1'b0"),
        ("bit", "1'b1", "[0:0]", "1'bz", "1'b0"),
        ("logic [7:0]", "8'h2f", "[3:0]", "4'bx1z1", "8'b0010x1z1"),
    ] {
        let scope = scope_of_sv(&format!(
            "function automatic bit scalar(); {ty} v = {initial}; \
             v{select} = {value}; return v === {expected}; endfunction \
             function automatic bit array_element(); {ty} a[2] = '{{{initial}, {initial}}}; \
             a[1]{select} = {value}; \
             return (a[0] === {initial}) && (a[1] === {expected}); endfunction",
        ));
        for call in ["scalar()", "array_element()"] {
            assert_eq!(
                eval_sv(&scope, call).to_u128(),
                Some(1),
                "{ty}{select} = {value} in {call}"
            );
        }
    }
}

/// A constant function assigns an element of one of its arrays: the element
/// the index names in the declared range takes the value, converted to the
/// element type, and the other elements keep theirs. A select inside the
/// element writes its bits, a compound assignment and `++` read the element
/// first, and a whole array assigned afterwards replaces what was written.
/// An index outside the declared range, or one with an `x` or a `z`, gives
/// no element a value, and the array keeps its values (IEEE 1364-2005
/// §5.2.1, §10.3.5; IEEE 1800-2017 §11.5.1, §13.4).
#[test]
fn a_constant_function_assigns_an_element_of_an_array() {
    let scope = scope_of_sv(
        "typedef struct { int a; byte b; } s_t; localparam s_t S = '{9, 1}; localparam int A[2] = '{3, 4}; \
         typedef enum { e0, e1, e2 } e3_t; \
         function automatic int put(input int i, v); int L[3] = '{7, 8, 9}; L[i] = v; \
         return L[0] * 100 + L[1] * 10 + L[2]; endfunction \
         function automatic int in_loop(); int L[4]; int s = 0; \
         for (int i = 0; i < 4; i++) L[i] = i * i; for (int i = 0; i < 4; i++) s += L[i]; return s; endfunction \
         function automatic int two_d(input int i, j); int L[2][2] = '{'{1, 2}, '{3, 4}}; L[i][j] = 9; \
         return L[1][0] * 1000 + L[0][1] * 100 + L[1][1] * 10 + L[0][0]; endfunction \
         function automatic int ranged(input int i); int L[5:7]; L[5] = 1; L[6] = 2; L[7] = 3; L[i] = 9; \
         return L[5] * 100 + L[6] * 10 + L[7]; endfunction \
         function automatic int descending(input int i); int M[3:1]; M[3] = 1; M[2] = 2; M[1] = 3; M[i] = 9; \
         return M[3] * 100 + M[2] * 10 + M[1]; endfunction \
         function automatic int narrow(input int v); byte L[2] = '{1, 2}; L[1] = v; return L[1]; endfunction \
         function automatic int ubyte(input int v); byte unsigned L[2] = '{1, 2}; L[1] = v; return L[1]; endfunction \
         function automatic int bits4(input logic [3:0] v); logic [3:0] L[2] = '{4'h3, 4'h5}; L[1] = v; \
         return {L[0], L[1]}; endfunction \
         function automatic int two_state(); bit [3:0] L[2]; L[1] = 4'b1x0z; return {L[0], L[1]}; endfunction \
         function automatic int whole_then(); int L[3] = '{7, 8, 9}; int M[3] = '{1, 1, 1}; M[0] = 4; L = M; \
         return L[0] * 100 + L[1] * 10 + L[2]; endfunction \
         function automatic int then_whole(); int L[3] = '{7, 8, 9}; L[1] = 5; L = '{1, 2, 3}; return L[1]; endfunction \
         function automatic int plus(input int v); int L[3] = '{7, 8, 9}; L[1] += v; L[2]++; return L[1] * 10 + L[2]; endfunction \
         function automatic int minus(); int L[3] = '{7, 8, 9}; L[1] -= 3; L[0]--; return L[1] * 10 + L[0]; endfunction \
         function automatic int bit_in(input int i, j); logic [3:0] L[2] = '{4'h3, 4'h5}; L[i][j] = 1'b1; \
         return {L[0], L[1]}; endfunction \
         function automatic int part_in(); logic [7:0] L[2] = '{8'h12, 8'h34}; L[1][7:4] = 4'hA; \
         return {L[0], L[1]}; endfunction \
         function automatic int outside(input int i); int L[2] = '{1, 2}; L[i] = 5; return L[0] * 10 + L[1]; endfunction \
         function automatic int unknown(input logic u); int L[2] = '{1, 2}; L[u] = 5; return L[0] * 10 + L[1]; endfunction \
         function automatic int compound_index(input logic [31:0] i); int L[2] = '{1, 2}; L[i] += 5; L[i]++; \
         return L[0] * 10 + L[1]; endfunction \
         function automatic int struct_elt(input int v); s_t L[2] = '{'{1, 2}, '{3, 4}}; s_t s = '{v, 5}; L[1] = s; L[0] = S; \
         return L[1].a * 1000 + L[1].b * 100 + L[0].a * 10 + L[0].b; endfunction \
         function automatic int row(); int L[2][2] = '{'{1, 2}, '{3, 4}}; int R[2] = '{8, 9}; L[0] = R; \
         return L[0][0] * 1000 + L[0][1] * 100 + L[1][0] * 10 + L[1][1]; endfunction \
         function automatic int port(input int a[2], input int i); a[i] = 7; return a[0] * 10 + a[1]; endfunction \
         function automatic int by_value(); int L[3] = '{7, 8, 9}; L[L[0] - 7] = 5; return L[0]; endfunction \
         function automatic int default_then(); int L[2]; L[1] = 5; return L[0] * 10 + L[1]; endfunction \
         function automatic int str_elt(); string S[2] = '{\"a\", \"b\"}; S[1] = \"cde\"; return (S[1] == \"cde\") * 10 + (S[0] == \"a\"); endfunction \
         function automatic int real_elt(); real R[2]; R[1] = 2.5; return (R[1] == 2.5) * 10 + (R[0] == 0.0); endfunction \
         function automatic int enum_elt(); e3_t E[2]; E[1] = e2; return (E[1] == e2) * 10 + (E[0] == e0); endfunction \
         function automatic int chosen(input int i); int L[2] = '{1, 2}; if (i > 1) L[1] = 5; else L[0] = 5; \
         return L[0] * 10 + L[1]; endfunction \
         function automatic int bad(); A[0] = 1; return A[0]; endfunction \
         function automatic int bad_value(); int L[2]; L[9] = S; return 1; endfunction \
         function automatic int bad_compound_value(); int L[2]; L[9] += S; return 1; endfunction",
    );
    for (call, expected) in [
        ("put(1, 5)", 759),
        ("put(0, 50)", 5_089),
        ("put(2, 1)", 781),
        ("put(2, 300)", 1_080),
        ("in_loop()", 14),
        ("two_d(1, 0)", 9_241),
        ("two_d(0, 1)", 3_941),
        ("ranged(6)", 193),
        ("ranged(5)", 923),
        ("ranged(7)", 129),
        ("descending(2)", 193),
        ("descending(3)", 923),
        ("descending(1)", 129),
        ("narrow(300)", 44),
        ("ubyte(513)", 1),
        ("ubyte(-1)", 255),
        ("bits4(8'hFA)", 0x3A),
        ("two_state()", 0x08),
        ("whole_then()", 411),
        ("then_whole()", 2),
        ("plus(3)", 120),
        ("minus()", 56),
        ("bit_in(1, 1)", 0x37),
        ("bit_in(0, 2)", 0x75),
        // A bit outside the element's range, and one whose index is not
        // known, has no destination.
        ("bit_in(1, 7)", 0x35),
        ("bit_in(1, 'x)", 0x35),
        ("part_in()", 0x12A4),
        ("outside(2)", 12),
        ("outside(-1)", 12),
        ("unknown(1'bx)", 12),
        ("unknown(1'bz)", 12),
        ("compound_index(1)", 18),
        ("compound_index(2)", 12),
        ("compound_index(1'bx)", 12),
        ("compound_index(1'bz)", 12),
        // A row that does not exist, and an element that does not exist.
        ("two_d(2, 0)", 3_241),
        ("two_d(1, 2)", 3_241),
        ("struct_elt(7)", 7_591),
        ("row()", 8_934),
        ("port(A, 1)", 37),
        ("by_value()", 5),
        ("default_then()", 5),
        ("str_elt()", 11),
        ("real_elt()", 11),
        ("enum_elt()", 11),
        ("chosen(2)", 15),
        ("chosen(0)", 52),
    ] {
        assert_eq!(eval_sv(&scope, call).to_u128(), Some(expected), "{call}");
        assert_eq!(typed_sv(&scope, call), DataType::int(), "{call}");
    }
    // A signed element keeps the sign of what it wraps to: 129 is -127 in a
    // `byte`.
    assert_eq!(eval_sv(&scope, "narrow(129)").to_i128(), Some(-127));
    assert_eq!(eval_sv(&scope, "narrow(-1)").to_i128(), Some(-1));
    // The right-hand side is read in the element's type even where no
    // element takes it: a value that cannot take the type is still an error.
    for (call, expected_diagnostic) in [
        ("bad_value()", "the target has type `int`"),
        (
            "bad_compound_value()",
            "`+` needs integral or real operands",
        ),
    ] {
        let mut diagnostics = Diagnostics::new();
        let node = expr_sv(call);
        assert_eq!(
            common::with_scope(&scope, &mut diagnostics, |evaluator| {
                evaluator.evaluate(&node, None)
            }),
            None,
            "{call}"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains(expected_diagnostic)),
            "{call}: {:?}",
            diagnostics.messages()
        );
    }
    // An element of a constant of the scope is not the function's to assign.
    let mut diagnostics = Diagnostics::new();
    let node = expr_sv("bad()");
    let _ = common::with_scope(&scope, &mut diagnostics, |evaluator| {
        evaluator.evaluate(&node, None)
    });
    assert!(
        diagnostics
            .messages()
            .iter()
            .any(|message| message.contains("`A` is none of them")),
        "{:?}",
        diagnostics.messages()
    );
}

/// A constant function assigns a member of one of its structs, or of a
/// struct that is an element of one of its arrays: the member takes the
/// value, converted to its type, and the other members keep theirs. A member
/// of an unpacked struct is a value of its own; a member of a packed struct
/// is a part select of its bits, which a further select writes, and a
/// two-state member takes `x` and `z` as zero. A compound assignment and
/// `++` read the member first, and a whole struct assigned afterwards
/// replaces what was written. An index outside the declared range before
/// the member, or one with an `x` or a `z`, gives no member a value, and the
/// right-hand side is still read in the member's type (IEEE 1364-2005
/// §5.2.1, §10.3.5; IEEE 1800-2017 §6.3.1, §7.2.1, §11.5.1, §13.4).
#[test]
fn a_constant_function_assigns_a_member_of_a_struct() {
    let scope = scope_of_sv(
        "typedef struct { int a; byte b; logic [7:0] c; } s_t; localparam s_t S = '{9, 1, 8'h10}; \
         typedef struct packed { logic [3:0] x; logic [3:0] y; } pk_t; typedef pk_t [1:0] pk2_t; \
         typedef struct packed { logic [3:0] x; bit [3:0] y; } pm_t; typedef struct packed { bit [3:0] x; bit [3:0] y; } pb_t; \
         typedef struct packed { pk_t p; logic [7:0] n; } op_t; \
         typedef struct { s_t inner; int n; s_t arr[2]; } outer_t; \
         typedef struct { real r; string s; } mix_t; \
         typedef enum { e0, e1, e2 } e3_t; typedef struct { e3_t c; int unsigned u; } misc_t; \
         function automatic int put(input int v); s_t s = '{1, 2, 3}; s.a = v; \
         return s.a * 10000 + s.b * 100 + s.c; endfunction \
         function automatic int each(); s_t s = '{1, 2, 3}; s.a = 5; s.b = 300; s.c = 8'hA7; \
         return s.a * 10000 + s.b * 100 + s.c; endfunction \
         function automatic int defaults(); s_t s; s.a = 7; return s.a * 100 + (s.b == 0) * 10 + (s.c === 8'hxx); endfunction \
         function automatic int plus(input int v); s_t s = '{7, 8, 9}; s.a += v; s.b++; return s.a * 100 + s.b; endfunction \
         function automatic int minus(); s_t s = '{7, 8, 9}; s.a -= 3; s.b--; return s.a * 10 + s.b; endfunction \
         function automatic int element(input int i, v); s_t a[2] = '{'{1, 2, 3}, '{4, 5, 6}}; a[i].a = v; \
         return a[0].a * 1000 + a[1].a * 100 + a[1].c * 10 + a[0].c; endfunction \
         function automatic int two_d(); s_t a[2][2] = '{'{S, S}, '{S, S}}; a[1][0].a = 5; a[0][1].b = 6; \
         return a[1][0].a * 10 + a[0][1].b; endfunction \
         function automatic int nested(); outer_t o = '{'{1, 2, 3}, 4, '{'{5, 6, 7}, '{8, 9, 10}}}; o.inner.a = 7; o.n = 1; \
         return o.inner.a * 1000 + o.n * 100 + o.inner.b * 10 + o.arr[1].a; endfunction \
         function automatic int nested_element(); outer_t o = '{'{1, 2, 3}, 4, '{'{5, 6, 7}, '{8, 9, 10}}}; o.arr[1].c = 8'hFF; \
         return o.arr[0].c * 10 + o.arr[1].c; endfunction \
         function automatic int member_whole(input int v); outer_t o = '{'{1, 2, 3}, 4, '{'{5, 6, 7}, '{8, 9, 10}}}; s_t s = '{v, 8, 9}; \
         o.inner = s; o.arr[1] = S; return o.inner.a * 1000 + o.arr[1].a * 100 + o.arr[0].a * 10 + o.n; endfunction \
         function automatic int members(); pk_t p = 8'h12; p.x = 4'hA; p.y = 4'hB; return p; endfunction \
         function automatic int packed_bit(); pk_t p = 8'h12; p.x = 4'hA; p.y[1] = 1'b1; return p; endfunction \
         function automatic int packed_part(); pk_t p = 8'h12; p.y[3:2] = 2'b11; return p; endfunction \
         function automatic int packed_compound(); pk_t p = 8'h12; p.x++; p.x += 2; return p; endfunction \
         function automatic int packed_element(); pk2_t q = 16'h1234; q[1].x = 4'hF; q[0].y = 4'hE; return q; endfunction \
         function automatic int packed_narrow(); pk_t p = 8'h12; p.y = -1; return p; endfunction \
         function automatic int two_state(); pb_t p = 8'h12; p.y = 4'b1x0z; return p; endfunction \
         function automatic int two_state_member(); pm_t p = 8'h12; p.y = 4'b1x0z; return p.x * 16 + p.y; endfunction \
         function automatic int four_state_member(); pm_t p = 8'h12; p.x = 4'b1x0z; return (p.x === 4'b1x0z) * 10 + p.y; endfunction \
         function automatic int nested_packed(); op_t o = 16'h1234; o.p.x = 4'hA; o.n = 8'hFF; return o; endfunction \
         function automatic int nested_packed_bit(); op_t o = 16'h1234; o.p.y[1] = 1'b1; return o; endfunction \
         function automatic int nested_packed_whole(); op_t o = 16'h1234; o.p = 8'hAB; o.p.y++; return o; endfunction \
         function automatic int member_bits(); s_t s = '{1, 2, 8'h30}; s.a[3] = 1'b1; s.c[7:4] = 4'hF; return s.a * 100 + s.c; endfunction \
         function automatic int whole_then(); s_t s = '{1, 2, 3}; s_t t = '{9, 9, 9}; s = t; s.a = 5; \
         return s.a * 100 + s.b * 10 + s.c; endfunction \
         function automatic int then_whole(); s_t s = '{1, 2, 3}; s_t t = '{9, 8, 7}; s.a = 5; s = t; return s.a * 100 + s.b * 10 + s.c; endfunction \
         function automatic int then_pattern(); s_t s = '{1, 2, 3}; s.a = 5; s = '{9, 8, 7}; return s.a * 100 + s.b * 10 + s.c; endfunction \
         function automatic int port(input s_t p, input int v); p.a = v; return p.a * 10 + p.b; endfunction \
         function automatic int str_member(); mix_t m = '{1.5, \"ab\"}; m.r = 2.5; m.s = \"c\"; return (m.r == 2.5) * 10 + (m.s == \"c\"); endfunction \
         function automatic int enum_member(); misc_t m = '{e1, 5}; m.c = e2; m.u = 7; return int'(m.c) * 10 + m.u; endfunction \
         function automatic int in_loop(); s_t a[3] = '{'{0, 0, 0}, '{0, 0, 0}, '{0, 0, 0}}; int s = 0; \
         for (int i = 0; i < 3; i++) a[i].a = i * i; for (int i = 0; i < 3; i++) s += a[i].a; return s; endfunction \
         function automatic int chosen(input int i); s_t s = '{1, 2, 3}; if (i > 1) s.a = 5; else s.b = 5; return s.a * 10 + s.b; endfunction \
         function automatic int outside(input int i); s_t a[2] = '{'{1, 2, 3}, '{4, 5, 6}}; a[i].a = 9; return a[0].a * 10 + a[1].a; endfunction \
         function automatic int unknown(input logic [3:0] u); s_t a[2] = '{'{1, 2, 3}, '{4, 5, 6}}; a[u].a = 9; return a[0].a * 10 + a[1].a; endfunction \
         function automatic int compound_index(input logic [31:0] i); s_t a[2]; a[i].a += 5; a[i].a++; return a[0].a * 10 + a[1].a; endfunction \
         function automatic int copy(); s_t a[2]; s_t t = '{4, 5, 6}; a[1] = t; a[0].a = 1; \
         return a[0].a * 100 + a[1].a * 10 + a[1].b; endfunction \
         function automatic int bad(); S.a = 1; return S.a; endfunction \
         function automatic int bad_member(); s_t s; s.z = 1; return 1; endfunction \
         function automatic int not_a_struct(); int v; v.x = 1; return 1; endfunction \
         function automatic int bad_value(); s_t s; s.a = S; return 1; endfunction \
         function automatic int bad_compound_value(); s_t s; s.a += S; return 1; endfunction \
         function automatic int bad_packed_value(); pk_t p; p.x = S; return 1; endfunction \
         function automatic int bad_outside_value(); s_t a[2]; a[9].a = S; return 1; endfunction",
    );
    for (call, expected) in [
        ("put(5)", 50_203),
        ("put(300)", 3_000_203),
        ("each()", 54_567),
        ("defaults()", 711),
        ("plus(3)", 1_009),
        ("minus()", 47),
        ("element(1, 9)", 1_963),
        ("element(0, 300)", 300_463),
        ("two_d()", 56),
        ("nested()", 7_128),
        ("nested_element()", 325),
        ("member_whole(7)", 7_954),
        ("members()", 171),
        ("packed_bit()", 162),
        ("packed_part()", 30),
        ("packed_compound()", 66),
        ("packed_element()", 62_014),
        ("packed_narrow()", 31),
        ("two_state()", 24),
        ("two_state_member()", 24),
        ("four_state_member()", 12),
        ("nested_packed()", 41_727),
        ("nested_packed_bit()", 4_660),
        ("nested_packed_whole()", 44_084),
        ("member_bits()", 1_140),
        ("whole_then()", 599),
        ("then_whole()", 987),
        ("then_pattern()", 987),
        ("port(S, 7)", 71),
        ("str_member()", 11),
        ("enum_member()", 27),
        ("in_loop()", 5),
        ("chosen(2)", 52),
        ("chosen(0)", 15),
        ("outside(5)", 14),
        ("outside(-1)", 14),
        ("unknown(4'hx)", 14),
        ("unknown(4'hz)", 14),
        ("compound_index(1)", 6),
        ("compound_index(2)", 0),
        ("compound_index(1'bx)", 0),
        ("compound_index(1'bz)", 0),
        ("copy()", 145),
    ] {
        assert_eq!(eval_sv(&scope, call).to_u128(), Some(expected), "{call}");
        assert_eq!(typed_sv(&scope, call), DataType::int(), "{call}");
    }
    // An argument is a copy of the caller's constant: `S` keeps its value.
    assert_eq!(eval_sv(&scope, "S.a").to_i128(), Some(9));
    // The right-hand side is read in the member's type even where no member
    // takes it: a value that cannot take the type is still an error.
    for (call, expected_diagnostic) in [
        ("bad_value()", "the target has type `int`"),
        (
            "bad_compound_value()",
            "`+` needs integral or real operands",
        ),
        ("bad_packed_value()", "the target has type `logic [3:0]`"),
        ("bad_outside_value()", "the target has type `int`"),
    ] {
        let mut diagnostics = Diagnostics::new();
        let node = expr_sv(call);
        assert_eq!(
            common::with_scope(&scope, &mut diagnostics, |evaluator| {
                evaluator.evaluate(&node, None)
            }),
            None,
            "{call}"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains(expected_diagnostic)),
            "{call}: {:?}",
            diagnostics.messages()
        );
    }
    // A member of a constant of the scope is not the function's to assign,
    // and a name that is no member of the struct is an error at the name.
    for (call, expected_diagnostic) in [
        ("bad()", "`S` is none of them"),
        ("bad_member()", "has no member `z`"),
        ("not_a_struct()", "`int` has no member `x`"),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, call, &mut diagnostics),
            None,
            "{call}"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains(expected_diagnostic)),
            "{call}: {:?}",
            diagnostics.messages()
        );
    }
}

/// A `foreach` in a constant function gives each loop variable, in nested
/// loops, the indices of one dimension of its array, from the left bound of
/// the declared range to its right bound, and runs the body once for each:
/// over a fixed-size array of one, two or three dimensions, over a
/// descending, an ascending or a negative range, over an argument, over a
/// constant of the scope, over a member of a struct or an element of an
/// array a path names, and over the packed dimensions of an integral value,
/// an integer atom type having the implicit range of its width. An empty
/// loop variable skips its dimension, fewer loop variables than dimensions
/// iterate the first ones only, and a header that names none runs the body
/// not at all. The loop variable is an `int` of the loop alone: it shadows
/// a local for the body and is restored after, and its value at the end of
/// a pass gives the next index. `break`, `continue`, `return` and `disable`
/// leave the loop as they leave any other (IEEE 1800-2017 §6.3.2, §12.7.5,
/// §13.4).
#[test]
fn a_constant_function_iterates_with_foreach() {
    let scope = scope_of_sv(
        "localparam int A[0:3] = '{3, 5, 7, 9}; localparam int B[0:1][0:2] = '{'{1, 2, 3}, '{4, 5, 6}}; \
         localparam int A3[3] = '{1, 2, 3}; \
         typedef enum logic [1:0] { e0, e1 } e2_t; typedef struct { int x[2]; int y; } s_t; \
         function automatic int fe_fill(); int L[4]; int s = 0; foreach (L[i]) begin L[i] = i * i; s += L[i]; end \
         return s; endfunction \
         function automatic int fe_desc(); int L[5:1]; int s = 0; \
         foreach (L[i]) begin L[i] = i * 10; s = s * 100 + i; end return s; endfunction \
         function automatic int fe_desc_elems(); int L[5:1]; foreach (L[i]) L[i] = i * 10; \
         return L[1] * 1000 + L[5]; endfunction \
         function automatic int fe_asc_elems(); int L[1:5]; foreach (L[i]) L[i] = i * 10; \
         return L[1] * 1000 + L[5]; endfunction \
         function automatic int fe_neg(); int L[-2:1]; int s = 0; \
         foreach (L[i]) begin L[i] = -i; s = s * 10 + (i + 3); end return s; endfunction \
         function automatic int fe_two_d(); int L[0:1][0:2]; int s = 0; \
         foreach (L[i, j]) begin L[i][j] = i * 3 + j; s = s * 10 + L[i][j]; end return s; endfunction \
         function automatic int fe_desc_two(); int L[1:0][2:1]; int n = 0; \
         foreach (L[i, j]) n = n * 10 + (i * 10 + j); return n; endfunction \
         function automatic int fe_skip(); int L[0:1][0:2]; int s = 0; L[1][0] = 4; L[1][1] = 5; L[1][2] = 6; \
         foreach (L[, j]) s = s * 10 + L[1][j]; return s; endfunction \
         function automatic int fe_outer_only(); int L[0:1][0:2]; int s = 0; \
         foreach (L[i]) s = s * 10 + i + 7; return s; endfunction \
         function automatic int fe_three_d(); int L[0:1][1:2][3:3]; int s = 0; L[0][1][3] = 1; L[0][2][3] = 2; \
         L[1][1][3] = 3; L[1][2][3] = 4; foreach (L[i, j, k]) s = s * 10 + L[i][j][k]; return s; endfunction \
         function automatic int fe_skip_middle(); int L[0:1][0:2][0:1]; int s = 0; \
         foreach (L[i, j, ]) begin L[i][j][1] = i * 10 + j; s = s * 100 + L[i][j][1]; end return s; endfunction \
         function automatic int fe_skip_ends(); int L[0:1][0:2][0:1]; int s = 0; \
         foreach (L[, j, k]) begin L[1][j][k] = j * 10 + k; s += L[1][j][k]; end return s; endfunction \
         function automatic int fe_nested(); int L[0:2][0:2]; int s = 0; \
         foreach (L[i]) begin foreach (L[j]) L[i][j] = i * j; end foreach (L[i, j]) s += L[i][j]; return s; endfunction \
         function automatic int fe_brk(); int L[0:5]; int s = 0; \
         foreach (L[i]) begin if (i == 2) continue; if (i == 4) break; L[i] = i; s += i; end return s * 10 + L[3]; endfunction \
         function automatic int fe_ret(); int L[0:5]; \
         foreach (L[i]) begin L[i] = i; if (i == 3) return L[i] * 10; end return -1; endfunction \
         function automatic int fe_break_outer(); int L[2][2]; int n = 0; \
         foreach (L[i]) begin foreach (L[j]) begin if (j == 1) break; n++; end end return n; endfunction \
         function automatic int fe_continue_inner(); int L[2][2]; int n = 0; \
         foreach (L[i, j]) begin if (j == 0) continue; n++; end return n; endfunction \
         function automatic int fe_disable(); int L[4]; int n = 0; \
         begin : blk foreach (L[i]) begin if (i == 2) disable blk; n++; end end return n; endfunction \
         function automatic int fe_shadow(); byte b[0:2]; int i = 100; int s = 0; \
         foreach (b[i]) begin b[i] = i + 1; s += i; end return s * 100 + i + b[2]; endfunction \
         function automatic int fe_redeclare(); int L[3]; int n = 0; \
         foreach (L[i]) begin int i = 9; n += i; end foreach (L[i]) n += i; return n; endfunction \
         function automatic int fe_param_shadow(); localparam int k = 7; int L[2]; int s = 0; \
         foreach (L[k]) s += k; return s * 10 + k; endfunction \
         function automatic int fe_outer(); int s = 0; foreach (A[i]) s += A[i]; return s; endfunction \
         function automatic int fe_outer_two(); int s = 0; foreach (B[i, j]) s = s * 10 + B[i][j]; return s; endfunction \
         function automatic int fe_arg(input int a[3]); int s = 0; foreach (a[i]) s = s * 10 + a[i]; return s; endfunction \
         function automatic int fe_element_path(); int L[0:1][0:2]; int n = 0; L[1][0] = 5; L[1][1] = 6; L[1][2] = 7; \
         foreach (L[1][j]) n = n * 10 + L[1][j]; return n; endfunction \
         function automatic int fe_member_path(); s_t s; int n = 0; s.x[0] = 3; s.x[1] = 4; \
         foreach (s.x[i]) n = n * 10 + s.x[i]; return n; endfunction \
         function automatic int fe_packed(); logic [3:0][7:0] v; int s; v = 32'h12345678; s = 0; \
         foreach (v[i]) s += v[i]; return s; endfunction \
         function automatic int fe_atom(); int v; int n = 0; foreach (v[i]) n += i; return n; endfunction \
         function automatic int fe_long(); longint v; int n = 0; foreach (v[i]) n++; return n; endfunction \
         function automatic int fe_vec(); logic [3:0] v; int n = 0; foreach (v[i]) n = n * 10 + i; return n; endfunction \
         function automatic int fe_enum(); e2_t e; int n = 0; foreach (e[i]) n = n * 10 + i; return n; endfunction \
         function automatic int fe_empty_body(); int L[3]; int n = 0; foreach (L[i]) ; foreach (L[i]) n++; return n; endfunction \
         function automatic int fe_one(); int L[2:2]; int n = 0; \
         foreach (L[i]) begin L[i] = i * 3; n = n * 10 + i; end return n * 10 + L[2]; endfunction \
         function automatic int fe_no_variable(); int L[2]; int n = 7; foreach (L[]) n++; foreach (L[,]) n++; return n; endfunction \
         function automatic int fe_trailing(); int L[2]; int n = 0; foreach (L[i,]) n++; return n; endfunction \
         function automatic int fe_modified(); int L[0:5]; int n = 0; \
         foreach (L[i]) begin L[i] = i; n = n * 10 + i; i = i + 2; end return n; endfunction \
         function automatic int fe_modified_back(); int L[0:3]; int n = 0; int done = 0; \
         foreach (L[i]) begin n = n * 10 + i; if (i == 1 && !done) begin done = 1; i = i - 2; end end return n; endfunction \
         function automatic int fe_whole(); int L[3] = '{7, 8, 9}; int n = 0; \
         foreach (L[i]) L[i] = L[i] * 10; foreach (L[i]) n = n * 100 + L[i]; return n; endfunction \
         function automatic int fe_str_elt(); string S[2]; int n = 0; \
         foreach (S[i]) begin S[i] = \"ab\"; n++; end return n * 10 + (S[1] == \"ab\"); endfunction \
         function automatic int fe_real_elt(); real R[2]; int n = 0; \
         foreach (R[i]) begin R[i] = 2.5; n++; end return n * 10 + (R[1] == 2.5); endfunction \
         function automatic int fe_two_state(); bit [3:0] L[2]; foreach (L[i]) L[i] = 4'b1x0z; return {L[0], L[1]}; endfunction \
         function automatic int fe_element_bits(); int L[2]; int n = 0; foreach (L[i, j]) n++; return n; endfunction \
         function automatic int fe_element_rows(); logic [3:0] L[2]; int n = 0; \
         foreach (L[i, j]) n = n * 10 + i * 10 + j; return n; endfunction \
         function integer fe_old; input integer x; integer a [0:2]; integer s; \
         begin s = 0; foreach (a[i]) begin a[i] = i + x; s = s + a[i]; end fe_old = s; end endfunction",
    );
    for (call, expected) in [
        ("fe_fill()", 14),
        ("fe_desc()", 504_030_201),
        ("fe_desc_elems()", 10_050),
        ("fe_asc_elems()", 10_050),
        ("fe_neg()", 1_234),
        ("fe_two_d()", 12_345),
        ("fe_desc_two()", 13_121),
        ("fe_skip()", 456),
        ("fe_outer_only()", 78),
        ("fe_three_d()", 1_234),
        ("fe_skip_middle()", 102_101_112),
        ("fe_skip_ends()", 63),
        ("fe_nested()", 9),
        ("fe_brk()", 43),
        ("fe_ret()", 30),
        ("fe_break_outer()", 2),
        ("fe_continue_inner()", 2),
        ("fe_disable()", 2),
        ("fe_shadow()", 403),
        ("fe_redeclare()", 30),
        ("fe_param_shadow()", 17),
        ("fe_outer()", 24),
        ("fe_outer_two()", 123_456),
        ("fe_arg(A3)", 123),
        ("fe_element_path()", 567),
        ("fe_member_path()", 34),
        ("fe_packed()", 276),
        ("fe_atom()", 496),
        ("fe_long()", 64),
        ("fe_vec()", 3_210),
        ("fe_enum()", 10),
        ("fe_empty_body()", 3),
        ("fe_one()", 26),
        ("fe_no_variable()", 7),
        ("fe_trailing()", 2),
        // The loop variable is a variable: the next index follows its value
        // at the end of a pass, as it does in Icarus Verilog 13.0 and
        // Verilator 5.054.
        ("fe_modified()", 3),
        ("fe_modified_back()", 10_123),
        ("fe_whole()", 708_090),
        ("fe_str_elt()", 21),
        ("fe_real_elt()", 21),
        ("fe_two_state()", 0x88),
        ("fe_element_bits()", 64),
        ("fe_element_rows()", 32_114_320),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, call, &mut diagnostics).and_then(|value| value.to_u128()),
            Some(expected),
            "{call}: {:?}",
            diagnostics.all()
        );
        assert!(diagnostics.is_empty(), "{call}: {:?}", diagnostics.all());
        assert_eq!(typed_sv(&scope, call), DataType::int(), "{call}");
    }

    // The notation of Verilog-2005, read as IEEE 1800: an array declared
    // by a range after its name in a function declared without a header.
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        eval_sv_diags(&scope, "fe_old(1)", &mut diagnostics).and_then(|value| value.to_u128()),
        Some(6)
    );
    assert!(diagnostics.is_empty(), "{:?}", diagnostics.all());
    assert_eq!(typed_sv(&scope, "fe_old(1)"), DataType::integer());

    // Where the text after `context`, inside `statement`, starts.
    fn after(source: &str, statement: &str, context: &str) -> usize {
        let statement_at = source
            .find(statement)
            .expect("the statement is in the module");
        statement_at
            + statement
                .find(context)
                .expect("the context is in the statement")
            + context.len()
    }

    // More loop variables than the array has dimensions, and an integral
    // type of one bit, a real, a string and a packed struct, which have
    // none: an error at the first loop variable with no dimension.
    for (locals, statement, context, reported, name, dimensions, variables) in [
        (
            "logic L[2]; int n = 0;",
            "foreach (L[i, j]) n++;",
            "foreach (L[i, ",
            "j",
            "L",
            1,
            2,
        ),
        (
            "logic L[2][2]; int n = 0;",
            "foreach (L[i, j, k]) n++;",
            "foreach (L[i, j, ",
            "k",
            "L",
            2,
            3,
        ),
        (
            "real L[2]; int n = 0;",
            "foreach (L[i, j]) n++;",
            "foreach (L[i, ",
            "j",
            "L",
            1,
            2,
        ),
        (
            "logic v; int n = 0;",
            "foreach (v[i]) n++;",
            "foreach (",
            "v",
            "v",
            0,
            1,
        ),
        (
            "bit v; int n = 0;",
            "foreach (v[i]) n++;",
            "foreach (",
            "v",
            "v",
            0,
            1,
        ),
        (
            "real r; int n = 0;",
            "foreach (r[i]) n++;",
            "foreach (",
            "r",
            "r",
            0,
            1,
        ),
        (
            "string s; int n = 0;",
            "foreach (s[i]) n++;",
            "foreach (",
            "s",
            "s",
            0,
            1,
        ),
        (
            "pk_t p; int n = 0;",
            "foreach (p[i]) n++;",
            "foreach (",
            "p",
            "p",
            0,
            1,
        ),
        (
            "int v; int n = 0;",
            "foreach (v[i, j]) n++;",
            "foreach (v[i, ",
            "j",
            "v",
            1,
            2,
        ),
    ] {
        for (open, close) in [("", ""), ("begin", "end")] {
            let source = format!(
                "module m; typedef struct packed {{ logic [3:0] x; logic [3:0] y; }} pk_t; \
                 function automatic int f(); {open} {locals} {statement} return n; {close} endfunction \
                 localparam int R = f(); endmodule"
            );
            let parse = Language::SystemVerilog.parse(&source);
            assert!(parse.is_ok(), "{}", parse.render("m.sv"));
            let mut scope = MapScope::new();
            let mut diagnostics = Diagnostics::new();
            for item in common::module_items(&parse) {
                scope.add_item(&item, &mut diagnostics);
            }
            assert!(
                scope.get("R").and_then(Binding::value).is_none(),
                "{source}"
            );
            let [error] = diagnostics.errors() else {
                panic!("{source}: {:?}", diagnostics.all());
            };
            assert!(
                error.message.contains(&format!(
                    "`{name}` has {dimensions}, and this one names {variables} loop variables"
                )),
                "{source}: {error:?}"
            );
            let (start, end) = error.range.as_usize();
            assert_eq!(
                start,
                after(&source, statement, context),
                "{source}: {error:?}"
            );
            assert_eq!(&parse.source()[start..end], reported, "{source}: {error:?}");
        }
    }

    // The values of an associative array with the wildcard index type are
    // not iterated, in the first dimension the loop variables name or in
    // one nested in another: a loop variable for such a dimension is
    // reported where it is written. A dynamic array or a queue nested
    // after an empty loop variable is reported too: the empty slot names
    // no index of the dimension before it to select the elements of the
    // nested one.
    for (locals, statement, context, construct, nested) in [
        (
            "int a[*]; int n = 0;",
            "foreach (a[i]) n++;",
            "foreach (a[",
            "an associative array with the index type `*`",
            "",
        ),
        (
            "int a[2][*]; int n = 0;",
            "foreach (a[i, j]) n++;",
            "foreach (a[i, ",
            "an associative array with the index type `*`",
            "",
        ),
        (
            "int a[2][]; int n = 0;",
            "foreach (a[, j]) n++;",
            "foreach (a[, ",
            "a dynamic array",
            ", nested after an empty loop variable,",
        ),
        (
            "int a[2][3][$]; int n = 0;",
            "foreach (a[i, , j]) n++;",
            "foreach (a[i, , ",
            "a queue",
            ", nested after an empty loop variable,",
        ),
    ] {
        let source = format!(
            "module m; function automatic int f(); {locals} {statement} return n; endfunction \
             localparam int R = f(); endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            scope.get("R").and_then(Binding::value).is_none(),
            "{source}"
        );
        assert!(
            diagnostics.errors().is_empty(),
            "{source}: {:?}",
            diagnostics.errors()
        );
        let [unsupported] = diagnostics.unsupported_constructs() else {
            panic!("{source}: {:?}", diagnostics.all());
        };
        assert_eq!(
            unsupported.message,
            format!(
                "`foreach` over {construct}{nested} in a constant function is not supported yet"
            ),
            "{source}"
        );
        let (start, end) = unsupported.range.as_usize();
        let reported = after(&source, statement, context);
        assert_eq!(start, reported, "{source}");
        assert_eq!(
            &parse.source()[start..end],
            &statement[statement.find(context).unwrap() + context.len()..][..1],
            "{source}"
        );
    }

    // A loop variable belongs to its loop: a second one of the same name in
    // the header is an error at the second, and the name is unknown after
    // the loop, on a branch that is not taken too.
    for (statement, context, message) in [
        (
            "foreach (L[i, i]) n++;",
            "foreach (L[i, ",
            "`i` is declared twice in the header of this `foreach`",
        ),
        (
            "foreach (L[i]) n++; n = n + i;",
            "n = n + ",
            "`i` is not a name this scope knows",
        ),
        (
            "if (0) foreach (L[i, i]) n++;",
            "foreach (L[i, ",
            "`i` is declared twice in the header of this `foreach`",
        ),
        (
            "if (0) begin foreach (L[i]) n++; n = n + i; end",
            "n = n + ",
            "`i` is not a name this scope knows",
        ),
    ] {
        for (open, close) in [("", ""), ("begin", "end")] {
            let source = format!(
                "module m; function automatic int f(); {open} int L[2]; int n = 0; {statement} \
                 return n; {close} endfunction localparam int R = f(); endmodule"
            );
            let parse = Language::SystemVerilog.parse(&source);
            assert!(parse.is_ok(), "{}", parse.render("m.sv"));
            let mut scope = MapScope::new();
            let mut diagnostics = Diagnostics::new();
            for item in common::module_items(&parse) {
                scope.add_item(&item, &mut diagnostics);
            }
            assert!(
                scope.get("R").and_then(Binding::value).is_none(),
                "{source}"
            );
            let [error] = diagnostics.errors() else {
                panic!("{source}: {:?}", diagnostics.all());
            };
            assert!(error.message.contains(message), "{source}: {error:?}");
            let (start, end) = error.range.as_usize();
            assert_eq!(
                start,
                after(&source, statement, context),
                "{source}: {error:?}"
            );
            assert_eq!(&parse.source()[start..end], "i", "{source}: {error:?}");
        }
    }

    // The array is read as a constant function reads: a variable of the
    // scope is not a constant, and a hierarchical name is not read.
    for (declaration, statement, iterated, message) in [
        ("int V[2];", "foreach (V[i]) n++;", "V", "`V` is a variable"),
        (
            "localparam int W[2] = '{1, 2};",
            "foreach (m.W[i]) n++;",
            "m.W",
            "a constant function shall not read a hierarchical name",
        ),
    ] {
        let source = format!(
            "module m; {declaration} function automatic int f(); int n = 0; {statement} \
             return n; endfunction localparam int R = f(); endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            scope.get("R").and_then(Binding::value).is_none(),
            "{source}"
        );
        let [error] = diagnostics.errors() else {
            panic!("{source}: {:?}", diagnostics.all());
        };
        assert!(error.message.contains(message), "{source}: {error:?}");
        let (start, end) = error.range.as_usize();
        assert_eq!(start, after(&source, statement, "foreach ("), "{source}");
        assert_eq!(&parse.source()[start..end], iterated, "{source}: {error:?}");
    }

    // Every pass costs a step of the budget, so a loop wider than the
    // budget is reported, not waited for.
    let node = expr_sv("fe_long()");
    let mut diagnostics = Diagnostics::new();
    let value = {
        let mut evaluator = Evaluator::with_options(
            &scope,
            &mut diagnostics,
            Options {
                max_steps: 10,
                ..Options::default()
            },
        );
        evaluator.evaluate(&node, None)
    };
    assert_eq!(value, None);
    assert!(
        diagnostics
            .messages()
            .iter()
            .any(|message| message.contains("did not finish within 10 statements")),
        "{:?}",
        diagnostics.messages()
    );
}

/// Assignment checks see the declared source type before conversion, in both
/// constant evaluation and type-only initializers (§6.16, §6.19.3, §10.9).
#[test]
fn declarations_check_assignment_compatibility_before_conversion() {
    let declarations = r#"localparam string S = "12";
                          typedef enum { RED, BLUE } color_t;
                          typedef struct { int n; } rec_t;
                          function automatic int f(input int v); return v; endfunction"#;
    for (declaration, offending, diagnostic) in [
        (
            "localparam color_t P = 7;",
            "7",
            "the target has type `enum int { RED, BLUE }`",
        ),
        ("localparam int P = S;", "S", "the target has type `int`"),
        ("localparam real P = S;", "S", "the target has type `real`"),
        (
            "localparam string P = 2.5;",
            "2.5",
            "the target has type `string`",
        ),
        ("localparam int P = f(S);", "S", "the port has type `int`"),
        (
            "localparam int P[1] = '{default: S};",
            "S",
            "assignment pattern has type `int`",
        ),
        (
            "localparam rec_t P = '{default: S};",
            "S",
            "assignment pattern has type `int`",
        ),
        ("string s; int P = s;", "s", "the target has type `int`"),
        ("string s; int P = f(s);", "s", "the port has type `int`"),
    ] {
        let parse = Language::SystemVerilog
            .parse(&format!("module m; {declarations} {declaration} endmodule"));
        assert!(parse.is_ok(), "{}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let [error] = diagnostics.errors() else {
            panic!("{declaration}: {:?}", diagnostics.all());
        };
        assert!(
            error.message.contains(diagnostic),
            "{declaration}: {error:?}"
        );
        let (start, end) = error.range.as_usize();
        assert_eq!(&parse.source()[start..end], offending, "{declaration}");
        assert!(
            scope.get("P").and_then(Binding::value).is_none(),
            "{declaration}"
        );
    }

    let scope = scope_of_sv(&format!(
        r#"{declarations}
           localparam color_t C = color_t'(7), B = BLUE;
           localparam int I = int'(S), L = "12", F = f(int'(S));
           localparam real R = int'(S);
           localparam int A[1] = '{{default: int'(S)}};
           localparam rec_t T = '{{default: "12"}};"#
    ));
    assert_eq!(eval_sv(&scope, "C").to_i128(), Some(7));
    assert_eq!(eval_sv(&scope, "B").to_i128(), Some(1));
    for name in ["I", "L", "F", "A[0]", "T.n"] {
        assert_eq!(eval_sv(&scope, name).to_i128(), Some(0x3132), "{name}");
    }
    assert_eq!(eval_sv(&scope, "R"), Value::Real(12594.0));
}

#[test]
fn packed_member_writes_preserve_two_state_conversion_through_nesting() {
    let scope = scope_of_sv(
        "typedef struct packed { logic tag; byte b; } inner_t;
         typedef struct packed { inner_t s; logic a; } outer_t;
         function automatic int direct();
             inner_t s = '0;
             s.b[0] = 1'bx;
             s.b[3:1] = 3'b1z1;
             s.tag = 1'bz;
             return s === {1'bz, 8'h0a};
         endfunction
         function automatic int nested();
             outer_t o = '0;
             o.s.b[0] = 1'bx;
             o.s.b[3:1] = 3'b1z1;
             o.s.tag = 1'bz;
             return o === {1'bz, 8'h0a, 1'b0};
         endfunction",
    );
    for call in ["direct()", "nested()"] {
        assert_eq!(eval_sv(&scope, call).to_u128(), Some(1), "{call}");
    }
}

#[test]
fn struct_member_names_accept_equivalent_escaped_spellings() {
    let scope = scope_of_sv(
        r"typedef struct packed { logic [3:0] x; logic [3:0] \y ; } pair_t;
          function automatic int update_pair();
              pair_t s = '0;
              s.\x  = 7;
              s.y = 3;
              return s.\x  * 10 + s.y;
          endfunction",
    );
    assert_eq!(eval_sv(&scope, "update_pair()").to_u128(), Some(73));
}

#[test]
fn scope_resolution_cannot_select_a_struct_member() {
    let scope = scope_of_sv(
        "typedef struct packed { logic [3:0] x; } t;
         localparam t S = 7;
         localparam t ITEMS[1] = '{S};
         typedef enum { A, B } e_t;
         function automatic int write_scoped(); t s = 0; s::x = 7; return s; endfunction
         function automatic int read_scoped(); t s = 7; return s::x; endfunction",
    );
    assert_eq!(eval_sv(&scope, "S.x").to_u128(), Some(7));
    assert_eq!(eval_sv(&scope, "e_t::B").to_u128(), Some(1));
    assert_eq!(eval_sv(&scope, "ITEMS[0].x[e_t::B]").to_u128(), Some(1));
    for text in ["write_scoped()", "read_scoped()", "S::x", "ITEMS[0]::x"] {
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, text, &mut diagnostics).is_none(),
            "{text}"
        );
        assert!(
            diagnostics
                .errors()
                .iter()
                .any(|error| error.message.contains("::")),
            "{text}: {:?}",
            diagnostics.all()
        );
    }
}

/// A write through a struct member of a constant function names what it
/// reaches. A member that is not declared is diagnosed at its name, even
/// where an index before it names no element; a member of a constant of the
/// scope is not the function's to assign; a local declared `const` is
/// diagnosed at the left-hand side, on a branch that is not taken too; and a
/// value that cannot take the member's type is diagnosed at the value, or
/// at the assignment for a compound one (IEEE 1364-2005 §10.3.5; IEEE
/// 1800-2017 §6.20.6).
#[test]
fn writes_to_struct_members_report_their_target() {
    let decls = "typedef struct { int x; int y; } pair_t; localparam pair_t P = '{1, 2}; localparam int Q = 3;";
    for (locals, statement, target, message) in [
        ("pair_t p = '{1, 2};", "p.z = 7;", "z", "has no member `z`"),
        ("pair_t a[2];", "a[0].z = 7;", "z", "has no member `z`"),
        ("pair_t a[2];", "a[9].z = 7;", "z", "has no member `z`"),
        ("pair_t a[2];", "if (0) a[0]::x++;", "::", "scope of `::`"),
        ("int v;", "v.x = 7;", "x", "`int` has no member `x`"),
        ("", "P.x = 7;", "P.x", "`P` is none of them"),
        (
            "const pair_t c = '{1, 2};",
            "c.x = 7;",
            "c.x",
            "cannot assign to const variable `c`",
        ),
        (
            "const pair_t c = '{1, 2};",
            "if (0) c.x++;",
            "c.x",
            "cannot assign to const variable `c`",
        ),
        ("pair_t p;", "p.x = P;", "P", "the target has type `int`"),
        (
            "pair_t p;",
            "p.x += P;",
            "p.x += P",
            "`+` needs integral or real operands",
        ),
    ] {
        for (open, close) in [("", ""), ("begin", "end")] {
            let source = format!(
                "module m; {decls} function automatic int f(); {open} {locals} {statement} \
                 return Q; {close} endfunction localparam int R = f(); endmodule"
            );
            let parse = Language::SystemVerilog.parse(&source);
            assert!(parse.is_ok(), "{}", parse.render("m.sv"));
            let mut scope = MapScope::new();
            let mut diagnostics = Diagnostics::new();
            for item in common::module_items(&parse) {
                scope.add_item(&item, &mut diagnostics);
            }
            assert!(
                scope.get("R").and_then(Binding::value).is_none(),
                "{source}"
            );
            let [error] = diagnostics.errors() else {
                panic!("{source}: {:?}", diagnostics.all());
            };
            assert!(error.message.contains(message), "{source}: {error:?}");
            let (start, end) = error.range.as_usize();
            assert_eq!(&parse.source()[start..end], target, "{source}: {error:?}");
        }
    }
}

#[test]
fn constant_function_locals_declared_const_reject_writes_at_the_lvalue() {
    let decl = "const int a[2] = '{10, 20};";
    for (statement, target) in [
        ("a[0] = 7;", "a[0]"),
        ("a[0] += 7;", "a[0]"),
        ("a[0]++;", "a[0]"),
        ("a[2] = 7;", "a[2]"),
        ("if (0) a[0]--;", "a[0]"),
        ("a = '{0, 0};", "a"),
    ] {
        for (open, close) in [("", ""), ("begin", "end")] {
            let source = format!(
                "module m; function automatic int f(); {open} {decl} {statement} \
                 return a[0]; {close} endfunction localparam int P = f(); endmodule"
            );
            let parse = Language::SystemVerilog.parse(&source);
            assert!(parse.is_ok(), "{}", parse.render("m.sv"));
            let mut scope = MapScope::new();
            let mut diagnostics = Diagnostics::new();
            for item in common::module_items(&parse) {
                scope.add_item(&item, &mut diagnostics);
            }
            assert!(
                scope.get("P").and_then(Binding::value).is_none(),
                "{source}"
            );
            let [error] = diagnostics.errors() else {
                panic!("{source}: {:?}", diagnostics.all());
            };
            assert_eq!(error.message, "cannot assign to const variable `a`");
            let (start, end) = error.range.as_usize();
            assert_eq!(
                start,
                source.find(statement).unwrap() + statement.find(target).unwrap()
            );
            assert_eq!(&source[start..end], target);
        }
    }

    let scope = scope_of_sv(
        "function automatic int read_only(); const int a[2] = '{10, 20}; \
           return a[0]; endfunction \
         function automatic int writable(); int a[2] = '{const'(10), 20}; \
           a[0] = 7; return a[0]; endfunction \
         function automatic int shadowed(); const int a = 10; \
           begin int a = 0; a++; end return a; endfunction",
    );
    for (call, expected) in [("read_only()", 10), ("writable()", 7), ("shadowed()", 10)] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, call, &mut diagnostics).and_then(|value| value.to_i128()),
            Some(expected),
            "{call}"
        );
        assert!(
            diagnostics.messages().is_empty(),
            "{call}: {:?}",
            diagnostics.all()
        );
    }
}

#[test]
fn array_element_writes_check_assignment_compatibility_even_when_the_index_misses() {
    let enums = "typedef enum { RED, BLUE } color_t; typedef enum { OTHER = 4 } other_t;";
    let color = "enum int { RED, BLUE }";
    for (ty, assignment, expected_type) in [
        ("color_t", "= 7", color),
        ("color_t", "= OTHER", color),
        ("color_t", "+= 1", color),
        ("color_t", "<<= 1", color),
        ("color_t", "++", color),
        ("color_t", "--", color),
        ("string", "= 2.5", "string"),
        ("int", "= s", "int"),
        ("real", "= s", "real"),
        ("shortreal", "= s", "shortreal"),
        ("realtime", "= s", "realtime"),
        ("chandle", "= 5", "chandle"),
    ] {
        let scope = scope_of_sv(&format!(
            "{enums} function automatic int f(input logic [31:0] i); string s = \"12\"; \
             {ty} a[1]; a[i] {assignment}; return 42; endfunction"
        ));
        for index in ["0", "1", "'x", "'z"] {
            let mut diagnostics = Diagnostics::new();
            let value = eval_sv_diags(&scope, &format!("f({index})"), &mut diagnostics);
            assert_eq!(value, None, "a[{index}] {assignment}");
            let [error] = diagnostics.errors() else {
                panic!("a[{index}] {assignment}: {:?}", diagnostics.all());
            };
            assert!(
                error
                    .message
                    .contains(&format!("the target has type `{expected_type}`")),
                "a[{index}] {assignment}: {error:?}"
            );
        }
    }

    let scope = scope_of_sv(&format!(
        "{enums} function automatic int valid(input int i); \
         color_t colors[1]; string names[1]; \
         colors[i] = BLUE; names[i] = \"blue\"; \
         return (colors[0] == BLUE) + (names[0] == \"blue\"); endfunction \
         function automatic int explicit_cast(); color_t a[1]; \
         a[0] = color_t'(7); return a[0]; endfunction"
    ));
    assert_eq!(eval_sv(&scope, "valid(0)").to_i128(), Some(2));
    assert_eq!(eval_sv(&scope, "valid(1)").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "explicit_cast()").to_i128(), Some(7));

    let scope = scope_of_sv(
        r#"function automatic int strings(input logic [31:0] i);
             string s = "12";
             string names[1];
             int literal[1], casted[1];
             names[i] = s;
             literal[i] = "12";
             casted[i] = int'(s);
             return (names[0] == s) + (literal[0] == 'h3132) + (casted[0] == 'h3132);
           endfunction"#,
    );
    for (index, expected) in [("0", 3), ("1", 0), ("'x", 0), ("'z", 0)] {
        assert_eq!(
            eval_sv(&scope, &format!("strings({index})")).to_i128(),
            Some(expected)
        );
    }
}

/// A write to a struct member of a constant function checks assignment
/// compatibility in the member's declared type before conversion: an enum
/// member takes its own type or an explicit cast, a string member rejects a
/// real, an integral or real member rejects a declared `string`, and a
/// member reached through an index that names no element is checked the
/// same way. A string member is counted in the size of the struct it is
/// written to (IEEE 1800-2017 §6.16, §6.19.3, §10.8).
#[test]
fn struct_member_writes_check_assignment_compatibility() {
    let enums = "typedef enum { RED, BLUE } color_t; typedef enum { OTHER = 4 } other_t;";
    let color = "enum int { RED, BLUE }";
    for (member, assignment, expected_type) in [
        ("color_t c", "= 7", color),
        ("color_t c", "= OTHER", color),
        ("color_t c", "+= 1", color),
        ("color_t c", "++", color),
        ("string name", "= 2.5", "string"),
        ("int n", "= text", "int"),
        ("real r", "= text", "real"),
        ("shortreal r", "= text", "shortreal"),
    ] {
        let name = member.split_whitespace().last().unwrap();
        let scope = scope_of_sv(&format!(
            "{enums} typedef struct {{ {member}; }} m_t; \
             function automatic int direct(); string text = \"12\"; m_t m; m.{name} {assignment}; return 42; endfunction \
             function automatic int indexed(input logic [31:0] i); string text = \"12\"; m_t a[1]; \
             a[i].{name} {assignment}; return 42; endfunction"
        ));
        let mut diagnostics = Diagnostics::new();
        assert_eq!(eval_sv_diags(&scope, "direct()", &mut diagnostics), None);
        let [error] = diagnostics.errors() else {
            panic!("m.{name} {assignment}: {:?}", diagnostics.all());
        };
        assert!(
            error
                .message
                .contains(&format!("the target has type `{expected_type}`")),
            "m.{name} {assignment}: {error:?}"
        );
        for index in ["0", "1", "'x", "'z"] {
            let mut diagnostics = Diagnostics::new();
            let value = eval_sv_diags(&scope, &format!("indexed({index})"), &mut diagnostics);
            assert_eq!(value, None, "a[i].{name} {assignment}");
            let [error] = diagnostics.errors() else {
                panic!(
                    "a[i].{name} {assignment} at {index}: {:?}",
                    diagnostics.all()
                );
            };
            assert!(
                error
                    .message
                    .contains(&format!("the target has type `{expected_type}`")),
                "a[i].{name} {assignment} at {index}: {error:?}"
            );
        }
    }

    let scope = scope_of_sv(&format!(
        "{enums} typedef struct {{ color_t c; string name; }} m_t; \
         function automatic int valid(input int i); m_t m; m_t a[1]; \
         a[i] = m; m.c = BLUE; m.name = \"blue\"; \
         return (m.c == BLUE) + (m.name == \"blue\"); endfunction \
         function automatic int explicit_cast(); m_t m; m.c = color_t'(7); return int'(m.c); endfunction"
    ));
    assert_eq!(eval_sv(&scope, "valid(0)").to_i128(), Some(2));
    assert_eq!(eval_sv(&scope, "valid(1)").to_i128(), Some(2));
    assert_eq!(eval_sv(&scope, "explicit_cast()").to_i128(), Some(7));

    // Two 64 KiB strings exactly fill the struct. Replacing one member.
    let half = "x".repeat(64 * 1024);
    let scope = scope_of_sv(&format!(
        r#"localparam string S = "{half}", T = "{half}x";
           typedef struct {{ string a; string b; }} pair_str_t;
           function automatic int f(input string s);
             pair_str_t p = '{{S, S}};
             p.b = s;
             return p.a == S;
           endfunction"#
    ));
    for call in ["f(S)", r#"f("ok")"#] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(1), "{call}");
    }
    let mut diagnostics = Diagnostics::new();
    assert_eq!(eval_sv_diags(&scope, "f(T)", &mut diagnostics), None);
    assert_eq!(
        diagnostics.messages(),
        ["the constant would be 1048584 bits wide: the widest a value may be is 1048576"]
    );
}

#[test]
fn array_increments_check_the_selected_type_for_missing_elements() {
    for (operator, arithmetic, result) in [("++", "+", 43), ("--", "-", 41)] {
        for statement in [
            format!("a[i]{operator};"),
            format!("for (step = 0; step < 1; a[i]{operator}) step++;"),
        ] {
            let scope = scope_of_sv(&format!(
                "typedef struct {{ int n; }} rec_t; \
                 function automatic int nonnumeric(input logic [31:0] i); \
                 rec_t a[2]; int step; {statement} return 42; endfunction \
                 function automatic int numeric(input logic [31:0] i); \
                 int a[2]; int step; {statement} return 42 + a[0] + a[1]; endfunction",
            ));
            for index in ["0", "2", "'x", "'z"] {
                let mut diagnostics = Diagnostics::new();
                let call = format!("nonnumeric({index})");
                let value = eval_sv_diags(&scope, &call, &mut diagnostics);
                assert_eq!(value, None, "{statement} in {call}");
                let [error] = diagnostics.errors() else {
                    panic!("{statement} in {call}: {:?}", diagnostics.all());
                };
                assert!(
                    error
                        .message
                        .contains(&format!("`{arithmetic}` needs integral or real operands")),
                    "{statement} in {call}: {error:?}"
                );

                let call = format!("numeric({index})");
                let expected = if index == "0" { result } else { 42 };
                let mut diagnostics = Diagnostics::new();
                assert_eq!(
                    eval_sv_diags(&scope, &call, &mut diagnostics)
                        .and_then(|value| value.to_i128()),
                    Some(expected),
                    "{statement} in {call}"
                );
                assert!(diagnostics.messages().is_empty(), "{statement} in {call}");
            }
        }
    }
}

#[test]
fn constant_array_writes_diagnose_values_above_the_allocation_limit() {
    for (target, value, expected) in [("a[0]", "5", 5), ("a[0][0]", "1'b1", 1)] {
        let scope = scope_of_sv(&format!(
            "function automatic int f(); int a[32768]; \
             {target} = {value}; return a[0]; endfunction localparam int P = f();",
        ));
        assert_eq!(eval_sv(&scope, "P").to_i128(), Some(expected));

        let parse = Language::SystemVerilog.parse(&format!(
            "module m; function automatic int f(); int a[32769]; \
             {target} = {value}; return a[0]; endfunction localparam int P = f(); endmodule"
        ));
        assert!(parse.is_ok(), "{}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(scope.get("P").and_then(Binding::value).is_none());
        let [error] = diagnostics.errors() else {
            panic!("{target}: {:?}", diagnostics.all());
        };
        assert_eq!(
            error.message,
            "the array `a` needs 1048608 bits, exceeding the constant value limit of 1048576 bits"
        );
        let (start, end) = error.range.as_usize();
        assert_eq!(&parse.source()[start..end], target);
    }

    // The same bound holds for a struct, written through its member.
    let scope = scope_of_sv(
        "typedef struct { int m[32768]; } big_t; function automatic int f(); big_t b; \
         b.m[0] = 5; return b.m[0]; endfunction localparam int P = f();",
    );
    assert_eq!(eval_sv(&scope, "P").to_i128(), Some(5));
    let parse = Language::SystemVerilog.parse(
        "module m; typedef struct { int m[32769]; } big_t; function automatic int f(); big_t b; \
         b.m[0] = 5; return b.m[0]; endfunction localparam int P = f(); endmodule",
    );
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(scope.get("P").and_then(Binding::value).is_none());
    let [error] = diagnostics.errors() else {
        panic!("{:?}", diagnostics.all());
    };
    assert_eq!(
        error.message,
        "the struct `b` needs 1048608 bits, exceeding the constant value limit of 1048576 bits"
    );
    let (start, end) = error.range.as_usize();
    assert_eq!(&parse.source()[start..end], "b.m[0]");
}

#[test]
fn replacing_an_array_element_counts_the_strings_in_the_result() {
    // Two 64 KiB strings exactly fill the aggregate. Replace one string,
    // either directly or as part of a row or struct.
    let half = "x".repeat(64 * 1024);
    for (declaration, target, replacement, read) in [
        ("string a[2] = '{S, S}", "a[1]", "s", "a[1]"),
        ("string a[2][1] = '{'{S}, '{S}}", "a[1][0]", "s", "a[1][0]"),
        ("string a[2][1] = '{'{S}, '{S}}", "a[1]", "'{s}", "a[1][0]"),
        ("row_t a[2] = '{'{S}, '{S}}", "a[1]", "'{s}", "a[1].text"),
    ] {
        let scope = scope_of_sv(&format!(
            r#"localparam string S = "{half}", T = "{half}x";
               typedef struct {{ string text; }} row_t;
               function automatic int f(input string s);
                 {declaration};
                 {target} = {replacement};
                 return {read} == s;
               endfunction"#
        ));
        for call in ["f(S)", r#"f("ok")"#] {
            assert_eq!(
                eval_sv(&scope, call).to_i128(),
                Some(1),
                "{declaration}: {call}"
            );
        }
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, "f(T)", &mut diagnostics),
            None,
            "{declaration}"
        );
        assert_eq!(
            diagnostics.messages(),
            ["the constant would be 1048584 bits wide: the widest a value may be is 1048576"],
            "{declaration}"
        );
    }

    // Shrinking one element leaves room for the other to grow. A whole
    // array assignment in between can take that room back.
    let scope = scope_of_sv(&format!(
        r#"localparam string S = "{half}", T = "{half}x";
           function automatic int grow_after_shrink(input bit reset_array);
             string a[2] = '{{S, S}};
             a[0] = "";
             if (reset_array) a = '{{S, S}};
             a[1] = T;
             return a[1] == T;
           endfunction"#
    ));
    assert_eq!(eval_sv(&scope, "grow_after_shrink(0)").to_i128(), Some(1));
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        eval_sv_diags(&scope, "grow_after_shrink(1)", &mut diagnostics),
        None
    );
    assert_eq!(
        diagnostics.messages(),
        ["the constant would be 1048584 bits wide: the widest a value may be is 1048576"]
    );
}

#[test]
fn inherited_port_types_use_each_declarators_dimensions() {
    let scope = scope_of_sv(
        "localparam int A[2] = '{1, 2}; \
         function automatic int f(input int i, b[2], c); return b[i] + c; endfunction \
         function automatic int g(input int a[2], b[1], c); return a[c] + b[0]; endfunction \
         localparam int B[1] = '{5}; int V[2]; int i;",
    );
    assert_eq!(eval_sv(&scope, "f(1,A,0)").to_i128(), Some(2));
    assert_eq!(eval_sv(&scope, "g(A,B,1)").to_i128(), Some(7));
    assert_eq!(typed_sv(&scope, "f(i,V,i)"), DataType::int());
}

/// An index outside the declared range of an array constant, or one with
/// an `x` or a `z`, reads the default value of the element type: `x` in a
/// four-state type, `0` in a two-state one, 0.0 in a real, the empty
/// string (IEEE 1800-2017 §11.5.1, Table 6-7). An index that is not a
/// constant types the element and gives no value.
#[test]
fn an_index_outside_an_array_constant_reads_the_default_value() {
    let scope = scope_of_sv(
        "localparam integer G[2] = '{1, 2}; localparam int I[2] = '{1, 2}; localparam real R[1] = '{1.0}; \
         localparam string S[1] = '{\"a\"}; localparam logic [3:0] L[2] = '{4'h1, 4'h2}; \
         localparam bit [3:0] K[2] = '{4'h1, 4'h2}; localparam logic [3:0] U[0:1] = '{4'h1, 4'h2}; \
         localparam int X = I[7] + 1; localparam integer GX = G[7] + 1; int i;",
    );
    let unknown = format!("32'b{}", "x".repeat(32));
    for expression in ["G[7]", "G[-1]", "G[1'bx]", "G[1'bz]"] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            unknown,
            "{expression}"
        );
    }
    for expression in [
        "L[2]",
        "U[-1]",
        "U[1'bx]",
        "U[160'd1 << 140]",
        "U[-(160'sd1 << 140)]",
        "U[160'hx000000000000000000000000000000000000001]",
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            "4'bxxxx",
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "U[160'd1]").to_u128(), Some(2));
    let negative = scope_of_sv("localparam int A[-1:0] = '{5, 6};");
    assert_eq!(eval_sv(&negative, "A[-160'sd1]").to_i128(), Some(5));
    assert_eq!(
        eval_sv(
            &negative,
            "A[160'hffffffffffffffffffffffffffffffffffffffff]"
        )
        .to_i128(),
        Some(0)
    );
    assert_eq!(eval_sv(&scope, "I[2]").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "I[-3]").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "I[1'bx]").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "K[9]").to_string(), "4'b0000");
    assert_eq!(eval_sv(&scope, "R[5]").as_real(), Some(0.0));
    assert_eq!(eval_sv(&scope, "S[5]").as_str(), Some(""));
    assert_eq!(eval_sv(&scope, "X").to_i128(), Some(1));
    assert!(eval_sv(&scope, "GX").is_unknown());
    assert_eq!(typed_sv(&scope, "I[i]"), DataType::int());
    assert_eq!(typed_sv(&scope, "G[1'bx]"), DataType::integer());
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "I[i]", &mut diagnostics).is_none());
    assert!(
        diagnostics.messages()[0].contains("`i` is a variable"),
        "{:?}",
        diagnostics.messages()
    );
}

/// A positional assignment pattern shall have one value per element or
/// member, and each value shall take its declared type: a pattern with
/// another count is an error at the pattern, and so is a value of another
/// kind (IEEE 1800-2017 §10.9, §10.8), as is a whole array assigned to an
/// array of another shape (§6.22).
#[test]
fn assignment_pattern_arity_and_element_types_are_diagnosed_at_the_pattern() {
    for (declarations, reported, message) in [
        (
            "localparam int A[2] = '{1, 2, 3};",
            "'{1, 2, 3}",
            "the assignment pattern has 3 values, and `int $ [0:1]` has 2 elements",
        ),
        (
            "localparam int A[3] = '{1, 2};",
            "'{1, 2}",
            "the assignment pattern has 2 values, and `int $ [0:2]` has 3 elements",
        ),
        (
            "localparam int A[1] = '{1, 2};",
            "'{1, 2}",
            "the assignment pattern has 2 values, and `int $ [0:0]` has 1 element",
        ),
        (
            "typedef struct { int a; byte b; } s_t; localparam s_t S = '{1};",
            "'{1}",
            "the assignment pattern has 1 value, and `struct { int a, byte b }` has 2 members",
        ),
        (
            "typedef struct { int a; byte b; } s_t; localparam s_t S = '{1, 2, 3};",
            "'{1, 2, 3}",
            "the assignment pattern has 3 values, and `struct { int a, byte b }` has 2 members",
        ),
        (
            "localparam int A[64'd4294967296:0] = '{1};",
            "'{1}",
            "has 4294967297 elements",
        ),
        (
            "localparam int A[2] = '{1,2}; localparam real P = A;",
            "A",
            "the target has type `real`",
        ),
        (
            "localparam int A[2] = '{1,2}; localparam byte B[2] = A;",
            "A",
            "the target has type `byte $ [0:1]`",
        ),
        (
            "localparam int A[2] = '{1,2}; function automatic real f(input real x); return x; endfunction localparam real P = f(A);",
            "A",
            "the port has type `real`",
        ),
        (
            "int A[1]; function automatic int f(input int b[2]); return b[0]; endfunction int v = f(A);",
            "A",
            "the port has type `int $ [0:1]`",
        ),
        (
            "localparam int A[2] = 5;",
            "5",
            "`5` is a value of type `logic signed [31:0]`, and the target has type `int $ [0:1]`",
        ),
        (
            "typedef struct { int a; byte b; } s_t; localparam s_t S = 5;",
            "5",
            "`5` is a value of type `logic signed [31:0]`, and the target has type `struct { int a, byte b }`",
        ),
        (
            "localparam int A[3] = '{1, 2, 3}; localparam int B[2] = A;",
            "A",
            "`A` is a value of type `int $ [0:2]`, and the target has type `int $ [0:1]`",
        ),
        (
            "localparam int Z[2] = '{1, 2}; localparam int A[2] = '{1, Z};",
            "Z",
            "`Z` is a value of type `int $ [0:1]`, and this element of the assignment pattern has type `int`",
        ),
        (
            "typedef struct { int a; int b[2]; } s_t; localparam s_t S = '{1, 2};",
            "2",
            "`2` is a value of type `logic signed [31:0]`, and this element of the assignment pattern has type `int $ [0:1]`",
        ),
        (
            "localparam int A[2][2] = '{1, 2};",
            "1",
            "`1` is a value of type `logic signed [31:0]`, and this element of the assignment pattern has type `int $ [0:1]`",
        ),
        (
            "localparam string S[1] = '{\"a\", \"b\"};",
            "'{\"a\", \"b\"}",
            "the assignment pattern has 2 values, and `string $ [0:0]` has 1 element",
        ),
    ] {
        let source = format!("module m;\n{declarations}\nendmodule\n");
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let errors = diagnostics.errors();
        assert_eq!(errors.len(), 1, "{declarations}: {:?}", diagnostics.messages());
        assert!(
            errors[0].message.contains(message),
            "{declarations}: {}",
            errors[0].message
        );
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        // The error is at the pattern, or at the value that cannot take
        // its type.
        assert_eq!(
            &source[errors[0].range.start.as_usize()..errors[0].range.end.as_usize()],
            reported,
            "{declarations}: {}",
            errors[0].message
        );
    }
    // In the body of a constant function the same rules hold, and the call
    // that runs it gives no value.
    let parse = iapyx_syntax::Language::SystemVerilog.parse(
        "module m;\nfunction automatic int f(); int L[2] = '{1}; return L[0]; endfunction\nlocalparam P = f();\nendmodule\n",
    );
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(scope.get("P").is_none());
    assert!(
        diagnostics.errors().iter().any(|error| error
            .message
            .contains("has 1 value, and `int $ [0:1]` has 2 elements")),
        "{:?}",
        diagnostics.messages()
    );
    assert_eq!(
        diagnostics.errors().len(),
        1,
        "{:?}",
        diagnostics.messages()
    );
}

/// A keyed assignment pattern gives a constant of a fixed-size unpacked
/// array each `index: value` entry to the element its index names in the
/// declared range, whichever way the range runs and in whatever order the
/// entries are written, and a `default: value` entry to every element no
/// entry names (IEEE 1800-2017 §10.9). Each value takes the declared
/// element type, as an assignment converts it (§10.8).
#[test]
fn keyed_assignment_patterns_of_array_constants() {
    let scope = scope_of_sv(
        "localparam N = 1; \
         localparam int O[4:7] = '{6: 60, default: 7}; \
         localparam int P[7:4] = '{5: 50, 4: 40, default: 7}; \
         localparam int E[4] = '{3: 30, 0: 10, 2: 20, 1: 11, default: 99}; \
         localparam int K[2] = '{int'(1): 9, default: 0}; \
         localparam int D[2] = '{default: 5}; \
         localparam int X[3] = '{N + 1: 9, N: 8, 0: 7}; \
         localparam int M[-2:-1] = '{-1: 50, default: 7}; \
         localparam byte B[4] = '{1: 300, default: -1}; \
         localparam logic [3:0] L[2] = '{1: 'z, default: '1}; \
         localparam string S[2] = '{1: \"b\", default: \"a\"}; \
         localparam real R[2] = '{default: 1.5}; \
         localparam int A[2] = '{1, 2}; localparam int C[2][2] = '{0: A, 1: A}; \
         localparam int F = O[6] * 10 + P[5];",
    );
    assert_eq!(
        typed_sv(&scope, "O"),
        scope.get("O").unwrap().ty().unwrap().clone()
    );
    for (expression, expected) in [
        ("O[4]", 7),
        ("O[5]", 7),
        ("O[6]", 60),
        ("O[7]", 7),
        ("P[7]", 7),
        ("P[6]", 7),
        ("P[5]", 50),
        ("P[4]", 40),
        ("E[0]", 10),
        ("E[1]", 11),
        ("E[2]", 20),
        ("E[3]", 30),
        ("K[1]", 9),
        ("K[0]", 0),
        ("D[0]", 5),
        ("D[1]", 5),
        ("X[0]", 7),
        ("X[1]", 8),
        ("X[2]", 9),
        ("M[-2]", 7),
        ("M[-1]", 50),
        ("B[0]", -1),
        ("B[1]", 44),
        ("B[2]", -1),
        ("B[3]", -1),
        ("C[0][0]", 1),
        ("C[0][1]", 2),
        ("C[1][0]", 1),
        ("C[1][1]", 2),
        ("F", 650),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    for (expression, expected) in [
        ("L[0]", "4'b1111"),
        ("L[1]", "4'bzzzz"),
        ("B[1]", "8'b00101100"),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "S[0]").as_str(), Some("a"));
    assert_eq!(eval_sv(&scope, "S[1]").as_str(), Some("b"));
    assert_eq!(eval_sv(&scope, "R[0]"), Value::real(1.5));
    assert_eq!(eval_sv(&scope, "R[1]"), Value::real(1.5));
    // The elements stand in the order of the range from its left bound,
    // as a positional pattern places them.
    assert_eq!(
        eval_sv(&scope, "O").to_string(),
        format!(
            "'{{{}, {}, {}, {}}}",
            Value::int(7, 32, Sign::Signed),
            Value::int(7, 32, Sign::Signed),
            Value::int(60, 32, Sign::Signed),
            Value::int(7, 32, Sign::Signed)
        )
    );
    assert_eq!(
        eval_sv(&scope, "D"),
        Value::Array(vec![Value::int(5, 32, Sign::Signed); 2])
    );
    assert_eq!(eval_sv(&scope, "$size(O)").to_i128(), Some(4));
    assert_eq!(eval_sv(&scope, "$left(P)").to_i128(), Some(7));
    // An index outside the declared range still reads the default of the
    // element type (§11.5.1).
    assert_eq!(eval_sv(&scope, "O[8]").to_i128(), Some(0));
    assert_eq!(typed_sv(&scope, "O[6]"), DataType::int());
    assert_eq!(
        typed_sv(&scope, "L[1]"),
        DataType::vector(4, Sign::Unsigned)
    );
}

/// A constant function gives a local array the same initializer semantics:
/// a keyed pattern in the initializer of a declaration and in an assignment
/// of the whole array. A constant selects the element, and an argument
/// can supply its value (IEEE 1800-2017 §10.9, §13.4).
#[test]
fn a_constant_function_initializes_a_local_array_with_a_keyed_pattern() {
    let scope = scope_of_sv(
        "localparam N = 1, P = 0; \
         function automatic int init(input int i); int L[3] = '{0: 5, default: 1}; return L[i]; endfunction \
         function automatic int whole(); int L[3]; L = '{2: 7, 1: 6, default: 1}; \
         return L[0] + 10 * L[1] + 100 * L[2]; endfunction \
         function automatic int width_key(input byte n); int L[8:8] = '{$bits(n): n}; return L[8]; endfunction \
         function automatic int step(input int x); return x + 1; endfunction \
         function automatic int by_argument(input int n, input int i); \
         int L[4] = '{N: n, step(N): n + 1, default: 0}; return L[i]; endfunction \
         function automatic int shadowed_key(input int n); \
         localparam int P = 1; int L[2] = '{P: n, default: 0}; return L[1]; endfunction \
         function automatic int block_key(input int n); \
         int L[2]; begin localparam int P = 0, N = P; L = '{N: n, default: 0}; end \
         return L[0] * 10 + N; endfunction \
         function automatic int bounds(input int i); int L[3:2] = '{2: 5, default: 7}; return L[i]; endfunction \
         function automatic int outer(); int L[2] = '{N: 9, default: N}; return 10 * L[0] + L[1]; endfunction \
         function automatic int conv(); byte L[2] = '{0: 300, default: -1}; return L[1] * 10 + L[0]; endfunction",
    );
    for (call, expected) in [
        ("init(0)", 5),
        ("init(1)", 1),
        ("init(2)", 1),
        ("init(7)", 0),
        ("whole()", 761),
        ("width_key(7)", 7),
        ("by_argument(5, 1)", 5),
        ("by_argument(5, 2)", 6),
        ("by_argument(5, 0)", 0),
        ("shadowed_key(7)", 7),
        ("block_key(7)", 71),
        ("bounds(3)", 7),
        ("bounds(2)", 5),
        ("outer()", 19),
        ("conv()", 34),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
        assert_eq!(typed_sv(&scope, call), DataType::int(), "{call}");
    }
}

#[test]
fn array_bounds_and_initializer_keys_bind_before_a_later_local_parameter() {
    let scope = scope_of_sv(
        "localparam int P = 0;
         function automatic int f();
           int A[P:P] = '{P: 7};
           localparam int P = 1;
           return A[$left(A)];
         endfunction
         localparam int X = f();",
    );
    assert_eq!(eval_sv(&scope, "X").to_i128(), Some(7));
}

#[test]
fn a_later_local_parameter_cannot_redirect_an_earlier_initializer_key() {
    let scope = scope_of_sv(
        "localparam int P = 0;
         function automatic int f();
           localparam int K = P;
           int A[2] = '{P: 7, default: 0};
           localparam int P = 1;
           return A[K];
         endfunction
         localparam int X = f();",
    );
    assert_eq!(eval_sv(&scope, "X").to_i128(), Some(7));
}

#[test]
fn keyed_assignment_pattern_evaluates_a_default_only_if_needed() {
    let scope = scope_of_sv(
        "function automatic int countdown(input int n); \
         if (n == 0) return 0; return countdown(n - 1); endfunction \
         localparam int A[1] = '{default: countdown(70), 0: 9}; \
         localparam int B[2] = '{0: 9, default: countdown(3)};",
    );
    assert_eq!(eval_sv(&scope, "A[0]").to_i128(), Some(9));
    assert_eq!(eval_sv(&scope, "B[1]").to_i128(), Some(0));
}

#[test]
fn keyed_assignment_pattern_charges_for_expanded_strings() {
    let bytes = "x".repeat(2048);
    let scope = scope_of_sv(&format!(
        "localparam string S = \"{bytes}\"; \
         localparam string A[64] = '{{default: S}};"
    ));
    assert_eq!(eval_sv(&scope, "A[63]").as_str(), Some(bytes.as_str()));

    for (declarations, bits) in [
        ("localparam string A[65] = '{default: S};", 1_064_960),
        (
            "localparam string A[64] = '{0: Longer, default: S};",
            1_048_584,
        ),
        (
            "localparam string Seed[1] = '{S}; \
             localparam string A[65][1] = '{default: Seed};",
            1_064_960,
        ),
    ] {
        let source = format!(
            "module m; localparam string S = \"{bytes}\", Longer = \"{bytes}x\"; {declarations} endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let errors = diagnostics.errors();
        assert_eq!(
            errors.len(),
            1,
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert!(
            errors[0]
                .message
                .contains(&format!("the constant would be {bits} bits wide")),
            "{declarations}: {}",
            errors[0].message
        );
        assert!(scope.get("A").is_none());
    }
}

/// A keyed assignment pattern shall name each element of the array once,
/// with a constant, known index inside the declared range, and shall give
/// every other element a `default` (IEEE 1800-2017 §10.9). An entry that
/// breaks the rule is an error at the entry, at its index; elements that
/// no entry and no `default` give a value are an error at the pattern.
#[test]
fn keyed_assignment_pattern_errors_point_at_the_entry_or_the_pattern() {
    for (declarations, reported, message) in [
        (
            "localparam string A[1] = '{0: \"a\", default: 1.5};",
            "1.5",
            "this element of the assignment pattern has type `string`",
        ),
        (
            "localparam Z = 0; localparam int A[2] = '{0: 1, 1: 2, Z: 3};",
            "Z",
            "two entries of the assignment pattern give a value to element `0` of `int $ [0:1]`",
        ),
        (
            "localparam int A[2] = '{0: 1, 2 - 2: 2, default: 0};",
            "2 - 2",
            "two entries of the assignment pattern give a value to element `0`",
        ),
        (
            "localparam int A[4:7] = '{5: 1, 5 + 1: 2, 5: 3};",
            "5",
            "two entries of the assignment pattern give a value to element `5` of `int $ [4:7]`",
        ),
        (
            "localparam int A[2] = '{2: 1, default: 0};",
            "2",
            "the index `2` is outside `[0:1]`, the declared range of `int $ [0:1]`",
        ),
        (
            "localparam int A[2] = '{-1: 1, default: 0};",
            "-1",
            "the index `-1` is outside `[0:1]`",
        ),
        (
            "localparam int A[4:7] = '{8: 1, default: 0};",
            "8",
            "the index `8` is outside `[4:7]`",
        ),
        (
            "localparam int A[4:7] = '{3: 1, default: 0};",
            "3",
            "the index `3` is outside `[4:7]`",
        ),
        (
            "localparam int A[2] = '{64'd4294967296: 1, default: 0};",
            "64'd4294967296",
            "is outside `[0:1]`",
        ),
        (
            "localparam int A[2] = '{160'd1 << 140: 1, default: 0};",
            "160'd1 << 140",
            "too large for an index",
        ),
        (
            "int i; localparam int A[2] = '{i: 1, default: 0};",
            "i",
            "`i` is a variable",
        ),
        (
            "int i; int V[2] = '{i: 1, default: 0};",
            "i",
            "`i` is a variable",
        ),
        (
            "localparam int A[2] = '{missing: 1, default: 0};",
            "missing",
            "`missing` is not a name this scope knows",
        ),
        (
            "localparam int A[2] = '{2.0: 1, default: 0};",
            "2.0",
            "`real` is not an integer",
        ),
        (
            "localparam int A[2] = '{1'bx: 1, default: 0};",
            "1'bx",
            "the index `1'bx` of an entry of an assignment pattern has an `x` or a `z`",
        ),
        (
            "localparam int A[2] = '{1'bz: 1, default: 0};",
            "1'bz",
            "has an `x` or a `z`",
        ),
        (
            "localparam int A[2] = '{default: 1, 0: 2, default: 3};",
            "default: 3",
            "the assignment pattern has a `default` entry already",
        ),
        (
            "localparam int A[4] = '{0: 1, 2: 3};",
            "'{0: 1, 2: 3}",
            "the assignment pattern gives no value to elements `1` and `3` of `int $ [0:3]` and has no `default`",
        ),
        (
            "localparam int A[4] = '{0: 1, 1: 2, 2: 3};",
            "'{0: 1, 1: 2, 2: 3}",
            "gives no value to element `3` of `int $ [0:3]` and has no `default`",
        ),
        (
            "localparam int A[4:7] = '{4: 1, 6: 3};",
            "'{4: 1, 6: 3}",
            "gives no value to elements `5` and `7` of `int $ [4:7]`",
        ),
        (
            "localparam int A[7:4] = '{5: 1};",
            "'{5: 1}",
            "gives no value to elements `7`, `6` and `4` of `int $ [7:4]`",
        ),
        (
            "localparam int A[64] = '{0: 1};",
            "'{0: 1}",
            "gives no value to 63 elements of `int $ [0:63]`, the first `1`, and has no `default`",
        ),
        (
            "localparam int Z[2] = '{1, 2}; localparam int A[2] = '{0: Z, default: 0};",
            "Z",
            "`Z` is a value of type `int $ [0:1]`, and this element of the assignment pattern has type `int`",
        ),
        (
            "localparam int Z[2] = '{1, 2}; localparam int A[2] = '{0: 1, default: Z};",
            "Z",
            "this element of the assignment pattern has type `int`",
        ),
        (
            "localparam string S[1] = '{0: 2.5};",
            "2.5",
            "this element of the assignment pattern has type `string`",
        ),
        (
            "typedef enum logic [1:0] { RED, BLUE } color_t; localparam color_t A[2] = '{default: 2'd3};",
            "2'd3",
            "this element of the assignment pattern has type",
        ),
    ] {
        let source = format!("module m;\n{declarations}\nendmodule\n");
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let errors = diagnostics.errors();
        assert_eq!(
            errors.len(),
            1,
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert!(
            errors[0].message.contains(message),
            "{declarations}: {}",
            errors[0].message
        );
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert_eq!(
            &source[errors[0].range.start.as_usize()..errors[0].range.end.as_usize()],
            reported,
            "{declarations}: {}",
            errors[0].message
        );
    }
    // In the body of a constant function the same rules hold, and the
    // call that runs it gives no value.
    for (function, message) in [
        (
            "function automatic int f(); int L[2] = '{0: 1}; return L[1]; endfunction",
            "gives no value to element `1` of `int $ [0:1]` and has no `default`",
        ),
        (
            "function automatic int f(); int L[2]; L = '{0: 1, 0: 2}; return L[0]; endfunction",
            "two entries of the assignment pattern give a value to element `0`",
        ),
        (
            "function automatic int f(); int L[2] = '{2: 1, default: 0}; return L[0]; endfunction",
            "the index `2` is outside `[0:1]`",
        ),
    ] {
        let source = format!("module m;\n{function};\nlocalparam P = f();\nendmodule\n");
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{function}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(scope.get("P").is_none(), "{function}");
        assert_eq!(
            diagnostics.errors().len(),
            1,
            "{function}: {:?}",
            diagnostics.messages()
        );
        assert!(
            diagnostics.errors()[0].message.contains(message),
            "{function}: {}",
            diagnostics.errors()[0].message
        );
        assert!(diagnostics.unsupported_constructs().is_empty());
    }
}

/// A formal or a local keeps its variable binding in a pattern key, even
/// when the call supplies a known value and a parameter has the same name.
#[test]
fn keyed_assignment_patterns_require_constant_indices_inside_functions() {
    for key in ["n", "n + 1", "k", "step(n)"] {
        let scope = scope_of_sv(&format!(
            "localparam int n = 0, k = 1;
             function automatic int step(input int x); return x + 1; endfunction
             function automatic int f(input int n); int k = 0;
             int L[3] = '{{{key}: n, default: 0}}; return L[1]; endfunction"
        ));
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, "f(1)", &mut diagnostics).is_none(),
            "{key}"
        );
        let errors = diagnostics.errors();
        assert_eq!(errors.len(), 1, "{key}: {:?}", diagnostics.messages());
        assert!(
            errors[0].message.contains("is a variable"),
            "{key}: {}",
            errors[0].message
        );
    }
    for (body, message) in [
        (
            "localparam int P = n; int L[2] = '{P: n, default: 0}; return L[1];",
            "is a variable",
        ),
        (
            "localparam int P = 1; P = n; return P;",
            "a constant function shall only assign its own variables",
        ),
    ] {
        let scope = scope_of_sv(&format!(
            "function automatic int f(input int n); {body} endfunction"
        ));
        let mut diagnostics = Diagnostics::new();
        assert!(eval_sv_diags(&scope, "f(1)", &mut diagnostics).is_none());
        let errors = diagnostics.errors();
        assert_eq!(errors.len(), 1, "{body}: {:?}", diagnostics.messages());
        assert!(
            errors[0].message.contains(message),
            "{body}: {}",
            errors[0].message
        );
    }
}

/// A keyed assignment pattern gives a constant of an unpacked struct type
/// the value of each `member: value` entry to the member its key names,
/// whatever the order of the entries, and the value of a `default` entry to
/// every other member. Each value takes its member's declared type, so one
/// `default` gives every member a value of its own type, and a `default` no
/// member needs is not read. A key is the name of a member, whatever else
/// the name is in the scope (IEEE 1800-2017 §10.9, §10.8).
#[test]
fn keyed_assignment_patterns_of_struct_constants() {
    let scope = scope_of_sv(
        "typedef struct { int a; byte b; logic [7:0] c; } s_t; \
         localparam s_t S = '{c: 8'h12, a: 5, default: 7}; \
         localparam s_t T = '{default: 2}; \
         localparam s_t U = '{b: 300, default: -1}; \
         localparam s_t V = '{a: 1, b: 2, c: 3}; \
         localparam s_t W = '{a: 1, b: 2, c: 3, default: 4}; \
         typedef struct { real r; string s; logic [3:0] v; } t_t; \
         localparam t_t X = '{s: \"x\", default: 1.5}; \
         typedef struct { logic [3:0] a; logic [7:0] b; } q_t; \
         localparam q_t Z = '{default: '1}; \
         typedef struct { logic [3:0] a; } r_t; localparam r_t R = '{default: 'x}; \
         localparam int a = 55; \
         localparam s_t N = '{a: 1, default: 0}; \
         localparam s_t CS = S; localparam int F = S.a * 100 + S.b * 10 + S.c; \
         localparam int G = T.a * 100 + T.b * 10 + T.c; localparam int H = U.b * 10 + U.c; \
         localparam int SUM = S.b + S.c; localparam int W3 = W.a * 100 + W.b * 10 + W.c;",
    );
    assert_eq!(
        typed_sv(&scope, "S"),
        scope.get("S").unwrap().ty().unwrap().clone()
    );
    assert_eq!(typed_sv(&scope, "S.a"), DataType::int());
    assert_eq!(
        typed_sv(&scope, "S.b"),
        vector(ElementType::Byte, Sign::Signed, &[])
    );
    assert_eq!(typed_sv(&scope, "S.c"), DataType::vector(8, Sign::Unsigned));
    assert_eq!(typed_sv(&scope, "X.r"), DataType::real());
    assert_eq!(typed_sv(&scope, "X.s"), DataType::String);
    for (expression, expected) in [
        ("S.a", 5),
        ("S.b", 7),
        ("S.c", 18),
        ("F", 588),
        ("T.a", 2),
        ("T.b", 2),
        ("T.c", 2),
        ("G", 222),
        ("U.a", -1),
        ("U.b", 44),
        ("U.c", 255),
        ("H", 695),
        ("V.a", 1),
        ("V.b", 2),
        ("V.c", 3),
        ("W.a", 1),
        ("W.b", 2),
        ("W.c", 3),
        ("W3", 123),
        // The name `a` is the member's here, not the parameter's.
        ("N.a", 1),
        ("N.b", 0),
        ("N.c", 0),
        ("CS.a", 5),
        ("CS.c", 18),
        // A real `default` rounds half away from zero in an integral member.
        ("X.v", 2),
        // An unbased `'1` fills each member of its own width.
        ("Z.a", 15),
        ("Z.b", 255),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    // The bytes of an `x` in the default of a four-state member.
    assert_eq!(
        eval_sv(&scope, "R.a").to_string(),
        format!("4'b{}", "x".repeat(4))
    );
    // Both are 8 bits and one is unsigned: the sum is 8 bits, unsigned.
    assert_eq!(eval_sv(&scope, "SUM").to_i128(), Some(25));
    assert_eq!(eval_sv(&scope, "X.r"), Value::real(1.5));
    assert_eq!(eval_sv(&scope, "X.s").as_str(), Some("x"));
    // The members stand in the order of the declaration, whatever the order
    // of the entries.
    assert_eq!(
        eval_sv(&scope, "S").to_string(),
        format!(
            "'{{{}, {}, {}}}",
            Value::int(5, 32, Sign::Signed),
            Value::int(7, 8, Sign::Signed),
            Value::int(18, 8, Sign::Unsigned)
        )
    );
    assert_eq!(
        eval_sv(&scope, "T"),
        Value::Struct(vec![
            Value::int(2, 32, Sign::Signed),
            Value::int(2, 8, Sign::Signed),
            Value::int(2, 8, Sign::Unsigned),
        ])
    );
    assert_eq!(eval_sv(&scope, "$bits(S)").to_i128(), Some(48));
    // An escaped member is keyed by its name as it is written.
    let scope = scope_of_sv(
        "typedef struct { int \\a ; byte b; } e_t; \
         localparam e_t E = '{\\a : 3, b: 4}; localparam int G = E.\\a + E.b;",
    );
    assert_eq!(eval_sv(&scope, "G").to_i128(), Some(7));
}

/// A constant function gives a local struct the same initializer semantics:
/// a keyed pattern in the initializer of a declaration and in an assignment
/// of the whole struct. An argument can supply an entry's value, and a
/// constant of the scope the function was declared in is read as usual
/// (IEEE 1800-2017 §10.9, §13.4).
#[test]
fn a_constant_function_initializes_a_local_struct_with_a_keyed_pattern() {
    let scope = scope_of_sv(
        "localparam N = 1; int b; \
         typedef struct { int a; byte b; logic [7:0] c; } s_t; \
         function automatic int init(input int i); s_t L = '{b: i + 9, c: i, default: 4}; \
         return L.a * 100 + L.b * 10 + L.c; endfunction \
         function automatic int whole(); s_t L; L = '{c: 3, a: 1, default: 2}; \
         return L.a * 100 + L.b * 10 + L.c; endfunction \
         function automatic int by_argument(input int n); s_t L = '{a: n, default: n + 1}; \
         return L.a * 10 + L.b; endfunction \
         function automatic int conv(); s_t L = '{default: 300}; return L.a * 10 + L.c; endfunction \
         function automatic int outer(); s_t L = '{b: N + 1, default: N}; return L.a * 10 + L.b; endfunction \
         function automatic int copy(input int i); s_t L = '{default: i}; s_t M = L; \
         return M.a * 100 + M.b * 10 + M.c; endfunction",
    );
    for (call, expected) in [
        ("init(0)", 490),
        ("init(1)", 501),
        ("whole()", 123),
        ("by_argument(5)", 56),
        ("conv()", 3044),
        ("outer()", 12),
        ("copy(7)", 777),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
        assert_eq!(typed_sv(&scope, call), DataType::int(), "{call}");
    }
}

/// A `default` entry is read for the members it gives a value to, and not
/// at all when every member has an entry of its own.
#[test]
fn keyed_assignment_pattern_reads_a_struct_default_only_if_needed() {
    let scope = scope_of_sv(
        "typedef struct { int a; byte b; } s_t; \
         function automatic int countdown(input int n); if (n == 0) return 0; return countdown(n - 1); endfunction \
         localparam s_t A = '{a: 1, b: 2, default: countdown(70)}; \
         localparam s_t B = '{a: countdown(3), default: countdown(3)};",
    );
    assert_eq!(eval_sv(&scope, "A.b").to_i128(), Some(2));
    assert_eq!(eval_sv(&scope, "B.a").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "B.b").to_i128(), Some(0));
}

/// A keyed pattern for a struct counts the bytes of each string a member
/// takes, from its entry or from the `default`, before the constant is
/// built, as one for an array does.
#[test]
fn keyed_assignment_pattern_charges_for_the_strings_of_a_struct() {
    let bytes = "x".repeat(2048);
    let strings = |count: usize| {
        (0..count)
            .map(|index| format!("string m{index}; "))
            .collect::<String>()
    };
    let scope = scope_of_sv(&format!(
        "localparam string S = \"{bytes}\", Longer = \"{bytes}x\"; \
         typedef struct {{ {} }} a_t; localparam a_t A = '{{default: S}}; \
         typedef struct {{ {} int n; }} b_t; localparam b_t B = '{{m0: Longer, n: int'(S), default: S}};",
        strings(64),
        strings(63),
    ));
    // 64 strings of 2048 bytes are 2^20 bits exactly.
    assert_eq!(eval_sv(&scope, "A.m63").as_str(), Some(bytes.as_str()));
    assert_eq!(
        eval_sv(&scope, "B.m0").as_str(),
        Some(format!("{bytes}x").as_str())
    );
    assert_eq!(eval_sv(&scope, "B.m62").as_str(), Some(bytes.as_str()));
    // Casting the string to an `int` keeps its low 32 bits.
    assert_eq!(eval_sv(&scope, "B.n").to_i128(), Some(0x7878_7878));

    for (declarations, bits) in [
        (
            format!(
                "typedef struct {{ {} }} a_t; localparam a_t A = '{{default: S}};",
                strings(65)
            ),
            1_064_960,
        ),
        (
            format!(
                "typedef struct {{ {} }} a_t; localparam a_t A = '{{m0: Longer, default: S}};",
                strings(64)
            ),
            1_048_584,
        ),
    ] {
        let source = format!(
            "module m; localparam string S = \"{bytes}\", Longer = \"{bytes}x\"; {declarations} endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let errors = diagnostics.errors();
        assert_eq!(
            errors.len(),
            1,
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert!(
            errors[0]
                .message
                .contains(&format!("the constant would be {bits} bits wide")),
            "{declarations}: {}",
            errors[0].message
        );
        assert!(scope.get("A").is_none());
    }
}

/// A keyed assignment pattern for a struct shall name each member once,
/// with its name alone, and shall give every other member a `default`
/// (IEEE 1800-2017 §10.9). An entry that breaks a rule is an error at the
/// entry: at its key, or at its value when the value cannot take its
/// member's type; members that no entry and no `default` give a value are
/// one error at the pattern.
#[test]
fn keyed_struct_pattern_errors_point_at_the_entry_or_the_pattern() {
    for (declarations, reported, message) in [
        (
            "localparam s_t S = '{z: 1, default: 0};",
            "z",
            "`z` does not name a member of `struct { int a, byte b, logic [7:0] c }`",
        ),
        (
            "localparam s_t S = '{1 + 1: 2, a: 1, default: 0};",
            "1 + 1",
            "does not name a member of",
        ),
        (
            "localparam int a = 1; localparam s_t S = '{a + 0: 2, default: 0};",
            "a + 0",
            "does not name a member of",
        ),
        (
            "localparam s_t S = '{s_t.a: 2, b: 1, default: 0};",
            "s_t.a",
            "does not name a member of",
        ),
        (
            "localparam s_t S = '{default: 1, a: 2, default: 3};",
            "default: 3",
            "the assignment pattern has a `default` entry already",
        ),
        (
            "localparam s_t S = '{a: 1};",
            "'{a: 1}",
            "the assignment pattern gives no value to members `b` and `c` of `struct { int a, byte b, logic [7:0] c }` and has no `default`",
        ),
        (
            "localparam s_t S = '{c: 1};",
            "'{c: 1}",
            "gives no value to members `a` and `b` of",
        ),
        (
            "typedef struct { int a; byte b; logic [3:0] c; bit d; } t_t; localparam t_t T = '{c: 1};",
            "'{c: 1}",
            "gives no value to members `a`, `b` and `d` of",
        ),
        (
            "localparam int Z[2] = '{1, 2}; localparam s_t S = '{a: Z, default: 0};",
            "Z",
            "`Z` is a value of type `int $ [0:1]`, and this element of the assignment pattern has type `int`",
        ),
        (
            "localparam int Z[2] = '{1, 2}; localparam s_t S = '{a: 1, b: 2, default: Z};",
            "Z",
            "this element of the assignment pattern has type `logic [7:0]`",
        ),
        (
            "typedef struct { string s; int a; } t_t; localparam t_t T = '{default: 1.5};",
            "1.5",
            "`1.5` is a value of type `real`, and this element of the assignment pattern has type `string`",
        ),
        (
            "typedef struct { int a; string s; } t_t; localparam t_t T = '{default: 1.5};",
            "1.5",
            "this element of the assignment pattern has type `string`",
        ),
        (
            "typedef enum logic [1:0] { RED, BLUE } color_t; typedef struct { int a; color_t c; } t_t; \
             localparam t_t T = '{default: 2'd3};",
            "2'd3",
            "`2'd3` is a value of type `logic [1:0]`, and this element of the assignment pattern has type `enum logic [1:0] { RED, BLUE }`",
        ),
        (
            "int i; localparam s_t S = '{a: i, default: 0};",
            "i",
            "`i` is a variable",
        ),
        (
            "int i; localparam s_t S = '{a: 1, default: i};",
            "i",
            "`i` is a variable",
        ),
        (
            "localparam s_t S = '{a: 1, default: missing};",
            "missing",
            "`missing` is not a name this scope knows",
        ),
    ] {
        let source = format!(
            "module m;\ntypedef struct {{ int a; byte b; logic [7:0] c; }} s_t;\n{declarations}\nendmodule\n"
        );
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let errors = diagnostics.errors();
        assert_eq!(
            errors.len(),
            1,
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert!(
            errors[0].message.contains(message),
            "{declarations}: {}",
            errors[0].message
        );
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert_eq!(
            &source[errors[0].range.start.as_usize()..errors[0].range.end.as_usize()],
            reported,
            "{declarations}: {}",
            errors[0].message
        );
    }
    // A member named twice is an error at the second of the two keys.
    let source = "module m;\ntypedef struct { int a; byte b; } s_t;\nlocalparam s_t S = '{a: 1, b: 2, a: 3};\nendmodule\n";
    let parse = iapyx_syntax::Language::SystemVerilog.parse(source);
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    let errors = diagnostics.errors();
    assert_eq!(errors.len(), 1, "{:?}", diagnostics.messages());
    assert_eq!(
        errors[0].message,
        "two entries of the assignment pattern give a value to member `a` of `struct { int a, byte b }`"
    );
    let start = errors[0].range.start.as_usize();
    assert_eq!(&source[start..errors[0].range.end.as_usize()], "a");
    assert!(source[..start].ends_with("b: 2, "));
    assert!(scope.get("S").is_none());
    // In the body of a constant function the same rules hold, and the
    // call that runs it gives no value.
    for (function, message) in [
        (
            "function automatic int f(); s_t L = '{a: 1}; return L.b; endfunction",
            "gives no value to members `b` and `c` of",
        ),
        (
            "function automatic int f(); s_t L; L = '{a: 1, c: 2, a: 3, default: 0}; return L.a; endfunction",
            "two entries of the assignment pattern give a value to member `a`",
        ),
        (
            "function automatic int f(); s_t L = '{d: 1, default: 0}; return L.a; endfunction",
            "`d` does not name a member of",
        ),
        (
            "function automatic int f(); s_t L = '{default: 1, a: 2, default: 3}; return L.a; endfunction",
            "the assignment pattern has a `default` entry already",
        ),
    ] {
        let source = format!(
            "module m;\ntypedef struct {{ int a; byte b; logic [7:0] c; }} s_t;\n{function};\nlocalparam P = f();\nendmodule\n"
        );
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{function}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(scope.get("P").is_none(), "{function}");
        assert_eq!(
            diagnostics.errors().len(),
            1,
            "{function}: {:?}",
            diagnostics.messages()
        );
        assert!(
            diagnostics.errors()[0].message.contains(message),
            "{function}: {}",
            diagnostics.errors()[0].message
        );
        assert!(diagnostics.unsupported_constructs().is_empty());
    }
}

/// A data type as the key of an entry of a pattern for an unpacked struct
/// gives its value to every member of that type, whatever the order of the
/// entries, and `default` gives a value to the members left. A member that
/// a name key names takes that entry's value, whichever entry is written
/// first. The key is a simple type keyword or the name of a
/// typedef, and it matches a member declared through a typedef of the same
/// type; a name that is both a member's and a type's is the member's, and
/// a `shortreal` and a `realtime` are two keys (IEEE 1800-2017 §10.9, §6.22).
#[test]
fn type_keyed_assignment_patterns_of_struct_constants() {
    let scope = scope_of_sv(
        "typedef struct { int a; byte b; logic [7:0] c; } s_t; \
         localparam s_t S = '{int: 1, byte: 2, default: 3}; \
         localparam s_t T = '{default: 0, int: 5, byte: 2}; \
         localparam s_t U = '{int: 5, a: 1, default: 0}; \
         localparam s_t V = '{a: 1, int: 5, default: 0}; \
         localparam s_t W = '{int: 300, byte: 300, default: -1}; \
         localparam s_t X = '{bit: 9, shortint: 9, int: 2, byte: 3, default: 0}; \
         typedef struct { int a; int b; byte c; } two_t; localparam two_t Y = '{int: 7, default: 1}; \
         typedef struct { real r; string s; logic [3:0] v; } t_t; \
         typedef string text_t; localparam t_t Z = '{real: 1.5, text_t: \"ab\", default: 9}; \
         typedef struct { logic [3:0] a; logic [7:0] b; bit k; } q_t; \
         typedef logic [3:0] nibble_t; localparam q_t Q = '{nibble_t: 5, bit: 1, default: 'x}; \
         typedef int i_t; typedef struct { i_t a; int b; byte c; } d_t; \
         localparam d_t D = '{int: 2, default: 3}; localparam d_t E = '{i_t: 2, byte: 4}; \
         typedef int a; localparam s_t N = '{a: 6, default: 7}; \
         typedef enum logic [1:0] { RED, BLUE = 2 } color_t; typedef struct { color_t c; int a; } e_t; \
         localparam e_t C = '{color_t: BLUE, int: 3}; \
         typedef struct { time t; shortreal s; realtime r; } f_t; localparam f_t R = '{time: 5, shortreal: 1.5, realtime: 2.5}; \
         localparam int F = S.a * 100 + S.b * 10 + S.c; localparam int G = T.a * 100 + T.b * 10 + T.c;",
    );
    assert_eq!(
        typed_sv(&scope, "S"),
        scope.get("S").unwrap().ty().unwrap().clone()
    );
    assert_eq!(typed_sv(&scope, "S.a"), DataType::int());
    assert_eq!(
        typed_sv(&scope, "S.b"),
        vector(ElementType::Byte, Sign::Signed, &[])
    );
    assert_eq!(typed_sv(&scope, "S.c"), DataType::vector(8, Sign::Unsigned));
    assert_eq!(typed_sv(&scope, "Z.r"), DataType::real());
    assert_eq!(typed_sv(&scope, "Z.s"), DataType::String);
    assert_eq!(typed_sv(&scope, "Q.k"), DataType::bit());
    assert_eq!(typed_sv(&scope, "R.t"), DataType::time());
    assert_eq!(typed_sv(&scope, "R.s"), DataType::shortreal());
    assert_eq!(typed_sv(&scope, "R.r"), DataType::realtime());
    for (expression, expected) in [
        ("S.a", 1),
        ("S.b", 2),
        ("S.c", 3),
        ("F", 123),
        ("T.a", 5),
        ("T.b", 2),
        ("T.c", 0),
        ("G", 520),
        ("U.a", 1),
        ("U.b", 0),
        ("U.c", 0),
        ("V.a", 1),
        ("V.b", 0),
        ("V.c", 0),
        // Each value takes the conversion of its member's type.
        ("W.a", 300),
        ("W.b", 44),
        ("W.c", 255),
        // A type no member has gives a value to none.
        ("X.a", 2),
        ("X.b", 3),
        ("X.c", 0),
        ("Y.a", 7),
        ("Y.b", 7),
        ("Y.c", 1),
        ("Z.v", 9),
        ("Q.a", 5),
        ("Q.k", 1),
        // A type keyword and the name of a typedef are the same key.
        ("D.a", 2),
        ("D.b", 2),
        ("D.c", 3),
        ("E.a", 2),
        ("E.b", 2),
        ("E.c", 4),
        // The member `a`, not the type `a`.
        ("N.a", 6),
        ("N.b", 7),
        ("N.c", 7),
        ("C.c", 2),
        ("C.a", 3),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "Z.r"), Value::real(1.5));
    assert_eq!(eval_sv(&scope, "Z.s").as_str(), Some("ab"));
    // A `shortreal` and a `realtime` are two keys, and each gives its own.
    assert_eq!(eval_sv(&scope, "R.t").to_i128(), Some(5));
    assert_eq!(eval_sv(&scope, "R.s"), Value::real(1.5));
    assert_eq!(eval_sv(&scope, "R.r"), Value::real(2.5));
    // The bytes of an `x` in the default of a four-state member.
    assert_eq!(
        eval_sv(&scope, "Q.b").to_string(),
        format!("8'b{}", "x".repeat(8))
    );
    // The members stand in the order of the declaration, whatever the order
    // of the entries.
    assert_eq!(
        eval_sv(&scope, "S"),
        Value::Struct(vec![
            Value::int(1, 32, Sign::Signed),
            Value::int(2, 8, Sign::Signed),
            Value::int(3, 8, Sign::Unsigned),
        ])
    );
    assert_eq!(
        eval_sv(&scope, "Y"),
        Value::Struct(vec![
            Value::int(7, 32, Sign::Signed),
            Value::int(7, 32, Sign::Signed),
            Value::int(1, 8, Sign::Signed),
        ])
    );
    assert_eq!(eval_sv(&scope, "$bits(S)").to_i128(), Some(48));
}

/// Matching follows §6.22.1. The last matching type key wins after explicit
/// member names (§10.9.2), including in a constant-function local.
#[test]
fn struct_patterns_select_the_last_matching_type_key() {
    let scope = scope_of_sv(
        "typedef bit signed [31:0] word_t; \
         typedef struct { word_t x; bit signed [0:31] y; int z; integer w; } words_t; \
         localparam words_t RangeMatch = '{int: 7, default: 0}; \
         localparam words_t P = '{int: 1, z: 3, word_t: 7, default: 0}; \
         function automatic int f(); words_t L = '{word_t: 7, int: 2, default: 0}; return L.x; endfunction \
         typedef struct { real a; realtime b; shortreal c; } reals_t; \
         localparam reals_t R = '{real: 1.5, default: 0.0}; \
         localparam reals_t T = '{real: 1.0, realtime: 2.5, default: 0.0}; \
         typedef struct { int x; } A; typedef A alias_t; typedef struct { int x; } B; \
         typedef struct { A a; B b; } pair_t; localparam A one = '{1}; localparam B two = '{2}; \
         localparam pair_t S = '{A: one, alias_t: one, default: two}; \
         typedef bit [3:0] nibble_t; typedef nibble_t [1:0] octet_t; \
         typedef struct { bit [1:0][3:0] packed_pair; bit [7:0] flat; } packed_t; \
         localparam packed_t V = '{octet_t: 9, default: 5}; \
         typedef int row_t [1:0]; typedef word_t words_row_t [1:0]; typedef int rev_t [0:1]; \
         typedef struct { words_row_t row; rev_t rev; } rows_t; \
         localparam row_t descending = '{3, 4}; localparam rev_t ascending = '{5, 6}; \
         localparam rows_t Rows = '{row_t: descending, default: ascending};",
    );
    for (expr, expected) in [
        ("RangeMatch.x", 7),
        ("RangeMatch.y", 0),
        ("P.x", 7),
        ("P.y", 0),
        ("P.z", 3),
        ("P.w", 0),
        ("f()", 2),
        ("S.a.x", 1),
        ("S.b.x", 2),
        ("V.packed_pair", 9),
        ("V.flat", 5),
        ("Rows.row[1]", 3),
        ("Rows.rev[0]", 5),
    ] {
        assert_eq!(eval_sv(&scope, expr).to_i128(), Some(expected), "{expr}");
    }
    for (expr, expected) in [("R.b", 1.5), ("T.a", 2.5), ("T.b", 2.5), ("T.c", 0.0)] {
        assert_eq!(eval_sv(&scope, expr), Value::real(expected), "{expr}");
    }
}

/// Packed array keys compare the element declaration and the exact bounds,
/// even when the values have the same packed width (§6.22.1).
#[test]
fn struct_pattern_keys_preserve_packed_array_types() {
    let scope = scope_of_sv(
        "typedef struct packed { logic [3:0] x; } A; \
         typedef struct packed { logic [3:0] x; } B; \
         typedef A [1:0] AA; typedef B [1:0] BB; typedef AA AA_alias; \
         typedef A [0:1] Ascending; typedef A [3:2] Shifted; \
         typedef logic [7:0] raw_t; \
         typedef struct { AA a; BB b; raw_t raw; Ascending asc; Shifted shifted; } Pair; \
         localparam Pair P = '{AA: 11, AA_alias: 1, BB: 2, raw_t: 3, Ascending: 4, Shifted: 5}; \
         typedef enum logic [3:0] { Idle } E; typedef E [1:0] EE; \
         typedef union packed { logic [3:0] x; } U; typedef U [1:0] UU; \
         typedef struct { EE e; UU u; raw_t raw; } Other; \
         localparam Other Q = '{EE: 7, UU: 8, raw_t: 9};",
    );
    for (expr, expected) in [
        ("P.a", 1),
        ("P.b", 2),
        ("P.raw", 3),
        ("P.asc", 4),
        ("P.shifted", 5),
        ("Q.e", 7),
        ("Q.u", 8),
        ("Q.raw", 9),
    ] {
        assert_eq!(eval_sv(&scope, expr).to_i128(), Some(expected), "{expr}");
    }

    let scope = scope_of_sv(
        "typedef struct packed { logic [3:0] x; } A; typedef A [1:0] AA; \
         typedef AA [2:1] Nested; typedef A [2:1][1:0] Direct; \
         typedef struct { Nested nested; } Pair; \
         localparam Pair P = '{Direct: 6};",
    );
    assert_eq!(eval_sv(&scope, "P.nested").to_i128(), Some(6));
}

/// A packed array is unsigned unless it is declared signed, and the sign of
/// its element stays with the element, so `nibble_t [1:0]` and
/// `logic signed [1:0][3:0]` are distinct keys (§7.4.1, §6.22.1(f)).
#[test]
fn struct_pattern_keys_keep_array_and_element_signing_apart() {
    let scope = scope_of_sv(
        "typedef logic signed [3:0] nibble_t; \
         typedef nibble_t [1:0] named_t; \
         typedef logic signed [1:0][3:0] direct_t; \
         typedef struct { named_t n; direct_t d; } pair_t; \
         localparam pair_t P = '{named_t: 1, direct_t: 2};",
    );
    assert_eq!(eval_sv(&scope, "P.n").to_i128(), Some(1));
    assert_eq!(eval_sv(&scope, "P.d").to_i128(), Some(2));

    // An array of a signed element is unsigned: the top bit is not a sign.
    let scope = scope_of_sv(
        "typedef struct packed signed { logic [3:0] x; } S; typedef S [1:0] SS; \
         typedef union packed signed { logic [3:0] x; } V; typedef V [1:0] VV; \
         typedef enum logic signed [3:0] { Low } E; typedef E [1:0] EE; \
         typedef logic signed [3:0] N; typedef N [1:0] NN; \
         typedef struct { SS s; VV v; EE e; NN n; } T; \
         localparam T P = '{SS: 8'h80, VV: 8'h80, EE: 8'h80, NN: 8'h80};",
    );
    for expr in ["P.s", "P.v", "P.e", "P.n"] {
        assert_eq!(
            typed_sv(&scope, expr).sign(),
            Some(Sign::Unsigned),
            "{expr}"
        );
        assert_eq!(
            eval_sv(&scope, &format!("{expr} < 0")).to_i128(),
            Some(0),
            "{expr}"
        );
    }
}

#[test]
fn struct_pattern_defaults_initialize_vectors_of_signed_scalar_bits() {
    let scope = scope_of_sv(
        "typedef logic signed sbit_t; typedef sbit_t [3:0] nib_t; \
         typedef struct { nib_t nib; int tag; } row_t; \
         localparam row_t Q = '{default: 9}; \
         localparam row_t P = '{int: 7, default: 9};",
    );
    for (expr, expected) in [("Q.nib", 9), ("Q.tag", 9), ("P.nib", 9), ("P.tag", 7)] {
        assert_eq!(eval_sv(&scope, expr).to_i128(), Some(expected), "{expr}");
    }
}

#[test]
fn struct_pattern_keys_compare_escaped_and_plain_identifiers_as_one_name() {
    // An escaped member name is the member a plain key names, not a type.
    let scope = scope_of_sv(
        "typedef int word_t; typedef struct { int \\word_t ; int other; } pair_t; \
         localparam pair_t P = '{word_t: 1, default: 2};",
    );
    assert_eq!(eval_sv(&scope, "P.other").to_i128(), Some(2));
    // An escaped key names the same member as the plain spelling.
    let scope = scope_of_sv(
        "typedef struct { int word; int other; } pair_t; \
         localparam pair_t P = '{\\word : 1, default: 2};",
    );
    assert_eq!(eval_sv(&scope, "P.word").to_i128(), Some(1));
    assert_eq!(eval_sv(&scope, "P.other").to_i128(), Some(2));
    // An escaped key still names a typedef declared with a plain name, and a
    // plain key a typedef declared with an escaped name.
    for (typedef, member) in [
        ("typedef int word_t;", "word_t"),
        ("typedef int \\word_t ;", "\\word_t "),
    ] {
        for key in ["\\word_t ", "word_t"] {
            let scope = scope_of_sv(&format!(
                "{typedef} typedef struct {{ {member} a; byte b; }} pair_t; \
                 localparam pair_t P = '{{{key}: 1, default: 2}};"
            ));
            assert_eq!(eval_sv(&scope, "P.a").to_i128(), Some(1), "{typedef} {key}");
            assert_eq!(eval_sv(&scope, "P.b").to_i128(), Some(2), "{typedef} {key}");
        }
    }
}

#[test]
fn function_arguments_shadow_typedef_keys_in_struct_patterns() {
    for key in ["word_t", r"\word_t "] {
        let function = |argument: &str| {
            scope_of_sv(&format!(
                "typedef int word_t; typedef struct {{ int a; byte b; }} pair_t; \
                 function automatic int f(input int {argument}); \
                 pair_t s = '{{{key}: 7, default: 2}}; return s.a; endfunction"
            ))
        };
        // A second backslash is part of the argument's name.
        for argument in ["n", r"\\word_t "] {
            assert_eq!(
                eval_sv(&function(argument), "f(0)").to_i128(),
                Some(7),
                "argument {argument}, key {key}"
            );
        }
        for argument in ["word_t", r"\word_t "] {
            let mut diagnostics = Diagnostics::new();
            let value = eval_sv_diags(&function(argument), "f(0)", &mut diagnostics);
            assert_eq!(value, None, "argument {argument}, key {key}");
            let errors = diagnostics.errors();
            assert_eq!(errors.len(), 1, "{:?}", diagnostics.messages());
            assert!(
                errors[0].message.contains("does not name a member of"),
                "{}",
                errors[0].message
            );
        }
    }
}

#[test]
fn struct_pattern_keys_use_the_nearest_local_typedef() {
    let declarations = "typedef int slot_t; typedef struct { int i; byte b; } pair_t;";
    let initialize = "pair_t s = '{slot_t: 7, default: 2}; return s.i * 10 + s.b;";
    for (local, expected) in [("", 72), ("typedef byte slot_t;", 27)] {
        for body in [
            format!("{local} {initialize}"),
            format!("begin {local} {initialize} end"),
        ] {
            let scope = scope_of_sv(&format!(
                "{declarations} function automatic int f(); {body} endfunction localparam int R = f();"
            ));
            assert_eq!(eval_sv(&scope, "R").to_i128(), Some(expected), "{body}");
        }
    }
}

#[test]
fn leaving_a_block_restores_the_struct_pattern_type_key() {
    let scope = scope_of_sv(
        "typedef int slot_t; typedef struct { int i; byte b; } pair_t; \
         function automatic int f(); \
           typedef byte slot_t; int saved; pair_t s; \
           begin \
             typedef int slot_t; typedef slot_t alias_t; \
             s = '{alias_t: 7, default: 2}; saved = s.i * 10 + s.b; \
           end \
           s = '{slot_t: 7, default: 2}; return saved * 100 + s.i * 10 + s.b; \
         endfunction localparam int R = f();",
    );
    assert_eq!(eval_sv(&scope, "R").to_i128(), Some(7227));
}

#[test]
fn a_local_enum_type_key_keeps_its_literals_in_the_declaring_scope() {
    let scope = scope_of_sv(
        "typedef enum byte { Mark = 1 } slot_t; \
         function automatic int f(); \
           typedef enum byte { Start = 2, Mark = Start + 5 } slot_t; \
           typedef struct { int i; slot_t b; } pair_t; \
           pair_t s = '{slot_t: Mark, default: 2}; \
           begin \
             localparam int Mark = 3; typedef slot_t alias_t; \
             s = '{alias_t: s.b, default: Mark}; \
           end \
           return s.i * 10 + s.b; \
         endfunction localparam int R = f();",
    );
    assert_eq!(eval_sv(&scope, "R").to_i128(), Some(37));
    assert_eq!(eval_sv(&scope, "Mark").to_i128(), Some(1));
}

#[test]
fn a_forward_typedef_in_a_constant_function_is_reported_at_the_declaration() {
    let source = "module m; function automatic int f(); typedef struct slot_t; \
                  typedef struct { int a; } slot_t; return 1; endfunction localparam R = f(); endmodule";
    let parse = Language::SystemVerilog.parse(source);
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(scope.get("R").is_none());
    assert!(
        diagnostics.errors().is_empty(),
        "{:?}",
        diagnostics.messages()
    );
    let unsupported = diagnostics.unsupported_constructs();
    assert_eq!(unsupported.len(), 1, "{:?}", diagnostics.messages());
    assert_eq!(
        parse.syntax().text_at(unsupported[0].range),
        "typedef struct slot_t;"
    );
}

#[test]
fn struct_pattern_keys_match_predefined_integers_to_vectors_of_signed_scalar_bits() {
    let scope = scope_of_sv(
        "typedef logic signed sbit_t; typedef sbit_t [63:0] word_t; \
         typedef bit signed bit_t; typedef bit_t [63:0] two_state_t; \
         typedef sbit_t [0:63] ascending_t; typedef sbit_t [64:1] shifted_t; \
         typedef struct { word_t x; time y; time signed t; two_state_t b; ascending_t a; shifted_t s; } row_t; \
         localparam word_t zero = '0; \
         localparam row_t R = '{two_state_t: 1, ascending_t: 2, shifted_t: 3, time: 7, default: zero}; \
         localparam row_t S = '{two_state_t: 1, ascending_t: 2, shifted_t: 3, word_t: 8, default: zero};",
    );
    for (expr, expected) in [
        ("R.x", 7),
        ("R.y", 7),
        ("R.t", 0),
        ("R.b", 1),
        ("R.a", 2),
        ("R.s", 3),
        ("S.x", 8),
        ("S.y", 8),
        ("S.t", 0),
        ("S.b", 1),
        ("S.a", 2),
        ("S.s", 3),
    ] {
        assert_eq!(eval_sv(&scope, expr).to_i128(), Some(expected), "{expr}");
    }

    let scope = scope_of_sv(
        "typedef logic signed sbit_t; typedef sbit_t [63:0] word_t; \
         typedef time clock_t; typedef clock_t [1:0] clocks_t; \
         typedef word_t [1:0] words_t; typedef word_t [0:1] reversed_t; \
         typedef struct { words_t w; reversed_t r; } pair_t; \
         localparam pair_t P = '{reversed_t: 1, clocks_t: 7};",
    );
    assert_eq!(eval_sv(&scope, "P.w").to_i128(), Some(7));
    assert_eq!(eval_sv(&scope, "P.r").to_i128(), Some(1));
}

/// A constant function gives a local struct the same initializer semantics
/// with a data type as a key: in the initializer of a declaration and in an
/// assignment of the whole struct. An argument and a constant of the scope
/// the function was declared in can supply a value (IEEE 1800-2017 §10.9,
/// §13.4).
#[test]
fn a_constant_function_initializes_a_local_struct_with_a_type_keyed_pattern() {
    let scope = scope_of_sv(
        "localparam N = 4; \
         typedef struct { int a; byte b; logic [7:0] c; } s_t; \
         function automatic int init(input int i); s_t L = '{int: i, byte: i + 1, default: i + 2}; \
         return L.a * 100 + L.b * 10 + L.c; endfunction \
         function automatic int whole(); s_t L; L = '{byte: 2, int: 1, default: 3}; \
         return L.a * 100 + L.b * 10 + L.c; endfunction \
         function automatic int outer(); s_t L = '{byte: N + 1, default: N}; return L.a * 10 + L.b; endfunction \
         function automatic int mixed(input int n); s_t L = '{int: n, a: n + 1, default: n + 2}; \
         return L.a * 100 + L.b * 10 + L.c; endfunction \
         function automatic int copy(input int i); s_t L = '{int: i, byte: i, default: i}; s_t M = L; \
         return M.a * 100 + M.b * 10 + M.c; endfunction",
    );
    for (call, expected) in [
        ("init(3)", 345),
        ("init(0)", 12),
        ("whole()", 123),
        ("outer()", 45),
        // The member `a` takes its name key, and the type key the member `b`.
        ("mixed(5)", 677),
        ("copy(7)", 777),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
        assert_eq!(typed_sv(&scope, call), DataType::int(), "{call}");
    }
}

/// A type key leaves the members of
/// other types to their own entry or to the `default`, so a member left
/// without a value is one error at the pattern, and a value that cannot
/// take the key's type is an error at the value. An entry keyed by a type no
/// member has, and a type key every member of its type is named by a name
/// key, give no value and are not read (IEEE 1800-2017 §10.9).
#[test]
fn type_keyed_struct_pattern_errors_point_at_the_key_the_value_or_the_pattern() {
    for (declarations, reported, message) in [
        (
            "localparam s_t S = '{int: 1, byte: 2};",
            "'{int: 1, byte: 2}",
            "the assignment pattern gives no value to member `c` of `struct { int a, byte b, logic [7:0] c }` and has no `default`",
        ),
        (
            "localparam s_t S = '{logic: 3, int: 1, byte: 2};",
            "'{logic: 3, int: 1, byte: 2}",
            "gives no value to member `c` of",
        ),
        (
            "localparam int Z[2] = '{1, 2}; localparam s_t S = '{int: Z, default: 0};",
            "Z",
            "`Z` is a value of type `int $ [0:1]`, and this element of the assignment pattern has type `int`",
        ),
        (
            "typedef struct { string s; int a; } t_t; localparam t_t T = '{string: 1.5, default: 1};",
            "1.5",
            "`1.5` is a value of type `real`, and this element of the assignment pattern has type `string`",
        ),
        (
            "typedef enum logic [1:0] { RED, BLUE } color_t; typedef struct { int a; color_t c; } t_t; \
             localparam t_t T = '{int: 1, color_t: 2'd3};",
            "2'd3",
            "`2'd3` is a value of type `logic [1:0]`, and this element of the assignment pattern has type `enum logic [1:0] { RED, BLUE }`",
        ),
        (
            "int i; localparam s_t S = '{int: i, default: 0};",
            "i",
            "`i` is a variable",
        ),
        (
            "localparam s_t S = '{int: missing, default: 0};",
            "missing",
            "`missing` is not a name this scope knows",
        ),
        (
            "localparam s_t S = '{logic [7:0]: 1, default: 0};",
            "logic [7:0]",
            "a simple type",
        ),
        (
            "localparam s_t S = '{int unsigned: 1, default: 0};",
            "int unsigned",
            "a simple type",
        ),
        (
            "localparam int v = 1; localparam s_t S = '{v: 2, default: 0};",
            "v",
            "`v` does not name a member of",
        ),
    ] {
        let source = format!(
            "module m;\ntypedef struct {{ int a; byte b; logic [7:0] c; }} s_t;\n{declarations}\nendmodule\n"
        );
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let errors = diagnostics.errors();
        assert_eq!(
            errors.len(),
            1,
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert!(
            errors[0].message.contains(message),
            "{declarations}: {}",
            errors[0].message
        );
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert_eq!(
            &source[errors[0].range.start.as_usize()..errors[0].range.end.as_usize()],
            reported,
            "{declarations}: {}",
            errors[0].message
        );
    }
    // In the body of a constant function the same rules hold.
    for (function, message) in [
        (
            "function automatic int f(); s_t L = '{int: 1, byte: 2}; return L.a; endfunction",
            "gives no value to member `c` of",
        ),
        (
            "localparam int v = 1; function automatic int f(); s_t L = '{v: 2, default: 0}; return L.a; endfunction",
            "`v` does not name a member of",
        ),
    ] {
        let source = format!(
            "module m;\ntypedef struct {{ int a; byte b; logic [7:0] c; }} s_t;\n{function};\nlocalparam P = f();\nendmodule\n"
        );
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{function}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(scope.get("P").is_none(), "{function}");
        assert_eq!(
            diagnostics.errors().len(),
            1,
            "{function}: {:?}",
            diagnostics.messages()
        );
        assert!(
            diagnostics.errors()[0].message.contains(message),
            "{function}: {}",
            diagnostics.errors()[0].message
        );
        assert!(diagnostics.unsupported_constructs().is_empty());
    }
}

/// An entry keyed by a type no member has, and a type key every member of
/// its type is named by a name key, are not read: a value that is not a
/// constant there is no error, and a call in it is not made.
#[test]
fn a_type_key_no_member_takes_is_not_read() {
    let scope = scope_of_sv(
        "typedef struct { int a; byte b; logic [7:0] c; } s_t; \
         function automatic int countdown(input int n); if (n == 0) return 0; return countdown(n - 1); endfunction \
         localparam s_t A = '{int: countdown(70), bit: countdown(70), int: 1, default: 2}; \
         localparam s_t B = '{int: countdown(70), a: 1, default: 2}; \
         int i; localparam s_t C = '{bit: i, int: 1, default: 2};",
    );
    for (expression, expected) in [
        ("A.a", 1),
        ("A.b", 2),
        ("A.c", 2),
        ("B.a", 1),
        ("B.b", 2),
        ("B.c", 2),
        ("C.a", 1),
        ("C.b", 2),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
}

/// A type key of a fixed-size unpacked array gives its value to every
/// element no index names, as it does to the unnamed members of a struct:
/// an index wins whatever the order of the entries, the last matching key
/// wins, a key is matched under §6.22.1, a key no element takes gives
/// nothing, and the `default` gives a value to what no key does (IEEE
/// 1800-2017 §10.9.2).
#[test]
fn type_keyed_assignment_patterns_of_array_constants() {
    let scope = scope_of_sv(
        "typedef int i_t; typedef logic [7:0] octet_t; typedef bit signed [31:0] word_t; \
         typedef enum logic [1:0] { RED, BLUE = 2 } color_t; \
         localparam int A[4] = '{int: 1, default: 0}; \
         localparam int B[4] = '{1: 9, int: 2, default: 0}; \
         localparam int C[4] = '{int: 3, 2: 9, default: 0}; \
         localparam int D[4] = '{int: 1, i_t: 2, default: 0}; \
         localparam int E[4] = '{byte: 5, default: 7}; \
         localparam int F[4] = '{int: 4}; \
         localparam int G[4] = '{int: 1, i_t: 2}; \
         localparam byte H[4] = '{byte: 300, default: -1}; \
         localparam int I[4:7] = '{int: 1, 6: 2, default: 0}; \
         localparam int J[7:4] = '{int: 1, 5: 2, default: 0}; \
         localparam octet_t K[2] = '{octet_t: '1, default: '0}; \
         localparam string S[2] = '{string: \"b\", default: \"a\"}; \
         localparam real R[2] = '{real: 1.5, default: 0.0}; \
         localparam realtime T[2] = '{real: 2.5, default: 0.0}; \
         localparam shortreal U[2] = '{shortreal: 0.5, default: 0.0}; \
         localparam color_t V[2] = '{color_t: BLUE, default: RED}; \
         localparam word_t W[2] = '{int: 7, default: 0}; \
         localparam logic [63:0] X[2] = '{time: 5, default: 0}; \
         localparam bit signed [0:31] Y[2] = '{int: 3, default: 0}; \
         localparam time Q[2] = '{int: 3, default: 0}; \
         localparam int M = A[0] * 1000 + B[1] * 100 + C[2] * 10 + D[3];",
    );
    for (expression, expected) in [
        ("A[0]", 1),
        ("A[3]", 1),
        ("B[0]", 2),
        ("B[1]", 9),
        ("B[2]", 2),
        ("B[3]", 2),
        ("C[0]", 3),
        ("C[1]", 3),
        ("C[2]", 9),
        ("C[3]", 3),
        ("D[0]", 2),
        ("D[3]", 2),
        ("E[0]", 7),
        ("E[3]", 7),
        ("F[0]", 4),
        ("F[3]", 4),
        ("G[0]", 2),
        ("G[3]", 2),
        ("H[0]", 44),
        ("H[1]", 44),
        ("H[3]", 44),
        ("I[4]", 1),
        ("I[5]", 1),
        ("I[6]", 2),
        ("I[7]", 1),
        ("J[7]", 1),
        ("J[6]", 1),
        ("J[5]", 2),
        ("J[4]", 1),
        ("V[0]", 2),
        ("V[1]", 2),
        ("W[0]", 7),
        ("W[1]", 7),
        ("X[0]", 5),
        ("X[1]", 5),
        ("Y[0]", 0),
        ("Y[1]", 0),
        ("Q[0]", 0),
        ("Q[1]", 0),
        ("M", 1992),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "K[0]").to_string(), "8'b11111111");
    assert_eq!(eval_sv(&scope, "K[1]").to_string(), "8'b11111111");
    assert_eq!(eval_sv(&scope, "S[0]").as_str(), Some("b"));
    assert_eq!(eval_sv(&scope, "S[1]").as_str(), Some("b"));
    assert_eq!(eval_sv(&scope, "R[0]"), Value::real(1.5));
    assert_eq!(eval_sv(&scope, "R[1]"), Value::real(1.5));
    assert_eq!(eval_sv(&scope, "T[0]"), Value::real(2.5));
    assert_eq!(eval_sv(&scope, "U[0]"), Value::real(0.5));
    // The elements keep the declared element type, whatever type wrote them.
    assert_eq!(typed_sv(&scope, "A[0]"), DataType::int());
    assert_eq!(
        typed_sv(&scope, "H[0]"),
        vector(ElementType::Byte, Sign::Signed, &[])
    );
    assert_eq!(
        typed_sv(&scope, "K[0]"),
        DataType::vector(8, Sign::Unsigned)
    );
    assert_eq!(typed_sv(&scope, "S[0]"), DataType::String);
    assert_eq!(typed_sv(&scope, "T[0]"), DataType::realtime());
    assert_eq!(typed_sv(&scope, "U[0]"), DataType::shortreal());
    assert_eq!(typed_sv(&scope, "V[0]"), typed_sv(&scope, "BLUE"));
    assert_eq!(
        typed_sv(&scope, "W[0]"),
        vector(ElementType::Bit, Sign::Signed, &[Range::new(31, 0)])
    );
    assert_eq!(
        typed_sv(&scope, "X[0]"),
        DataType::vector(64, Sign::Unsigned)
    );
    assert_eq!(
        typed_sv(&scope, "Y[0]"),
        vector(ElementType::Bit, Sign::Signed, &[Range::new(0, 31)])
    );
    assert_eq!(typed_sv(&scope, "Q[0]"), DataType::time());
    assert_eq!(
        eval_sv(&scope, "A"),
        Value::Array(vec![Value::int(1, 32, Sign::Signed); 4])
    );
    assert_eq!(eval_sv(&scope, "$size(I)").to_i128(), Some(4));
    assert_eq!(eval_sv(&scope, "$left(I)").to_i128(), Some(4));
    assert_eq!(eval_sv(&scope, "$left(J)").to_i128(), Some(7));
}

/// A constant function gives a local array the same initializer semantics
/// with a data type as a key: in the initializer of a declaration and in an
/// assignment of the whole array. An argument and a constant of the scope
/// the function was declared in can supply a value (IEEE 1800-2017 §10.9,
/// §13.4).
#[test]
fn a_constant_function_initializes_a_local_array_with_a_type_keyed_pattern() {
    let scope = scope_of_sv(
        "localparam N = 4; \
         function automatic int init(input int i); int L[3] = '{int: i, default: i + 1}; \
         return L[0] * 100 + L[1] * 10 + L[2]; endfunction \
         function automatic int whole(); int L[3]; L = '{1: 9, int: 3, default: 0}; \
         return L[0] * 100 + L[1] * 10 + L[2]; endfunction \
         function automatic int mixed(input int n); int L[3] = '{int: n, 2: n + 1}; \
         return L[0] * 100 + L[1] * 10 + L[2]; endfunction \
         function automatic int outer(); int L[2] = '{int: N, default: 0}; \
         return L[0] * 10 + L[1]; endfunction",
    );
    for (call, expected) in [
        ("init(3)", 333),
        ("init(0)", 0),
        ("whole()", 393),
        ("mixed(5)", 556),
        ("outer()", 44),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
        assert_eq!(typed_sv(&scope, call), DataType::int(), "{call}");
    }
}

/// A key that is one name is a type where that name is visible as one, and
/// an index where it is visible as a value: the nearest declaration wins,
/// an argument is a value, and an escaped name is the plain one.
#[test]
fn array_pattern_keys_use_the_nearest_visible_name() {
    let declarations = "typedef int slot_t;";
    let initialize =
        "int L[2] = '{slot_t: 7, default: 2}; byte M[2] = '{slot_t: 300, default: 2}; \
                      return L[0] * 1000 + L[1] * 100 + M[0] * 10 + M[1];";
    // The key gives every element of its type a value; the other array
    // takes the default.
    for (local, expected) in [("", 7722), ("typedef byte slot_t;", 2684)] {
        for body in [
            format!("{local} {initialize}"),
            format!("begin {local} {initialize} end"),
        ] {
            let scope = scope_of_sv(&format!(
                "{declarations} function automatic int f(); {body} endfunction localparam int R = f();"
            ));
            assert_eq!(eval_sv(&scope, "R").to_i128(), Some(expected), "{body}");
        }
    }
    let scope = scope_of_sv(
        "typedef int word_t; \
         function automatic int by_argument(input int word_t); \
         int L[3] = '{word_t: 9, default: 0}; return L[0] * 10 + L[1]; endfunction \
         function automatic int by_constant(); localparam int word_t = 2; \
         int L[3] = '{word_t: 9, default: 0}; return L[0] * 10 + L[1] * 100 + L[2]; endfunction",
    );
    assert_eq!(
        eval_sv(&scope, "by_constant()").to_i128(),
        Some(9),
        "a constant of the function hides the type"
    );
    // An argument hides the type too, and is no constant index.
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "by_argument(1)", &mut diagnostics).is_none());
    assert_eq!(
        diagnostics.errors().len(),
        1,
        "{:?}",
        diagnostics.messages()
    );
    assert!(
        diagnostics.errors()[0]
            .message
            .contains("`word_t` is a variable"),
        "{}",
        diagnostics.errors()[0].message
    );
    for typedef in ["typedef int word_t;", r"typedef int \word_t ;"] {
        for written in ["word_t", r"\word_t "] {
            let scope = scope_of_sv(&format!(
                "{typedef} localparam int A[3] = '{{{written}: 1, default: 2}};"
            ));
            assert_eq!(
                eval_sv(&scope, "A[0] * 10 + A[2]").to_i128(),
                Some(11),
                "{typedef} {written}"
            );
        }
    }
}

/// A type key leaves an element of another type to its own entry or to the
/// `default`, so an element left without a value is one error at the
/// pattern; an index that breaks a rule is an error at the index, a key
/// that is not a simple type an error at the key, and a value that cannot
/// take its key's type an error at the value (IEEE 1800-2017 §10.9).
#[test]
fn type_keyed_array_pattern_errors_point_at_the_key_the_value_or_the_pattern() {
    for (declarations, reported, message) in [
        (
            "localparam int A[2] = '{0: 1, byte: 2};",
            "'{0: 1, byte: 2}",
            "the assignment pattern gives no value to element `1` of `int $ [0:1]` and has no `default`",
        ),
        (
            "localparam int A[2] = '{byte: 2, longint: 3};",
            "'{byte: 2, longint: 3}",
            "the assignment pattern gives no value to elements `0` and `1` of `int $ [0:1]` and has no `default`",
        ),
        (
            "localparam int A[4] = '{int: 1, 7: 2, default: 0};",
            "7",
            "the index `7` is outside `[0:3]`, the declared range of `int $ [0:3]`",
        ),
        (
            "localparam int Z[2] = '{1, 2}; localparam int A[2] = '{int: Z, default: 0};",
            "Z",
            "`Z` is a value of type `int $ [0:1]`, and this element of the assignment pattern has type `int`",
        ),
        (
            "int i; localparam int A[2] = '{int: i, default: 0};",
            "i",
            "`i` is a variable",
        ),
        (
            "localparam int A[2] = '{int: missing, default: 0};",
            "missing",
            "`missing` is not a name this scope knows",
        ),
        (
            "localparam string S[2] = '{string: 1.5, default: \"a\"};",
            "1.5",
            "`1.5` is a value of type `real`, and this element of the assignment pattern has type `string`",
        ),
        (
            "localparam int A[2] = '{logic [7:0]: 1, default: 0};",
            "logic [7:0]",
            "a simple type",
        ),
        (
            "localparam int A[2] = '{int unsigned: 1, default: 0};",
            "int unsigned",
            "a simple type",
        ),
    ] {
        let source = format!("module m;\n{declarations}\nendmodule\n");
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let errors = diagnostics.errors();
        assert_eq!(
            errors.len(),
            1,
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert!(
            errors[0].message.contains(message),
            "{declarations}: {}",
            errors[0].message
        );
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert_eq!(
            &source[errors[0].range.start.as_usize()..errors[0].range.end.as_usize()],
            reported,
            "{declarations}: {}",
            errors[0].message
        );
    }
    // In the body of a constant function the same rules hold, and the call
    // that runs it gives no value.
    for (function, message) in [
        (
            "function automatic int f(); int L[2] = '{0: 1, byte: 2}; return L[0]; endfunction",
            "gives no value to element `1` of `int $ [0:1]` and has no `default`",
        ),
        (
            "function automatic int f(); int L[2]; L = '{int: 1, 2: 5}; return L[0]; endfunction",
            "the index `2` is outside `[0:1]`",
        ),
    ] {
        let source = format!("module m;\n{function};\nlocalparam P = f();\nendmodule\n");
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{function}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(scope.get("P").is_none(), "{function}");
        assert_eq!(
            diagnostics.errors().len(),
            1,
            "{function}: {:?}",
            diagnostics.messages()
        );
        assert!(
            diagnostics.errors()[0].message.contains(message),
            "{function}: {}",
            diagnostics.errors()[0].message
        );
        assert!(diagnostics.unsupported_constructs().is_empty());
    }
}

/// An entry keyed by a type no element has, and a type key every element
/// is named by an index, are not read: a value that is not a constant there
/// is no error, and a call in it is not made.
#[test]
fn a_type_key_no_element_takes_is_not_read() {
    let scope = scope_of_sv(
        "function automatic int countdown(input int n); if (n == 0) return 0; return countdown(n - 1); endfunction \
         localparam int A[2] = '{int: countdown(70), byte: countdown(70), int: 1, default: 2}; \
         localparam int B[2] = '{int: countdown(70), 0: 1, 1: 2}; \
         int i; localparam int C[2] = '{byte: i, int: 1, default: 2}; \
         localparam int D[2] = '{int: i, int: 1};",
    );
    for (expression, expected) in [
        ("A[0]", 1),
        ("A[1]", 1),
        ("B[0]", 1),
        ("B[1]", 2),
        ("C[0]", 1),
        ("C[1]", 1),
        ("D[0]", 1),
        ("D[1]", 1),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
}

/// A type key written as a type identifier followed by dimensions,
/// `'{T[1:0]: value}`, names the data type that `type ( T[1:0] )` names
/// (IEEE 1800-2017 §10.9.2, §6.23): of the keys whose type matches a slot's
/// type under §6.22.1, the last written gives the slot its value as a whole,
/// read in the type of the key, beside index keys and a `default`, for an
/// element of an array, a member of a struct and an unnamed member reached
/// into. A key whose type no slot has is not read.
#[test]
fn type_keys_written_with_dimensions_give_slots_of_that_type_their_values() {
    let scope = scope_of_sv(
        "typedef int T; typedef T [1:0] pair_t; typedef bit K; typedef K [1:0] kpair_t; \
         typedef byte B_t; typedef B_t [1:0] bytes_t; \
         typedef struct { pair_t p; int q; } s_t; \
         typedef struct { pair_t p; byte b; } inner_t; typedef struct { inner_t in; int q; } outer_t; \
         int i; \
         localparam pair_t A[2] = '{T[1:0]: '{5, 6}, default: '{0, 0}}; \
         localparam pair_t B[2] = '{0: '{7, 8}, T[1:0]: '{1, 2}}; \
         localparam pair_t C[2] = '{T[3:0]: '{9, 9}, T[1:0]: '{1, 2}}; \
         localparam pair_t D[2] = '{T[1:0]: '{1, 2}, T[1:0]: '{5, 6}}; \
         localparam pair_t E[2] = '{T[0:1]: '{1, 2}, default: '{3, 4}}; \
         localparam int G[2] = '{T[1:0]: i, int: 1}; \
         localparam int H[2] = '{T[1:0]: 1, default: 0}; \
         localparam s_t S = '{T[1:0]: '{5, 6}, default: 1}; \
         localparam s_t U = '{q: 3, T[1:0]: '{9, 10}}; \
         localparam outer_t O = '{T[1:0]: '{5, 6}, default: 0}; \
         localparam N = 1; localparam pair_t W[2] = '{T[N:0]: '{5, 6}, default: '{0, 0}}; \
         localparam kpair_t X[2] = '{K[1:0]: '{1'b1, 1'bx}, default: '{1'b0, 1'b0}}; \
         localparam bytes_t Y[2] = '{B_t[1:0]: '{300, -1}, default: '{0, 0}}; \
         localparam pair_t Z[2] = '{T[1:0]: 7};",
    );
    let typedef = |name: &str| match iapyx::typing::Resolver::lookup(&scope, &[name]) {
        Some(Binding::Type(ty)) => ty,
        _ => unreachable!("`{name}` is a typedef"),
    };
    // The key names the data type that `type ( T[1:0] )` names.
    assert_eq!(typedef("pair_t").to_string(), "int [1:0]");
    assert_eq!(typedef("pair_t").bit_width(), Some(64));
    assert_eq!(
        typedef("kpair_t"),
        vector(ElementType::Bit, Sign::Unsigned, &[Range::new(1, 0)])
    );
    assert_eq!(typed_sv(&scope, "A[0]"), typedef("pair_t"));
    assert_eq!(typed_sv(&scope, "S.p"), typedef("pair_t"));
    assert_eq!(typed_sv(&scope, "X[0]"), typedef("kpair_t"));
    for (expression, expected) in [
        ("A[0][1]", 5),
        ("A[0][0]", 6),
        ("A[1][1]", 5),
        ("A[1][0]", 6),
        // An index names its element first.
        ("B[0][1]", 7),
        ("B[0][0]", 8),
        ("B[1][1]", 1),
        ("B[1][0]", 2),
        // Of the keys whose type matches, the last written wins.
        ("C[0][1]", 1),
        ("C[0][0]", 2),
        ("C[1][1]", 1),
        ("C[1][0]", 2),
        ("D[0][1]", 5),
        ("D[0][0]", 6),
        ("D[1][1]", 5),
        ("D[1][0]", 6),
        // The bounds are part of the type (§6.22.1).
        ("E[0][1]", 3),
        ("E[0][0]", 4),
        ("E[1][1]", 3),
        // A key no slot takes is not read, even where its value is no
        // constant.
        ("G[0]", 1),
        ("G[1]", 1),
        ("H[0]", 0),
        ("H[1]", 0),
        ("S.p[1]", 5),
        ("S.p[0]", 6),
        ("S.q", 1),
        ("U.p[1]", 9),
        ("U.p[0]", 10),
        ("U.q", 3),
        // Reaching into an unnamed member.
        ("O.in.p[1]", 5),
        ("O.in.p[0]", 6),
        ("O.in.b", 0),
        ("O.q", 0),
        // A constant bound.
        ("W[0][1]", 5),
        ("W[1][1]", 5),
        // The conversion of each element of the key's type.
        ("X[0][1]", 1),
        ("X[0][0]", 0),
        ("X[1][1]", 1),
        ("X[1][0]", 0),
        ("Y[0][1]", 44),
        ("Y[0][0]", -1),
        // An integral value read in the type of the key takes the conversion
        // of an assignment (§10.8).
        ("Z[0][1]", 0),
        ("Z[0][0]", 7),
        ("Z[1][0]", 7),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "X[0]").to_string(), "2'b10");
}

/// A type key written with dimensions is read in the initializer of a
/// variable, typed and not evaluated, and in a local of a constant
/// function, by an initializer and by an assignment, where the nearest
/// declaration of the name is the one the key names.
#[test]
fn type_keys_written_with_dimensions_are_read_in_variables_and_constant_functions() {
    let scope = scope_of_sv(
        "typedef int T; typedef T [1:0] pair_t; \
         typedef struct { pair_t p; int q; } s_t; \
         int i; \
         pair_t V[2] = '{T[1:0]: '{i, 6}, default: '{0, 0}}; \
         s_t SV = '{T[1:0]: '{5, 6}, default: 1}; \
         pair_t W[2] = '{T[0:1]: '{1, 2}, default: '{3, 4}}; \
         function automatic int f(); \
           pair_t a[2]; a = '{T[1:0]: '{5, 6}, default: '{0, 0}}; return a[0][1] * 10 + a[1][0]; \
           endfunction \
         function automatic int g(); s_t s = '{T[1:0]: '{9, 10}, default: 1}; \
           return s.p[1] * 10 + s.p[0] + s.q; endfunction \
         function automatic int k(); pair_t a[2]; a = '{0: '{7, 8}, T[1:0]: '{1, 2}}; \
           return a[0][1] * 10 + a[1][0]; endfunction \
         typedef int slot_t; \
         function automatic int h(); typedef byte slot_t; typedef slot_t [1:0] bpair_t; \
           typedef struct { bpair_t b; int q; } local_t; \
           local_t L = '{slot_t[1:0]: '{7, 8}, default: 0}; return L.b[1] * 10 + L.b[0] + L.q; \
           endfunction \
         localparam int F = f(); localparam int G = g(); localparam int K = k(); \
         localparam int H = h();",
    );
    assert_eq!(typed_sv(&scope, "V[1]"), typed_sv(&scope, "SV.p"));
    assert_eq!(typed_sv(&scope, "W[0]"), typed_sv(&scope, "V[0]"));
    for (expression, expected) in [("F", 56), ("G", 101), ("K", 72), ("H", 78)] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
}

/// A type key written with dimensions reports what breaks a rule where it
/// is written (IEEE 1800-2017 §10.9, §6.22.1): a select that is no constant
/// range at the select, a value that cannot take the type of the key at the
/// value, and a slot left without a value at the pattern. A data type as the
/// key of a pattern for an associative array stays unsupported at the key.
#[test]
fn type_keys_written_with_dimensions_report_what_breaks_a_rule_where_it_is_written() {
    let types = "typedef int T; typedef T [1:0] pair_t; typedef struct { pair_t p; int q; } s_t; ";
    for (declarations, reported, message) in [
        (
            "localparam int A[2] = '{T[2]: 1, default: 0};",
            "[2]",
            "a range is `[msb:lsb]`",
        ),
        (
            "int n; localparam int A[2] = '{T[n:0]: 1, default: 0};",
            "n",
            "`n` is a variable",
        ),
        (
            "typedef real R; localparam int A[2] = '{R[1:0]: 1, default: 0};",
            "R[1:0]",
            "has no bits to sign or to repeat in a dimension",
        ),
        (
            "localparam int R[2] = '{5, 6}; localparam pair_t A[2] = '{T[1:0]: R, default: '{0, 0}};",
            "R",
            "`R` is a value of type `int $ [0:1]`, and this element of the assignment pattern has \
             type `int [1:0]`",
        ),
        (
            "localparam pair_t A[2] = '{T[3:0]: '{5, 6}};",
            "'{T[3:0]: '{5, 6}}",
            "the assignment pattern gives no value to element `[0][1]` of `int [1:0] $ [0:1]` and \
             has no `default`",
        ),
        (
            "localparam s_t S = '{T[1:0]: '{5, 6}};",
            "'{T[1:0]: '{5, 6}}",
            "the assignment pattern gives no value to member `q` of",
        ),
        (
            "typedef struct { int q; } only_t; localparam only_t S = '{T[1:0]: '{5, 6}};",
            "'{T[1:0]: '{5, 6}}",
            "the assignment pattern gives no value to member `q` of",
        ),
    ] {
        let source = format!("module m;\n{types}{declarations}\nendmodule\n");
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        let errors = diagnostics.errors();
        assert_eq!(
            errors.len(),
            1,
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert!(
            errors[0].message.contains(message),
            "{declarations}: {}",
            errors[0].message
        );
        assert_eq!(
            &source[errors[0].range.start.as_usize()..errors[0].range.end.as_usize()],
            reported,
            "{declarations}: {}",
            errors[0].message
        );
    }
    // In the body of a constant function the same rules hold.
    let source = format!(
        "module m;\n{types}\
         function automatic int f(); pair_t a[2]; a = '{{T[2]: 1}}; return a[0][1]; endfunction\n\
         localparam P = f();\nendmodule\n"
    );
    let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(scope.get("P").is_none());
    assert!(
        diagnostics.unsupported_constructs().is_empty(),
        "{:?}",
        diagnostics.messages()
    );
    assert_eq!(
        diagnostics.errors().len(),
        1,
        "{:?}",
        diagnostics.messages()
    );
    assert!(
        diagnostics.errors()[0]
            .message
            .contains("a range is `[msb:lsb]`"),
        "{}",
        diagnostics.errors()[0].message
    );
    // A data type as the key of a pattern for an associative array.
    let source =
        "module m;\n typedef int T; localparam int A[string] = '{T[1:0]: 1, \"x\": 2};\nendmodule\n";
    let parse = iapyx_syntax::Language::SystemVerilog.parse(source);
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(
        diagnostics.errors().is_empty(),
        "{:?}",
        diagnostics.messages()
    );
    let unsupported = diagnostics.unsupported_constructs();
    assert_eq!(unsupported.len(), 1, "{:?}", diagnostics.messages());
    assert!(
        unsupported[0]
            .message
            .contains("a data type as the key of an entry of an assignment pattern for an"),
        "{}",
        unsupported[0].message
    );
    assert_eq!(
        &source[unsupported[0].range.start.as_usize()..unsupported[0].range.end.as_usize()],
        "T[1:0]"
    );
}

#[test]
fn array_pattern_defaults_convert_to_whole_elements() {
    let scope = scope_of_sv(
        "typedef struct packed { logic [3:0] h, l; } octet_t;
         localparam octet_t B[2] = '{default: 8'ha5};
         typedef logic [1:0][3:0] pair_t;
         localparam pair_t C[2] = '{0: 8'h12, default: 8'ha5};
         typedef int row_t[1:0];
         localparam int R[4:5] = '{10, 20};
         localparam row_t A[2] = '{default: R};
         localparam row_t D[2] = '{byte: 7, default: R};
         typedef struct packed { byte h, l; } word_t;
         localparam word_t W = 16'ha55a;
         localparam word_t E[2] = '{shortint: 7, default: W};",
    );
    for (expression, expected) in [
        ("B[0]", 0xa5),
        ("B[1].h", 0xa),
        ("C[0]", 0x12),
        ("C[1]", 0xa5),
        ("C[1][0]", 0x5),
        ("A[0][1]", 10),
        ("A[1][0]", 20),
        ("D[0][1]", 10),
        ("E[1]", 0xa55a),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
}

/// A type key matches an element of an aggregate type as that whole type
/// when it does, and otherwise reaches into its elements: an element no
/// entry names takes, part by part, the last type key of each part's type,
/// else the `default` (IEEE 1800-2017 §10.9.2).
#[test]
fn array_type_keys_match_aggregate_elements_as_a_whole() {
    let rows = "localparam int R[2] = '{1, 2}; typedef int row_t[2]; ";
    let scope = scope_of_sv(&format!(
        "{rows}localparam int F[2] = '{{3, 4}}; \
         localparam int A[2][2] = '{{int: 7, row_t: R, default: F}}; \
         localparam int B[2][2] = '{{row_t: R, 0: R}}; \
         localparam int C[2][2] = '{{1: R, row_t: R}}; \
         localparam int D[2][2] = '{{int: 7, 0: R, 1: R, default: F}};"
    ));
    for expression in ["A", "B", "C", "D"] {
        assert_eq!(
            eval_sv(&scope, &format!("{expression}[1][1]")).to_i128(),
            Some(2),
            "{expression}"
        );
    }
}

/// A type key and a `default` reach into the elements of an unnamed element
/// of an array pattern, at every depth: each part takes the last type key of
/// its type, else the `default`, and a type key no part takes is not read
/// (IEEE 1800-2017 §10.9.2).
#[test]
fn type_keys_and_defaults_reach_into_unnamed_array_elements() {
    let rows = "localparam int R[2] = '{1, 2}; int i; ";
    let scope = scope_of_sv(&format!(
        "{rows}localparam int A[2][2] = '{{int: 7, default: 0}}; \
         localparam int B[2][2] = '{{int: 7, byte: 1, default: 3}}; \
         localparam int C[2][2] = '{{default: 7}}; \
         localparam int D[2][2] = '{{0: R, default: 7}}; \
         localparam int E[2][2] = '{{0: R, int: 7}}; \
         localparam int F[2][3] = '{{int: 7}}; \
         localparam int G[2][2][2] = '{{default: 7}}; \
         localparam int H[2][2][2] = '{{1: '{{int: 1}}, int: 7}}; \
         localparam int I[2][2] = '{{0: R, 1: R, int: i}};"
    ));
    for (expression, expected) in [
        ("A[0][0]", 7),
        ("A[1][1]", 7),
        ("B[0][1]", 7),
        ("B[1][0]", 7),
        ("C[0][0]", 7),
        ("C[1][1]", 7),
        ("D[0][1]", 2),
        ("D[1][0]", 7),
        ("D[1][1]", 7),
        ("E[0][1]", 2),
        ("E[1][1]", 7),
        ("F[1][2]", 7),
        ("G[1][1][1]", 7),
        ("H[0][1][0]", 7),
        ("H[1][0][1]", 1),
        ("H[1][1][1]", 1),
        ("I[0][1]", 2),
        ("I[1][0]", 1),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
}

/// A type key reaches into the members of a packed element of an array
/// pattern too, and the parts read are assembled into the packed value
/// (IEEE 1800-2017 §10.9.2).
#[test]
fn type_keys_reach_into_packed_elements_of_array_patterns() {
    for (declarations, construct, first, last) in [
        (
            "typedef struct packed { byte h, l; } word_t;",
            "'{byte: 1, default: '0}",
            0x0101,
            0x0101,
        ),
        (
            "typedef logic [3:0] nibble_t; typedef logic [1:0][3:0] word_t;",
            "'{nibble_t: 1, 0: 8'ha5, default: '0}",
            0xa5,
            0x11,
        ),
        (
            "typedef byte byte_t; typedef byte_t [1:0] word_t;",
            "'{byte_t: 1, default: '0}",
            0x0101,
            0x0101,
        ),
        (
            "typedef struct packed { byte h, l; } pair_t; typedef struct packed { pair_t p; bit flag; } word_t;",
            "'{byte: 1, default: '0}",
            0x202,
            0x202,
        ),
        (
            "typedef struct packed { byte h, l; } word_t;",
            "'{default: 8'h12, 0: 8'ha5}",
            0xa5,
            0x12,
        ),
    ] {
        let scope = scope_of_sv(&format!(
            "{declarations}localparam word_t A[2] = {construct};"
        ));
        for (expression, expected) in [("A[0]", first), ("A[1]", last)] {
            assert_eq!(
                eval_sv(&scope, expression).to_i128(),
                Some(expected),
                "{declarations} {construct}: {expression}"
            );
        }
    }
    // A row of another range is not of the element's type: its elements take
    // the type key.
    let scope = scope_of_sv(
        "typedef int word_t[1:0]; localparam int R[4:5] = '{10, 20};          localparam word_t A[2] = '{int: 7, default: R};          localparam word_t B[2] = '{default: R};",
    );
    for (expression, expected) in [
        ("A[0][1]", 7),
        ("A[1][0]", 7),
        ("B[0][0]", 20),
        ("B[1][1]", 10),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    let scope = scope_of_sv(
        "typedef struct packed { byte h, l; } word_t;
         localparam word_t A[2] = '{byte: 1, default: '0};",
    );
    for expression in ["A[1].h", "A[1].l"] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(1),
            "{expression}"
        );
    }
    // An element of a signed packed vector is unsigned, so only the unsigned
    // key matches it (IEEE 1800-2017 §11.5.1, §6.22.1).
    let scope = scope_of_sv(
        "typedef logic [3:0] u4; typedef logic signed [3:0] s4; \
         typedef logic signed [1:0][3:0] word_t; \
         localparam word_t A[1] = '{u4: 1, s4: 2, default: '0};",
    );
    assert_eq!(eval_sv(&scope, "A[0]").to_i128(), Some(0x11));
    // Once the walk reaches a struct below an array, the struct's own rule
    // applies: a scalar default fills every member of the packed member.
    let scope = scope_of_sv(
        "typedef struct packed { byte h, l; } pair_t; \
         typedef struct { pair_t p; } outer_t; \
         localparam outer_t rows[1] = '{default: 1}; \
         localparam outer_t one = '{default: 1};",
    );
    for expression in ["rows[0].p", "one.p"] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(0x0101),
            "{expression}"
        );
    }
}

/// A type key and a `default` reach into a member of aggregate type that no
/// entry names, at every depth: each part takes the last type key of its
/// type, else the `default`, which a part of another type takes with its
/// conversion (IEEE 1800-2017 §10.9.2).
#[test]
fn type_keys_and_defaults_reach_into_unnamed_struct_members() {
    let scope = scope_of_sv(
        "typedef struct { int x; byte y; } inner_t; \
         typedef struct { inner_t a; byte b; } outer_t; \
         localparam outer_t S = '{int: 7, default: 0}; \
         localparam outer_t T = '{int: 7, byte: 3}; \
         localparam outer_t U = '{default: 7}; \
         localparam outer_t V = '{a: '{x: 1, default: 2}, default: 3}; \
         localparam outer_t W = '{int: 7, int: 8, byte: 3, default: 0}; \
         typedef struct { inner_t inner; int k; } deep_t; \
         localparam deep_t X = '{default: 7}; \
         localparam deep_t Y = '{int: 1, byte: 2, default: 3}; \
         localparam inner_t N[2] = '{int: 5, default: 6}; \
         localparam inner_t M[2] = '{1: '{default: 4}, default: 8}; \
         typedef struct { int c[2]; byte b; } arr_t; \
         localparam arr_t Q = '{int: 7, default: 0}; \
         localparam arr_t P = '{int: 7, byte: 3}; \
         typedef struct { real r; int i; } real_t; \
         localparam real_t R = '{int: 1, default: 2.5}; \
         localparam real_t R2 = '{default: 2.5}; \
         typedef struct packed { byte h, l; } word_t; \
         typedef struct { byte tag; word_t w; } both_t; \
         localparam both_t B = '{byte: 1, default: '0};",
    );
    for (expression, expected) in [
        ("S.a.x", 7),
        ("S.a.y", 0),
        ("S.b", 0),
        ("T.a.x", 7),
        ("T.a.y", 3),
        ("T.b", 3),
        ("U.a.x", 7),
        ("U.a.y", 7),
        ("U.b", 7),
        ("V.a.x", 1),
        ("V.a.y", 2),
        ("V.b", 3),
        ("W.a.x", 8),
        ("W.a.y", 3),
        ("W.b", 3),
        ("X.inner.x", 7),
        ("X.inner.y", 7),
        ("X.k", 7),
        ("Y.inner.x", 1),
        ("Y.inner.y", 2),
        ("Y.k", 1),
        ("N[0].x", 5),
        ("N[0].y", 6),
        ("N[1].y", 6),
        ("M[0].x", 8),
        ("M[0].y", 8),
        ("M[1].x", 4),
        ("M[1].y", 4),
        ("Q.c[0]", 7),
        ("Q.c[1]", 7),
        ("Q.b", 0),
        ("P.c[0]", 7),
        ("P.c[1]", 7),
        ("P.b", 3),
        ("B.tag", 1),
        ("B.w", 0x0101),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    for (expression, expected) in [("R.r", 2.5), ("R2.r", 2.5)] {
        assert_eq!(eval_sv(&scope, expression).as_real(), Some(expected));
    }
    for (expression, expected) in [("R.i", 1), ("R2.i", 3)] {
        assert_eq!(eval_sv(&scope, expression).to_i128(), Some(expected));
    }
}

#[test]
fn recursive_pattern_defaults_check_distinct_enum_declarations_in_either_order() {
    for fields in ["first_t a; second_t b;", "second_t b; first_t a;"] {
        let source = format!(
            "module m;
             typedef enum {{ Idle }} first_t;
             localparam first_t C = Idle;
             function automatic int f();
               typedef enum {{ Idle }} second_t;
               typedef struct {{ {fields} }} pair_t;
               typedef struct {{ pair_t pair; }} wrapper_t;
               wrapper_t w = '{{default: C}};
               return w.pair.b;
             endfunction
             localparam int R = f();
             endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let errors = diagnostics.errors();
        assert_eq!(errors.len(), 1, "{fields}: {:?}", diagnostics.messages());
        let error = &errors[0];
        assert!(error
            .message
            .contains("this element of the assignment pattern has type"));
        assert_eq!(error.range.start.as_usize(), source.find("C}").unwrap());
        assert_eq!(
            &source[error.range.start.as_usize()..error.range.end.as_usize()],
            "C"
        );
    }
}

#[test]
fn recursive_pattern_entries_share_one_call_across_direct_and_nested_members() {
    let scope = scope_of_sv(
        "function automatic int f(); return 7; endfunction
         typedef struct { int x, y; } pair_t;
         struct { pair_t pair; int z; } target;",
    );
    let target = typed_sv(&scope, "target");
    let seven = Value::int(7, 32, Sign::Signed);
    let expected = Value::Struct(vec![
        Value::Struct(vec![seven.clone(), seven.clone()]),
        seven,
    ]);
    for pattern in ["'{int: f()}", "'{default: f()}"] {
        let mut diagnostics = Diagnostics::new();
        let options = Options {
            max_steps: 1,
            ..Options::default()
        };
        let mut evaluator = Evaluator::with_options(&scope, &mut diagnostics, options);
        let value = evaluator.evaluate(&expr_sv(pattern), Some(&target));
        assert_eq!(
            value.as_ref(),
            Some(&expected),
            "{pattern}: {:?}",
            diagnostics.messages()
        );
    }
}

#[test]
fn recursive_pattern_entries_charge_each_direct_and_nested_string_copy() {
    let bytes = "x".repeat(43_691);
    let scope = scope_of_sv(&format!(
        "localparam string S = \"{bytes}\"; struct {{ string nested[2]; string direct; }} target;"
    ));
    let target = typed_sv(&scope, "target");
    for pattern in ["'{default: S}", "'{string: S}"] {
        let expr = expr_sv(pattern);
        let mut diagnostics = Diagnostics::new();
        let mut evaluator = Evaluator::new(&scope, &mut diagnostics);
        assert_eq!(evaluator.evaluate(&expr, Some(&target)), None, "{pattern}");
        assert_eq!(
            diagnostics.messages(),
            ["the constant would be 1048584 bits wide: the widest a value may be is 1048576"],
            "{pattern}"
        );
        assert_eq!(diagnostics.errors()[0].range, expr.text_range());
    }
}

#[test]
fn recursive_pattern_type_keys_use_the_indexed_sign_of_integer_atoms() {
    let scope = scope_of_sv(
        "typedef int unsigned u;
         localparam int [1:0] A[1] = '{int: 1, u: 2};
         localparam int [1:0][1:0] B[1] = '{int: 1, u: 2};",
    );
    for element in ["A[0][0]", "B[0][0][0]"] {
        assert_eq!(typed_sv(&scope, element).sign(), Some(Sign::Unsigned));
        assert_eq!(eval_sv(&scope, element).to_i128(), Some(2), "{element}");
    }
}

/// A type key and a `default` reach into an unnamed aggregate slot of a
/// local of a constant function as they do in a local parameter.
#[test]
fn a_constant_function_reads_keys_that_reach_into_aggregate_locals() {
    let types = "typedef struct { int x; byte y; } inner_t;
                 typedef struct { inner_t a; byte b; } outer_t; ";
    for (body, expected) in [
        (
            "outer_t S = '{int: 7, default: 0}; return S.a.x * 10 + S.a.y + S.b;",
            70,
        ),
        (
            "outer_t S = '{int: 7, byte: 3}; return S.a.x * 100 + S.a.y * 10 + S.b;",
            733,
        ),
        ("int A[2][2]; A = '{default: 7}; return A[1][1];", 7),
        ("int A[2][2]; A = '{int: 7}; return A[1][0];", 7),
    ] {
        let scope = scope_of_sv(&format!(
            "{types}function automatic int f(); {body} endfunction"
        ));
        assert_eq!(eval_sv(&scope, "f()").to_i128(), Some(expected), "{body}");
    }
}

/// A part of an unnamed aggregate slot that no type key gives a value to is
/// one error at the pattern, naming the first part in the order of the
/// declaration; a value read inside the slot is an error at the value; and
/// a type key no part takes is not read (IEEE 1800-2017 §10.9.2).
#[test]
fn keys_that_reach_into_aggregate_slots_report_missing_parts_at_the_pattern() {
    let types = "typedef struct { int x; byte y; } inner_t; ";
    for (declarations, reported, message) in [
        (
            "typedef struct { inner_t a; } only_t; localparam only_t S = '{int: 7};",
            "'{int: 7}",
            "the assignment pattern gives no value to member `a.y` of `struct { struct { int x, byte y } a }` and has no `default`",
        ),
        (
            "typedef struct { inner_t a; int b; } outer_t; localparam outer_t S = '{int: 7};",
            "'{int: 7}",
            "the assignment pattern gives no value to member `a.y` of `struct { struct { int x, byte y } a, int b }` and has no `default`",
        ),
        (
            "typedef struct { byte b; inner_t a; } outer_t; localparam outer_t S = '{int: 7};",
            "'{int: 7}",
            "the assignment pattern gives no value to member `b` of `struct { byte b, struct { int x, byte y } a }` and has no `default`",
        ),
        (
            "typedef struct { inner_t a[2]; int b; } outer_t; localparam outer_t S = '{int: 7};",
            "'{int: 7}",
            "the assignment pattern gives no value to member `a[0].y` of `struct { struct { int x, byte y } $ [0:1] a, int b }` and has no `default`",
        ),
        (
            "localparam byte A[2][2] = '{int: 7};",
            "'{int: 7}",
            "the assignment pattern gives no value to element `[0][0]` of `",
        ),
        (
            "localparam byte A[4:3][7:6] = '{int: 7};",
            "'{int: 7}",
            "the assignment pattern gives no value to element `[4][7]` of `",
        ),
        (
            "typedef struct { byte b; } leaf_t; typedef struct { leaf_t ready; real missing; } mid_t; typedef struct { mid_t a; } outer_t; localparam leaf_t L = '{b: 1}; localparam outer_t S = '{leaf_t: L};",
            "'{leaf_t: L}",
            "the assignment pattern gives no value to member `a.missing` of `",
        ),
        (
            "typedef struct { inner_t a; byte b; } outer_t; localparam outer_t S = '{int: Z, default: 0};",
            "Z",
            "`Z` is not a name this scope knows",
        ),
        (
            "typedef struct { inner_t a; byte b; } outer_t; int i; localparam outer_t S = '{int: i, default: 0};",
            "i",
            "`i` is a variable",
        ),
        (
            "typedef struct { inner_t a; byte b; } outer_t; localparam outer_t S = '{byte: 1, default: nosuch};",
            "nosuch",
            "`nosuch` is not a name this scope knows",
        ),
        (
            "typedef struct { int c[2]; byte b; } arr_t; localparam arr_t S = '{c: '{1, 2}, int: 1};",
            "'{c: '{1, 2}, int: 1}",
            "the assignment pattern gives no value to member `b` of `struct { int $ [0:1] c, byte b }` and has no `default`",
        ),
    ] {
        let source = format!("module m;\n{types}{declarations}\nendmodule\n");
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let errors = diagnostics.errors();
        assert_eq!(
            errors.len(),
            1,
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert!(
            errors[0].message.contains(message),
            "{declarations}: {}",
            errors[0].message
        );
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert_eq!(
            &source[errors[0].range.start.as_usize()..errors[0].range.end.as_usize()],
            reported,
            "{declarations}: {}",
            errors[0].message
        );
    }
    // A type key no part takes is not read, and the same errors are
    // reported in the body of a constant function.
    let outer = "typedef struct { inner_t a; byte b; } outer_t; ";
    let scope = scope_of_sv(&format!(
        "{types}localparam int R[2] = '{{1, 2}}; int i; \
         localparam int A[2][2] = '{{0: R, 1: R, int: i}};"
    ));
    for (expression, expected) in [("A[0][0]", 1), ("A[1][1]", 2)] {
        assert_eq!(eval_sv(&scope, expression).to_i128(), Some(expected));
    }
    for (body, message) in [
        (
            "outer_t S; S = '{int: 7}; return S.a.x;",
            "gives no value to member `a.y` of `struct { struct { int x, byte y } a, byte b }` and has no `default`",
        ),
        (
            "outer_t S; S = '{int: Z, default: 0}; return S.a.x;",
            "`Z` is not a name this scope knows",
        ),
    ] {
        let source = format!(
            "module m;\n{types}{outer}function automatic int f(); {body} endfunction\nlocalparam P = f();\nendmodule\n"
        );
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{body}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(scope.get("P").is_none(), "{body}");
        assert_eq!(
            diagnostics.errors().len(),
            1,
            "{body}: {:?}",
            diagnostics.messages()
        );
        assert!(
            diagnostics.errors()[0].message.contains(message),
            "{body}: {}",
            diagnostics.errors()[0].message
        );
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{body}: {:?}",
            diagnostics.messages()
        );
    }
}

/// A default of exactly the type of an unnamed slot initializes the whole
/// slot, even when a type key matches inside it (IEEE 1800-2017 §10.9.2).
/// Slang 12.2.0 and Verilator 5.054 read the same values.
#[test]
fn an_exactly_typed_default_takes_a_whole_slot_that_a_type_key_reaches_into() {
    let scope = scope_of_sv(
        "typedef struct packed { byte h, l; } word_t; localparam word_t W = 16'hbeef; \
         typedef struct { word_t w; } only_t; \
         typedef struct { byte tag; word_t w; } both_t; \
         localparam only_t A = '{byte: 1, default: W}; \
         localparam both_t B = '{byte: 1, default: W}; \
         localparam word_t C[2] = '{byte: 1, default: W}; \
         typedef int row_t[2]; localparam row_t R = '{10, 20}; \
         localparam row_t D[2] = '{int: 7, default: R};",
    );
    for (expr, expected) in [
        ("A.w", 0xbeef),
        ("B.tag", 1),
        ("B.w", 0xbeef),
        ("C[0]", 0xbeef),
        ("C[1]", 0xbeef),
        ("D[0][1]", 20),
        ("D[1][0]", 10),
    ] {
        assert_eq!(eval_sv(&scope, expr).to_i128(), Some(expected), "{expr}");
    }
}

/// Of the entries of a keyed pattern that break a rule, the first in the
/// order they are written is the one reported, for an array and for a
/// struct alike: the key of an entry is read before its value, and a value
/// before the next entry.
#[test]
fn keyed_assignment_patterns_report_the_first_entry_that_breaks_a_rule() {
    for (declarations, reported, before, message) in [
        (
            "localparam int A[2] = '{0: 1, 0: Z, default: 0};",
            "0",
            "{0: 1, ",
            "two entries of the assignment pattern give a value to element `0` of `int $ [0:1]`",
        ),
        (
            "localparam s_t S = '{a: 1, a: Z, default: 0};",
            "a",
            "{a: 1, ",
            "two entries of the assignment pattern give a value to member `a` of `struct { int a, byte b, logic [7:0] c }`",
        ),
        (
            "localparam int A[2] = '{0: Z, default: 1, default: 2};",
            "Z",
            "{0: ",
            "`Z` is a value of type `int $ [0:1]`, and this element of the assignment pattern has type `int`",
        ),
        (
            "localparam s_t S = '{a: Z, default: 1, default: 2};",
            "Z",
            "{a: ",
            "`Z` is a value of type `int $ [0:1]`, and this element of the assignment pattern has type `int`",
        ),
        (
            "localparam int A[2] = '{default: 1, default: 2, 0: Z};",
            "default: 2",
            "{default: 1, ",
            "the assignment pattern has a `default` entry already",
        ),
        (
            "localparam s_t S = '{default: 1, default: 2, a: Z};",
            "default: 2",
            "{default: 1, ",
            "the assignment pattern has a `default` entry already",
        ),
    ] {
        let source = format!(
            "module m;\ntypedef struct {{ int a; byte b; logic [7:0] c; }} s_t;\n\
             localparam int Z[2] = '{{1, 2}};\n{declarations}\nendmodule\n"
        );
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let errors = diagnostics.errors();
        assert_eq!(
            errors.len(),
            1,
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert!(
            errors[0].message.contains(message),
            "{declarations}: {}",
            errors[0].message
        );
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        let start = errors[0].range.start.as_usize();
        let end = errors[0].range.end.as_usize();
        assert_eq!(
            &source[start..end],
            reported,
            "{declarations}: {}",
            errors[0].message
        );
        assert!(
            source[..start].ends_with(before),
            "{declarations}: the entry at `{reported}` does not follow `{before}`"
        );
        assert!(scope.get("A").is_none() && scope.get("S").is_none(), "{declarations}");
    }
}

/// The bytes of the strings an explicit entry gives a slot are charged as
/// its value is read, before the next entry is: for an array and for a
/// struct alike, a constant an entry makes too wide is an error at the
/// pattern, and a later entry of the wrong type is not reported.
#[test]
fn keyed_assignment_patterns_charge_an_entry_before_the_next_is_read() {
    let bytes = "x".repeat(2048);
    let strings = (0..64)
        .map(|index| format!("string m{index}; "))
        .collect::<String>();
    for (declarations, reported, message) in [
        // `Row` holds 2^20 bits of strings, one byte of each included in
        // its declared width; an entry that gives it to one of two
        // elements adds 16376 bits for each of its 64 strings.
        (
            "localparam a_t A[2] = '{0: Row, 1: 1.5};".to_owned(),
            "'{0: Row, 1: 1.5}",
            "the constant would be 1049088 bits wide",
        ),
        (
            "localparam a_t A[2] = '{1: 1.5, 0: Row};".to_owned(),
            "1.5",
            "`1.5` is a value of type `real`, and this element of the assignment pattern has type",
        ),
        (
            "typedef struct { a_t r0; a_t r1; } b_t; localparam b_t B = '{r0: Row, r1: 1.5};"
                .to_owned(),
            "'{r0: Row, r1: 1.5}",
            "the constant would be 1049088 bits wide",
        ),
        (
            "typedef struct { a_t r0; a_t r1; } b_t; localparam b_t B = '{r1: 1.5, r0: Row};"
                .to_owned(),
            "1.5",
            "`1.5` is a value of type `real`, and this element of the assignment pattern has type",
        ),
    ] {
        let source = format!(
            "module m;\nlocalparam string S = \"{bytes}\";\n\
             typedef struct {{ {strings} }} a_t;\nlocalparam a_t Row = '{{default: S}};\n\
             {declarations}\nendmodule\n"
        );
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let errors = diagnostics.errors();
        assert_eq!(
            errors.len(),
            1,
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert!(
            errors[0].message.contains(message),
            "{declarations}: {}",
            errors[0].message
        );
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert_eq!(
            &source[errors[0].range.start.as_usize()..errors[0].range.end.as_usize()],
            reported,
            "{declarations}: {}",
            errors[0].message
        );
        assert!(
            scope.get("A").is_none() && scope.get("B").is_none(),
            "{declarations}"
        );
    }
}

/// A `default` that no element takes is typed all the same, for an array;
/// one that no member takes is not read at all, for a struct.
#[test]
fn an_unused_default_is_typed_for_an_array_and_not_read_for_a_struct() {
    for (declarations, reported, message) in [
        (
            "localparam string S[1] = '{0: \"a\", default: 1.5};",
            "1.5",
            "`1.5` is a value of type `real`, and this element of the assignment pattern has type `string`",
        ),
        (
            "string V[1] = '{0: \"a\", default: 1.5};",
            "1.5",
            "`1.5` is a value of type `real`, and this element of the assignment pattern has type `string`",
        ),
        (
            "localparam int A[1] = '{0: 9, default: Z};",
            "Z",
            "`Z` is a value of type `int $ [0:1]`, and this element of the assignment pattern has type `int`",
        ),
    ] {
        let source = format!(
            "module m;\nlocalparam int Z[2] = '{{1, 2}};\n{declarations}\nendmodule\n"
        );
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let errors = diagnostics.errors();
        assert_eq!(
            errors.len(),
            1,
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert!(
            errors[0].message.contains(message),
            "{declarations}: {}",
            errors[0].message
        );
        assert_eq!(
            &source[errors[0].range.start.as_usize()..errors[0].range.end.as_usize()],
            reported,
            "{declarations}: {}",
            errors[0].message
        );
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{declarations}: {:?}",
            diagnostics.messages()
        );
    }
    let declarations = "module m;\ntypedef struct { int a; byte b; logic [7:0] c; } s_t;\n\
                        localparam int Z[2] = '{1, 2};\n\
                        localparam s_t S = '{a: 1, b: 2, c: 3, default: Z};\n\
                        s_t V = '{a: 1, b: 2, c: 3, default: Z};\nendmodule\n";
    let parse = iapyx_syntax::Language::SystemVerilog.parse(declarations);
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(
        diagnostics.messages().is_empty(),
        "{:?}",
        diagnostics.messages()
    );
    assert_eq!(
        eval_sv(&scope, "S.a * 100 + S.b * 10 + S.c").to_i128(),
        Some(123)
    );
    assert_eq!(typed_sv(&scope, "V.c"), DataType::vector(8, Sign::Unsigned));
}

/// Of what a pattern writes that is not read or is wrong, the first of
/// these is reported: the form of the keys, then the count of a positional
/// pattern, the count of each of its replications first, or the entries of a
/// keyed one, and only then a pattern of its own, in the order its entries
/// are written.
#[test]
fn the_forms_of_an_assignment_pattern_are_reported_before_its_entries() {
    for (declarations, construct, message) in [
        (
            "localparam int A[2] = '{0: '{1}, 2};",
            "2",
            "an assignment pattern that mixes values with no key and entries with a key",
        ),
        (
            "localparam int A[2] = '{int: '{1}, 2};",
            "2",
            "an assignment pattern that mixes values with no key and entries with a key",
        ),
        (
            "localparam int A[2] = '{0: 1, 2{3}};",
            "2{3}",
            "an assignment pattern that mixes values with no key and entries with a key",
        ),
        (
            "typedef struct { int a; byte b; } s_t; localparam s_t S = '{1, byte: '{2}};",
            "byte: '{2}",
            "an assignment pattern that mixes values with no key and entries with a key",
        ),
        (
            "localparam int A[2] = '{2{1}, '{3, 4}};",
            "'{2{1}, '{3, 4}}",
            "the assignment pattern has 3 values, and `int $ [0:1]` has 2 elements",
        ),
        (
            "localparam int A[2] = '{int: '{1}, default: 0};",
            "'{1}",
            "the assignment pattern has 1 value, and `int` has 32 elements",
        ),
        (
            "localparam int A[2] = '{0: '{1}, 2: 3};",
            "'{1}",
            "the assignment pattern has 1 value, and `int` has 32 elements",
        ),
        (
            "localparam int A[2] = '{0: '{1}, default: 0};",
            "'{1}",
            "the assignment pattern has 1 value, and `int` has 32 elements",
        ),
        (
            "localparam int A[2] = '{2, 3, '{1}};",
            "'{2, 3, '{1}}",
            "the assignment pattern has 3 values, and `int $ [0:1]` has 2 elements",
        ),
        (
            "localparam int A[2][2] = '{'{1, 2}, '{3, 4}, '{5, 6}};",
            "'{'{1, 2}, '{3, 4}, '{5, 6}}",
            "the assignment pattern has 3 values",
        ),
        (
            "typedef struct { int a; int b[2]; } s_t; localparam s_t S = '{1, '{2, 3}, 4};",
            "'{1, '{2, 3}, 4}",
            "the assignment pattern has 3 values, and `struct { int a, int $ [0:1] b }` has 2 members",
        ),
        (
            "typedef struct { int a; int b[2]; } s_t; localparam s_t S = '{b: '{2, 3}, c: 1, default: 0};",
            "c",
            "`c` does not name a member of `struct { int a, int $ [0:1] b }`",
        ),
        (
            "typedef struct { int a; int b[2]; } s_t; localparam s_t S = '{b: '{2, 3}, a: 1, default: 2, default: 3};",
            "default: 3",
            "the assignment pattern has a `default` entry already",
        ),
        (
            "typedef struct { int a; int b[2]; } s_t; localparam s_t S = '{b: '{2, 3, 4}, c: 1};",
            "'{2, 3, 4}",
            "the assignment pattern has 3 values, and `int $ [0:1]` has 2 elements",
        ),
    ] {
        let source = format!("module m;\n{declarations}\nendmodule\n");
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert_eq!(
            diagnostics.messages().len(),
            1,
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        let reported = &diagnostics.all()[0];
        assert!(
            reported.message.contains(message),
            "{declarations}: {}",
            reported.message
        );
        assert_eq!(
            &source[reported.range.start.as_usize()..reported.range.end.as_usize()],
            construct,
            "{declarations}: the range is not `{construct}`: {}",
            reported.message
        );
    }
}

/// An assignment pattern written as the value of an entry of an assignment
/// pattern has the type of the element the entry gives a value to, and
/// gives that element its values part by part (IEEE 1800-2017 §10.9.2). A
/// multidimensional fixed-size unpacked array takes one pattern per element
/// of its first dimension, each typed by the remaining dimensions, whichever
/// way the ranges run and through a typedef; a value inside the nested
/// pattern takes the conversion of its declared type.
#[test]
fn nested_assignment_patterns_of_array_constants() {
    let scope = scope_of_sv(
        "localparam int A[2][2] = '{'{1, 2}, '{3, 4}}; \
         localparam int B[1:0][3:2] = '{'{1, 2}, '{3, 4}}; \
         localparam int E[3:4][5:6] = '{'{1, 2}, '{3, 4}}; \
         localparam int C[2][2][2] = '{'{'{1, 2}, '{3, 4}}, '{'{5, 6}, '{7, 8}}}; \
         typedef int row_t[2]; localparam row_t D[2] = '{'{1, 2}, '{3, 4}}; \
         localparam byte F[2][2] = '{'{300, -1}, '{2, 3}}; \
         localparam logic [3:0] G[2][2] = '{'{'1, 'z}, '{'z, 4'h5}}; \
         localparam string S[2][2] = '{'{\"ab\", \"c\"}, '{\"\", \"de\"}}; \
         localparam real R[2][2] = '{'{1, 2.5}, '{3, 4}}; \
         localparam int P[2][2] = '{('{1, 2}), '{3, 4}};",
    );
    for (expression, expected) in [
        ("A[0][0]", 1),
        ("A[0][1]", 2),
        ("A[1][0]", 3),
        ("A[1][1]", 4),
        ("B[1][3]", 1),
        ("B[1][2]", 2),
        ("B[0][3]", 3),
        ("B[0][2]", 4),
        ("E[3][5]", 1),
        ("E[3][6]", 2),
        ("E[4][5]", 3),
        ("E[4][6]", 4),
        ("C[0][0][0]", 1),
        ("C[0][1][1]", 4),
        ("C[1][0][1]", 6),
        ("C[1][1][1]", 8),
        ("D[1][0]", 3),
        ("D[0][1]", 2),
        ("F[0][0]", 44),
        ("F[0][1]", -1),
        ("F[1][1]", 3),
        ("P[1][0]", 3),
        ("P[0][1]", 2),
        ("A[1][0] + B[0][2] + E[4][6]", 11),
        ("A[1][1] * C[1][1][1]", 32),
        ("$size(A, 2)", 2),
        ("$left(B, 2)", 3),
        ("$right(E, 1)", 4),
        ("$bits(C)", 256),
        ("$bits(F)", 32),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "G[0][0]").to_string(), "4'b1111");
    assert_eq!(eval_sv(&scope, "G[0][1]").to_string(), "4'bzzzz");
    assert_eq!(eval_sv(&scope, "G[1][0]").to_string(), "4'bzzzz");
    assert_eq!(eval_sv(&scope, "G[1][1]").to_string(), "4'b0101");
    assert_eq!(eval_sv(&scope, "S[0][0]").as_str(), Some("ab"));
    assert_eq!(eval_sv(&scope, "S[0][1]").as_str(), Some("c"));
    assert_eq!(eval_sv(&scope, "S[1][1]").as_str(), Some("de"));
    assert_eq!(eval_sv(&scope, "R[0][1]"), Value::real(2.5));
    assert_eq!(eval_sv(&scope, "R[1][1]"), Value::real(4.0));
    let (one, two, three, four) = (
        Value::int(1, 32, Sign::Signed),
        Value::int(2, 32, Sign::Signed),
        Value::int(3, 32, Sign::Signed),
        Value::int(4, 32, Sign::Signed),
    );
    // An aggregate prints as the pattern that writes it, nested.
    assert_eq!(
        eval_sv(&scope, "A[1]").to_string(),
        format!("'{{{three}, {four}}}")
    );
    assert_eq!(
        eval_sv(&scope, "A").to_string(),
        format!("'{{'{{{one}, {two}}}, '{{{three}, {four}}}}}")
    );
    assert_eq!(
        eval_sv(&scope, "S").to_string(),
        "'{'{\"ab\", \"c\"}, '{\"\", \"de\"}}"
    );
    // A row of a declared two-dimensional array and an element of an array
    // of a typedef have the same type.
    assert_eq!(typed_sv(&scope, "A[1]"), typed_sv(&scope, "D[0]"));
    assert_eq!(
        typed_sv(&scope, "F[0][1]"),
        vector(ElementType::Byte, Sign::Signed, &[])
    );
    assert_eq!(
        typed_sv(&scope, "G[1][0]"),
        DataType::vector(4, Sign::Unsigned)
    );
    assert_eq!(typed_sv(&scope, "S[0][0]"), DataType::String);
    assert_eq!(typed_sv(&scope, "R[0][0]"), DataType::real());
}

/// Count the strings from both rows toward the enclosing pattern's limit.
#[test]
fn positional_assignment_patterns_count_nested_string_payloads() {
    // Four strings of 32 KiB each fill the 2^20-bit budget. With one extra
    // byte in the second row, each row still fits on its own.
    let bytes = "x".repeat(32 * 1024);
    let scope = scope_of_sv(&format!(
        "localparam string S = \"{bytes}\", T = \"{bytes}x\";\n\
         typedef string row_t[2];\n\
         typedef struct {{ row_t first; row_t second; }} record_t;\n\
         string A[2][2]; record_t R;"
    ));
    let at_limit = expr_sv("'{'{S, S}, '{S, S}}");
    let over_limit = expr_sv("'{'{S, S}, '{S, T}}");
    for name in ["A", "R"] {
        let target = typed_sv(&scope, name);
        let mut diagnostics = Diagnostics::new();
        let mut evaluator = Evaluator::new(&scope, &mut diagnostics);
        assert!(
            evaluator.evaluate(&at_limit, Some(&target)).is_some(),
            "{name}"
        );
        assert!(
            evaluator.evaluate(&over_limit, Some(&target)).is_none(),
            "{name}"
        );
        assert_eq!(
            diagnostics.messages(),
            ["the constant would be 1048584 bits wide: the widest a value may be is 1048576"],
            "{name}"
        );
        assert_eq!(diagnostics.errors()[0].range, over_limit.text_range());
    }
}

/// An unpacked struct whose member is an aggregate takes a pattern for that
/// member, by position or by name, and so does an element of an array of
/// structs. A keyed entry and a `default` take a pattern of the type of the
/// slots they fill. The same initializers give a local of a constant
/// function its value, in its declaration and in an assignment of the whole
/// aggregate (IEEE 1800-2017 §10.9.2, §13.4).
#[test]
fn nested_assignment_patterns_of_struct_constants() {
    let scope = scope_of_sv(
        "typedef struct { int a; byte b; } s_t; \
         localparam s_t S[2] = '{'{1, 2}, '{3, 4}}; \
         typedef struct { int x; s_t s; } o_t; localparam o_t O = '{5, '{6, 7}}; \
         typedef struct { int a; int b[2]; } q_t; localparam q_t Q = '{1, '{2, 3}}; \
         localparam q_t QK = '{b: '{2, 3}, a: 1}; localparam o_t OK = '{s: '{6, 7}, x: 5}; \
         localparam q_t QN = '{a: 1, b: '{0: 2, default: 3}}; \
         localparam o_t ON = '{s: '{a: 6, default: 7}, x: 5}; \
         typedef struct { s_t s; int x; } p_t; localparam p_t P = '{x: 1, default: '{2, 3}}; \
         localparam s_t PU[2] = '{1: '{3, 4}, default: '{5, 6}}; \
         localparam int M[2][2] = '{1: '{3, 4}, 0: '{1, 2}}; \
         localparam int MD[2][2] = '{1: '{3, 4}, default: '{9, 8}}; \
         typedef int row_t[2]; localparam int MT[2][2] = '{row_t: '{1, 2}, 1: '{3, 4}}; \
         localparam o_t OI = '{int: 7, default: '{6, 7}}; \
         localparam string SS[2][2] = '{default: '{\"abc\", \"defgh\"}}; \
         localparam q_t QP = '{a: 1, default: ('{2, 3})}; \
         localparam IDX = 1; \
         function automatic int f(input int i); int L[2][2] = '{'{1, 2}, '{3, 4}}; return L[i][i]; endfunction \
         function automatic int g(); q_t L = '{1, '{2, 3}}; return L.a * 10 + L.b[1]; endfunction \
         function automatic int h(); int L[2][2]; L = '{'{1, 2}, '{3, 4}}; return L[1][0]; endfunction \
         function automatic int k(input int i); p_t L = '{x: 9, default: '{i, i + 1}}; return L.s.a * 10 + L.s.b + L.x; endfunction \
         function automatic int m(); int L[2][2] = '{IDX: '{1, 2}, default: '{3, 4}}; return L[0][0] * 10 + L[1][1]; endfunction \
         typedef struct { o_t o; int x; } r_t; \
         function automatic int n(); r_t L = '{o: '{x: 7, s: '{8, 9}}, x: 1}; return L.o.s.b; endfunction \
         int runtime; \
         int V[2][2] = '{'{runtime, 2}, '{3, 4}}; s_t W[2] = '{'{runtime, 2}, '{3, runtime}}; \
         q_t U = '{runtime, '{runtime, 3}};",
    );
    for (expression, expected) in [
        ("S[0].a", 1),
        ("S[0].b", 2),
        ("S[1].a", 3),
        ("S[1].b", 4),
        ("O.x", 5),
        ("O.s.a", 6),
        ("O.s.b", 7),
        ("Q.a", 1),
        ("Q.b[0]", 2),
        ("Q.b[1]", 3),
        ("QK.a", 1),
        ("QK.b[0]", 2),
        ("QK.b[1]", 3),
        ("QN.a", 1),
        ("QN.b[0]", 2),
        ("QN.b[1]", 3),
        ("ON.x", 5),
        ("ON.s.a", 6),
        ("ON.s.b", 7),
        ("P.x", 1),
        ("P.s.a", 2),
        ("P.s.b", 3),
        ("PU[0].a", 5),
        ("PU[0].b", 6),
        ("PU[1].a", 3),
        ("PU[1].b", 4),
        ("M[0][0]", 1),
        ("M[0][1]", 2),
        ("M[1][0]", 3),
        ("M[1][1]", 4),
        ("MD[0][0]", 9),
        ("MD[0][1]", 8),
        ("MD[1][0]", 3),
        ("MD[1][1]", 4),
        ("MT[0][0]", 1),
        ("MT[0][1]", 2),
        ("MT[1][0]", 3),
        ("MT[1][1]", 4),
        ("OI.x", 7),
        ("OI.s.a", 6),
        ("OI.s.b", 7),
        ("QP.a", 1),
        ("QP.b[0]", 2),
        ("QP.b[1]", 3),
        ("$bits(P)", 72),
        ("$bits(O)", 72),
        ("$bits(Q)", 96),
        ("f(0)", 1),
        ("f(1)", 4),
        ("g()", 13),
        ("h()", 3),
        ("k(5)", 65),
        ("k(0)", 10),
        ("m()", 32),
        ("n()", 9),
        ("Q.a * 100 + Q.b[0] * 10 + Q.b[1]", 123),
        ("OK.s.a * 10 + OK.x", 65),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    let (two, three) = (
        Value::int(2, 32, Sign::Signed),
        Value::int(3, 32, Sign::Signed),
    );
    assert_eq!(
        eval_sv(&scope, "O").to_string(),
        format!(
            "'{{{}, '{{{}, {}}}}}",
            Value::int(5, 32, Sign::Signed),
            Value::int(6, 32, Sign::Signed),
            Value::int(7, 8, Sign::Signed)
        )
    );
    assert_eq!(
        eval_sv(&scope, "Q.b").to_string(),
        format!("'{{{two}, {three}}}")
    );
    assert_eq!(
        eval_sv(&scope, "S[1]").to_string(),
        format!("'{{{three}, {}}}", Value::int(4, 8, Sign::Signed))
    );
    // A `default` that is a pattern fills each element or member no other
    // entry names as a whole, even when a type key matches inside that
    // member (`OI`); Verilator 5.054 gives the same values.
    assert_eq!(eval_sv(&scope, "SS[0][0]").as_str(), Some("abc"));
    assert_eq!(eval_sv(&scope, "SS[1][1]").as_str(), Some("defgh"));
    assert_eq!(typed_sv(&scope, "S[1].b"), typed_sv(&scope, "S[0].b"));
    assert_eq!(typed_sv(&scope, "O.s"), typed_sv(&scope, "S[0]"));
    assert_eq!(typed_sv(&scope, "Q.b[1]"), DataType::int());
    // The initializer of a variable is typed, not evaluated: the values of a
    // nested pattern are typed in the types of the elements they give a
    // value to.
    assert_eq!(typed_sv(&scope, "V[0][1]"), DataType::int());
    assert_eq!(
        typed_sv(&scope, "W[1].b"),
        vector(ElementType::Byte, Sign::Signed, &[])
    );
    assert_eq!(typed_sv(&scope, "U.b[0]"), DataType::int());
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "V[0][0]", &mut diagnostics).is_none());
    assert!(
        diagnostics.messages()[0].contains("`V` is a variable"),
        "{:?}",
        diagnostics.messages()
    );
}

/// Of a nested assignment pattern, one with another count is an error at
/// the pattern, a wrong index or a missing value of a keyed one is an error
/// at the index or at the pattern, and a value that cannot take its type is
/// an error at the value, as they are at the top of an initializer (IEEE
/// 1800-2017 §10.9). A pattern written for an element of a type a pattern
/// does not initialize, as a `real`, is unsupported where it is written,
/// and so is a pattern that mixes values with keys and values without. A
/// pattern for a packed member or element has that packed type and gives it
/// its parts. A `default` that is a pattern is read in the type of each
/// member it fills.
#[test]
fn nested_assignment_pattern_errors_point_at_the_nested_pattern_or_its_value() {
    let rows = [
        (
            "localparam int A[2][2] = '{'{1, 2, 3}, '{3, 4}};",
            "'{1, 2, 3}",
            "error",
            "the assignment pattern has 3 values, and `int $ [0:1]` has 2 elements",
        ),
        (
            "localparam int A[2][2] = '{'{1, 2}, '{3, 4}, '{5, 6}};",
            "'{'{1, 2}, '{3, 4}, '{5, 6}}",
            "error",
            "has 3 values",
        ),
        (
            "localparam int A[2][2] = '{'{1}, '{3, 4}};",
            "'{1}",
            "error",
            "the assignment pattern has 1 value, and `int $ [0:1]` has 2 elements",
        ),
        (
            "typedef struct { int a; int b[2]; } q_t; localparam q_t S = '{1, '{2, 3, 4}};",
            "'{2, 3, 4}",
            "error",
            "the assignment pattern has 3 values, and `int $ [0:1]` has 2 elements",
        ),
        (
            "typedef struct { int a; byte b; } s_t; typedef struct { int x; s_t s; } o_t; \
             localparam o_t O = '{1, '{2, 3, 4}};",
            "'{2, 3, 4}",
            "error",
            "the assignment pattern has 3 values, and `struct { int a, byte b }` has 2 members",
        ),
        (
            "localparam int A[2][2] = '{0: '{5: 1}, 1: '{3, 4}};",
            "5",
            "error",
            "the index `5` is outside `[0:1]`, the declared range of `int $ [0:1]`",
        ),
        (
            "localparam int A[2][2] = '{0: '{0: 1, 1: 2, 0: 3}, 1: '{3, 4}};",
            "0",
            "error",
            "two entries of the assignment pattern give a value to element `0` of `int $ [0:1]`",
        ),
        (
            "localparam int A[2][2] = '{0: '{0: 1}, 1: '{1: 2}};",
            "'{0: 1}",
            "error",
            "the assignment pattern gives no value to element `1` of `int $ [0:1]` and has no `default`",
        ),
        (
            "localparam int A[2][2] = '{0: '{0: 1, default: 1, default: 2}, 1: '{3, 4}};",
            "default: 2",
            "error",
            "the assignment pattern has a `default` entry already",
        ),
        (
            "typedef enum logic [1:0] { RED, BLUE } color_t; typedef struct { color_t c; int n; } ce_t; \
             localparam ce_t C[2] = '{'{RED, 1}, '{2'd3, BLUE}};",
            "2'd3",
            "error",
            "this element of the assignment pattern has type",
        ),
        (
            "localparam int A[2] = '{'{1}, 2};",
            "'{1}",
            "error",
            "the assignment pattern has 1 value, and `int` has 32 elements",
        ),
        (
            "localparam int A[2] = '{2, '{3}};",
            "'{3}",
            "error",
            "the assignment pattern has 1 value, and `int` has 32 elements",
        ),
        (
            "localparam int A[2][2] = '{'{0: 1, 2}, '{3, 4}};",
            "2",
            "unsupported",
            "an assignment pattern that mixes values with no key and entries with a key",
        ),
        (
            "localparam int A[2][2] = '{'{1, 2}, '{default: 3, 4}};",
            "4",
            "unsupported",
            "an assignment pattern that mixes values with no key and entries with a key",
        ),
        (
            "typedef struct { int a; int b[2]; } q_t; localparam q_t Q = '{default: '{1, 2}};",
            "'{1, 2}",
            "error",
            "the assignment pattern has 2 values, and `int` has 32 elements",
        ),
    ];
    for (declarations, construct, kind, message) in rows {
        let source = format!("module m;\n{declarations}\nendmodule\n");
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let reported = match kind {
            "error" => {
                assert!(
                    diagnostics.unsupported_constructs().is_empty(),
                    "{declarations}: {:?}",
                    diagnostics.messages()
                );
                let errors = diagnostics.errors();
                assert_eq!(
                    errors.len(),
                    1,
                    "{declarations}: {:?}",
                    diagnostics.messages()
                );
                &errors[0]
            }
            "unsupported" => {
                assert!(
                    diagnostics.errors().is_empty(),
                    "{declarations}: {:?}",
                    diagnostics.messages()
                );
                let unsupported = diagnostics.unsupported_constructs();
                assert_eq!(
                    unsupported.len(),
                    1,
                    "{declarations}: {:?}",
                    diagnostics.messages()
                );
                &unsupported[0]
            }
            _ => unreachable!("a row is an error or an unsupported construct"),
        };
        assert!(
            reported.message.contains(message),
            "{declarations}: {}",
            reported.message
        );
        assert_eq!(
            &source[reported.range.start.as_usize()..reported.range.end.as_usize()],
            construct,
            "{declarations}: the range is not `{construct}`: {}",
            reported.message
        );
    }
    // A `default` that is a pattern is read in the type of each member it
    // fills: with `a` named, the pattern gives only the array member `b` its
    // values.
    let scope = scope_of_sv(
        "typedef struct { int a; int b[2]; } q_t; localparam q_t Q = '{a: 1, default: '{2, 3}};",
    );
    assert_eq!(
        eval_sv(&scope, "Q.a * 100 + Q.b[0] * 10 + Q.b[1]").to_i128(),
        Some(123)
    );
    // In the body of a constant function the same rules hold, and the call
    // that runs it gives no value.
    let parse = Language::SystemVerilog.parse(
        "module m;\ntypedef struct { int a; int b[2]; } q_t;\n\
         function automatic int f(); int L[2][2] = '{'{1, 2, 3}, '{3, 4}}; return L[0][0]; endfunction\n\
         function automatic int g(); q_t L = '{1, '{2, 3, 4}}; return L.a; endfunction\n\
         localparam P = f(); localparam R = g();\nendmodule\n",
    );
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(scope.get("P").is_none() && scope.get("R").is_none());
    assert!(
        diagnostics.unsupported_constructs().is_empty(),
        "{:?}",
        diagnostics.messages()
    );
    let messages = diagnostics.messages();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(
        messages.iter().all(|message| message
            .contains("the assignment pattern has 3 values, and `int $ [0:1]` has 2 elements")),
        "{messages:?}"
    );
}

/// A pattern of its own is one level of nesting, counted as every
/// expression is: under a lower limit, a nested pattern deeper than the
/// limit is reported and gives no value, and a pattern nested as deeply as
/// the parser reads one is within the default limit.
#[test]
fn nested_assignment_patterns_are_bounded_in_depth() {
    let scope = scope_of_sv("typedef int v_t[2]; typedef v_t w_t[2]; v_t V; w_t W;");
    let ty = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    for (pattern, target, needed) in [
        ("'{1, 2}", ty("V"), 2),
        ("'{'{1, 2}, '{3, 4}}", ty("W"), 3),
        ("'{0: '{1, 2}, default: '{3, 4}}", ty("W"), 3),
    ] {
        let node = expr_sv(pattern);
        let evaluate = |max_depth: u32, diagnostics: &mut Diagnostics| {
            let options = Options {
                max_depth,
                ..Options::default()
            };
            let mut evaluator = Evaluator::with_options(&scope, diagnostics, options);
            evaluator.evaluate(&node, Some(&target))
        };
        assert!(
            evaluate(needed, &mut Diagnostics::new()).is_some(),
            "`{pattern}` needs {needed} levels for `{target}`"
        );
        let mut diagnostics = Diagnostics::new();
        assert!(
            evaluate(needed - 1, &mut diagnostics).is_none(),
            "`{pattern}` with {} levels for `{target}`",
            needed - 1
        );
        assert_eq!(
            diagnostics.messages().len(),
            1,
            "{target}: {:?}",
            diagnostics.messages()
        );
        assert!(
            diagnostics.messages()[0].contains(&format!("nests deeper than {} levels", needed - 1)),
            "{target}: {:?}",
            diagnostics.messages()
        );
    }
    let levels = 60;
    let read = format!("D{}", "[0]".repeat(levels));
    let deep = scope_of_sv(&format!(
        "localparam int D{} = {}1{};",
        "[1]".repeat(levels),
        "'{".repeat(levels),
        "}".repeat(levels)
    ));
    assert_eq!(eval_sv(&deep, &read).to_i128(), Some(1));
    let inner = |value: &str| {
        format!(
            "{}{value}{}",
            "'{".repeat(levels - 1),
            "}".repeat(levels - 1)
        )
    };
    let wide = scope_of_sv(&format!(
        "localparam int D[2]{} = '{{{}, {}}};",
        "[1]".repeat(levels - 1),
        inner("1"),
        inner("2")
    ));
    let (first, second) = (
        format!("D[0]{}", "[0]".repeat(levels - 1)),
        format!("D[1]{}", "[0]".repeat(levels - 1)),
    );
    assert_eq!(eval_sv(&wide, &first).to_i128(), Some(1));
    assert_eq!(eval_sv(&wide, &second).to_i128(), Some(2));
}

/// The declarations of a module body, and the diagnostics reading them
/// reports: one error, at `construct`, whose message contains `message`.
fn one_error_at(declarations: &str, construct: &str, message: &str) {
    let source = format!("module m;\n{declarations}\nendmodule\n");
    let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
    assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert_eq!(
        diagnostics.errors().len(),
        1,
        "{declarations}: {:?}",
        diagnostics.messages()
    );
    let error = &diagnostics.errors()[0];
    assert!(
        error.message.contains(message),
        "{declarations}: {}",
        error.message
    );
    assert_eq!(
        &source[error.range.start.as_usize()..error.range.end.as_usize()],
        construct,
        "{declarations}: the error is not at `{construct}`"
    );
}

/// A replication in a positional assignment pattern, `N { value, ... }`,
/// gives a fixed-size unpacked array the values of its list `N` times over,
/// where it stands among the other values of the pattern (IEEE 1800-2017
/// §10.9). Each copy takes the conversion of the element type, the count is
/// a constant expression read where it is written, a count of zero gives no
/// value where another entry gives one, and a replicated concatenation is a
/// value of its own.
#[test]
fn replicated_assignment_patterns_of_array_constants() {
    let scope = scope_of_sv(
        "localparam int A[4] = '{2{1, 2}}; localparam int B[3] = '{3{7}}; \
         localparam int C[6] = '{2{1, 2, 3}}; localparam int D[5] = '{2{1, 2}, 9}; \
         localparam int E[5] = '{1, 2{1, 2}}; localparam int F[4] = '{2{1}, 3, 4}; \
         localparam int G[4] = '{3, 2{1}, 4}; localparam N = 2; \
         localparam int H[4] = '{N{1, 2}}; localparam int I[4] = '{(N * 2){1}}; \
         localparam int J[3] = '{(N - 1){1, 2, 3}}; \
         localparam int O[1:0] = '{2{3}}; localparam int P[-1:-2] = '{2{3}}; \
         localparam byte Z[4] = '{2{300, -1}}; localparam logic [3:0] AL[4] = '{2{9, '1}}; \
         localparam int unsigned W[2] = '{2{-1}}; localparam string S[2] = '{2{\"ab\"}}; \
         localparam real R[2] = '{2{1.5}}; localparam bit [3:0] K[2] = '{2{4'b1x01}}; \
         localparam int SL[2] = '{2{\"A\"}}; \
         localparam logic [3:0] X[2] = '{2{4'b1x01}}; localparam int Q[2] = '{2{{2{1'b1}}}}; \
         localparam int Y[2] = '{0{1}, 5, 6}; localparam int T[2] = '{ 2 { 1 } }; \
         localparam int U = A[0] + A[3];",
    );
    for (expression, expected) in [
        ("A[0]", 1),
        ("A[1]", 2),
        ("A[2]", 1),
        ("A[3]", 2),
        ("B[0]", 7),
        ("B[2]", 7),
        ("C[0]", 1),
        ("C[2]", 3),
        ("C[3]", 1),
        ("C[5]", 3),
        ("D[0]", 1),
        ("D[3]", 2),
        ("D[4]", 9),
        ("E[0]", 1),
        ("E[1]", 1),
        ("E[2]", 2),
        ("E[3]", 1),
        ("E[4]", 2),
        ("F[0]", 1),
        ("F[1]", 1),
        ("F[2]", 3),
        ("F[3]", 4),
        ("G[0]", 3),
        ("G[1]", 1),
        ("G[2]", 1),
        ("G[3]", 4),
        ("H[0]", 1),
        ("H[3]", 2),
        ("I[0]", 1),
        ("I[3]", 1),
        ("J[0]", 1),
        ("J[1]", 2),
        ("J[2]", 3),
        ("O[1]", 3),
        ("O[0]", 3),
        ("P[-1]", 3),
        ("P[-2]", 3),
        ("Z[0]", 44),
        ("Z[1]", -1),
        ("Z[2]", 44),
        ("Z[3]", -1),
        ("AL[0]", 9),
        ("AL[1]", 15),
        ("AL[3]", 15),
        ("Q[0]", 3),
        ("Q[1]", 3),
        ("Y[0]", 5),
        ("Y[1]", 6),
        ("SL[0]", 65),
        ("SL[1]", 65),
        ("T[0]", 1),
        ("T[1]", 1),
        ("U", 3),
        ("$size(A)", 4),
        ("$size(C)", 6),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "W[1]").to_u128(), Some(u32::MAX as u128));
    assert_eq!(eval_sv(&scope, "S[0]").as_str(), Some("ab"));
    assert_eq!(eval_sv(&scope, "S[1]").as_str(), Some("ab"));
    assert_eq!(eval_sv(&scope, "R[1]"), Value::real(1.5));
    assert_eq!(eval_sv(&scope, "K[1]").to_string(), "4'b1001");
    assert_eq!(eval_sv(&scope, "X[1]").to_string(), "4'b1x01");
    // An aggregate prints the pattern that writes its value, expanded.
    let (one, two) = (
        Value::int(1, 32, Sign::Signed),
        Value::int(2, 32, Sign::Signed),
    );
    assert_eq!(
        eval_sv(&scope, "A").to_string(),
        format!("'{{{one}, {two}, {one}, {two}}}")
    );
    assert_eq!(typed_sv(&scope, "G[2]"), DataType::int());
    assert_eq!(
        typed_sv(&scope, "AL[3]"),
        DataType::vector(4, Sign::Unsigned)
    );
}

/// A replication gives an unpacked struct its members the values of its
/// list `N` times over, each in the type of the member it lands on, and an
/// element of an array, or a member that is an aggregate, a pattern of its
/// own `N` times over (IEEE 1800-2017 §10.9, §10.9.2).
#[test]
fn replicated_assignment_patterns_of_struct_constants() {
    let scope = scope_of_sv(
        "typedef struct { int a; byte b; } s_t; \
         typedef struct { int a; byte b; int c; byte d; } q_t; \
         typedef struct { int a; int b[2]; } u_t; \
         localparam s_t S = '{2{5}}; localparam s_t T = '{2{300}}; \
         localparam q_t Q = '{2{5, 6}}; localparam q_t V = '{2{1}, 2{2}}; \
         localparam q_t W = '{2{1}, 3, 4}; \
         localparam s_t M[2] = '{2{'{5, 6}}}; localparam s_t N[3] = '{'{1, 2}, 2{'{3, 4}}}; \
         localparam int R[2][2] = '{2{'{3, 4}}}; \
         localparam int X[3][2] = '{2{'{1, 2}}, '{3, 4}}; \
         localparam int Y[2][2] = '{'{2{1}}, '{3, 4}}; \
         localparam u_t U = '{1, '{2{3}}}; localparam u_t Z[2] = '{2{'{1, '{2{3}}}}};",
    );
    for (expression, expected) in [
        ("S.a", 5),
        ("S.b", 5),
        ("T.a", 300),
        ("T.b", 44),
        ("Q.a", 5),
        ("Q.b", 6),
        ("Q.c", 5),
        ("Q.d", 6),
        ("V.a", 1),
        ("V.b", 1),
        ("V.c", 2),
        ("V.d", 2),
        ("W.a", 1),
        ("W.b", 1),
        ("W.c", 3),
        ("W.d", 4),
        ("M[0].a", 5),
        ("M[1].b", 6),
        ("N[0].a", 1),
        ("N[1].a", 3),
        ("N[2].b", 4),
        ("R[0][0]", 3),
        ("R[0][1]", 4),
        ("R[1][0]", 3),
        ("R[1][1]", 4),
        ("X[0][1]", 2),
        ("X[1][0]", 1),
        ("X[2][1]", 4),
        ("Y[0][0]", 1),
        ("Y[0][1]", 1),
        ("Y[1][0]", 3),
        ("Y[1][1]", 4),
        ("U.a", 1),
        ("U.b[0]", 3),
        ("U.b[1]", 3),
        ("Z[1].a", 1),
        ("Z[1].b[1]", 3),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    let (three, four) = (
        Value::int(3, 32, Sign::Signed),
        Value::int(4, 32, Sign::Signed),
    );
    assert_eq!(
        eval_sv(&scope, "R").to_string(),
        format!("'{{'{{{three}, {four}}}, '{{{three}, {four}}}}}")
    );
    assert_eq!(
        typed_sv(&scope, "Q.d"),
        vector(ElementType::Byte, Sign::Signed, &[])
    );
}

/// A local of a constant function takes its value from a replicated
/// pattern, with a count that is a literal, an argument or a local read
/// where the declaration stands, and its elements are assigned afterwards
/// as any other's are (IEEE 1800-2017 §10.9, §13.4).
#[test]
fn a_constant_function_initializes_a_local_array_with_a_replicated_pattern() {
    let scope = scope_of_sv(
        "function automatic int f(); int L[4] = '{2{1, 2}}; \
         return L[0] * 1000 + L[1] * 100 + L[2] * 10 + L[3]; endfunction \
         function automatic int g(input int n); int L[4] = '{n{1}}; \
         return L[0] * 1000 + L[1] * 100 + L[2] * 10 + L[3]; endfunction \
         function automatic int h(); int m = 2; int L[4] = '{m{1, 2}}; \
         return L[0] * 1000 + L[1] * 100 + L[2] * 10 + L[3]; endfunction \
         function automatic int k(); typedef struct { int a; byte b; int c; byte d; } s_t; s_t S = '{2{5, 6}}; \
         return S.a * 1000 + S.b * 100 + S.c * 10 + S.d; endfunction \
         function automatic int p(); int L[2][2] = '{2{'{3, 4}}}; \
         return L[0][0] * 1000 + L[0][1] * 100 + L[1][0] * 10 + L[1][1]; endfunction \
         function automatic int q(); int L[4] = '{2{1, 2}}; L[2] = 7; return L[2] * 10 + L[3]; endfunction \
         function automatic int r(input int n); int L[4] = '{n{1, 2}}; \
         return L[0] * 1000 + L[1] * 100 + L[2] * 10 + L[3]; endfunction \
         localparam int A = f(), H = h(), K = k(), P = p(), Q = q();",
    );
    for (expression, expected) in [
        ("A", 1212),
        ("H", 1212),
        ("K", 5656),
        ("P", 3434),
        ("Q", 72),
        ("g(4)", 1111),
        ("r(2)", 1212),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    for (expression, message) in [
        ("g(3)", "the assignment pattern has 3 values, and"),
        ("g(0)", "a replication count shall be positive"),
        ("r(-1)", "a replication count shall not be negative"),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, expression, &mut diagnostics).is_none(),
            "{expression}"
        );
        assert_eq!(diagnostics.messages().len(), 1, "{expression}");
        assert!(
            diagnostics.messages()[0].contains(message),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }
}

/// The count of a replication is read before any value of the pattern is:
/// one that is negative, unknown, not an integer or not a constant is an
/// error at the count (IEEE 1800-2017 §10.9), and one that is zero is an
/// error at the replication unless another entry gives a value. A pattern
/// whose values, with every replication expanded, are not as many as the
/// target has elements or members is an error at the pattern, reported
/// before a value is read. A value is read once, however many copies take
/// it, so the error it reports is reported once.
#[test]
fn replicated_assignment_patterns_report_the_count_before_the_values() {
    for (declarations, construct, message) in [
        (
            "localparam int A[2] = '{-1{1}};",
            "-1",
            "a replication count shall not be negative",
        ),
        (
            "localparam int A[2] = '{4'bx{1}};",
            "4'bx",
            "a replication count shall be constant",
        ),
        (
            "localparam int A[2] = '{2.5{1}};",
            "2.5",
            "`real` is not an integer",
        ),
        (
            "localparam int A[2] = '{0{1}};",
            "0{1}",
            "a replication count shall be positive",
        ),
        (
            "localparam int A[2] = '{0{1}, 0{2}};",
            "0{1}",
            "a replication count shall be positive",
        ),
        (
            "localparam int A[2] = '{3{1}};",
            "'{3{1}}",
            "the assignment pattern has 3 values, and `int $ [0:1]` has 2 elements",
        ),
        (
            "localparam int A[4] = '{2{1}};",
            "'{2{1}}",
            "the assignment pattern has 2 values, and `int $ [0:3]` has 4 elements",
        ),
        (
            "localparam int A[2] = '{2{1, 2}};",
            "'{2{1, 2}}",
            "the assignment pattern has 4 values, and `int $ [0:1]` has 2 elements",
        ),
        (
            "localparam int A[2][2] = '{2{3, 4}};",
            "'{2{3, 4}}",
            "the assignment pattern has 4 values, and `int $ [0:1] [0:1]` has 2 elements",
        ),
        (
            "typedef struct { int a; byte b; } s_t; localparam s_t S = '{2{1, 2, 3}};",
            "'{2{1, 2, 3}}",
            "the assignment pattern has 6 values, and `struct { int a, byte b }` has 2 members",
        ),
        (
            "localparam int A[4] = '{2{2{1}}};",
            "2{2{1}}",
            "shall repeat a braced list of values",
        ),
        (
            "int V[4] = '{2{2{1}}};",
            "2{2{1}}",
            "shall repeat a braced list of values",
        ),
        ("localparam int A[2] = '{2{missing}};", "missing", "`missing`"),
        (
            "localparam string SV = \"ab\"; localparam int A[2] = '{2{SV}};",
            "SV",
            "`SV` is a value of type `string`, and this element of the assignment pattern has type `int`",
        ),
        (
            "localparam int A[2] = '{2{missing}, -1{1}};",
            "-1",
            "a replication count shall not be negative",
        ),
        (
            "localparam int A[2] = '{3{missing}};",
            "'{3{missing}}",
            "the assignment pattern has 3 values",
        ),
        (
            "localparam logic [127:0] M = {1'b0, {127{1'b1}}}; localparam int A[2] = '{M{1, 2, 3}};",
            "M{1, 2, 3}",
            "the replication in the assignment pattern has too many values",
        ),
        (
            "localparam logic [127:0] M = {1'b0, {127{1'b1}}}; localparam int A[2] = '{M{1, 2}};",
            "'{M{1, 2}}",
            "the assignment pattern has 340282366920938463463374607431768211454 values",
        ),
    ] {
        one_error_at(declarations, construct, message);
    }
}

#[test]
fn replicated_assignment_patterns_reject_an_empty_list() {
    for declaration in [
        "localparam int A[1] = '{2{}, 7};",
        "localparam int A[1] = '{2{}};",
        "typedef struct { int a; } s_t; s_t S = '{7, 0{}};",
    ] {
        one_error_at(declaration, "{}", "shall contain at least one expression");
    }
}

/// The initializer of a variable is typed, not evaluated: a replicated
/// pattern in one has each copy typed in the type of its element, and its
/// count and its number of values are checked as a constant's are.
#[test]
fn replicated_assignment_patterns_type_the_initializers_of_variables() {
    let scope = scope_of_sv(
        "int V[4] = '{2{1, 2}}; byte W[2] = '{2{300}}; int X[2] = '{0{1}, 5, 6}; int k; \
         int U[4] = '{4{k}};",
    );
    assert_eq!(typed_sv(&scope, "V[3]"), DataType::int());
    assert_eq!(
        typed_sv(&scope, "W[1]"),
        vector(ElementType::Byte, Sign::Signed, &[])
    );
    assert_eq!(typed_sv(&scope, "X[1]"), DataType::int());
    assert_eq!(typed_sv(&scope, "U[2]"), DataType::int());
    for (declaration, construct, message) in [
        (
            "int W[3] = '{2{1, 2}};",
            "'{2{1, 2}}",
            "the assignment pattern has 4 values, and `int $ [0:2]` has 3 elements",
        ),
        (
            "localparam string SV = \"ab\"; int X[2] = '{2{SV}};",
            "SV",
            "is a value of type `string`, and this element of the assignment pattern has type `int`",
        ),
        (
            "int Y[2] = '{0{1}};",
            "0{1}",
            "a replication count shall be positive",
        ),
        (
            "int Z[2] = '{-2{1}};",
            "-2",
            "a replication count shall not be negative",
        ),
    ] {
        one_error_at(declaration, construct, message);
    }
}

/// Every copy of a replicated string is charged before any is made, as
/// each element of a positional pattern is (IEEE 1800-2017 §10.9).
#[test]
fn replicated_assignment_patterns_charge_each_copy() {
    // Four strings of 32 KiB each fill the 2^20-bit budget; one byte more
    // in two of them is past it.
    let bytes = "x".repeat(32 * 1024);
    let scope = scope_of_sv(&format!(
        "localparam string S = \"{bytes}\", T = \"{bytes}x\"; string A[4];"
    ));
    let target = typed_sv(&scope, "A");
    for (pattern, fits) in [("'{2{S, S}}", true), ("'{2{S, T}}", false)] {
        let node = expr_sv(pattern);
        let mut diagnostics = Diagnostics::new();
        let mut evaluator = Evaluator::new(&scope, &mut diagnostics);
        assert_eq!(
            evaluator.evaluate(&node, Some(&target)).is_some(),
            fits,
            "{pattern}"
        );
        assert_eq!(
            diagnostics.messages(),
            if fits {
                Vec::new()
            } else {
                vec![
                    "the constant would be 1048592 bits wide: the widest a value may be is 1048576"
                        .to_owned(),
                ]
            },
            "{pattern}"
        );
    }
}

/// A value of the list of a replication is read once for each type its
/// copies give a value to: a constant function it calls runs once, however
/// many copies take its value.
#[test]
fn replicated_assignment_patterns_read_a_value_once() {
    let scope = scope_of_sv(
        "function automatic int busy(); int s = 0; for (int i = 0; i < 50; i++) s += i; return s; endfunction \
         localparam int A[8] = '{8{busy()}};",
    );
    // The smallest step budget one call of the function fits in.
    let call = expr_sv("busy()");
    let one = (1..)
        .find(|max_steps| {
            let mut diagnostics = Diagnostics::new();
            let options = Options {
                max_steps: *max_steps,
                ..Options::default()
            };
            let mut evaluator = Evaluator::with_options(&scope, &mut diagnostics, options);
            evaluator.evaluate(&call, None).is_some()
        })
        .expect("the call ends");
    let node = expr_sv("'{8{busy()}}");
    let target = scope.get("A").unwrap().ty().unwrap().clone();
    let options = Options {
        max_steps: one,
        ..Options::default()
    };
    let mut diagnostics = Diagnostics::new();
    let mut evaluator = Evaluator::with_options(&scope, &mut diagnostics, options);
    assert_eq!(
        evaluator.evaluate(&node, Some(&target)),
        Some(eval_sv(&scope, "A")),
        "{:?}",
        diagnostics.messages()
    );
}

/// A pattern that is a value of a replicated list is one level of nesting,
/// as a pattern written in an entry is.
#[test]
fn replicated_assignment_patterns_count_a_nested_pattern_as_a_level() {
    let scope = scope_of_sv("typedef int v_t[2]; typedef v_t w_t[2]; v_t V; w_t W;");
    let target = scope.get("W").unwrap().ty().unwrap().clone();
    let node = expr_sv("'{2{'{1, 2}}}");
    let evaluate = |max_depth: u32, diagnostics: &mut Diagnostics| {
        let options = Options {
            max_depth,
            ..Options::default()
        };
        let mut evaluator = Evaluator::with_options(&scope, diagnostics, options);
        evaluator.evaluate(&node, Some(&target))
    };
    assert!(evaluate(3, &mut Diagnostics::new()).is_some());
    let mut diagnostics = Diagnostics::new();
    assert!(evaluate(2, &mut diagnostics).is_none());
    assert_eq!(
        diagnostics.messages().len(),
        1,
        "{:?}",
        diagnostics.messages()
    );
    assert!(
        diagnostics.messages()[0].contains("nests deeper than 2 levels"),
        "{:?}",
        diagnostics.messages()
    );
}

/// A positional assignment pattern gives a packed struct one value per
/// member, in order, each in its member's type, and assembles the members
/// into one packed value (IEEE 1800-2017 §10.9, §7.2.1). A replication
/// gives the members the values of its list as many times over. Icarus
/// Verilog 13.0 and Verilator 5.054 read the positional form; a wrong
/// count is an error at the pattern in both.
#[test]
fn positional_assignment_patterns_of_packed_struct_constants() {
    let scope = scope_of_sv(
        "typedef struct packed { logic [3:0] a; logic [3:0] b; } p_t; localparam p_t P = '{4'h1, 4'h2}; \
         typedef struct packed { bit [7:0] hi; byte lo; } q_t; localparam q_t Q = '{8'hAB, -1}; \
         typedef struct packed signed { logic [3:0] a; logic [3:0] b; } r_t; localparam r_t R = '{4'hF, 4'hE}; \
         typedef struct packed { p_t inner; logic [3:0] q; } n_t; \
         localparam n_t N = '{'{4'h3, 4'h4}, 4'h5}; localparam n_t M = '{8'h34, 4'h5}; \
         localparam p_t C = '{2{4'h6}}; localparam p_t X = '{1, 2}; localparam p_t Y = '{1'bx, 1'b0}; \
         localparam p_t Z = '{2'b1x, 2'b00}; \
         localparam int A = P.a; localparam int B = P.b;",
    );
    assert_eq!(
        typed_sv(&scope, "P"),
        scope.get("P").unwrap().ty().unwrap().clone()
    );
    for (expression, expected) in [
        ("P", 0x12),
        ("Q", 0xABFF),
        ("R", 0xFE),
        ("N", 0x345),
        ("M", 0x345),
        ("C", 0x66),
        ("X", 0x12),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_u128(),
            Some(expected),
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "Q.lo").to_i128(), Some(-1));
    assert_eq!(eval_sv(&scope, "Q.hi").to_string(), "8'b10101011");
    assert_eq!(eval_sv(&scope, "N.inner.b").to_string(), "4'b0100");
    assert_eq!(eval_sv(&scope, "N.q").to_string(), "4'b0101");
    assert_eq!(eval_sv(&scope, "R < 0").to_i128(), Some(1));
    assert_eq!(eval_sv(&scope, "A").to_i128(), Some(1));
    assert_eq!(eval_sv(&scope, "B").to_i128(), Some(2));
    assert_eq!(eval_sv(&scope, "$bits(N)").to_i128(), Some(12));
    assert_eq!(eval_sv(&scope, "Y").to_string(), "8'b000x0000");
    assert_eq!(eval_sv(&scope, "Z").to_string(), "8'b001x0000");
    // A two-state member takes `x` as zero.
    assert!(!eval_sv(&scope, "Q").is_unknown());
    for (declarations, construct, message) in [
        (
            "typedef struct packed { logic [3:0] a; logic [3:0] b; } p_t; localparam p_t P = '{8'h12};",
            "'{8'h12}",
            "the assignment pattern has 1 value, and `struct packed { logic [3:0] a, logic [3:0] b }` has 2 members",
        ),
        (
            "typedef struct packed { logic [3:0] a; logic [3:0] b; } p_t; localparam p_t P = '{1, 2, 3};",
            "'{1, 2, 3}",
            "the assignment pattern has 3 values, and `struct packed { logic [3:0] a, logic [3:0] b }` has 2 members",
        ),
        (
            "typedef struct packed { logic [3:0] a; logic [3:0] b; } p_t; localparam int A[2] = '{1, 2}; \
             localparam p_t P = '{A, 4'h2};",
            "A",
            "`A` is a value of type `int $ [0:1]`, and this element of the assignment pattern has type `logic [3:0]`",
        ),
        (
            "typedef struct packed { logic [3:0] a; logic [3:0] b; } p_t; localparam p_t P = '{0{4'h1}};",
            "0{4'h1}",
            "a replication count shall be positive",
        ),
    ] {
        let source = format!("module m;\n{declarations}\nendmodule\n");
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        let errors = diagnostics.errors();
        assert_eq!(errors.len(), 1, "{declarations}: {:?}", diagnostics.messages());
        assert!(
            errors[0].message.contains(message),
            "{declarations}: {}",
            errors[0].message
        );
        assert_eq!(
            &source[errors[0].range.start.as_usize()..errors[0].range.end.as_usize()],
            construct,
            "{declarations}"
        );
    }
}

/// A keyed assignment pattern gives the members of a packed struct their
/// values by name, by the last matching type key, and from a `default`,
/// as for an unpacked struct, and assembles them into one packed value
/// (IEEE 1800-2017 §10.9.2). Verilator 5.054 reads a name key and a
/// `default`, and no type key of a struct, packed or not; Icarus Verilog
/// 13.0 parses no keyed pattern.
#[test]
fn keyed_assignment_patterns_of_packed_struct_constants() {
    let scope = scope_of_sv(
        "typedef struct packed { logic [3:0] a; logic [3:0] b; } p_t; \
         localparam p_t K = '{b: 4'h2, a: 4'h1}; localparam p_t D = '{default: 4'h7}; \
         localparam p_t O = '{a: 4'h3, default: 4'h1}; \
         typedef logic [3:0] n_t; typedef struct packed { n_t a; n_t b; } m_t; \
         localparam m_t T = '{n_t: 4'h9}; localparam m_t U = '{a: 4'h8, default: 0}; \
         typedef struct packed { p_t inner; n_t q; } n_t2; \
         localparam n_t2 V = '{q: 4'h1, default: '{4'h2, 4'h3}};",
    );
    for (expression, expected) in [
        ("K", 0x12),
        ("D", 0x77),
        ("O", 0x31),
        ("T", 0x99),
        ("U", 0x80),
        ("V", 0x231),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_u128(),
            Some(expected),
            "{expression}"
        );
    }
    for (declarations, construct, message) in [
        (
            "typedef struct packed { logic [3:0] a; logic [3:0] b; } p_t; localparam p_t P = '{c: 1, a: 2};",
            "c",
            "`c` does not name a member of `struct packed { logic [3:0] a, logic [3:0] b }`",
        ),
        (
            "typedef struct packed { logic [3:0] a; logic [3:0] b; } p_t; localparam p_t P = '{a: 1};",
            "'{a: 1}",
            "the assignment pattern gives no value to member `b` of `struct packed { logic [3:0] a, logic [3:0] b }` and has no `default`",
        ),
        (
            "typedef struct packed { logic [3:0] a; logic [3:0] b; } p_t; localparam p_t P = '{a: 1, a: 2};",
            "a",
            "two entries of the assignment pattern give a value to member `a` of `struct packed { logic [3:0] a, logic [3:0] b }`",
        ),
        (
            "typedef struct packed { logic [3:0] a; logic [3:0] b; } p_t; localparam p_t P = '{default: 1, default: 2};",
            "default: 2",
            "the assignment pattern has a `default` entry already",
        ),
    ] {
        let source = format!("module m;\n{declarations}\nendmodule\n");
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        let errors = diagnostics.errors();
        assert_eq!(errors.len(), 1, "{declarations}: {:?}", diagnostics.messages());
        assert!(
            errors[0].message.contains(message),
            "{declarations}: {}",
            errors[0].message
        );
        assert_eq!(
            &source[errors[0].range.start.as_usize()..errors[0].range.end.as_usize()],
            construct,
            "{declarations}"
        );
    }
}

/// A positional assignment pattern gives a vector, a packed array and an
/// integer atom type one value per element of the first packed dimension,
/// or per bit of the atom's implicit range, each in the element's type,
/// and assembles them into one packed value (IEEE 1800-2017 §10.9, §6.3.2,
/// §7.4). Icarus Verilog 13.0 and Verilator 5.054 read a vector's bits;
/// a replication, a packed array and an atom type are compared with
/// Verilator alone in the differential tests.
#[test]
fn positional_assignment_patterns_of_vector_constants() {
    let scope = scope_of_sv(
        "localparam logic [3:0] V = '{1'b1, 1'b0, 1'b1, 1'b1}; \
         localparam logic [0:3] U = '{1'b1, 1'b0, 1'b1, 1'b1}; \
         localparam bit [7:0] B = '{4{1'b0, 1'b1}}; \
         localparam logic [1:0][3:0] W = '{4'h1, 4'h2}; \
         localparam logic [7:0] Z = '{8{1'bz}}; \
         localparam int I = '{32{1'b1}}; localparam byte E = '{8{1'b0}}; \
         localparam shortint S = '{16{1'b1}}; localparam longint L = '{64{1'b0}}; \
         localparam integer G = '{32{1'b0}}; localparam time T = '{64{1'b1}}; \
         localparam int unsigned W32 = '{8{1'b1, 1'b0, 1'b1, 1'b0}};",
    );
    assert_eq!(typed_sv(&scope, "V"), DataType::vector(4, Sign::Unsigned));
    assert_eq!(typed_sv(&scope, "I"), DataType::int());
    for (expression, expected) in [
        ("V", 0b1011),
        ("U", 0b1011),
        ("B", 0b01010101),
        ("W", 0x12),
        ("I", 0xFFFF_FFFF),
        ("E", 0),
        ("S", 0xFFFF),
        ("L", 0),
        ("G", 0),
        ("T", 0xFFFF_FFFF_FFFF_FFFF),
        ("W32", 0xAAAAAAAA),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_u128(),
            Some(expected),
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "U[0]").to_i128(), Some(1));
    assert_eq!(eval_sv(&scope, "U[1]").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "U[3]").to_i128(), Some(1));
    assert_eq!(eval_sv(&scope, "I").to_i128(), Some(-1));
    assert_eq!(eval_sv(&scope, "S").to_i128(), Some(-1));
    assert_eq!(eval_sv(&scope, "Z").to_string(), "8'bzzzzzzzz");
    assert_eq!(eval_sv(&scope, "V[3]").to_string(), "1'b1");
    assert_eq!(eval_sv(&scope, "V[2]").to_string(), "1'b0");
    for (declarations, construct, message) in [
        (
            "localparam logic [3:0] V = '{1};",
            "'{1}",
            "the assignment pattern has 1 value, and `logic [3:0]` has 4 elements",
        ),
        (
            "localparam int I = '{1};",
            "'{1}",
            "the assignment pattern has 1 value, and `int` has 32 elements",
        ),
        (
            "localparam logic [3:0] V = '{1, 1, 1, 1, 1};",
            "'{1, 1, 1, 1, 1}",
            "the assignment pattern has 5 values, and `logic [3:0]` has 4 elements",
        ),
        (
            "localparam logic [3:0] V = '{2'b11, 2'b00};",
            "'{2'b11, 2'b00}",
            "the assignment pattern has 2 values, and `logic [3:0]` has 4 elements",
        ),
        (
            "localparam bit [7:0] V = '{4{2'b01}};",
            "'{4{2'b01}}",
            "the assignment pattern has 4 values, and `bit [7:0]` has 8 elements",
        ),
        (
            "localparam int A[2] = '{1, 2}; localparam logic [3:0] V = '{A, 1, 1, 1};",
            "A",
            "`A` is a value of type `int $ [0:1]`, and this element of the assignment pattern has type `logic`",
        ),
        (
            "localparam real R[2] = '{1.0, 2.0}; localparam bit [3:0] V = '{R, 1, 1, 1};",
            "R",
            "`R` is a value of type `real $ [0:1]`, and this element of the assignment pattern has type `bit`",
        ),
    ] {
        let source = format!("module m;\n{declarations}\nendmodule\n");
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        let errors = diagnostics.errors();
        assert_eq!(errors.len(), 1, "{declarations}: {:?}", diagnostics.messages());
        assert!(
            errors[0].message.contains(message),
            "{declarations}: {}",
            errors[0].message
        );
        assert_eq!(
            &source[errors[0].range.start.as_usize()..errors[0].range.end.as_usize()],
            construct,
            "{declarations}"
        );
    }
}

/// A keyed assignment pattern gives a vector and an integer atom type one
/// value per element of the first packed dimension by index, by the last
/// matching type key and from a `default`, as for an unpacked array, and
/// assembles them into one packed value (IEEE 1800-2017 §10.9.2). Verilator
/// 5.054 reads an index key and a `default`, and reports `Unsupported:
/// Data-type key in array assignment pattern` for a type key; Icarus
/// Verilog 13.0 parses no keyed pattern.
#[test]
fn keyed_assignment_patterns_of_vector_constants() {
    let scope = scope_of_sv(
        "localparam logic [3:0] V = '{3: 1'b1, default: 1'b0}; \
         localparam logic [0:3] U = '{0: 1'b1, default: 1'b0}; \
         localparam int I = '{0: 1'b1, default: 1'b0}; \
         localparam logic [3:0] D = '{default: 1'b1}; \
         localparam bit [7:0] B = '{2: 1'b1, 5: 1'b1, default: 1'b0}; \
         localparam logic [1:0][3:0] W = '{1: 4'h2, 0: 4'h1}; \
         localparam logic [3:0] A[2:3] = '{2: 4'h3, default: 4'h4};",
    );
    for (expression, expected) in [
        ("V", 0b1000),
        ("U", 0b1000),
        ("I", 1),
        ("D", 0b1111),
        ("B", 0b00100100),
        ("W", 0x21),
        ("A[2]", 3),
        ("A[3]", 4),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_u128(),
            Some(expected),
            "{expression}"
        );
    }
    for (declarations, construct, message) in [
        (
            "localparam logic [3:0] V = '{4: 1'b1, default: 1'b0};",
            "4",
            "the index `4` is outside `[3:0]`, the declared range of `logic [3:0]`",
        ),
        (
            "localparam int I = '{32: 1'b1, default: 1'b0};",
            "32",
            "the index `32` is outside `[31:0]`, the declared range of `int`",
        ),
        (
            "localparam logic [3:0] V = '{3: 1'b1};",
            "'{3: 1'b1}",
            "the assignment pattern gives no value to elements `2`, `1` and `0` of `logic [3:0]` and has no `default`",
        ),
        (
            "localparam logic [3:0] V = '{1: 1'b1, 1: 1'b0};",
            "1",
            "two entries of the assignment pattern give a value to element `1` of `logic [3:0]`",
        ),
    ] {
        let source = format!("module m;\n{declarations}\nendmodule\n");
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        let errors = diagnostics.errors();
        assert_eq!(errors.len(), 1, "{declarations}: {:?}", diagnostics.messages());
        assert!(
            errors[0].message.contains(message),
            "{declarations}: {}",
            errors[0].message
        );
        assert_eq!(
            &source[errors[0].range.start.as_usize()..errors[0].range.end.as_usize()],
            construct,
            "{declarations}"
        );
    }
}

/// A pattern written for a packed member or element has that packed type
/// and gives it its parts: inside a pattern for an unpacked aggregate, in
/// the initializer of a variable, and in a local of a constant function
/// (IEEE 1800-2017 §10.9.2).
#[test]
fn packed_patterns_inside_aggregates_variables_and_constant_functions() {
    let scope = scope_of_sv(
        "typedef struct packed { logic [3:0] hi, lo; } pair_t; \
         typedef struct { pair_t p; int q; } outer_t; localparam outer_t O = '{'{4'h1, 4'h2}, 7}; \
         localparam pair_t A[2] = '{'{4'h3, 4'h4}, '{lo: 4'h6, hi: 4'h5}}; \
         localparam outer_t B[2] = '{O, '{q: 8, default: '{4'h7, 4'h8}}}; \
         localparam logic [3:0] V[2] = '{'{1'b1, 1'b0, 1'b1, 1'b0}, '{default: 1'b1}}; \
         localparam pair_t D[4] = '{2{4'h1, 4'h2}}; localparam pair_t E[2] = '{default: '{4'h7, 4'h8}}; \
         typedef struct packed { logic [3:0] x; logic [3:0] y; } cell_t; \
         localparam cell_t C[1:0] = '{'{4'h1, 4'h2}, '{4'h3, 4'h4}}; \
         typedef enum logic [1:0] { RED, BLUE } color_t; \
         typedef struct packed { color_t c; logic [3:0] v; } px_t; localparam px_t P = '{BLUE, 4'hA}; \
         pair_t W = '{4'h9, 4'hA}; logic [3:0] X = '{1'b1, 1'b1, 1'b0, 1'b1}; \
         function automatic int f(); pair_t L = '{4'h5, 4'h6}; return L.hi * 16 + L.lo; endfunction \
         function automatic int g(); int K = '{32{1'b1}}; return K; endfunction \
         function automatic int h(); pair_t L; L = '{lo: 4'h6, hi: 4'h5}; return L; endfunction \
         localparam int F = f(); localparam int G = g(); localparam int H = h();",
    );
    let DataType::Array(ArrayType { element, .. }) = scope.get("A").unwrap().ty().unwrap() else {
        unreachable!("`A` is an array")
    };
    assert_eq!(typed_sv(&scope, "W"), **element);
    assert_eq!(typed_sv(&scope, "X"), DataType::vector(4, Sign::Unsigned));
    for (expression, expected) in [
        ("O.p", 0x12),
        ("O.p.hi", 1),
        ("O.q", 7),
        ("A[0]", 0x34),
        ("A[1]", 0x56),
        ("B[1].p", 0x78),
        ("V[0]", 0b1010),
        ("V[1]", 0b1111),
        ("D[0]", 1),
        ("D[1]", 2),
        ("D[3]", 2),
        ("E[0]", 0x78),
        ("E[1]", 0x78),
        ("C[0]", 0x34),
        ("C[1].x", 1),
        ("P", 0x1A),
        ("P.c", 1),
        ("F", 0x56),
        ("G", -1),
        ("H", 0x56),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
}

/// The other forms of assignment pattern are not read yet: one that mixes
/// values with no key and keyed entries, a keyed pattern for a dynamic
/// array or a queue, a data type as the key of a pattern for an
/// associative array, a pattern for a value of a type that
/// has no parts, as a `real`, an enum or a scalar of one bit, a pattern for
/// a union, and a pattern with no type from its context. Each is reported
/// as unsupported where it is written.
#[test]
fn the_other_forms_of_assignment_pattern_are_not_read_yet() {
    for (declarations, construct, message) in [
        (
            "localparam int A[4] = '{2{1, 2}, default: 0};",
            "default: 0",
            "an assignment pattern that mixes values with no key and entries with a key",
        ),
        (
            "localparam int A[2] = '{1, default: 0};",
            "default: 0",
            "an assignment pattern that mixes values with no key and entries with a key",
        ),
        (
            "localparam int A[2] = '{default: 0, 1};",
            "1",
            "an assignment pattern that mixes values with no key and entries with a key",
        ),
        (
            "localparam int A[2] = '{0: 1, 2};",
            "2",
            "an assignment pattern that mixes values with no key and entries with a key",
        ),
        (
            "typedef struct { int a; byte b; } s_t; localparam s_t S = '{1, b: 2};",
            "b: 2",
            "an assignment pattern that mixes values with no key and entries with a key",
        ),
        (
            "typedef struct { int a; byte b; } s_t; localparam s_t S = '{a: 1, default: 2, 3};",
            "3",
            "an assignment pattern that mixes values with no key and entries with a key",
        ),
        (
            "localparam int A[string] = '{int: 1, \"x\": 2};",
            "int",
            "a data type as the key of an entry of an assignment pattern for an associative \
             array",
        ),
        (
            "localparam int A[] = '{0: 1, default: 0};",
            "'{0: 1, default: 0}",
            "a keyed assignment pattern for a dynamic array or a queue",
        ),
        (
            "localparam int A[$] = '{default: 0};",
            "'{default: 0}",
            "a keyed assignment pattern for a dynamic array or a queue",
        ),
        (
            "localparam real R = '{1.5};",
            "'{1.5}",
            "an assignment pattern for a value of type `real`",
        ),
        (
            "typedef enum logic [1:0] { E0, E1 } e_t; localparam e_t E = '{1'b01};",
            "'{1'b01}",
            "an assignment pattern for a value of type `enum logic [1:0] { E0, E1 }`",
        ),
        (
            "localparam logic V = '{1'b1};",
            "'{1'b1}",
            "an assignment pattern for a value of type `logic`",
        ),
        (
            "typedef union { int a; bit b; } u_t; localparam u_t U = '{1, 0};",
            "'{1, 0}",
            "an assignment pattern for a union",
        ),
        (
            "localparam P = '{1, 2};",
            "'{1, 2}",
            "an assignment pattern is not supported yet",
        ),
    ] {
        let source = format!("module m;\n{declarations}\nendmodule\n");
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            diagnostics.errors().is_empty(),
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        let unsupported = diagnostics.unsupported_constructs();
        assert!(!unsupported.is_empty(), "{declarations}: nothing reported");
        let reported = &unsupported[0];
        assert!(
            reported.message.contains(message),
            "{declarations}: {}",
            reported.message
        );
        assert_eq!(
            &source[reported.range.start.as_usize()..reported.range.end.as_usize()],
            construct,
            "{declarations}: the range is not `{construct}`"
        );
    }
    // A pattern that is not the whole right-hand side of an assignment has
    // no type from its context either.
    let scope = scope_of_sv(
        "localparam [7:0] a = 1; function automatic int f(input int x); return x; endfunction",
    );
    for (text, construct) in [
        ("'{1, 2} == '0", "'{1, 2}"),
        ("'{1, 2} + a", "'{1, 2}"),
        ("a ? '{1} : a", "'{1}"),
    ] {
        let node = expr_sv(text);
        let mut diagnostics = Diagnostics::new();
        let _ = common::with_scope(&scope, &mut diagnostics, |evaluator| {
            evaluator.type_of(&node)
        });
        let unsupported = diagnostics.unsupported_constructs();
        assert_eq!(unsupported.len(), 1, "{text}: {:?}", diagnostics.messages());
        assert!(
            unsupported[0].message.contains("an assignment pattern"),
            "{text}: {}",
            unsupported[0].message
        );
        let range = unsupported[0].range;
        let offset = range.start.as_usize() - node.text_range().start.as_usize();
        assert_eq!(
            &node.text()[offset..offset + range.len()],
            construct,
            "{text}"
        );
    }
}

/// The initializer of a variable or a net is typed, not evaluated: a
/// positional assignment pattern in one has its values typed in the types
/// of the elements, and its count and kinds are checked; a keyed one for a
/// struct has each value typed in the member's type, or in the type its key
/// names, and its keys checked.
#[test]
fn assignment_patterns_type_the_initializers_of_variables() {
    let scope = scope_of_sv(
        "typedef struct { int a; byte b; } s_t; int k; \
         int V[2] = '{1, k}; s_t S = '{k, 2}; wire WB[2] = '{1, 1}; \
         real R[2] = '{k, 2.5}; byte W[3] = '{1: k, default: k}; wire [3:0] U[2] = '{0: k, default: 1}; \
         s_t SK = '{b: k, default: k}; s_t SD = '{default: k}; \
         s_t ST = '{int: 1, byte: k, int: k}; s_t SN = '{a: k, byte: k, int: k}; s_t SX = '{bit: k, default: k}; \
         int VT[2] = '{int: k, default: k}; byte WT[2] = '{byte: k, int: k, default: k};",
    );
    assert_eq!(
        scope.get("V").unwrap().ty().unwrap().to_string(),
        "int $ [0:1]"
    );
    assert_eq!(typed_sv(&scope, "V[1]"), DataType::int());
    assert_eq!(typed_sv(&scope, "VT[0]"), DataType::int());
    assert_eq!(
        typed_sv(&scope, "WT[1]"),
        vector(ElementType::Byte, Sign::Signed, &[])
    );
    assert_eq!(typed_sv(&scope, "S.a"), DataType::int());
    assert_eq!(
        typed_sv(&scope, "SK.b"),
        vector(ElementType::Byte, Sign::Signed, &[])
    );
    assert_eq!(
        typed_sv(&scope, "SD.b"),
        vector(ElementType::Byte, Sign::Signed, &[])
    );
    assert_eq!(typed_sv(&scope, "SD.a"), DataType::int());
    assert_eq!(typed_sv(&scope, "ST.a"), DataType::int());
    assert_eq!(
        typed_sv(&scope, "ST.b"),
        vector(ElementType::Byte, Sign::Signed, &[])
    );
    assert_eq!(typed_sv(&scope, "SN.a"), DataType::int());
    assert_eq!(
        typed_sv(&scope, "SN.b"),
        vector(ElementType::Byte, Sign::Signed, &[])
    );
    assert_eq!(typed_sv(&scope, "SX.a"), DataType::int());
    assert_eq!(typed_sv(&scope, "WB[0]"), DataType::logic());
    assert_eq!(
        typed_sv(&scope, "W[2]"),
        vector(ElementType::Byte, Sign::Signed, &[])
    );
    assert_eq!(
        typed_sv(&scope, "U[1]"),
        DataType::vector(4, Sign::Unsigned)
    );
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "V[0]", &mut diagnostics).is_none());
    assert!(
        diagnostics.messages()[0].contains("`V` is a variable"),
        "{:?}",
        diagnostics.messages()
    );
    for (declaration, message) in [
        (
            "int W[2] = (('{1, 2, 3}));",
            "the assignment pattern has 3 values, and `int $ [0:1]` has 2 elements",
        ),
        (
            "int V[1]; int Q[1] = '{V};",
            "`V` is a value of type `int $ [0:0]`, and this element of the assignment pattern has type `int`",
        ),
        (
            "int E[2] = '{0: 1};",
            "gives no value to element `1` of `int $ [0:1]` and has no `default`",
        ),
        (
            "int V[1]; int ET[2] = '{int: V, default: 0};",
            "`V` is a value of type `int $ [0:0]`, and this element of the assignment pattern has type `int`",
        ),
        (
            "int EE[2] = '{0: 1, byte: 2};",
            "gives no value to element `1` of `int $ [0:1]` and has no `default`",
        ),
        (
            "string ES[2] = '{string: 2.5, default: \"a\"};",
            "`2.5` is a value of type `real`, and this element of the assignment pattern has type `string`",
        ),
        (
            "typedef struct { int a; byte b; } s_t; s_t SE = '{a: 1};",
            "gives no value to member `b` of `struct { int a, byte b }` and has no `default`",
        ),
        (
            "typedef struct { int a; byte b; } s_t; s_t SZ = '{z: 1, default: 0};",
            "`z` does not name a member of `struct { int a, byte b }`",
        ),
        (
            "typedef struct { int a; byte b; } s_t; s_t SR = '{a: 1, a: 2, default: 0};",
            "two entries of the assignment pattern give a value to member `a`",
        ),
        (
            "typedef struct { string s; int a; } t_t; t_t SS = '{default: 1.5};",
            "this element of the assignment pattern has type `string`",
        ),
    ] {
        let source = format!("module m;\n{declaration}\nendmodule\n");
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declaration}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|text| text.contains(message)),
            "{declaration}: {:?}",
            diagnostics.messages()
        );
    }
}

/// `$size`, `$left`, `$right`, `$high`, `$low`, `$increment`, `$dimensions`
/// and `$unpacked_dimensions` read a dimension of a type; dimension 1 is the
/// outermost. An integer atom contributes its packed bit range (§20.7).
#[test]
fn array_query_functions_read_the_dimensions() {
    let scope = scope_of_sv(
        "int a [0:3]; int c [2:3][7:0]; logic [3:0][7:0] p [0:1]; int s; int q [$]; int d []; \
         typedef byte row_t [0:1]; row_t rows [3:0]; logic flag; logic [0:0] single; \
         typedef enum logic [0:2] { IDLE } state_t; state_t st; struct packed { bit x; } rec;",
    );
    assert_eq!(typed_sv(&scope, "$size(a)"), DataType::int());
    for (expression, expected) in [
        ("$size(a)", 4),
        ("$left(a)", 0),
        ("$right(a)", 3),
        ("$high(a)", 3),
        ("$low(a)", 0),
        ("$increment(a)", -1),
        ("$dimensions(a)", 2),
        ("$size(a, 2)", 32),
        ("$unpacked_dimensions(a)", 1),
        ("$size(c)", 2),
        ("$left(c)", 2),
        ("$right(c)", 3),
        ("$high(c)", 3),
        ("$low(c)", 2),
        ("$increment(c)", -1),
        ("$size(c, 2)", 8),
        ("$left(c, 2)", 7),
        ("$right(c, 2)", 0),
        ("$high(c, 2)", 7),
        ("$low(c, 2)", 0),
        ("$increment(c, 2)", 1),
        ("$size(p)", 2),
        ("$size(p, 2)", 4),
        ("$size(p, 3)", 8),
        ("$left(p, 2)", 3),
        ("$left(p, 3)", 7),
        ("$dimensions(p)", 3),
        ("$unpacked_dimensions(p)", 1),
        ("$size(s)", 32),
        ("$left(s)", 31),
        ("$right(s)", 0),
        ("$high(s)", 31),
        ("$low(s)", 0),
        ("$increment(s)", 1),
        ("$dimensions(s)", 1),
        ("$unpacked_dimensions(s)", 0),
        ("$dimensions(rows)", 3),
        ("$unpacked_dimensions(rows)", 2),
        ("$size(rows, 2)", 2),
        ("$size(rows, 3)", 8),
        ("$dimensions(flag)", 0),
        ("$dimensions(single)", 1),
        ("$left(st)", 0),
        ("$right(st)", 2),
        ("$dimensions(rec)", 1),
        ("$left(q)", 0),
        ("$increment(d)", -1),
        ("$size(8'hFF)", 8),
        ("$size(8'hFF, 1)", 8),
        ("$left(8'hFF)", 7),
        ("$right(8'hFF)", 0),
        ("$bits(a)", 128),
        ("$bits(c)", 512),
        ("$bits(p)", 64),
        ("$bits(\"abc\")", 24),
        ("$bits(s)", 32),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    // A dimension without bounds has no size where a constant is needed, an
    // error at the argument, and the type alone where none is, as `size` has.
    for expression in ["$size(q)", "$size(d)", "$right(q)", "$high(d)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, expression, &mut diagnostics),
            DataType::int(),
            "{expression}"
        );
        assert!(diagnostics.is_empty(), "{expression}: {diagnostics:?}");
        let mut diagnostics = Diagnostics::new();
        assert!(eval_sv_diags(&scope, expression, &mut diagnostics).is_none());
        assert!(
            diagnostics.messages()[0].contains("not constant"),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }
    for expression in ["$size(a, 3)", "$size(a, 0)", "$size(s, 2)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, expression, &mut diagnostics),
            DataType::Error,
            "{expression}"
        );
        assert!(!diagnostics.messages().is_empty(), "{expression}");
    }
}

/// `$bits` and the array query functions read a type named with packed
/// dimensions after its name, `T [1:0]` for a type parameter and `[3:0]`
/// after a typedef, as a packed array of that type (IEEE 1800-2017 A.2.2.1,
/// §7.4.1), as Verilator 5.054 reads it: `$bits(T [1:0])` is 8 for
/// `logic [3:0]`, `$size` 2 and `$left` 1. A select of a type that is no
/// range writes no data type (#523).
#[test]
fn a_type_named_with_packed_dimensions_is_a_packed_array_of_it() {
    let scope =
        scope_of_sv("parameter type T = logic [3:0]; typedef bit [1:0] pair_t; logic [7:0] V;");
    for (expression, expected) in [
        ("$bits(T [1:0])", 8),
        ("$size(T [1:0])", 2),
        ("$left(T [1:0])", 1),
        ("$right(T [1:0])", 0),
        ("$dimensions(T [1:0])", 2),
        ("$unpacked_dimensions(T [1:0])", 0),
        ("$bits(T [1:0][0:3])", 32),
        ("$bits(pair_t [3:0])", 8),
        ("$size(pair_t [3:0])", 4),
        ("$left(pair_t [3:0])", 3),
        // A type alone, and a value with a select, read as before.
        ("$bits(T)", 4),
        ("$size(V[3:0])", 4),
        ("$bits(V[3:0])", 4),
    ] {
        assert_eq!(
            typed_sv(&scope, expression),
            DataType::int(),
            "{expression}"
        );
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    // A bit select of a type is no data type.
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        eval_sv_diags(&scope, "$bits(T [1])", &mut diagnostics),
        None
    );
    assert!(
        diagnostics
            .messages()
            .iter()
            .any(|message| message.contains("a range is `[msb:lsb]`")),
        "{:?}",
        diagnostics.messages()
    );
}

/// A string has no dimension of its type (IEEE 1800-2017 §20.7). A string
/// value stands as the packed constant of its characters, one byte each and
/// one NUL byte for none (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §5.9),
/// which is how Icarus Verilog 13.0 reads it in the array query functions:
/// `$size` 24 and `$left` 23 for `"abc"`, where Verilator 5.054 answers 24
/// to each. The value gives the dimension, read only where a value is asked
/// for; a string variable has none, and the call is then of type `int`
/// with no value, as `$bits` of it is (#523).
#[test]
fn array_queries_of_a_string_value_read_its_bytes() {
    let scope = scope_of_sv(
        "localparam string S = \"abc\"; localparam string E = \"\"; localparam string A[2] = '{\"ab\", \"cdef\"}; string v;\
         function automatic int string_size(input string s); return $size(s); endfunction",
    );
    for (expression, expected) in [
        ("$size(S)", 24),
        ("$left(S)", 23),
        ("$right(S)", 0),
        ("$high(S)", 23),
        ("$low(S)", 0),
        ("$increment(S)", 1),
        ("$dimensions(S)", 1),
        ("$unpacked_dimensions(S)", 0),
        ("$size(S, 1)", 24),
        ("$left(S, 1)", 23),
        // A string of no character is one NUL byte.
        ("$size(E)", 8),
        ("$left(E)", 7),
        ("$dimensions(E)", 1),
        // A string literal is the packed constant it stands for.
        ("$size(\"AB\")", 16),
        ("$left(\"AB\")", 15),
        // An array of strings keeps its unpacked dimension first, and its
        // element's bytes after it.
        ("$size(A)", 2),
        ("$left(A)", 0),
        ("$unpacked_dimensions(A)", 1),
        ("$dimensions(A)", 2),
        ("$size(A, 2)", 16),
        ("$left(A, 2)", 15),
        ("$size(A[1])", 32),
        ("$left(A[1])", 31),
        ("$dimensions(A[1])", 1),
        // A character of a string is a byte.
        ("$size(S[1])", 8),
        ("string_size(S)", 24),
        ("string_size(E)", 8),
    ] {
        assert_eq!(
            typed_sv(&scope, expression),
            DataType::int(),
            "{expression}"
        );
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "$bits(S)").to_i128(), Some(24));
    assert_eq!(eval_sv(&scope, "$bits(E)").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "$size(S) == $bits(S)").to_i128(), Some(1));
    // The type `string` alone has no dimension: one element, as `$size`
    // reads a type with none.
    assert_eq!(eval_sv(&scope, "$size(string)").to_i128(), Some(1));
    assert_eq!(eval_sv(&scope, "$dimensions(string)").to_i128(), Some(0));
    // A dimension past the one the string gives is an error.
    for expression in ["$size(S, 2)", "$size(S, 0)", "$size(S, 4'bx)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(eval_sv_diags(&scope, expression, &mut diagnostics), None);
        assert!(!diagnostics.messages().is_empty(), "{expression}");
    }
    // A string variable has no value to read: the call is typed `int`
    // without a value, a variable's initializer type-checks, and a constant
    // expression reports the variable.
    assert_eq!(typed_sv(&scope, "$size(v)"), DataType::int());
    assert_eq!(typed_sv(&scope, "$dimensions(v)"), DataType::int());
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "$size(v)", &mut diagnostics).is_none());
    assert!(
        diagnostics
            .messages()
            .iter()
            .any(|message| message.contains("`v` is a variable")),
        "{:?}",
        diagnostics.messages()
    );
    // In a branch a known condition leaves, the call is typed and not
    // evaluated.
    for expression in ["1 ? 4 : $size(S, 1)", "1 ? 4 : $size(v)"] {
        let mut diagnostics = Diagnostics::new();
        let ty = typed_sv_diags(&scope, expression, &mut diagnostics);
        assert_eq!(ty.bit_width(), Some(32), "{expression}: {ty}");
        assert!(diagnostics.messages().is_empty(), "{expression}");
    }
}

/// The container's own bounds, counts and length of an array of strings are
/// read from its type, not from the first string: a fixed array that is a
/// variable and an empty queue still answer, and a skipped arm still checks
/// the dimension it names without reading the string (#523).
#[test]
fn array_queries_of_strings_read_the_container_without_its_contents() {
    let scope = scope_of_sv(
        r#"string words[2:4], s;
           localparam string Q[$] = '{}, R[$] = '{"abc"};
           localparam string S = "abc";
           function automatic int f();
               return $size(words)*100 + $left(words)*10 + $unpacked_dimensions(words);
           endfunction"#,
    );
    for (expression, expected) in [
        ("$size(Q)", 0),
        ("$dimensions(Q)", 2),
        ("$unpacked_dimensions(Q)", 1),
        ("$size(R)", 1),
        ("$dimensions(R)", 2),
        ("$unpacked_dimensions(R)", 1),
        ("$dimensions(words)", 2),
        ("$unpacked_dimensions(words)", 1),
        ("$dimensions(s)", 1),
        ("$unpacked_dimensions(s)", 0),
        ("$right(s)", 0),
        ("$low(words, 2)", 0),
        ("$increment(Q, 2)", 1),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "f()").to_i128(), Some(321));
    for expression in ["1 ? 4 : $size(S, 2)", "0 ? 4 : $size(S, 2)"] {
        let mut diagnostics = Diagnostics::new();
        let _ = typed_sv_diags(&scope, expression, &mut diagnostics);
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains("dimension")),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }
}

/// `$bits`, `$clog2` and the array query functions take positional
/// arguments, none named and none omitted, and a bare identifier with no
/// `with` clause (IEEE 1800-2017 Annex A.8.2). Icarus Verilog 13.0 reports
/// `` The system function `$size` has no argument called `v`. `` and
/// `` The function $onehot0 has been called with missing/empty parameters.
/// `` and Verilator 5.054 a syntax error. The typing layer read a named
/// argument and a trailing comma silently; it refuses each as elaboration
/// does, the named argument where it is written and the rest at the call
/// (#523).
#[test]
fn size_queries_refuse_a_named_argument_an_omitted_one_and_a_with_clause() {
    let scope = scope_of_sv("localparam [7:0] V = 8'h12; localparam int A[2] = '{1, 2};");
    for (expression, named, name) in [
        ("$clog2(.x(1))", ".x(1)", "clog2"),
        ("$bits(.x(V))", ".x(V)", "bits"),
        ("$size(.v(V))", ".v(V)", "size"),
        ("$size(V, .d(1))", ".d(1)", "size"),
        ("$dimensions(.x(A))", ".x(A)", "dimensions"),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, expression, &mut diagnostics),
            None,
            "{expression}"
        );
        assert_eq!(
            diagnostics
                .errors()
                .iter()
                .map(|e| e.message.as_str())
                .collect::<Vec<_>>(),
            [format!("`${name}` takes no named argument")],
            "{expression}"
        );
        // The report is at the named argument alone.
        let node = expr_sv(expression);
        let error = &diagnostics.errors()[0];
        let offset = node.text_range().start.as_usize();
        let text = node.text()
            [error.range.start.as_usize() - offset..error.range.end.as_usize() - offset]
            .to_string();
        assert_eq!(text, named, "{expression}");
    }
    for (expression, message) in [
        ("$bits(V,)", "`$bits` takes one argument"),
        ("$bits(,)", "`$bits` takes one argument"),
        ("$bits(V, V)", "`$bits` takes one argument"),
        ("$clog2(V,)", "`$clog2` takes one argument"),
        ("$clog2(V, 2)", "`$clog2` takes one argument"),
        ("$size(V,)", "`$size` takes one or two arguments"),
        ("$size(,)", "`$size` takes one or two arguments"),
        ("$size()", "`$size` takes one or two arguments"),
        ("$size(V, 1, 2)", "`$size` takes one or two arguments"),
        ("$dimensions(V, 1)", "`$dimensions` takes one argument"),
        (
            "$unpacked_dimensions(V,)",
            "`$unpacked_dimensions` takes one argument",
        ),
        (
            "$size(V) with (0)",
            "`$size` does not accept a `with` clause",
        ),
        (
            "$bits(V) with (0)",
            "`$bits` does not accept a `with` clause",
        ),
        (
            "$clog2(V) with (0)",
            "`$clog2` does not accept a `with` clause",
        ),
        (
            "$size.extra(V)",
            "`$size` requires a bare system function identifier",
        ),
        (
            "$bits.extra(V)",
            "`$bits` requires a bare system function identifier",
        ),
        (
            "$clog2[0](V)",
            "`$clog2` requires a bare system function identifier",
        ),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, expression, &mut diagnostics),
            None,
            "{expression}"
        );
        let messages: Vec<_> = diagnostics
            .errors()
            .iter()
            .map(|e| e.message.as_str())
            .collect();
        assert_eq!(messages, [message], "{expression}");
    }
    // A call with no argument list at all takes none it may use.
    let mut diagnostics = Diagnostics::new();
    assert_eq!(eval_sv_diags(&scope, "$bits", &mut diagnostics), None);
    assert_eq!(
        diagnostics.errors()[0].message,
        "`$bits` takes one argument"
    );
    // The forms the functions take.
    for expression in [
        "$bits(V)",
        "$clog2(V)",
        "$size(V)",
        "$size(V, 1)",
        "$size(A, 2)",
        "$dimensions(A)",
        "$unpacked_dimensions(A)",
    ] {
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, expression, &mut diagnostics).is_some(),
            "{expression}"
        );
        assert!(diagnostics.messages().is_empty(), "{expression}");
    }
}

/// The array query functions are of IEEE 1800 alone (§20.7): in Verilog-2005
/// each is an error at the call, as elaboration reports one.
#[test]
fn array_queries_require_systemverilog() {
    let scope = scope_of("reg [7:0] r;");
    for name in [
        "$size",
        "$left",
        "$right",
        "$high",
        "$low",
        "$increment",
        "$dimensions",
        "$unpacked_dimensions",
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_diags(&scope, &format!("{name}(r)"), &mut diagnostics),
            DataType::Error,
            "{name}"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains(&format!("`{name}` requires SystemVerilog"))),
            "{name}: {:?}",
            diagnostics.messages()
        );
    }
}

/// A dimension that calls a function is read as the shape of the call's
/// result where no value is asked for, and which dimension it names is then
/// unknown: it is not dimension 1, the dynamic outer one of `a`, whose size is
/// no constant (IEEE 1800-2017 §20.7, §11.4.11). The selected and the skipped
/// arm both type and give their values, and the dimension is checked when a
/// value is required.
#[test]
fn a_deferred_array_query_dimension_is_not_dimension_one() {
    let scope = scope_of_sv("int a []; function automatic int dim(); return 2; endfunction");
    for (expression, expected) in [
        ("1 ? $size(a, dim()) : 0", 32),
        ("0 ? 0 : $size(a, dim())", 32),
        ("1 ? 42 : $size(a, dim())", 42),
        ("0 ? $size(a, dim()) : 42", 42),
        ("0 + $size(a, dim())", 32),
        ("$size(a, 2)", 32),
    ] {
        assert!(typed_sv(&scope, expression).is_integral(), "{expression}");
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    // A skipped dimension still has to denote an integral value.
    let scope_with_real = scope_of_sv(
        "int a []; typedef int T; function automatic real dim(); return 2.0; endfunction",
    );
    for expression in ["1 ? 42 : $size(a, dim())", "1 ? 42 : $size(a, T)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope_with_real, expression, &mut diagnostics),
            None,
            "{expression}"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains("positive constant")),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }

    // The dimension is still checked where a value is required.
    for expression in ["$size(a, 0 * dim())", "$size(a, dim() - 2)", "$size(a, 1)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, expression, &mut diagnostics),
            None,
            "{expression}"
        );
        assert!(!diagnostics.messages().is_empty(), "{expression}");
    }
}

/// The bits of an integral value: `$countones`, `$onehot`, `$onehot0` and
/// `$isunknown` (IEEE 1800-2017 clause 20).
#[test]
fn bit_query_functions() {
    let scope = scope_of_sv("");
    assert_eq!(typed_sv(&scope, "$countones(4'hF)"), DataType::int());
    assert_eq!(typed_sv(&scope, "$onehot(4'h1)"), DataType::bit());
    for (expression, expected) in [
        ("$countones(4'b1011)", 3),
        ("$countones(16'h0000)", 0),
        ("$countones(16'hFFFF)", 16),
        // The bits that are one are counted; an `x` or a `z` is not one.
        ("$countones(4'b1x01)", 2),
        ("$countones(4'bzzzz)", 0),
    ] {
        let value = eval_sv(&scope, expression);
        assert_eq!(value.to_i128(), Some(expected), "{expression}");
    }
    assert_eq!(eval_sv(&scope, "$onehot(4'b0010)"), bit_value(true));
    assert_eq!(eval_sv(&scope, "$onehot(4'b0011)"), bit_value(false));
    assert_eq!(eval_sv(&scope, "$onehot(4'b0000)"), bit_value(false));
    assert_eq!(eval_sv(&scope, "$onehot(4'b0x10)"), bit_value(true));
    assert_eq!(eval_sv(&scope, "$onehot(4'b0x00)"), bit_value(false));
    assert_eq!(eval_sv(&scope, "$onehot0(4'b0010)"), bit_value(true));
    assert_eq!(eval_sv(&scope, "$onehot0(4'b0000)"), bit_value(true));
    assert_eq!(eval_sv(&scope, "$onehot0(4'b0011)"), bit_value(false));
    assert_eq!(eval_sv(&scope, "$onehot0(4'bxx00)"), bit_value(true));
    assert_eq!(eval_sv(&scope, "$isunknown(4'b1011)"), bit_value(false));
    assert_eq!(eval_sv(&scope, "$isunknown(4'b10x1)"), bit_value(true));
    assert_eq!(eval_sv(&scope, "$isunknown(4'b1z01)"), bit_value(true));
}

#[test]
fn bit_query_typing_reports_invalid_calls() {
    let scope = scope_of_sv("");
    for (expression, reason) in [
        (
            "$onehot.member(1)",
            "requires a bare system function identifier",
        ),
        (
            "$onehot[0](1)",
            "requires a bare system function identifier",
        ),
        ("$onehot(1) with (item)", "does not accept a `with` clause"),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(eval_sv_diags(&scope, expression, &mut diagnostics), None);
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|msg| msg.contains(reason)),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }
}

/// A system function has no argument of a name: `list_of_arguments` gives
/// the named form to a function or a task of the design alone (IEEE 1800-2017
/// Annex A.8.2), and each bit-vector query takes one positional argument.
/// Icarus Verilog 13.0 reports `` The system function `$countones` has no
/// argument called `x`. `` and Verilator 5.050 a syntax error. The typing
/// layer read a named argument silently; it refuses it as elaboration does,
/// at the argument (#522).
#[test]
fn bit_query_typing_rejects_a_named_argument() {
    let scope = scope_of_sv("localparam logic [7:0] V = 8'h42;");
    for (expression, name) in [
        ("$countones(.x(V))", "countones"),
        ("$onehot(.x(V))", "onehot"),
        ("$onehot0(.x(V))", "onehot0"),
        ("$isunknown(.x(V))", "isunknown"),
        ("$countbits(V, .mode('1))", "countbits"),
    ] {
        let node = expr_sv(expression);
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, expression, &mut diagnostics),
            None,
            "{expression}"
        );
        assert!(
            diagnostics.errors().is_empty(),
            "{expression}: {:?}",
            diagnostics.all()
        );
        let [unsupported] = diagnostics.unsupported_constructs() else {
            panic!("{expression}: {:?}", diagnostics.all())
        };
        assert_eq!(
            unsupported.message,
            format!("a named argument to `${name}` is not supported yet"),
            "{expression}"
        );
        // The range is the named argument alone.
        let offset = node.text_range().start.as_usize();
        let (start, end) = unsupported.range.as_usize();
        let text = &node.text()[start - offset..end - offset];
        assert!(text.to_string().starts_with('.'), "{expression}: {text}");
    }
}

/// A bit-vector query takes one argument, and a written one. The comma of
/// `(v,)` is an omitted argument beside `v` (IEEE 1800-2017 Annex A.8.2):
/// Icarus Verilog 13.0 reports `` The function $onehot0 has been called with
/// missing/empty parameters. `` and Verilator 5.050 a syntax error. A data
/// type keyword or a lone `null`, of the `chandle` type (§6.14), is no
/// bit-stream expression: each reference refuses `$countones(int)`, Icarus
/// Verilog 13.0 with `` Type names are not valid expressions here. ``.
#[test]
fn bit_query_typing_takes_one_written_argument() {
    let scope = scope_of_sv("localparam logic [7:0] V = 8'h42;");
    for expression in [
        "$countones()",
        "$countones(V,)",
        "$countones(, V)",
        "$countones(V, V)",
    ] {
        let node = expr_sv(expression);
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, expression, &mut diagnostics),
            None,
            "{expression}"
        );
        let every = diagnostics.all();
        let [error] = every.as_slice() else {
            panic!("{expression}: {:?}", diagnostics.all())
        };
        assert_eq!(
            error.message, "`$countones` takes one argument",
            "{expression}"
        );
        // The range is the whole call.
        assert_eq!(error.range, node.text_range(), "{expression}");
    }
    for (expression, message) in [
        (
            "$countones(int)",
            "`$countones` requires a bit-stream expression",
        ),
        (
            "$isunknown(null)",
            "`$isunknown` requires a bit-stream expression",
        ),
        (
            "$countbits(int, '1)",
            "`$countbits` requires a bit-stream expression",
        ),
        (
            "$countbits(V, int)",
            "`$countbits` requires a control bit: '0, '1, 'x or 'z",
        ),
        (
            "$countbits(V, null)",
            "`$countbits` requires a control bit: '0, '1, 'x or 'z",
        ),
    ] {
        let node = expr_sv(expression);
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, expression, &mut diagnostics),
            None,
            "{expression}"
        );
        let every = diagnostics.all();
        let [error] = every.as_slice() else {
            panic!("{expression}: {:?}", diagnostics.all())
        };
        assert_eq!(error.message, message, "{expression}");
        // The range is the argument alone.
        let offset = node.text_range().start.as_usize();
        let (start, end) = error.range.as_usize();
        let text = &node.text()[start - offset..end - offset];
        assert!(
            ["int", "null"].contains(&&*text.to_string()),
            "{expression}: {text}"
        );
    }
}

/// `$countbits` counts the bits of a value that have one of the values its
/// control bits name, `'0`, `'1`, `'x` and `'z`, and gives an `int` (IEEE
/// 1800-2017 §20.9).
#[test]
fn countbits_counts_the_bits_a_control_bit_names() {
    let scope = scope_of_sv("localparam logic [7:0] v = 8'b1xz0_1010; int idx;");
    assert_eq!(typed_sv(&scope, "$countbits(v, '1)"), DataType::int());
    for (expression, expected) in [
        ("$countbits(v, '1)", 3),
        ("$countbits(v, '0)", 3),
        ("$countbits(v, 'x)", 1),
        ("$countbits(v, 'z)", 1),
        ("$countbits(v, '0, '1)", 6),
        ("$countbits(v, '1, '1)", 3),
        ("$countbits(v, '0, '1, 'x, 'z)", 8),
        ("$countbits(v, 1'b1)", 3),
        ("$countbits(8'hF0, 32'd1)", 4),
        ("$countbits(4'bzzzz, 'z)", 4),
        ("$countbits(4'bzzzz, 'x)", 0),
    ] {
        let value = eval_sv(&scope, expression);
        assert_eq!(value.to_i128(), Some(expected), "{expression}");
    }
    // A control bit that is not constant gives the type and no value, and
    // is an error where a constant is required.
    assert_eq!(typed_sv(&scope, "$countbits(v, idx)"), DataType::int());
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        eval_sv_diags(&scope, "$countbits(v, idx)", &mut diagnostics),
        None
    );
    assert!(!diagnostics.messages().is_empty());
}

#[test]
fn countbits_typing_reports_invalid_calls() {
    let scope = scope_of_sv("localparam logic [7:0] v = 8'hA5;");
    for (expression, reason) in [
        (
            "$countbits(v)",
            "takes a value and one or more control bits",
        ),
        ("$countbits()", "takes a value and one or more control bits"),
        ("$countbits(v, , '1)", "takes no empty argument"),
        ("$countbits(v, '1,)", "takes no empty argument"),
        ("$countbits(v, 0.5)", "requires a control bit"),
        ("$countbits(0.5, '1)", "requires a bit-stream expression"),
        (
            "$countbits(v, '1) with (item)",
            "does not accept a `with` clause",
        ),
        (
            "$countbits.member(v, '1)",
            "requires a bare system function identifier",
        ),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, expression, &mut diagnostics),
            None,
            "{expression}"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|msg| msg.contains(reason)),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }
}

/// Every control of `$countbits` is checked, whatever order the controls
/// stand in: a control without a constant value leaves the result unknown
/// and does not end the check of the rest, and a real control is refused
/// where it is written.
#[test]
fn countbits_typing_checks_every_control() {
    let scope = scope_of_sv("localparam logic [7:0] v = 8'h42; int idx;");
    for (expression, reason) in [
        ("$countbits(v, idx, missing)", "missing"),
        ("$countbits(v, missing, idx)", "missing"),
        ("$countbits(v, idx, 1.5)", "requires a control bit"),
        ("$countbits(v, 1.5, idx)", "requires a control bit"),
    ] {
        let mut diagnostics = Diagnostics::new();
        typed_sv_diags(&scope, expression, &mut diagnostics);
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|msg| msg.contains(reason)),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }
    assert_eq!(typed_sv(&scope, "$countbits(v, idx, '1)"), DataType::int());
}

/// A control of `$countbits` is one of `'0`, `'1`, `'x` and `'z` (IEEE
/// 1800-2017 §20.9): a real or a string is none of them, an error at the
/// control bit where it is written. Icarus Verilog 13.0 refuses the call and
/// Verilator converts the real, the disagreement
/// `docs/elaboration-coverage.md` records; the standard is with Icarus
/// Verilog, so the typing layer reports it as elaboration does.
#[test]
fn countbits_typing_rejects_a_control_that_is_no_control_bit_at_the_control() {
    let scope = scope_of_sv(
        "localparam logic [7:0] v = 8'h42; localparam real R = 1.5; localparam string S = \"ab\";",
    );
    for (expression, control) in [
        ("$countbits(v, 0.5)", "0.5"),
        ("$countbits(v, R)", "R"),
        ("$countbits(v, '1, S)", "S"),
        ("$countbits(v, 2.5, '1)", "2.5"),
    ] {
        let node = expr_sv(expression);
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, expression, &mut diagnostics),
            None,
            "{expression}"
        );
        let every = diagnostics.all();
        let [error] = every.as_slice() else {
            panic!("{expression}: {:?}", diagnostics.all())
        };
        assert_eq!(
            error.message, "`$countbits` requires a control bit: '0, '1, 'x or 'z",
            "{expression}"
        );
        let offset = node.text_range().start.as_usize();
        let (start, end) = error.range.as_usize();
        let text = &node.text()[start - offset..end - offset];
        assert_eq!(text, control, "{expression}");
    }
}

/// A string literal control reads by its low bit with or without
/// parentheses (IEEE 1800-2017 §5.9, §20.9): `"A"` is `8'h41`.
#[test]
fn countbits_typing_reads_a_string_literal_control_both_ways() {
    let scope = scope_of_sv("localparam logic [3:0] v = 4'b1011;");
    for expression in ["$countbits(v, \"A\")", "$countbits(v, (\"A\"))"] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(3),
            "{expression}"
        );
    }
}

/// System function names are case-sensitive (IEEE 1800-2017 §5.6.3).
#[test]
fn countbits_typing_matches_the_name_as_written() {
    let scope = scope_of_sv("localparam logic [7:0] v = 8'h42;");
    for expression in ["$COUNTBITS(v, '1)", "$CountBits(v, '1)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, expression, &mut diagnostics),
            None,
            "{expression}"
        );
        assert!(!diagnostics.errors().is_empty(), "{expression}");
    }
}

/// System function names are case-sensitive (IEEE 1800-2017 §5.6.3): a
/// constant system function is matched as written, in every family, and
/// a wrong case or an extra dollar sign is reported at the call.
#[test]
fn constant_system_functions_typing_match_the_name_as_written() {
    let scope = scope_of_sv("localparam logic [7:0] v = 8'h42;");
    for (expression, written, meant) in [
        ("$COUNTONES(v)", "$COUNTONES", "$countones"),
        ("$BITS(v)", "$BITS", "$bits"),
        ("$CLOG2(8)", "$CLOG2", "$clog2"),
        ("$SIZE(v)", "$SIZE", "$size"),
        ("$RTOI(1.2)", "$RTOI", "$rtoi"),
        ("$SIGNED(v)", "$SIGNED", "$signed"),
        ("$LN(1)", "$LN", "$ln"),
        ("$CountOnes(v)", "$CountOnes", "$countones"),
        ("$$clog2(8)", "$$clog2", "$clog2"),
        ("$$$BiTs(v)", "$$$BiTs", "$bits"),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, expression, &mut diagnostics),
            None,
            "{expression}"
        );
        let [error] = diagnostics.errors() else {
            panic!("{expression}: {:?}", diagnostics.all())
        };
        assert_eq!(
            error.message,
            format!("`{written}` is not a system function; did you mean `{meant}`?"),
            "{expression}"
        );
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{expression}"
        );
        // The whole call: `module m;\nwire w = ` is the 19 characters before.
        let start = iapyx_syntax::TextSize::of(19);
        assert_eq!(
            error.range,
            iapyx_syntax::TextRange::new(
                start,
                start + iapyx_syntax::TextSize::of(expression.len())
            ),
            "{expression}"
        );
    }
    for (expression, value) in [
        ("$countones(v)", 2),
        ("$bits(v)", 8),
        ("$clog2(8)", 3),
        ("$size(v)", 8),
        ("$rtoi(1.2)", 1),
        ("$signed(v)", 66),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(value),
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "$ln(1)"), Value::Real(0.0));
}

/// The bit-vector queries and `$countbits` read a fixed-size unpacked value
/// of bit-stream types as one stream: the bits of each element of an array
/// from the left bound of its outermost range on, and of each member of a
/// struct as declared, through the aggregates among them (IEEE 1800-2017
/// §20.9, §6.24.3). `$countones` counts the bits that are one, `$onehot` and
/// `$onehot0` ask whether exactly one or at most one bit is, `$isunknown`
/// whether any bit is `x` or `z`, and a bit that is `x` or `z` is not one.
/// The result has the type it has of an integral operand.
#[test]
fn bit_vector_queries_read_a_fixed_size_unpacked_value() {
    let scope = scope_of_sv(
        "localparam int A[2] = '{1, 2}; \
         localparam int O[2] = '{0, 4}; localparam int T[2] = '{1, 1}; \
         localparam logic L[2] = '{1'b0, 1'bx}; localparam logic Z[2] = '{1'b1, 1'bz}; \
         localparam logic [3:0] V[2] = '{4'b1x01, 4'bz0z1}; \
         localparam byte B[3] = '{1, 0, 0}; \
         localparam int M[2][2] = '{'{5, 6}, '{7, 8}}; \
         typedef struct packed { logic [3:0] x; logic [3:0] y; } cell_t; \
         localparam cell_t C[2] = '{8'hA5, 8'h3C}; \
         typedef struct { byte a; bit [3:0] b; } s_t; \
         localparam s_t S = '{a: 8'd5, b: 4'h3}; \
         typedef struct { byte a; logic [3:0] b; } w_t; localparam w_t X = '{a: 8'd5, b: 4'bx010}; \
         localparam s_t R[2] = '{'{0, 4'h1}, '{0, 4'h2}}; \
         typedef struct { int i; bit b[2]; } u_t; localparam u_t U = '{3, '{1, 0}}; \
         typedef enum logic [1:0] { e0, e1, e2 } e_t; localparam e_t E[2] = '{e1, e2};",
    );
    for (expression, ty) in [
        ("$countones(A)", DataType::int()),
        ("$countbits(A, '1)", DataType::int()),
        ("$onehot(A)", DataType::bit()),
        ("$onehot0(A)", DataType::bit()),
        ("$isunknown(A)", DataType::bit()),
    ] {
        assert_eq!(typed_sv(&scope, expression), ty, "{expression}");
    }
    for (expression, expected) in [
        ("$countones(A)", 2),
        ("$onehot(A)", 0),
        ("$onehot0(A)", 0),
        ("$isunknown(A)", 0),
        ("$countbits(A, '1)", 2),
        ("$countbits(A, '0)", 62),
        ("$countbits(A, 'x, 'z)", 0),
        ("$onehot(O)", 1),
        ("$onehot0(O)", 1),
        ("$onehot(T)", 0),
        ("$onehot0(T)", 0),
        ("$isunknown(L)", 1),
        ("$isunknown(Z)", 1),
        ("$countones(L)", 0),
        ("$onehot0(L)", 1),
        ("$countones(V)", 3),
        ("$countbits(V, 'x)", 1),
        ("$countbits(V, 'z)", 2),
        ("$onehot0(V)", 0),
        ("$onehot(B)", 1),
        ("$onehot0(B)", 1),
        ("$countbits(B, '1)", 1),
        ("$countones(M)", 8),
        ("$countones(M[1])", 4),
        ("$countones(C)", 8),
        ("$onehot0(C)", 0),
        ("$countones(S)", 4),
        ("$isunknown(S)", 0),
        ("$countones(X)", 3),
        ("$isunknown(X)", 1),
        ("$countbits(X, 'x)", 1),
        ("$countones(R)", 2),
        ("$isunknown(R)", 0),
        ("$countones(U)", 3),
        ("$countones(E)", 2),
        ("$onehot(E[0])", 1),
        ("{$onehot(O), 1'b1}", 3),
        ("$countones(A) + $countbits(A, '1)", 4),
        ("($onehot(O) ? 5 : 6)", 5),
        ("($isunknown(L) ? 5 : 6)", 5),
    ] {
        let value = eval_sv(&scope, expression);
        assert_eq!(value.to_i128(), Some(expected), "{expression}");
    }
}

/// In a constant function the queries read a local array, an argument, a
/// local of two dimensions and a row of it, a struct local, an array of
/// structs and a member of one of its elements, an array of enum elements,
/// and a local array an assignment gives a value, as they read a constant
/// of the scope (IEEE 1800-2017 §20.9, §6.24.3).
#[test]
fn bit_vector_queries_read_an_unpacked_value_in_a_constant_function() {
    let scope = scope_of_sv(
        "typedef struct { byte a; bit [3:0] b[2]; } s_t; \
         typedef enum logic [1:0] { e0, e1, e2 } e_t; \
         function automatic int bq_local(); int L[3] = '{3, 5, 6}; return $countones(L); endfunction \
         function automatic int bq_arg(input int a[2]); return $countbits(a, '0, '1); endfunction \
         function automatic int bq_row(); int M[2][2] = '{'{5, 6}, '{7, 8}}; \
             return $countones(M) * 10 + $countones(M[1]); endfunction \
         function automatic int bq_struct(); s_t S = '{a: 8'h03, b: '{4'h1, 4'hF}}; \
             return $countones(S) * 10 + $isunknown(S); endfunction \
         function automatic int bq_logic(); logic L[2] = '{1'bx, 1'b0}; \
             return $isunknown(L) * 10 + $onehot0(L); endfunction \
         function automatic int bq_enum(); e_t E[2] = '{e1, e2}; \
             return $countones(E) * 10 + $onehot(E); endfunction \
         function automatic int bq_structs(); s_t R[2] = '{'{0, '{4'h1, 4'h2}}, '{0, '{4'h4, 4'h8}}}; \
             return $isunknown(R) * 100 + $onehot(R[0].b[0]) * 10 + $countones(R); endfunction \
         function automatic int bq_loop(); int L[4] = '{0, 0, 0, 0}; int n = 0; \
             for (int i = 0; i < 4; i++) begin L[i] = i + 1; n = n * 10 + $countones(L); end \
             return n; endfunction",
    );
    for (call, expected) in [
        ("bq_local()", 6),
        ("bq_arg('{10, 12})", 64),
        ("bq_row()", 84),
        ("bq_struct()", 70),
        ("bq_logic()", 11),
        ("bq_enum()", 20),
        ("bq_structs()", 14),
        ("bq_loop()", 1245),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
    }
}

/// The queries are typed where no value is read, as where one is: in a call
/// a constant does not run and in the initializer of a runtime variable an
/// unpacked operand gives the type of the result and no diagnostic, and an
/// aggregate with a member that is of no bit-stream type is an error at the
/// operand there too (IEEE 1800-2017 §20.9, §6.24.3).
#[test]
fn bit_vector_queries_of_an_unpacked_value_are_typed_where_no_value_is_read() {
    for (item, name, typed) in [
        ("localparam int R = 1 ? 0 : f();", "R", Some(0)),
        (
            "int R = $countones(N) + $onehot0(N) + $isunknown(N) + $countbits(N, '1);",
            "R",
            None,
        ),
    ] {
        let source = format!(
            "module m; function automatic int f(); int L[2] = '{{1, 2}}; \
             return $countones(L) + $isunknown(L); endfunction \
             int N[2] = '{{1, 2}}; {item} endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for element in common::module_items(&parse) {
            scope.add_item(&element, &mut diagnostics);
        }
        assert!(
            diagnostics.all().is_empty(),
            "{source}: {:?}",
            diagnostics.all()
        );
        assert_eq!(
            scope
                .get(name)
                .and_then(Binding::value)
                .and_then(Value::to_i128),
            typed,
            "{source}"
        );
    }
    let source = "module m;\nstruct { real r; } A[2]; int R = $countones(A);\nendmodule\n";
    let parse = Language::SystemVerilog.parse(source);
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for element in common::module_items(&parse) {
        scope.add_item(&element, &mut diagnostics);
    }
    assert_eq!(
        diagnostics.messages(),
        ["`$countones` requires a bit-stream expression"]
    );
}

/// A bit-stream aggregate, fixed-size or dynamically sized, gives the same
/// result types as an integral operand. An aggregate containing a
/// non-bit-stream element or member is an error at the operand (IEEE
/// 1800-2017 §6.24.3, §20.9).
#[test]
fn bit_query_typing_checks_the_types_inside_aggregate_operands() {
    for (declaration, valid) in [
        ("localparam int A[2] = '{1, 2};", true),
        ("localparam real A[2] = '{1.5, 3.0};", false),
        ("typedef real row_t[2]; row_t A[2];", false),
        ("chandle A[2];", false),
        ("event A[2];", false),
        ("struct { real r; } A;", false),
        ("struct { real r; } A[2];", false),
        ("struct { int i; bit b[2]; } A;", true),
        ("struct { int i; bit b[2]; } A[2];", true),
        ("int A[2][2];", true),
        ("union packed { int i; int j; } A[2];", true),
        ("union { int i; int j; } A;", false),
        ("real A[$];", false),
        ("real A[];", false),
        ("real A[int];", false),
        ("struct { string s; real r; } A;", false),
        ("int A[$];", true),
        ("int A[];", true),
        ("int A[int];", true),
        ("int A[*];", true),
        ("localparam string A = \"ab\";", true),
        ("localparam string A[2] = '{\"a\", \"bc\"};", true),
        ("struct { string s[2]; int i; } A;", true),
        ("struct { int q[$]; } A[2];", true),
        ("typedef int queue_t[$]; queue_t A[2];", true),
    ] {
        let scope = scope_of_sv(declaration);
        for (expression, name, read) in [
            ("$countbits(A, '1)", "countbits", DataType::int()),
            ("$countones(A)", "countones", DataType::int()),
            ("$onehot(A)", "onehot", DataType::bit()),
            ("$onehot0(A)", "onehot0", DataType::bit()),
            ("$isunknown(A)", "isunknown", DataType::bit()),
        ] {
            let mut diagnostics = Diagnostics::new();
            let typed = typed_sv_diags(&scope, expression, &mut diagnostics);
            if valid {
                assert_eq!(typed, read, "{declaration}: {expression}");
                assert!(
                    diagnostics.all().is_empty(),
                    "{declaration}: {expression}: {:?}",
                    diagnostics.all()
                );
                continue;
            }
            assert_eq!(typed, DataType::Error, "{declaration}: {expression}");
            let node = expr_sv(expression);
            assert!(
                diagnostics.unsupported_constructs().is_empty(),
                "{declaration}: {expression}: {:?}",
                diagnostics.all()
            );
            let [error] = diagnostics.errors() else {
                panic!("{declaration}: {expression}: {:?}", diagnostics.all());
            };
            assert_eq!(
                error.message,
                format!("`${name}` requires a bit-stream expression"),
                "{declaration}: {expression}"
            );
            // The range is the operand `A`, and not the whole call.
            let offset = node.text_range().start.as_usize();
            let (start, end) = error.range.as_usize();
            let text = &node.text()[start - offset..end - offset];
            assert_eq!(text, "A", "{declaration}: {expression}");
        }
    }
}

/// A real operand of a bit-vector query is an error of the design at the
/// operand, in the words elaboration reports and not at the call (IEEE
/// 1800-2017 §20.9): `real` is not a bit-stream type.
#[test]
fn bit_query_typing_reports_a_real_operand_at_the_operand() {
    let scope = scope_of_sv("localparam real R = 1.5;");
    for (expression, name, operand) in [
        ("$countbits(1.5, '1)", "countbits", "1.5"),
        ("$countones(1.5)", "countones", "1.5"),
        ("$onehot(1.5)", "onehot", "1.5"),
        ("$onehot0(1.5)", "onehot0", "1.5"),
        ("$isunknown(1.5)", "isunknown", "1.5"),
        ("$countones(R)", "countones", "R"),
        ("$countbits(R, '1)", "countbits", "R"),
    ] {
        let node = expr_sv(expression);
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, expression, &mut diagnostics),
            DataType::Error,
            "{expression}"
        );
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{expression}: {:?}",
            diagnostics.all()
        );
        let [error] = diagnostics.errors() else {
            panic!("{expression}: {:?}", diagnostics.all());
        };
        assert_eq!(
            error.message,
            format!("`${name}` requires a bit-stream expression"),
            "{expression}"
        );
        // The range is the operand, wherever in the call it stands.
        let offset = node.text_range().start.as_usize();
        let text = &node.text()
            [error.range.start.as_usize() - offset..error.range.end.as_usize() - offset];
        assert_eq!(text, operand, "{expression}");
    }
}

/// `$onehot`, `$onehot0` and `$isunknown` return a `bit` (IEEE 1800-2017
/// §20.9) of a packed and of an unpacked operand alike.
#[test]
fn bit_predicates_return_a_two_state_bit_of_each_operand() {
    let scope = scope_of_sv("localparam int A[2] = '{1, 2}; localparam logic [3:0] V = 4'b1x01;");
    for operand in ["A", "V", "4'b0001"] {
        for name in ["onehot", "onehot0", "isunknown"] {
            let call = format!("${name}({operand})");
            assert_eq!(typed_sv(&scope, &call), DataType::bit(), "{call}");
            assert_eq!(
                eval_sv(&scope, &format!("type({call}) == type(bit)")),
                bit_value(true),
                "{call}"
            );
            assert_eq!(
                eval_sv(&scope, &format!("type({call}) == type(logic)")),
                bit_value(false),
                "{call}"
            );
        }
    }
}

/// The bit-vector queries and `$countbits` read a dynamically sized
/// bit-stream as one stream, as they read a fixed-size unpacked value (IEEE
/// 1800-2017 §20.9, §6.24.3): the characters of a value of the string type,
/// eight bits each and the first the most significant; the elements of a
/// dynamic array or a queue from index 0 on; the stored values of an
/// associative array, in any order; and the parts of an aggregate that
/// holds any of them. An empty one holds no bit: `$onehot0` asks whether at
/// most one bit is one, and answers 1 of it.
#[test]
fn bit_vector_queries_read_a_dynamically_sized_value() {
    let scope = scope_of_sv(
        "localparam string S = \"A\"; localparam string E = \"\"; localparam string AB = \"ab\"; \
         localparam int Q[$] = '{1, 2}; localparam int O[$] = '{0, 4}; localparam int T[$] = '{1, 1}; \
         localparam int D[] = '{3, 5}; localparam byte D1[] = '{1}; \
         localparam int A[int] = '{1: 1, 2: 2}; \
         localparam logic [1:0] W[*] = '{8'shff: 2'b1x, 8'h01: 2'bz0}; \
         localparam logic LX[$] = '{1'bx, 1'b0}; \
         localparam string SA[2] = '{\"a\", \"A\"}; \
         typedef struct { string s; int i; } ss_t; localparam ss_t SS = '{s: \"A\", i: 1}; \
         typedef struct { byte a; int q[$]; } sq_t; localparam sq_t SQ = '{a: 8'd1, q: '{1, 2}}; \
         localparam int QD[$][2] = '{'{1, 2}, '{4, 8}}; \
         localparam int DS[2][] = '{'{1, 2}, '{4, 8}}; \
         localparam string AS[string] = '{\"k\": \"A\", \"j\": \"B\"}; \
         localparam int ED[] = '{}; localparam int EQ[$] = '{}; localparam int EA[int] = '{};",
    );
    for (expression, ty) in [
        ("$countones(S)", DataType::int()),
        ("$countbits(Q, '1)", DataType::int()),
        ("$onehot(D)", DataType::bit()),
        ("$onehot0(A)", DataType::bit()),
        ("$isunknown(AS)", DataType::bit()),
    ] {
        assert_eq!(typed_sv(&scope, expression), ty, "{expression}");
    }
    for (expression, expected) in [
        ("$countones(S)", 2),
        ("$countbits(S, '0)", 6),
        ("$onehot(S)", 0),
        ("$onehot0(S)", 0),
        ("$isunknown(S)", 0),
        ("$countones(E)", 0),
        ("$onehot(E)", 0),
        ("$onehot0(E)", 1),
        ("$countbits(E, '1)", 0),
        ("$countbits(E, '0)", 0),
        ("$isunknown(E)", 0),
        ("$countones(AB)", 6),
        ("$countones(Q)", 2),
        ("$onehot(Q)", 0),
        ("$onehot0(Q)", 0),
        ("$countbits(Q, '0)", 62),
        ("$isunknown(Q)", 0),
        ("$onehot(O)", 1),
        ("$onehot0(O)", 1),
        ("$onehot(T)", 0),
        ("$onehot0(T)", 0),
        ("$countones(D)", 4),
        ("$onehot(D1)", 1),
        ("$onehot0(D1)", 1),
        ("$countones(A)", 2),
        ("$countones(W)", 1),
        ("$countbits(W, 'x, 'z)", 2),
        ("$onehot(W)", 1),
        ("$onehot0(W)", 1),
        ("$isunknown(W)", 1),
        ("$isunknown(LX)", 1),
        ("$countones(LX)", 0),
        ("$onehot0(LX)", 1),
        ("$countbits(LX, 'x)", 1),
        ("$countbits(LX, '0)", 1),
        ("$countones(SA)", 5),
        ("$countones(SS)", 3),
        ("$isunknown(SS)", 0),
        ("$countones(SQ)", 3),
        ("$countones(QD)", 4),
        ("$countones(DS)", 4),
        ("$countones(AS)", 4),
        ("$countones(ED)", 0),
        ("$onehot0(ED)", 1),
        ("$isunknown(EQ)", 0),
        ("$countbits(EA, '0)", 0),
        ("$countones(Q[0])", 1),
        ("$isunknown(LX[0])", 1),
        ("$countbits(LX[1], '0)", 1),
        ("$countones(SA[1])", 2),
        ("$onehot(SA[1])", 0),
        ("$countones(SS.s)", 2),
        ("{$onehot(O), 1'b1}", 3),
        ("$countones(S) + $countones(Q)", 4),
        ("($isunknown(LX) ? 5 : 6)", 5),
    ] {
        let value = eval_sv(&scope, expression);
        assert_eq!(value.to_i128(), Some(expected), "{expression}");
    }
}

/// In a constant function the queries read a string local and a string
/// argument, a queue and a dynamic array as a `push_back`, a `pop_front`, a
/// `pop_back`, a `delete` and a `new` leave them, an associative array whose
/// entries writes and a `delete` give, and a member of a struct, as they
/// read a constant of the scope (IEEE 1800-2017 §20.9, §6.24.3).
#[test]
fn bit_vector_queries_read_a_dynamically_sized_value_in_a_constant_function() {
    let scope = scope_of_sv(
        "typedef struct { string s; int q[$]; } s_t; \
         function automatic int bq_string(input string s); return $countones(s) * 10 + $onehot0(s); endfunction \
         function automatic int bq_queue(); int q[$]; q.push_back(1); q.push_back(2); return $countones(q); endfunction \
         function automatic int bq_pop(); int q[$] = '{3, 7, 9}; q.pop_front(); void'(q.pop_back()); \
             return $countones(q) * 10 + q.size(); endfunction \
         function automatic int bq_delete(); int d[] = '{3, 5}; d.delete(); \
             return $onehot0(d) * 10 + $countones(d) + $isunknown(d); endfunction \
         function automatic int bq_new(); int d[]; d = new[2]; d[0] = 1; d[1] = 3; \
             return $countones(d) * 10 + $isunknown(d); endfunction \
         function automatic int bq_assoc(); int a[string]; a[\"b\"] = 1; a[\"a\"] = 2; a[\"c\"] = 4; a.delete(\"c\"); \
             return $countones(a) * 10 + a.num(); endfunction \
         function automatic int bq_struct(); s_t S; S.s = \"A\"; S.q = '{1, 2}; return $countones(S); endfunction \
         function automatic int bq_loop(); int q[$]; \
             for (int i = 0; i < 3; i++) q.push_back(i + 1); return $countones(q); endfunction \
         function automatic int bq_countbits(input int a[string]); \
             return $countbits(a, '1) * 100 + $countbits(a, '0) * 10 + $isunknown(a); endfunction",
    );
    for (call, expected) in [
        ("bq_string(\"A\")", 20),
        ("bq_string(\"\")", 1),
        ("bq_queue()", 2),
        ("bq_pop()", 31),
        ("bq_delete()", 10),
        ("bq_new()", 30),
        ("bq_assoc()", 22),
        ("bq_struct()", 4),
        ("bq_loop()", 4),
        ("bq_countbits('{\"x\": 1, \"y\": 2})", 820),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
    }
}

/// The queries are typed where no value is read, as where one is: in a call
/// a constant does not run and in the initializer of a runtime variable a
/// dynamically sized operand gives the type of the result and no diagnostic
/// (IEEE 1800-2017 §20.9, §6.24.3).
#[test]
fn bit_vector_queries_of_a_dynamically_sized_value_are_typed_where_no_value_is_read() {
    for (item, name, typed) in [
        ("localparam int R = 1 ? 0 : f();", "R", Some(0)),
        (
            "int R = $countones(S) + $onehot0(Q) + $isunknown(D) + $countbits(A, '1);",
            "R",
            None,
        ),
    ] {
        let source = format!(
            "module m; typedef struct {{ int q[$]; }} h_t; \
             function automatic int f(); string s = \"A\"; int q[$]; h_t h; q.push_back(1); h.q = q; \
             return $countones(s) + $isunknown(h) + $countbits(q, '0); endfunction \
             localparam string S = \"A\"; localparam int Q[$] = '{{1, 2}}; localparam int D[] = '{{3, 5}}; \
             localparam int A[int] = '{{1: 1, 2: 2}}; {item} endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for element in common::module_items(&parse) {
            scope.add_item(&element, &mut diagnostics);
        }
        assert!(
            diagnostics.all().is_empty(),
            "{source}: {:?}",
            diagnostics.all()
        );
        assert_eq!(
            scope
                .get(name)
                .and_then(Binding::value)
                .and_then(Value::to_i128),
            typed,
            "{source}"
        );
    }
}

/// A string literal is an unsigned integral constant (§5.9).
#[test]
fn bit_queries_read_a_string_literal_as_an_integral_value() {
    assert_eq!(
        eval_sv(&MapScope::new(), "$countones(\"ab\")").to_i128(),
        Some(6)
    );
}

// ---- operators of IEEE 1800 (§11.4) -----------------------------------------------

/// The logical implication `->` and the equivalence `<->` give one bit from
/// the truth of self-determined operands (§11.4.7).
#[test]
fn implication_and_equivalence() {
    let scope = scope_of_sv(
        "localparam [3:0] a = 4'd0; localparam [3:0] b = 4'd3; localparam [3:0] u = 4'b00x0;",
    );
    assert_eq!(
        typed_sv(&scope, "a -> b"),
        DataType::vector(1, Sign::Unsigned)
    );
    assert_eq!(
        typed_sv(&scope, "a <-> b"),
        DataType::vector(1, Sign::Unsigned)
    );
    assert_eq!(eval_sv(&scope, "a -> b"), bit_value(true));
    assert_eq!(eval_sv(&scope, "b -> a"), bit_value(false));
    assert_eq!(eval_sv(&scope, "b -> b"), bit_value(true));
    assert_eq!(eval_sv(&scope, "a <-> a"), bit_value(true));
    assert_eq!(eval_sv(&scope, "a <-> b"), bit_value(false));
    assert_eq!(eval_sv(&scope, "b <-> b"), bit_value(true));
    assert!(eval_sv(&scope, "u -> a").is_unknown());
    assert_eq!(eval_sv(&scope, "u -> b"), bit_value(true));
    assert_eq!(eval_sv(&scope, "a -> u"), bit_value(true));
    assert!(eval_sv(&scope, "u <-> a").is_unknown());
}

/// The wildcard equality `==?` and `!=?`: an `x`, `z` or `?` bit of the right
/// operand matches any bit of the left (§11.4.6); both references agree.
#[test]
fn wildcard_equality() {
    let scope = scope_of_sv("localparam [7:0] v = 8'b1x01_0001;");
    assert_eq!(
        typed_sv(&scope, "v ==? 8'h11"),
        DataType::vector(1, Sign::Unsigned)
    );
    assert_eq!(eval_sv(&scope, "8'b1x01 ==? 8'b1?01"), bit_value(true));
    assert_eq!(eval_sv(&scope, "8'b1001 ==? 8'b1?01"), bit_value(true));
    assert_eq!(eval_sv(&scope, "8'b0001 ==? 8'b1?01"), bit_value(false));
    assert!(eval_sv(&scope, "8'b1x01 ==? 8'b1001").is_unknown());
    assert_eq!(eval_sv(&scope, "8'b1001 ==? 8'b10x1"), bit_value(true));
    assert_eq!(eval_sv(&scope, "8'b1010_0101 ==? 8'hAx"), bit_value(true));
    assert_eq!(eval_sv(&scope, "8'b1x01 ==? 8'b1x01"), bit_value(true));
    assert_eq!(eval_sv(&scope, "8'b1x01 !=? 8'b1?01"), bit_value(false));
    assert_eq!(eval_sv(&scope, "8'b0001 !=? 8'b1?01"), bit_value(true));
    assert_eq!(eval_sv(&scope, "v ==? 8'h1?"), bit_value(false));
    assert_eq!(eval_sv(&scope, "8'b0001_0001 ==? 8'h1?"), bit_value(true));
    assert_eq!(eval_sv(&scope, "v ==? 8'h11"), bit_value(false));
    assert_eq!(eval_sv(&scope, "8'hA1 ==? 8'hA1"), bit_value(true));
}

/// `inside` gives one bit: the operand against every value, with `z` and `?`
/// wildcards, and every range of its list (§11.4.13).
#[test]
fn inside() {
    let scope = scope_of_sv("localparam [3:0] a = 4'd3; localparam [3:0] u = 4'b1x00;");
    assert_eq!(
        typed_sv(&scope, "a inside {1}"),
        DataType::vector(1, Sign::Unsigned)
    );
    assert_eq!(eval_sv(&scope, "a inside {1, 2, 4'd3}"), bit_value(true));
    assert_eq!(eval_sv(&scope, "a inside {1, 2}"), bit_value(false));
    assert_eq!(eval_sv(&scope, "a inside {[2:5]}"), bit_value(true));
    assert_eq!(eval_sv(&scope, "a inside {[4:5]}"), bit_value(false));
    assert_eq!(eval_sv(&scope, "a inside {[0:3], [7:9]}"), bit_value(true));
    assert_eq!(eval_sv(&scope, "4'd9 inside {[0:8]}"), bit_value(false));
    assert_eq!(eval_sv(&scope, "4'hx inside {4'hx}"), bit_value(true));
    assert_eq!(eval_sv(&scope, "4'b1x00 inside {4'b1?00}"), bit_value(true));
    assert!(eval_sv(&scope, "u inside {[1:2]}").is_unknown());
    assert_eq!(eval_sv(&scope, "u inside {4'b0100}"), bit_value(false));
}

/// A streaming concatenation reverses the order of its slices for `<<` and
/// keeps it for `>>`; every operand is self-determined (§11.4.14).
#[test]
fn streaming_concatenation() {
    let scope = scope_of_sv(
        "localparam [15:0] h = 16'h1234; localparam [7:0] b = 8'h12; localparam [7:0] c = 8'h34;",
    );
    assert_eq!(
        typed_sv(&scope, "{<<4{h}}"),
        DataType::vector(16, Sign::Unsigned)
    );
    assert_eq!(
        eval_sv(&scope, "{<<4{h}}").to_string(),
        "16'b0100001100100001"
    );
    assert_eq!(
        eval_sv(&scope, "{>>4{h}}").to_string(),
        "16'b0001001000110100"
    );
    assert_eq!(
        eval_sv(&scope, "{<<{h}}").to_string(),
        "16'b0010110001001000"
    );
    assert_eq!(
        eval_sv(&scope, "{>>{h}}").to_string(),
        "16'b0001001000110100"
    );
    assert_eq!(
        eval_sv(&scope, "{<<8{b, c}}").to_string(),
        "16'b0011010000010010"
    );
    assert_eq!(
        eval_sv(&scope, "{>>8{b, c}}").to_string(),
        "16'b0001001000110100"
    );
    assert_eq!(
        eval_sv(&scope, "{<<8{c, b}}").to_string(),
        "16'b0001001000110100"
    );
    assert_eq!(eval_sv(&scope, "$bits({<<4{h}})").to_i128(), Some(16));
    // A width that is not a multiple of the slice size ends in a short slice:
    // `<<` takes slices from the right, so the short one is the most
    // significant and comes last (IEEE 1800-2017 §11.4.14.1).
    assert_eq!(
        eval_sv(&scope, "{<<6{16'h3a04}}").to_string(),
        "16'b0001001010000011"
    );
    assert_eq!(
        eval_sv(&scope, "{>>6{16'h3a04}}").to_string(),
        "16'b0011101000000100"
    );
}

/// A `shortreal` is a real; an operation of two of them gives a `shortreal`,
/// and with a `real` a `real` (§6.3.3).
#[test]
fn shortreals() {
    let scope = scope_of_sv("localparam shortreal S = 0.5; localparam real R = 1.5;");
    assert_eq!(typed_sv(&scope, "S"), DataType::shortreal());
    assert_eq!(typed_sv(&scope, "S + S"), DataType::shortreal());
    assert_eq!(typed_sv(&scope, "S + R"), DataType::real());
    assert_eq!(typed_sv(&scope, "S * 2"), DataType::real());
    assert_eq!(
        typed_sv(&scope, "S < R"),
        DataType::vector(1, Sign::Unsigned)
    );
    assert_eq!(typed_sv(&scope, "$itor(1) + S"), DataType::real());
    assert_eq!(eval_sv(&scope, "S + S"), real_value(1.0));
    assert_eq!(eval_sv(&scope, "R + S"), real_value(2.0));
    assert_eq!(eval_sv(&scope, "shortreal'(R)"), real_value(1.5));
}

/// A string parameter keeps its string, and two strings compare with `==`
/// and `!=` as strings (§6.16).
#[test]
fn string_parameters() {
    let scope = scope_of_sv(
        "localparam string S = \"hi\"; localparam string T = \"hi\"; localparam string U = \"ho\";",
    );
    assert_eq!(typed_sv(&scope, "S"), DataType::String);
    assert_eq!(eval_sv(&scope, "S").as_str(), Some("hi"));
    assert_eq!(eval_sv(&scope, "S == T"), bit_value(true));
    assert_eq!(eval_sv(&scope, "S == U"), bit_value(false));
    assert_eq!(eval_sv(&scope, "S != U"), bit_value(true));
    assert_eq!(eval_sv(&scope, "S == \"hi\""), bit_value(true));
    assert_eq!(eval_sv(&scope, "S != \"hi\""), bit_value(false));
    // A relational comparison reads the same operands as strings
    // (`strings_compare_in_lexicographic_order`).
    assert_eq!(eval_sv(&scope, "S < U"), bit_value(true));
    assert_eq!(typed_sv(&scope, "S >= U"), DataType::bit());
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_sv_diags(&scope, "S + 1", &mut diagnostics),
        DataType::Error
    );
    assert_eq!(eval_in_sv(&scope, "65", "string s").as_str(), Some("A"));
}

// ---- the methods of strings and enums (IEEE 1800-2017 §6.16, §6.19.4) ---------------

/// The methods of a string in a constant expression (IEEE 1800-2017
/// §6.16.3 to §6.16.12): `len`, `getc`, `toupper`, `tolower`, `compare`,
/// `icompare`, `substr`, `atoi`, `atohex`, `atooct`, `atobin` and
/// `atoreal` are read on a constant string, each with the type the
/// standard gives it. A `getc` outside the string reads 0, a `substr`
/// outside it reads the empty string, and a string that writes no number
/// reads 0.
#[test]
fn string_methods_read_a_constant_string() {
    let scope = scope_of_sv(
        "localparam string S = \"Hello, World\"; localparam string T = \"hello, world\"; \
         localparam string E = \"\"; localparam string P = \"Hello\"; localparam string Q = \"Hello, World\"; \
         localparam string N = \"  -12ab\"; \
         localparam string H = \"0x1A\"; localparam string O = \"17\"; localparam string B = \"101\"; \
         localparam string R = \"-2.5e1\"; localparam string Z = \"zz\"; localparam string U = \"1_000x\"; localparam string HX = \"1A\"; \
         localparam string UP = S.toupper(); localparam int L = S.len(); localparam byte C = S.getc(1); \
         localparam int W = S.len() + S.compare(P);",
    );
    assert_eq!(typed_sv(&scope, "S.len()"), DataType::int());
    assert_eq!(
        typed_sv(&scope, "S.getc(1)"),
        vector(ElementType::Byte, Sign::Signed, &[])
    );
    assert_eq!(typed_sv(&scope, "S.toupper()"), DataType::String);
    assert_eq!(typed_sv(&scope, "S.substr(0, 1)"), DataType::String);
    assert_eq!(typed_sv(&scope, "S.atoi()"), DataType::integer());
    assert_eq!(typed_sv(&scope, "S.atoreal()"), DataType::real());
    for (text, expected) in [
        ("S.len()", 12),
        ("E.len()", 0),
        ("L", 12),
        ("S.getc(0)", 72),
        ("S.getc(11)", 100),
        ("S.getc(12)", 0),
        ("S.getc(-1)", 0),
        ("E.getc(0)", 0),
        ("C", 101),
        ("S.compare(Q)", 0),
        ("S.compare(P)", 44),
        ("S.compare(T)", -32),
        ("T.compare(S)", 32),
        ("S.compare(E)", 72),
        ("E.compare(S)", -72),
        ("S.icompare(T)", 0),
        ("S.icompare(Q)", 0),
        ("S.icompare(P)", 44),
        ("W", 56),
        ("N.atoi()", 0),
        ("U.atoi()", 1000),
        ("S.len", 12),
        ("HX.atohex()", 26),
        ("Z.atoi()", 0),
        ("E.atoi()", 0),
        ("H.atohex()", 0),
        ("O.atooct()", 15),
        ("B.atobin()", 5),
        ("Z.atohex()", 0),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    for (text, expected) in [
        ("S.toupper()", "HELLO, WORLD"),
        ("UP", "HELLO, WORLD"),
        ("S.tolower()", "hello, world"),
        ("S.substr(0, 4)", "Hello"),
        ("S.substr(7, 11)", "World"),
        ("S.substr(0, 0)", "H"),
        ("S.substr(11, 11)", "d"),
        ("S.substr(7, 20)", ""),
        ("S.substr(4, 0)", ""),
        ("S.substr(-1, 3)", ""),
        ("E.substr(0, 0)", ""),
    ] {
        assert_eq!(eval_sv(&scope, text).as_str(), Some(expected), "{text}");
    }
    assert_eq!(eval_sv(&scope, "R.atoreal()"), real_value(-25.0));
    assert_eq!(eval_sv(&scope, "Z.atoreal()"), real_value(0.0));
}

#[test]
fn atoreal_scans_a_decimal_prefix() {
    for (source, expected) in [
        ("1e1_0", 10_000_000_000.0),
        ("-1.2_5E+0_2tail", -125.0),
        ("1.2e-3_", 0.0012),
        ("1.2e_3", 1.2),
        ("1.2e+", 1.2),
        ("1.e2", 1.0),
        ("2._5", 2.0),
        (".5", 0.0),
        (" 2.5", 0.0),
        ("_1", 0.0),
    ] {
        let scope = scope_of_sv(&format!("localparam string S = \"{source}\";"));
        assert_eq!(
            eval_sv(&scope, "S.atoreal()"),
            real_value(expected),
            "{source}"
        );
    }
}

/// The methods of an enum value in a constant expression (IEEE 1800-2017
/// §6.19.4): `first`, `last`, `next`, `prev`, `num` and `name`, written
/// with or without parentheses. `next` and `prev` count names forward and
/// backward and around at the end, and give a value of the enum itself. A
/// value the enum does not name has an empty name.
#[test]
fn enum_methods_read_a_constant_enum_value() {
    let scope = scope_of_sv(
        "typedef enum { A, B, C, D } e_t; localparam e_t E = B; localparam e_t L = D; \
         typedef enum logic [2:0] { X = 1, Y = 4, Z = 5 } s_t; localparam s_t S = Y; localparam s_t N = s_t'(2); \
         localparam s_t XS = X; \
         typedef enum { P0, P1, P2 } t3_t; localparam t3_t T3 = P0; \
         typedef enum logic [1:0] { Q0 = 0, Q1 = 1, Q2 = 2 } q_t; localparam q_t QU = q_t'(3); \
         typedef enum logic [1:0] { R0 = 2'bxx, R1 = 2'd1 } r_t; localparam r_t RX = R0; localparam r_t RY = R1; \
         typedef enum bit [1:0] { B0 = 0, B1 = 1, B2 = 2 } b_t; localparam b_t BU = b_t'(3); \
         localparam e_t NX = E.next; localparam string NM = E.name; localparam int K = E.num;",
    );
    let ty = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    assert_eq!(typed_sv(&scope, "E.next"), ty("E"));
    assert_eq!(typed_sv(&scope, "E.name"), DataType::String);
    assert_eq!(typed_sv(&scope, "E.num"), DataType::int());
    assert_eq!(typed_sv(&scope, "S.first"), ty("S"));
    for (text, expected) in [
        ("E.next", 2),
        ("E.next()", 2),
        ("E.next(2)", 3),
        ("E.next(5)", 2),
        ("E.next(0)", 1),
        ("E.next(-1)", 0),
        ("T3.next(-1)", 0),
        ("T3.prev(-1)", 0),
        ("T3.next(4)", 1),
        ("E.prev", 0),
        ("E.prev(2)", 3),
        ("L.next", 0),
        ("E.first", 0),
        ("E.first()", 0),
        ("E.last", 3),
        ("E.num", 4),
        ("NX", 2),
        ("K", 4),
        ("S.next", 5),
        ("Z.next", 1),
        ("XS.prev", 5),
        ("S.num", 3),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    assert_eq!(eval_sv(&scope, "S.next"), Value::int(5, 3, Sign::Unsigned));
    // A value no name stands for gives the default value of the base type,
    // and a name of four-state value has a successor (§6.19.5.3, §6.19.5.4).
    for text in ["QU.next", "QU.prev"] {
        let value = eval_sv(&scope, text);
        assert!(value.is_unknown(), "{text}: {value:?}");
    }
    for text in ["BU.next", "BU.prev"] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(0), "{text}");
    }
    assert_eq!(eval_sv(&scope, "RX.next").to_i128(), Some(1));
    assert!(eval_sv(&scope, "RY.prev").is_unknown());
    for (text, expected) in [
        ("E.name", "B"),
        ("E.name()", "B"),
        ("L.name", "D"),
        ("Z.name", "Z"),
        ("NM", "B"),
        ("N.name", ""),
    ] {
        assert_eq!(eval_sv(&scope, text).as_str(), Some(expected), "{text}");
    }
}

/// A method is read on a string or an enum value a constant function
/// receives or declares, as on a parameter (IEEE 1800-2017 §6.16, §6.19.4,
/// §13.4), and a method of a runtime variable has its type and no value.
#[test]
fn methods_are_read_in_constant_functions_and_typed_on_variables() {
    let scope = scope_of_sv(
        "typedef enum { A, B, C } e_t; localparam e_t E = B; localparam string S = \"Hello\"; \
         function automatic int slen(input string s); return s.len(); endfunction \
         function automatic int local_len(); string t = \"wxyz\"; return t.len(); endfunction \
         function automatic int sub(input string s, input int i, j); string t = s.substr(i, j); return t.len(); endfunction \
         function automatic byte at(input string s, input int i); byte c; c = s.getc(i); return c; endfunction \
         function automatic e_t nx(input e_t v); return v.next; endfunction \
         function automatic e_t n2(input e_t v); return v.next(2); endfunction \
         function automatic int cnt(input e_t v); return v.num; endfunction \
         function automatic int isn(input e_t v); return v.name == \"B\"; endfunction \
         string v; e_t ev;",
    );
    assert_eq!(typed_sv(&scope, "slen(S)"), DataType::int());
    assert_eq!(eval_sv(&scope, "slen(S)").to_i128(), Some(5));
    assert_eq!(eval_sv(&scope, "local_len()").to_i128(), Some(4));
    assert_eq!(eval_sv(&scope, "sub(S, 1, 3)").to_i128(), Some(3));
    assert_eq!(eval_sv(&scope, "sub(S, 1, 9)").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "at(S, 1)").to_i128(), Some(101));
    assert_eq!(eval_sv(&scope, "at(S, 9)").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "nx(E)").to_i128(), Some(2));
    assert_eq!(eval_sv(&scope, "n2(E)").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "cnt(E)").to_i128(), Some(3));
    assert_eq!(eval_sv(&scope, "isn(E)").to_i128(), Some(1));
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_sv_diags(&scope, "v.len()", &mut diagnostics),
        DataType::int()
    );
    assert_eq!(
        typed_sv_diags(&scope, "ev.next", &mut diagnostics),
        scope.get("E").unwrap().ty().unwrap().clone()
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
}

#[test]
fn enum_queries_use_the_declared_type_of_the_receiver() {
    let scope = scope_of_sv(
        "typedef enum { A = 2, B = 4, C = 7 } e_t; e_t r; e_t a [2]; int i; \
         typedef struct packed { e_t item; int num; } record_t; record_t v; \
         localparam record_t P = record_t'({C, 32'd9}); \
         localparam e_t F = r.first; localparam e_t L = r.last(); localparam int N = r.num();",
    );
    let ty = scope.get("r").unwrap().ty().unwrap();
    assert_eq!(&typed_sv(&scope, "r.first()"), ty);
    assert_eq!(&typed_sv(&scope, "r.last"), ty);
    assert_eq!(typed_sv(&scope, "r.num"), DataType::int());
    for (text, expected) in [
        ("F", 2),
        ("L", 7),
        ("N", 3),
        ("r.first()", 2),
        ("r.last", 7),
        ("r.num", 3),
        ("a[i].first", 2),
        ("a[i].last()", 7),
        ("v.item.num()", 3),
        ("P.num", 9),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    for text in [
        "r.name", "r.name()", "r.next", "r.next()", "r.prev", "r.prev()",
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(common::eval_sv_diags(&scope, text, &mut diagnostics), None);
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains("variable")),
            "{text}: {diagnostics:?}"
        );
    }
}

#[test]
fn enum_queries_read_declared_types_in_constant_functions() {
    let scope = scope_of_sv(
        "typedef enum { A = 2, B = 4, C = 7 } e_t; e_t r; e_t a[2]; int i; \
         typedef struct packed { e_t item; int num; } record_t; record_t v; \
         function automatic int count(); return r.num(); endfunction \
         function automatic int bare_count(); return r.num; endfunction \
         function automatic e_t first(); return r.first; endfunction \
         function automatic e_t last(); return r.last(); endfunction \
         function automatic int member_count(); return v.item.num(); endfunction \
         function automatic e_t indexed_first(input int j); return a[j].first; endfunction \
         function automatic e_t indexed_last(); return a[i].last(); endfunction \
         function automatic int shadow(input record_t r); return r.num; endfunction \
         localparam int N = count();",
    );
    for (expression, expected) in [
        ("N", 3),
        ("count()", 3),
        ("bare_count()", 3),
        ("first()", 2),
        ("last()", 7),
        ("member_count()", 3),
        ("indexed_first(1)", 2),
        ("indexed_last()", 7),
        ("shadow(record_t'({B, 32'd9}))", 9),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }

    // Validate value reads even in statements a constant call does not run.
    for expression in [
        "r.next", "r.next()", "r.prev", "r.prev()", "r.name", "r.name()", "v.num", "v.num()",
    ] {
        let scope = scope_of_sv(&format!(
            "typedef enum {{ A, B, C }} e_t; e_t r; \
             typedef struct packed {{ int num; }} record_t; record_t v; \
             function automatic int bad(); if (0) return {expression}; return 0; endfunction"
        ));
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, "bad()", &mut diagnostics),
            None,
            "{expression}"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains("variable")),
            "{expression}: {diagnostics:?}"
        );
    }
}

#[test]
fn enum_queries_on_local_arrays_read_declared_types() {
    let scope = scope_of_sv(
        "typedef enum { A, B, C } e_t; int i; \
         function automatic int bare(); e_t a[2]; return a[i].num; endfunction \
         function automatic int called(); e_t a[2]; return a[i].num(); endfunction \
         localparam int N = bare();",
    );
    for expression in ["N", "bare()", "called()"] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(3),
            "{expression}"
        );
    }
}

#[test]
fn local_receiver_indices_are_validated_in_untaken_branches() {
    for call in ["a[missing].next()", "a[missing].next", "a[missing].num()"] {
        let scope = scope_of_sv(&format!(
            "typedef enum {{ A, B, C }} e_t; \
             function automatic int bad(); e_t a[2]; \
             if (0) return {call}; return 1; endfunction"
        ));
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, "bad()", &mut diagnostics),
            None,
            "{call}"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains("missing")),
            "{call}: {diagnostics:?}"
        );
    }
}

/// An index of a path in a statement a constant call does not run is
/// checked for the names in it alone, whatever ends the path (IEEE 1800-2017
/// §13.4.3). Verilator 5.054 accepts each of these. Icarus Verilog 13.0
/// accepts those of a branch it does not take, and refuses the struct.
#[test]
fn an_index_in_an_untaken_branch_is_checked_for_names_alone() {
    let scope = scope_of_sv(
        "typedef enum { A, B, C } e_t; typedef struct { string text; } s_t; int i; \
         function automatic int len(); string b[2]; if (0) return b[i].len(); \
           if (0) return b[i + 1].len(); return 1; endfunction \
         function automatic int next(); e_t a[2]; if (0) return a[i].next(); return 1; endfunction \
         function automatic int bare(); e_t a[2]; if (0) return a[i].next; return 1; endfunction \
         function automatic int member(); s_t s[2]; if (0) return s[i].text != \"\"; return 1; endfunction \
         function automatic int query(); e_t a[2]; if (0) return a[i].num(); \
           if (0) return a[i].num; return 1; endfunction \
         function automatic int ends(); e_t a[2]; if (0) return a[i].first(); \
           if (0) return a[i].last(); return 1; endfunction \
         function automatic int element(); int c[2]; int d[2]; if (0) return c[i]; \
           if (0) return c[i + 1]; if (0) return c[d[i]]; return 1; endfunction \
         function automatic int store(); int c[2]; if (0) c[i] = 1; return 1; endfunction \
         function automatic int after(); int c[2]; return 1; return c[i]; endfunction",
    );
    for call in [
        "len()",
        "next()",
        "bare()",
        "member()",
        "query()",
        "ends()",
        "element()",
        "store()",
        "after()",
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, call, &mut diagnostics).and_then(|value| value.to_i128()),
            Some(1),
            "{call}"
        );
        assert!(diagnostics.is_empty(), "{call}: {diagnostics:?}");
    }
}

/// A name the scope does not know is an error in an index of a branch that
/// is not run, whatever ends the path.
#[test]
fn an_unknown_name_in_an_index_is_reported_whatever_ends_the_path() {
    for expression in [
        "b[missing].len()",
        "a[missing].next",
        "s[missing].text",
        "c[missing]",
    ] {
        let scope = scope_of_sv(&format!(
            "typedef enum {{ A, B, C }} e_t; typedef struct {{ string text; }} s_t; \
             function automatic int bad(); string b[2]; e_t a[2]; s_t s[2]; int c[2]; \
             if (0) return {expression}; return 1; endfunction"
        ));
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, "bad()", &mut diagnostics),
            None,
            "{expression}"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains("missing")),
            "{expression}: {diagnostics:?}"
        );
    }
}

/// A system function name is case-sensitive (IEEE 1800-2017 §5.6.3), so a
/// misspelt one resolves to nothing. It is reported in an index with the
/// same words whether the statement runs or not, through a nested call too.
#[test]
fn a_misspelt_system_function_in_an_index_is_reported_whether_or_not_the_statement_runs() {
    let scope = scope_of_sv(
        "function automatic int taken(); int c[2]; return c[$CLOG2(1)]; endfunction \
         function automatic int untaken(); int c[2]; if (0) return c[$CLOG2(1)]; return 1; endfunction \
         function automatic int nested(); return untaken(); endfunction \
         function automatic int sized(); int c[2]; if (0) return c[$BITS(c)]; return 1; endfunction",
    );
    for (call, written, meant) in [
        ("taken()", "$CLOG2", "$clog2"),
        ("untaken()", "$CLOG2", "$clog2"),
        ("nested()", "$CLOG2", "$clog2"),
        ("sized()", "$BITS", "$bits"),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, call, &mut diagnostics),
            None,
            "{call}"
        );
        let [error] = diagnostics.errors() else {
            panic!("{call}: {:?}", diagnostics.all())
        };
        assert_eq!(
            error.message,
            format!("`{written}` is not a system function; did you mean `{meant}`?"),
            "{call}"
        );
    }
}

/// A runtime system function resolves, and a statement a call does not run
/// excuses its value: a type query reads the declared type of its operand,
/// and a call in an index is accepted. Where the statement runs, the index
/// reads the value, which is not constant.
#[test]
fn a_runtime_system_function_in_an_index_of_an_untaken_statement_is_accepted() {
    let scope = scope_of_sv(
        "function automatic int query(); int c[2]; if (0) return c[$bits(c[$random()]) - 31]; \
           return 1; endfunction \
         function automatic int queried(); int c[2]; return c[$bits(c[$random()]) - 31]; endfunction \
         function automatic int index(); int c[2]; if (0) return c[$random()]; return 1; endfunction \
         function automatic int indexed(); int c[2]; return c[$random()]; endfunction",
    );
    for (call, value) in [("query()", 1), ("queried()", 0), ("index()", 1)] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, call, &mut diagnostics).and_then(|value| value.to_i128()),
            Some(value),
            "{call}"
        );
        assert!(diagnostics.is_empty(), "{call}: {diagnostics:?}");
    }
    let mut diagnostics = Diagnostics::new();
    assert_eq!(eval_sv_diags(&scope, "indexed()", &mut diagnostics), None);
    assert!(
        diagnostics
            .messages()
            .iter()
            .any(|message| message.contains("`$random` is not a constant system function")),
        "{diagnostics:?}"
    );
}

/// Where the statement runs, the evaluator reads the index, and a module
/// variable there is reported as a bare read of it is. A type query reads
/// the declared type alone.
#[test]
fn an_index_of_a_statement_a_constant_call_runs_needs_a_constant_value() {
    let scope = scope_of_sv(
        "typedef enum { A, B, C } e_t; typedef struct { string text; } s_t; int i; \
         function automatic int len(); string b[2]; return b[i].len(); endfunction \
         function automatic int next(); e_t a[2]; return a[i].next(); endfunction \
         function automatic int bare(); e_t a[2]; return a[i].next; endfunction \
         function automatic int member(); s_t s[2]; return s[i].text != \"\"; endfunction \
         function automatic int element(); int c[2]; return c[i + 1]; endfunction \
         function automatic int store(); int c[2]; c[i] = 1; return 1; endfunction \
         function automatic int query(); e_t a[2]; return a[i].num(); endfunction",
    );
    for call in [
        "len()",
        "next()",
        "bare()",
        "member()",
        "element()",
        "store()",
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, call, &mut diagnostics),
            None,
            "{call}"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains("`i` is a variable")),
            "{call}: {:?}",
            diagnostics.messages()
        );
    }
    assert_eq!(eval_sv(&scope, "query()").to_i128(), Some(3));
}

#[test]
fn method_arguments_must_be_values() {
    let scope = scope_of_sv(
        "typedef int index_t; typedef string text_t; localparam string S = \"ab\"; \
         typedef enum { A, B, C } e_t; localparam e_t E = A;",
    );
    for (text, at) in [
        ("S.getc(index_t)", 7..14),
        ("S.compare(text_t)", 10..16),
        ("E.next(index_t)", 7..14),
    ] {
        let node = expr_sv(text);
        for want in [false, true] {
            let mut diagnostics = Diagnostics::new();
            common::with_scope(&scope, &mut diagnostics, |evaluator| {
                if want {
                    assert_eq!(evaluator.evaluate(&node, None), None, "{text}");
                } else {
                    assert_eq!(evaluator.type_of(&node), DataType::Error, "{text}");
                }
            });
            let [error] = diagnostics.errors() else {
                panic!("{text}: {diagnostics:?}");
            };
            assert!(
                error.message.contains("is a type, not a value"),
                "{text}: {error:?}"
            );
            let start = node.text_range().start.as_usize();
            assert_eq!(
                (error.range.start.as_usize() - start)..(error.range.end.as_usize() - start),
                at,
                "{text}"
            );
        }
    }
}

#[test]
fn escaped_method_and_enum_names_use_identifier_spelling() {
    let scope = scope_of_sv(
        r#"localparam string S = "abcd";
           typedef enum { \idle , \run-state } e_t;
           localparam e_t E = \idle ;
           localparam e_t R = \run-state ;
           localparam string N = E.\name ;
           function automatic int write_number();
             string s;
             s.\itoa (42);
             return s == "42";
           endfunction"#,
    );
    assert_eq!(eval_sv(&scope, r"S.\len ()").to_i128(), Some(4));
    assert_eq!(eval_sv(&scope, r"E.\num ").to_i128(), Some(2));
    assert_eq!(eval_sv(&scope, r"E.\name ()").as_str(), Some("idle"));
    assert_eq!(eval_sv(&scope, "N").as_str(), Some("idle"));
    assert_eq!(eval_sv(&scope, "R.name").as_str(), Some("run-state"));
    assert_eq!(eval_sv(&scope, "write_number()").to_i128(), Some(1));
}

#[test]
fn method_errors_point_at_the_method_or_its_argument() {
    let scope = scope_of_sv(
        "typedef enum logic [2:0] { X = 1, Y = 4 } s_t; localparam s_t N = s_t'(2); localparam string S = \"ab\"; \
         localparam real R = 1.5; localparam string T = \"ab\";",
    );
    for (text, expected, at) in [
        ("S.len(1)", "takes no arguments, not 1", 0..8),
        ("S.putc", "its required arguments", 2..6),
        (
            "S.getc",
            "is a method of a string: call it with parentheses",
            2..6,
        ),
        ("S.substr(1)", "takes 2 arguments, not 1", 0..11),
        ("S.substr(1,)", "takes no empty argument", 0..12),
        ("S.substr(1, 2,)", "takes 2 arguments, not 3", 0..15),
        ("S.getc(1,)", "takes 1 argument, not 2", 0..10),
        ("S.getc(.bogus(1))", "takes no named argument", 7..16),
        ("S.compare(T,)", "takes 1 argument, not 2", 0..13),
        ("S.icompare(T,)", "takes 1 argument, not 2", 0..14),
        ("S.compare()", "takes 1 argument, not 0", 0..11),
        ("S.compare(T, 1)", "takes 1 argument, not 2", 0..15),
        ("S.icompare(T, 1)", "takes 1 argument, not 2", 0..16),
        ("S.compare(T, 1, 2)", "takes 1 argument, not 3", 0..18),
        (
            "S.compare(R)",
            "the argument of `compare` is a value of type `real`",
            10..11,
        ),
        (
            "S.bogus()",
            "`bogus` is not a method of a value of type `string`",
            2..7,
        ),
        (
            "S.bogus",
            "a value of type `string` has no method `bogus`",
            2..7,
        ),
        (
            "N.bogus",
            "a value of type `enum logic [2:0] { X, Y }` has no method `bogus`",
            2..7,
        ),
        ("N.next(1, 2)", "takes 0 or 1 arguments, not 2", 0..12),
        ("N.next(1,)", "takes 0 or 1 arguments, not 2", 0..10),
        ("N.prev(1,)", "takes 0 or 1 arguments, not 2", 0..10),
        ("N.next(.N(1))", "takes no named argument", 7..12),
        (
            "S.len() with (1)",
            "`len` does not accept a `with` clause",
            8..16,
        ),
        (
            "S.compare(T) with (S)",
            "`compare` does not accept a `with` clause",
            13..21,
        ),
        (
            "N.next() with (1)",
            "`next` does not accept a `with` clause",
            9..17,
        ),
    ] {
        let node = expr_sv(text);
        let mut diagnostics = Diagnostics::new();
        let value = common::with_scope(&scope, &mut diagnostics, |evaluator| {
            evaluator.evaluate(&node, None)
        });
        assert_eq!(value, None, "{text}");
        let messages = diagnostics.messages();
        assert!(
            messages.iter().any(|message| message.contains(expected)),
            "{text}: {:?}",
            messages
        );
        assert!(diagnostics.unsupported_constructs().is_empty(), "{text}");
        let start = node.text_range().start.as_usize();
        let range = diagnostics.errors()[0].range;
        assert_eq!(
            (range.start.as_usize() - start)..(range.end.as_usize() - start),
            at,
            "{text}: {}",
            diagnostics.errors()[0].message
        );
    }
}

/// The methods of a string that write it are read as a statement of a
/// constant function (IEEE 1800-2017 §6.16.2, §6.16.11 to §6.16.15):
/// `putc` writes a byte where its index names, `itoa`, `hextoa`, `octtoa`
/// and `bintoa` write an `integer`, and `realtoa` a `real`. The string is
/// a local of the function or an argument it receives, and what it holds
/// after the statement is read as any string is. A character that is 0, a
/// negative index and an index at or past the end of the string change
/// nothing; `itoa` writes a decimal with its sign, and the others the bits
/// of the value without leading zeros, so a negative value is its two's
/// complement; a value with a bit that is not known is written with `x`
/// for a decimal, and per digit in another base. The statement is a call,
/// or a cast to `void` of one.
#[test]
fn string_methods_that_write_their_string_write_a_variable_of_a_constant_function() {
    let scope = scope_of_sv(
        "function automatic int at_putc(input int i, input byte c); string s = \"abc\"; s.putc(i, c); \
           return s.len() * 10 + (s == \"aXc\"); endfunction \
         function automatic int wrapped(); string s = \"abc\"; s.putc(1, 321); return s.getc(1); endfunction \
         function automatic int nul(); string s = \"abc\"; s.putc(1, 0); return (s == \"abc\") * 10 + s.getc(1); endfunction \
         function automatic int empty(); string s; s.putc(0, \"X\"); return s.len() * 10 + (s == \"\"); endfunction \
         function automatic int twice(); string s = \"abc\"; s.putc(0, \"X\"); s.putc(2, \"Z\"); \
           return (s == \"XbZ\") * 10 + s.len(); endfunction \
         function automatic int in_loop(); string s = \"    \"; \
           for (int i = 0; i < 4; i++) s.putc(i, \"a\" + i); return (s == \"abcd\") * 10 + s.len(); endfunction \
         function automatic int unknown_index(); string s = \"abc\"; integer i; i = 'x; s.putc(i, \"X\"); \
           return (s == \"Xbc\") * 10 + s.len(); endfunction \
         function automatic int on_argument(input string a, input int i); a.putc(i, \"G\"); \
           return a.len() * 10 + (a == \"Gello\"); endfunction \
         function automatic int itoa(input integer n); string s = \"keep\"; s.itoa(n); return s.len() * 100 + s.getc(0); endfunction \
         function automatic int hextoa(input integer n); string s = \"keep\"; s.hextoa(n); return s.len() * 100 + s.getc(0); endfunction \
         function automatic int octtoa(input integer n); string s = \"keep\"; s.octtoa(n); return s.len() * 100 + s.getc(0); endfunction \
         function automatic int bintoa(input integer n); string s = \"keep\"; s.bintoa(n); return s.len() * 100 + s.getc(0); endfunction \
         function automatic int realtoa(input real r); string s = \"keep\"; s.realtoa(r); return s.len() * 100 + s.getc(0); endfunction \
         function automatic int voided(); string s = \"keep\"; void'(s.itoa(7)); return s.len() * 10 + (s == \"7\"); endfunction \
         function automatic int unknown_decimal(); string s = \"keep\"; integer n; n = 'x; s.itoa(n); return s.len() * 100 + s.getc(0); endfunction \
         function automatic int unknown_hex(); string s = \"keep\"; s.hextoa(32'h0000_0x01); return (s == \"x01\") * 10 + s.len(); endfunction \
         function automatic int unknown_bits(); string s = \"keep\"; s.bintoa(4'bzz01); return (s == \"zz01\") * 10 + s.len(); endfunction \
         function automatic int branch(input int take); string s = \"abc\"; if (take) s.putc(1, \"X\"); \
           return (s == \"aXc\") * 10 + s.len(); endfunction",
    );
    for (call, expected) in [
        ("at_putc(1, \"X\")", 31),
        ("at_putc(0, \"Y\")", 30),
        ("at_putc(3, \"d\")", 30),
        ("at_putc(9, \"d\")", 30),
        ("at_putc(-1, \"q\")", 30),
        ("wrapped()", 65),
        ("nul()", 108),
        ("empty()", 1),
        ("twice()", 13),
        ("in_loop()", 14),
        ("unknown_index()", 13),
        ("on_argument(\"hello\", 0)", 51),
        ("on_argument(\"hello\", 4)", 50),
        ("on_argument(\"hello\", 5)", 50),
        ("itoa(42)", 252),
        ("itoa(-42)", 345),
        ("itoa(0)", 148),
        ("itoa(2147483647)", 1050),
        ("itoa(-2147483648)", 1145),
        ("hextoa(255)", 302),
        ("hextoa(0)", 148),
        ("hextoa(-1)", 902),
        ("hextoa(65535)", 502),
        ("octtoa(8)", 249),
        ("octtoa(0)", 148),
        ("octtoa(-8)", 1151),
        ("bintoa(5)", 349),
        ("bintoa(0)", 148),
        ("bintoa(-2)", 3249),
        ("realtoa(3.5)", 351),
        ("realtoa(-0.25)", 545),
        ("realtoa(0.1)", 348),
        ("realtoa(0.0)", 148),
        ("realtoa(1.0)", 149),
        ("realtoa(100000.0)", 649),
        ("realtoa(1000000.0)", 549),
        ("realtoa(1.0e10)", 549),
        ("realtoa(-1.5e-7)", 845),
        ("realtoa(123456789.0)", 949),
        ("voided()", 11),
        ("branch(1)", 13),
        ("branch(0)", 3),
        ("unknown_decimal()", 220),
        ("unknown_hex()", 13),
        ("unknown_bits()", 14),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
    }
    // An argument is converted to the type of the formal one, as an
    // assignment converts it: a `longint` keeps its low 32 bits, and a real
    // is rounded away from zero at a half.
    let scope = scope_of_sv(
        "function automatic int of_long(input longint n); string s; s.itoa(n); return s.len() * 100 + s.getc(0); endfunction \
         function automatic int of_real(input real r); string s; s.itoa(r); return s.len() * 100 + s.getc(0); endfunction",
    );
    assert_eq!(
        eval_sv(&scope, "of_long(64'h1_0000_0005)").to_i128(),
        Some(153)
    );
    assert_eq!(eval_sv(&scope, "of_real(2.5)").to_i128(), Some(151));
}

/// A string that an element of an array local or a member of a struct
/// local holds takes the text the method writes, through the index and the
/// member names (IEEE 1800-2017 §6.16.2, §6.16.11 to §6.16.14). An index
/// outside the declared range, or one with an `x`, names no element, and
/// writes nothing. Verilator 5.054 reports an internal error for a
/// receiver behind a select, so these are checked against the standard
/// alone.
#[test]
fn string_methods_write_an_element_of_an_array_and_a_member_of_a_struct() {
    let scope = scope_of_sv(
        "typedef struct { string s; int n; } st_t; \
         function automatic int element(); string names[2] = '{\"ab\", \"cdef\"}; names[1].putc(0, \"Q\"); \
           return (names[1] == \"Qdef\") * 100 + names[0].len() * 10 + names[1].len(); endfunction \
         function automatic int element_itoa(input int i); string names[2] = '{\"ab\", \"cdef\"}; names[i].itoa(42); \
           return (names[i] == \"42\") * 100 + names[1 - i].len() * 10 + names[i].len(); endfunction \
         function automatic int member(); st_t st; st.s = \"xy\"; st.s.itoa(1234); return (st.s == \"1234\") * 100 + st.s.len(); endfunction \
         function automatic int member_hex(); st_t st; st.s = \"xy\"; st.n = 7; st.s.hextoa(255); \
           return (st.s == \"ff\") * 1000 + st.n * 10 + st.s.len(); endfunction \
         function automatic int nested(); st_t rows[2]; rows[1].s = \"ab\"; rows[1].n = 5; rows[1].s.putc(0, \"Z\"); \
           return (rows[1].s == \"Zb\") * 100 + rows[1].n * 10 + rows[1].s.len(); endfunction \
         function automatic int outside(); string names[2] = '{\"ab\", \"cdef\"}; names[7].putc(0, \"Q\"); \
           return names[1].len() * 10 + names[0].len(); endfunction \
         function automatic int unknown(); string names[2] = '{\"ab\", \"cdef\"}; integer i; i = 'x; names[i].putc(0, \"Q\"); \
           return (names[0] == \"ab\") * 100 + names[1].len() * 10 + names[0].len(); endfunction",
    );
    for (call, expected) in [
        ("element()", 124),
        ("element_itoa(1)", 122),
        ("element_itoa(0)", 142),
        ("member()", 104),
        ("member_hex()", 1072),
        ("nested()", 152),
        ("outside()", 42),
        ("unknown()", 142),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, call, &mut diagnostics).and_then(|value| value.to_i128()),
            Some(expected),
            "{call}"
        );
        assert!(diagnostics.is_empty(), "{call}: {:?}", diagnostics.all());
    }
}

/// For a finite input, `realtoa` writes the fewest digits that `atoreal`
/// reads back as the same value (IEEE 1800-2017 §6.16.15, §6.16.10).
/// The notation follows the pinned Verilator, with an exponent of at least
/// two digits for magnitudes below 1e-4 and from one million.
#[test]
fn realtoa_writes_what_atoreal_reads_back() {
    let scope = scope_of_sv(
        "function automatic real round(input real r); string s = \"keep\"; s.realtoa(r); return s.atoreal(); endfunction \
         function automatic int text(input real r); string s; s.realtoa(r); return s.len() * 100 + s.getc(0); endfunction",
    );
    let literal = |real: f64| format!("{real:e}");
    for real in [
        0.0,
        -0.0,
        1.0,
        0.5,
        0.1,
        -0.25,
        3.5,
        42.125,
        999999.0,
        100000.0,
        0.0001,
        123456789.0,
        1.0e10,
        1234560.0,
        -1.5e-7,
        0.1 + 0.2,
        -1.0 / 3.0,
        std::f64::consts::PI,
        1.5e300,
        -2.5e-300,
        f64::MAX,
    ] {
        assert_eq!(
            eval_sv(&scope, &format!("round({})", literal(real))),
            real_value(real),
            "{real}"
        );
    }
    for expression in ["1.0/0.0", "-1.0/0.0", "0.0/0.0"] {
        assert_eq!(
            eval_sv(&scope, &format!("round({expression})")),
            real_value(0.0),
            "{expression}"
        );
    }
    for (real, length, first) in [
        (1.0e10, 5, b'1'),
        (100000.0, 6, b'1'),
        (1234567.0, 7, b'1'),
        (1.5e300, 8, b'1'),
        (-2.5e-300, 9, b'-'),
        (f64::MAX, 23, b'1'),
    ] {
        assert_eq!(
            eval_sv(&scope, &format!("text({})", literal(real))).to_i128(),
            Some(length as i128 * 100 + i128::from(first)),
            "{real}"
        );
    }
}

/// A method that writes its string is called as a statement and gives no
/// value (IEEE 1800-2017 §6.16.2, §13.4). Read for a value, it is an error
/// at the method. The string it writes is the function's to assign, as the
/// left-hand side of an assignment is, on a branch that is not taken too;
/// its arguments are checked as those of any method are, at the call or at
/// the argument; and a receiver of another type is an error at the method.
#[test]
fn string_methods_that_write_report_a_value_read_the_receiver_and_the_arguments() {
    let decls = "localparam string S = \"ab\"; function void nothing(); endfunction";
    for (locals, statement, target, message) in [
        (
            "string s = \"abc\"; int x;",
            "x = s.putc(0, 65);",
            "putc",
            "gives no value",
        ),
        (
            "string s = \"abc\";",
            "return s.itoa(5);",
            "itoa",
            "gives no value",
        ),
        (
            "int i;",
            "i.putc(0, \"Q\");",
            "putc",
            "`putc` is not a method of a value of type `int`",
        ),
        (
            "string s = \"abc\";",
            "S.putc(0, 65);",
            "S.putc",
            "`S` is none of them",
        ),
        (
            "string s = \"abc\";",
            "if (0) S.itoa(5);",
            "S.itoa",
            "`S` is none of them",
        ),
        (
            "const string s = \"abc\";",
            "s.putc(0, 65);",
            "s.putc",
            "cannot assign to const variable `s`",
        ),
        (
            "const string s = \"abc\";",
            "if (0) s.itoa(5);",
            "s.itoa",
            "cannot assign to const variable `s`",
        ),
        (
            "const string s = \"abc\";",
            r"s.\putc (0, 65);",
            r"s.\putc",
            "cannot assign to const variable `s`",
        ),
        (
            "const string s = \"abc\";",
            r"if (0) s.\itoa (5);",
            r"s.\itoa",
            "cannot assign to const variable `s`",
        ),
        (
            "string s = \"abc\";",
            "u.s.putc(0, 65);",
            "u.s.putc",
            "shall not assign a hierarchical name",
        ),
        (
            "string s = \"abc\";",
            "s.putc(1);",
            "s.putc(1)",
            "takes 2 arguments, not 1",
        ),
        (
            "string s = \"abc\";",
            "s.putc(1,);",
            "s.putc(1,)",
            "takes no empty argument",
        ),
        (
            "string s = \"abc\";",
            "s.putc(.i(1), 2);",
            ".i(1)",
            "takes no named argument",
        ),
        (
            "string s = \"abc\";",
            "s.itoa();",
            "s.itoa()",
            "takes 1 argument, not 0",
        ),
        (
            "string s = \"abc\";",
            "s.itoa(1, 2);",
            "s.itoa(1, 2)",
            "takes 1 argument, not 2",
        ),
        (
            "string s = \"abc\";",
            "s.putc(S, 1);",
            "S",
            "the argument of `putc` is a value of type `string`, and the method takes an `int`",
        ),
        (
            "string s = \"abc\";",
            "s.putc(0, S);",
            "S",
            "the argument of `putc` is a value of type `string`, and the method takes a `byte`",
        ),
        (
            "string s = \"abc\";",
            "s.realtoa(S);",
            "S",
            "the argument of `realtoa` is a value of type `string`, and the method takes a `real`",
        ),
        (
            "string s = \"abc\";",
            "s.itoa(S);",
            "S",
            "the argument of `itoa` is a value of type `string`, and the method takes an `integer`",
        ),
        (
            "string s = \"abc\";",
            "missing(s);",
            "missing",
            "`missing` is not a function this scope knows",
        ),
    ] {
        for (open, close) in [("", ""), ("begin", "end")] {
            let source = format!(
                "module m; {decls} function automatic int f(); {open} {locals} {statement} \
                 return 1; {close} endfunction localparam int R = f(); endmodule"
            );
            let parse = Language::SystemVerilog.parse(&source);
            assert!(parse.is_ok(), "{}", parse.render("m.sv"));
            let mut scope = MapScope::new();
            let mut diagnostics = Diagnostics::new();
            for item in common::module_items(&parse) {
                scope.add_item(&item, &mut diagnostics);
            }
            assert!(
                scope.get("R").and_then(Binding::value).is_none(),
                "{source}"
            );
            let [error] = diagnostics.errors() else {
                panic!("{source}: {:?}", diagnostics.all());
            };
            assert!(diagnostics.unsupported_constructs().is_empty(), "{source}");
            assert!(error.message.contains(message), "{source}: {error:?}");
            let (start, end) = error.range.as_usize();
            assert_eq!(&parse.source()[start..end], target, "{source}: {error:?}");
        }
    }

    // A statement that is an expression of any other kind is still not
    // read: a cast to `void` of what is no call.
    let source = "module m; function automatic int f(); string s = \"ab\"; void'(s); return s.len(); endfunction \
                  function void nothing(); endfunction localparam int R = f(); endmodule";
    let parse = Language::SystemVerilog.parse(source);
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(scope.get("R").and_then(Binding::value).is_none());
    let [unsupported] = diagnostics.unsupported_constructs() else {
        panic!("{:?}", diagnostics.all());
    };
    assert_eq!(
        unsupported.message,
        "an expression as a statement of a constant function is not supported yet"
    );
    assert_eq!(
        &parse.source()[unsupported.range.start.as_usize()..unsupported.range.end.as_usize()],
        "void'(s);"
    );
    assert!(diagnostics.errors().is_empty(), "{:?}", diagnostics.all());
}

/// A call of a function is a statement of a constant function (IEEE
/// 1800-2017 §13.4, A.6.10): `f(x);`, `void'(f(x));` and `f;` run the
/// function as a call read for a value runs, and the value it gives is done
/// without. A function declared `void` is called this way alone: read for
/// a value, its call is an error at the call. The arguments are read in the
/// types of the ports, and what the callee reports is reported where it
/// stands.
#[test]
fn a_call_of_a_function_is_a_statement_of_a_constant_function() {
    let scope = scope_of_sv(
        "function automatic void bump(); endfunction \
         function automatic void check(input int a); int y = 1 / a; endfunction \
         function automatic int give(input int a); return a + 1; endfunction \
         function automatic int twice(input int a = 4); return a * 2; endfunction \
         function automatic int statements(); \
           int s = 0; bump(); void'(check(5)); give(1); void'(give(2)); return s + 7; \
         endfunction \
         function automatic int named(); bump; twice; return 1; endfunction \
         function automatic int looped(); \
           int s = 0; for (int i = 0; i < 3; i++) begin void'(give(i)); s = s + i; end \
           return s; \
         endfunction \
         function automatic int branch(input int c); \
           if (c) bump(); else void'(give(1)); return 2; \
         endfunction \
         function automatic int popped(); \
           int q[$] = '{3, 7, 9}; q.pop_front(); void'(q.pop_back()); return q.size() * 10 + q[0]; \
         endfunction \
         function automatic int nested(input int a[2]); return a[0] * 10 + a[1]; endfunction \
         function automatic int through(); nested('{1, 2}); return 5; endfunction \
         localparam int S = statements(); localparam int N = named(); localparam int L = looped(); \
         localparam int T = twice(); localparam int B1 = branch(1); localparam int B0 = branch(0); \
         localparam int P = popped(); localparam int R = through();",
    );
    for (name, expected) in [
        ("S", 7),
        ("N", 1),
        ("L", 3),
        ("T", 8),
        ("B1", 2),
        ("B0", 2),
        ("P", 17),
        ("R", 5),
    ] {
        assert_eq!(eval_sv(&scope, name).to_i128(), Some(expected), "{name}");
    }
    // The name of a function declared `void` has the type `void`, and no
    // value, where a statement calls it; a value read of its call is an
    // error at the call.
    assert_eq!(typed_sv(&scope, "void'(bump())"), DataType::Void);
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_sv_diags(&scope, "bump()", &mut diagnostics),
        DataType::Void
    );
    assert!(diagnostics.is_empty(), "{:?}", diagnostics.all());
}

#[test]
fn function_call_statements_require_systemverilog() {
    let source = "module m;
        function integer g(input integer x); g = x + 1; endfunction
        function integer f(input integer x); begin g(x); f = x; end endfunction
        localparam integer R = f(7); endmodule";
    for language in [Language::Verilog2005, Language::SystemVerilog] {
        let parse = language.parse(source);
        assert!(parse.is_ok(), "{}", parse.render("m.v"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let result = scope.get("R").and_then(Binding::value);
        if language.is_systemverilog() {
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
            assert_eq!(result.and_then(Value::to_i128), Some(7));
        } else {
            assert!(result.is_none());
            let [error] = diagnostics.errors() else {
                panic!("{diagnostics:?}");
            };
            assert!(error
                .message
                .contains("a call of `g` in a constant function"));
            assert_eq!(
                &source[error.range.start.as_usize()..error.range.end.as_usize()],
                "g(x);"
            );
        }
    }
}

fn assert_call_diagnostic(source: &str, at: &str, message: &str) {
    let parse = Language::SystemVerilog.parse(source);
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    let [error] = diagnostics.errors() else {
        panic!("{source}: {diagnostics:?}");
    };
    assert!(
        diagnostics.unsupported_constructs().is_empty(),
        "{diagnostics:?}"
    );
    assert!(error.message.contains(message), "{source}: {error:?}");
    assert_eq!(
        &source[error.range.start.as_usize()..error.range.end.as_usize()],
        at
    );
    assert!(scope.get("R").and_then(Binding::value).is_none());
}

#[test]
fn untaken_call_statements_check_the_callee_body_without_running_it() {
    for call in ["sink;", "sink();"] {
        let source = format!(
            "module m;
            function automatic int sink(); return absent; endfunction
            function automatic int f(input int c); if (c) {call} return 7; endfunction
            localparam int R = f(0); endmodule"
        );
        assert_call_diagnostic(&source, "absent", "`absent` is not a name this scope knows");
        let scope = scope_of_sv(&format!(
            "function automatic int sink(); return sink(); endfunction
             function automatic int f(input int c); if (c) {call} return 7; endfunction
             localparam int R = f(0);"
        ));
        assert_eq!(eval_sv(&scope, "R").to_i128(), Some(7));
    }
}

#[test]
fn unevaluated_call_arguments_report_pattern_errors_at_the_pattern() {
    for (decl, stmt) in [
        ("int", "void'(sink('{1}));"),
        ("int", "if (sink('{1}) + 1) return 8;"),
        ("localparam int", "if (0) sink('{1});"),
        ("localparam int", "repeat (0) void'(sink('{1}));"),
        (
            "localparam int",
            "if (0) begin int local_value; return local_value + sink('{1}); end",
        ),
    ] {
        let source = format!(
            "module m;
            function automatic int sink(input int a[2]); return a[0]; endfunction
            function automatic int f(); {stmt} return 7; endfunction
            {decl} R = f(); endmodule"
        );
        assert_call_diagnostic(
            &source,
            "'{1}",
            "the assignment pattern has 1 value, and `int $ [0:1]` has 2 elements",
        );
    }
}

/// What a call of a function as a statement of a constant function reports,
/// and where (IEEE 1800-2017 §13.4, A.6.10): a task and a system task are
/// not called from a constant function, the arguments are checked as those
/// of any call, a function declared `void` gives no value, a statement that
/// is not a call of a function is not read, and recursion has an end.
#[test]
fn call_statements_of_a_constant_function_report_what_breaks_a_rule() {
    let decls = "task automatic t(input int a); endtask";
    for (locals, statement, target, kind, message) in [
        (
            "string s = \"a\";",
            "give(s);",
            "s",
            "error",
            "the argument `a` of `give` is a value of type `string`, and the port has type `int`",
        ),
        (
            "string s = \"a\";",
            "void'(give(s));",
            "s",
            "error",
            "the argument `a` of `give` is a value of type `string`, and the port has type `int`",
        ),
        (
            "int x = 0;",
            "give(1, 2);",
            "give(1, 2)",
            "error",
            "`give` takes at most 1 argument",
        ),
        (
            "int x = 0;",
            "t(x);",
            "t",
            "error",
            "`t` is not a function this scope knows",
        ),
        (
            "int x = 0;",
            "$display(x);",
            "$display(x);",
            "error",
            "a call of `$display` in a constant function",
        ),
        (
            "int x = 0;",
            "x = bump();",
            "bump()",
            "error",
            "`bump()` is a value of type `void`, and the target has type `int`",
        ),
        (
            "int x = 0;",
            "void'(x);",
            "void'(x);",
            "unsupported",
            "an expression as a statement of a constant function is not supported yet",
        ),
        (
            "int x = 0;",
            "void'($clog2(3));",
            "void'($clog2(3));",
            "unsupported",
            "an expression as a statement of a constant function is not supported yet",
        ),
        (
            "int x = 0;",
            "again();",
            "again()",
            "error",
            "constant functions call one another deeper than",
        ),
        (
            "int x = 0;",
            "again;",
            "again()",
            "error",
            "constant functions call one another deeper than",
        ),
        (
            "int x = 0;",
            "check(V);",
            "V",
            "error",
            "`V` is a variable: a constant expression may only read parameters",
        ),
    ] {
        for (open, close) in [("", ""), ("begin", "end")] {
            let source = format!(
                "module m; {decls} int V; \
                 function automatic void bump(); endfunction \
                 function automatic void check(input int a); endfunction \
                 function automatic int give(input int a); return a + 1; endfunction \
                 function automatic void again(); again(); endfunction \
                 function automatic int f(); {open} {locals} {statement} return 1; {close} endfunction \
                 localparam int R = f(); endmodule"
            );
            let parse = Language::SystemVerilog.parse(&source);
            assert!(parse.is_ok(), "{}", parse.render("m.sv"));
            let mut scope = MapScope::new();
            let mut diagnostics = Diagnostics::new();
            for item in common::module_items(&parse) {
                scope.add_item(&item, &mut diagnostics);
            }
            assert!(
                scope.get("R").and_then(Binding::value).is_none(),
                "{source}"
            );
            let text = |range: &iapyx_syntax::TextRange| {
                &parse.source()[range.start.as_usize()..range.end.as_usize()]
            };
            let reported = match kind {
                "error" => diagnostics
                    .errors()
                    .first()
                    .unwrap_or_else(|| panic!("{source}: {:?}", diagnostics.all())),
                _ => diagnostics
                    .unsupported_constructs()
                    .first()
                    .unwrap_or_else(|| panic!("{source}: {:?}", diagnostics.all())),
            };
            assert!(
                reported.message.contains(message),
                "{source}: {:?}",
                diagnostics.all()
            );
            assert_eq!(text(&reported.range), target, "{source}: {reported:?}");
            match kind {
                "error" => assert!(diagnostics.unsupported_constructs().is_empty(), "{source}"),
                _ => assert!(diagnostics.errors().is_empty(), "{source}"),
            }
        }
    }
}

/// A call of a function as a statement of a constant function is typed
/// where no value is read (IEEE 1800-2017 §13.4): in the untaken arm of a
/// branch of a constant call, with its arguments checked in the types of
/// the ports, and in the initializer of a variable that is not a constant.
#[test]
fn call_statements_are_typed_where_no_value_is_read() {
    // A call statement is checked as a call read for a value is: what the
    // body declares is reported whether or not the arm runs, and the type of
    // an argument where the statement runs.
    for (locals, arms, taken, message) in [
        (
            "int x = 0;",
            "if (c) begin give(1, 2); end",
            1,
            "`give` takes at most 1 argument",
        ),
        (
            "int x = 0;",
            "if (c) begin give(1, 2); end",
            0,
            "`give` takes at most 1 argument",
        ),
        (
            "int x = 0; string s = \"a\";",
            "if (c) begin void'(give(s)); end",
            1,
            "the argument `a` of `give` is a value of type `string`, and the port has type `int`",
        ),
    ] {
        let source = format!(
            "module m; function automatic int give(input int a); return a + 1; endfunction \
             function automatic int f(input int c); {locals} {arms} return x + 7; endfunction \
             localparam int U = f({taken}); endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            scope.get("U").and_then(Binding::value).is_none(),
            "{source}"
        );
        assert!(diagnostics.unsupported_constructs().is_empty(), "{source}");
        let [error] = diagnostics.errors() else {
            panic!("{source}: {:?}", diagnostics.all());
        };
        assert!(error.message.contains(message), "{source}: {error:?}");
    }
    // The initializer of a variable that is not a constant types the
    // statements of the call without running them.
    let scope = scope_of_sv(
        "function automatic void bump(); endfunction \
         function automatic int give(input int a); return a + 1; endfunction \
         function automatic int g(); int x = 0; if (x) begin bump(); void'(give(1)); end return 3; endfunction \
         int uninitialized = g();",
    );
    assert!(scope.get("uninitialized").is_some());
    // A statement of an arm that is not run is read as a call too.
    let scope = scope_of_sv(
        "function automatic void bump(); endfunction \
         function automatic int give(input int a); return a + 1; endfunction \
         function automatic int f(input int c); int x = 0; \
           if (c) begin bump(); void'(give(1)); end return 7; endfunction \
         localparam int T = f(1); localparam int V = f(0);",
    );
    assert_eq!(eval_sv(&scope, "T").to_i128(), Some(7));
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        eval_sv_diags(&scope, "V", &mut diagnostics).and_then(|value| value.to_i128()),
        Some(7)
    );
    assert!(diagnostics.is_empty(), "{:?}", diagnostics.all());
}

/// An assignment pattern as an actual argument of a call takes the type of
/// the formal argument it is passed to (IEEE 1800-2017 §10.9, §13.5), as an
/// initializer takes the type of what it initializes: one value per
/// element or member, each converted to its type, a keyed, a replicated, a
/// nested and a `default` pattern, a pattern for a dynamic array, a queue,
/// an associative array and a packed value, and the default value of an
/// omitted argument.
#[test]
fn an_assignment_pattern_is_read_as_an_argument_of_a_call() {
    let scope = scope_of_sv(
        "typedef struct { int x; int y; } pair_t; \
         function automatic int fixed(input int a[2]); return a[0] * 10 + a[1]; endfunction \
         function automatic int record(input pair_t p); return p.x * 10 + p.y; endfunction \
         function automatic int dynamic(input int a[]); \
           int t = 0; foreach (a[i]) t = t * 10 + a[i]; return t + 1000 * a.size(); \
         endfunction \
         function automatic int line(input int q[$]); \
           int t = 0; foreach (q[i]) t = t * 10 + q[i]; return t + 1000 * q.size(); \
         endfunction \
         function automatic int lookup(input int a[string]); return a.num() * 100 + a[\"x\"]; endfunction \
         function automatic int by_default(input int a[2] = '{3, 4}); return a[0] * 10 + a[1]; endfunction \
         function automatic int keyed_default(input int a[2] = '{0: 5, default: 1}); return a[0] * 10 + a[1]; endfunction \
         function automatic int rows(input int a[2][2]); \
           return a[0][0] * 1000 + a[0][1] * 100 + a[1][0] * 10 + a[1][1]; \
         endfunction \
         function automatic int inner(); return fixed('{3, 4}); endfunction \
         function automatic int twice(input int a[2]); return fixed(a) + 100 * fixed('{7, 8}); endfunction \
         function automatic int method(); \
           int q[$][2]; q.push_back('{5, 6}); \
           return q.size() * 100 + q[0][0] * 10 + q[0][1]; \
         endfunction \
         function automatic int nibble(input logic [3:0] v); return v; endfunction \
         function automatic int bits_of(input bit b[2]); return b[0] * 10 + b[1]; endfunction \
         localparam int A = fixed('{1, 2}); localparam int B = fixed('{1: 8, default: 7}); \
         localparam int C = record('{y: 6, x: 5}); localparam int D = dynamic('{1, 2, 3}); \
         localparam int E = line('{1, 2}); localparam int F = lookup('{\"x\": 5}); \
         localparam int G = by_default(); localparam int H = keyed_default(); \
         localparam int I = inner(); localparam int J = twice('{1, 2}); localparam int K = method(); \
         localparam int L = rows('{'{1, 2}, '{3, 4}}); localparam int M = rows('{default: 0, 1: '{5, 6}}); \
         localparam int N = nibble('{1'b1, 1'b0, 1'b1, 1'b1}); localparam int O = bits_of('{1, 1}); \
         localparam int P = fixed('{2{9}}); localparam int Q = fixed('{1.9, 8'h12}); \
         localparam int R = fixed(.a('{4, 5}));",
    );
    for (name, expected) in [
        ("A", 12),
        ("B", 78),
        ("C", 56),
        ("D", 3123),
        ("E", 2012),
        ("F", 105),
        ("G", 34),
        ("H", 51),
        ("I", 34),
        ("J", 7812),
        ("K", 156),
        ("L", 1234),
        ("M", 56),
        ("N", 0b1011),
        ("O", 11),
        ("P", 99),
        ("Q", 38),
        ("R", 45),
    ] {
        assert_eq!(eval_sv(&scope, name).to_i128(), Some(expected), "{name}");
    }
}

/// An assignment pattern as an actual argument of a call reports what
/// breaks a rule where it is written (IEEE 1800-2017 §10.9): a wrong count
/// at the pattern, an unknown member at the member and a pattern for a type
/// that has no parts at the pattern.
#[test]
fn an_assignment_pattern_as_an_argument_reports_what_breaks_a_rule() {
    let scope = scope_of_sv(
        "typedef struct { int x; int y; } pair_t; \
         function automatic int fixed(input int a[2]); return a[0] * 10 + a[1]; endfunction \
         function automatic int record(input pair_t p); return p.x * 10 + p.y; endfunction \
         function automatic int scalar(input int a); return a; endfunction",
    );
    for (text, construct, message) in [
        (
            "fixed('{1, 2, 3})",
            "'{1, 2, 3}",
            "the assignment pattern has 3 values, and `int $ [0:1]` has 2 elements",
        ),
        (
            "fixed('{2: 1})",
            "2",
            "the index `2` is outside `[0:1]`, the declared range of `int $ [0:1]`",
        ),
        (
            "record('{x: 1, z: 2})",
            "z",
            "`z` does not name a member of",
        ),
        (
            "record('{1, 2, 3})",
            "'{1, 2, 3}",
            "the assignment pattern has 3 values, and",
        ),
        (
            "scalar('{1})",
            "'{1}",
            "the assignment pattern has 1 value, and `int` has 32 elements",
        ),
    ] {
        let node = expr_sv(text);
        let mut diagnostics = Diagnostics::new();
        let value = common::with_scope(&scope, &mut diagnostics, |evaluator| {
            evaluator.evaluate(&node, None)
        });
        assert_eq!(value, None, "{text}");
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{text}: {:?}",
            diagnostics.all()
        );
        let [error] = diagnostics.errors() else {
            panic!("{text}: {:?}", diagnostics.all());
        };
        assert!(error.message.contains(message), "{text}: {error:?}");
        let offset = node.text_range().start.as_usize();
        assert_eq!(
            &node.text()
                [error.range.start.as_usize() - offset..error.range.end.as_usize() - offset],
            construct,
            "{text}: {error:?}"
        );
    }
    // The default value of an omitted argument is a pattern read in the
    // type of the port, and what breaks a rule in it is reported there.
    let source =
        "module m; function automatic int give(input int a = '{1}); return a; endfunction \
                  localparam int R = give(); endmodule";
    let parse = Language::SystemVerilog.parse(source);
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(scope.get("R").and_then(Binding::value).is_none());
    let [error] = diagnostics.errors() else {
        panic!("{:?}", diagnostics.all());
    };
    assert!(
        error
            .message
            .contains("the assignment pattern has 1 value, and `int` has 32 elements"),
        "{error:?}"
    );
    assert_eq!(
        &source[error.range.start.as_usize()..error.range.end.as_usize()],
        "'{1}"
    );
    assert!(diagnostics.unsupported_constructs().is_empty());
}

/// An assignment pattern as an actual argument of a call is typed where no
/// value is read (IEEE 1800-2017 §10.9, §13.4): in a call of an untaken arm
/// of a constant call and in the initializer of a variable that is not a
/// constant, each value in the type of its element or member.
#[test]
fn an_assignment_pattern_as_an_argument_is_typed_where_no_value_is_read() {
    let source = "module m; typedef struct { int x; int y; } pair_t; \
                  function automatic int fixed(input int a[2]); return a[0] * 10 + a[1]; endfunction \
                  function automatic int member(input pair_t p); return p.y; endfunction \
                  function automatic int f(input int c); int x = 0; \
                    if (c) begin x = fixed('{1, 2}); x = x + member('{1, 2}); end \
                    return x + 7; \
                  endfunction \
                  int k; int V = fixed('{1, k}); int Y = member('{k, 2}); \
                  localparam int U = f(0); endmodule";
    let parse = Language::SystemVerilog.parse(source);
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(diagnostics.is_empty(), "{:?}", diagnostics.all());
    assert_eq!(
        scope
            .get("U")
            .and_then(Binding::value)
            .and_then(|value| value.to_i128()),
        Some(7)
    );
    for name in ["V", "Y"] {
        assert!(scope.get(name).and_then(Binding::value).is_none(), "{name}");
        assert!(scope.get(name).is_some(), "{name}");
    }
    assert_eq!(typed_sv(&scope, "V"), DataType::int());
    assert_eq!(typed_sv(&scope, "Y"), DataType::int());
}

/// A method that writes its string gives no value (IEEE 1800-2017 §6.16.2,
/// §13.4): read for a value in a constant expression, it is an error of
/// the language at the method, and not a construct iapyx does not read.
/// Where no value is read, its type is `void`, as that of a function
/// declared `void` is.
#[test]
fn a_method_that_writes_its_string_gives_no_value() {
    let scope = scope_of_sv("localparam string S = \"ab\"; localparam real R = 1.5;");
    for (text, at) in [
        ("S.putc(0, 65)", 2..6),
        ("S.itoa(5)", 2..6),
        ("S.hextoa(5)", 2..8),
        ("S.octtoa(5)", 2..8),
        ("S.bintoa(5)", 2..8),
        ("S.realtoa(R)", 2..9),
    ] {
        let node = expr_sv(text);
        let mut diagnostics = Diagnostics::new();
        let value = common::with_scope(&scope, &mut diagnostics, |evaluator| {
            evaluator.evaluate(&node, None)
        });
        assert_eq!(value, None, "{text}");
        let messages = diagnostics.messages();
        assert!(
            messages
                .iter()
                .any(|message| message.contains("gives no value")),
            "{text}: {:?}",
            messages
        );
        assert!(diagnostics.unsupported_constructs().is_empty(), "{text}");
        let start = node.text_range().start.as_usize();
        let range = diagnostics.errors()[0].range;
        assert_eq!(
            (range.start.as_usize() - start)..(range.end.as_usize() - start),
            at,
            "{text}: {}",
            diagnostics.errors()[0].message
        );
    }
    for text in ["S.putc(0, 65)", "S.itoa(5)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, text, &mut diagnostics),
            DataType::Void,
            "{text}"
        );
        assert!(diagnostics.is_empty(), "{text}: {:?}", diagnostics.all());
    }
    // Its arguments are checked where no value is read.
    for (text, expected) in [
        ("S.putc", "its required arguments"),
        ("S.itoa", "its required arguments"),
        ("S.hextoa", "its required arguments"),
        ("S.octtoa", "its required arguments"),
        ("S.bintoa", "its required arguments"),
        ("S.realtoa", "its required arguments"),
        ("S.putc(1)", "takes 2 arguments, not 1"),
        ("S.itoa(1, 2)", "takes 1 argument, not 2"),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, text, &mut diagnostics),
            DataType::Error,
            "{text}"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains(expected)),
            "{text}: {:?}",
            diagnostics.messages()
        );
    }
}

/// A cast to `void` reads its operand and gives no value, as a function
/// declared `void` does (IEEE 1800-2017 §6.24, §13.4): it has the type
/// `void`, and a value of that type gives no parameter a value.
#[test]
fn a_void_cast_has_the_type_and_no_value() {
    let scope = scope_of_sv("localparam string S = \"ab\"; function void nothing(); endfunction");
    for text in ["void'(nothing())", "void'(S.len())", "void'(1)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, text, &mut diagnostics),
            DataType::Void
        );
        assert!(diagnostics.is_empty(), "{text}: {:?}", diagnostics.all());
        let node = expr_sv(text);
        let mut diagnostics = Diagnostics::new();
        let value = common::with_scope(&scope, &mut diagnostics, |evaluator| {
            evaluator.evaluate(&node, None)
        });
        assert_eq!(value, None, "{text}");
        assert!(diagnostics.is_empty(), "{text}: {:?}", diagnostics.all());
    }
    let node = expr_sv("void'(1)");
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        common::with_scope(&scope, &mut diagnostics, |evaluator| {
            evaluator.evaluate(&node, Some(&DataType::int()))
        }),
        None
    );
    // A parameter of another type takes its value from neither, as from
    // no call of a function declared `void`.
    for text in ["void'(1)", "nothing()"] {
        let source = format!(
            "module m; function void nothing(); endfunction localparam int P = {text}; endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(scope.get("P").and_then(Binding::value).is_none(), "{text}");
        let [error] = diagnostics.errors() else {
            panic!("{text}: {:?}", diagnostics.all());
        };
        assert_eq!(
            error.message,
            format!("`{text}` is a value of type `void`, and the target has type `int`")
        );
        assert_eq!(
            &parse.source()[error.range.start.as_usize()..error.range.end.as_usize()],
            text
        );
    }
}

/// An index of a named string reads a byte, the ASCII code at the index, as
/// `getc` gives it (IEEE 1800-2017 §6.16, Table 6-9): the type is `byte`,
/// signed (§6.11.1); the value is read of a constant, and the type alone of
/// a variable; and an index outside the string reads 0. A range or a part
/// select of a string names no bit. Icarus Verilog 13.0 reads the index in
/// a parameter initializer as a bit of the vector of the characters, which
/// `tests/typing_differential.rs::an_index_of_a_string_matches_verilator`
/// records.
#[test]
fn an_index_of_a_string_reads_the_byte_that_getc_returns() {
    let scope = scope_of_sv(
        "localparam string S = \"ab\"; localparam string E = \"\"; localparam string H = 24'h6162ff; \
         localparam string A[2] = '{\"ab\", \"cd\"}; typedef struct { string s; int n; } st_t; \
         string v; string names[2]; st_t st; int n; byte b; \
         function automatic int si_local(); string s = \"hello\"; return s[1]; endfunction \
         function automatic int si_argument(input string s, input int i); return s[i]; endfunction \
         function automatic int si_wide(input string s, input int i); int c; c = s[i]; return c; endfunction \
         function automatic byte si_byte(input string s, input int i); byte c; c = s[i]; return c; endfunction \
         function automatic int si_loop(); string s = \"abcd\"; int i; int t = 0; \
         for (i = 0; i < 4; i++) t = t * 10 + (s[i] - 96); return t; endfunction",
    );
    let byte = typed_sv(&scope, "b");
    assert_eq!(typed_sv(&scope, "S.getc(1)"), byte);
    // The type alone is read of a variable, of an element and of a member.
    for text in ["v[n]", "v[1]", "names[1][n]", "st.s[n]"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, text, &mut diagnostics),
            byte,
            "{text}"
        );
        assert!(diagnostics.is_empty(), "{text}: {:?}", diagnostics.all());
    }
    assert_eq!(typed_sv(&scope, "$bits(v[n])"), DataType::int());
    assert_eq!(eval_sv(&scope, "$bits(v[n])").to_i128(), Some(8));
    for (text, expected) in [
        ("S[0]", 97),
        ("S[1]", 98),
        ("S[2]", 0),
        ("S[-1]", 0),
        ("E[0]", 0),
        ("H[2]", -1),
        ("H[1]", 98),
        ("S[1'bx]", 0),
        // An index wider than an `int` is converted to one, as the argument
        // of `getc` is: bit 32 does not count, and bit 31 is a sign.
        ("S[64'h1_0000_0001]", 98),
        ("S[64'h1_0000_0000]", 97),
        ("S[64'hffff_ffff]", 0),
        ("S[64'h1_ffff_ffff]", 0),
        ("S[(129'h1 << 128) | 129'h1]", 98),
        // Unknown bits above the 32nd are dropped with the rest; an unbased
        // literal is as wide as that `int`, so `'1` is -1.
        ("S[64'hxxxx_xxxx_0000_0001]", 98),
        ("S[64'h0000_0001_xxxx_xxxx]", 0),
        ("S['1]", 0),
        ("S['0]", 97),
        // Grouping and the context-determined unary operators pass the
        // `int` width to the unbased literal, so `('1)` is as wide as `'1`.
        ("S[('1)]", 0),
        ("S[+'1]", 0),
        ("S[+(+'1)]", 0),
        ("S[-'1]", 98),
        ("S[-('1)]", 98),
        ("S[~'1]", 97),
        // Recorded against Verilator 5.054, which prints 98 here: `~` passes
        // the 32-bit context to its operand (Table 5-22), so this is -1.
        ("S[~('0)]", 0),
        ("{S, \"Q\"}[('1)]", 0),
        ("{S, \"Q\"}[+'1]", 0),
        ("S[1 ? '1 : '1]", 98),
        ("S[8'hff + 8'd2]", 98),
        ("S[8'd128 << 1]", 97),
        ("A[1][0]", 99),
        ("A[0][1]", 98),
        ("S[S[1] - 97]", 98),
        ("si_byte(H, 2)", -1),
        ("si_byte(S, 1)", 98),
        // The select after a concatenation or a replication of strings is
        // read by the same path.
        ("{S, \"Q\"}[1]", 98),
        ("{2{S}}[2]", 97),
        ("{S, 8'hff}[2]", -1),
        ("{S, \"Q\"}[3]", 0),
    ] {
        assert_eq!(typed_sv(&scope, text), byte, "{text}");
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    // The index and `getc` give one type and one value.
    for (index, getc) in [
        ("S[0]", "S.getc(0)"),
        ("S[1]", "S.getc(1)"),
        ("S[2]", "S.getc(2)"),
        ("S[-1]", "S.getc(-1)"),
        ("S[64'h1_0000_0001]", "S.getc(64'h1_0000_0001)"),
        ("S[64'h1_0000_0000]", "S.getc(64'h1_0000_0000)"),
        ("S[64'h1_ffff_ffff]", "S.getc(64'h1_ffff_ffff)"),
        (
            "S[64'hxxxx_xxxx_0000_0001]",
            "S.getc(64'hxxxx_xxxx_0000_0001)",
        ),
        ("S['1]", "S.getc('1)"),
        ("S[('1)]", "S.getc(('1))"),
        ("S[+'1]", "S.getc(+'1)"),
        ("S[-'1]", "S.getc(-'1)"),
        ("S[~'1]", "S.getc(~'1)"),
        ("H[2]", "H.getc(2)"),
    ] {
        assert_eq!(typed_sv(&scope, index), typed_sv(&scope, getc), "{index}");
        assert_eq!(eval_sv(&scope, index), eval_sv(&scope, getc), "{index}");
    }
    // A constant function reads the index of a local, of an argument, of a
    // local that a loop indexes, and keeps the byte's sign in an `int`.
    for (text, expected) in [
        ("si_local()", 101),
        ("si_argument(S, 1)", 98),
        ("si_argument(S, 5)", 0),
        ("si_argument(E, 0)", 0),
        ("si_wide(H, 2)", -1),
        ("si_wide(S, 1)", 98),
        ("si_loop()", 1234),
    ] {
        assert_eq!(typed_sv(&scope, text), DataType::int(), "{text}");
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    // A wider type takes the byte extended with its sign bit (§6.11.2).
    for text in ["H[2]", "H.getc(2)"] {
        assert_eq!(eval_sv(&scope, &format!("{text} < 0")), bit_value(true));
        assert_eq!(
            hex(&eval_in_sv(&scope, text, "logic [11:0] w")),
            "12'hfff",
            "{text}"
        );
        assert_eq!(
            eval_in_sv(&scope, text, "int unsigned u").to_u128(),
            Some(0xffff_ffff),
            "{text}"
        );
    }
    assert_eq!(eval_sv(&scope, "int'(S[1])").to_i128(), Some(98));
    assert_eq!(
        typed_sv(&scope, "S[1] + S[0]"),
        vector(ElementType::Bit, Sign::Signed, &[Range::new(7, 0)])
    );
    assert_eq!(hex(&eval_sv(&scope, "S[1] + S[0]")), "8'hc3");
    // A select of the byte reads its bits, as of any integral value.
    assert_eq!(typed_sv(&scope, "S[1][6]"), DataType::bit());
    assert_eq!(eval_sv(&scope, "S[1][6]").to_i128(), Some(1));
    assert_eq!(eval_sv(&scope, "S[1][0]").to_i128(), Some(0));
    // A type reference reads the type alone.
    let references = scope_of_sv("string v; int n; var type(v[n]) t;");
    assert_eq!(*references.get("t").unwrap().ty().unwrap(), byte);

    // A range or a part select names no bit of a string, and an index shall
    // be an integer.
    for select in ["[1:0]", "[0+:1]", "[1-:1]"] {
        one_error_at(
            &format!("localparam string S = \"ab\"; localparam V = S{select};"),
            select,
            "`string` has no bits to select",
        );
    }
    one_error_at(
        "localparam string S = \"ab\"; localparam V = S[1.5];",
        "1.5",
        "not an integer",
    );
    // A type name is not a value: it is diagnosed at the index, as
    // `S.getc(Idx)` is, in a declaration and in the typing API alike.
    for text in ["S[Idx]", "S.getc(Idx)"] {
        one_error_at(
            &format!(
                "localparam string S = \"ab\"; typedef int Idx; localparam byte Result = {text};"
            ),
            "Idx",
            "is a type, not a value",
        );
    }
    {
        let types = scope_of_sv("localparam string S = \"ab\"; typedef int Idx;");
        let mut diagnostics = Diagnostics::new();
        typed_sv_diags(&types, "S[Idx]", &mut diagnostics);
        assert!(!diagnostics.errors().is_empty(), "S[Idx] has no diagnostic");
    }
    // Redundant parentheses keep the width of an unbased index at any depth
    // the evaluator reads: `'1` is -1 as an `int`, so every spelling reads 0.
    for pairs in [1usize, 63, 64, 65, 80] {
        let index = format!("{}'1{}", "(".repeat(pairs), ")".repeat(pairs));
        assert_eq!(
            eval_sv(&scope, &format!("S[{index}]")).to_i128(),
            Some(0),
            "{pairs} pairs"
        );
        assert_eq!(
            eval_sv(&scope, &format!("S[{index}]")),
            eval_sv(&scope, &format!("S.getc({index})")),
            "{pairs} pairs"
        );
    }
}

#[test]
fn indexed_string_writes_in_constant_functions() {
    let scope = scope_of_sv(
        r#"typedef struct { string text; int tag; } row_t;
           function automatic int edit(input string s, input logic [63:0] i, input integer c,
                                       input string expected);
             s[i] = c; return s == expected;
           endfunction
           function automatic int bump(input string s);
             s[0]++; s[1] -= 2; s[2]--; return s == "b`b";
           endfunction
           function automatic int nested(input int row, input string expected);
             row_t rows[2];
             rows[0].text = "abc"; rows[1].text = "def"; rows[1].tag = 17;
             rows[row].text[1] = "X";
             return rows[1].tag == 17 && rows[0].text == "abc" && rows[1].text == expected;
           endfunction
           function automatic int packed_bits();
             string s = "ABC"; s[0][0] = 0; s[1][3:0] += 3; s[2][0]++; return s == "@EB";
           endfunction
           function automatic int signed_byte();
             string s = 8'h82; s[0] >>>= 1; return s[0];
           endfunction"#,
    );
    for (call, expected) in [
        (r#"edit("abc", 1, 'h158, "aXc")"#, 1),
        (r#"edit("abc", 0, 8'b01xz0001, "Abc")"#, 1),
        (r#"edit("abc", 64'hxxxx_xxxx_0000_0002, "X", "abX")"#, 1),
        (r#"edit("abc", 1'bx, "X", "abc")"#, 1),
        (r#"edit("abc", -1, "X", "abc")"#, 1),
        (r#"edit("abc", 3, "X", "abc")"#, 1),
        (r#"edit("abc", 2, 256, "abc")"#, 1),
        (r#"edit("", 0, "X", "")"#, 1),
        (r#"bump("abc")"#, 1),
        ("packed_bits()", 1),
        ("signed_byte()", -63),
        (r#"nested(1, "dXf")"#, 1),
        (r#"nested(3, "def")"#, 1),
    ] {
        let mut diagnostics = Diagnostics::new();
        let value = eval_sv_diags(&scope, call, &mut diagnostics);
        assert!(diagnostics.is_empty(), "{call}: {:?}", diagnostics.all());
        assert_eq!(value.and_then(|v| v.to_i128()), Some(expected), "{call}");
    }
    one_error_at(
        r#"function automatic int f(); string s = "ab"; s[1:0] = 1; return 0; endfunction
           localparam R = f();"#,
        "[1:0]",
        "`string` has no bits to select",
    );
    one_error_at(
        r#"function automatic int f(); string s = "ab"; s[9] = s; return 0; endfunction
           localparam R = f();"#,
        "s",
        "string",
    );
}

/// A concatenation with an operand of the string type is a string (IEEE
/// 1800-2017 §6.16, §11.4.12): each operand is converted to a string as an
/// assignment converts it, a string as it stands and an integral value as
/// its bytes without the zero bytes, and the characters are joined
/// in order; a replication repeats them. The result has the type `string`:
/// it initializes a string and compares as a string, and reaches an
/// integral target only by an explicit conversion. A string literal alone
/// is still the unsigned constant it stands for (IEEE 1364-2005 §2.6.1).
#[test]
fn a_string_operand_makes_a_concatenation_a_string() {
    let scope = scope_of_sv(
        "localparam string S = \"ab\"; localparam string E = \"\"; \
         localparam string T = {S}; localparam string U = {S, \"c\"}; localparam V = {S, \"c\"}; \
         localparam string W = {\"A\", S}; localparam string X = {S, 8'h41}; \
         localparam string N = {S, 32'h41}; localparam string Y = {S, E}; \
         localparam string Z = {E, \"x\"}; localparam string Q = {E}; \
         localparam string O = {8'h00, S, 8'h00}; localparam string K = {S, 8'h00}; \
         localparam string Inner0 = {16'h6100, S}; localparam string Tail0 = 16'h6100; \
         localparam byte B = \"!\"; localparam string P = {S, B}; \
         localparam string Rep = {2{S}}; localparam string Triple = {2{S, \"c\"}}; \
         localparam string Twice = {S, S}; localparam string Upper = {S.toupper(), \"x\"}; \
         localparam string Mixed = {\"ab\", 8'h41, S};",
    );
    for text in [
        "{S}",
        "{S, \"c\"}",
        "{\"A\", S}",
        "{S, 8'h41}",
        "{E}",
        "{2{S}}",
        "{2{S, \"c\"}}",
    ] {
        assert_eq!(typed_sv(&scope, text), DataType::String, "{text}");
    }
    for (name, text) in [
        ("T", "ab"),
        ("U", "abc"),
        ("V", "abc"),
        ("W", "Aab"),
        ("X", "abA"),
        ("N", "abA"),
        ("Y", "ab"),
        ("Z", "x"),
        ("Q", ""),
        ("O", "ab"),
        ("K", "ab"),
        ("Inner0", "aab"),
        ("Tail0", "a"),
        ("P", "ab!"),
        ("Rep", "abab"),
        ("Triple", "abcabc"),
        ("Twice", "abab"),
        ("Upper", "ABx"),
        ("Mixed", "abAab"),
    ] {
        assert_eq!(eval_sv(&scope, name).as_str(), Some(text), "{name}");
    }
    // A parameter with no written type takes the string of its expression.
    assert_eq!(scope.get("V").unwrap().ty(), Some(&DataType::String));
    assert_eq!(eval_sv(&scope, "Q.len()").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "Q == E").to_i128(), Some(1));
    assert_eq!(eval_sv(&scope, "Z.getc(0)").to_i128(), Some(120));
    assert_eq!(eval_sv(&scope, "U.getc(1)").to_i128(), Some(98));
    assert_eq!(eval_sv(&scope, "{S, \"c\"} == \"abc\""), bit_value(true));
    assert_eq!(
        eval_sv(&scope, "{S, \"c\"} == {\"a\", \"bc\"}"),
        bit_value(true)
    );
    assert_eq!(eval_sv(&scope, "U == {S, \"c\"}"), bit_value(true));
    assert_eq!(eval_sv(&scope, "{S, \"c\"} == S"), bit_value(false));
    assert_eq!(eval_sv(&scope, "{S, E} == \"ab\""), bit_value(true));
    assert_eq!(eval_sv(&scope, "{E, \"x\"} != \"x\""), bit_value(false));
    assert_eq!(
        eval_sv(&scope, "int'({S, \"c\"})"),
        Value::int(0x616263, 32, Sign::Signed)
    );
    assert_eq!(
        eval_sv(&scope, "shortint'({\"\", S})"),
        Value::int(0x6162, 16, Sign::Signed)
    );
    assert_eq!(
        eval_in_sv(&scope, "{S, \"c\"}", "string s").as_str(),
        Some("abc")
    );
    assert_eq!(
        eval_in_sv(&scope, "int'({S, \"c\"})", "logic [23:0] v").to_i128(),
        Some(0x616263)
    );
    // The operand of a size cast shall be an integral expression (IEEE
    // 1800-2017 §6.24.1): a string is none, as Icarus Verilog 13.0 refuses
    // `24'({S, "c"})`, and a cast to an integer type converts it.
    one_error_at(
        "localparam string S = \"ab\"; localparam V = 24'({S, \"c\"});",
        "({S, \"c\"})",
        "the operand of a size cast shall be an integral value, and this is a string",
    );
    // A string literal alone stands for its bytes, and an integral value
    // without a string operand is joined as bits.
    assert_eq!(
        typed_sv(&scope, "{\"ab\", 8'h41}"),
        DataType::vector(24, Sign::Unsigned)
    );
    assert_eq!(hex(&eval_sv(&scope, "{\"\", \"a\", 8'h41}")), "24'h006141");
    // The type is read from a variable that has no value.
    let runtime = scope_of_sv("string s; byte b;");
    assert_eq!(typed_sv(&runtime, "{s, \"c\"}"), DataType::String);
    assert_eq!(typed_sv(&runtime, "{b, s}"), DataType::String);
    assert_eq!(typed_sv(&runtime, "{2{s}}"), DataType::String);
    assert_eq!(
        typed_sv(&runtime, "{b, \"c\"}"),
        DataType::vector(16, Sign::Unsigned)
    );

    // An integral target takes it only by an explicit conversion, as it
    // takes a string (§6.16, §10.8), a string target takes it, and a
    // select after it names no bit, since a string has none to select.
    one_error_at(
        "localparam string S = \"ab\"; localparam [23:0] V = {S, \"c\"};",
        "{S, \"c\"}",
        "`{S, \"c\"}` is a value of type `string`, and the target has type `logic [23:0]`",
    );
    one_error_at(
        "localparam string S = \"ab\"; localparam int N = {S, \"c\"};",
        "{S, \"c\"}",
        "is a value of type `string`, and the target has type `int`",
    );
    one_error_at(
        "localparam string S = \"ab\"; localparam V = {S, \"c\"}[23:16];",
        "[23:16]",
        "`string` has no bits to select",
    );
    // A real operand is an error of the design at the operand, and an
    // unsized number is one where it stands.
    one_error_at(
        "localparam string S = \"ab\"; localparam real R = 1.5; localparam X = {S, R};",
        "R",
        "an operand of a concatenation shall be integral, and this is a real",
    );
    one_error_at(
        "localparam real R = 1.5; localparam string S = \"ab\"; localparam X = {R, S};",
        "R",
        "an operand of a concatenation shall be integral, and this is a real",
    );
    one_error_at(
        "localparam string S = \"ab\"; localparam X = {S, 5};",
        "5",
        "an operand of a concatenation shall be sized",
    );
}

/// A string a concatenation builds is bounded as a value is: no more than
/// 1,048,576 bits of characters, the widest a value may be, and a
/// replication of one as well.
#[test]
fn a_string_concatenation_is_bounded_as_a_value_is() {
    // 65536 bytes fit twice over; a byte more does not.
    let scope = scope_of_sv(
        "localparam string A = {65536{\"a\"}}; localparam string B = {65536{\"b\"}}; \
         localparam string Both = {A, B}; localparam string Twice = {131072{\"d\"}}; \
         localparam string E = \"e\";",
    );
    let mut diagnostics = Diagnostics::new();
    let length = |text: &str, diagnostics: &mut Diagnostics| {
        eval_sv_diags(&scope, text, diagnostics).and_then(|value| value.to_i128())
    };
    assert_eq!(length("Both.len()", &mut diagnostics), Some(131072));
    assert_eq!(length("Twice.len()", &mut diagnostics), Some(131072));
    assert!(diagnostics.all().is_empty(), "{:?}", diagnostics.all());
    for text in [
        "{Both, 8'h00}",
        "{8'h00, Both}",
        "{1048576'd0, 8'h00, Both}",
    ] {
        assert_eq!(eval_sv(&scope, text), eval_sv(&scope, "Both"), "{text}");
    }
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "{1048576'd0, 8'h00}", &mut diagnostics).is_none());
    assert_eq!(diagnostics.messages(), ["the concatenation is too wide"]);
    for (text, what, bits) in [
        ("{Both, 8'h41}", "the concatenation", 8 * 131073),
        ("{8'h41, Both}", "the concatenation", 8 * 131073),
        ("{A, B, \"c\"}", "the concatenation", 8 * 131073),
        ("{131073{E}}", "the replication", 8 * 131073),
        ("{131073{A}}", "the replication", 8_u128 * 131073 * 65536),
        ("{Both, Both}", "the concatenation", 8_u128 * 131072 * 2),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, text, &mut diagnostics).is_none(),
            "{text} is too long to read"
        );
        let [error] = diagnostics.errors() else {
            panic!("{text}: {:?}", diagnostics.all())
        };
        assert_eq!(
            error.message,
            format!("{what} would be {bits} bits wide: the widest a value may be is 1048576"),
            "{text}"
        );
    }
}

/// A concatenation with an operand of the string type in a constant
/// function joins the string of a local, of an argument and of an element
/// or a member of one, as it does a constant's (IEEE 1800-2017 §6.16,
/// §11.4.12, §13.4), and a string grows by it in a loop. An integral
/// target takes it only by an explicit conversion, as it takes a string.
#[test]
fn a_string_concatenation_in_a_constant_function() {
    let scope = scope_of_sv(
        "localparam string S = \"ab\"; localparam string E = \"\"; \
         typedef struct { string name; int n; } item_t; \
         function automatic int sc_local(); string s = \"ab\"; string t; t = {s, \"c\"}; \
         return t.len() * 100 + t.getc(0); endfunction \
         function automatic int sc_arg(input string a); return {a, \"c\"} == \"abc\"; endfunction \
         function automatic int sc_two(input string a, input string b); string t; t = {a, \"-\", b}; \
         return t.len() * 1000 + t.getc(0); endfunction \
         function automatic int sc_grow(input string a); string s; s = a; s = {s, s}; s = {s, s}; \
         return s.len(); endfunction \
         function automatic int sc_loop(input int n); string s; int i; \
         for (i = 0; i < n; i++) s = {s, \"ab\"}; return s.len(); endfunction \
         function automatic int sc_replicated(input string a); string t; t = {3{a}}; return t.len(); endfunction \
         function automatic int sc_empty(input string a); string t; t = {a, \"\"}; return t.len(); endfunction \
         function automatic int sc_byte(input string a); byte c = \"C\"; string t; t = {a, c, \"d\"}; \
         return t.len() * 100 + t.getc(1); endfunction \
         function automatic int sc_select(); string t = \"xy\"; string u; u = {t, \"z\"}; return u.getc(2); endfunction \
         function automatic int sc_member(); string t; item_t it; it.name = \"ab\"; t = {it.name, \"c\"}; \
         return t.len(); endfunction \
         function automatic int sc_element(); string names[2]; string t; names[1] = \"ab\"; t = {names[1], \"c\"}; \
         return t.len(); endfunction \
         function automatic int sc_compare(input string a); string t; t = {a, \"c\"}; \
         return (t == \"abc\") * 10 + (t == a); endfunction \
         function automatic int sc_cast(input string a); return shortint'({a, \"c\"}); endfunction \
         function automatic int sc_named_cast(input string a); return int'({a, \"c\"}); endfunction \
         function automatic int sc_literal(input string a); string t; t = {\"x\", a}; return t.getc(0); endfunction \
         function automatic int sc_whole(input string a); string t; t = {a, \"cd\"}; t = {t}; \
         return t.len() * 10 + (t == \"abcd\"); endfunction",
    );
    for (call, expected) in [
        ("sc_local()", 397),
        ("sc_arg(S)", 1),
        ("sc_arg(E)", 0),
        ("sc_two(S, E)", 3000 + 97),
        ("sc_two(E, S)", 3045),
        ("sc_grow(\"ab\")", 8),
        ("sc_grow(E)", 0),
        ("sc_loop(5)", 10),
        ("sc_loop(0)", 0),
        ("sc_replicated(S)", 6),
        ("sc_replicated(E)", 0),
        ("sc_empty(E)", 0),
        ("sc_byte(S)", 498),
        ("sc_select()", 122),
        ("sc_member()", 3),
        ("sc_element()", 3),
        ("sc_compare(S)", 10),
        ("sc_cast(S)", 0x6263),
        ("sc_named_cast(S)", 6382179),
        ("sc_literal(S)", 120),
        ("sc_whole(S)", 41),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
        assert_eq!(typed_sv(&scope, call), DataType::int(), "{call}");
    }
    one_error_at(
        "function automatic int sc_int(); string s = \"ab\"; int n; n = {s, \"c\"}; return n; endfunction \
         localparam P = sc_int();",
        "{s, \"c\"}",
        "is a value of type `string`",
    );
    // A string that grows past the bound is an error where it grows.
    let long = scope_of_sv(
        "localparam string A = {65536{\"a\"}}; \
         function automatic int sc_too_long(); string s = A; s = {s, s}; s = {s, \"x\"}; return s.len(); endfunction",
    );
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&long, "sc_too_long()", &mut diagnostics).is_none());
    assert_eq!(
        diagnostics.errors()[0].message,
        "the concatenation would be 1048584 bits wide: the widest a value may be is 1048576"
    );
}

// ---- constant functions in IEEE 1800 (§13.4) ---------------------------------------

/// A constant function of IEEE 1800 takes its ports in its header, with
/// default values, declares variables with initial values, uses `for` with
/// a declaration, `++`, `+=` and `return`.
#[test]
fn constant_functions_of_ieee_1800() {
    let scope = scope_of_sv(
        "function automatic int f(input int a, b = 5, input logic [7:0] o = 8'h00); \
         int i = 0; \
         for (int j = 0; j < 3; j++) i += j; \
         i++; \
         o = 8'hFF; \
         return a + b + i; \
         endfunction \
         function int with_output(output int value = 0); return value; endfunction \
         function real average(input real a, b); return (a + b) / 2; endfunction \
         function void nothing(); endfunction \
         function integer sum(input integer n); integer k, s = 0; \
         begin for (k = 1; k <= n; k = k + 1) s = s + k; sum = s; end endfunction",
    );
    assert_eq!(typed_sv(&scope, "f(1)"), DataType::int());
    assert_eq!(eval_sv(&scope, "f(1)").to_i128(), Some(10));
    assert_eq!(eval_sv(&scope, "f(1, 2)").to_i128(), Some(7));
    assert_eq!(eval_sv(&scope, "f(1, 2, 8'h12)").to_i128(), Some(7));
    assert_eq!(typed_sv(&scope, "average(1.0, 2.0)"), DataType::real());
    assert_eq!(eval_sv(&scope, "average(1.0, 2.0)"), real_value(1.5));
    assert_eq!(eval_sv(&scope, "sum(4)").to_i128(), Some(10));
    assert_eq!(typed_sv(&scope, "nothing()"), DataType::Void);
    assert_eq!(typed_sv(&scope, "with_output()"), DataType::int());
    for (call, expected) in [
        ("with_output()", "requires input ports"),
        ("f()", "takes 1 to 3 arguments, not 0"),
        ("f(1, 2, 3, 4)", "at most 3 arguments"),
    ] {
        let node = expr_sv(call);
        let mut diagnostics = Diagnostics::new();
        let value = common::with_scope(&scope, &mut diagnostics, |evaluator| {
            evaluator.evaluate(&node, None)
        });
        assert_eq!(value, None, "{call}");
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains(expected)),
            "{call}: {:?}",
            diagnostics.messages()
        );
    }
}

// ---- what iapyx does not read yet --------------------------------------------------

/// A construct iapyx does not read yet is reported as unsupported, with the
/// range of the construct, and is listed apart from the errors of the
/// language.
#[test]
fn unsupported_constructs_report_a_diagnostic_with_their_location() {
    let cases: [(&str, &str); 5] = [
        ("'{1, 2}", "an assignment pattern"),
        ("new (3)", "`new`"),
        ("tagged a 1", "a tagged union expression"),
        ("a matches 1", "a `matches` expression"),
        ("a++", "an increment or a decrement in an expression"),
    ];
    for (text, expected) in cases {
        let scope = scope_of_sv("localparam [7:0] a = 1;");
        let mut diagnostics = Diagnostics::new();
        let node = expr_sv(text);
        let _ = common::with_scope(&scope, &mut diagnostics, |evaluator| {
            evaluator.type_of(&node)
        });
        let unsupported = diagnostics.unsupported_constructs();
        assert_eq!(unsupported.len(), 1, "{text}: {:?}", diagnostics.messages());
        assert!(
            unsupported[0].message.contains(expected),
            "{text}: {}",
            unsupported[0].message
        );
        let range = unsupported[0].range;
        assert!(!range.is_empty(), "{text}: an empty range");
        assert!(
            node.text_range().start <= range.start && range.end <= node.text_range().end,
            "{text}: the range is outside the expression"
        );
        assert!(
            diagnostics.errors().is_empty(),
            "{text}: an unsupported construct is not an error of the language"
        );
    }
}

/// A class type, a virtual class and a tagged union are not read yet either,
/// and are reported where they are written, by line and column.
#[test]
fn unsupported_types_report_a_diagnostic_with_their_location() {
    use iapyx_syntax::ast::AstNode;
    use iapyx_syntax::{Language, SyntaxKind};
    let source = "module m;\nclass C; int x; endclass\nC obj;\nvirtual C v;\ntypedef struct tagged { int a; } tg;\nendmodule\n";
    let parse = Language::SystemVerilog.parse(source);
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in iapyx_syntax::ast::ModuleDecl::cast(
        parse.syntax().child_node(SyntaxKind::MODULE_DECL).unwrap(),
    )
    .unwrap()
    .items()
    {
        scope.add_item(&item, &mut diagnostics);
    }
    let unsupported = diagnostics.unsupported_constructs();
    assert_eq!(unsupported.len(), 3, "{:?}", diagnostics.messages());
    let lines: Vec<(u32, &str)> = unsupported
        .iter()
        .map(|diagnostic| {
            (
                parse
                    .line_index()
                    .span(parse.source(), diagnostic.range.start)
                    .line,
                diagnostic.message.as_str(),
            )
        })
        .collect();
    assert_eq!(lines[0], (2, "a class declaration is not supported yet"));
    assert_eq!(lines[1], (4, "a class type is not supported yet"));
    assert!(lines[2].1.starts_with("a tagged union"), "{lines:?}");
    assert_eq!(lines[2].0, 5);
    assert_eq!(
        parse
            .line_index()
            .span(parse.source(), unsupported[0].range.start)
            .column,
        1
    );
    assert!(diagnostics.errors().is_empty());
    let rendered = diagnostics.render("m.sv", parse.source(), parse.line_index());
    assert!(
        rendered.starts_with("m.sv:2:1: error: a class declaration is not supported yet"),
        "{rendered}"
    );
}

/// The methods of a value of another type than a string, an enum, a
/// dynamic array or a queue are not read, and are reported as unsupported
/// where they are called. The diagnostic names the call, not the whole
/// expression. `size` of a fixed-size array is an error, as
/// `dynamic_arrays_and_queues_have_values` shows.
#[test]
fn methods_of_values_are_not_read_yet() {
    let scope = scope_of_sv(
        "typedef enum { e0, e1 } state_t; localparam string S = \"hi\"; localparam state_t E = e1; localparam real R = 1.5; localparam int A[2] = '{1, 2};",
    );
    for text in ["R.num", "R.size()"] {
        let node = expr_sv(text);
        let mut diagnostics = Diagnostics::new();
        let _ = common::with_scope(&scope, &mut diagnostics, |evaluator| {
            evaluator.type_of(&node)
        });
        let unsupported = diagnostics.unsupported_constructs();
        assert_eq!(unsupported.len(), 1, "{text}: {:?}", diagnostics.messages());
        assert!(
            unsupported[0]
                .message
                .starts_with("a method of a value of type")
                || unsupported[0].message.starts_with("a method call on"),
            "{text}: {}",
            unsupported[0].message
        );
        assert!(
            diagnostics.errors().is_empty(),
            "{text}: {:?}",
            diagnostics.messages()
        );
    }
    let node = expr_sv("1 + R.size()");
    let mut diagnostics = Diagnostics::new();
    let _ = common::with_scope(&scope, &mut diagnostics, |evaluator| {
        evaluator.type_of(&node)
    });
    let range = diagnostics.unsupported_constructs()[0].range;
    let offset = range.start.as_usize() - node.text_range().start.as_usize();
    assert_eq!(&node.text()[offset..offset + range.len()], "R.size()");
}

// ---- regressions from review of the typing increment ------------------------------

/// A type is read from an expression that is not constant: a select by a
/// variable, a concatenation, a cast, `$clog2` and the initial value of a net
/// all have types without values.
#[test]
fn runtime_expressions_have_types_without_values() {
    let scope = scope_of_sv("logic [7:0] v; int idx; wire a; wire b = a;");
    assert_eq!(typed_sv(&scope, "v[idx]"), DataType::logic());
    assert_eq!(
        typed_sv(&scope, "{v, v}"),
        DataType::vector(16, Sign::Unsigned)
    );
    assert_eq!(typed_sv(&scope, "int'(v)"), DataType::int());
    assert_eq!(typed_sv(&scope, "$clog2(v)"), DataType::int());
    assert_eq!(typed_sv(&scope, "$countones(v)"), DataType::int());
    assert_eq!(
        typed_sv(&scope, "v[idx +: 4]"),
        DataType::vector(4, Sign::Unsigned)
    );
    assert_eq!(
        typed_sv(&scope, "{2{v}}"),
        DataType::vector(16, Sign::Unsigned)
    );
    assert_eq!(typed_sv(&scope, "v inside {1, 2}"), DataType::logic());
    assert_eq!(
        typed_sv(&scope, "{<<4{v}}"),
        DataType::vector(8, Sign::Unsigned)
    );
}

/// A select counts from the declared bounds, in their direction, and keeps
/// the packed dimensions after the first (IEEE 1800-2017 §7.4.3, §11.5.1).
#[test]
fn selects_follow_the_declared_dimensions() {
    let scope = scope_of_sv(
        "localparam logic [15:8] A = 8'h80; localparam logic [0:7] B = 8'h80; \
         localparam logic [1:0][3:0] M = 8'hA5; localparam logic [3:0] Z = 4'bz001;",
    );
    assert_eq!(eval_sv(&scope, "A[15]").to_string(), "1'b1");
    assert_eq!(eval_sv(&scope, "B[0:3]").to_string(), "4'b1000");
    assert_eq!(eval_sv(&scope, "$bits(M[1])").to_i128(), Some(4));
    assert_eq!(eval_sv(&scope, "M[1]").to_string(), "4'b1010");
    assert_eq!(eval_sv(&scope, "M[0]").to_string(), "4'b0101");
    assert_eq!(eval_sv(&scope, "Z[3]").to_string(), "1'bz");
}

/// The system functions look at every bit of a vector.
#[test]
fn system_functions_read_the_whole_vector() {
    let scope = scope_of_sv("");
    assert_eq!(
        eval_sv(&scope, "$clog2(256'h1 << 200)").to_i128(),
        Some(200)
    );
    assert_eq!(
        eval_sv(&scope, "$clog2(256'h1 << 200 | 256'h1)").to_i128(),
        Some(201)
    );
    assert_eq!(eval_sv(&scope, "$countones(4'b1x01)").to_i128(), Some(2));
}

/// `$clog2` of a real gives an `int`: the real is rounded to the nearest
/// integer, away from zero at a half (IEEE 1364-2005 §4.8.2), and the bits
/// of that integer are counted at any magnitude (§17.11). The values are
/// what Icarus Verilog 13.0 prints, measured with `tools/oracle` on
/// 2026-12-18; Verilator 5.054 prints the same for a nonnegative operand
/// below 2^32 and `0` for each of the larger ones here, which
/// `docs/typing-coverage.md` records. A NaN or an infinity names no
/// integer: every bit of the result is `x`. A negative real gives 0, a
/// value the standard does not set and neither reference prints. A
/// real variable has the type and no value, an integral operand is still
/// read by its bits, and an operand of another type or a wrong number of
/// arguments is still reported.
#[test]
fn clog2_reads_a_real_operand() {
    let scope = scope_of_sv("localparam real R = 1e40; real v; realtime t; shortreal s;");
    for call in ["$clog2(R)", "$clog2(v)", "$clog2(t)", "$clog2(s)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, call, &mut diagnostics),
            DataType::int(),
            "{call}: {:?}",
            diagnostics.messages()
        );
        assert!(
            diagnostics.messages().is_empty(),
            "{call}: {:?}",
            diagnostics.messages()
        );
    }
    let mut diagnostics = Diagnostics::new();
    assert_eq!(eval_sv_diags(&scope, "$clog2(v)", &mut diagnostics), None);
    let messages = diagnostics.messages();
    let [message] = messages.as_slice() else {
        panic!("{:?}", diagnostics.all())
    };
    assert!(message.starts_with("`v` is a variable"), "{message}");
    for (call, expected) in [
        ("$clog2(R)", 133),
        ("$clog2(1e40)", 133),
        ("$clog2(2.0**127)", 127),
        ("$clog2(2.0**65)", 65),
        ("$clog2(1e308)", 1024),
        ("$clog2(2.5)", 2),
        ("$clog2(1.5)", 1),
        ("$clog2(0.5)", 0),
        ("$clog2(3.5)", 2),
        ("$clog2(9.0)", 4),
        ("$clog2(0.0)", 0),
    ] {
        let mut diagnostics = Diagnostics::new();
        let value = eval_sv_diags(&scope, call, &mut diagnostics);
        assert!(
            diagnostics.messages().is_empty(),
            "{call}: {:?}",
            diagnostics.messages()
        );
        assert_eq!(
            value.and_then(|value| value.to_i128()),
            Some(expected),
            "{call}"
        );
    }
    for call in ["$clog2(-0.5)", "$clog2(-2.5)", "$clog2(-1e40)"] {
        let mut diagnostics = Diagnostics::new();
        let value = eval_sv_diags(&scope, call, &mut diagnostics);
        assert!(
            diagnostics.messages().is_empty(),
            "{call}: {:?}",
            diagnostics.messages()
        );
        assert_eq!(value.and_then(|value| value.to_i128()), Some(0), "{call}");
    }
    let unknown = Value::unknown(32, Sign::Signed);
    for call in ["$clog2(1.0/0.0)", "$clog2(-1.0/0.0)", "$clog2(0.0/0.0)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, call, &mut diagnostics),
            DataType::int(),
            "{call}: {:?}",
            diagnostics.messages()
        );
        let mut diagnostics = Diagnostics::new();
        let value = eval_sv_diags(&scope, call, &mut diagnostics);
        assert!(
            diagnostics.messages().is_empty(),
            "{call}: {:?}",
            diagnostics.messages()
        );
        assert_eq!(value, Some(unknown.clone()), "{call}");
    }
    let scope = scope_of_sv(
        "localparam logic [3:0] u = 4'b1x01; localparam int A[2] = '{1, 2}; string s; chandle h;",
    );
    assert_eq!(eval_sv(&scope, "$clog2(33)").to_i128(), Some(6));
    assert_eq!(eval_sv(&scope, "$clog2(u)"), unknown);
    for (call, reason) in [
        ("$clog2(A)", "`$clog2` needs an integral argument"),
        ("$clog2(s)", "`$clog2` needs an integral argument"),
        ("$clog2(h)", "`$clog2` needs an integral argument"),
        ("$clog2(1, 2)", "`$clog2` takes one argument"),
        ("$clog2()", "`$clog2` takes one argument"),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, call, &mut diagnostics),
            DataType::Error,
            "{call}"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains(reason)),
            "{call}: {:?}",
            diagnostics.messages()
        );
    }
}

/// An `x` or a `z` bit of an integral argument reads 0 where a mathematical
/// function or a conversion makes the value a real (IEEE 1364-2005 §4.8.2,
/// §17.11, §17.4; IEEE 1800-2017 §20.8, §20.4): the standard rounds the
/// integral value to a real and names no value for an unknown bit. Icarus
/// Verilog 13.0 and Verilator 5.054 print `$ln(8'hx1)` as 0, `$ln(X)` for
/// `localparam X = 4'bx010` as 0.693147, `$itor(8'hx1)` as 1 and `$itor(X)`
/// as 2; Verilator 5.054 prints the bits of 2.0 for `$realtobits(X)`, where
/// Icarus Verilog 13.0 refuses to evaluate it. The same conversion is read
/// by a real operator and by a cast to `real` (IEEE 1800-2017 §6.24.1),
/// which print 1.5 for `8'hx1 + 0.5` and 2 for `real'(X)`. Measured with
/// `tools/oracle` on 2026-12-19; `docs/elaboration-coverage.md` records the
/// one disagreement.
#[test]
fn mathematical_functions_and_conversions_read_an_unknown_bit_as_zero() {
    let scope = scope_of_sv("localparam X = 4'bx010;");
    for (call, expected) in [
        ("$ln(8'hx1)", 0.0),
        ("$ln(X)", 2f64.ln()),
        ("$itor(8'hx1)", 1.0),
        ("$itor(X)", 2.0),
        ("$pow(X, 3)", 8.0),
        ("8'hx1 + 0.5", 1.5),
        ("real'(X)", 2.0),
    ] {
        let mut diagnostics = Diagnostics::new();
        let value = eval_sv_diags(&scope, call, &mut diagnostics);
        assert!(
            diagnostics.messages().is_empty(),
            "{call}: {:?}",
            diagnostics.messages()
        );
        assert_eq!(value, Some(Value::Real(expected)), "{call}");
    }
    let mut diagnostics = Diagnostics::new();
    let value = eval_sv_diags(&scope, "$realtobits(X)", &mut diagnostics);
    assert!(
        diagnostics.messages().is_empty(),
        "{:?}",
        diagnostics.messages()
    );
    assert_eq!(
        value,
        Some(Value::int(2.0f64.to_bits() as i128, 64, Sign::Unsigned))
    );
}

/// A string parameter is no number (IEEE 1800-2017 §20.4, §20.8 take a
/// numeric argument, and §6.16 a string is not an integral value): each
/// mathematical function and each conversion reports the argument and gives
/// no value. Verilator 5.054 refuses each with an internal error; Icarus
/// Verilog 13.0 reads the bytes of the string for `$ln`, `$itor` and
/// `$rtoi` and refuses the two conversions of the bits, which
/// `docs/elaboration-coverage.md` records. A string literal stands for the
/// unsigned constant of its bytes (IEEE 1364-2005 §2.6.1), which both
/// references read.
#[test]
fn a_string_parameter_is_no_argument_of_a_mathematical_function_or_a_conversion() {
    let scope = scope_of_sv("localparam string S = \"abc\";");
    for (call, need) in [
        ("$ln(S)", "needs an integral or a real argument"),
        ("$itor(S)", "needs an integral argument"),
        ("$rtoi(S)", "needs an integral or a real argument"),
        ("$realtobits(S)", "needs an integral or a real argument"),
        ("$bitstoreal(S)", "needs an integral argument"),
    ] {
        let function = call.split('(').next().unwrap();
        let expected = [format!("`{function}` {need}, and this is a string")];
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, call, &mut diagnostics),
            None,
            "{call}"
        );
        assert_eq!(diagnostics.messages(), expected, "{call}");
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, call, &mut diagnostics),
            DataType::Error,
            "{call}"
        );
        assert_eq!(diagnostics.messages(), expected, "{call}");
    }
    assert_eq!(
        eval_sv(&scope, "$ln(\"abc\")"),
        Value::Real(6382179f64.ln())
    );
    assert_eq!(eval_sv(&scope, "$itor(\"abc\")"), Value::Real(6382179.0));
}

/// `$itor` takes an integer (IEEE 1364-2005 §17.4; IEEE 1800-2017 §20.4): a
/// real argument is an error at the argument, and the call gives no value
/// in a value read and in a type read alike. Icarus Verilog 13.0 rounds the
/// argument to the nearest integer, 3 for `$itor(R)` with `localparam real
/// R = 2.5`, and Verilator 5.054 stops with an internal error; the standard
/// is followed, and `docs/elaboration-coverage.md` records the
/// disagreement. `$rtoi` and `$realtobits` take the real.
#[test]
fn itor_takes_an_integer_and_reports_a_real_argument() {
    let scope = scope_of_sv("localparam real R = 2.5;");
    for call in ["$itor(R)", "$itor(2.5)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, call, &mut diagnostics),
            None,
            "{call}"
        );
        assert_eq!(
            diagnostics.messages(),
            ["`$itor` needs an integral argument, and this is a real"],
            "{call}"
        );
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, call, &mut diagnostics),
            DataType::Error,
            "{call}"
        );
        assert_eq!(
            diagnostics.messages(),
            ["`$itor` needs an integral argument, and this is a real"],
            "{call}"
        );
    }
    assert_eq!(eval_sv(&scope, "$rtoi(R)").to_i128(), Some(2));
    assert_eq!(
        eval_sv(&scope, "$realtobits(R)").to_u128(),
        Some(2.5f64.to_bits() as u128)
    );
    assert_eq!(eval_sv(&scope, "$itor(3)"), Value::Real(3.0));
}

/// A type parameter is a type, not a value (IEEE 1800-2017 §6.20.3), and a
/// data type written as an argument is one too: each mathematical function
/// and each conversion reports the argument and gives no value, where a
/// value is asked for and where only the type is. Both references refuse
/// it, Icarus Verilog 13.0 with `Type names are not valid expressions here`
/// and Verilator 5.054 with `Data type used where a non-data type is
/// expected`.
#[test]
fn a_type_is_no_argument_of_a_mathematical_function_or_a_conversion() {
    let scope = scope_of_sv("parameter type T = logic [3:0];");
    for (call, need) in [
        ("$ln(T)", "needs an integral or a real argument"),
        ("$itor(T)", "needs an integral argument"),
        ("$rtoi(T)", "needs an integral or a real argument"),
        ("$realtobits(T)", "needs an integral or a real argument"),
        ("$bitstoreal(T)", "needs an integral argument"),
        ("$ln(int)", "needs an integral or a real argument"),
        ("$itor(int)", "needs an integral argument"),
    ] {
        let function = call.split('(').next().unwrap();
        let expected = [format!("`{function}` {need}, and this is a type")];
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, call, &mut diagnostics),
            None,
            "{call}"
        );
        assert_eq!(diagnostics.messages(), expected, "{call}");
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, call, &mut diagnostics),
            DataType::Error,
            "{call}"
        );
        assert_eq!(diagnostics.messages(), expected, "{call}");
    }
}

/// A mathematical function and a conversion take positional arguments and
/// a bare identifier (IEEE 1800-2017 Annex A.8.2): a named argument is an
/// error at the argument, an omitted argument, a trailing comma and another
/// count at the call, and the call gives no value. Icarus Verilog 13.0 and
/// Verilator 5.054 refuse each, the first with `The system function $ln has
/// no argument called x`.
#[test]
fn a_mathematical_function_and_a_conversion_refuse_a_malformed_call() {
    let scope = scope_of_sv("localparam real R = 2.5;");
    for (call, message) in [
        ("$ln(.x(1.0))", "`$ln` takes no named argument"),
        ("$itor(.x(1))", "`$itor` takes no named argument"),
        ("$rtoi(.r(R))", "`$rtoi` takes no named argument"),
        ("$ln(1,)", "`$ln` takes one argument"),
        ("$ln(,)", "`$ln` takes one argument"),
        ("$ln()", "`$ln` takes one argument"),
        ("$ln(1, 2)", "`$ln` takes one argument"),
        ("$pow(2)", "`$pow` takes two arguments"),
        ("$pow(2, 3, 4)", "`$pow` takes two arguments"),
        ("$pow(2,)", "`$pow` takes two arguments"),
        ("$itor(1, 2)", "`$itor` takes one argument"),
        ("$ln(1.0) with (1)", "`$ln` does not accept a `with` clause"),
        (
            "$ln.extra(1.0)",
            "`$ln` requires a bare system function identifier",
        ),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, call, &mut diagnostics),
            None,
            "{call}"
        );
        assert_eq!(diagnostics.messages(), [message], "{call}");
    }
    // The parser rejects the reserved method name after a dot (#547).
    let parsed = Language::SystemVerilog.parse("module m; localparam X = $ln.with(1.0); endmodule");
    assert!(!parsed.is_ok(), "{}", parsed.render("expr.sv"));
}

/// A constant function returns from inside a loop, runs the `else` of an
/// `if` whose condition is unknown, reads only the branch of `?:` that the
/// condition selects, and reads its free names where it was declared.
#[test]
fn constant_functions_follow_the_flow_of_control() {
    let scope = scope_of_sv(
        "parameter P = 9; \
         function automatic int early(input int n); repeat (n) return 7; return 3; endfunction \
         function automatic int choose(input logic b); int c; c = 3; \
           if (b) c = 1; else c = 2; return c; endfunction \
         function automatic int fact(input int n); return n <= 1 ? 1 : n * fact(n - 1); endfunction \
         function automatic int get_p(input int a); return P; endfunction \
         function automatic int caller(input int P); return get_p(0); endfunction",
    );
    assert_eq!(eval_sv(&scope, "early(1)").to_i128(), Some(7));
    assert_eq!(eval_sv(&scope, "early(0)").to_i128(), Some(3));
    assert_eq!(eval_sv(&scope, "choose(1'bx)").to_i128(), Some(2));
    assert_eq!(eval_sv(&scope, "choose(1'b1)").to_i128(), Some(1));
    assert_eq!(eval_sv(&scope, "fact(3)").to_i128(), Some(6));
    assert_eq!(eval_sv(&scope, "caller(3)").to_i128(), Some(9));
}

#[test]
fn earlier_declarators_are_visible_in_the_same_declaration() {
    let scope = scope_of_sv(
        "localparam int A = 3, B = A + 1; specparam S = 3, T = S + 1; \
         wire a = 1, b = a; int x = 1, y = x; \
         typedef enum int { First = 3, Second = First + 1 } choice;",
    );
    assert_eq!(eval_sv(&scope, "B").to_i128(), Some(4));
    assert_eq!(eval_sv(&scope, "T").to_i128(), Some(4));
    assert_eq!(eval_sv(&scope, "Second").to_i128(), Some(4));
    assert_eq!(typed_sv(&scope, "b"), DataType::logic());
    assert_eq!(typed_sv(&scope, "y"), DataType::int());
}

#[test]
fn runtime_operands_are_checked_even_without_values() {
    let scope = scope_of_sv(
        "bit [7:0] v; int idx; function automatic int get_w(input int a); return a; endfunction",
    );
    assert_eq!(typed_sv(&scope, "8'd1 inside {v}"), DataType::logic());
    assert_eq!(typed_sv(&scope, "8'd1 inside {[idx:v]}"), DataType::logic());
    assert_eq!(typed_sv(&scope, "get_w(idx)"), DataType::int());
    for expression in [
        "v inside {[missing:7]}",
        "v inside {[0:missing]}",
        "v[missing +: 4]",
        "get_w(missing)",
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            common::typed_sv_diags(&scope, expression, &mut diagnostics),
            DataType::Error,
            "{expression}",
        );
        assert!(
            diagnostics.errors()[0].message.contains("missing"),
            "{expression}"
        );
    }
}

#[test]
fn packed_selects_preserve_bits_inside_the_declared_bounds() {
    let scope = scope_of_sv(
        "localparam logic [15:8] A = 8'h80; localparam logic [0:7] B = 8'h81; \
         localparam logic [1:0][3:0] M = 8'hA5; \
         function automatic logic [15:8] write_window(input logic [3:0] value); \
           logic [15:8] result; result = '0; result[9 -: 4] = value; return result; endfunction",
    );
    for (expression, expected) in [
        ("A[16:13]", "4'bx100"),
        ("A[14 +: 4]", "4'bxx10"),
        ("B[-1:2]", "4'bx100"),
        ("B[6 +: 4]", "4'b01xx"),
        ("M[2:1]", "8'bxxxx1010"),
        ("write_window(4'b1100)", "8'b00000011"),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
}

#[test]
fn a_constant_function_reads_declaration_types_in_its_own_scope() {
    let scope = scope_of_sv(
        "localparam int W = 8; \
         function automatic logic [W-1:0] get_w(input logic [W-1:0] a); \
           logic [W-1:0] copy; copy = a; return copy; endfunction \
         function automatic int call_w(input int W); return get_w(W + 8'd125); endfunction",
    );
    assert_eq!(eval_sv(&scope, "get_w(8'h80)").to_i128(), Some(128));
    assert_eq!(eval_sv(&scope, "call_w(3)").to_i128(), Some(128));
}

#[test]
fn local_bindings_hide_a_constant_function_in_declarations_and_statements() {
    let scope = scope_of_sv(
        "function automatic int f(input int n); if (n == 0) return 7; \
           begin : nested localparam int f = 1; return f(n - 1); end endfunction \
         function automatic int in_decl(input int f); localparam int P = f(0); return P; endfunction \
         function automatic int in_body(); localparam int f = 1; return f(0); endfunction",
    );
    for call in ["in_decl(1)", "in_body()", "f(1)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(eval_sv_diags(&scope, call, &mut diagnostics), None);
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains("`f` names a declaration that is not a function")),
            "{call}: {:?}",
            diagnostics.messages()
        );
    }
}

#[test]
fn a_call_in_a_local_initializer_counts_toward_the_call_depth() {
    let scope = scope_of_sv(
        "function automatic int leaf(); return 7; endfunction \
         function automatic int outer(); int v = leaf(); return v; endfunction",
    );
    let mut diagnostics = Diagnostics::new();
    let mut evaluator = Evaluator::with_options(
        &scope,
        &mut diagnostics,
        Options {
            max_call_depth: 1,
            ..Options::default()
        },
    );
    assert_eq!(evaluator.evaluate(&expr_sv("outer()"), None), None);
    // A failed initializer releases the outer call's depth.
    assert_eq!(
        evaluator.evaluate(&expr_sv("leaf()"), None),
        Some(Value::int(7, 32, Sign::Signed)),
    );
    assert!(diagnostics
        .messages()
        .iter()
        .any(|message| message.contains("deeper than 1")));
}

#[test]
fn constant_function_blocks_and_for_loops_restore_shadowed_locals() {
    let scope = scope_of_sv(
        "function automatic int shadow(input int x); int sum; sum = 0; \
           begin : nested int x; x = 2; sum = x; end \
           for (int x = 0; x < 2; x++) sum = sum + x; \
           return x + sum; endfunction",
    );
    assert_eq!(eval_sv(&scope, "shadow(9)").to_i128(), Some(12));
}

#[test]
fn constant_function_cases_compare_at_the_common_width_and_sign() {
    let scope = scope_of_sv(
        "function automatic int plain(input logic [3:0] n); \
           case (n) 1: return 9; default: return 3; endcase endfunction \
         function automatic int signed_case(input logic signed [3:0] n); \
           case (n) -8'sd1: return 9; default: return 3; endcase endfunction \
         function automatic int mixed(input logic signed [3:0] n); \
           case (n) 8'h0f: return 9; default: return 3; endcase endfunction \
         function automatic int mixed_arms(input logic signed [3:0] n); \
           case (n) -8'sd1: return 3; 8'h0f: return 9; default: return 3; endcase endfunction \
         function automatic int wild_z(input logic [3:0] n); \
           casez (n) 8'b0000_00z1: return 9; default: return 3; endcase endfunction \
         function automatic int wild_x(input logic [3:0] n); \
           casex (n) 8'b0000_00x1: return 9; default: return 3; endcase endfunction",
    );
    for expression in [
        "plain(4'd1)",
        "signed_case(4'hf)",
        "mixed(4'hf)",
        "mixed_arms(4'hf)",
        "wild_z(4'd3)",
        "wild_x(4'd3)",
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(9),
            "{expression}"
        );
    }
}

/// A replication count or a streaming slice size too large for 32 bits is
/// reported, not narrowed: it neither panics nor wraps to another count
/// (IEEE 1800-2017 §11.4.12, §11.4.14).
#[test]
fn oversized_replication_counts_and_slice_sizes_are_reported() {
    let scope =
        scope_of_sv("localparam logic [15:0] u16 = 16'h1; localparam logic [7:0] u8 = 8'hA5;");
    for (expression, message) in [
        ("{268435456{u16}}", "the replication is too wide"),
        ("{33'd4294967296{u16}}", "the replication is too wide"),
        ("{33'd4294967297{u16}}", "the replication is too wide"),
        (
            "{<< 33'd4294967296 {u8}}",
            "slice size of a streaming concatenation",
        ),
        (
            "{<< 33'd4294967297 {u8}}",
            "slice size of a streaming concatenation",
        ),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, expression, &mut diagnostics),
            DataType::Error,
            "{expression}"
        );
        assert!(
            diagnostics.messages()[0].contains(message),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }
    // The evaluator reports them too, with no value and no panic.
    for expression in ["{268435456{u16}}", "{<< 33'd4294967296 {u8}}"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(eval_sv_diags(&scope, expression, &mut diagnostics), None);
        assert!(diagnostics.has_errors(), "{expression}");
    }
}

#[test]
fn inside_compares_the_full_width_and_signedness() {
    let scope = MapScope::new();
    for (expr, expected) in [
        ("4'd1 inside {8'h11}", false),
        ("8'h11 inside {4'd1}", false),
        ("4'shf inside {[8'd1:8'hff]}", true),
        ("4'shf inside {8'shff}", true),
        ("4'shf inside {8'd15}", true),
        ("(4'd15 + 4'd1) inside {4'd0, 8'd17}", false),
        ("8'h11 inside {4'b???1}", false),
        ("(4'd15 + 4'd1) inside {8'd16}", true),
    ] {
        assert_eq!(eval_sv(&scope, expr), Value::bit(expected), "{expr}");
    }
}

/// `inside` compares its operand with each member of its list by `==`
/// and with each range by its two bounds (IEEE 1800-2017 §11.4.13). Where
/// the operand or a member is of the string type, that comparison is the
/// one the operators make of those two operands: two strings, or a string
/// and an integral value, compare by their characters after the conversion
/// an assignment to a string makes, and the bounds of a range order them
/// as Table 6-9 does (§6.16). Two integral operands compare as they
/// always did. A string literal is read where it stands, as the operand
/// and as a member.
#[test]
fn inside_compares_strings_by_their_characters() {
    let scope = scope_of_sv(
        "localparam string S = \"ab\"; localparam string E = \"\"; localparam string B = \"b\"; \
         localparam string A = \"aa\"; localparam string C = \"ac\"; string v; \
         typedef struct { string name; int n; } si_item_t; \
         function automatic int si_member(input string a, input string b); return a inside {\"ab\", b}; endfunction \
         function automatic int si_range(input string a); return a inside {[\"aa\":\"ac\"]}; endfunction \
         function automatic int si_bounds(input string a, input string low, input string high); \
         return a inside {[low:high]}; endfunction \
         function automatic int si_local(); string t = \"ab\"; string u = \"\"; \
         return (t inside {\"c\", [\"aa\":\"ab\"]}) * 10 + (u inside {[\"\":\"a\"]}); endfunction \
         function automatic int si_loop(); string names[3] = '{\"pear\", \"fig\", \"apple\"}; int i; int hits; hits = 0; \
         for (i = 0; i < 3; i++) if (names[i] inside {\"fig\", \"plum\"}) hits++; return hits; endfunction \
         function automatic int si_struct(input string s); si_item_t it; it.name = s; return it.name inside {\"ab\"}; endfunction \
         function automatic int si_grow(input string a); string s; s = a; s = {s, \"c\"}; return s inside {\"abc\"}; endfunction \
         function automatic int si_number(input string a); return 8'h62 inside {a, 8'h63}; endfunction",
    );
    let one_bit = DataType::vector(1, Sign::Unsigned);
    for (text, expected) in [
        ("S inside {\"ab\", \"c\"}", true),
        ("S inside {\"c\"}", false),
        ("S inside {\"c\", \"ab\"}", true),
        ("S inside {S, \"c\"}", true),
        ("E inside {\"\"}", true),
        ("E inside {E}", true),
        ("E inside {\"c\"}", false),
        ("E inside {\"c\", \"\"}", true),
        ("B inside {\"ab\", \"c\"}", false),
        ("S inside {\"aa\", \"ac\"}", false),
        // An integral value takes the conversion an assignment to a string makes.
        ("S inside {8'h63}", false),
        ("S inside {16'h6162}", true),
        ("S inside {24'h610062}", true),
        ("B inside {8'h62}", true),
        ("B inside {32'h00000062}", true),
        ("A inside {8'h61}", false),
        ("8'h61 inside {A}", false),
        ("8'h62 inside {S, B}", true),
        ("8'h63 inside {S, B}", false),
        ("\"ab\" inside {S}", true),
        ("\"b\" inside {S, B}", true),
        // A range in the order of two strings.
        ("S inside {[\"aa\":\"ac\"]}", true),
        ("S inside {[\"ab\":\"ab\"]}", true),
        ("S inside {[\"ac\":\"ae\"]}", false),
        ("S inside {\"zz\", [\"aa\":\"ab\"]}", true),
        ("E inside {[\"\":\"a\"]}", true),
        ("E inside {[\"a\":\"c\"]}", false),
        ("S inside {[A:C]}", true),
        ("S inside {[\"aa\":C]}", true),
        ("{S, \"c\"} inside {\"abc\"}", true),
        // String literals beside integral operands are the constants they
        // stand for.
        ("8'h61 inside {\"a\", 8'h62}", true),
        ("8'h63 inside {\"a\", 8'h62}", false),
        ("97 inside {\"a\"}", true),
        ("\"a\" inside {\"a\"}", true),
        ("16'h6162 inside {\"ab\"}", true),
        ("\"ab\" inside {\"aa\", \"ab\"}", true),
        ("\"a\" inside {[\"a\":\"b\"]}", true),
        ("8'h61 inside {1, \"a\", [97:98]}", true),
    ] {
        assert_eq!(typed_sv(&scope, text), one_bit, "{text}");
        assert_eq!(eval_sv(&scope, text), bit_value(expected), "{text}");
    }
    for (call, expected) in [
        ("si_member(S, \"ho\")", 1),
        ("si_member(B, \"c\")", 0),
        ("si_member(B, \"b\")", 1),
        ("si_member(E, E)", 1),
        ("si_range(S)", 1),
        ("si_range(B)", 0),
        ("si_range(\"ac\")", 1),
        ("si_range(\"ad\")", 0),
        ("si_bounds(S, A, C)", 1),
        ("si_bounds(S, B, C)", 0),
        ("si_bounds(E, E, A)", 1),
        ("si_local()", 11),
        ("si_loop()", 1),
        ("si_struct(\"ab\")", 1),
        ("si_struct(\"aa\")", 0),
        ("si_grow(S)", 1),
        ("si_grow(E)", 0),
        ("si_number(\"ab\")", 0),
        ("si_number(\"b\")", 1),
        ("si_number(\"c\")", 0),
    ] {
        assert_eq!(typed_sv(&scope, call), DataType::int(), "{call}");
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
    }
    // A string of no value has a type, and the result is one bit of a
    // four-state type.
    for text in [
        "v inside {\"ab\", [\"a\":\"c\"]}",
        "S inside {v}",
        "\"ab\" inside {v, \"c\"}",
        "S inside {v, 8'h63}",
    ] {
        assert_eq!(typed_sv(&scope, text), one_bit, "{text}");
        assert_eq!(
            eval_sv(&scope, &format!("type({text}) == type(logic)")),
            bit_value(true),
            "{text}"
        );
    }
}

#[test]
fn inside_keeps_wildcards_on_the_set_member_beside_a_string() {
    use iapyx_value::Bit;

    let scope = scope_of_sv(r#"localparam string S = "z";"#);
    for (operand, member, expected) in [
        ("4'b1010", "4'b1?1?", Bit::One),
        ("4'b1x10", "4'b1010", Bit::X),
    ] {
        for set in [member.to_owned(), format!("{member}, S")] {
            let expr = format!("{operand} inside {{{set}}}");
            assert_eq!(eval_sv(&scope, &expr), Value::from_bit(expected), "{expr}");
        }
    }
}

#[test]
fn inside_sizes_integral_members_together_beside_a_string() {
    let scope = scope_of_sv(r#"localparam string S = "z";"#);
    for (operand, members, expected) in [
        ("(4'hf + 4'h1)", "4'h0, 8'h80", false),
        ("4'h0", "(4'hf + 4'h1), 8'h80", false),
        ("(4'hf + 4'h1)", "[4'h0:4'h1], 8'h80", false),
        ("(4'hf + 4'h1)", "[4'h1:(4'hf + 4'h1)], 8'h80", true),
        ("8'shff", "4'shf, 8'h80", false),
    ] {
        for set in [members.to_owned(), format!("{members}, S")] {
            let expr = format!("{operand} inside {{{set}}}");
            assert_eq!(eval_sv(&scope, &expr), Value::bit(expected), "{expr}");
        }
    }
}

#[test]
fn inside_reads_the_selector_as_a_string_at_its_own_width() {
    let scope = scope_of_sv(
        r#"localparam string S = 16'hffff, mark = "!", empty = "", ff = 8'hff, half = 8'h7f;"#,
    );
    for (expr, expected) in [
        ("8'shff == S", false),
        ("8'shff inside {S}", false),
        ("8'shff inside {16'sh7fff}", false),
        ("8'shff inside {S, 16'sh7fff}", false),
        ("8'shff inside {16'sh7fff, S}", false),
        ("((8'h61 << 10) >> 10) == mark", false),
        ("((8'h61 << 10) >> 10) inside {mark}", false),
        ("((8'h61 << 10) >> 10) inside {16'h7fff}", false),
        ("((8'h61 << 10) >> 10) inside {mark, 16'h7fff}", false),
        ("((8'h61 << 10) >> 10) inside {16'h7fff, mark}", false),
        ("((8'h61 << 10) >> 10) inside {empty, 16'h7fff}", true),
        ("((8'h61 << 10) >> 10) inside {16'h7fff, empty}", true),
        ("((8'h61 << 10) >> 10) inside {mark, 16'h21}", true),
        ("(8'shff >>> 1) inside {ff, 8'h80}", true),
        ("(8'shff >>> 1) inside {half, 8'h80}", false),
        ("(8'shff >>> 1) inside {ff, 8'h7f}", true),
    ] {
        assert_eq!(eval_sv(&scope, expr), Value::bit(expected), "{expr}");
    }
}

#[test]
fn inside_compares_computed_selectors_with_strings_at_their_own_width() {
    let scope = scope_of_sv(r#"localparam string A = "a", E = "";"#);
    for (selector, string, integral, expected) in [
        ("((8'h61 << 4) >> 4)", "A", "64'h0", false),
        ("(8'hff + 8'h01)", "E", "8'h55", true),
    ] {
        let equality = format!("{selector} == {string}");
        assert_eq!(
            eval_sv(&scope, &equality),
            Value::bit(expected),
            "{equality}"
        );
        for set in [
            string.to_owned(),
            format!("{string}, {integral}"),
            format!("{integral}, {string}"),
        ] {
            let expr = format!("{selector} inside {{{set}}}");
            assert_eq!(eval_sv(&scope, &expr), Value::bit(expected), "{expr}");
        }
    }
}

#[test]
fn inside_evaluates_its_selector_once_beside_a_string() {
    let scope = scope_of_sv(
        r#"localparam string S = "z", mark = "!";
           function automatic int f(); return 0; endfunction
           function automatic logic [7:0] g(); return 8'h61; endfunction"#,
    );
    for (expr, expected) in [
        ("f() inside {S, S, S}", false),
        ("f() inside {S, [0:1], S}", true),
        ("((g() << 10) >> 10) inside {mark, 16'h7fff}", false),
        ("((g() << 10) >> 10) inside {16'h21, mark}", true),
        (r#"string'(f() + 8'h62) inside {S, ["a":"c"], S}"#, true),
    ] {
        let mut diagnostics = Diagnostics::new();
        let options = Options {
            max_steps: 1,
            ..Options::default()
        };
        let mut evaluator = Evaluator::with_options(&scope, &mut diagnostics, options);
        assert_eq!(
            evaluator.evaluate(&expr_sv(expr), None),
            Some(Value::bit(expected)),
            "{expr}: {:?}",
            diagnostics.messages()
        );
        assert!(diagnostics.messages().is_empty(), "{expr}");
    }
}

/// Beside a string, `inside` takes a string or an integral value as its
/// operand and as each member: a real or an aggregate after a string of
/// the string type is an error at it. A range orders its bounds with the
/// operand (§11.4.13), which Table 6-9 lets a string do with a string or a
/// string literal alone, so a bare integral bound is an error at the
/// bound. An operand that is not integral is an error at the operand
/// before any string is read.
#[test]
fn inside_beside_a_string_reports_what_cannot_compare() {
    let beside = "shall be a string or an integral value";
    for (source, operand) in [
        (
            "localparam string S = \"ab\"; localparam R = S inside {\"c\", 1.5};",
            "1.5",
        ),
        (
            "localparam string S = \"ab\"; localparam R = S inside {1.5};",
            "1.5",
        ),
        (
            "localparam string S = \"ab\"; localparam R = S inside {1.5, \"c\"};",
            "1.5",
        ),
        (
            "localparam string S = \"ab\"; localparam R = \"ab\" inside {S, 1.5};",
            "1.5",
        ),
        (
            "localparam string S = \"ab\"; localparam R = S inside {[\"aa\":1.5]};",
            "1.5",
        ),
    ] {
        one_error_at(source, operand, beside);
    }
    one_error_at(
        "localparam string S = \"ab\"; localparam real A[2] = '{1.0, 2.0}; localparam R = S inside {\"c\", A};",
        "A",
        beside,
    );
    // A bound that orders a string shall be a string or a string literal.
    let order = "needs integral or real operands";
    for (source, operand) in [
        (
            "localparam string S = \"ab\"; localparam R = S inside {[\"aa\":\"ac\"], [1:2]};",
            "1",
        ),
        (
            "localparam string S = \"ab\"; localparam R = S inside {[1:\"ac\"]};",
            "1",
        ),
        (
            "localparam string S = \"ab\"; localparam lo = 1; localparam R = S inside {[lo:3]};",
            "lo",
        ),
        (
            "localparam string S = \"ab\"; localparam hi = 3; localparam R = S inside {[\"aa\":hi]};",
            "hi",
        ),
    ] {
        one_error_at(source, operand, order);
    }
    // Before a string of the string type is read, the operand is held to
    // the integral rule.
    let integral = "an operand of `inside` shall be integral";
    one_error_at(
        "localparam string S = \"ab\"; localparam R = 1.5 inside {S};",
        "1.5",
        integral,
    );
    one_error_at(
        "localparam string L = \"aa\"; localparam R = 1.5 inside {[L:\"ac\"]};",
        "1.5",
        integral,
    );
    one_error_at(
        "localparam string S = \"ab\"; localparam int A[2] = '{1, 2}; localparam R = A inside {S};",
        "A",
        integral,
    );
    one_error_at(
        "localparam real R0 = 1.5; localparam R = R0 inside {[\"aa\":\"ac\"]};",
        "R0",
        integral,
    );
}

#[test]
fn nested_packed_assignments_update_only_the_selected_bits() {
    let scope = scope_of_sv(
        "function automatic logic [7:0] put(input integer i, j); logic [1:0][3:0] v; \
         v = 0; v[i][j] = 1'b1; return v; endfunction \
         function automatic logic [7:0] add(); logic [0:1][7:4] v; \
         v = 8'h19; v[0][5:4] += 2; v[1][6]++; return v; endfunction",
    );
    for (call, value) in [
        ("put(1,2)", 0x40),
        ("put(0,4)", 0),
        ("put(1,-1)", 0),
        ("put(2,2)", 0),
        ("put('x,2)", 0),
        ("add()", 0x3d),
    ] {
        assert_eq!(eval_sv(&scope, call).to_u128(), Some(value), "{call}");
    }
}

#[test]
fn compound_assignments_match_their_expanded_binary_operators() {
    for (operator, initial, operand, expected) in [
        ("+", "3", 19, 6),
        ("-", "3", 19, 0),
        ("*", "3", 19, 9),
        ("/", "12", 16, 0),
        ("%", "12", 19, 12),
        ("&", "13", 19, 1),
        ("|", "13", 19, 15),
        ("^", "13", 19, 14),
        ("<<", "3", 16, 0),
        (">>", "3", 16, 0),
        ("<<<", "3", 16, 0),
        (">>>", "3", 16, 0),
        ("+", "3", -16, 3),
    ] {
        let scope = scope_of_sv(&format!(
            "function automatic logic [3:0] compound(input int k); logic [3:0] v; \
             v = {initial}; v {operator}= k; return v; endfunction \
             function automatic logic [3:0] expanded(input int k); logic [3:0] v; \
             v = {initial}; v = v {operator} k; return v; endfunction"
        ));
        let actual = eval_sv(&scope, &format!("compound({operand})"));
        assert_eq!(
            actual,
            eval_sv(&scope, &format!("expanded({operand})")),
            "{operator}="
        );
        assert_eq!(actual.to_u128(), Some(expected), "{operator}=");
    }

    let scope = scope_of_sv(
        "function automatic logic signed [3:0] shift(input int k); logic signed [3:0] v; \
         v = -7; v >>>= k; return v; endfunction \
         function automatic int mixed(); int v; v = 3; v *= 1.5; return v; endfunction \
         function automatic logic [3:0] unsigned_divisor(input int unsigned k); \
         logic signed [3:0] v; v = -4; v /= k; return v; endfunction \
         function automatic logic [3:0] contextual(input logic [3:0] k); \
         logic [3:0] v; v = 12; v /= k + 8'd16; return v; endfunction",
    );
    assert_eq!(eval_sv(&scope, "shift(16)").to_i128(), Some(-1));
    assert_eq!(eval_sv(&scope, "mixed()").to_i128(), Some(5));
    assert_eq!(eval_sv(&scope, "unsigned_divisor(3)").to_u128(), Some(4));
    assert_eq!(eval_sv(&scope, "contextual(0)").to_u128(), Some(0));
}

#[test]
fn signed_wide_values_convert_to_real_before_mixed_arithmetic() {
    let scope = scope_of_sv(
        "localparam logic signed [63:0] N = -1; \
         localparam logic signed [255:0] W = -1; \
         localparam logic signed [63:0] MIN = 64'sh8000000000000000;",
    );
    for (expression, expected) in [
        ("real'(N)", -1.0),
        ("N + 1.0", 0.0),
        ("real'(W)", -1.0),
        ("real'(MIN)", -2f64.powi(63)),
        ("real'(128'd9007199254740993)", 2f64.powi(53)),
        ("real'(128'd18014398509481987)", 2f64.powi(54) + 4.0),
        ("real'((256'd1 << 200) + (256'd1 << 147))", 2f64.powi(200)),
        (
            "real'((256'd1 << 200) + (256'd1 << 147) + 1)",
            2f64.powi(200) + 2f64.powi(148),
        ),
    ] {
        assert_eq!(
            eval_sv(&scope, expression),
            Value::Real(expected),
            "{expression}"
        );
    }
}

#[test]
fn string_escapes_contribute_one_byte_each() {
    let scope = MapScope::new();
    for (expression, width, bytes) in [
        (r#""\x41Z""#, 16, 0x415a),
        (r#""\377""#, 8, 0xff),
        (r#""\x4142""#, 24, 0x413432),
        (r#""\xF?""#, 16, 0x0f3f),
        (r#""\x80""#, 8, 0x80),
        (r#""a\000b""#, 24, 0x610062),
    ] {
        assert_eq!(
            typed_sv(&scope, expression).bit_width(),
            Some(width),
            "{expression}"
        );
        assert_eq!(
            eval_sv(&scope, expression).to_u128(),
            Some(bytes),
            "{expression}"
        );
    }
    let scope =
        scope_of_sv(r#"localparam string S = "\377Z"; localparam logic [15:0] P = int'(S);"#);
    assert_eq!(eval_sv(&scope, "S").as_bytes(), Some(&b"\xffZ"[..]));
    assert_eq!(eval_sv(&scope, "P").to_u128(), Some(0xff5a));
}

#[test]
fn enums_preserve_explicit_four_state_and_wide_encodings() {
    let scope = scope_of_sv(
        "typedef enum logic [1:0] { A = 2'bxx, B = 2'd2, C = 2'bz0 } state_t; \
         typedef enum logic signed [1:0] { NEG = -1, ZERO } signed_t; \
         typedef enum logic [255:0] { WIDE = 256'd1 << 200, NEXT } wide_t;",
    );
    for (expression, expected) in [
        ("A", "2'bxx"),
        ("state_t::A", "2'bxx"),
        ("B", "2'b10"),
        ("C", "2'bz0"),
        ("NEG", "2'b11"),
        ("ZERO", "2'b00"),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "wide_t::WIDE[200]"), Value::bit(true));
    assert_eq!(eval_sv(&scope, "NEXT[200] & NEXT[0]"), Value::bit(true));
}

#[test]
fn enums_diagnose_invalid_encodings() {
    for (declaration, message) in [
        ("logic [1:0] { A=1, B=1 }", "duplicate value"),
        ("logic [1:0] { A=2'bx0, B=2'bx0 }", "duplicate value"),
        ("logic [1:0] { A=3, B }", "overflows"),
        ("logic signed [1:0] { A=1, B }", "overflows"),
        ("logic [1:0] { A=2'bxx, B }", "unknown bits"),
        ("bit [1:0] { A=2'bxx }", "two-state"),
        ("logic [1:0] { A=4 }", "outside the range"),
        ("logic [1:0] { A=-1 }", "outside the range"),
        ("logic signed [1:0] { A=2 }", "outside the range"),
        ("logic [1:0] { A=1.0 }", "integral constant"),
    ] {
        let source = format!("module m; typedef enum {declaration} e; endmodule");
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{}", parse.render("enum.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|text| text.contains(message)),
            "{declaration}: {:?}",
            diagnostics.messages()
        );
    }
}

/// A range after a name of an enum declares a sequence of names, each the
/// identifier with its number appended (IEEE 1800-2017 §6.19, Annex
/// A.2.2.1): `[n]` gives `0` to `n - 1`, `[n:m]` gives `n` to `m`, in the
/// order written, a descending range as well as an ascending one. A written
/// value is that of the first name of the sequence and each next one is one
/// more than the name before it; the last name is the one the next
/// declaration continues from. Every name is a constant of the enum's type.
#[test]
fn enum_names_with_a_range_declare_sequences_of_names() {
    let scope = scope_of_sv(
        "typedef enum logic [3:0] { A[3] = 1, B, C[2:4] = 8 } seq_t; \
         typedef enum { Z = 5, D[2], E } after_t; \
         typedef enum { F[4:2] = 8 } down_t; \
         typedef enum logic [1:0] { G[2'd2] = 1 } sized_t; \
         typedef enum { H[3:3] = 4, I } one_t;",
    );
    let seq = DataType::Enum(EnumType {
        base: Box::new(DataType::vector(4, Sign::Unsigned)),
        names: vec![
            ("A0", 1),
            ("A1", 2),
            ("A2", 3),
            ("B", 4),
            ("C2", 8),
            ("C3", 9),
            ("C4", 10),
        ]
        .into_iter()
        .map(|(name, value)| EnumName {
            name: name.to_owned(),
            value: Vec4::from_u128(4, value),
        })
        .collect::<Vec<_>>()
        .into(),
    });
    assert_eq!(scope.get("seq_t"), Some(&Binding::Type(seq.clone())));
    assert_eq!(typed_sv(&scope, "A1"), seq);
    assert_eq!(typed_sv(&scope, "C4"), seq);
    assert_eq!(
        seq.to_string(),
        "enum logic [3:0] { A0, A1, A2, B, C2, C3, C4 }"
    );
    for (expression, expected) in [
        ("A0", 1),
        ("A2", 3),
        ("B", 4),
        ("C2", 8),
        ("C4", 10),
        ("seq_t::A2", 3),
        ("seq_t::C3", 9),
        ("D0", 6),
        ("D1", 7),
        ("E", 8),
        ("F4", 8),
        ("F3", 9),
        ("F2", 10),
        ("G0", 1),
        ("G1", 2),
        ("H3", 4),
        ("I", 5),
        ("$bits(A1)", 4),
        ("A2 + C3", 12),
        ("C4.next()", 1),
        ("C2.prev()", 4),
        ("A0.first()", 1),
        ("C4.last()", 10),
        ("A2.num()", 7),
        ("I.num()", 2),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "A2.name()").as_str(), Some("A2"));
    assert_eq!(eval_sv(&scope, "C4.name()").as_str(), Some("C4"));
    assert_eq!(
        typed_sv(&scope, "F3 + F2"),
        vector(ElementType::Bit, Sign::Signed, &[Range::new(31, 0)])
    );
    // A local enum of a constant function declares its names the same way.
    let scope = scope_of_sv(
        "function automatic int f(); typedef enum { K[3] = 2 } k_t; k_t v = K2; \
         return int'(v) + K1 + K0.num(); endfunction \
         localparam int P = f();",
    );
    assert_eq!(eval_sv(&scope, "P").to_i128(), Some(4 + 3 + 3));
}

#[test]
fn enum_name_initializers_see_earlier_generated_members_in_both_scopes() {
    let declaration = "typedef enum { K[2], J = K1 + 1 } t;";
    for body in [
        format!("{declaration} localparam int P = J;"),
        format!("function automatic int f(); {declaration} return J; endfunction localparam int P = f();"),
    ] {
        let scope = scope_of_sv(&body);
        assert_eq!(eval_sv(&scope, "P").to_i128(), Some(2));
    }
}

#[test]
fn enum_name_bounds_have_the_same_diagnostics_in_both_scopes() {
    for (bounds, at, message) in [
        ("'1", "'1", "shall be written with integral numbers"),
        ("2'sb11:0", "2'sb11", "shall be nonnegative"),
        ("1:2'sb11", "2'sb11", "shall be nonnegative"),
        ("2'sb11", "2'sb11", "shall be nonnegative"),
        ("1'bx", "1'bx", "shall be known"),
        ("1ns", "1ns", "shall be written with integral numbers"),
        (
            "0:127'h7fff_ffff_ffff_ffff_ffff_ffff_ffff_ffff",
            "[0:127'h7fff_ffff_ffff_ffff_ffff_ffff_ffff_ffff]",
            "declares at most 65536 names",
        ),
    ] {
        let declaration = format!("typedef enum {{ A[{bounds}] }} t;");
        one_error_at(&declaration, at, message);
        one_error_at(
            &format!("function automatic int f(); {declaration} return A0; endfunction localparam int P = f();"),
            at,
            message,
        );
    }
}

#[test]
fn enum_name_ranges_accept_the_full_name_limit() {
    let scope = scope_of_sv("typedef enum { A[65536] } t;");
    assert_eq!(eval_sv(&scope, "A65535").to_i128(), Some(65535));
}

/// What breaks a rule in a range of an enum name is an error at the bound
/// or at the range, as both references refuse it: a bound that is no
/// integral number (Annex A.2.2.1 asks for `integral_number`), one that is
/// not known, a range that names no name, one that names more names than
/// this tool reads; a name of the sequence whose inferred value overflows
/// the base type or follows one with unknown bits, as for a name without a
/// range; and a name the enum declares twice, by a range or by hand.
#[test]
fn enum_name_ranges_report_what_breaks_a_rule_where_it_is_written() {
    for (declaration, construct, message) in [
        (
            "parameter N = 2; typedef enum { A[N] = 1 } e;",
            "N",
            "the range of an enum name shall be written with integral numbers",
        ),
        (
            "typedef enum { A[1 + 2] = 1 } e;",
            "1 + 2",
            "the range of an enum name shall be written with integral numbers",
        ),
        (
            "typedef enum { A[-1] = 1 } e;",
            "-1",
            "the range of an enum name shall be written with integral numbers",
        ),
        (
            "typedef enum { A[1.5] = 1 } e;",
            "1.5",
            "the range of an enum name shall be written with integral numbers",
        ),
        (
            "typedef enum { A[2'bx] = 1 } e;",
            "2'bx",
            "a number of the range of an enum name shall be known",
        ),
        (
            "typedef enum { A[2:1'bx] = 1 } e;",
            "1'bx",
            "a number of the range of an enum name shall be known",
        ),
        (
            "typedef enum { A[0] = 1 } e;",
            "[0]",
            "the range of an enum name names no name",
        ),
        (
            "typedef enum { A[65537] = 1 } e;",
            "[65537]",
            "the range of an enum name declares at most 65536 names",
        ),
        (
            "typedef enum { A[2:65538] = 1 } e;",
            "[2:65538]",
            "the range of an enum name declares at most 65536 names",
        ),
        (
            "typedef enum logic [1:0] { A[3] = 3 } e;",
            "A[3] = 3",
            "the inferred enum value overflows its base type",
        ),
        (
            "typedef enum logic [1:0] { A[2] = 2'b1x } e;",
            "A[2] = 2'b1x",
            "cannot infer an enum value after a value with unknown bits",
        ),
        (
            "typedef enum logic [1:0] { A[3] = 1, B } e;",
            "B",
            "the inferred enum value overflows its base type",
        ),
        (
            "typedef enum logic [1:0] { A[2] = 1, B[2] = 3 } e;",
            "B[2] = 3",
            "the inferred enum value overflows its base type",
        ),
        (
            "typedef enum { A[2] = 1, A0 = 7 } e;",
            "A0 = 7",
            "enum name `A0` is declared twice",
        ),
        (
            r"typedef enum { \A [2], A1 = 7 } e;",
            "A1 = 7",
            "enum name `A1` is declared twice",
        ),
    ] {
        let source = format!("module m; {declaration} endmodule");
        let parse = iapyx_syntax::Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declaration}: {}", parse.render("enum.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert_eq!(
            diagnostics.all().len(),
            1,
            "{declaration}: {:?}",
            diagnostics.messages()
        );
        let reported = diagnostics.all()[0].clone();
        assert!(
            reported.message.contains(message),
            "{declaration}: {}",
            reported.message
        );
        let range = reported.range;
        assert_eq!(
            &source[range.start.as_usize()..range.end.as_usize()],
            construct,
            "{declaration}: the range is not `{construct}`: {}",
            reported.message
        );
    }
}

/// An enum with the `int` base and the names `names`, each with its value.
fn int_enum(names: &[(&str, u128)]) -> DataType {
    DataType::Enum(EnumType {
        base: Box::new(DataType::int()),
        names: names
            .iter()
            .map(|(name, value)| EnumName {
                name: (*name).to_owned(),
                value: Vec4::from_u128(32, *value),
            })
            .collect::<Vec<_>>()
            .into(),
    })
}

/// The names of an enum a declaration writes as its type are constants of
/// the enum's type in the scope of the declaration, as a typedef's are
/// (IEEE 1800-2017 §6.19): a variable, an array of them, a `const`
/// variable, a net, a parameter and a function's return type. They are
/// bound before the declaration's own initializer is read, the declared
/// name has their type, and each declaration is a type of its own.
#[test]
fn enums_written_as_the_type_of_a_declaration_bind_their_names_in_the_scope() {
    let scope = scope_of_sv(
        "enum { A, B = 5, C } e; \
         enum logic [3:0] { D[2] = 6, F } fd[2]; \
         enum { G, H } g = H, h = G; \
         const enum { K0 = 4, K1 } k = K1; \
         wire enum logic [1:0] { N0, N1 = 2'b01 } w = N0; \
         parameter enum { U = 3, V } pu = U; \
         localparam enum { X1 = 8, Y1 } lu = Y1; \
         parameter W = 7; enum { R = W, S = R + 1 } r; \
         enum { \\Q0 , Q1 } q; \
         function automatic enum { RA = 7, RB } ret(); return RA; endfunction",
    );
    let abc = int_enum(&[("A", 0), ("B", 5), ("C", 6)]);
    let four = DataType::Enum(EnumType {
        base: Box::new(DataType::vector(4, Sign::Unsigned)),
        names: [("D0", 6), ("D1", 7), ("F", 8)]
            .into_iter()
            .map(|(name, value)| EnumName {
                name: name.to_owned(),
                value: Vec4::from_u128(4, value),
            })
            .collect::<Vec<_>>()
            .into(),
    });
    let pair = |first: &str, second: &str| int_enum(&[(first, 0), (second, 1)]);
    let ret_t = int_enum(&[("RA", 7), ("RB", 8)]);
    assert_eq!(
        scope.get("e"),
        Some(&Binding::variable(abc.clone())),
        "the variable has the enum's type"
    );
    assert_eq!(
        scope.get("B"),
        Some(&Binding::constant(
            abc.clone(),
            Value::Int(Vec4::from_u128(32, 5), Sign::Signed)
        )),
        "a name is a constant of the enum's type"
    );
    let ty = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    assert_eq!(
        ty("fd"),
        DataType::Array(ArrayType {
            element: Box::new(four.clone()),
            dims: vec![ArrayDimension::Fixed(Range::new(0, 1))],
        })
    );
    assert_eq!(ty("D1"), four);
    assert_eq!(ty("g"), pair("G", "H"));
    assert_eq!(ty("k"), int_enum(&[("K0", 4), ("K1", 5)]));
    assert_eq!(ty("w"), ty("N1"));
    assert_eq!(ty("pu"), int_enum(&[("U", 3), ("V", 4)]));
    assert_eq!(ty("lu"), int_enum(&[("X1", 8), ("Y1", 9)]));
    assert_eq!(ty("r"), int_enum(&[("R", 7), ("S", 8)]));
    // An escaped name keeps its spelling in the enum and is bound unqualified.
    assert_eq!(ty("q"), int_enum(&[("\\Q0", 0), ("Q1", 1)]));
    assert_eq!(typed_sv(&scope, "ret()"), ret_t);
    for (expression, expected) in [
        ("A", 0),
        ("B", 5),
        ("C", 6),
        ("$bits(A)", 32),
        ("C.prev()", 5),
        ("A.next()", 5),
        ("A.num()", 3),
        ("D0", 6),
        ("D1", 7),
        ("F", 8),
        ("$bits(D1)", 4),
        ("D1.next()", 8),
        ("$size(fd)", 2),
        ("G", 0),
        ("H", 1),
        ("K0", 4),
        ("K1", 5),
        ("N0", 0),
        ("N1", 1),
        ("$bits(N1)", 2),
        ("U", 3),
        ("V", 4),
        ("int'(pu)", 3),
        ("$bits(pu)", 32),
        ("X1", 8),
        ("Y1", 9),
        ("R", 7),
        ("S", 8),
        ("Q0", 0),
        ("Q1", 1),
        ("RA", 7),
        ("RB", 8),
        ("int'(ret())", 7),
        ("RB.first()", 7),
        ("$bits(ret())", 32),
        ("B + C", 11),
        ("S == 8", 1),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "S.name()").as_str(), Some("S"));
    // The names and the declared name have one type, and each enum
    // declaration is a type of its own, whatever its names and values.
    for (expression, expected) in [
        ("type(e) == type(A)", 1),
        ("type(e) == type(C)", 1),
        ("type(fd[0]) == type(D1)", 1),
        ("type(k) == type(K1)", 1),
        ("type(w) == type(N1)", 1),
        ("type(pu) == type(V)", 1),
        ("type(ret()) == type(RB)", 1),
        ("type(A) == type(RA)", 0),
        ("type(g) == type(q)", 0),
        ("type(A) == type(int)", 0),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
    }
}

/// In a constant function, an enum written as the type of a local, of a
/// `const` local or of a local parameter declares its names after the
/// declaration and in the block that holds it (IEEE 1800-2017 §6.19). A
/// local's names hide a name of the scope the function was declared in and
/// give it back at the end of the block; a callee's names are its own.
#[test]
fn a_local_enum_of_a_constant_function_declares_its_names_after_its_declaration() {
    let scope = scope_of_sv(
        "parameter X = 9; \
         function automatic int top(); enum { X = 3, Y = 4 } l; l = Y; \
           return X + int'(l) + Y.num(); endfunction \
         function automatic int block(); int n = 0; \
           begin enum { X = 5, Y } l; n = X + Y; end return n + X; endfunction \
         function automatic int inner(int q); enum { X = 1 } l; return X + q; endfunction \
         function automatic int outer(); enum { X = 6, Y } l; return inner(Y) + X; endfunction \
         function automatic int konst(); const enum { K0 = 4, K1 } c = K1; return K0 + int'(c); endfunction \
         function automatic int local_param(int q); localparam enum { U = 3, V } p = U; \
           return U + V + int'(p) + q; endfunction \
         function automatic int cached(int q); localparam enum { U = 3, V } p = U; int a[2]; \
           foreach (a[i]) a[i] = i; return U + V + int'(p) + q + a[1]; endfunction \
         function automatic enum { RA = 7, RB } ret(); return RB; endfunction \
         localparam int A = top(), B = block(), C = inner(1), D = outer(), E = konst(); \
         localparam int F = local_param(0), G = local_param(1), H = cached(0), I = cached(1); \
         localparam J = ret();",
    );
    for (name, expected) in [
        ("A", 3 + 4 + 2),
        ("B", 11 + 9),
        ("C", 1 + 1),
        ("D", 8 + 6),
        ("E", 4 + 5),
        ("F", 3 + 4 + 3),
        ("G", 3 + 4 + 3 + 1),
        ("H", 3 + 4 + 3 + 1),
        ("I", 3 + 4 + 3 + 1 + 1),
        ("J", 8),
    ] {
        assert_eq!(eval_sv(&scope, name).to_i128(), Some(expected), "{name}");
    }
    // A name of a local enum is not the scope's.
    assert_eq!(eval_sv(&scope, "X").to_i128(), Some(9));
    for unknown in ["Y", "K0", "U", "V"] {
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, unknown, &mut diagnostics).is_none(),
            "`{unknown}` is not a name of the scope"
        );
        assert_eq!(
            diagnostics.messages()[0],
            format!("`{unknown}` is not a name this scope knows")
        );
    }
    assert_eq!(eval_sv(&scope, "RB").to_i128(), Some(8));
}

/// What breaks a rule in an enum a declaration writes as its type is an
/// error where it is written, as a typedef's is: a name the enum declares
/// twice, and an inferred value outside its base type, in a variable and in
/// a function's return type. In a constant function a name of a local enum
/// is read after its declaration and in its block alone, and is no target
/// of an assignment.
#[test]
fn enum_names_of_declarations_report_what_breaks_a_rule_where_it_is_written() {
    for (declaration, construct, message) in [
        (
            "enum { A[2] = 1, A0 = 7 } e;",
            "A0 = 7",
            "enum name `A0` is declared twice",
        ),
        (
            "enum logic [1:0] { A[3] = 3 } e;",
            "A[3] = 3",
            "the inferred enum value overflows its base type",
        ),
        (
            "parameter enum logic [1:0] { A[2] = 2, B } p = A0;",
            "B",
            "the inferred enum value overflows its base type",
        ),
        (
            "function automatic enum logic [1:0] { A[3] = 3 } h(); return A0; endfunction",
            "A[3] = 3",
            "the inferred enum value overflows its base type",
        ),
        (
            "enum { A, B } e = C;",
            "C",
            "`C` is not a name this scope knows",
        ),
        (
            "function automatic int f(); int a = X; enum { X, Y } l; return a; endfunction \
             localparam P = f();",
            "X",
            "`X` is not a name this scope knows",
        ),
        (
            "function automatic int f(); int n; begin enum { X = 3 } l; n = X; end return n + X; endfunction \
             localparam P = f();",
            "X",
            "`X` is not a name this scope knows",
        ),
        (
            "function automatic int f(); enum { X = 3 } l; X = 4; return X; endfunction \
             localparam P = f();",
            "X",
            "a constant function shall only assign its own variables, its arguments and its name, and `X` is none of them",
        ),
    ] {
        one_error_at(declaration, construct, message);
    }
}

#[test]
fn ambiguous_real_conditionals_keep_equal_values_and_zero_unequal_values() {
    let scope = MapScope::new();
    for (expression, expected) in [
        ("1'bx ? 1.5 : 1.5", 1.5),
        ("1'bx ? 1.5 : 2.5", 0.0),
        ("1'bz ? 1.5 : 2.5", 0.0),
        ("1'bx ? 1.0 : 1", 1.0),
    ] {
        assert_eq!(
            eval_sv(&scope, expression),
            Value::Real(expected),
            "{expression}"
        );
    }
}

/// `!` reads the truth of any operand a condition may read (IEEE 1364-2005
/// Table 5-22; IEEE 1800-2017 §11.4.9, Table 11-21): of a real it is 0
/// unless the real is zero, a NaN and an infinity included (#553); of a
/// string it is 0 unless the string is empty (§6.16, Table 6-9). A string
/// literal is the packed constant of its characters (§5.9), an integral
/// operand of `-` and `~`, and beside an unsized decimal a sum is 32 bits
/// wide (IEEE 1364-2005 Table 5-22). A bitwise or a shift operator needs
/// integral operands (IEEE 1800-2017 §11.4.5, §11.4.10, Table 11-21), and
/// `-` and `~` read no string. Elaboration reads the unary and the binary
/// operators through this evaluator wherever it reads a constant (#517), so
/// a parameter initializer gives the same values.
#[test]
fn logical_negation_reads_reals_and_strings_and_a_string_literal_is_a_packed_constant() {
    let scope = scope_of_sv(
        "localparam real R = 2.5, NAN = $sqrt(-1.0), INF = 1e308 * 10.0; \
         localparam string S = \"abc\", E = \"\";",
    );
    for (expression, expected) in [
        ("!R", "1'b0"),
        ("!NAN", "1'b0"),
        ("!INF", "1'b0"),
        ("!(R - R)", "1'b1"),
        ("!(R * 0.0)", "1'b1"),
        ("!S", "1'b0"),
        ("!E", "1'b1"),
        ("!\"abc\"", "1'b0"),
        ("!\"\"", "1'b1"),
        ("!\"abc\" && 1", "1'b0"),
        ("!\"\" || 0", "1'b1"),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).to_string(),
            expected,
            "{expression}"
        );
    }
    for (expression, expected) in [
        ("-R", -2.5),
        ("+R", 2.5),
        ("-INF", f64::NEG_INFINITY),
        ("!R + 0.0", 0.0),
    ] {
        assert_eq!(
            eval_sv(&scope, expression).as_real(),
            Some(expected),
            "{expression}"
        );
    }
    assert!(eval_sv(&scope, "NAN - NAN")
        .as_real()
        .is_some_and(f64::is_nan));
    let unsigned =
        |width: u32, value: u128| Value::Int(Vec4::from_u128(width, value), Sign::Unsigned);
    assert_eq!(eval_sv(&scope, "-\"abc\""), unsigned(24, 0x9e9d9d));
    assert_eq!(eval_sv(&scope, "~\"a\""), unsigned(8, 0x9e));
    assert_eq!(eval_sv(&scope, "\"a\" + 1"), unsigned(32, 98));
    assert_eq!(eval_sv(&scope, "\"a\" + 8'd1"), unsigned(8, 98));
    assert_eq!(
        eval_sv(&scope, "\"a\" < \"b\""),
        Value::from_bit(iapyx_value::Bit::One)
    );
    assert_eq!(
        typed_sv(&scope, "\"a\" + 8'd1"),
        vector(ElementType::Logic, Sign::Unsigned, &[Range::new(7, 0)])
    );
    for expression in ["~R", "&R", "R & 1.0", "R << 1", "~S", "-S", "S & \"a\""] {
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, expression, &mut diagnostics).is_none(),
            "{expression}"
        );
        assert!(!diagnostics.is_empty(), "{expression}");
    }
}

/// A conditional gives one type whether or not a value is read (IEEE
/// 1800-2017 §11.4.11): the wider branch, of a two-state element when the
/// condition and each branch give a two-state type to the operator they
/// stand in (§6.11.2, §11.3.4), as a known number literal does inside an
/// operator (§5.7), and not when a branch is of a four-state type. The arm
/// a known condition selects is evaluated and the other is typed and not
/// run, so an unknown bit only the other would produce is not seen.
/// `tests/elaboration.rs::an_untyped_parameter_takes_the_state_of_its_value_in_elaboration`
/// holds the type a parameter takes from the value the read gives.
#[test]
fn a_conditional_gives_one_type_with_and_without_a_value() {
    let scope = scope_of_sv(
        "localparam bit [7:0] A = 8'h5a, B = 8'ha5, ZERO = 8'd0; \
         localparam bit Y = 1'b1; localparam logic [7:0] C = 8'h5a, X = 8'hx0;",
    );
    let eight = |element| vector(element, Sign::Unsigned, &[Range::new(7, 0)]);
    for expression in [
        "Y ? A : (A / ZERO)",
        "Y ? A : (A / 8'd0)",
        "Y ? A + 8'd0 : B",
        "Y ? (A / ZERO) & ZERO : B",
        "A ? B : A",
        "Y ? ~A : -B",
        "Y ? (A == B) : (A & B)",
        "Y ? 8'h5a : A",
    ] {
        assert_eq!(
            typed_sv(&scope, expression),
            eight(ElementType::Bit),
            "{expression}"
        );
    }
    for expression in ["Y ? A : C", "Y ? A + C : B", "Y ? X : A", "Y ? A : 8'hx5"] {
        assert_eq!(
            typed_sv(&scope, expression),
            eight(ElementType::Logic),
            "{expression}"
        );
    }
    // Only the selected arm is evaluated: the other may be a division by
    // zero that would give `x`.
    assert_eq!(
        eval_sv(&scope, "Y ? A : (A / ZERO)").to_string(),
        "8'b01011010"
    );
    assert_eq!(
        eval_sv(&scope, "Y ? A + 8'd0 : (A / ZERO)").to_string(),
        "8'b01011010"
    );
}

#[test]
fn calls_bind_actuals_to_formals_in_both_typing_modes() {
    let scope = scope_of_sv(
        "localparam P = 6; int v; function automatic int from_default(input int P=2, input int b=P); return b; endfunction \
         function automatic int pick(input int a=2, input int b=3); return 10*a+b; endfunction \
         function automatic int need(input int a, input int b); return a+b; endfunction",
    );
    for (call, result) in [
        ("pick(.b(8), .a(4))", 48),
        ("pick(.b(8))", 28),
        ("pick(4, .b(8))", 48),
        ("pick(,8)", 28),
        ("pick(.b())", 23),
        ("from_default(7)", 6),
    ] {
        assert_eq!(typed_sv(&scope, call), DataType::int(), "{call}");
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(result), "{call}");
    }
    assert_eq!(typed_sv(&scope, "pick(.b(v))"), DataType::int());
    for call in [
        "need(3)",
        "need(1,2,3)",
        "need(.b(3))",
        "pick(.q(3))",
        "pick(1,.a(2))",
        "pick(.a(1),3)",
        "need(,2)",
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, call, &mut diagnostics),
            DataType::Error,
            "{call}"
        );
        assert!(!diagnostics.errors().is_empty(), "{call}");
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, call, &mut diagnostics).is_none(),
            "{call}"
        );
        assert!(!diagnostics.errors().is_empty(), "{call}");
    }
}

#[test]
fn function_defaults_follow_the_declared_type() {
    let scope = scope_of_sv(
        "function automatic logic b(); bit y; return y; endfunction \
         function automatic real r(); real y; return y; endfunction \
         function automatic int bare(); endfunction \
         function automatic logic nested(); begin logic y; return y; end endfunction \
         function automatic bit textval(); string s; return s == \"\"; endfunction",
    );
    assert_eq!(eval_sv(&scope, "b()").to_u128(), Some(0));
    assert_eq!(eval_sv(&scope, "r()").as_real(), Some(0.0));
    assert_eq!(eval_sv(&scope, "bare()").to_i128(), Some(0));
    assert!(eval_sv(&scope, "nested()").is_unknown());
    assert_eq!(eval_sv(&scope, "textval()").to_u128(), Some(1));
}

#[test]
fn shortreal_conversions_keep_binary32_precision_and_type() {
    let scope = scope_of_sv("logic [31:0] v;");
    for expr in ["shortreal'(32'd16777217)", "shortreal'(16777217.0)"] {
        assert_eq!(eval_sv(&scope, expr).as_real(), Some(16777216.0), "{expr}");
    }
    assert_eq!(
        eval_sv(&scope, "shortreal'(-256'sd1)").as_real(),
        Some(-1.0)
    );
    let just_above_midpoint = (1_u64 << 55) + (1_u64 << 31) + 1;
    assert_eq!(
        eval_sv(&scope, &format!("shortreal'(64'd{just_above_midpoint})")).as_real(),
        Some(f64::from(just_above_midpoint as f32))
    );
    for arg in ["32'h3f800000", "32'bx", "v"] {
        assert_eq!(
            typed_sv(&scope, &format!("$bitstoshortreal({arg})")),
            DataType::shortreal()
        );
    }
    assert_eq!(
        eval_sv(&scope, "$bitstoshortreal(32'h3f800000)").as_real(),
        Some(1.0)
    );
    assert!(eval_sv(&scope, "$bitstoshortreal(32'bx)").is_unknown());
}

#[test]
fn bits_requires_a_bit_stream_type() {
    let scope = scope_of_sv("real r;");
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "$bits(r)", &mut diagnostics).is_none());
    assert!(diagnostics
        .messages()
        .iter()
        .any(|msg| msg.contains("bit-stream") && msg.contains("real")));
}

/// `$bits` of a net or a variable is the width of its declared type: the
/// operand is typed and not evaluated (IEEE 1800-2017 §11.2.1, §20.6.2),
/// alone, selected, concatenated, an unpacked array and an integer atom type.
#[test]
fn bits_of_a_net_or_a_variable_reads_the_declared_type() {
    let scope = scope_of_sv(
        "parameter W = 8; wire [7:0] n; logic [4:0] v; wire [W-1:0] wide; \
         wire [3:0] a [0:2]; wire scalar; int i; byte b; time t; longint l;",
    );
    for (expression, bits) in [
        ("$bits(n)", 8),
        ("$bits(v)", 5),
        ("$bits(wide)", 8),
        ("$bits(n[3:1])", 3),
        ("$bits({n, v})", 13),
        ("$bits(n + v)", 8),
        ("$bits(a)", 12),
        ("$bits(a[1])", 4),
        ("$bits(scalar)", 1),
        ("$bits(i)", 32),
        ("$bits(b)", 8),
        ("$bits(t)", 64),
        ("$bits(l)", 64),
    ] {
        assert!(typed_sv(&scope, expression).is_integral(), "{expression}");
        assert_eq!(
            eval_sv(&scope, expression).to_i128(),
            Some(bits),
            "{expression}"
        );
    }
    assert_eq!(eval_sv(&scope, "$bits(n) * 2").to_i128(), Some(16));
    // The value of a net or a variable is not a constant expression.
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "v", &mut diagnostics).is_none());
    assert!(!diagnostics.errors().is_empty(), "{:?}", diagnostics.all());
}

/// `$bits` of a value of the string type gives 8 for each of its
/// characters (IEEE 1800-2017 §20.6, §6.16): the type `string` has no size
/// of its own, so the value is read, of a parameter, of a concatenation,
/// of the result of a method, and of an argument or a local of a constant
/// function. A string literal is the integral constant it stands for. A
/// string of no value gives the type `int` alone, and the type `string`
/// is still refused.
#[test]
fn bits_of_a_string_value_count_its_characters() {
    let scope = scope_of_sv(
        "localparam string S = \"ab\"; localparam string E = \"\"; localparam string Long = \"The quick brown fox\"; \
         string v; \
         function automatic int bf_argument(input string s); return $bits(s); endfunction \
         function automatic int bf_local(); string t = \"abcd\"; return $bits(t); endfunction \
         function automatic int bf_grow(input string s); string t; t = s; t = {t, \"c\"}; return $bits(t); endfunction",
    );
    for (text, bits) in [
        ("$bits(S)", 16),
        ("$bits(E)", 0),
        ("$bits(Long)", 152),
        ("$bits({S, \"c\"})", 24),
        ("$bits(S.toupper())", 16),
        ("$bits(S.substr(1, 1))", 8),
        ("$bits(\"ab\")", 16),
        ("bf_argument(S)", 16),
        ("bf_argument(E)", 0),
        ("bf_local()", 32),
        ("bf_grow(E)", 8),
        ("bf_grow(Long)", 160),
    ] {
        assert_eq!(typed_sv(&scope, text), DataType::int(), "{text}");
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(bits), "{text}");
    }
    assert_eq!(eval_sv(&scope, "$bits(S) + $bits(E)").to_i128(), Some(16));
    assert_eq!(
        eval_sv(&scope, "$bits(S) == 8 * S.len()").to_i128(),
        Some(1)
    );
    // A string of no value has no size: the call is of type `int` with no
    // value, a variable's initializer type-checks, and a constant
    // expression may not read the variable.
    assert_eq!(typed_sv(&scope, "$bits(v)"), DataType::int());
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "$bits(v)", &mut diagnostics).is_none());
    assert!(diagnostics.unsupported_constructs().is_empty());
    assert!(
        diagnostics
            .messages()
            .iter()
            .any(|message| message.contains("`v` is a variable")),
        "{:?}",
        diagnostics.messages()
    );
    let scope = scope_of_sv("string v; int n = $bits(v); wire [7:0] w = $bits(v);");
    // The type `string` has no size of its own, by its keyword, through a
    // typedef or written as a type reference.
    for call in ["$bits(string)", "$bits(type(v))"] {
        let mut diagnostics = Diagnostics::new();
        assert!(eval_sv_diags(&scope, call, &mut diagnostics).is_none());
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains("bit-stream") && message.contains("string")),
            "{call}: {:?}",
            diagnostics.messages()
        );
    }
    let scope = scope_of_sv("typedef string s_t; localparam s_t T = \"abcd\";");
    assert_eq!(eval_sv(&scope, "$bits(T)").to_i128(), Some(32));
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "$bits(s_t)", &mut diagnostics).is_none());
    assert!(
        diagnostics
            .messages()
            .iter()
            .any(|message| message.contains("bit-stream")),
        "{:?}",
        diagnostics.messages()
    );
}

/// A system function that is not a constant one still has a type, so a
/// variable or net initializer that calls it type-checks (IEEE 1800-2017
/// §20.15, §20.3); only a constant context reports it.
#[test]
fn non_constant_system_functions_have_types() {
    let scope = scope_of_sv("logic [7:0] v;");
    for (call, ty) in [
        ("$random", DataType::int()),
        ("$urandom", DataType::vector(32, Sign::Unsigned)),
        ("$time", DataType::time()),
        ("$realtime", DataType::realtime()),
        ("$fopen(\"x\")", DataType::int()),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(typed_sv_diags(&scope, call, &mut diagnostics), ty, "{call}");
        assert!(
            diagnostics.messages().is_empty(),
            "{call}: {:?}",
            diagnostics.messages()
        );
    }
    let mut diagnostics = Diagnostics::new();
    typed_sv_diags(&scope, "v + $random", &mut diagnostics);
    assert!(diagnostics.messages().is_empty());
    // A constant context still reports it.
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "$random", &mut diagnostics).is_none());
    assert!(diagnostics
        .messages()
        .iter()
        .any(|msg| msg.contains("not a constant system function")));
    // The declarations of the review build with no diagnostic.
    let scope = scope_of_sv("logic [31:0] r = $random; wire [63:0] t = $time;");
    assert!(scope.get("r").is_some() && scope.get("t").is_some());
}

/// `$bits` and the array query functions take a built-in type keyword as
/// well as an expression or a typedef name (IEEE 1800-2017 §20.6.2, §20.7).
#[test]
fn bits_and_array_queries_take_a_type_keyword() {
    let scope = scope_of_sv("");
    for (call, bits) in [
        ("$bits(int)", 32),
        ("$bits(logic)", 1),
        ("$bits(byte)", 8),
        ("$bits(logic [3:0])", 4),
        ("$bits(bit [15:0])", 16),
        ("$size(int)", 32),
        ("$dimensions(int)", 1),
        ("$size(byte)", 8),
        ("$size(shortint)", 16),
        ("$size(longint)", 64),
        ("$size(integer)", 32),
        ("$size(time)", 64),
        ("$left(logic [3:0])", 3),
    ] {
        let mut diagnostics = Diagnostics::new();
        let value = eval_sv_diags(&scope, call, &mut diagnostics);
        assert!(
            diagnostics.messages().is_empty(),
            "{call}: {:?}",
            diagnostics.messages()
        );
        assert_eq!(value.and_then(|v| v.to_i128()), Some(bits), "{call}");
    }
}

/// The errors that declaring `declarations` in a module reports.
fn declaration_errors(declarations: &str) -> Vec<String> {
    let source = format!("module m; {declarations} endmodule");
    let parse = Language::SystemVerilog.parse(&source);
    assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for node in common::module_items(&parse) {
        scope.add_item(&node, &mut diagnostics);
    }
    diagnostics.messages().to_vec()
}

#[test]
fn conditional_of_one_enum_type_keeps_the_enum_in_patterns() {
    let enumeration = "typedef enum logic [1:0] { RED, BLUE } color_t;";
    let scope = scope_of_sv(&format!(
        "{enumeration} localparam color_t A[1] = '{{1'b1 ? BLUE : RED}};"
    ));
    assert_eq!(eval_sv(&scope, "A[0]").to_u128(), Some(1));
    for declaration in [
        "int n; color_t C[1] = '{n ? BLUE : RED};",
        "typedef struct { color_t c; } s_t; int n; s_t S = '{n ? BLUE : RED};",
    ] {
        let errors = declaration_errors(&format!("{enumeration} {declaration}"));
        assert!(errors.is_empty(), "{declaration}: {errors:?}");
    }
    let errors = declaration_errors(&format!(
        "{enumeration} localparam color_t A[1] = '{{1'b1 ? 2'd1 : 2'd0}};"
    ));
    assert_eq!(errors.len(), 1, "{errors:?}");
}

#[test]
fn chandle_elements_are_checked_in_variable_initializers() {
    assert_eq!(declaration_errors("chandle A[1] = '{1};").len(), 1);
    assert_eq!(
        declaration_errors("localparam chandle A[1] = '{1};").len(),
        1
    );
    assert_eq!(
        declaration_errors("typedef struct { chandle h; } s_t; s_t S = '{1};").len(),
        1
    );
    assert!(declaration_errors("chandle h; chandle A[1] = '{h};").is_empty());
}

#[test]
fn positional_patterns_diagnose_implicit_real_to_string_conversion() {
    for (declarations, name, offending) in [
        ("localparam string A[1] = '{2.5};", "A", "2.5"),
        ("real r; string A[1] = '{r};", "A", "r"),
        (
            "typedef struct { string s; } text_t; localparam text_t S = '{2.5};",
            "S",
            "2.5",
        ),
    ] {
        let parse = Language::SystemVerilog.parse(&format!("module m; {declarations} endmodule"));
        assert!(parse.is_ok(), "{}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let [error] = diagnostics.errors() else {
            panic!("{declarations}: {:?}", diagnostics.all());
        };
        let (start, end) = error.range.as_usize();
        assert_eq!(&parse.source()[start..end], offending);
        assert!(error
            .message
            .contains("assignment pattern has type `string`"));
        if declarations.contains("localparam") {
            assert!(scope.get(name).is_none());
        }
    }
    let scope = scope_of_sv("localparam string A[2] = '{\"text\", 8'h41};");
    assert_eq!(eval_sv(&scope, "A[0]"), Value::Str(b"text".to_vec()));
    assert_eq!(eval_sv(&scope, "A[1]"), Value::Str(b"A".to_vec()));
}

#[test]
fn casting_an_aggregate_is_reported() {
    let scope = scope_of_sv("typedef logic [15:0] word_t; localparam byte A[2] = '{8'h12, 8'h34};");
    let mut diagnostics = Diagnostics::new();
    assert_eq!(eval_sv_diags(&scope, "word_t'(A)", &mut diagnostics), None);
    assert!(!diagnostics.messages().is_empty());
}

#[test]
fn struct_member_defaults_are_reported() {
    let errors = declaration_errors("typedef struct { int i = 9; } field_t;");
    assert_eq!(errors.len(), 1, "{errors:?}");
}

/// A count past what the bits of a string can hold is over the widest value
/// as a count just past it is, and is no overflow.
#[test]
fn a_string_replication_count_past_every_width_is_reported_not_overflowed() {
    let scope = scope_of_sv("localparam string E = \"e\";");
    for text in [
        "{128'h7fff_ffff_ffff_ffff_ffff_ffff_ffff_ffff{E}}",
        "{128'h2000_0000_0000_0000_0000_0000_0000_0000{E}}",
    ] {
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, text, &mut diagnostics).is_none(),
            "{text}"
        );
        let [error] = diagnostics.errors() else {
            panic!("{text}: {:?}", diagnostics.all())
        };
        assert!(
            error.message.starts_with("the replication would be "),
            "{text}: {}",
            error.message
        );
    }
}

/// An integral operand converted to a string is aligned at bit zero: a
/// short group of bits is the high end of the first byte (§6.16).
#[test]
fn a_partial_byte_of_an_integral_operand_is_padded_at_the_high_end() {
    let scope = scope_of_sv("localparam string E = \"\"; localparam string T = 9'h041;");
    for text in ["{E, 9'h041}", "{E, 12'h041}", "T"] {
        let value = eval_sv(&scope, text);
        assert_eq!(value.as_str(), Some("A"), "{text}");
    }
    assert_eq!(eval_sv(&scope, "{E, 13'h1041}").as_str(), Some("\u{10}A"));
}

/// A string replication takes a count that is not constant and is typed
/// `string` without a value; a packed one still needs a constant count.
#[test]
fn a_string_replication_with_a_runtime_count_is_typed_without_a_value() {
    let scope = scope_of_sv(
        "int n; string v; localparam N = 2; localparam logic [3:0] V = 4'b1010; \
         function automatic int k(); return 3; endfunction \
         function automatic int copies(); return $urandom(); endfunction \
         function automatic int with_default(int i = $urandom()); return i; endfunction \
         function automatic int bad(); return missing; endfunction \
         function automatic int bad_width(); return V[0 +: $time()]; endfunction",
    );
    for text in [
        "{n{v}}",
        "{n{\"Q\"}}",
        "{n+1{\"Q\", (\"R\")}}",
        "{$urandom(){\"Q\"}}",
        "{copies(){\"Q\"}}",
        "{copies()+1{\"Q\", \"R\"}}",
        "{with_default(){\"Q\"}}",
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, text, &mut diagnostics),
            DataType::String,
            "{text}"
        );
        assert!(diagnostics.is_empty(), "{text}: {:?}", diagnostics.all());
    }
    for (text, width) in [("{N{\"Q\"}}", 16), ("{k(){\"Q\"}}", 24)] {
        assert_eq!(
            typed_sv(&scope, text),
            DataType::vector(width, Sign::Unsigned)
        );
    }
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_sv_diags(&scope, "{n{8'h41}}", &mut diagnostics),
        DataType::Error
    );
    assert!(diagnostics.errors()[0]
        .message
        .contains("`n` is a variable"));
    for (text, message) in [
        ("{copies(1){\"Q\"}}", "argument"),
        ("{bad(){\"Q\"}}", "missing"),
        ("{bad_width(){\"Q\"}}", "not a constant system function"),
        ("{$realtime(){\"Q\"}}", "not an integer"),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, text, &mut diagnostics),
            DataType::Error,
            "{text}"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|error| error.contains(message)),
            "{text}: {diagnostics:?}"
        );
    }
    one_error_at(
        "function automatic int packed_count(int n); return {n{8'h41}}; endfunction localparam T = packed_count(2);",
        "n",
        "is a variable",
    );
    one_error_at("int n; localparam T = {n{\"Q\"}};", "n", "is a variable");
    one_error_at(
        "function automatic int copies(); return $urandom(); endfunction localparam T = {copies(){\"Q\"}};",
        "$urandom()",
        "not a constant system function",
    );
}

#[test]
fn a_string_replication_count_is_checked_before_building_the_string() {
    let decl = "localparam string S = \"X\";";
    for count in [
        "128'h8000_0000_0000_0000_0000_0000_0000_0000",
        "129'h1_0000_0000_0000_0000_0000_0000_0000_0000",
    ] {
        let expr = format!("{{{count}{{S}}}}");
        one_error_at(
            &format!("{decl} localparam T = {expr};"),
            &expr,
            "the replication would be",
        );
    }
    for count in ["1'bx", "1'bz"] {
        one_error_at(
            &format!("{decl} localparam T = {{{count}{{S}}}};"),
            count,
            "x or z",
        );
    }
}

#[test]
fn a_string_replication_can_produce_an_empty_string() {
    let scope = scope_of_sv(
        "localparam string S = \"X\"; localparam T = {0{S}}; localparam U = {129'd2{S}}; \
         localparam string E = \"\"; localparam V = {129'h1_0000_0000_0000_0000_0000_0000_0000_0000{E}}; \
         function automatic int copies(int n, string s); string t = {n{s}}; return t.len(); endfunction \
         function automatic int letters(int n, string expected); string t = {n{\"Q\"}}; return t == expected; endfunction",
    );
    assert_eq!(eval_sv(&scope, "T").as_str(), Some(""));
    assert_eq!(eval_sv(&scope, "U").as_str(), Some("XX"));
    assert_eq!(eval_sv(&scope, "V").as_str(), Some(""));
    assert_eq!(eval_sv(&scope, "copies(0, S)").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "copies(1, S)").to_i128(), Some(1));
    assert_eq!(eval_sv(&scope, "letters(3, \"QQQ\")").to_i128(), Some(1));
    assert_eq!(eval_sv(&scope, "letters(0, \"\")").to_i128(), Some(1));
}

/// A relational comparison of two strings reads their lexicographic order
/// (IEEE 1800-2017 §6.16, §11.4.4): at the first byte where they differ the
/// smaller byte is less, and a string that is a prefix of the other is
/// less. A string literal beside a string is a string, and a byte of it
/// that is 0 gives no character. The result is a two-state `bit`.
/// Icarus Verilog 13.0 compares the characters as
/// vectors of one width, and reads `"ab" < "b"` as 0; Verilator 5.054 and
/// the standard read 1.
#[test]
fn strings_compare_in_lexicographic_order() {
    let scope = scope_of_sv(
        "localparam string S = \"ab\"; localparam string T = \"abc\"; localparam string U = \"ho\"; \
         localparam string E = \"\"; localparam string Same = \"ab\"; localparam string Big = \"B\"; \
         localparam string Low = \"a \"; localparam string Inner = \"a\\0b\"; localparam R = S < \"b\";",
    );
    let one_bit = DataType::bit();
    for (text, expected) in [
        ("S < U", true),
        ("S <= U", true),
        ("U > S", true),
        ("U >= S", true),
        ("U < S", false),
        ("S > U", false),
        ("S >= U", false),
        ("U <= S", false),
        // A prefix is less.
        ("S < T", true),
        ("S <= T", true),
        ("T > S", true),
        ("T >= S", true),
        ("T < S", false),
        ("T <= S", false),
        ("S > T", false),
        ("S >= T", false),
        ("S < \"abc\"", true),
        ("\"abc\" <= S", false),
        // Equal strings.
        ("S < Same", false),
        ("S <= Same", true),
        ("S > Same", false),
        ("S >= Same", true),
        ("Same <= S", true),
        ("S <= \"ab\"", true),
        // The order of the bytes: `B` is less than `a`, and a space than
        // `b`.
        ("Big < S", true),
        ("S > Big", true),
        ("S > \"B\"", true),
        ("Low < S", true),
        ("S < \"a \"", false),
        ("S > \"a \"", true),
        ("S < \"b\"", true),
        ("\"b\" > S", true),
        // The empty string is less than any other.
        ("E < S", true),
        ("S > E", true),
        ("S < E", false),
        ("E >= S", false),
        ("E < E", false),
        ("E <= E", true),
        ("E >= E", true),
        ("E > E", false),
        ("E < \"\"", false),
        ("\"\" < S", true),
        // A byte of a literal that is 0 gives no character.
        ("S < \"ab\\0\"", false),
        ("S <= \"ab\\0\"", true),
        ("\"a\\0\" < S", true),
        ("S < \"b\\0\"", true),
        ("Inner <= Same", true),
        ("Inner < Same", false),
        // A literal in parentheses is a string beside a string.
        ("(\"c\") >= S", true),
        ("(S) < (U)", true),
    ] {
        assert_eq!(typed_sv(&scope, text), one_bit, "{text}");
        assert_eq!(eval_sv(&scope, text), bit_value(expected), "{text}");
    }
    // One bit, as a parameter with no written type shows, and an operand
    // of the logical operators.
    assert_eq!(eval_sv(&scope, "$bits(R)").to_i128(), Some(1));
    for (text, expected) in [
        ("type(R) == type(bit)", true),
        ("type(S < T) == type(bit)", true),
        ("type(S < T) == type(logic)", false),
    ] {
        assert_eq!(eval_sv(&scope, text), bit_value(expected), "{text}");
    }
    assert_eq!(eval_sv(&scope, "(S < U) && (U > T)"), bit_value(true));
    assert_eq!(eval_sv(&scope, "(U < S) || (E < S)"), bit_value(true));
    // Two literals alone are the unsigned constants they stand for (IEEE
    // 1364-2005 §2.6.1), compared as vectors: `16'h6162` is not less than
    // `8'h0062`.
    assert_eq!(eval_sv(&scope, "\"ab\" < \"b\""), bit_value(false));
    assert_eq!(eval_sv(&scope, "\"Ab\" < \"aB\""), bit_value(true));
    assert_eq!(eval_sv(&scope, "\"ab\" < \"abd\""), bit_value(true));
}

/// Table 6-9 permits ordering two string expressions or a string
/// expression with a string literal. Numeric operands require conversion
/// to string before ordering. The existing string equality rule still
/// accepts integral operands.
#[test]
fn string_ordering_requires_strings_or_string_literals() {
    let scope = scope_of_sv(
        "localparam string S = \"ab\"; localparam int N = 99; int n; real r; string v;",
    );
    for operator in ["<", "<=", ">", ">="] {
        for other in ["8'h63", "65", "N", "n", "1.5", "r"] {
            for text in [
                format!("S {operator} {other}"),
                format!("{other} {operator} S"),
            ] {
                let mut diagnostics = Diagnostics::new();
                assert_eq!(
                    typed_sv_diags(&scope, &text, &mut diagnostics),
                    DataType::Error,
                    "{text}"
                );
                assert!(diagnostics.unsupported_constructs().is_empty(), "{text}");
                let [error] = diagnostics.errors() else {
                    panic!("{text}: {diagnostics:?}")
                };
                assert!(
                    error.message.contains("needs integral or real operands"),
                    "{text}"
                );
            }
        }
        for text in [format!("S {operator} v"), format!("v {operator} \"b\"")] {
            assert_eq!(typed_sv(&scope, &text), DataType::bit(), "{text}");
            assert_eq!(
                eval_sv(&scope, &format!("type({text}) == type(bit)")),
                bit_value(true),
                "{text}"
            );
        }
    }
    for (text, expected) in [
        ("S < string'(8'h63)", true),
        ("string'(8'h63) > S", true),
        ("S <= string'(32'h616200)", true),
        ("S == 16'h6162", true),
        ("8'h63 != S", true),
    ] {
        assert_eq!(eval_sv(&scope, text), bit_value(expected), "{text}");
    }

    for expr in ["a < 8'h63", "8'h63 > a", "a <= n", "n >= a"] {
        one_error_at(
            &format!("function automatic bit f(input string a, input int n); return {expr}; endfunction localparam T = f(\"ab\", 99);"),
            expr,
            "needs integral or real operands",
        );
    }
}

/// The case equalities `===` and `!==` and the wildcard equalities `==?`
/// and `!=?` take integral operands (IEEE 1800-2017 §11.4.5, §11.4.6): two
/// strings are an error at the comparison, as two reals are, and not a
/// comparison of strings.
#[test]
fn the_case_and_wildcard_equalities_take_no_strings() {
    let scope = scope_of_sv("localparam string S = \"hi\"; localparam string U = \"ho\";");
    for operator in ["===", "!==", "==?", "!=?"] {
        let mut diagnostics = Diagnostics::new();
        let text = format!("S {operator} U");
        assert_eq!(
            typed_sv_diags(&scope, &text, &mut diagnostics),
            DataType::Error,
            "{text}"
        );
        assert!(diagnostics.unsupported_constructs().is_empty(), "{text}");
        let [error] = diagnostics.errors() else {
            panic!("{text}: {diagnostics:?}")
        };
        assert_eq!(
            error.message,
            format!("`{operator}` needs integral or real operands, not `string` and `string`")
        );
    }
}

/// A relational comparison of strings in a constant function (IEEE
/// 1800-2017 §6.16, §13.4): of two arguments, of a local and an argument,
/// of an element of an array of strings and of a member of a struct, in a
/// loop that counts the strings less than one, and in a branch that keeps
/// the least of three.
#[test]
fn strings_compare_in_a_constant_function() {
    let scope = scope_of_sv(
        "localparam string S = \"ab\"; localparam string E = \"\"; \
         typedef struct { string name; int n; } item_t; \
         function automatic int sr_less(input string a, input string b); return a < b; endfunction \
         function automatic int sr_order(input string a, input string b); \
         return (a < b) * 100 + (a <= b) * 10 + (a > b); endfunction \
         function automatic int sr_local(input string a); string t = \"b\"; return t > a; endfunction \
         function automatic int sr_least(input string a, input string b, input string c); \
         string m = a; if (b < m) m = b; if (m > c) m = c; return m.len(); endfunction \
         function automatic int sr_loop(); string names[3] = '{\"pear\", \"fig\", \"apple\"}; int i; int n = 0; \
         for (i = 0; i < 3; i++) if (names[i] < \"grape\") n++; return n; endfunction \
         function automatic int sr_member(); item_t it; it.name = \"b\"; return it.name >= \"b\"; endfunction \
         function automatic int sr_element(); string names[2]; names[0] = \"ab\"; names[1] = \"abc\"; \
         return names[0] < names[1]; endfunction \
         function automatic int sr_literal(input string a); return a < \"b\"; endfunction \
         function automatic int sr_converted(input string a); return a < string'(8'h63); endfunction \
         function automatic int sr_grow(input string a); string s; s = a; s = {s, \"c\"}; \
         return s >= \"abc\"; endfunction",
    );
    for (call, expected) in [
        ("sr_less(S, \"b\")", 1),
        ("sr_less(\"b\", S)", 0),
        ("sr_less(E, S)", 1),
        ("sr_less(S, S)", 0),
        ("sr_less(S, \"abc\")", 1),
        ("sr_order(S, S)", 10),
        ("sr_order(S, \"abc\")", 110),
        ("sr_order(\"abc\", S)", 1),
        ("sr_local(\"a\")", 1),
        ("sr_local(\"b\")", 0),
        ("sr_local(\"c\")", 0),
        ("sr_least(\"pear\", \"fig\", \"apple\")", 5),
        ("sr_least(\"b\", \"b\", \"b\")", 1),
        ("sr_least(E, \"a\", \"b\")", 0),
        ("sr_loop()", 2),
        ("sr_member()", 1),
        ("sr_element()", 1),
        ("sr_literal(S)", 1),
        ("sr_converted(S)", 1),
        ("sr_grow(S)", 1),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
        assert_eq!(typed_sv(&scope, call), DataType::int(), "{call}");
    }
}

/// A `case` of a constant function whose selector, or one of the
/// expressions of its arms, is of the string type compares the selector
/// with them in order and runs the first arm that matches (IEEE 1800-2017
/// §12.5, §13.4): by their characters as `==` compares them (§6.16), an
/// integral expression taking the conversion an assignment to a string
/// makes. With no arm that matches and no `default`, the statement after
/// the `case` runs. A string has no bit to treat as a don't-care, so
/// `casez` and `casex` read as `case`.
#[test]
fn a_case_selects_by_a_string_in_a_constant_function() {
    let scope = scope_of_sv(
        "localparam string S = \"ab\"; localparam string E = \"\"; \
         typedef struct { string name; int n; } sc_item_t; \
         function automatic int sc_arm(input string s); \
         case (s) \"ab\": return 1; \"c\", \"d\": return 2; S: return 3; default: return 0; endcase endfunction \
         function automatic int sc_default(input string s); case (s) \"zz\": return 1; default: return 9; endcase endfunction \
         function automatic int sc_fall(input string s); case (s) \"zz\": return 1; endcase return 7; endfunction \
         function automatic int sc_local(); string t = \"c\"; case (t) \"ab\": return 1; \"c\": return 2; default: return 0; endcase endfunction \
         function automatic int sc_literal(); case (\"ab\") S: return 1; default: return 0; endcase endfunction \
         function automatic int sc_integral(input string s); case (s) 8'h62: return 2; \"ab\": return 1; default: return 0; endcase endfunction \
         function automatic int sc_number(input int x); case (x) S: return 5; \"a\": return 1; default: return 0; endcase endfunction \
         function automatic int sc_casez(input string s); casez (s) \"ab\": return 1; \"c\": return 2; default: return 0; endcase endfunction \
         function automatic int sc_casex(input string s); casex (s) \"ab\": return 1; \"c\": return 2; default: return 0; endcase endfunction \
         function automatic int sc_member(input string s); sc_item_t it; it.name = s; case (it.name) \"ab\": return 1; default: return 0; endcase endfunction \
         function automatic int sc_loop(); string names[2]; int i; int n; names[0] = \"ab\"; names[1] = \"cd\"; n = 0; \
         for (i = 0; i < 2; i++) begin case (names[i]) \"ab\": n++; \"cd\": n += 10; endcase end return n; endfunction \
         function automatic int sc_concat(input string s); case ({s, \"c\"}) \"abc\": return 1; default: return 0; endcase endfunction \
         function automatic int sc_nested(input string s); case (s) \"ab\": begin case (s) \"zz\": return 9; default: return 1; endcase end \
         default: return 0; endcase endfunction \
         function automatic int sc_empty(input string s); case (s) E: return 1; \"\": return 2; default: return 0; endcase endfunction",
    );
    for (call, expected) in [
        ("sc_arm(\"ab\")", 1),
        ("sc_arm(\"c\")", 2),
        ("sc_arm(\"d\")", 2),
        ("sc_arm(S)", 1),
        ("sc_arm(\"x\")", 0),
        ("sc_default(\"zz\")", 1),
        ("sc_default(\"q\")", 9),
        ("sc_fall(\"zz\")", 1),
        ("sc_fall(\"q\")", 7),
        ("sc_local()", 2),
        ("sc_literal()", 1),
        ("sc_integral(\"b\")", 2),
        ("sc_integral(\"ab\")", 1),
        ("sc_integral(\"x\")", 0),
        ("sc_number(97)", 1),
        ("sc_number(16'h6162)", 5),
        ("sc_number(24'h006162)", 5),
        ("sc_number(5)", 0),
        ("sc_casez(\"ab\")", 1),
        ("sc_casez(\"c\")", 2),
        ("sc_casez(\"x\")", 0),
        ("sc_casex(\"ab\")", 1),
        ("sc_casex(\"c\")", 2),
        ("sc_casex(\"x\")", 0),
        ("sc_member(\"ab\")", 1),
        ("sc_member(\"aa\")", 0),
        ("sc_loop()", 11),
        ("sc_concat(\"ab\")", 1),
        ("sc_concat(\"x\")", 0),
        ("sc_nested(\"ab\")", 1),
        ("sc_nested(\"zz\")", 0),
        ("sc_empty(\"\")", 1),
        ("sc_empty(\"a\")", 0),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
        assert_eq!(typed_sv(&scope, call), DataType::int(), "{call}");
    }
}

/// Every expression of the arms of a `case` is typed before the selector
/// is read, so an arm the selector does not reach is an error too. Beside
/// a string, the comparison is the `==` of two strings or of a string and
/// an integral value, so an arm or a selector of another type is an error
/// at it (IEEE 1800-2017 §12.5, §6.16).
#[test]
fn a_string_case_reports_the_arm_that_cannot_compare() {
    let arm = "an arm of a `case` beside a string shall be a string or an integral value";
    for (body, operand) in [
        (
            "case (s) \"ab\": return 1; 1.5: return 2; default: return 0; endcase",
            "1.5",
        ),
        ("case (s) 1.5: return 1; default: return 0; endcase", "1.5"),
        ("case (s) A: return 1; default: return 0; endcase", "A"),
        (
            "case (\"ab\") S: return 1; 1.5: return 2; default: return 0; endcase",
            "1.5",
        ),
    ] {
        one_error_at(
            &format!(
                "localparam string S = \"ab\"; localparam int A[2] = '{{1, 2}}; \
                 function automatic int f(input string s); {body} endfunction localparam P = f(\"ab\");"
            ),
            operand,
            arm,
        );
    }
    // A selector of another type is reported before any arm is read.
    let selector = "the selector of a `case` shall be integral";
    one_error_at(
        "localparam string S = \"ab\"; function automatic int f(input real x); case (x) S: return 1; default: return 0; endcase endfunction \
         localparam P = f(1.5);",
        "x",
        selector,
    );
    one_error_at(
        "localparam string S = \"ab\"; localparam int A[2] = '{1, 2}; \
         function automatic int f(); case (A) \"ab\": return 1; S: return 2; default: return 0; endcase endfunction localparam P = f();",
        "A",
        selector,
    );
}

#[test]
fn case_rejects_a_type_name_before_selecting_an_arm() {
    for argument in [r#""ok""#, r#""other""#] {
        one_error_at(
            &format!(
                r#"typedef string text_t;
                   function automatic int f(input string s);
                     case (s) "ok": return 7; text_t: return 1; default: return 0; endcase
                   endfunction localparam P = f({argument});"#
            ),
            "text_t",
            "is a type, not a value",
        );
    }
    for (selector, arms, name) in [
        ("text_t", r#""ok": return 7;"#, "text_t"),
        ("0", "0: return 7; word_t: return 1;", "word_t"),
    ] {
        one_error_at(
            &format!(
                "typedef string text_t; typedef int word_t;
                 function automatic int f();
                   case ({selector}) {arms} default: return 0; endcase
                 endfunction localparam P = f();"
            ),
            name,
            "is a type, not a value",
        );
    }
}

/// A range in an arm of `case ... inside` (IEEE 1800-2017 §12.5.2) is not
/// read in a constant function yet. It is reported as unsupported at the
/// range, where it was passed over in silence and the arm it belongs to
/// never matched, with an integral selector and with a string one.
/// A `case ... inside` of a constant function compares the selector with
/// each arm as the `inside` operator compares a member of its list (IEEE
/// 1800-2017 §12.5.2, §11.4.13): a value by the wildcard equality, a range
/// `[low:high]` by its two bounds, and the first arm the selector is inside
/// runs. The bounds are constant expressions, a signed selector compares
/// signed, a reversed range is empty, and an arm whose comparison is
/// unknown is not one the selector is inside. With no arm that matches, the
/// `default` runs, else the statement after the `case`.
#[test]
fn a_case_inside_compares_each_arm_as_inside_does() {
    let scope = scope_of_sv(
        "localparam int L = 2, H = 4; \
         function automatic int ci_range(input int x); case (x) inside [1:3], 5: return 1; [6:9]: return 2; default: return 0; endcase endfunction \
         function automatic int ci_bounds(input int x); case (x) inside [L:H]: return 1; [H+1:L+6]: return 2; default: return 0; endcase endfunction \
         function automatic int ci_signed(input int x); case (x) inside [-5:-2]: return 1; [0:3]: return 2; default: return 0; endcase endfunction \
         function automatic int ci_empty(input int x); case (x) inside [3:1]: return 1; default: return 0; endcase endfunction \
         function automatic int ci_wild(input logic [2:0] x); case (x) inside 3'b1??: return 1; 3'b0?1: return 2; 3'b000: return 3; default: return 0; endcase endfunction \
         function automatic int ci_care(input logic [2:0] x); case (x) inside 3'b1x0: return 1; default: return 0; endcase endfunction \
         function automatic int ci_unknown(input int x); case (x) inside [0:1'bx]: return 1; [4:6]: return 2; default: return 0; endcase endfunction \
         function automatic int ci_fall(input int x); case (x) inside [7:9]: return 1; endcase return 3; endfunction \
         function automatic int ci_loop(); int n = 0; for (int i = 0; i < 10; i++) begin \
         case (i) inside [0:1]: n += 1; [2:3]: n += 10; 4: n += 100; default: n++; endcase end return n; endfunction \
         function automatic int ci_narrow(input int x); case (x) inside 8'h01: return 1; 7'h7e: return 2; 16'h0100: return 3; default: return 0; endcase endfunction \
         function automatic int ci_call(input int x); case (x + 1) inside [1:2]: return 1; default: return 0; endcase endfunction \
         function automatic int ci_string(input string s); case (s) inside [\"aa\":\"ac\"]: return 1; \"b\": return 2; default: return 0; endcase endfunction \
         function automatic int ci_local(); int v = 8; case (v) inside [7:9]: return 1; default: return 0; endcase endfunction",
    );
    for (call, expected) in [
        ("ci_range(0)", 0),
        ("ci_range(1)", 1),
        ("ci_range(3)", 1),
        ("ci_range(4)", 0),
        ("ci_range(5)", 1),
        ("ci_range(6)", 2),
        ("ci_range(9)", 2),
        ("ci_range(10)", 0),
        ("ci_bounds(1)", 0),
        ("ci_bounds(2)", 1),
        ("ci_bounds(4)", 1),
        ("ci_bounds(5)", 2),
        ("ci_bounds(8)", 2),
        ("ci_bounds(9)", 0),
        ("ci_signed(-3)", 1),
        ("ci_signed(-1)", 0),
        ("ci_signed(0)", 2),
        ("ci_signed(3)", 2),
        ("ci_signed(4)", 0),
        ("ci_empty(2)", 0),
        ("ci_empty(3)", 0),
        ("ci_wild(3'b101)", 1),
        ("ci_wild(3'b111)", 1),
        ("ci_wild(3'b001)", 2),
        ("ci_wild(3'b011)", 2),
        ("ci_wild(3'b000)", 3),
        ("ci_wild(3'b010)", 0),
        ("ci_care(3'b100)", 1),
        ("ci_care(3'b110)", 1),
        ("ci_care(3'b010)", 0),
        ("ci_unknown(0)", 0),
        ("ci_unknown(5)", 2),
        ("ci_fall(8)", 1),
        ("ci_fall(1)", 3),
        ("ci_loop()", 127),
        ("ci_narrow(1)", 1),
        ("ci_narrow(126)", 2),
        ("ci_narrow(256)", 3),
        ("ci_narrow(2)", 0),
        ("ci_call(0)", 1),
        ("ci_call(1)", 1),
        ("ci_call(2)", 0),
        ("ci_string(\"ab\")", 1),
        ("ci_string(\"b\")", 2),
        ("ci_string(\"d\")", 0),
        ("ci_local()", 1),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
        assert_eq!(typed_sv(&scope, call), DataType::int(), "{call}");
    }
}

/// Every arm of a `case ... inside` is typed before the selector is read,
/// and the arms after the one that runs are not read. A selector or an arm
/// of another type is an error at it, as an operand of `inside` is, and a
/// bound beside a string shall be a string, as the relational operators
/// require (IEEE 1800-2017 §12.5.2, §11.4.13, §6.16).
#[test]
fn a_case_inside_reports_what_cannot_compare() {
    let selector = "the selector of `case ... inside` shall be integral or a string";
    one_error_at(
        "function automatic int f(input real x); case (x) inside [1:2]: return 1; default: return 0; endcase endfunction \
         localparam P = f(1.5);",
        "x",
        selector,
    );
    one_error_at(
        "localparam int A[2] = '{1, 2}; function automatic int f(); case (A) inside [1:2]: return 1; default: return 0; endcase endfunction \
         localparam P = f();",
        "A",
        selector,
    );
    one_error_at(
        "function automatic int f(input int x); case (x) inside 1: return 1; 1.5: return 2; default: return 0; endcase endfunction \
         localparam P = f(1);",
        "1.5",
        "an operand of `inside` shall be integral",
    );
    one_error_at(
        "localparam string S = \"ab\"; localparam real A[2] = '{1.0, 2.0}; \
         function automatic int f(input string s); case (s) inside \"a\": return 1; A: return 2; default: return 0; endcase endfunction \
         localparam P = f(\"a\");",
        "A",
        "an operand of `inside` beside a string shall be a string or an integral value",
    );
    one_error_at(
        "localparam string S = \"ab\"; function automatic int f(input string s); case (s) inside [1:2]: return 1; default: return 0; endcase endfunction \
         localparam P = f(\"ab\");",
        "1",
        "needs integral or real operands",
    );
    // The arm after the one that runs is typed but not read.
    let scope = scope_of_sv(
        "function automatic int f(input int x); case (x) inside 1: return 1; [0:1/0]: return 2; default: return 0; endcase endfunction",
    );
    assert_eq!(eval_sv(&scope, "f(1)").to_i128(), Some(1));
}

#[test]
fn case_matches_in_a_constant_function_is_reported_at_the_keyword() {
    for (ty, arg, pattern) in [
        ("string", r#""ab""#, r#""ab" &&& 0"#),
        ("string", r#""ab""#, ".*"),
        ("int", "1", "1 &&& 0"),
    ] {
        let source = format!(
            "module m; function automatic int f(input {ty} s); \
             case (s) matches {pattern}: return 1; default: return 0; endcase \
             endfunction localparam P = f({arg}); endmodule"
        );
        one_unsupported_at(
            &source,
            "matches",
            "`case ... matches` in a constant function is not supported yet",
        );
    }
}

fn one_unsupported_at(source: &str, construct: &str, message: &str) {
    let parse = Language::SystemVerilog.parse(source);
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(
        diagnostics.errors().is_empty(),
        "{source}: {:?}",
        diagnostics.messages()
    );
    let unsupported = diagnostics.unsupported_constructs();
    assert_eq!(
        unsupported.len(),
        1,
        "{source}: {:?}",
        diagnostics.messages()
    );
    assert_eq!(unsupported[0].message, message, "{source}");
    let range = unsupported[0].range;
    assert_eq!(
        &source[range.start.as_usize()..range.end.as_usize()],
        construct,
        "{source}"
    );
}

#[test]
fn a_string_concatenation_or_replication_can_be_indexed_by_character() {
    let scope = scope_of_sv("localparam string S = \"ab\"; string v; int n; byte b;");
    let byte_type = typed_sv(&scope, "b");
    assert_eq!(typed_sv(&scope, "{v, \"Q\"}[n]"), byte_type);
    assert_eq!(typed_sv(&scope, "{n{\"Q\"}}[n]"), byte_type);
    for (text, expected) in [
        ("{S, \"Q\"}[0]", 97),
        ("{S, \"Q\"}[1]", 98),
        ("{S, 8'hff}[2]", -1),
        ("{2{S}}[2]", 97),
        ("{S, \"Q\"}[3]", 0),
        ("{2{S}}[-1]", 0),
        ("{0{S}}[0]", 0),
        ("{S, \"Q\"}[1'bx]", 0),
    ] {
        assert_eq!(typed_sv(&scope, text), byte_type, "{text}");
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    assert_eq!(eval_sv(&scope, "int'({S, 8'hff}[2])").to_i128(), Some(-1));
    one_error_at(
        "localparam string S = \"ab\"; localparam V = {2{S}}[1.5];",
        "1.5",
        "not an integer",
    );
    one_error_at(
        "localparam string S = \"ab\"; localparam V = {2{S}}[0+:1];",
        "[0+:1]",
        "`string` has no bits to select",
    );
}

/// A byte read from a string is a `byte` through every spelling: `getc`
/// (IEEE 1800-2017 §6.16.3), an index of a named string (§6.16, Table 6-9)
/// and the select after a concatenation or a replication of one; and `byte`
/// is signed (§6.11.1, Table 6-8). A byte at or above 0x80 reads negative,
/// and a wider type takes it extended with ones (§6.11.2). A byte below
/// 0x80 and an index outside the string read as they do of an unsigned
/// byte. Verilator 5.054 reads every spelling unsigned, which
/// `tests/typing_differential.rs::a_byte_of_a_string_is_signed_here_and_unsigned_in_verilator`
/// and `tests/typing_differential.rs::an_index_of_a_string_matches_verilator`
/// record. Elaboration reads an index of a named string in a parameter
/// initializer through this layer's evaluator:
/// `tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family`.
#[test]
fn a_byte_read_from_a_string_is_a_signed_byte_through_getc_and_an_index() {
    let scope = scope_of_sv(
        "localparam string S = \"ab\"; localparam string H = 24'h6162ff; localparam string A = 24'h6180fe; \
         localparam string X = \"\\377\"; string v; int n; \
         function automatic int sb_wide(input string s, input int i); int c; c = s.getc(i); return c; endfunction \
         function automatic int sb_narrow(input string s, input int i); byte c; c = s.getc(i); return c; endfunction",
    );
    let byte = vector(ElementType::Byte, Sign::Signed, &[]);
    for (text, expected) in [
        ("H.getc(2)", -1),
        ("X.getc(0)", -1),
        ("{S, 8'hff}[2]", -1),
        ("{2{H}}[5]", -1),
        ("H[2]", -1),
        ("X[0]", -1),
        ("A.getc(2)", -2),
        ("{S, 8'hfe}[2]", -2),
        ("A[2]", -2),
        ("A.getc(1)", -128),
        ("{S, 8'h80}[2]", -128),
        ("A[1]", -128),
        ("H.getc(0)", 97),
        ("{S, 8'hff}[0]", 97),
        ("H[0]", 97),
        ("H.getc(1)", 98),
        ("{S, 8'hff}[1]", 98),
        ("H[1]", 98),
        ("H.getc(3)", 0),
        ("{S, 8'hff}[3]", 0),
        ("H[3]", 0),
        ("H[-1]", 0),
    ] {
        assert_eq!(typed_sv(&scope, text), byte, "{text}");
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    for text in ["v.getc(n)", "{v, 8'hff}[n]", "{n{H}}[n]", "v[n]"] {
        assert_eq!(typed_sv(&scope, text), byte, "{text}");
    }
    for (text, expected) in [
        ("int'(H.getc(2))", -1),
        ("int'({S, 8'hff}[2])", -1),
        ("int'(H[2])", -1),
        ("A.getc(1) + 0", -128),
        ("A[1] + 0", -128),
        ("sb_wide(H, 2)", -1),
        ("sb_narrow(H, 2)", -1),
        ("sb_wide(A, 1)", -128),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    for text in ["H.getc(2)", "{S, 8'hff}[2]", "H[2]"] {
        assert_eq!(eval_sv(&scope, &format!("{text} < 0")), bit_value(true));
        assert_eq!(
            hex(&eval_in_sv(&scope, text, "logic [11:0] w")),
            "12'hfff",
            "{text}"
        );
        assert_eq!(
            eval_in_sv(&scope, text, "int unsigned u").to_u128(),
            Some(0xffff_ffff),
            "{text}"
        );
    }
}

// ---- dynamic arrays and queues (IEEE 1800-2017 §7.5, §7.10, §10.9) ---------------

/// The fixtures of the dynamic arrays and the queues: a constant of each
/// type from an assignment pattern, and the functions that read and write
/// their elements.
const COLLECTIONS: &str = r#"localparam int A[] = '{5, 6, 7};
           localparam int Q[$] = '{3, 4, 5};
           typedef struct { int q[$]; int z; } s_t;
           int pos;
           function automatic int pick(input int i); int d[] = '{5, 6, 7}; return d[i]; endfunction
           function automatic int write(input int i, input int v);
             int d[] = '{5, 6, 7}; d[i] = v; return d.size() * 1000 + d[1] * 100 + d[i];
           endfunction
           function automatic int bump();
             int d[] = '{1, 2}; d[1] += 5; d[0]++; d[1]++; return d[1] * 10 + d[0];
           endfunction
           function automatic int assigned(); int d[] = '{1, 2}; d = '{7, 8, 9}; return d.size() * 100 + d[2]; endfunction
           function automatic int from_fixed(); int a[2] = '{1, 2}; int d[]; d = a; return d.size() * 10 + d[1]; endfunction
           function automatic int copied(); int d[] = '{1, 2}; int e[]; e = d; e[0] = 9; return d[0] * 10 + e[0]; endfunction
           function automatic int to_queue(); int d[] = '{1, 2}; int q[$]; q = d; return q.size() * 100 + q[1] + q[3]; endfunction
           function automatic int arg(input int d[]); return d.size() * 100 + d[1]; endfunction
           function automatic int queue_arg(input int q[$]); return q.size() * 100 + q[2]; endfunction
           function automatic int member(); s_t s; s.q = '{4, 5}; s.q[1] = 8; return s.q.size() * 100 + s.q[1]; endfunction
           function automatic int still_read(); int d[]; d[3] = pos; return 1; endfunction"#;

/// A dynamic array and a queue hold a value (IEEE 1800-2017 §7.5.1,
/// §7.10.1, §10.9): a positional assignment pattern gives one as many
/// elements as it has values, each converted to the element type, with a
/// replication and a nested pattern as for a fixed-size array, and an
/// array of another kind gives it its elements (§7.6). An element is read
/// by its index from 0; one past the elements the array holds, a negative
/// one and one that is not known read the default value of the element
/// type. `size` gives the number of elements (§7.5.3, §7.10.2); it is no
/// method of a fixed-size array, which Verilator 5.054 rejects too. An
/// empty pattern gives no element, and a bounded queue holds elements up to
/// its bound as an index, keeping the first of any more (§7.10.3).
#[test]
fn dynamic_arrays_and_queues_have_values() {
    let scope = scope_of_sv(&format!(
        "{COLLECTIONS} \
         localparam int R[] = '{{3{{1, 2}}}}; localparam int M[$] = '{{2{{1, 2}}, 9}}; \
         localparam int E[] = '{{}}; localparam int F[$] = '{{}}; \
         localparam byte K[] = '{{300, -1}}; \
         typedef struct {{ int a; byte b; }} st_t; localparam st_t S[] = '{{'{{1, 2}}, '{{300, 3}}}}; \
         localparam string W[] = '{{\"a\", \"bc\"}}; \
         localparam int G[1:3] = '{{7, 8, 9}}; localparam int B[] = G; localparam int C[3] = A; \
         localparam int D[][2] = '{{'{{1, 2}}, '{{3, 4}}}}; \
         localparam int N[2][] = '{{'{{5}}, '{{6, 7}}}}; localparam int H[] = N[1]; \
         int v[]; int w[$]; int i;"
    ));

    for (text, expected) in [
        ("A.size()", 2 + 1),
        ("Q.size()", 3),
        ("E.size()", 0),
        ("F.size()", 0),
        ("R.size()", 6),
        ("M.size()", 5),
        ("S.size()", 2),
        ("W.size()", 2),
        ("B.size()", 3),
        ("D.size()", 2),
        ("N[1].size()", 2),
        ("H.size()", 2),
        ("A[0]", 5),
        ("A[2]", 7),
        ("A[3]", 0),
        ("A[-1]", 0),
        ("A[1'bx]", 0),
        ("Q[2]", 5),
        ("Q[3]", 0),
        ("R[5]", 2),
        ("R[6]", 0),
        ("M[4]", 9),
        ("E[0]", 0),
        ("K[0]", 44),
        ("K[1]", -1),
        ("S[1].a", 300),
        ("S[0].b", 2),
        ("S[5].a", 0),
        ("W[1].len()", 2),
        ("W[2].len()", 0),
        ("B[1]", 8),
        ("C[1]", 6),
        ("D[1][0]", 3),
        ("N[0][0]", 5),
        ("N[0][1]", 0),
        ("N[1][9]", 0),
        ("H[1]", 7),
        ("A[2] + Q[1] * 10", 47),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    // The type of an element and of `size` is read without a value too.
    assert_eq!(typed_sv(&scope, "v[i]"), DataType::int());
    assert_eq!(typed_sv(&scope, "w.size()"), DataType::int());
    assert_eq!(typed_sv(&scope, "v[i].foo()"), DataType::Error);

    // A keyed pattern is reported where it is written.
    for (declarations, construct, message) in [(
        "localparam int A[] = '{0: 1, default: 0};",
        "'{0: 1, default: 0}",
        "a keyed assignment pattern for a dynamic array or a queue",
    )] {
        let source = format!("module m;\n{declarations}\nendmodule\n");
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declarations}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let reported = diagnostics.all();
        assert_eq!(
            reported.len(),
            1,
            "{declarations}: {:?}",
            diagnostics.messages()
        );
        assert!(
            reported[0].message.contains(message),
            "{declarations}: {}",
            reported[0].message
        );
        let (start, end) = reported[0].range.as_usize();
        assert_eq!(
            &source[start..end],
            construct,
            "{declarations}: the range is not `{construct}`"
        );
        assert!(scope.get("A").is_none(), "{declarations}");
    }

    // `size` is no method of a fixed-size array: an error at its name.
    let source = "module m; function automatic int f(); int a[2]; return a.size(); endfunction \
                   localparam int R = f(); endmodule";
    let parse = Language::SystemVerilog.parse(source);
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(scope.get("R").is_none());
    let [error] = diagnostics.errors() else {
        panic!("{:?}", diagnostics.all());
    };
    assert!(
        error
            .message
            .contains("`size` is not a method of a value of type `int $ [0:1]`"),
        "{}",
        error.message
    );
    assert!(
        diagnostics.unsupported_constructs().is_empty(),
        "{:?}",
        diagnostics.all()
    );
}

/// Keyed entries charge each stored shortreal at its destination width,
/// including copies of a default and recursively matched type keys.
#[test]
fn keyed_patterns_charge_shortreals_at_their_stored_width() {
    let scope = scope_of_sv(
        "typedef shortreal samples_t[];
         typedef struct { samples_t samples; } rec_t;
         function automatic int named(); rec_t s = '{samples:'{16385{1.0}}}; return s.samples.size(); endfunction
         function automatic int default_member(); rec_t s = '{default:'{16385{1.0}}}; return s.samples.size(); endfunction
         function automatic int default_row(); shortreal s[1][] = '{default:'{16385{1.0}}}; return s[0].size(); endfunction
         function automatic int type_key(); rec_t s = '{samples_t:'{16385{1.0}}}; return s.samples.size(); endfunction
         function automatic int recursive_key(); rec_t s[1] = '{samples_t:'{16385{1.0}}}; return s[0].samples.size(); endfunction
         function automatic int copies(); shortreal s[2][] = '{default:'{16385{1.0}}}; return s[1].size(); endfunction",
    );
    for call in [
        "named()",
        "default_member()",
        "default_row()",
        "type_key()",
        "recursive_key()",
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(16385), "{call}");
    }
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "copies()", &mut diagnostics).is_none());
    assert_eq!(
        diagnostics.messages(),
        ["the constant would be 1048640 bits wide: the widest a value may be is 1048576"]
    );
}

/// A constant function reads and writes an element of a dynamic array or of
/// a queue of its own, of an argument it received and of a member of a
/// struct (IEEE 1800-2017 §13.4, §7.5.1, §7.10.1, §7.6): a write in range
/// gives the element its value in the element's type and keeps the other
/// elements, by a compound assignment and by `++` too; an index past the
/// elements the array holds, or a negative one, gives no element a value,
/// and the right-hand side is still read. A whole array is assigned from a
/// pattern, from a fixed-size array and between the two kinds, and a copy
/// does not share its elements.
/// A write through a part select of the element just past a queue's last
/// one appends it, and a `shortreal` or a bounded queue is charged at the
/// width it keeps (IEEE 1800-2017 §7.10.2, §7.10.3, §6.12).
#[test]
fn queue_appends_through_part_selects_and_charges_what_is_kept() {
    let scope = scope_of_sv(
        "function automatic int part_append();
           bit [7:0] q[$]; q[q.size()][3:0] = 4'd5; return 100 * q.size() + q[0];
         endfunction
         function automatic int part_compound();
           bit [7:0] q[$]; q[q.size()][3:0] += 4'd5; return 100 * q.size() + q[0];
         endfunction
         function automatic int part_full();
           bit [7:0] q[$:0] = '{1}; q[q.size()][3:0] = 4'd5; return 100 * q.size() + q[0];
         endfunction
         function automatic int shorts(); shortreal a[] = '{16385{1.0}}; return a.size(); endfunction
         function automatic int fixed_shorts(); shortreal a[16385] = '{16385{1.0}}; return int'(a[16384]); endfunction
         function automatic int capped(); bit [65535:0] q[$:1] = '{17{'0}}; return q.size(); endfunction",
    );
    for (text, expected) in [
        ("part_append()", 105),
        ("part_compound()", 105),
        ("part_full()", 101),
        ("shorts()", 16385),
        ("fixed_shorts()", 1),
        ("capped()", 2),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
}

#[test]
fn constant_functions_read_and_write_elements_of_dynamic_arrays_and_queues() {
    let scope = scope_of_sv(COLLECTIONS);
    for (text, expected) in [
        ("pick(1)", 6),
        ("pick(3)", 0),
        ("pick(-1)", 0),
        ("write(1, 9)", 3909),
        ("write(5, 9)", 3600),
        ("write(-1, 1)", 3600),
        ("bump()", 82),
        ("assigned()", 309),
        ("from_fixed()", 22),
        ("copied()", 19),
        ("to_queue()", 202),
        ("arg(A)", 306),
        ("queue_arg(Q)", 305),
        ("member()", 208),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    // The right-hand side is read through an index that names no element.
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "still_read()", &mut diagnostics).is_none());
    assert!(
        diagnostics
            .messages()
            .iter()
            .any(|message| message.contains("`pos`")),
        "{diagnostics:?}"
    );

    // The methods that write the arrays are read by
    // `methods_write_a_queue_and_a_dynamic_array_in_a_constant_function`.
}

/// A statement that calls a name that does not write a queue is not reported
/// as a writing method: `size` is read, and a name that is no method is an
/// error of the source, not a construct that is not read yet.
#[test]
fn a_statement_method_that_does_not_write_a_queue_is_not_reported_as_writing() {
    for statement in ["q.size();", "q.bogus();"] {
        let source = format!(
            "module m; function automatic int f(); int q[$]; {statement} return 1; endfunction \
             localparam int R = f(); endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            diagnostics
                .unsupported_constructs()
                .iter()
                .all(|unsupported| !unsupported.message.contains("which writes it")),
            "{source}: {:?}",
            diagnostics.all()
        );
    }
}

/// An element appended to a queue counts against the constant width limit
/// whatever its kind, as the same elements given by a pattern do.
#[test]
fn a_queue_append_counts_against_the_width_limit() {
    for declarations in [
        "typedef struct { bit [65535:0] payload; int field; } rec_t;
         function automatic int f(); rec_t q[$]; for (int i = 0; i < 16; i++) q[i].field = 1; return q.size(); endfunction",
        "function automatic int f(); int q[$]; for (int i = 0; i < 40000; i++) q[i] = i; return q.size(); endfunction",
        "function automatic int f(); logic [65535:0] q[$]; logic [65535:0] w = 'x; \
         for (int i = 0; i < 3000; i++) q[i] = w; return q.size(); endfunction",
    ] {
        let source = format!("module m; {declarations} localparam int R = f(); endmodule");
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(scope.get("R").and_then(Binding::value).is_none(), "{source}");
        assert!(
            diagnostics
                .errors()
                .iter()
                .any(|message| message.message.contains("the widest a value may be")),
            "{source}: {:?}",
            diagnostics.all()
        );
    }
}

/// A `foreach` over a dynamic array or a queue in a constant function runs
/// its body once for each element the array holds when the loop starts, the
/// loop variable taking 0 on (IEEE 1800-2017 §12.7.5): a local, an argument,
/// a member of a struct and a constant of the scope. An array that holds no
/// element runs the body not at all, and the body may write the elements.
#[test]
fn a_foreach_iterates_the_elements_of_a_dynamic_array_and_a_queue() {
    let scope = scope_of_sv(&format!(
        "{COLLECTIONS} localparam int E[] = '{{}}; \
         function automatic int total(input int a[]); int n = 0; foreach (a[i]) n += a[i] * (i + 1); return n; endfunction \
         function automatic int over_queue(input int q[$]); int n = 0; foreach (q[i]) n = n * 10 + q[i]; \
         return n * 100 + q.size(); endfunction \
         function automatic int none(input int a[]); int n = 7; foreach (a[i]) n++; return n; endfunction \
         function automatic int writes(); int d[] = '{{1, 2, 3}}; foreach (d[i]) d[i] *= i; \
         return d[0] * 100 + d[1] * 10 + d[2]; endfunction \
         function automatic int of_member(); s_t s; int n = 0; s.q = '{{4, 5}}; foreach (s.q[i]) n = n * 10 + s.q[i]; return n; endfunction \
         function automatic int of_constant(); int n = 0; foreach (A[i]) n += A[i]; return n; endfunction \
         function automatic int bounded(); int q[$:2] = '{{3, 4}}; int n = 0; foreach (q[i]) n += q[i]; return n; endfunction"
    ));
    for (text, expected) in [
        ("total(A)", 38),
        ("total(E)", 0),
        ("over_queue(Q)", 34503),
        ("none(E)", 7),
        ("writes()", 26),
        ("of_member()", 45),
        ("of_constant()", 18),
        ("bounded()", 7),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
}

/// A `foreach` over a dynamic array nested in another dimension whose body
/// names a name the function does not declare, on a branch a call may leave
/// untaken.
const MISWRITTEN_ROW: &str = "function automatic int miswritten(input int c);
           int d[][]; int n = 0;
           d = new[2];
           foreach (d[i]) d[i] = new[2];
           if (c) foreach (d[i, j]) n = d[i][j] + missing;
           return n;
           endfunction";

/// A `foreach` whose loop variable takes the elements of a dynamic array or
/// a queue nested in another dimension of its array (IEEE 1800-2017
/// §12.7.5, §7.5.1, §7.10.1): the inner loop runs its body once for each
/// element the array holds when that loop starts, at the element the loop
/// variables before it select, whatever the dimension before it is, and for
/// as many levels as the array has. The body writes the elements, reads
/// them, and `break`, `continue`, `return` and an assigned loop variable
/// act as in any `foreach`. A row that holds none runs no pass, and so does
/// an array that holds none. The bound of a nested loop is taken when that
/// loop starts, at each pass of the loop before it: a row resized before its
/// loop starts is read at its new size, and one resized by the loop over it
/// keeps the size it had when that loop started, as the standard leaves the
/// results of a size that changes during a loop undefined (§12.7.5) and as
/// the first dimension is read.
#[test]
fn a_foreach_iterates_a_dynamic_array_or_a_queue_nested_in_another_dimension() {
    let scope = scope_of_sv(common::NESTED_ROWS);
    for (text, expected) in [
        ("passes()", 6),
        ("written()", 3084),
        ("fixed_outer()", 6084),
        ("fixed_offset()", 566),
        ("fixed_negative()", 122),
        ("fixed_descending()", 211),
        ("fixed_middle()", 211555),
        ("queue_rows()", 5034),
        ("fixed_queue()", 406),
        ("dyn_queue()", 534),
        ("fixed_inner()", 636),
        ("three_levels()", 6342),
        ("of_member()", 534),
        ("packed_after()", 12),
        ("over_argument(A)", 311),
        ("of_constant()", 423),
        ("keyed_outer()", 205351),
        ("none()", 7),
        ("empty_rows()", 7),
        ("resized_before()", 8),
        ("bound_at_start()", 6),
        ("outer_replaced()", 2),
        ("assigned_variable()", 9),
        ("leaves()", 2),
        ("leaves_with_return()", 108),
        ("untaken(0)", 0),
        ("untaken(1)", 0),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    // The loop is typed where no value is read: a name the body of an
    // untaken loop does not declare is an error at the name, in a call that
    // takes the other branch.
    let (found, at) = one_diagnostic(&format!(
        "{MISWRITTEN_ROW} localparam int R = miswritten(0);"
    ));
    assert!(found.contains("`missing`"), "{found}");
    assert_eq!(at, "missing");
}

/// A `foreach` over an associative array nested in another dimension whose
/// body names a name the function does not declare, on a branch a call may
/// leave untaken.
const MISWRITTEN_KEYS: &str = "function automatic int miswritten(input int c);
           int a[2][string]; int n = 0;
           a[0][\"k\"] = 1;
           if (c) foreach (a[i, j]) n = a[i][j] + missing;
           return n;
           endfunction";

/// A `foreach` whose loop variable takes the keys of an associative array
/// in a dimension after the first the loop variables of its array name
/// (IEEE 1800-2017 §12.7.5, §7.8): the inner loop runs its body once for
/// each key the array holds when that loop starts, at the element the loop
/// variables before it select, in the order of the index type, and the
/// loop variable has that type and belongs to the loop alone, whatever the
/// dimension before it is, above it and for as many levels as the array
/// has. The body writes and reads the entries; `break`, `continue`,
/// `return` and an assigned loop variable act as in any `foreach`, and an
/// array that holds no entry runs no pass. The keys are taken when the loop
/// starts: an entry the loop before gives a later element is visited, one
/// the loop over it gives its own array is not, and an entry the body
/// deletes is still visited, where Verilator ends the loop.
#[test]
fn a_foreach_iterates_an_associative_array_nested_in_another_dimension() {
    let scope = scope_of_sv(common::NESTED_KEYS);
    for (text, expected) in [
        ("passes()", 3),
        ("read()", 123),
        ("written()", 10_213),
        ("fixed_offset()", 4251),
        ("queue_rows()", 123),
        ("dynamic_rows()", 129),
        ("keyed_outer()", 123),
        ("three_levels()", 129),
        ("middle()", 527),
        ("packed_after()", 1010),
        ("string_keys()", 123),
        ("int_keys()", 1375),
        ("byte_keys()", 275),
        ("enum_keys()", 13),
        ("negative_keys()", 109_170_510),
        ("negative_bytes()", 527),
        ("of_member()", 12),
        ("through_call()", 131),
        ("of_element()", 912),
        ("through_typedef()", 123),
        ("none()", 7),
        ("some_empty()", 31),
        ("leaves()", 13),
        ("leaves_with_return()", 103),
        ("assigned_variable()", 123),
        ("shadowed()", 127),
        ("shadowed_selector(0)", 10),
        ("shadowed_selector(1)", 11),
        ("shadowed_selector_rows()", 33),
        ("selector_without_outer()", 1),
        ("string_selector()", 25),
        ("deleted()", 11_223_044),
        ("added_before()", 19),
        ("added_inside()", 12),
        ("untaken(0)", 0),
        ("untaken(1)", 0),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, text, &mut diagnostics).and_then(|value| value.to_i128()),
            Some(expected),
            "{text}: {:?}",
            diagnostics.all()
        );
        assert!(diagnostics.is_empty(), "{text}: {:?}", diagnostics.all());
    }
    // The loop is typed where no value is read: a name the body of an
    // untaken loop does not declare is an error at the name, in a call that
    // takes the other branch.
    let (found, at) = one_diagnostic(&format!(
        "{MISWRITTEN_KEYS} localparam int R = miswritten(0);"
    ));
    assert!(found.contains("`missing`"), "{found}");
    assert_eq!(at, "missing");
}

#[test]
fn foreach_headers_are_checked_without_executing_the_loop_or_call() {
    // The header must be valid even when the loop or the whole call is
    // untaken. Report the first excess variable or the nested variable
    // whose enclosing dimension is skipped, where it is written.
    for (declaration, header, message, expected_at) in [
        (
            "int d[2][];",
            "d[i, j, k, l]",
            "`d` has 3, and this one names 4 loop variables",
            "l",
        ),
        (
            "int d[2][];",
            "d[, j]",
            "nested after an empty loop variable",
            "j",
        ),
        (
            "int q[2][3][$];",
            "q[i, , k]",
            "nested after an empty loop variable",
            "k",
        ),
        ("int a[2][int];", "a[i, a]", "hides the array name", "a"),
        ("int a[2][];", "a[i, a]", "hides the array name", "a"),
        ("int a[2];", "a[a]", "hides the array name", "a"),
        (
            "typedef struct { int a[2][int]; } row_t; row_t s;",
            "s.a[i, s]",
            "hides the array name",
            "s",
        ),
        (
            "int a[2][*];",
            "a[i, j]",
            "associative array with the index type `*`",
            "j",
        ),
        (
            "int a[*];",
            "a[i]",
            "associative array with the index type `*`",
            "i",
        ),
    ] {
        for (prefix, call) in [("", "bad()"), ("if (0)", "bad()"), ("", "1 ? 0 : bad()")] {
            let (source, diagnostics) = reported(&format!(
                "function automatic int bad(); {declaration} {prefix} foreach ({header}) return 1; \
                 return 0; endfunction localparam int R = {call};"
            ));
            let every = diagnostics.all();
            let [one] = every.as_slice() else {
                panic!("{source}: {every:?}");
            };
            assert!(one.message.contains(message), "{}", one.message);
            let header_start =
                source.find(&format!("foreach ({header})")).unwrap() + "foreach (".len();
            let expected_start = header_start + header.rfind(expected_at).unwrap();
            assert_eq!(
                one.range.as_usize(),
                (expected_start, expected_start + expected_at.len())
            );
        }
    }

    // A block declaration's type is visible in the header even if the
    // block never runs.
    let (found, at) = one_diagnostic(
        "function automatic int bad(); if (0) begin int d[2][]; \
         foreach (d[, j]) return 1; end return 0; endfunction localparam int R = bad();",
    );
    assert!(
        found.contains("nested after an empty loop variable"),
        "{found}"
    );
    assert_eq!(at, "j");

    // A valid header in an untaken block needs only the selected array's
    // type. Even an index with no constant value may select that type.
    let scope = scope_of_sv(
        "int index; function automatic int valid(); if (0) begin int d[2][4:5][]; \
         foreach (d[index][j, k]) return j + k; end return 9; endfunction",
    );
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        eval_sv_diags(&scope, "valid()", &mut diagnostics).and_then(|value| value.to_i128()),
        Some(9)
    );
    assert!(diagnostics.is_empty(), "{:?}", diagnostics.all());
}

#[test]
fn foreach_header_check_reuses_local_parameters_within_the_statement_budget() {
    // The budget covers one evaluation of the initializer, with one extra
    // statement when the declarations and loop are inside a block.
    for (open, close, max_steps) in [("", "", 44), ("begin", "end", 45)] {
        let scope = scope_of_sv(&format!(
            "function automatic int size_of_row();
                 int v = 0;
                 repeat (10) v++;
                 return v;
             endfunction
             function automatic int f();
                 {open}
                 localparam int N = size_of_row();
                 int row[N];
                 int count = 0;
                 foreach (row[i]) count++;
                 return count;
                 {close}
             endfunction"
        ));
        let mut diagnostics = Diagnostics::new();
        let mut evaluator = Evaluator::with_options(
            &scope,
            &mut diagnostics,
            Options {
                max_steps,
                ..Options::default()
            },
        );
        let value = evaluator.evaluate(&expr_sv("f()"), None);
        assert_eq!(
            value.and_then(|value| value.to_i128()),
            Some(10),
            "{open} {close} within {max_steps} statements: {:?}",
            diagnostics.all()
        );
        assert!(diagnostics.is_empty(), "{:?}", diagnostics.all());
    }
}

#[test]
fn foreach_headers_are_checked_once_per_function_declaration() {
    use iapyx::typing::Resolver;
    use iapyx_syntax::ast::FunctionDecl;
    use std::cell::Cell;

    struct Scope {
        declarations: MapScope,
        width_calls: Cell<usize>,
    }
    impl Resolver for Scope {
        fn lookup(&self, path: &[&str]) -> Option<Binding> {
            self.declarations.lookup(path)
        }
        fn enter_constant_function(&self, function: &FunctionDecl) -> Result<(), &'static str> {
            if function.name() == Some("width_of_row") {
                self.width_calls.set(self.width_calls.get() + 1);
            }
            Ok(())
        }
    }
    let scope = Scope {
        declarations: scope_of_sv(
            "function automatic int width_of_row(); return 2; endfunction
             function automatic int count(input int start);
                 localparam int N = width_of_row();
                 int rows[N];
                 foreach (rows[i]) start++;
                 return start;
             endfunction
             function automatic int twice(input int n); return count(count(n)); endfunction",
        ),
        width_calls: Cell::new(0),
    };
    let mut diagnostics = Diagnostics::new();
    let value =
        Evaluator::new(&scope, &mut diagnostics).evaluate(&expr_sv("twice(1) + twice(2)"), None);
    assert_eq!(value.and_then(|v| v.to_i128()), Some(11), "{diagnostics:?}");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(scope.width_calls.get(), 1);
}

#[test]
fn nested_foreach_header_checks_share_one_statement_budget() {
    let scope = scope_of_sv(
        "function automatic int width_of_row();
             int n = 0;
             repeat (2) n++;
             return n;
         endfunction
         function automatic int inner_width();
             localparam int N = width_of_row();
             int row[N];
             foreach (row[i]) return N;
             return 0;
         endfunction
         function automatic int outer_width();
             localparam int N = inner_width() + width_of_row();
             int row[N];
             foreach (row[i]) return N;
             return 0;
         endfunction",
    );
    // Checking outer_width spends six steps in each width_of_row call
    // and three executing inner_width. Executing outer_width spends three.
    for (max_steps, expected) in [(15, Some(4)), (14, None)] {
        let mut diagnostics = Diagnostics::new();
        let value = Evaluator::with_options(
            &scope,
            &mut diagnostics,
            Options {
                max_steps,
                ..Options::default()
            },
        )
        .evaluate(&expr_sv("outer_width()"), None);
        assert_eq!(value.and_then(|v| v.to_i128()), expected, "{diagnostics:?}");
        if expected.is_some() {
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
        } else {
            assert!(
                diagnostics.errors().iter().any(|error| error
                    .message
                    .contains("did not finish within 14 statements")),
                "{diagnostics:?}"
            );
        }
    }
}

#[test]
fn foreach_header_check_keeps_the_execution_statement_budget() {
    // The header pass reads declarations the call may never execute. It
    // shall not charge the budget that execution alone met before.
    const HELPER: &str = "function automatic int size_of_row();
             int v = 0;
             repeat (10) v++;
             return v;
         endfunction";
    for (name, body, max_steps) in [
        (
            "array dimension called directly",
            "int row[size_of_row()]; int count = 0; foreach (row[i]) count++; return count;",
            44,
        ),
        (
            "block-local array dimension",
            "begin int row[size_of_row()]; int count = 0; foreach (row[i]) count++; return count; end",
            45,
        ),
        (
            "typedef dimension",
            "typedef int row_t[size_of_row()]; row_t row; int count = 0; \
             foreach (row[i]) count++; return count;",
            44,
        ),
        (
            "untaken local parameter",
            "int row[10]; int count = 0; if (0) begin localparam int N = size_of_row(); end \
             foreach (row[i]) count++; return count;",
            23,
        ),
    ] {
        let scope = scope_of_sv(&format!(
            "{HELPER} function automatic int f(); {body} endfunction"
        ));
        let mut diagnostics = Diagnostics::new();
        let mut evaluator = Evaluator::with_options(
            &scope,
            &mut diagnostics,
            Options {
                max_steps,
                ..Options::default()
            },
        );
        let value = evaluator.evaluate(&expr_sv("f()"), None);
        assert_eq!(
            value.and_then(|value| value.to_i128()),
            Some(10),
            "{name} within {max_steps} statements: {:?}",
            diagnostics.all()
        );
        assert!(diagnostics.is_empty(), "{name}: {:?}", diagnostics.all());
    }

    // Input port and return widths are typed by the header pass as well.
    let scope = scope_of_sv(&format!(
        "{HELPER} function automatic int f(input bit [size_of_row()-1:0] w);
             int row[10]; int count = 0; foreach (row[i]) count++; return count;
         endfunction"
    ));
    let mut diagnostics = Diagnostics::new();
    let mut evaluator = Evaluator::with_options(
        &scope,
        &mut diagnostics,
        Options {
            max_steps: 44,
            ..Options::default()
        },
    );
    let value = evaluator.evaluate(&expr_sv("f(0)"), None);
    assert_eq!(
        value.and_then(|value| value.to_i128()),
        Some(10),
        "{:?}",
        diagnostics.all()
    );
}

/// A queue bounded `[$:1]` holds two elements, the bound being its last
/// index, and one given more keeps the first two (IEEE 1800-2017 §7.10.3); a
/// write at the index just past a queue's last element appends, and one past
/// a dynamic array's is dropped (§7.10.2, §7.5.1). An aggregate of a dynamic
/// size counts what it stores against the width limit.
#[test]
fn queues_append_and_keep_their_bound_in_constant_functions() {
    let scope = scope_of_sv(
        "function automatic int full(); int q[$:1] = '{7, 8}; return 100 * q.size() + q[1]; endfunction \
         function automatic int pattern_cut(); int q[$:1] = '{7, 8, 9}; return 100 * q.size() + q[1]; endfunction \
         function automatic int cut(); int u[$] = '{7, 8, 9}; int q[$:1]; q = u; \
           return 100 * q.size() + q[1]; endfunction \
         function automatic int appended(); int q[$] = '{7}; q[q.size()] = 8; \
           return 100 * q.size() + q[1]; endfunction \
         function automatic int bounded_append(); int q[$:1] = '{7, 8}; q[q.size()] = 9; \
           return 100 * q.size() + q[1]; endfunction \
         function automatic int partial_append(); int q[$] = '{7}; q[1][3:0] = 4'h5; \
           return 100 * q.size() + q[1]; endfunction \
         function automatic int dynamic_append(); int d[] = '{7}; d[d.size()] = 8; \
           return 100 * d.size() + d[1]; endfunction",
    );
    for (text, expected) in [
        ("full()", 208),
        ("pattern_cut()", 208),
        ("cut()", 208),
        ("appended()", 208),
        ("bounded_append()", 208),
        ("partial_append()", 205),
        ("dynamic_append()", 100),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
}

#[test]
fn an_empty_foreach_checks_its_header() {
    let body = "int d[]; foreach (d[i, j, k]) return 1; return 0;";
    let needle = "loop variables";
    let source = format!(
        "module m; function automatic int f(); {body} endfunction \
         localparam int R = f(); endmodule"
    );
    let parse = Language::SystemVerilog.parse(&source);
    assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(
        diagnostics.errors().len() == 1,
        "{body}: {:?}",
        diagnostics.messages()
    );
    assert!(
        diagnostics.messages().iter().any(|m| m.contains(needle)),
        "{body}: {:?}",
        diagnostics.messages()
    );
    assert!(scope.get("R").and_then(Binding::value).is_none(), "{body}");
}

/// An aggregate of a dynamic size counts the bits it stores against the
/// constant width limit, and one whose fixed outer dimensions alone would
/// allocate past it is not allocated.
#[test]
fn variable_size_aggregates_count_against_the_width_limit() {
    for (declarations, name) in [
        (
            "function automatic int f(); int d[] = '{1, 2}; int e[2][]; return e[0].size() + d.size(); endfunction \
             function automatic int g(); int e[2000000][]; return e.size(); endfunction \
             localparam int R = f(); localparam int S = g();",
            "S",
        ),
    ] {
        let source = format!("module m; {declarations} endmodule");
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(scope.get(name).and_then(Binding::value).is_none(), "{name}");
    }
}

/// A read of the next queue slot for a compound assignment or increment
/// uses the element's default, and the subsequent write appends when there
/// is room (§7.10.2).
#[test]
fn queue_append_operators_read_the_default_element() {
    let scope = scope_of_sv(
        "typedef struct { int x; int y; } rec_t;
         function automatic int bounded_members();
           rec_t q[$:0]; q[q.size()].x = 7 + q.size(); q[0].y += 3;
           q[q.size()].x++; q[5].y = 9;
           return 100 * q.size() + 10 * q[0].x + q[0].y; endfunction
         function automatic int compound(); int q[$]; q[q.size()] += 4;
           return 100 * q.size() + q[0]; endfunction
         function automatic int increment(); int q[$]; q[q.size()]++;
           return 100 * q.size() + q[0]; endfunction
         function automatic int bounded(); int q[$:1] = '{7};
           q[q.size()] += 4; q[q.size()]++; q[q.size()] += 9;
           return 100 * q.size() + q[1]; endfunction
         function automatic int decrement(); int q[$]; q[0]--;
           return 100 * q.size() + q[0]; endfunction",
    );
    for (text, expected) in [
        ("compound()", 104),
        ("increment()", 101),
        ("bounded()", 204),
        ("bounded_members()", 173),
        ("decrement()", 99),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
}

#[test]
fn large_queue_bounds_keep_representable_elements() {
    let scope = scope_of_sv(
        "function automatic int f(); int q[$:65'h10000000000000000] = '{7, 8};
           int u[$] = '{9, 10}; int n = q.size() * 100 + q[1];
           q = u; q[q.size()] = 11;
           return n * 1000 + 100 * q.size() + q[2]; endfunction",
    );
    assert_eq!(eval_sv(&scope, "f()").to_i128(), Some(208311));
}

#[test]
fn replacement_of_a_nested_queue_updates_the_width_budget() {
    let scope = scope_of_sv(
        "typedef logic [65535:0] word_t;
         typedef struct { word_t q[$]; } s_t;
         function automatic int shrink(); s_t s; word_t w = '0;
           for (int i = 0; i < 16; i++) s.q[i] = w;
           s.q = '{}; s.q[0] = w;
           return s.q.size(); endfunction",
    );
    assert_eq!(eval_sv(&scope, "shrink()").to_i128(), Some(1));

    let declarations = "typedef logic [65535:0] word_t;
         typedef struct { word_t q[$]; } s_t;
         function automatic int f(); s_t s; word_t w = '0;
           s.q[0] = w; s.q = '{16{w}}; s.q[16] = w;
           return s.q.size(); endfunction";
    let source = format!("module m; {declarations} localparam int R = f(); endmodule");
    let parse = Language::SystemVerilog.parse(&source);
    assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(scope.get("R").and_then(Binding::value).is_none());
    assert!(
        diagnostics
            .errors()
            .iter()
            .any(|d| d.message.contains("the widest a value may be")),
        "{:?}",
        diagnostics.all()
    );
}

#[test]
fn keyed_patterns_charge_variable_size_children() {
    for declaration in [
        "s_t s = '{a:u, b:u};",
        "s_t s = '{default:u};",
        "s_t s = '{queue_t:u};",
        "queue_t a[2] = '{0:u, 1:u};",
        "queue_t a[2] = '{default:u};",
        "queue_t a[2] = '{queue_t:u};",
        "row_t a[2] = '{queue_t:u, default:'0};",
    ] {
        let source = format!(
            "module m; typedef logic [65535:0] word_t;
             typedef word_t queue_t[$]; typedef struct {{ queue_t a; queue_t b; }} s_t;
             typedef struct {{ queue_t q; int n; }} row_t;
             function automatic int f(); word_t w = '0; queue_t u = '{{9{{w}}}};
             {declaration} return 1; endfunction
             localparam int R = f(); endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            scope.get("R").and_then(Binding::value).is_none(),
            "{declaration}"
        );
        assert!(
            diagnostics
                .errors()
                .iter()
                .any(|d| d.message.contains("the widest a value may be")),
            "{declaration}: {:?}",
            diagnostics.all()
        );
    }
}

#[test]
fn default_values_charge_fixed_parts_of_variable_size_aggregates() {
    let source = "module m; typedef struct { bit [65535:0] w; int q[$]; } s_t;
         function automatic int f(); s_t a[17]; return a[0].w[0]; endfunction
         function automatic int g(); s_t a[16]; return a[0].w[0]; endfunction
         localparam int R = f(); localparam int S = g(); endmodule";
    let parse = Language::SystemVerilog.parse(source);
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(scope.get("R").and_then(Binding::value).is_none());
    assert_eq!(
        scope
            .get("S")
            .and_then(Binding::value)
            .and_then(Value::to_i128),
        Some(0)
    );
}

#[test]
fn array_method_diagnostics_depend_on_the_receiver_and_name() {
    for (body, method, unsupported) in [
        ("return q.pop_front;", "pop_front", true),
        ("return s.q.pop_front;", "pop_front", true),
        ("q.pop_front; return 1;", "pop_front", true),
        ("return q.sum();", "sum", true),
        ("return d.sum;", "sum", true),
        ("return a.sum();", "sum", true),
        ("q.sum(); return 1;", "sum", true),
        ("return d.pop_front();", "pop_front", false),
        ("return d.pop_front;", "pop_front", false),
        ("d.push_back(1); return 1;", "push_back", false),
        ("q.bogus(); return 1;", "bogus", false),
        ("return a.size();", "size", false),
    ] {
        let source = format!(
            "module m; typedef struct {{ int q[$]; }} s_t;
             function automatic int f(); int q[$]; int d[]; int a[2]; s_t s;
             {body} endfunction localparam int R = f(); endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let diagnostic = if unsupported {
            assert!(
                diagnostics.errors().is_empty(),
                "{body}: {:?}",
                diagnostics.all()
            );
            let [diagnostic] = diagnostics.unsupported_constructs() else {
                panic!("{body}: {:?}", diagnostics.all());
            };
            diagnostic
        } else {
            assert!(
                diagnostics.unsupported_constructs().is_empty(),
                "{body}: {:?}",
                diagnostics.all()
            );
            let [diagnostic] = diagnostics.errors() else {
                panic!("{body}: {:?}", diagnostics.all());
            };
            diagnostic
        };
        assert!(
            diagnostic.message.contains(method),
            "{body}: {diagnostic:?}"
        );
        let (start, end) = diagnostic.range.as_usize();
        assert_eq!(&parse.source()[start..end], method, "{source}");
        assert!(scope.get("R").and_then(Binding::value).is_none(), "{body}");
    }
}

/// A pop read as a condition is checked in the type of the element it
/// removes, as a condition on a variable of that type is.
#[test]
fn a_pop_read_as_a_condition_is_checked_in_its_element_type() {
    let source = "module m; typedef struct { int x; } rec_t;
         function automatic int f(); rec_t q[$]; rec_t r; r.x = 1; q.push_back(r);
         if (q.pop_front()) return 1; return 0; endfunction
         localparam int R = f(); endmodule";
    let parse = Language::SystemVerilog.parse(source);
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    let [diagnostic] = diagnostics.errors() else {
        panic!("{:?}", diagnostics.all());
    };
    assert!(
        diagnostic
            .message
            .starts_with("a condition shall be integral"),
        "{diagnostic:?}"
    );
    assert!(scope.get("R").and_then(Binding::value).is_none());
}

// ---- the methods that write a dynamic array and a queue (IEEE 1800-2017 §7.5, §7.10.2, §7.10.3) ----

const ARRAY_METHODS_RULE_ONLY: &str = r#"localparam int THREE[$] = '{4, 5, 6};
           function automatic int pop_empty_four_state();
             logic [7:0] q[$];
             logic [7:0] x = q.pop_front();
             logic [7:0] y = q.pop_back();
             return q.size() * 100 + $isunknown(x) * 10 + $isunknown(y);
           endfunction
           function automatic int insert_unknown();
             int q[$] = '{1, 2, 3};
             q.insert(1'bx, 9);
             return fold(q);
           endfunction
           function automatic int foreach_delete();
             int q[$] = '{1, 2, 3}; int n = 0;
             foreach (q[i]) begin n++; if (i == 0) q.delete(2); end
             return 100 * n + q.size();
           endfunction
           function automatic int delete_unknown();
             int q[$] = '{1, 2, 3};
             q.delete(1'bx);
             return fold(q);
           endfunction
           function automatic int zero_bit_bounded();
             typedef int row_t[$];
             row_t e; row_t rows[$:1];
             rows.push_back(e); rows.push_back(e); rows.push_back(e);
             return rows.size();
           endfunction
           function automatic int pop_into_own_slot();
             int q[$] = '{10, 20};
             q[1] = q.pop_back();
             return fold(q);
           endfunction
           function automatic int pop_into_own_slot_compound();
             int q[$] = '{10, 20};
             q[1] += q.pop_back();
             return fold(q);
           endfunction
           function automatic int pop_into_slot_past_end();
             int q[$] = '{10, 20, 30};
             q[2] = q.pop_front();
             return fold(q);
           endfunction"#;

/// The methods that write a queue add and remove its elements in a
/// constant function (IEEE 1800-2017 §7.10.2): `push_back`, `push_front`
/// and `insert` give the queue the item in the element's type, and `insert`
/// at the end appends; `delete` removes every element or the one at its
/// index; `pop_front` and `pop_back` remove the first or the last element
/// and give it, as a statement, as the whole of the value an assignment, an
/// initializer or a `return` takes, by a compound assignment and as a
/// condition, the default value of the element type for a queue that holds
/// none. An index that is negative, unknown or past the end leaves the
/// queue as it is. `delete` empties a dynamic array. A bounded queue keeps
/// its first elements when an insertion would make it hold more
/// (§7.10.3). The array is a local, an argument, a member of a struct and
/// an element of an array of the function.
#[test]
fn methods_write_a_queue_and_a_dynamic_array_in_a_constant_function() {
    let scope = scope_of_sv(&format!("{ARRAY_METHODS}\n{ARRAY_METHODS_RULE_ONLY}"));
    for (text, expected) in [
        ("push_back()", 41234),
        ("push_front()", 30312),
        ("pop_front_value()", 120023),
        ("pop_back_value()", 320012),
        ("pop_empty()", 0),
        // Verilator 5.054 reads 0 for each: `docs/typing-coverage.md`.
        ("pop_empty_four_state()", 11),
        ("insert_middle()", 41923),
        ("insert_end()", 41239),
        ("insert_out_of_range()", 30123),
        ("insert_negative()", 30123),
        // An unknown index leaves the queue as it is.
        ("insert_unknown()", 30123),
        ("delete_unknown()", 30123),
        ("foreach_delete()", 302),
        ("zero_bit_bounded()", 2),
        ("pop_into_own_slot()", 20120),
        ("pop_into_own_slot_compound()", 20140),
        ("pop_into_slot_past_end()", 32310),
        ("pop_into_stale_append()", 10001),
        ("pop_into_stale_member_append()", 10001),
        ("pop_into_stale_bounded_append()", 10001),
        ("pop_into_stale_compound_append()", 10001),
        ("pop_into_other_queue_append()", 301230),
        ("delete_all()", 0),
        ("delete_index()", 20013),
        ("delete_out_of_range()", 30123),
        ("delete_negative()", 30123),
        ("dynamic_delete()", 0),
        ("bounded_push_back_full()", 20012),
        ("bounded_push_front_full()", 20031),
        ("bounded_insert_front_full()", 20031),
        ("bounded_insert_middle_full()", 20013),
        ("bounded_insert_end_full()", 20012),
        ("bounded_pop_push()", 120023),
        ("conversions()", 24499),
        ("compound_pop()", 820012),
        ("string_pop()", 112),
        ("rec_pop()", 1213),
        ("foreach_after_push()", 234),
        ("insert_index_expr()", 41293),
        ("push_expr_arg()", 313),
        ("push_self_element()", 301),
        ("pop_statement()", 12),
        ("void_cast()", 303),
        ("sum_loop()", 1234),
        ("pop_condition()", 10),
        ("pop_return(THREE)", 6),
        ("arg_queue(THREE)", 49),
        ("nested_member()", 110002),
        ("nested_fixed()", 142605),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
}

/// The operand of `$bits` is not evaluated, so a pop named there neither
/// writes the queue nor needs a const receiver to be writable, and an
/// argument of a method that gives no value leaves the call unapplied
/// (IEEE 1800-2017 §20.6.2, §7.10.2).
#[test]
fn type_query_operand_and_unevaluable_argument_of_array_methods() {
    fn value(source: &str) -> (Option<i128>, usize) {
        let parse = Language::SystemVerilog.parse(source);
        assert!(parse.is_ok(), "{}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let r = scope
            .get("R")
            .and_then(Binding::value)
            .and_then(|v| v.to_i128());
        (r, diagnostics.all().len())
    }
    assert_eq!(
        value(
            "module m; int q[$]; function automatic int f(); return $bits(q.pop_front()); \
             endfunction localparam int R = f(); endmodule"
        ),
        (Some(32), 0)
    );
    assert_eq!(
        value(
            "module m; function automatic int f(); const int q[$] = '{1}; \
             return $bits(q.pop_front()); endfunction localparam int R = f(); endmodule"
        ),
        (Some(32), 0)
    );
    // The operand of a type query stays unevaluated when it has an index.
    assert_eq!(
        value(
            "module m; function automatic int f(); const int q[$] = '{0}; int a[1]; \
             return $bits(a[q.pop_front()]); endfunction localparam int R = f(); endmodule"
        ),
        (Some(32), 0)
    );
    assert_eq!(
        value(
            "module m; function automatic int f(); const int q[$] = '{0}; int a[1]; \
             return $bits(a[q.pop_front()]); endfunction int R = f(); endmodule"
        ),
        (None, 0)
    );
    // A pop as an operand of a larger expression gives an argument its value.
    assert_eq!(
        value(
            "module m; function automatic int idx(); int t[$] = '{0}; return t.pop_back() + 0; \
             endfunction function automatic int f(); int q[$] = '{4, 7}; q.delete(idx()); \
             return q.size(); endfunction localparam int R = f(); endmodule",
        ),
        (Some(1), 0)
    );
    let (r, errors) = value(
        "module m; int w; function automatic int f(); int q[$] = '{4, 7}; q.delete(w); \
         return q.size(); endfunction localparam int R = f(); endmodule",
    );
    assert_eq!(r, None);
    assert!(errors >= 1);
}

/// What is not read of a method that writes an array is reported where it
/// is written: a pop that is an operand of a larger expression, a method
/// that gives no value where a value is read, a wrong number of arguments
/// and an argument of another type, a method of the other kind of array, a
/// call without parentheses, and the methods of an associative array and
/// the other methods of a queue, which stay unsupported.
#[test]
fn methods_that_write_an_array_do_not_write_a_const_variable() {
    for (locals, statement, target) in [
        ("const int q[$] = '{1};", "q.push_back(2);", "q.push_back"),
        ("const int q[$] = '{1};", "q.push_front(2);", "q.push_front"),
        ("const int q[$] = '{1};", "q.insert(0, 2);", "q.insert"),
        ("const int q[$] = '{1};", "q.delete();", "q.delete"),
        ("const int q[$] = '{1};", "q.delete(0);", "q.delete"),
        ("const int q[$] = '{1};", "if (0) q.delete();", "q.delete"),
        (
            "const int q[$] = '{1}; int x = q.pop_front();",
            "",
            "q.pop_front",
        ),
        (
            "const int q[$] = '{1}; int x;",
            "x = q.pop_back();",
            "q.pop_back",
        ),
        // A write in an index is a write where the statement runs, taken or
        // not: in an ordinary select and in the select of a receiver.
        (
            "const int q[$] = '{0}; int a[1]; int x;",
            "if (0) x = a[q.pop_front()];",
            "q.pop_front",
        ),
        (
            "const int q[$] = '{0}; int a[1][$];",
            "if (0) a[q.pop_front()].push_back(1);",
            "q.pop_front",
        ),
    ] {
        let source = format!(
            "module m; function automatic int f(); {locals} {statement} return 1; endfunction \
             localparam int R = f(); endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            scope.get("R").and_then(Binding::value).is_none(),
            "{source}"
        );
        let [error] = diagnostics.errors() else {
            panic!("{source}: {:?}", diagnostics.all());
        };
        assert!(
            error
                .message
                .contains("cannot assign to const variable `q`"),
            "{source}: {error:?}"
        );
        let (start, end) = error.range.as_usize();
        assert_eq!(&parse.source()[start..end], target, "{source}: {error:?}");
    }

    // A method that only reads a const queue stays valid.
    let source = "module m; function automatic int f(); const int q[$] = '{1}; return q.size(); \
                  endfunction localparam int R = f(); endmodule";
    let parse = Language::SystemVerilog.parse(source);
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(diagnostics.all().is_empty(), "{:?}", diagnostics.all());
    assert!(scope.get("R").and_then(Binding::value).is_some());
}

/// What is not read of a method that writes an array is reported where it
/// is written: a method that gives no value where a value is read, a wrong
/// number of arguments and an argument of another type, a method of the
/// other kind of array, a call without parentheses, and the methods of an
/// associative array and the other methods of a queue, which stay
/// unsupported. A pop as an operand of a larger expression is read
/// (`a_pop_as_an_operand_of_a_larger_expression_is_read_where_it_is_written`).
#[test]
fn methods_that_write_an_array_report_what_is_not_read() {
    for (body, message, unsupported) in [
        (
            "int x; x = q.push_back(1);",
            "the `push_back` method of a queue gives no value: it writes the array it is \
             called on, and is called as a statement",
            false,
        ),
        (
            "int x; x = q.delete();",
            "the `delete` method of a queue gives no value: it writes the array it is called \
             on, and is called as a statement",
            false,
        ),
        (
            "q.push_back();",
            "the `push_back` method of a dynamic array or a queue takes 1 argument, not 0",
            false,
        ),
        (
            "q.push_back(1, 2);",
            "the `push_back` method of a dynamic array or a queue takes 1 argument, not 2",
            false,
        ),
        (
            "q.insert(1);",
            "the `insert` method of a dynamic array or a queue takes 2 arguments, not 1",
            false,
        ),
        (
            "q.delete(1, 2);",
            "the `delete` method of a dynamic array or a queue takes 0 or 1 arguments, not 2",
            false,
        ),
        (
            "q.pop_front(1);",
            "the `pop_front` method of a dynamic array or a queue takes no arguments, not 1",
            false,
        ),
        (
            "string s = \"a\"; q.push_back(s);",
            "the argument of `push_back` is a value of type `string`, and the method takes an \
             element of its type `int`",
            false,
        ),
        (
            "string s = \"a\"; q.insert(0, s);",
            "the argument of `insert` is a value of type `string`, and the method takes an \
             element of its type `int`",
            false,
        ),
        (
            "d.push_back(1);",
            "`push_back` is not a method of a value of type `int $ []`",
            false,
        ),
        (
            "d.delete(0);",
            "the `delete` method of a dynamic array or a queue takes no arguments, not 1",
            false,
        ),
        (
            "q.pop_front; return 1;",
            "the `pop_front` method of a queue called without parentheses in a constant \
             function is not supported yet",
            true,
        ),
        (
            "q.delete;",
            "the `delete` method of a dynamic array or a queue called without parentheses \
             in a constant function is not supported yet",
            true,
        ),
        (
            "a.delete;",
            "the `delete` method of an associative array called without parentheses in a \
             constant function is not supported yet",
            true,
        ),
        (
            "q.reverse();",
            "the `reverse` method of a queue, which writes it, in a constant function is not \
             supported yet",
            true,
        ),
        (
            "int x; x = qq[qq.size()].pop_back() + 1;",
            "a method that writes an array through a select that appends an element to a \
             queue in a constant function is not supported yet",
            true,
        ),
        (
            "qq[qq.size()].push_back(7);",
            "a method that writes an array through a select that appends an element to a \
             queue in a constant function is not supported yet",
            true,
        ),
    ] {
        let source = format!(
            "module m; typedef struct {{ int q[3]; }} s_t; \
             function automatic int f(); int d[]; int q[$]; int qq[$][$]; int a[string]; s_t s; \
             {body} return 1; endfunction \
             localparam int R = f(); endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(scope.get("R").and_then(Binding::value).is_none(), "{body}");
        let reported = diagnostics.all();
        assert_eq!(reported.len(), 1, "{body}: {:?}", diagnostics.all());
        assert!(
            reported[0].message.contains(message),
            "{body}: {}",
            reported[0].message
        );
        let unsupported_reported = diagnostics.unsupported_constructs().len() == 1;
        assert_eq!(unsupported_reported, unsupported, "{body}: {:?}", reported);
        let (start, end) = reported[0].range.as_usize();
        let construct = &parse.source()[start..end];
        // The count and the types of the arguments are reported at the call,
        // as those of any method are; the rest at the method's name.
        let at_call = message.contains("takes") || message.starts_with("the argument of");
        let method = [
            "push_back",
            "push_front",
            "pop_front",
            "pop_back",
            "insert",
            "delete",
            "reverse",
        ]
        .iter()
        .find(|method| body.contains(&format!(".{method}")))
        .copied()
        .unwrap_or("");
        // A method through a select that appends is reported at its callee.
        if let Some(at) = source.find("qq[qq.size()].") {
            let construct = &source[at..at + "qq[qq.size()].".len() + method.len()];
            assert_eq!(&parse.source()[start..end], construct, "{body}");
        } else if !method.is_empty() && !at_call {
            assert_eq!(construct, method, "{body}: the range is `{construct}`");
        }
    }
}

/// A pop outside a constant function has no variable to write: on a
/// constant of the scope it is reported as unsupported at the method,
/// while `size` of the same constant is read.
#[test]
fn a_pop_outside_a_constant_function_is_reported_as_unsupported() {
    let source = "module m; localparam int Q[$] = '{1}; localparam int R = Q.pop_front(); \
                  localparam int S = Q.size(); endmodule";
    let parse = Language::SystemVerilog.parse(source);
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(scope.get("R").is_none());
    assert_eq!(
        scope
            .get("S")
            .and_then(Binding::value)
            .and_then(Value::to_i128),
        Some(1)
    );
    let [unsupported] = diagnostics.unsupported_constructs() else {
        panic!("{:?}", diagnostics.all())
    };
    assert_eq!(
        unsupported.message,
        "the `pop_front` method of a queue, which writes it, outside a constant function is \
         not supported yet"
    );
    let (start, end) = unsupported.range.as_usize();
    assert_eq!(&parse.source()[start..end], "pop_front");
    assert!(diagnostics.errors().is_empty(), "{:?}", diagnostics.all());
}

/// `pop_front` and `pop_back` written as an operand of a larger expression
/// in a constant function give the element they remove, in its type, and
/// the queue loses it where the call is written: before the operands after
/// it are read and before the element of the same queue they select is
/// (IEEE 1800-2017 §7.10.2). The queue is a local, an argument, a member of
/// a struct, an element of an array and a queue inside a queue; the pop is
/// an operand of an arithmetic operator, of a comparison and of a
/// concatenation, an argument of a call, an index, the value of a taken
/// branch of a conditional and of a condition, and it is read in the
/// initializer of a local, in an assignment and in a `return`. A queue
/// that holds none gives the default value of the element type, `x` for a
/// four-state one, where Verilator 5.054 reads 0.
#[test]
fn a_pop_as_an_operand_of_a_larger_expression_is_read_where_it_is_written() {
    let scope = scope_of_sv(common::POP_OPERANDS);
    for (text, expected) in [
        ("sum()", 410007),
        ("product()", 1410003),
        ("return_sum()", 10),
        ("both_ends()", 1610003),
        ("with_size()", 922037),
        ("then_element()", 3720079),
        ("compared()", 11),
        ("empty()", 0),
        ("empty_four_state()", 1),
        ("narrowed()", 43),
        ("condition()", 2),
        ("taken_branch()", 920037),
        ("untaken_branch()", 30379),
        ("as_argument()", 1820037),
        ("through_argument()", 3102),
        ("as_index()", 65),
        ("in_loop()", 1234),
        ("member()", 810003),
        ("element()", 39170),
        ("queue_of_queues()", 7213),
        ("string_element()", 30),
        ("bits_operand()", 1795),
        ("into_stale_slot()", 30124),
        ("into_stale_compound()", 30127),
        ("compound_destination()", 1620012),
        ("or_skips_the_pop()", 12),
        ("and_skips_the_pop()", 2),
        ("or_reads_the_pop()", 11),
        ("and_reads_the_pop()", 11),
        ("index_of_the_same_queue()", 72),
        ("index_of_member_queue()", 72),
        ("index_of_inner_queue()", 72),
        ("pop_in_both_indices()", 172),
        ("last_inner_queue()", 11),
        ("slice_after_pop()", 172),
        ("const_queue_in_a_query()", 241),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
}

/// A string width query reads the selected queue element, preserving the
/// const aggregate that contains it.
#[test]
fn bits_of_a_pop_from_a_const_aggregate() {
    let scope = scope_of_sv(
        r#"function automatic int const_inner_queue_in_a_query();
          const string a[2][$] = '{'{"a"}, '{"xyz", "longer"}};
          int n = $bits(a[1].pop_front());
          return n * 10 + a[1].size();
        endfunction
        function automatic int const_member_queue_in_a_query();
          typedef struct { string q[$]; } strings_t;
          const strings_t s = '{q: '{"a", "xyz"}};
          int n = $bits(s.q.pop_back());
          return n * 10 + s.q.size();
        endfunction"#,
    );
    for text in [
        "const_inner_queue_in_a_query()",
        "const_member_queue_in_a_query()",
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(242), "{text}");
    }
}

/// A pop as an operand of a larger expression is typed where no value is
/// read: in an untaken call and in the initializer of a variable, without
/// the diagnostic it had where it was not read. A `const` queue is not
/// popped, and a pop through a select that appends an element to a queue
/// is reported at the callee, as the other methods that write are.
#[test]
fn a_pop_as_an_operand_is_typed_where_no_value_is_read() {
    for (item, name, typed) in [
        ("localparam int R = 1 ? 0 : f();", "R", Some(0)),
        ("int R = f();", "R", None),
    ] {
        let source = format!(
            "module m; function automatic int f(); int q[$] = '{{3, 7}}; \
             return q.pop_back() + 1; endfunction {item} endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            diagnostics.all().is_empty(),
            "{source}: {:?}",
            diagnostics.all()
        );
        assert_eq!(
            scope
                .get(name)
                .and_then(Binding::value)
                .and_then(Value::to_i128),
            typed,
            "{source}"
        );
    }
    for (locals, statement, target) in [
        (
            "const int q[$] = '{1}; int x;",
            "x = q.pop_front() + 1;",
            "q.pop_front",
        ),
        (
            "const int q[$] = '{1};",
            "int x = 2 * q.pop_back();",
            "q.pop_back",
        ),
    ] {
        let source = format!(
            "module m; function automatic int f(); {locals} {statement} return x; endfunction \
             localparam int R = f(); endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            scope.get("R").and_then(Binding::value).is_none(),
            "{source}"
        );
        let [error] = diagnostics.errors() else {
            panic!("{source}: {:?}", diagnostics.all());
        };
        assert!(
            error
                .message
                .contains("cannot assign to const variable `q`"),
            "{source}: {error:?}"
        );
        let (start, end) = error.range.as_usize();
        assert_eq!(&parse.source()[start..end], target, "{source}: {error:?}");
    }
}

/// An element a method adds to a dynamic array or a queue counts against
/// the constant width limit, as an element an assignment appends does, over
/// a local, a member of a struct and a four-state element, and a `delete`
/// gives back what the elements held.
#[test]
fn methods_that_write_an_array_count_against_the_width_limit() {
    for declarations in [
        "function automatic int f(); int q[$]; for (int i = 0; i < 40000; i++) q.push_back(i); \
         return q.size(); endfunction",
        "typedef struct { int q[$]; int z; } s_t; \
         function automatic int f(); s_t s; for (int i = 0; i < 40000; i++) s.q.push_back(i); \
         return s.q.size(); endfunction",
        "function automatic int f(); logic [65535:0] q[$]; logic [65535:0] w = 'x; \
         for (int i = 0; i < 3000; i++) q.push_back(w); return q.size(); endfunction",
    ] {
        let source = format!("module m; {declarations} localparam int R = f(); endmodule");
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            scope.get("R").and_then(Binding::value).is_none(),
            "{source}"
        );
        assert!(
            diagnostics
                .errors()
                .iter()
                .any(|d| d.message.contains("the widest a value may be")),
            "{source}: {:?}",
            diagnostics.all()
        );
    }
    let scope = scope_of_sv(
        "function automatic int again();
           logic [65535:0] w = '0;
           logic [65535:0] q[$];
           for (int i = 0; i < 16; i++) q.push_back(w);
           q.delete();
           for (int i = 0; i < 16; i++) q.push_back(w);
           return q.size();
         endfunction",
    );
    assert_eq!(eval_sv(&scope, "again()").to_i128(), Some(16));
}

// ---- `new` and the last element of a queue (IEEE 1800-2017 §7.5.1, §7.10.1) -------

/// The functions that give a dynamic array its elements with `new` and
/// then read them.
const SIZED: &str = r#"localparam N = 3;
           typedef int row_t[];
           typedef struct { int x; byte y; } rec_t;
           function automatic int assigned();
             int d[]; d = new[3];
             return d.size() * 1000 + d[0] * 100 + d[2] * 10 + d[5];
           endfunction
           function automatic int initialized();
             int a[] = '{7}; int d[] = new[2](a);
             return d.size() * 100 + d[0] * 10 + d[1];
           endfunction
           function automatic int parenthesized();
             int a[] = '{1}; int d[]; d = (new[3](a));
             return 100 * d.size() + d[0];
           endfunction
           function automatic int in_loop();
             int total = 0;
             for (int d[] = new[3], i = 0; i < 3; i++) begin d[i] = i + 5; total = total * 10 + d[i]; end
             return total;
           endfunction
           function automatic int in_block();
             int n;
             begin int a[] = '{4, 5}; int d[] = new[2](a); n = 10 * d.size() + d[1]; end
             return n;
           endfunction
           function automatic int sized(input int n);
             int d[]; d = new[n];
             return d.size() * 100 + (d.size() > 0 ? d[0] : 77);
           endfunction
           function automatic int computed();
             int d[]; int m = N;
             d = new[m * 2 + sized(0) / 77];
             return d.size();
           endfunction
           function automatic int defaults();
             byte b[]; real r[]; string s[]; bit k[]; logic v[]; rec_t a[]; row_t rows[];
             b = new[1]; r = new[1]; s = new[1]; k = new[1]; v = new[1]; a = new[2]; rows = new[2];
             return b[0] * 10000000 + int'(r[0] != 0.0) * 1000000 + s[0].len() * 100000 +
                    k[0] * 10000 + (v[0] === 1'bx) * 1000 + a[1].y * 100 + a[0].x * 10 + rows[1].size();
           endfunction
           function automatic int resized();
             int d[] = '{1, 2, 3};
             d = new[5];
             return d.size() * 100 + d[0] * 10 + d[4];
           endfunction
           function automatic int grown_again();
             int d[]; d[0] = 5; d[1] = 6;
             d = new[1];
             return d.size() * 100 + d[0] * 10 + d[1];
           endfunction
           function automatic int written_after();
             int d[] = new[4];
             d[3] = 9; d[1] = 8;
             return 100 * d.size() + 10 * d[3] + d[1];
           endfunction
           function automatic int each_kept();
             int a[] = '{7, 7, 7}; int d[] = new[3](a);
             d[0] = 1;
             return 100 * d.size() + 10 * d[1] + d[0];
           endfunction
           function automatic int each_converted();
             byte a[] = '{44, 44}; byte d[]; d = new[2](a);
             return 10 * d[0] + d[1];
           endfunction
           function automatic int each_string();
             string a[] = '{"ab", "ab"}; string d[]; d = new[2](a);
             d[0] = "cde";
             return 10 * d[0].len() + d[1].len();
           endfunction
           function automatic int each_real();
             real a[] = '{1.5, 1.5}; real d[]; d = new[2](a);
             return 10 * d.size() + int'(d[1]);
           endfunction
           function automatic int each_unbased();
             logic a[] = '{'x, 'x}; logic d[]; d = new[2](a);
             return 10 * (d[0] === 1'bx) + (d[1] === 1'bx);
           endfunction
           function automatic int each_struct();
             rec_t r = '{1, 2};
             rec_t a[] = '{r, r, r}; rec_t d[]; d = new[3](a);
             d[2].x = 9;
             return 1000 * d.size() + 100 * d[2].x + 10 * d[0].y + d[1].x;
           endfunction
           function automatic int each_row();
             int x[] = '{5, 6};
             row_t a[] = '{x, x}; row_t d[]; d = new[2](a);
             d[1][0] = 7;
             return 100 * d.size() + 10 * d[1][0] + d[0][1];
           endfunction
           function automatic int each_expression();
             int a[] = '{N - 1, N - 1}; int d[]; d = new[2](a);
             return 10 * d.size() + d[1];
           endfunction
           function automatic int from_dynamic();
             int a[] = '{1, 2, 3};
             int d[]; d = new[5](a);
             return d.size() * 100000 + d[0] * 10000 + d[1] * 1000 + d[2] * 100 + d[3] * 10 + d[4];
           endfunction
           function automatic int from_dynamic_short();
             int a[] = '{1, 2, 3, 4};
             int d[]; d = new[2](a);
             return d.size() * 1000 + d[0] * 100 + d[1] * 10 + d[2];
           endfunction
           function automatic int from_fixed();
             int a[3] = '{7, 8, 9};
             int d[]; d = new[5](a);
             return d.size() * 100000 + d[0] * 10000 + d[1] * 1000 + d[2] * 100 + d[3] * 10 + d[4];
           endfunction
           function automatic int from_queue();
             int q[$] = '{1, 2};
             int d[]; d = new[2](q);
             return 100 * d.size() + 10 * d[0] + d[1];
           endfunction
           function automatic int from_self();
             int d[] = '{1, 2, 3};
             d = new[5](d);
             return d.size() * 100000 + d[0] * 10000 + d[1] * 1000 + d[2] * 100 + d[3] * 10 + d[4];
           endfunction
           function automatic int from_self_short();
             int d[] = '{1, 2, 3};
             d = new[2](d);
             return d.size() * 1000 + d[0] * 100 + d[1] * 10 + d[2];
           endfunction
           function automatic int copy_independent();
             int a[] = '{1, 2};
             int d[]; d = new[2](a);
             d[0] = 9;
             return 10 * a[0] + d[0];
           endfunction
           function automatic int from_rows();
             row_t a[2] = '{'{1}, '{2, 3}};
             row_t d[]; d = new[3](a);
             return 1000 * d.size() + 100 * d[0].size() + 10 * d[1].size() + d[2].size();
           endfunction
           function automatic int wide_size();
             int d[]; d = new[4'd15 + 4'd1];
             return d.size();
           endfunction
           function automatic int untaken(input int b);
             int d[] = '{9};
             if (b) d = new[2];
             return d.size();
           endfunction
           function automatic int wide_input(input logic [64:0] n);
             int d[] = new[n];
             return d.size();
           endfunction"#;

/// `new [ size ]` gives a dynamic array `size` elements in a constant
/// function, by an assignment, in the initializer of a local, of a `for`
/// loop's declaration and of a block's (IEEE 1800-2017 §7.5.1, §13.4):
/// each element is the default value of the element type, and the array
/// it held before is given up. The size is a constant expression, a
/// local's value or a call's result. A queue and a fixed-size array take
/// no `new`, which Verilator 5.054 rejects too.
#[test]
fn new_gives_a_dynamic_array_its_elements_in_a_constant_function() {
    let scope = scope_of_sv(SIZED);
    for (text, expected) in [
        ("assigned()", 3000),
        ("parenthesized()", 301),
        ("in_loop()", 567),
        ("in_block()", 25),
        ("sized(0)", 77),
        ("sized(1)", 100),
        ("sized(7)", 700),
        ("computed()", 7),
        ("defaults()", 1000),
        ("resized()", 500),
        ("grown_again()", 100),
        ("written_after()", 498),
        ("wide_size()", 16),
        ("wide_input(65'h1_0000_0000_0000_0003)", 3),
        ("untaken(0)", 1),
        ("untaken(1)", 2),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
}

/// The value in parentheses after the size of `new` gives the new array
/// its elements (IEEE 1800-2017 §7.5.1, §7.6): an array the target takes
/// gives its elements in order, and the rest take the default value, so
/// that a longer source is cut short. A copy shares nothing with its source.
#[test]
fn the_value_in_parentheses_of_new_gives_the_elements_their_values() {
    let scope = scope_of_sv(SIZED);
    for (text, expected) in [
        ("initialized()", 270),
        ("each_kept()", 371),
        ("each_converted()", 484),
        ("each_string()", 32),
        ("each_real()", 22),
        ("each_unbased()", 11),
        ("each_struct()", 3921),
        ("each_row()", 276),
        ("each_expression()", 22),
        ("from_dynamic()", 512300),
        ("from_dynamic_short()", 2120),
        ("from_fixed()", 578900),
        ("from_queue()", 212),
        ("from_self()", 512300),
        ("from_self_short()", 2120),
        ("copy_independent()", 19),
        ("from_rows()", 3120),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
}

/// The diagnostics a module body reports, with its source.
fn reported(body: &str) -> (String, Diagnostics) {
    let source = format!("module m;\n{body}\nendmodule\n");
    let parse = Language::SystemVerilog.parse(&source);
    assert!(parse.is_ok(), "{body}: {}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    (source, diagnostics)
}

/// The one diagnostic of `body`: its message and the text it is about.
fn one_diagnostic(body: &str) -> (String, String) {
    let (source, diagnostics) = reported(body);
    let every = diagnostics.all();
    let [one] = every.as_slice() else {
        panic!("{body}: {:?}", diagnostics.messages())
    };
    let (start, end) = one.range.as_usize();
    (one.message.clone(), source[start..end].to_owned())
}

/// A `new` that breaks a rule is an error where it is written (IEEE 1364-2005
/// §4; IEEE 1800-2017 §7.5.1, §7.6): at a size that is negative, not known
/// or not an integer; at the `new` whose target is not a dynamic array,
/// whose elements would be too wide or too many, or which stands in a
/// parameter initializer, `new` being no constant expression outside a
/// constant function; at the parentheses that hold other than one value; and
/// at a source that is not an assignment-compatible array. A `new` that is
/// an operand or an argument is unsupported at the `new`, as Verilator
/// 5.054 does not parse it as an argument.
#[test]
fn new_reports_what_breaks_a_rule_where_it_is_written() {
    for (statements, construct, message) in [
        (
            "int d[]; d = new[-2];",
            "-2",
            "the size of `new` shall not be negative",
        ),
        (
            "int d[]; d = new[1'bx];",
            "1'bx",
            "the size of `new` shall be a known integer",
        ),
        ("int d[]; d = new[2.5];", "2.5", "`real` is not an integer"),
        (
            "int d[]; string s = \"a\"; d = new[s];",
            "s",
            "`string` is not an integer",
        ),
        (
            "int d[]; d = new[1:2];",
            "[1:2]",
            "the size of `new` is one expression",
        ),
        (
            "int q[$]; q = new[3];",
            "new[3]",
            "`new` gives a dynamic array its elements, and the target has type `int $ [$]`",
        ),
        (
            "int a[3]; a = new[3];",
            "new[3]",
            "`new` gives a dynamic array its elements, and the target has type `int $ [0:2]`",
        ),
        (
            "int x = 1; x = new[3];",
            "new[3]",
            "`new` gives a dynamic array its elements, and the target has type `int`",
        ),
        (
            "int d[]; d = new[2](1, 2);",
            "(1, 2)",
            "`new` takes one array in parentheses, the source of its elements",
        ),
        (
            "int d[]; d = new[2](,);",
            "(,)",
            "`new` takes one array in parentheses, the source of its elements",
        ),
        (
            "int d[]; d = new[2]();",
            "()",
            "`new` takes one array in parentheses, the source of its elements",
        ),
        (
            "int d[]; d = new[2](7);",
            "7",
            "`7` is a value of type `logic signed [31:0]`, and the target has type `int $ []`",
        ),
        (
            "int d[]; string s = \"a\"; d = new[2](s);",
            "s",
            "`s` is a value of type `string`, and the target has type `int $ []`",
        ),
        (
            "int d[]; byte a[2]; d = new[2](a);",
            "a",
            "`a` is a value of type `byte $ [0:1]`, and the target has type `int $ []`",
        ),
        (
            "logic [65535:0] d[]; d = new[17];",
            "new[17]",
            "the constant would be 1114112 bits wide: the widest a value may be is 1048576",
        ),
        (
            "int d[][]; d = new[1048577];",
            "new[1048577]",
            "the new array would have too many elements",
        ),
        (
            "int d[]; d = new[{200{1'b1}}];",
            "{200{1'b1}}",
            // The low 64 bits are all ones: the `longint` is -1.
            "the size of `new` shall not be negative",
        ),
    ] {
        let (found, at) = one_diagnostic(&format!(
            "function automatic int f(); {statements} return 1; endfunction \
             localparam int R = f();"
        ));
        assert_eq!(found, message, "{statements}");
        assert_eq!(
            at, construct,
            "{statements}: the range is not `{construct}`"
        );
    }
    // A parameter initializer is no constant function: `new` is an error there,
    // and at the `new`.
    assert_eq!(
        one_diagnostic("localparam int D[] = new[3];"),
        (
            "`new` gives a dynamic array its elements at run time, and a constant expression \
             outside a constant function cannot hold it"
                .to_owned(),
            "new[3]".to_owned()
        )
    );
    // What is not read is unsupported at the `new` alone.
    let unsupported = "a `new` expression that is not the whole of an initializer or of the \
                       right-hand side of an assignment is not supported yet";
    let (found, at) = one_diagnostic(
        "function automatic int f(); int x; int d[]; x = 1 + new[3]; return x; endfunction \
         localparam int R = f();",
    );
    assert_eq!(found, unsupported);
    assert_eq!(at, "new[3]");
    let (source, diagnostics) = reported(
        "function automatic int g(input int d[]); return d.size(); endfunction \
         function automatic int f(); return g(new[2]); endfunction localparam int R = f();",
    );
    assert_eq!(diagnostics.messages(), [unsupported], "{source}");
    let (start, end) = diagnostics.unsupported_constructs()[0].range.as_usize();
    assert_eq!(&source[start..end], "new[2]");
}

/// Where a variable is initialized at run time, `new` is typed and gives no
/// value. Its size must be integral and its optional source must be an
/// assignment-compatible array, as in a constant function.
#[test]
fn new_is_typed_where_a_runtime_variable_is_initialized() {
    let scope = scope_of_sv(
        "int n; int q[$]; byte a[2]; string s; \
         int d[] = new[n]; int f[] = new[2](q); int e[] = new[3](f); int g[] = new[40000]; \
         bit [7:0] v[] = new[2];",
    );
    let ty = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    assert_eq!(ty("d"), ty("e"));
    assert_eq!(ty("f"), ty("d"));
    assert_eq!(ty("g"), ty("d"));
    assert_eq!(
        ty("v"),
        DataType::Array(ArrayType {
            element: Box::new(vector(
                ElementType::Bit,
                Sign::Unsigned,
                &[Range::new(7, 0)]
            )),
            dims: vec![ArrayDimension::Dynamic],
        })
    );
    for (declarations, construct, message) in [
        (
            "int q[$] = new[3];",
            "new[3]",
            "`new` gives a dynamic array its elements, and the target has type `int $ [$]`",
        ),
        ("int d[] = new[2.5];", "2.5", "`real` is not an integer"),
        (
            "byte a[2]; int d[] = new[2](a);",
            "a",
            "`a` is a value of type `byte $ [0:1]`, and the target has type `int $ []`",
        ),
        (
            "string s; int d[] = new[2](s);",
            "s",
            "`s` is a value of type `string`, and the target has type `int $ []`",
        ),
    ] {
        assert_eq!(
            one_diagnostic(declarations),
            (message.to_owned(), construct.to_owned())
        );
    }
    // A `new` with no size constructs an object of a class, which is not read.
    assert_eq!(
        one_diagnostic("function automatic int f(); int d[]; d = new; return 1; endfunction localparam int R = f();"),
        ("`new` is not supported yet".to_owned(), "new".to_owned())
    );
}

/// The constants and the functions that read and write the last element of
/// a queue through `$`.
const LASTS: &str = r#"localparam int Q[$] = '{3, 7, 9};
           typedef struct { int q[$]; int z; } holder_t;
           int w[$];
           int pos;
           function automatic int read();
             int q[$] = '{3, 7, 9};
             return q[$];
           endfunction
           function automatic int grown();
             int q[$];
             q[0] = 1; q[1] = 2; q.push_back(3);
             return 100 * q.size() + q[$];
           endfunction
           function automatic int shrunk();
             int q[$] = '{1, 2, 3};
             int x = q.pop_back();
             return 10 * q.size() + q[$];
           endfunction
           function automatic int emptied();
             int q[$] = '{1, 2, 3};
             q.delete();
             return q[$];
           endfunction
           function automatic int argument(input int q[$]); return q[$]; endfunction
           function automatic int argument_call(); int q[$] = '{2, 3}; return argument(q); endfunction
           function automatic int member();
             holder_t s; s.q = '{4, 5, 6};
             return 10 * s.q.size() + s.q[$];
           endfunction
           function automatic int nested();
             int qq[$][$];
             qq = '{'{1, 2}, '{3, 4, 5}};
             return 100 * qq[$].size() + qq[$][$];
           endfunction
           function automatic int selected();
             bit [7:0] q[$] = '{8'h12, 8'h34};
             return 10 * q[$][3:0] + q[$][7];
           endfunction
           function automatic int method();
             string q[$] = '{"ab", "cde"};
             int qq[$][$];
             qq = '{'{1}, '{2, 3}};
             return 100 * q[$].len() + 10 * qq[$].size() + qq[0][$];
           endfunction
           function automatic int in_expression();
             int q[$] = '{3, 7, 9};
             return q[$] * 10 + q[0];
           endfunction
           function automatic int condition(input int b);
             int q[$];
             if (b) q.push_back(4);
             return q[$] ? 1 : 0;
           endfunction
           function automatic int empty();
             int q[$]; logic v[$]; string s[$];
             return 100 * q[$] + 10 * (v[$] === 1'bx) + s[$].len();
           endfunction
           function automatic int constant(); return Q[$]; endfunction
           function automatic int written();
             int q[$] = '{3, 7, 9};
             q[$] = 5;
             return 1000 * q.size() + 100 * q[0] + 10 * q[1] + q[2];
           endfunction
           function automatic int compound();
             int q[$] = '{3, 7, 9};
             q[$] += 5; q[$]++;
             return 100 * q.size() + q[2];
           endfunction
           function automatic int part_written();
             bit [7:0] q[$] = '{8'h12, 8'h34};
             q[$][3:0] = 4'd5;
             return 10 * q.size() + int'(q[1]);
           endfunction
           function automatic int nested_written();
             int qq[$][$];
             qq = '{'{1, 2}, '{3, 4, 5}};
             qq[$][$] = 9; qq[0][$] = 7;
             return 10 * qq[1][2] + qq[0][1];
           endfunction
           function automatic int member_written();
             holder_t s; s.q = '{4, 5, 6}; s.q[$] = 7;
             return 10 * s.q.size() + s.q[2];
           endfunction
           function automatic int empty_written();
             int q[$]; logic v[$];
             q[$] = 5; q[$] += 5; q[$]++;
             v[$] = 1;
             return 100 * q.size() + v.size();
           endfunction
           function automatic int empty_nested_increment();
             int qq[$][$];
             qq[$][0]++;
             return qq.size();
           endfunction
           function automatic int empty_nested_add_pop();
             int qq[$][$]; int q[$] = '{4, 5};
             qq[$][0] += q.pop_back();
             return 100 * qq.size() + 10 * q.size() + q[0];
           endfunction
           function automatic int still_read();
             int q[$];
             q[$] = pos;
             return 1;
           endfunction
           function automatic int pop_back_right();
             int q[$] = '{1, 2, 3};
             q[$] = q.pop_back();
             return 100 * q.size() + 10 * q[0] + q[1];
           endfunction
           function automatic int pop_front_right();
             int q[$] = '{1, 2, 3};
             q[$] = q.pop_front();
             return 100 * q.size() + 10 * q[0] + q[1];
           endfunction
           function automatic int pop_compound_right();
             int q[$] = '{1, 2, 3};
             q[$] += q.pop_back();
             return 100 * q.size() + 10 * q[0] + q[1];
           endfunction
           function automatic int bounded_written();
             int q[$:1] = '{1, 2};
             q[$] = 3;
             return 10 * q.size() + q[1];
           endfunction
           function automatic int bounded_pop_right();
             int q[$:1] = '{1, 2};
             q[$] = q.pop_back();
             return 10 * q.size() + q[0];
           endfunction
           function automatic int after_push();
             int q[$] = '{1, 2};
             q[$] = 3; q.push_back(4);
             return 10 * q.size() + q[$];
           endfunction"#;

/// `$` is the index of the last element a queue holds (IEEE 1800-2017
/// §7.10.1): a read takes that element of a local, an argument, a
/// constant of the scope, a member of a struct, a queue inside a queue,
/// after the queue has grown or shrunk, with a select inside the element
/// and as the receiver of a method. A queue that holds no element has none
/// for `$` to name, and the read takes the default value of the element
/// type. The type of `q[$]` is the element's where no value is read.
#[test]
fn the_last_element_of_a_queue_is_read_through_a_dollar() {
    let scope = scope_of_sv(LASTS);
    for (text, expected) in [
        ("read()", 9),
        ("grown()", 303),
        ("shrunk()", 22),
        ("emptied()", 0),
        ("argument_call()", 3),
        ("member()", 36),
        ("nested()", 305),
        ("selected()", 40),
        ("method()", 321),
        ("in_expression()", 93),
        ("condition(0)", 0),
        ("condition(1)", 1),
        ("empty()", 10),
        ("constant()", 9),
        ("Q[$]", 9),
        ("Q[$] + Q[0]", 12),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    assert_eq!(typed_sv(&scope, "w[$]"), DataType::int());
}

/// `$` on the left-hand side of an assignment names the last element the
/// queue holds when the write happens (IEEE 1800-2017 §7.10.1, §7.10.2):
/// a write, a compound assignment and `++` give it its value through a
/// select of its bits and a member, and a pop on the
/// right-hand side is read first, so that `$` names the element that is
/// last after it, as Verilator 5.054 reads it. A queue that holds no
/// element takes no element from the write, and the right-hand side is
/// still read.
#[test]
fn the_last_element_of_a_queue_is_written_through_a_dollar() {
    let scope = scope_of_sv(LASTS);
    for (text, expected) in [
        ("written()", 3375),
        ("compound()", 315),
        ("part_written()", 73),
        ("nested_written()", 97),
        ("member_written()", 37),
        ("empty_written()", 0),
        ("empty_nested_increment()", 0),
        ("empty_nested_add_pop()", 14),
        ("pop_back_right()", 213),
        ("pop_front_right()", 221),
        ("pop_compound_right()", 216),
        ("bounded_written()", 23),
        ("bounded_pop_right()", 12),
        ("after_push()", 34),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    // The right-hand side is read through a `$` that names no element.
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "still_read()", &mut diagnostics).is_none());
    assert!(
        diagnostics
            .messages()
            .iter()
            .any(|message| message.contains("`pos`")),
        "{diagnostics:?}"
    );
}

/// `$` is the last-element index of a queue alone (IEEE 1800-2017 §7.10.1):
/// on a dynamic array and on a fixed-size array it is an error at the `$`,
/// and Verilator 5.054 rejects it there too.
#[test]
fn a_dollar_names_no_element_of_another_array() {
    for (statements, ty) in [
        ("int d[] = '{3, 7}; return d[$];", "int $ []"),
        ("int a[2] = '{3, 7}; return a[$];", "int $ [0:1]"),
    ] {
        assert_eq!(
            one_diagnostic(&format!(
                "function automatic int f(); {statements} endfunction localparam int R = f();"
            )),
            (
                format!("`$` selects the last element of a queue, and `{ty}` is not a queue"),
                "$".to_owned()
            )
        );
    }
    assert_eq!(
        one_diagnostic("localparam int D[] = '{3, 7}; localparam int R = D[$];"),
        (
            "`$` selects the last element of a queue, and `int $ []` is not a queue".to_owned(),
            "$".to_owned()
        )
    );
    // The `$` reported is the one in the select, after the `[`.
    let (source, diagnostics) = reported("localparam int D[] = '{3, 7}; localparam int R = D[$];");
    let (start, end) = diagnostics.all()[0].range.as_usize();
    assert_eq!(&source[start - 1..end], "[$");
}

const SLICES: &str = r#"localparam int Q[$] = '{3, 7, 9};
           typedef struct { int x; int y; } slice_rec_t;
           typedef struct { slice_rec_t r[$]; int z; } slice_holder_t;
           int w[$];
           int lo, hi;
           function automatic int arg(input int q[$]);
             int b[$];
             b = q[0:1];
             return 1000 * b.size() + 100 * b[0] + 10 * b[1] + b[2];
           endfunction
           function automatic int passed();
             int q[$] = '{4, 5, 6};
             return arg(q);
           endfunction
           function automatic int member();
             slice_holder_t s;
             slice_rec_t b[$];
             s.r = '{'{1, 2}, '{3, 4}, '{5, 6}};
             b = s.r[1:$];
             return 1000 * b.size() + 10 * b[1].x + b[0].y;
           endfunction
           function automatic int element_of_array();
             int a[2][$];
             int b[$];
             a[0] = '{7, 8, 9};
             a[1] = '{1, 2};
             b = a[1][$:$];
             return 100 * b.size() + 10 * b[0] + b[9];
           endfunction
           function automatic int nested();
             int qq[$][$];
             int b[$][$];
             qq = '{'{1, 2}, '{3, 4, 5}};
             b = qq[0:0];
             return 1000 * b.size() + 100 * b[0].size() + 10 * b[0][1] + b[1].size();
           endfunction
           function automatic int bytes();
             bit [7:0] q[$] = '{8'h12, 8'h34};
             bit [7:0] b[$];
             b = q[1:$];
             return 100 * b.size() + int'(b[0]) + int'(b[1]);
           endfunction
           function automatic int texts();
             string s[$] = '{"ab", "cde", "f"};
             string t[$];
             t = s[1:$];
             return 100 * t.size() + 10 * t[0].len() + t[1].len() + t[2].len();
           endfunction
           function automatic int reals();
             real r[$] = '{1.5, 2.5, 3.5};
             real u[$];
             u = r[0:1];
             return 100 * u.size() + (u[1] == 2.5) + (u[2] == 0.0);
           endfunction
           function automatic int records();
             slice_rec_t r[$] = '{'{1, 2}, '{3, 4}, '{5, 6}};
             slice_rec_t s[$];
             s = r[1:$];
             return 100 * s.size() + 10 * s[1].x + s[0].y;
           endfunction
           function automatic int to_dynamic();
             int q[$] = '{3, 7, 9};
             int d[];
             d = q[1:$];
             return 100 * d.size() + 10 * d[0] + d[1];
           endfunction
           function automatic int to_bounded();
             int q[$] = '{3, 7, 9};
             int b[$:1];
             b = q[0:$];
             return 100 * b.size() + 10 * b[0] + b[1];
           endfunction
           function automatic int copied();
             int q[$] = '{3, 7, 9};
             int b[$];
             b = q[0:1];
             b[0] = 5;
             return 1000 * q.size() + 100 * q[0] + 10 * b.size() + b[0];
           endfunction
           function automatic int initialized();
             int q[$] = '{3, 7, 9};
             int b[$] = q[1:$];
             return 100 * b.size() + 10 * b[0] + b[1];
           endfunction
           function automatic int selected();
             int q[$] = '{3, 7, 9};
             return 1000 * q[1:$][1] + 100 * q[0:1][0] + 10 * q[2:1][0] + q[$:$][0];
           endfunction
           function automatic int grown();
             int q[$] = '{3, 7, 9};
             int b[$];
             q.push_back(4);
             b = q[2:$];
             return 100 * b.size() + 10 * b[0] + b[1];
           endfunction
           function automatic int popped();
             int q[$] = '{3, 7, 9};
             int b[$];
             int x = q.pop_back();
             b = q[1:$];
             return 1000 * x + 100 * b.size() + 10 * b[0] + b[9];
           endfunction
           function automatic int bounds(input int n);
             int q[$] = '{3, 7, 9};
             int b[$];
             int m = n + 1;
             b = q[n:m];
             return 100 * b.size() + 10 * b[0] + b[1];
           endfunction
           function automatic int computed();
             int q[$] = '{3, 7, 9};
             int b[$];
             b = q[1 + 1:2 * 2];
             return 100 * b.size() + 10 * b[0] + b[9];
           endfunction
           function automatic int empty();
             int e[$];
             int b[$];
             b = e[0:$];
             return 100 * b.size() + b[0];
           endfunction
           function automatic int empty_last();
             int e[$];
             int b[$];
             b = e[$:$];
             return 100 * b.size() + b[0];
           endfunction
           function automatic int left_of_range();
             int q[$] = '{3, 7, 9};
             int b[$];
             b = q[-1:$];
             return 1000 * b.size() + 100 * b[0] + 10 * b[1] + b[2];
           endfunction"#;

/// A slice `q[lo:hi]` of a queue gives a queue of the same type with the
/// elements at the indices from `lo` to `hi` (IEEE 1800-2017 §7.10.1): `$`
/// in a bound is the index of the last element, a range that names no
/// element the queue holds gives a queue that holds none, and one that
/// reaches past the first or the last element gives those it holds. It is
/// read in a constant function on a local, an argument, a member of a
/// struct, an element of an array and a queue inside a queue, for integral,
/// two-state, real, string and struct elements, with computed bounds and
/// bounds that are locals, after the queue has grown and shrunk, in the
/// initializer of a declaration and assigned to a queue, to a bounded queue
/// and to a dynamic array; the slice shares nothing with its queue, and a
/// select or a method after it reads the slice.
#[test]
fn a_slice_of_a_queue_gives_the_elements_a_range_names() {
    for (statements, expected) in [
        ("b = q[0:1];", 2370),
        ("b = q[1:$];", 2790),
        ("b = q[2:1];", 0),
        ("b = q[5:9];", 0),
        ("b = q[-2:1];", 2370),
        ("b = q[1:9];", 2790),
        ("b = q[$:$];", 1900),
        ("b = q[0:$];", 3379),
        ("b = q[9:1];", 0),
        ("b = q[-9:-1];", 0),
        ("b = q[$:1];", 0),
        ("b = q[1:1];", 1700),
        ("b = q[1:0];", 0),
        ("b = q[-1:$];", 3379),
        ("b = q[0:9];", 3379),
        ("b = q[2:2];", 1900),
        ("b = q[3:3];", 0),
        ("b = q[0:1]; b = q[$:$];", 1900),
    ] {
        let body = format!(
            "function automatic int f(); int q[$] = '{{3, 7, 9}}; int b[$]; {statements} \
             return 1000 * b.size() + 100 * b[0] + 10 * b[1] + b[2]; endfunction"
        );
        let scope = scope_of_sv(&body);
        assert_eq!(
            eval_sv(&scope, "f()").to_i128(),
            Some(expected),
            "{statements}"
        );
    }
    let scope = scope_of_sv(SLICES);
    for (text, expected) in [
        ("passed()", 2450),
        ("member()", 2054),
        ("element_of_array()", 120),
        ("nested()", 1220),
        ("bytes()", 152),
        ("texts()", 231),
        ("reals()", 202),
        ("records()", 254),
        ("to_dynamic()", 279),
        ("to_bounded()", 237),
        ("copied()", 3325),
        ("initialized()", 279),
        ("selected()", 9309),
        ("grown()", 294),
        ("popped()", 9170),
        ("bounds(0)", 237),
        ("bounds(1)", 279),
        ("bounds(2)", 190),
        ("bounds(3)", 0),
        ("computed()", 190),
        ("empty()", 0),
        ("empty_last()", 0),
        ("left_of_range()", 3379),
        ("Q[1:$].size()", 2),
        ("Q[1:$][1]", 9),
        ("Q[0:1][1]", 7),
        ("Q[2:1][0]", 0),
        ("Q[5:9][0]", 0),
        ("Q[$:$][0]", 9),
        ("Q[-1:$][0]", 3),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    // The type of a slice is the type of its queue, and the bounds are
    // typed where no value is read.
    let queue = scope.get("w").unwrap().ty().unwrap().clone();
    for (text, ty) in [
        ("w[0:1]", queue.clone()),
        ("w[$:$]", queue.clone()),
        ("w[lo:hi]", queue.clone()),
        ("w[lo:hi][0]", DataType::int()),
        ("w[0:1][lo]", DataType::int()),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(typed_sv_diags(&scope, text, &mut diagnostics), ty, "{text}");
        assert!(diagnostics.is_empty(), "{text}: {diagnostics:?}");
    }
}

#[test]
fn dollar_in_a_nested_select_reads_its_own_queue() {
    let scope = scope_of_sv(
        "localparam int Q[$] = '{3, 7, 9}; localparam int I[$] = '{0, 1}; \
         localparam int A[0:2] = '{10, 20, 30};",
    );
    for (text, expected) in [
        ("Q[I[$]]", 7),
        ("A[I[$] + 1]", 30),
        ("Q[I[$]:$][0]", 7),
        ("Q[0:I[$]].size()", 2),
        ("Q[I[$:$][0]]", 7),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
}

#[test]
fn a_slice_of_a_queue_clips_known_bounds_outside_i128() {
    let scope = scope_of_sv("localparam int Q[$] = '{3, 7, 9};");
    let high = "129'h1_00000000_00000000_00000000_00000000";
    let low = "-130'sh1_00000000_00000000_00000000_00000000";
    for (bounds, expected) in [
        (format!("0:{high}"), 3),
        (format!("{high}:$"), 0),
        (format!("{low}:$"), 3),
        (format!("0:{low}"), 0),
        (format!("{low}:{high}"), 3),
    ] {
        let text = format!("Q[{bounds}].size()");
        assert_eq!(eval_sv(&scope, &text).to_i128(), Some(expected), "{text}");
    }
}

/// What breaks the rule of a slice is reported where it is written (IEEE
/// 1800-2017 §7.10.1, §11.5.1): a bound that is not a known integer at the
/// bound, the first of the two being read first; a slice of a dynamic array
/// and an indexed part-select of a queue as errors at the select, as they
/// were; `$` inside an index that is more than `$`, of a slice or of an
/// element, as unsupported at the `$`, where the binary operator over it
/// reported no operands before; a slice on the left-hand side of an
/// assignment that reaches past the elements the queue holds, whose bounds
/// are reversed or that takes a right-hand side of another number of
/// elements than it names, as unsupported at the slice. Compound assignments,
/// `++`, a further select and mutating method calls also report the slice
/// as unsupported. A right-hand side that is no array is an error at the value.
#[test]
fn a_slice_of_a_queue_reports_what_breaks_a_rule_where_it_is_written() {
    let function = |statements: &str| {
        format!(
            "function automatic int f(); int q[$] = '{{3, 7, 9}}; int d[] = '{{3, 7, 9}}; \
             int e[]; int b[$]; int bounded[$:1] = '{{1, 2}}; \
             {statements} return 1; endfunction localparam int R = f();"
        )
    };
    let written = "a slice of a queue as what a method is called on, as a select of the \
                   left-hand side that another follows, or as what a compound assignment or an \
                   increment writes is not supported yet";
    let outside = "a slice of a queue on the left-hand side of an assignment that reaches \
                   past the elements the queue holds, whose bounds are reversed, or that takes \
                   a right-hand side of another number of elements than it names is not \
                   supported yet";
    for (statements, construct, message) in [
        (
            "b = q[1'bx:2];",
            "1'bx",
            "a bound of a slice of a queue shall be a known integer",
        ),
        (
            "b = q[1:2'bx];",
            "2'bx",
            "a bound of a slice of a queue shall be a known integer",
        ),
        (
            "b = q[1'bz:$];",
            "1'bz",
            "a bound of a slice of a queue shall be a known integer",
        ),
        ("b = q[1.5:2];", "1.5", "`real` is not an integer"),
        ("b = q[1:2.5];", "2.5", "`real` is not an integer"),
        (
            "b = q[$ - 1:$];",
            "$",
            "`$` as an expression is not supported yet",
        ),
        (
            "b = q[$ - 1];",
            "$",
            "`$` as an expression is not supported yet",
        ),
        (
            "b = q[q[$ - 1]:$];",
            "$",
            "`$` as an expression is not supported yet",
        ),
        (
            "return q[$ - 1];",
            "$",
            "`$` as an expression is not supported yet",
        ),
        (
            "e = d[0:1];",
            "[0:1]",
            "an element of an array is selected by one index",
        ),
        (
            "b = q[0+:2];",
            "[0+:2]",
            "an element of an array is selected by one index",
        ),
        ("q[0:1] = q;", "[0:1]", outside),
        ("q[3:3] = '{7};", "[3:3]", outside),
        ("q[2:1] = '{7};", "[2:1]", outside),
        ("q[0:2] = '{7};", "[0:2]", outside),
        ("q[0:1] = '{7, 8, 9};", "[0:1]", outside),
        ("bounded[0:1] = q;", "[0:1]", outside),
        ("bounded[0:1] = '{7, 8, 9};", "[0:1]", outside),
        ("b[0:1] = q;", "[0:1]", outside),
        ("b[$:$] = '{7};", "[$:$]", outside),
        ("q[0:1] += q;", "[0:1]", written),
        ("q[0:1]++;", "[0:1]", written),
        ("q[0:1][0] = 5;", "[0:1]", written),
        ("q[0:1].push_back(4);", "[0:1]", written),
        ("q[0:1].delete();", "[0:1]", written),
    ] {
        let (found, at) = one_diagnostic(&function(statements));
        assert_eq!(found, message, "{statements}");
        assert_eq!(at, construct, "{statements}");
    }
    // A right-hand side that is no array is an error at the value.
    let (found, at) = one_diagnostic(&function("q[0:1] = 5;"));
    assert!(found.contains("`5`"), "{found}");
    assert_eq!(at, "5");
    // The bounds are read in order, so the first that breaks a rule is the
    // one reported.
    let (source, diagnostics) = reported(&function("b = q[1'bx:2'bx];"));
    let every = diagnostics.all();
    let [first] = every.as_slice() else {
        panic!("{:?}", diagnostics.messages())
    };
    let (start, end) = first.range.as_usize();
    assert_eq!(&source[start..end], "1'bx");
}

/// The functions that write a slice of a queue in a constant function.
const SLICE_WRITES: &str = r#"typedef struct { int x; int y; } slice_write_rec_t;
           typedef struct { int q[$]; int z; } slice_write_holder_t;
           function automatic int fold(input int q[$]);
             int n = 0;
             foreach (q[i]) n = n * 10 + q[i];
             return q.size() * 100000 + n;
           endfunction
           function automatic int written();
             int q[$] = '{3, 7, 9};
             q[1:2] = '{7, 8};
             return fold(q);
           endfunction
           function automatic int one();
             int q[$] = '{3, 7, 9};
             q[1:1] = '{5};
             return fold(q);
           endfunction
           function automatic int to_last();
             int q[$] = '{3, 7, 9};
             q[1:$] = '{7, 8};
             return fold(q);
           endfunction
           function automatic int last_to_last();
             int q[$] = '{3, 7, 9};
             q[$:$] = '{1};
             return fold(q);
           endfunction
           function automatic int whole();
             int q[$] = '{3, 7, 9};
             q[0:$] = '{1, 2, 3};
             return fold(q);
           endfunction
           function automatic int from_slice();
             int q[$] = '{3, 7, 9};
             int p[$] = '{4, 5, 6};
             q[0:1] = p[1:2];
             return fold(q);
           endfunction
           function automatic int from_itself();
             int q[$] = '{3, 7, 9};
             q[1:2] = q[0:1];
             return fold(q);
           endfunction
           function automatic int from_itself_up();
             int q[$] = '{3, 7, 9};
             q[0:1] = q[1:2];
             return fold(q);
           endfunction
           function automatic int computed();
             int q[$] = '{3, 7, 9};
             int lo = 1;
             int hi = 2;
             q[lo:hi] = '{7, 8};
             return fold(q);
           endfunction
           function automatic int from_fixed();
             int q[$] = '{3, 7, 9};
             int a[2] = '{7, 8};
             q[1:2] = a;
             return fold(q);
           endfunction
           function automatic int from_dynamic();
             int q[$] = '{3, 7, 9};
             int d[] = '{7, 8};
             q[1:2] = d;
             return fold(q);
           endfunction
           function automatic int from_queue();
             int q[$] = '{3, 7, 9};
             int p[$] = '{7, 8};
             q[1:2] = p;
             return fold(q);
           endfunction
           function automatic int after_growth();
             int q[$] = '{3};
             q.push_back(7);
             q.push_back(9);
             q[1:2] = '{7, 8};
             return fold(q);
           endfunction
           function automatic int after_pop();
             int q[$] = '{3, 7, 9, 11};
             int x = q.pop_back();
             q[1:$] = '{7, 8};
             return 10 * fold(q) + x;
           endfunction
           function automatic int argument(input int q[$]);
             q[0:1] = '{7, 8};
             return fold(q);
           endfunction
           function automatic int passed();
             int q[$] = '{3, 7, 9};
             return argument(q);
           endfunction
           function automatic int member();
             slice_write_holder_t s;
             s.q = '{3, 7, 9};
             s.z = 5;
             s.q[0:1] = '{7, 8};
             return 10 * fold(s.q) + s.z;
           endfunction
           function automatic int element();
             int a[2][$];
             a[0] = '{3, 7, 9};
             a[1] = '{1, 2, 3};
             a[1][0:1] = '{7, 8};
             return fold(a[0]) + fold(a[1]);
           endfunction
           function automatic int nested();
             int qq[$][$];
             int row[$];
             row = '{3, 7, 9};
             qq = '{row};
             qq[0][1:2] = '{7, 8};
             return fold(qq[0]);
           endfunction
           function automatic int bounded();
             int b[$:1] = '{3, 7};
             int q[$] = '{7, 8};
             b[0:1] = q;
             return 100 * b.size() + 10 * b[0] + b[1];
           endfunction
           function automatic int converted();
             byte q[$] = '{3, 7, 9};
             q[0:1] = '{300, -1};
             return 10000 * q.size() + 100 * (q[0] + 100) + (q[1] + 100);
           endfunction
           function automatic int records();
             slice_write_rec_t q[$];
             q = '{'{1, 2}, '{3, 4}, '{5, 6}};
             q[0:1] = '{'{7, 8}, '{9, 10}};
             return 100 * q.size() + 10 * q[1].x + (q[0].y == 8);
           endfunction
           function automatic int strings();
             string q[$] = '{"a", "bc"};
             q[0:0] = '{"xyz"};
             return 100 * q.size() + q[0].len() + q[1].len();
           endfunction
           function automatic int looped();
             int q[$] = '{0, 0, 0, 0};
             for (int i = 0; i < 3; i++) q[i:i + 1] = '{i, i};
             return fold(q);
           endfunction
           function automatic int untaken(input int s);
             int q[$] = '{3, 7, 9};
             if (s) return 1;
             q[0:1] = '{7, 8};
             return fold(q);
           endfunction
           localparam int UNTAKEN = untaken(1);"#;

/// A slice of a queue on the left-hand side of an assignment gives the
/// elements at the indices it names, from its low to its high bound, those
/// of the right-hand side (IEEE 1800-2017 §7.10.1, §10.4.1): as many as it
/// names, from a pattern, a queue, a slice, a fixed-size array or a dynamic
/// array, each converted to the element type. The slice lies within the
/// queue, whose elements it replaces and whose size it keeps. A `$` in a
/// bound is the last element the queue holds when the write happens. It is
/// written on a local, an argument, a member of a struct, an element of an
/// array and a queue inside a queue, after the queue has grown or shrunk,
/// and the right-hand side is read first, so that a slice of the same queue
/// gives what the queue held. The form is typed where no value is read.
#[test]
fn a_slice_of_a_queue_is_written_by_an_assignment() {
    let scope = scope_of_sv(SLICE_WRITES);
    for (text, expected) in [
        ("written()", 300378),
        ("one()", 300359),
        ("to_last()", 300378),
        ("last_to_last()", 300371),
        ("whole()", 300123),
        ("from_slice()", 300569),
        ("from_itself()", 300337),
        ("from_itself_up()", 300799),
        ("computed()", 300378),
        ("from_fixed()", 300378),
        ("from_dynamic()", 300378),
        ("from_queue()", 300378),
        ("after_growth()", 300378),
        ("after_pop()", 3003791),
        ("passed()", 300789),
        ("member()", 3007895),
        ("element()", 601162),
        ("nested()", 300378),
        ("bounded()", 278),
        ("converted()", 44499),
        ("records()", 391),
        ("strings()", 205),
        ("looped()", 400122),
        ("UNTAKEN", 1),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    for text in [
        "untaken(1)",
        "written()",
        "member()",
        "records()",
        "strings()",
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, text, &mut diagnostics),
            DataType::int(),
            "{text}"
        );
        assert!(diagnostics.is_empty(), "{text}: {diagnostics:?}");
    }
    // A local declared `const` is not written through a slice, and a
    // constant of the scope is not the function's to assign.
    assert_eq!(
        one_diagnostic(
            "localparam int P[$] = '{1}; function automatic int f(); \
             const int q[$] = '{1}; q[0:0] = '{5}; return 1; endfunction \
             localparam int R = f();"
        ),
        (
            "cannot assign to const variable `q`".to_owned(),
            "q[0:0]".to_owned()
        )
    );
    assert_eq!(
        one_diagnostic(
            "localparam int P[$] = '{1}; function automatic int f(); \
             P[0:0] = '{5}; return 1; endfunction localparam int R = f();"
        ),
        (
            "a constant function shall only assign its own variables, its arguments and its name, and `P` is none of them".to_owned(),
            "P[0:0]".to_owned()
        )
    );
}

/// A slice of a queue written by an assignment charges the net width of
/// its replacement elements. A narrower one gives the difference back
/// and can offset a wider one in the same write. A write past the
/// constant value limit is an error at the slice.
#[test]
fn a_written_slice_of_a_queue_updates_the_width_budget() {
    let declarations = "typedef logic [65535:0] word_t;
         typedef word_t row_t[$];";
    let scope = scope_of_sv(&format!(
        "{declarations}
         function automatic int shrink(); row_t q[$]; row_t none; row_t half; word_t w = '0;
           half = '{{8{{w}}}}; q = '{{half, half}}; q[0:0] = '{{none}}; q[0:0] = '{{half}};
           return 10 * q.size() + q[0].size(); endfunction
         function automatic int swap(); row_t q[$]; row_t none; row_t full; word_t w = '0;
           full = '{{16{{w}}}}; q = '{{none, full}}; q[0:1] = '{{full, none}};
           return 100 * q.size() + 10 * q[0].size() + q[1].size(); endfunction"
    ));
    assert_eq!(eval_sv(&scope, "shrink()").to_i128(), Some(28));
    assert_eq!(eval_sv(&scope, "swap()").to_i128(), Some(360));

    let source = format!(
        "module m; {declarations}
         function automatic int f(); row_t q[$]; row_t none; row_t full; word_t w = '0;
           full = '{{16{{w}}}}; q = '{{none, none}}; q[0:0] = '{{full}}; q[1:1] = '{{full}};
           return q.size(); endfunction localparam int R = f(); endmodule"
    );
    let parse = Language::SystemVerilog.parse(&source);
    assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(scope.get("R").and_then(Binding::value).is_none());
    let unsupported = diagnostics
        .unsupported_constructs()
        .iter()
        .map(|diagnostic| diagnostic.range)
        .collect::<Vec<_>>();
    assert!(unsupported.is_empty(), "the slice lies within the queue");
    let (start, end) = diagnostics.errors()[0].range.as_usize();
    assert!(
        diagnostics.errors()[0]
            .message
            .contains("the widest a value may be"),
        "{:?}",
        diagnostics.all()
    );
    assert_eq!(&source[start..end], "[1:1]");
}

/// The arrays the array query functions read by the elements they hold, and
/// the constant functions that query arrays of their own.
const QUERIED: &str = r#"localparam int D[] = '{10, 20, 30};
           localparam int Q[$] = '{3, 7, 9, 11};
           localparam int E[] = '{};
           localparam int F[$] = '{};
           localparam int O[] = '{42};
           localparam int U[$] = '{42};
           localparam int B[$:1] = '{4, 5, 6};
           localparam int G[0:2] = '{1, 2, 3};
           localparam int M[][2] = '{'{1, 2}, '{3, 4}, '{5, 6}};
           localparam int N[2][] = '{'{5}, '{6, 7}};
           localparam string S[$] = '{"a", "bc"};
           typedef struct packed { logic [3:0] a; logic [1:0] b; } ps_t;
           localparam ps_t P[] = '{'{4'h1, 2'h2}, '{4'h3, 2'h0}};
           int v[]; int w[$];
           int runtime = $size(v) + $right(w) + $high(v) + $low(w) + $increment(v);
           typedef struct { int q[$]; int z; } query_holder_t;
           function automatic int own();
             int d[] = '{10, 20, 30};
             int q[$] = '{3, 7, 9};
             return 100000 * $size(d) + 10000 * $left(d) + 1000 * $right(d)
                  + 100 * $high(q) + 10 * $low(q) + ($increment(d) == -1);
           endfunction
           function automatic int grown();
             int q[$] = '{3};
             int n = $size(q);
             q.push_back(4);
             q.push_back(5);
             return 100 * n + 10 * $size(q) + $right(q);
           endfunction
           function automatic int shrunk();
             int q[$] = '{3, 7, 9};
             int d[] = '{1, 2};
             int x = q.pop_back();
             d.delete();
             return 1000 * $size(q) + 100 * $right(q) + 10 * $size(d) + ($high(d) == -1) + x;
           endfunction
           function automatic int renewed();
             int d[];
             int n;
             d = new[7];
             n = $right(d);
             d = new[0];
             return 100 * n + $size(d);
           endfunction
           function automatic int argument(input int a[]);
             return 100 * $size(a) + 10 * $left(a) + ($low(a) == 0);
           endfunction
           function automatic int passed();
             int a[] = '{5, 6};
             return argument(a);
           endfunction
           function automatic int queue_argument(input int a[$]);
             return 10 * $size(a) + $high(a);
           endfunction
           function automatic int queue_passed();
             int a[$] = '{1, 2, 3};
             return queue_argument(a);
           endfunction
           function automatic int member();
             query_holder_t s;
             s.q = '{4, 5, 6, 7};
             return 100 * $size(s.q) + 10 * $right(s.q) + $low(s.q);
           endfunction
           function automatic int element();
             int m[2][];
             m[0] = '{1};
             m[1] = '{2, 3, 4};
             return 100 * $size(m[1]) + 10 * $size(m[0]) + $high(m[0]);
           endfunction
           function automatic int sliced();
             int q[$] = '{3, 7, 9, 11};
             int b[$];
             b = q[1:$];
             return 100 * $size(b) + 10 * $left(b) + $high(b);
           endfunction
           function automatic int bounded();
             int b[$:1] = '{4, 5, 6};
             return 10 * $size(b) + $right(b);
           endfunction
           function automatic int looped();
             int d[] = '{5, 6, 7};
             int n = 0;
             for (int i = $low(d); i <= $high(d); i++) n = n * 10 + d[i];
             return 1000 * n + $size(d);
           endfunction
           function automatic int emptied();
             int q[$] = '{1, 2};
             int b[$:1] = '{1, 2, 3};
             q.delete();
             b.delete(0);
             return 100 * ($size(q) + 1) + 10 * ($high(q) + 2) + ($right(b) + 1);
           endfunction
           function automatic int conditional();
             int d[] = '{1, 2, 3};
             if ($size(d) == 3 && $right(d) == 2) return 10 * $low(d) + 1;
             return 0;
           endfunction
           function automatic int written();
             int d[] = '{1, 2};
             int q[$] = '{3, 7, 9};
             int x = q.pop_back();
             return 100 * $size(q) + 10 * $size(d) + $right(q);
           endfunction
           function automatic int rows();
             int m[][];
             m = new[3];
             m[0] = '{1};
             m[1] = '{2, 3};
             m[2] = '{4, 5, 6};
             return 10000 * $size(m) + 1000 * $right(m) + 100 * $size(m[2]) + 10 * $right(m[1]) + $size(m[0]);
           endfunction
           function automatic int untaken(input int s);
             int d[] = '{1, 2};
             int q[$];
             if (s) return 1;
             return $size(d) + $left(q) + $right(d) + $high(q) + $low(d) + $increment(q);
           endfunction
           localparam int UNTAKEN = untaken(1);"#;

/// The array query functions read the outermost dimension of a dynamic
/// array and of a queue from the elements it holds (IEEE 1800-2017 §20.7,
/// §7.5.1, §7.10.1): the dimension is `[0:size-1]`, so `$size` gives the
/// number of elements, `$left` and `$low` give 0, `$right` and `$high` the
/// index of the last element, and `$increment` gives -1 at every length.
/// An array that holds none gives 0, 0, -1, -1 and 0. The elements are those
/// of a constant of the scope and, in a constant function, of a local, an
/// argument, a member of a struct, an element of an array and a slice,
/// after the methods that write the array and after a `new`; a bounded queue
/// reads by what it kept. A fixed dimension after it, and a fixed-size
/// array, read as before. Where no value is read, as in the initializer of
/// a variable of the module and in a branch a constant function does not
/// take, `$size` of an array with no value is typed alone, as `size` is, and
/// where one is, it is one error at the argument. Verilator 5.054 reads the
/// same at run time.
#[test]
fn array_queries_read_the_elements_a_dynamic_array_or_a_queue_holds() {
    let scope = scope_of_sv(QUERIED);
    for (text, expected) in [
        ("$size(D)", 3),
        ("$size(D, 1)", 3),
        ("$left(D)", 0),
        ("$right(D)", 2),
        ("$high(D)", 2),
        ("$low(D)", 0),
        ("$increment(D)", -1),
        ("$dimensions(D)", 2),
        ("$unpacked_dimensions(D)", 1),
        ("$size(D, 2)", 32),
        ("$left(D, 2)", 31),
        ("$size(Q)", 4),
        ("$left(Q)", 0),
        ("$right(Q)", 3),
        ("$high(Q)", 3),
        ("$low(Q)", 0),
        ("$increment(Q)", -1),
        ("$size(Q, 2)", 32),
        ("$size(E)", 0),
        ("$left(E)", 0),
        ("$right(E)", -1),
        ("$high(E)", -1),
        ("$low(E)", 0),
        ("$increment(E)", -1),
        ("$size(F)", 0),
        ("$right(F)", -1),
        ("$high(F)", -1),
        ("$increment(F)", -1),
        ("$size(O)", 1),
        ("$left(O)", 0),
        ("$right(O)", 0),
        ("$high(O)", 0),
        ("$low(O)", 0),
        ("$increment(O)", -1),
        ("$increment(U)", -1),
        ("$increment(B)", -1),
        ("$size(B)", 2),
        ("$left(B)", 0),
        ("$right(B)", 1),
        ("$high(B)", 1),
        ("$size(G)", 3),
        ("$left(G)", 0),
        ("$right(G)", 2),
        ("$increment(G)", -1),
        ("$size(M)", 3),
        ("$right(M)", 2),
        ("$size(M, 2)", 2),
        ("$left(M, 2)", 0),
        ("$right(M, 2)", 1),
        ("$size(N)", 2),
        ("$size(N[1])", 2),
        ("$right(N[1])", 1),
        ("$size(N[0])", 1),
        ("$left(N[0])", 0),
        ("$right(N[0])", 0),
        ("$size(S)", 2),
        ("$size(P)", 2),
        ("$size(Q[1:$])", 3),
        ("$left(Q[1:$])", 0),
        ("$right(Q[1:$])", 2),
        ("$high(Q[1:$])", 2),
        ("$low(Q[1:$])", 0),
        ("$size(D) == D.size()", 1),
        ("$size(Q[2:2])", 1),
        ("$right(Q[2:2])", 0),
        ("$size(Q[3:2])", 0),
        ("$right(Q[3:2])", -1),
        ("$high(Q[3:2])", -1),
        ("$low(Q[3:2])", 0),
        (
            "1000 * $size(D) + 100 * $high(Q) + 10 * $right(D) + $low(F)",
            3320,
        ),
        ("own()", 302201),
        ("grown()", 132),
        ("shrunk()", 2110),
        ("renewed()", 600),
        ("passed()", 201),
        ("queue_passed()", 32),
        ("member()", 430),
        ("element()", 310),
        ("sliced()", 302),
        ("bounded()", 21),
        ("looped()", 567003),
        ("emptied()", 111),
        ("conditional()", 1),
        ("written()", 221),
        ("rows()", 32311),
        ("untaken(1)", 1),
        ("UNTAKEN", 1),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    // The type is read without a value, and a variable of the module still
    // has no size a constant expression may read: the type alone where no
    // value is asked for, as `size` has, and one diagnostic where one is.
    for text in ["$size(D)", "$right(Q[1:$])", "$increment(E)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, text, &mut diagnostics),
            DataType::int()
        );
        assert!(diagnostics.is_empty(), "{text}: {diagnostics:?}");
    }
    for text in ["$size(v)", "$size(w, 1)", "$high(v)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, text, &mut diagnostics),
            DataType::int(),
            "{text}"
        );
        assert!(diagnostics.is_empty(), "{text}");
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, text, &mut diagnostics).is_none(),
            "{text}"
        );
        assert_eq!(diagnostics.messages().len(), 1, "{text}");
        assert!(
            diagnostics.messages()[0].contains("is not constant"),
            "{text}"
        );
    }
    // A variable of the module has a left bound, a right bound and an order
    // to read without a value, as a type has, and nothing else is reported.
    for (text, expected) in [("$left(w)", 0), ("$increment(w)", -1)] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, text, &mut diagnostics).and_then(|value| value.to_i128()),
            Some(expected),
            "{text}"
        );
        assert!(diagnostics.is_empty(), "{text}: {diagnostics:?}");
    }
}

/// What breaks the rule of an array query is reported where it is written,
/// as one diagnostic (IEEE 1800-2017 §20.6.2, §20.7): a dynamic array, a
/// queue or a dimension nested in another whose size is asked for and that
/// holds no value a constant expression may read, at the argument; a
/// dimension past those of the type, at the argument, as before; a dimension
/// number that is not positive, at the number; and `$bits` of an array of no
/// fixed size, at the argument.
#[test]
fn array_queries_report_what_breaks_a_rule_where_it_is_written() {
    let prefix = "localparam int D[] = '{1, 2}; localparam int N[2][] = '{'{1}, '{2, 3}}; \
                  localparam int Q[$] = '{1}; int v[]; int w[$]; int a[int]; ";
    for (statement, construct, message) in [
        (
            "localparam int R = $size(v);",
            "v",
            "the size of a dimension of `int $ []` is not constant",
        ),
        (
            "localparam int R = $size(w, 1);",
            "w",
            "the size of a dimension of `int $ [$]` is not constant",
        ),
        (
            "localparam int R = $size(N, 2);",
            "N",
            "the size of a dimension of `int $ [0:1] []` is not constant",
        ),
        (
            "localparam int R = $size(Q, 2) + $size(v);",
            "v",
            "the size of a dimension of `int $ []` is not constant",
        ),
        (
            "localparam int R = $size(D, 3);",
            "D",
            "`int $ []` has 2 dimensions, not 3",
        ),
        (
            "localparam int R = $size(D, 0);",
            "0",
            "the dimension shall be a positive constant",
        ),
        (
            "localparam int R = $bits(D);",
            "D",
            "`$bits` requires a fixed-size bit-stream type at elaboration, and this is a int $ []",
        ),
        (
            "localparam int R = $size(a);",
            "a",
            "the size of a dimension of `int $ [int]` is not constant",
        ),
    ] {
        let (found, at) = one_diagnostic(&format!("{}{statement}", prefix));
        assert_eq!(found, message, "{statement}");
        assert_eq!(at, construct, "{statement}");
    }
}

/// Only an expression with a dynamically sized first dimension supports a
/// runtime-dependent size query (§20.7–20.7.1).
#[test]
fn array_queries_type_check_runtime_size_arguments() {
    let declarations =
        "int a[3][]; typedef int dyn_t[]; typedef int queue_t[$]; int q[$]; int assoc[int];";
    let scope = scope_of_sv(&format!("{declarations} int n = $size(q);"));
    for text in ["$size(q)", "$size(q, 1)", "$size(a[0])", "$size(a, 3)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, text, &mut diagnostics),
            DataType::int(),
            "{text}"
        );
        assert!(diagnostics.is_empty(), "{text}: {diagnostics:?}");
    }
    for (text, argument, reason) in [
        ("$size(a, 2)", "a", "not constant"),
        ("$size(dyn_t)", "dyn_t", "dynamically sized array type"),
        ("$size(dyn_t, 2)", "dyn_t", "dynamically sized array type"),
        ("$size(queue_t)", "queue_t", "dynamically sized array type"),
        ("$size(type(q))", "type(q)", "dynamically sized array type"),
        ("$size(assoc)", "assoc", "not constant"),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, text, &mut diagnostics),
            DataType::Error,
            "{text}"
        );
        assert_eq!(diagnostics.messages().len(), 1, "{text}: {diagnostics:?}");
        let (message, at) = one_diagnostic(&format!("{declarations} int n = {text};"));
        assert!(message.contains(reason), "{text}: {message}");
        assert_eq!(at, argument, "{text}");
    }
}

/// A known empty array still reads -1 for `$right` and `$high`; an unknown
/// length leaves the bound unknown (§20.7).
#[test]
fn array_query_upper_bound_stays_unknown_without_a_length() {
    let scope = scope_of_sv("int q[$]; int d[]; localparam int E[] = '{};");
    assert_eq!(
        eval_sv(&scope, "$right(E)").to_i128(),
        Some(-1),
        "a known empty array"
    );
    for text in ["$right(q)", "$high(d)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, text, &mut diagnostics),
            DataType::int(),
            "{text}"
        );
        assert!(diagnostics.is_empty(), "{text}: {diagnostics:?}");
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, text, &mut diagnostics).is_none(),
            "{text}"
        );
        assert_eq!(diagnostics.messages().len(), 1, "{text}");
    }
    // An unknown count makes the replication a string, never a vector.
    let scope = scope_of_sv("int d[]; string s = {($high(d) + 2){\"x\"}};");
    assert_eq!(typed_sv(&scope, "s"), DataType::String);
}

/// A legal runtime query stands where a constant is only optional.
#[test]
fn array_queries_fall_back_where_a_constant_is_optional() {
    let scope = scope_of_sv(
        "int q[$]; string s = {$size(q){\"x\"}}; \
         typedef struct packed { logic [3:0] x; } S; typedef S [5:2] T; \
         localparam T p = 16'h1234;",
    );
    assert_eq!(typed_sv(&scope, "s"), DataType::String);
    let mut diagnostics = Diagnostics::new();
    let ty = typed_sv_diags(&scope, "p[$size(q) +: 2]", &mut diagnostics);
    assert_ne!(ty, DataType::Error, "{diagnostics:?}");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let (message, _) = one_diagnostic("int q[$]; localparam int N = $size(q);");
    assert!(message.contains("not constant"), "{message}");
}

/// Every dimension function rejects a dynamically sized type identifier, a
/// `type` reference to one, and a nested variable-sized dimension, whether
/// or not the answer needs the length (§20.7–20.7.1).
#[test]
fn array_queries_reject_invalid_dynamic_arguments_for_every_function() {
    let scope = scope_of_sv(
        "int a[3][]; typedef int dyn_t[]; typedef int queue_t[$]; int q[$]; \
         typedef int rows_t[3][]; typedef int assoc_t[int]; typedef int fixed_t[3];",
    );
    let dynamic_types = ["dyn_t", "queue_t", "type(q)", "rows_t", "assoc_t"];
    let reject = |text: &str| {
        let mut typing = Diagnostics::new();
        assert_eq!(
            typed_sv_diags(&scope, text, &mut typing),
            DataType::Error,
            "{text}"
        );
        assert_eq!(typing.errors().len(), 1, "{text}: {typing:?}");
        let mut evaluation = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, text, &mut evaluation).is_none(),
            "{text}"
        );
        assert_eq!(evaluation, typing, "{text}");
    };
    for function in ["size", "left", "right", "high", "low", "increment"] {
        for ty in dynamic_types {
            reject(&format!("${function}({ty})"));
            reject(&format!("${function}({ty}, 2)"));
        }
        reject(&format!("${function}(a, 2)"));
        for arguments in ["a[0]", "a, 3", "q", "q, 2", "fixed_t, 2"] {
            let text = format!("${function}({arguments})");
            let mut diagnostics = Diagnostics::new();
            assert_eq!(
                typed_sv_diags(&scope, &text, &mut diagnostics),
                DataType::int(),
                "{text}"
            );
            assert!(diagnostics.is_empty(), "{text}: {diagnostics:?}");
        }
    }
    for function in ["dimensions", "unpacked_dimensions"] {
        for ty in dynamic_types {
            reject(&format!("${function}({ty})"));
        }
    }
    for (text, expected) in [
        ("$size(q, 2)", 32),
        ("$dimensions(q)", 2),
        ("$unpacked_dimensions(q)", 1),
        ("$dimensions(a)", 3),
        ("$size(fixed_t)", 3),
        ("$dimensions(type(fixed_t))", 2),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
}

/// Type-determined array queries do not evaluate the argument's value,
/// even when the expression has a dynamically sized first dimension.
#[test]
fn array_queries_read_values_only_for_length_dependent_results() {
    let scope = scope_of_sv(
        "localparam int M[1][] = '{'{7}};
         function automatic int row_index();
           int scratch[];
           scratch = new[40000];
           return 0;
         endfunction",
    );
    for (text, expected) in [
        ("$dimensions(M[row_index()])", 2),
        ("$unpacked_dimensions(M[row_index()])", 1),
        ("$size(M[row_index()], 2)", 32),
        ("$left(M[row_index()])", 0),
        ("$low(M[row_index()], 1)", 0),
        ("$increment(M[row_index()])", -1),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, text, &mut diagnostics).and_then(|value| value.to_i128()),
            Some(expected),
            "{text}: {diagnostics:?}"
        );
        assert!(diagnostics.is_empty(), "{text}: {diagnostics:?}");
    }
    // A query that needs the actual length still evaluates the index and
    // reports the evaluation limit.
    for text in [
        "$size(M[row_index()])",
        "$right(M[row_index()], 1)",
        "$high(M[row_index()])",
    ] {
        let mut diagnostics = Diagnostics::new();
        assert!(
            eval_sv_diags(&scope, text, &mut diagnostics).is_none(),
            "{text}"
        );
        assert_eq!(diagnostics.messages().len(), 1, "{text}: {diagnostics:?}");
        assert!(
            diagnostics.messages()[0].contains("the widest a value may be"),
            "{text}: {diagnostics:?}"
        );
    }
}

/// A type named with packed dimensions meets the use-site checks of the
/// name, and a qualified name reads as the type it names (IEEE 1800-2017
/// A.2.2.1, §7.4.1, §26.3): `T [1:0]` is the error `T` is, and `p::T [1:0]`
/// the packed array `type(p::T [1:0])` is (#523).
#[test]
fn a_type_with_packed_dimensions_keeps_the_checks_of_its_name() {
    struct Scope;
    impl iapyx::typing::Resolver for Scope {
        fn lookup(&self, path: &[&str]) -> Option<Binding> {
            matches!(path, ["T"] | ["p", "T"])
                .then(|| Binding::Type(DataType::vector(4, Sign::Unsigned)))
        }
        fn reference_error(&self, name: &str, _: iapyx_syntax::TextRange) -> Option<String> {
            (name == "T").then(|| "`T` used before its declaration".to_owned())
        }
    }
    for expression in [
        "$bits(T)",
        "$bits(T [1:0])",
        "$size(T [1:0])",
        "$left(T [1:0])",
    ] {
        let mut diagnostics = Diagnostics::new();
        let value = Evaluator::new(&Scope, &mut diagnostics).evaluate(&expr_sv(expression), None);
        assert_eq!(value, None, "{expression}");
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains("used before its declaration")),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }
    for (expression, expected) in [
        ("$bits(p::T [1:0])", 8),
        ("$bits(type(p::T [1:0]))", 8),
        ("$size(p::T [1:0])", 2),
        ("$left(p::T [1:0])", 1),
    ] {
        let mut diagnostics = Diagnostics::new();
        let value = Evaluator::new(&Scope, &mut diagnostics).evaluate(&expr_sv(expression), None);
        assert_eq!(
            value.and_then(|value| value.to_i128()),
            Some(expected),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }
}

/// A named type in a size query follows ordinary path resolution, so
/// a hierarchical receiver cannot be hidden by a packed dimension
/// (IEEE 1800-2017 §6.20.2, §11.2.1).
#[test]
fn a_size_query_rejects_a_hierarchical_named_type_with_packed_dimensions() {
    struct Scope;
    impl iapyx::typing::Resolver for Scope {
        fn lookup(&self, path: &[&str]) -> Option<Binding> {
            matches!(path, ["inst", "T"] | ["T"] | ["T", "member"])
                .then(|| Binding::Type(DataType::vector(4, Sign::Unsigned)))
        }

        fn is_hierarchical_receiver(&self, name: &str) -> bool {
            name == "inst"
        }
    }

    for query in [
        "$bits",
        "$size",
        "$left",
        "$right",
        "$high",
        "$low",
        "$increment",
        "$dimensions",
        "$unpacked_dimensions",
    ] {
        for operand in ["inst.T", "inst.T [1:0]", "inst[1:0].T"] {
            let expression = format!("{query}({operand})");
            let mut diagnostics = Diagnostics::new();
            let value =
                Evaluator::new(&Scope, &mut diagnostics).evaluate(&expr_sv(&expression), None);
            assert_eq!(value, None, "{expression}");
            assert_eq!(
                diagnostics.errors().len(),
                1,
                "{expression}: {diagnostics:?}"
            );
            assert!(
                diagnostics.messages()[0].contains("hierarchical name"),
                "{expression}: {diagnostics:?}"
            );
        }
    }

    let mut diagnostics = Diagnostics::new();
    let value =
        Evaluator::new(&Scope, &mut diagnostics).evaluate(&expr_sv("$bits(T[1:0].member)"), None);
    assert_eq!(value, None);
    assert!(diagnostics.messages()[0].contains("complete type name"));

    let mut diagnostics = Diagnostics::new();
    let value =
        Evaluator::new(&Scope, &mut diagnostics).evaluate(&expr_sv("$bits(inst::T [1:0])"), None);
    assert_eq!(value.and_then(|value| value.to_i128()), Some(8));
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
}

// ---- associative arrays (IEEE 1800-2017 §7.8) --------------------------------------

/// The functions that give an associative array of a constant function its
/// entries by their keys and read them back.
const ASSOCIATIVE: &str = r#"typedef struct { int x; int y; } rec_t;
  typedef struct { int a[string]; int z; } holder_t;
  typedef enum int { E0, E1, E2 } e_t;
  function automatic int strings();
    int a[string];
    int n = a.num();
    a["x"] = 1; a["y"] = 2; a["x"] = 5;
    return n * 1000 + a.num() * 100 + a["x"] * 10 + a["y"];
  endfunction
  function automatic int by_int();
    int a[int];
    a[5] = 50; a[-3] = 7; a[5] += 5;
    return a.num() * 1000 + a[5] * 10 + a[-3];
  endfunction
  function automatic int any_key();
    int a[*];
    int r = 0;
    a[8'd200] = 5;
    r = a[200];
    a[-1] = 7;
    r = r * 100 + a[32'd4294967295];
    a[3] = 3;
    r = r * 10 + a[8'd3];
    return r * 10 + a.num();
  endfunction
  function automatic int any_key_widths();
    int a[*];
    int r;
    a[64'd1] = 1;
    r = a[1];
    a[8'sd255] = 2;
    r = r * 100 + a[-1];
    return r * 10 + a.num();
  endfunction
  function automatic int byte_key();
    int a[byte];
    a[200] = 5;
    return a[-56] * 10 + a.num();
  endfunction
  function automatic int wide_keys();
    int a[shortint]; int b[longint]; int c[time];
    int r = 0;
    a[70000] = 4464; b[8686834585868686868] = 7; c[8686834585868686868] = 9;
    r = a[4464] * 100 + b[8686834585868686868] * 10 + c[8686834585868686868];
    return r * 100 + a.num() * 10 + b.num() + c.num();
  endfunction
  function automatic int enum_key();
    int a[e_t];
    a[E1] = 5;
    return a[E1] * 10 + a[E0] + a.num() * 100;
  endfunction
  function automatic int integral_key_of_a_string_index();
    int a[string];
    a[65] = 1;
    return a["A"] * 10 + a.num();
  endfunction
  function automatic int missing();
    int a[string];
    return a["none"] * 10 + a.num();
  endfunction
  function automatic int defaults();
    bit b[string]; logic l[string]; real r[string]; string s[string]; rec_t c[string];
    int n = b["k"];
    n = n * 10 + (l["k"] === 'x);
    n = n * 10 + (r["k"] == 0.0);
    n = n * 10 + s["k"].len();
    n = n * 10 + c["k"].x + c["k"].y;
    return n * 10 + b.num() + l.num() + r.num() + s.num() + c.num();
  endfunction
  function automatic int converted();
    byte a[string];
    a["k"] = 300;
    return a["k"] * 10 + a.num();
  endfunction
  function automatic int real_value();
    real a[string];
    a["x"] = 1.5; a["x"] += 0.25;
    return int'(a["x"] * 10) * 10 + a.num();
  endfunction
  function automatic int string_value();
    string a[string];
    a["k"] = "val"; a["k"] = {a["k"], "ue"};
    return a["k"].len() * 10 + a["none"].len();
  endfunction
  function automatic int struct_value();
    rec_t a[string];
    a["k"].y = 7;
    return a["k"].x * 100 + a["k"].y * 10 + a.num();
  endfunction
  function automatic int part_select();
    logic [7:0] a[string];
    a["k"][3:0] = 4'h5;
    return a.num() * 100 + (a["k"] & 8'h0F) * 10 + (a["k"] === 8'hx5);
  endfunction
  function automatic int array_value();
    int a[string][2];
    a["k"][1] = 7;
    return a.num() * 100 + a["k"][0] * 10 + a["k"][1];
  endfunction
  function automatic int queue_value();
    int q[string][$];
    q["x"].push_back(3);
    return q["x"].size() * 10 + q["x"][0];
  endfunction
  function automatic int dynamic_value();
    int d[string][];
    d["x"] = new[2];
    d["x"][1] = 4;
    return d["x"].size() * 10 + d["x"][1];
  endfunction
  function automatic int nested();
    int a[2][string];
    a[0]["x"] = 1; a[1]["y"] = 2;
    return a[0].num() * 100 + a[1].num() * 10 + a[0]["x"] + a[1]["y"];
  endfunction
  function automatic int member();
    holder_t h;
    h.a["x"] = 3;
    return h.a["x"] * 10 + h.a.num();
  endfunction
  function automatic int copied();
    int a[string]; int b[string];
    a["x"] = 1; b = a; b["x"] = 2; b["y"] = 3;
    return a.num() * 100 + a["x"] * 10 + b["x"] + b.num();
  endfunction
  function automatic int in_loop();
    int a[int]; int n = 0;
    for (int i = 0; i < 5; i++) a[i] = i * i;
    for (int i = 0; i < 5; i++) n = n * 10 + a[i];
    return a.num() * 100000 + n;
  endfunction
  function automatic int built_key(input string p);
    int a[string];
    a[{p, "b"}] = 1; a[{p, "c"}] = 2;
    return a.num() * 100 + a[{p, "b"}] * 10 + a[{p, "c"}];
  endfunction
  function automatic int compound();
    int a[string];
    a["x"] = 1; a["x"] += 5; a["y"]++;
    return a["x"] * 100 + a["y"] * 10 + a.num();
  endfunction
  function automatic int decremented();
    int a[string];
    a["x"] = 5; a["x"]--; --a["x"]; a["y"]--;
    return a["x"] * 100 + a["y"] * 10 + a.num();
  endfunction
  function automatic int in_branch(input int k);
    int a[string];
    if (k) a["x"] = 1; else a["y"] = 2;
    return a.num() * 10 + a["x"] + a["y"] * 5;
  endfunction
  function automatic int through(input int a[string], input string k);
    return a.num() * 100 + a[k] * 10 + a["z"];
  endfunction
  function automatic int writes(input int a[string]);
    a["w"] = 9;
    return a.num();
  endfunction
  function automatic int through_argument();
    int a[string];
    a["x"] = 4;
    return through(a, "x") * 100 + writes(a) * 10 + a.num();
  endfunction
  function automatic int unknown_key();
    int a[integer];
    a['x] = 5; a[2] = 2;
    return a.num() * 100 + a[0] * 10 + a.exists('x);
  endfunction
  function automatic int unknown_key_of_two_states();
    int a[int];
    a['x] = 5;
    return a.num() * 10 + a[0];
  endfunction
  function automatic int new_of_assoc();
    int d[][string];
    d = new[2]; d[1]["k"] = 3;
    return d.size() * 100 + d[0].num() * 10 + d[1]["k"];
  endfunction
  function automatic int unknown_four_state();
    logic a[string];
    a["k"] = 'x;
    return (a["k"] === 'x) * 10 + a.num();
  endfunction
  function automatic int in_expression();
    int a[string];
    a["x"] = 7;
    return (a["x"] + 1) * 10 + a["x"] % 3;
  endfunction
  function automatic int string_element_method();
    string a[string];
    a["k"] = "ab";
    a["k"].putc(0, "X");
    void'(a["k"].itoa(5));
    return a["k"].len() * 10 + a["k"][0];
  endfunction
  function automatic int queue_element_from_a_pattern();
    int a[string][$];
    a["k"] = '{7, 8};
    a["k"].push_back(9);
    return a.num() * 100 + a["k"].size() * 10 + a["k"][2];
  endfunction"#;

/// An associative array of a constant function holds the entries a write
/// gives it by key, each converted to the element type, and starts with
/// none (IEEE 1800-2017 §7.8): a local, an argument, a member of a struct
/// and an element of an array, indexed by a string, by an integral type
/// and by the wildcard `*`; a key is read in the index type, and two
/// integral keys of a wildcard array name one entry when their unsigned
/// bit patterns agree after zero extension. A missing key reads the default
/// value of the element type and adds no entry. A write replaces the element of its
/// key; a compound assignment and `++` read the element first, the default
/// where the array holds none for the key; a select inside the element and
/// a member of a struct element give the entry its element, the rest of it
/// the default, and an array an entry holds takes a pattern, the methods
/// that write it and a `new`; a string element takes the methods that
/// write it. A whole array assigned to another is a copy that shares
/// nothing, and so is an argument a function receives. A key that is not
/// known names no element: a read takes the default and a write gives none
/// a value; a key converted to a two-state index type takes its `x` as 0,
/// as any conversion to a two-state type does (§6.3.2).
#[test]
fn associative_arrays_hold_the_entries_written_by_key() {
    let scope = scope_of_sv(&format!(
        "{ASSOCIATIVE} \
         int v[string]; int w[*]; int z[byte]; int i; string s; byte k;"
    ));
    for (text, expected) in [
        ("strings()", 252),
        ("by_int()", 2557),
        ("any_key()", 50733),
        ("any_key_widths()", 1002),
        ("byte_key()", 51),
        ("wide_keys()", 44647912),
        ("enum_key()", 150),
        ("integral_key_of_a_string_index()", 11),
        ("missing()", 0),
        ("defaults()", 11000),
        ("converted()", 441),
        ("real_value()", 181),
        ("string_value()", 50),
        ("struct_value()", 71),
        ("part_select()", 151),
        ("array_value()", 107),
        ("queue_value()", 13),
        ("dynamic_value()", 24),
        ("nested()", 113),
        ("member()", 31),
        ("copied()", 114),
        ("in_loop()", 501506),
        ("built_key(\"a\")", 212),
        ("compound()", 612),
        ("decremented()", 292),
        ("in_branch(1)", 11),
        ("in_branch(0)", 20),
        ("through_argument()", 14021),
        ("unknown_key()", 100),
        ("unknown_key_of_two_states()", 15),
        ("new_of_assoc()", 203),
        ("unknown_four_state()", 11),
        ("in_expression()", 81),
        ("string_element_method()", 63),
        ("queue_element_from_a_pattern()", 139),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
    // The type of an element and of the methods is read without a value.
    assert_eq!(typed_sv(&scope, "v[s]"), DataType::int());
    assert_eq!(typed_sv(&scope, "v[\"k\"]"), DataType::int());
    assert_eq!(typed_sv(&scope, "v.num()"), DataType::int());
    assert_eq!(typed_sv(&scope, "v.exists(s)"), DataType::int());
    assert_eq!(typed_sv(&scope, "w[i]"), DataType::int());
    assert_eq!(typed_sv(&scope, "z[k]"), DataType::int());
    assert_eq!(typed_sv(&scope, "v[s].foo()"), DataType::Error);
}

/// The functions that call `num`, `exists` and `delete` of an associative
/// array of a constant function.
const ASSOCIATIVE_METHODS: &str = r#"typedef struct { int x; int y; } rec_t;
  function automatic int nums();
    int a[string];
    int r = a.num;
    a["x"] = 1; r = r * 10 + a.num();
    a["y"] = 2; r = r * 10 + a.num();
    a["x"] = 3; r = r * 10 + a.num();
    return r * 10 + a.num();
  endfunction
  function automatic int exists_strings();
    int a[string];
    int r;
    a["x"] = 1;
    r = a.exists("x") * 100 + a.exists("y") * 10;
    a["y"] = 2;
    return r + a.exists("y");
  endfunction
  function automatic int exists_ints();
    int a[int];
    a[200] = 1;
    return a.exists(8'd200) * 100 + a.exists(8'd201) * 10 + a.exists(64'sd200);
  endfunction
  function automatic int exists_wildcard();
    int a[*];
    a[8'd3] = 1;
    return a.exists(3) * 100 + a.exists(8'd4) * 10 + a.exists(-1);
  endfunction
  function automatic int deleted();
    int a[string];
    a["x"] = 1; a["y"] = 2; a.delete("x");
    return a.num() * 100 + a.exists("x") * 10 + a["y"];
  endfunction
  function automatic int deleted_all();
    int a[string];
    a["x"] = 1; a["y"] = 2; a.delete();
    return a.num() * 10 + a["y"];
  endfunction
  function automatic int delete_missing();
    int a[string];
    a["x"] = 1; a.delete("y"); a.delete("x"); a.delete("x");
    return a.num();
  endfunction
  function automatic int cast_to_void();
    int a[string];
    a["x"] = 1;
    void'(a.delete("x"));
    return a.num();
  endfunction
  function automatic int deleted_then_written();
    int a[string];
    a["x"] = 1; a.delete(); a["y"] = 4;
    return a.num() * 10 + a["y"];
  endfunction
  function automatic int deleted_entry();
    rec_t a[string];
    a["k"].y = 7; a.delete("k");
    return a.num() * 10 + a["k"].y;
  endfunction
  function automatic int deleted_whole_struct_entry();
    rec_t a[string];
    a["k"].y = 7; a.delete();
    a["k"].x = 2;
    return a.num() * 100 + a["k"].x * 10 + a["k"].y;
  endfunction
  function automatic int deleted_key_of_another_width();
    int a[byte];
    a[200] = 5; a.delete(200);
    return a.num();
  endfunction
  function automatic int nested_entry();
    int a[2][string];
    a[0]["x"] = 1; a[0]["y"] = 2; a[1]["z"] = 3;
    a[0].delete("x"); a[1].delete();
    return a[0].num() * 100 + a[0]["y"] * 10 + a[1].num();
  endfunction
  function automatic int unknown_key();
    int a[int];
    a['x] = 1; a[1] = 2;
    a.delete('x);
    return a.num() * 10 + a.exists('x);
  endfunction"#;

/// `num` gives the number of entries an associative array holds, with and
/// without its parentheses, `exists` whether a key names an entry, the key
/// read in the index type as an index is, and `delete` removes the entry
/// its key names or, without one, every entry (IEEE 1800-2017 §7.8): as a
/// statement and as `void'( ... )`, on a local, a member of a struct and
/// an element of an array. A key that is not known names no entry.
#[test]
fn num_exists_and_delete_read_and_write_an_associative_array() {
    let scope = scope_of_sv(&format!(
        "{ASSOCIATIVE_METHODS} \
         typedef struct {{ int a[string]; int z; }} holder_t; \
         function automatic int member_deleted(); \
           holder_t h; h.a[\"x\"] = 1; h.a.delete(); return h.a.num(); \
         endfunction"
    ));
    for (text, expected) in [
        ("nums()", 1222),
        ("exists_strings()", 101),
        ("exists_ints()", 101),
        ("exists_wildcard()", 100),
        ("deleted()", 102),
        ("deleted_all()", 0),
        ("delete_missing()", 0),
        ("cast_to_void()", 0),
        ("deleted_then_written()", 14),
        ("deleted_entry()", 0),
        ("deleted_whole_struct_entry()", 120),
        ("deleted_key_of_another_width()", 0),
        ("member_deleted()", 0),
        ("nested_entry()", 120),
        ("unknown_key()", 10),
    ] {
        assert_eq!(eval_sv(&scope, text).to_i128(), Some(expected), "{text}");
    }
}

const ASSOCIATIVE_ITERATORS_RULE_ONLY: &str = r#"function automatic int from_an_index_that_is_no_key();
    int a[int]; int k = 100; int r;
    a[9] = 90; a[1] = 10; a[5] = 50;
    r = a.next(k);
    r = r * 100 + k;
    k = 3;
    r = r * 100 + a.next(k) * 10 + k;
    k = 6;
    r = r * 100 + a.prev(k) * 10 + k;
    k = 100;
    r = r * 100 + a.last(k) * 10 + k;
    k = 0;
    return r * 10 + a.prev(k);
  endfunction
  function automatic int negative_bytes();
    int a[byte]; byte k; int r;
    a[-56] = 5; a[3] = 7; a[100] = 1;
    a.first(k); r = k;
    void'(a.next(k)); r = r * 100 + k;
    a.last(k); r = r * 100 + k;
    return r * 100 + a.prev(k) * 10 + k;
  endfunction
  function automatic int element();
    int a[2][string]; string k; int r;
    a[0]["y"] = 2; a[0]["x"] = 1; a[1]["a"] = 5;
    r = a[0].first(k);
    r = r * 100 + a[0][k] * 10 + k.len();
    r = r * 10 + a[1].first(k);
    r = r * 100 + a[1][k] * 10 + k.len();
    return r * 10 + a[0].next(k);
  endfunction
  function automatic int element_argument();
    int a[string]; string keys[2]; int r;
    a["y"] = 2; a["x"] = 1;
    r = a.first(keys[0]);
    r = r * 100 + a[keys[0]] * 10 + keys[0].len();
    r = r * 10 + a.next(keys[0]);
    r = r * 100 + a[keys[0]] * 10 + keys[0].len();
    return r * 10 + keys[1].len();
  endfunction
  function automatic int wider();
    int a[int]; longint k; int r;
    a[5] = 5;
    r = a.first(k);
    return r * 10 + int'(k);
  endfunction
  function automatic int wide_signed_keys();
    int a[logic signed [255:0]]; logic signed [255:0] k; int r;
    a[256'd1 << 200] = 3; a[-1] = 1; a[0] = 2;
    if (!a.first(k)) return -1;
    r = a[k];
    if (!a.next(k)) return -1;
    r = r * 10 + a[k];
    if (!a.last(k)) return -1;
    r = r * 10 + a[k];
    if (!a.prev(k)) return -1;
    return r * 10 + a[k];
  endfunction
  function automatic int unknown_from();
    int a[integer]; integer k = 'x; int r;
    a[1] = 1; a[5] = 5;
    r = a.next(k);
    r = r * 10 + a.prev(k);
    return r * 10 + a.exists(k);
  endfunction
  function automatic int typed_only(input int run);
    int a[string]; string s; int r = 0;
    a["k"] = 1;
    if (run) r = a.first(s) * 10 + s.len();
    return r;
  endfunction
  function automatic int fe_unsigned_128();
    int a[logic [127:0]]; int n = 0;
    a[128'd1 << 127] = 3; a[1] = 2; a[0] = 1;
    foreach (a[i]) n = n * 10 + a[i];
    return n;
  endfunction
  function automatic int fe_deleted();
    int a[int]; int n = 0;
    a[1] = 1; a[2] = 2; a[3] = 3; a[4] = 4;
    foreach (a[i]) begin if (i == 2) a.delete(3); n = n * 100 + i * 10 + a[i]; end
    return n;
  endfunction
  function automatic int fe_negative_bytes();
    int a[byte]; int n = 0;
    a[-56] = 5; a[7] = 7; a[2] = 2;
    foreach (a[i]) n = n * 10 + a[i];
    return n;
  endfunction"#;

/// `first`, `last`, `next` and `prev` of an associative array find a key
/// in the order of the index type and write it into the variable that is
/// their argument, giving 1, or give 0 and leave the variable as it is
/// when there is none (IEEE 1800-2017 §7.8): `first` the smallest key and
/// `last` the largest, and `next` and `prev` the smallest key greater than,
/// or the largest key smaller than, the value their argument reads, which
/// need not be a key. Strings come in the order of their characters and
/// integral values in the order of their size, with the signedness of the
/// index type, an enum by its base type. The array is a local, an argument,
/// a member of a struct or an element of an array, and the variable a local,
/// an argument, a member or an element, of a type the key converts to. The
/// call is read as a statement, as `void'( ... )`, as the value of an
/// assignment, a `return` or a condition, and a key that is not known names
/// none.
#[test]
fn first_last_next_and_prev_find_the_keys_of_an_associative_array() {
    let scope = scope_of_sv(&format!(
        "{ASSOCIATIVE_ITERATORS}\n{ASSOCIATIVE_ITERATORS_RULE_ONLY}\nint v[string]; string s;"
    ));
    for (text, expected) in [
        ("first_last_strings()", 2_132_121),
        ("next_prev_strings()", 1_011_132_023),
        ("ints()", 1_115_190_110),
        ("from_an_index_that_is_no_key()", 1_001_515_190),
        ("bytes()", 1_733_101_173),
        ("negative_bytes()", -55_959_987),
        ("enums()", 111_011_011),
        ("member()", 1_111_331),
        ("element()", 1_111_511),
        ("element_argument()", 1_111_210),
        ("wider()", 15),
        ("wide_signed_keys()", 1232),
        ("unknown_from()", 0),
        ("through_call()", 11),
        ("walked()", 331),
        ("typed_only(1)", 11),
        ("typed_only(0)", 0),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, text, &mut diagnostics).and_then(|value| value.to_i128()),
            Some(expected),
            "{text}: {:?}",
            diagnostics.all()
        );
        assert!(diagnostics.is_empty(), "{text}: {:?}", diagnostics.all());
    }
    // The calls are typed where no value is read.
    assert_eq!(typed_sv(&scope, "v.first(s)"), DataType::int());
    assert_eq!(typed_sv(&scope, "v.last(s)"), DataType::int());
    assert_eq!(typed_sv(&scope, "v.next(s)"), DataType::int());
    assert_eq!(typed_sv(&scope, "v.prev(s)"), DataType::int());
}

/// A key iterator resolves its argument's selectors once, then searches
/// the current entries of the receiver, including entries a selector creates.
#[test]
fn associative_array_iterators_resolve_argument_selectors_once() {
    for (method, from, other) in [
        ("first", 3, 9),
        ("last", 3, 9),
        ("next", 3, 9),
        ("prev", 9, 3),
    ] {
        for (populate, expected) in [("a[7] = 1;", 1170 + other), ("", 100 + 10 * from + other)] {
            let source = format!(
                "function automatic int f(); int a[int]; int q[$] = '{{0, 1}}; \
                 int keys[2] = '{{{from}, {other}}}; int r; {populate} \
                 r = a.{method}(keys[q.pop_front()]); \
                 return 1000*r + 100*q.size() + 10*keys[0] + keys[1]; endfunction"
            );
            let scope = scope_of_sv(&source);
            let mut diagnostics = Diagnostics::new();
            assert_eq!(
                eval_sv_diags(&scope, "f()", &mut diagnostics).and_then(|value| value.to_i128()),
                Some(expected),
                "{method}: {diagnostics:?}"
            );
            assert!(diagnostics.is_empty(), "{method}: {diagnostics:?}");
        }
    }
    // A pop from a missing associative entry creates it before the search.
    // The receiver may itself be a selected array, with a selector to evaluate once.
    for (method, from) in [("first", 1), ("last", 1), ("next", 1), ("prev", 9)] {
        let source = format!(
            "function automatic int f(); int a[2][int][$]; int keys[1] = '{{{from}}}; \
             int q[$] = '{{0, 1}}; int r; \
             r = a[q.pop_front()].{method}(keys[a[0][7].pop_back()]); \
             return 1000*r + 100*q.size() + 10*a[0].num() + keys[0]; endfunction"
        );
        let scope = scope_of_sv(&source);
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, "f()", &mut diagnostics).and_then(|value| value.to_i128()),
            Some(1117),
            "{method}: {diagnostics:?}"
        );
        assert!(diagnostics.is_empty(), "{method}: {diagnostics:?}");
    }
}

/// Direct runtime initializers also check the key iterator's write target.
#[test]
fn associative_array_iterators_check_runtime_initializer_targets() {
    for method in ["first", "last", "next", "prev"] {
        for (argument, valid) in [
            ("7", false),
            ("K", false),
            ("P", false),
            ("k + 1", false),
            ("a.num", false),
            ("q[0:1][0]", false),
            ("k[31:0]", false),
            ("k[7]", false),
            ("keys[0][7:0]", false),
            ("k", true),
            ("keys[0]", true),
            ("locked[0]", false),
            ("w", false),
            ("ws[0]", false),
        ] {
            let source = format!(
                "module m; int a[int]; const int K = 5; localparam int P = 5; \
                 int k; int keys[1]; const int locked[1] = '{{5}}; int q[$]; \
                 wire signed [31:0] w; wire signed [31:0] ws[2]; \
                 int r = a.{method}({argument}); endmodule"
            );
            let parse = Language::SystemVerilog.parse(&source);
            assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
            let mut scope = MapScope::new();
            let mut diagnostics = Diagnostics::new();
            for element in common::module_items(&parse) {
                scope.add_item(&element, &mut diagnostics);
            }
            if valid {
                assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
            } else {
                let [reported] = diagnostics.all()[..] else {
                    panic!("{source}: {diagnostics:?}");
                };
                let (start, end) = reported.range.as_usize();
                assert_eq!(&parse.source()[start..end], argument, "{source}");
                assert!(
                    reported.message.contains("shall be a variable")
                        || reported.message.contains("cannot assign to const variable"),
                    "{source}: {reported:?}"
                );
            }
        }
    }
}

/// A bit-select or a part-select of a packed variable is no argument a
/// key iterator writes its key into: §7.8.2 declares each of `first`,
/// `last`, `next` and `prev` with a `ref` formal, which takes a variable,
/// a member or an element of one and no selection of bits (IEEE 1800-2017
/// §13.5.2), as Verilator refuses them: the pinned 5.054 the part-select, the host build 5.050 each
/// form here. A dimension of a packed array and a member of a packed
/// struct select bits too. Each is an error at the argument, in a constant
/// function that runs and in one whose body is typed where no value is
/// read, as in the initializer of a runtime variable; a variable, a member
/// of a struct and an element of an array take the key as before.
#[test]
fn associative_array_iterators_report_a_packed_select_as_their_argument() {
    const TYPES: &str = "typedef struct packed { int x; shortint y; } p_t; \
                         typedef struct { int x; shortint y; } u_t;";
    const LOCALS: &str = "int a[int]; logic [63:0] k; p_t p; u_t s; int keys[1]; u_t us[1]; \
                          logic [3:0][7:0] m;";
    // The diagnostics of a module and the value its `R` takes.
    let check = |source: &str| {
        let parse = Language::SystemVerilog.parse(source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for element in common::module_items(&parse) {
            scope.add_item(&element, &mut diagnostics);
        }
        let value = scope.get("R").and_then(Binding::value).cloned();
        (parse, diagnostics, value)
    };
    for method in ["first", "last", "next", "prev"] {
        let body = |argument: &str| {
            format!(
                "function automatic int f(); {LOCALS} int r; a[5] = 5; \
                 r = a.{method}({argument}); return r; endfunction"
            )
        };
        for argument in [
            "k[31:0]",
            "k[7]",
            "p.x",
            "p.x[15:8]",
            "keys[0][7:0]",
            "us[0].y[7:0]",
            "m[1]",
            "m[1][3:0]",
        ] {
            for source in [
                format!(
                    "module m; {TYPES} {} localparam int R = f(); endmodule",
                    body(argument)
                ),
                format!(
                    "module m; {TYPES} {} int R = f(); endmodule",
                    body(argument)
                ),
                format!("module m; {TYPES} {LOCALS} int r = a.{method}({argument}); endmodule"),
            ] {
                let (parse, diagnostics, value) = check(&source);
                assert!(value.is_none(), "{source}");
                let [reported] = diagnostics.all()[..] else {
                    panic!("{source}: {:?}", diagnostics.all());
                };
                assert!(
                    reported
                        .message
                        .contains("not a bit select or a part select"),
                    "{source}: {}",
                    reported.message
                );
                let (start, end) = reported.range.as_usize();
                assert_eq!(
                    &parse.source()[start..end],
                    argument,
                    "{source}: the range is not `{argument}`"
                );
            }
        }
        for argument in ["k", "s.x", "keys[0]", "us[0].x"] {
            for source in [
                format!(
                    "module m; {TYPES} {} localparam int R = f(); int Q = f(); endmodule",
                    body(argument)
                ),
                format!("module m; {TYPES} {LOCALS} int r = a.{method}({argument}); endmodule"),
            ] {
                let (_, diagnostics, _) = check(&source);
                assert!(diagnostics.is_empty(), "{source}: {:?}", diagnostics.all());
            }
        }
    }
}

/// A qualified variable's binding can span more than one path segment.
/// Only selects after that binding select from its value (§7.8.2, §13.5.2).
#[test]
fn associative_array_iterators_report_packed_selects_of_qualified_variables() {
    struct Scope(MapScope);
    impl iapyx::typing::Resolver for Scope {
        fn lookup(&self, path: &[&str]) -> Option<Binding> {
            match path {
                ["p", name] | ["shadow", name] | [name] => self.0.lookup(&[name]),
                _ => None,
            }
        }
    }
    // A full binding of `shadow.k` takes precedence over the packed member of `shadow`.
    let scope = Scope(scope_of_sv(
        "int a[int]; int k; int keys[2]; struct { int x; } s; struct packed { int x; } packed_s; \
         struct packed { int k; } shadow;",
    ));
    for method in ["first", "last", "next", "prev"] {
        for (argument, valid) in [
            ("k", true),
            ("k[7:0]", false),
            ("p::k", true),
            ("p::k[7:0]", false),
            ("p::k[7]", false),
            ("p::keys[0]", true),
            ("p::keys[0][7:0]", false),
            ("p::s.x", true),
            ("p::s.x[7:0]", false),
            ("p::packed_s.x", false),
            ("p.k", true),
            ("p.k[7:0]", false),
            ("shadow.k", true),
            ("shadow.k[7:0]", false),
        ] {
            let expr = expr_sv(&format!("a.{method}({argument})"));
            let mut diagnostics = Diagnostics::new();
            Evaluator::new(&scope, &mut diagnostics).check_assignment(&expr, &DataType::int());
            if valid {
                assert!(
                    diagnostics.is_empty(),
                    "{method}({argument}): {diagnostics:?}"
                );
            } else {
                let [reported] = diagnostics.all()[..] else {
                    panic!("{method}({argument}): {diagnostics:?}");
                };
                assert_eq!(expr.text_at(reported.range), argument);
                assert!(
                    reported
                        .message
                        .contains("not a bit select or a part select"),
                    "{method}({argument}): {reported:?}"
                );
            }
        }
    }
}

/// A wildcard-indexed associative array has no one key type, so a key
/// iterator in a runtime initializer is unsupported at the method name,
/// as it is in a constant function (IEEE 1800-2017 §7.8.1).
#[test]
fn associative_array_iterators_report_a_wildcard_receiver_in_a_runtime_initializer() {
    for method in ["first", "last", "next", "prev"] {
        let source = format!("module m; int a[*]; int k; int r = a.{method}(k); endmodule");
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for element in common::module_items(&parse) {
            scope.add_item(&element, &mut diagnostics);
        }
        let [reported] = diagnostics.all()[..] else {
            panic!("{source}: {diagnostics:?}");
        };
        let (start, end) = reported.range.as_usize();
        assert_eq!(&parse.source()[start..end], method, "{source}");
        assert!(
            reported.message.contains("index type `*`"),
            "{source}: {reported:?}"
        );
    }
}

/// A `foreach` over an associative array of a constant function runs its
/// body once for each key the array holds when the loop starts, in the
/// order of the index type (IEEE 1800-2017 §12.7.5, §7.8). The loop
/// variable has the index type, belongs to the loop alone, and takes each
/// key in turn whatever the body assigns it; `break` and `continue` leave
/// the loop as they leave any other. A second loop variable iterates the
/// dimensions of the element, and an array that holds no entry runs no
/// pass. The keys are read when the loop starts, so an entry the body
/// deletes is still visited, where Verilator ends the loop.
#[test]
fn foreach_over_an_associative_array_takes_its_keys_in_order() {
    let scope = scope_of_sv(&format!(
        "{ASSOCIATIVE_ITERATORS}\n{ASSOCIATIVE_ITERATORS_RULE_ONLY}"
    ));
    for (text, expected) in [
        ("fe_strings()", 1_231_113),
        ("fe_ints()", 132),
        ("fe_unsigned_128()", 123),
        ("fe_assigned()", 1_234),
        ("fe_deleted()", 11_223_044),
        ("fe_break()", 12_134),
        ("fe_nested()", 1_234),
        ("fe_member()", 12),
        ("fe_bytes()", 275),
        ("fe_negative_bytes()", 527),
        ("fe_enums()", 13),
        ("fe_call()", 672),
        ("fe_shadow()", 15),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            eval_sv_diags(&scope, text, &mut diagnostics).and_then(|value| value.to_i128()),
            Some(expected),
            "{text}: {:?}",
            diagnostics.all()
        );
        assert!(diagnostics.is_empty(), "{text}: {:?}", diagnostics.all());
    }
}

/// A call that finds a key and a `foreach` over an associative array are
/// checked where no value is read: in a call a conditional does not take
/// and in the initializer of a runtime variable, an argument that is no
/// variable of the function, one of another type and a `const` one are
/// errors where they are written.
#[test]
fn finding_a_key_and_foreach_are_checked_where_no_value_is_read() {
    for (item, typed) in [
        ("localparam int R = 1 ? 0 : f();", Some(0)),
        ("int R = f();", None),
    ] {
        let source = format!(
            "module m; function automatic int f(); int a[string]; string s; int r = 0; \
             a.first(s); r = a.next(s); if (a.last(s)) r++; foreach (a[i]) r += a[i]; \
             return r; endfunction {item} endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for element in common::module_items(&parse) {
            scope.add_item(&element, &mut diagnostics);
        }
        assert!(
            diagnostics.all().is_empty(),
            "{source}: {:?}",
            diagnostics.all()
        );
        assert_eq!(
            scope
                .get("R")
                .and_then(Binding::value)
                .and_then(Value::to_i128),
            typed,
            "{source}"
        );
    }
    for (locals, body, construct, message) in [
        (
            "int a[string]; string s;",
            "a.first(\"k\");",
            "\"k\"",
            "the argument of `first` shall be a variable of the function, which takes the key \
             the method finds",
        ),
        (
            "int a[string]; int k;",
            "return a.last(k);",
            "k",
            "the argument of `last` is a variable of type `int`, and the method writes into it \
             an index of type `string`",
        ),
        (
            "int a[string]; int k;",
            "return a.next(k);",
            "k",
            "the argument of `next` is a variable of type `int`, and the method writes into it an \
             index of type `string`",
        ),
        (
            "int a[string]; const string k = \"k\";",
            "return a.prev(k);",
            "k",
            "cannot assign to const variable `k`",
        ),
        (
            "int a[*]; int k;",
            "return a.first(k);",
            "first",
            "the `first` method of an associative array with the index type `*` in a constant \
             function is not supported yet",
        ),
    ] {
        for item in ["localparam int R = f();", "int R = f();"] {
            let source = format!(
                "module m; function automatic int f(); {locals} {body} return 1; endfunction \
                 {item} endmodule"
            );
            let parse = Language::SystemVerilog.parse(&source);
            assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
            let mut scope = MapScope::new();
            let mut diagnostics = Diagnostics::new();
            for element in common::module_items(&parse) {
                scope.add_item(&element, &mut diagnostics);
            }
            assert!(
                scope.get("R").and_then(Binding::value).is_none(),
                "{source}"
            );
            let reported = diagnostics.all();
            assert_eq!(reported.len(), 1, "{body}: {:?}", reported);
            assert!(
                reported[0].message.contains(message),
                "{body}: {}",
                reported[0].message
            );
            let (start, end) = reported[0].range.as_usize();
            assert_eq!(
                &parse.source()[start..end],
                construct,
                "{body}: the range is not `{construct}`"
            );
        }
    }
    // The loop variable over the keys of an array indexed by strings is a
    // string where the body is typed without being run.
    let source = "module m; function automatic int f(); int a[string]; int n = 0; \
                  foreach (a[i]) n = n + i; return 1; endfunction int R = f(); endmodule";
    let parse = Language::SystemVerilog.parse(source);
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for element in common::module_items(&parse) {
        scope.add_item(&element, &mut diagnostics);
    }
    let [reported] = diagnostics.all()[..] else {
        panic!("{:?}", diagnostics.all());
    };
    assert!(
        reported
            .message
            .contains("`+` needs integral or real operands"),
        "{}",
        reported.message
    );
    let (start, end) = reported.range.as_usize();
    assert_eq!(&parse.source()[start..end], "n + i");
    // So is the loop variable over the keys of an associative array nested
    // in another dimension, through a typedef as through a dimension.
    for (locals, header) in [
        (
            "int a[2][string]; int n = 0;",
            "foreach (a[i, j]) n = n + j;",
        ),
        (
            "typedef int row_t[string]; row_t a[2]; int n = 0;",
            "foreach (a[i, j]) n = n + j;",
        ),
    ] {
        let source = format!(
            "module m; function automatic int f(); {locals} {header} return 1; endfunction \
             int R = f(); endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for element in common::module_items(&parse) {
            scope.add_item(&element, &mut diagnostics);
        }
        let [reported] = diagnostics.all()[..] else {
            panic!("{source}: {:?}", diagnostics.all())
        };
        assert!(
            reported
                .message
                .contains("`+` needs integral or real operands"),
            "{}",
            reported.message
        );
        let (start, end) = reported.range.as_usize();
        assert_eq!(&parse.source()[start..end], "n + j", "{source}");
    }
}

/// A call of a method of an associative array that breaks a rule is an
/// error where it is written (IEEE 1800-2017 §7.8): a method that gives no
/// value where a value is read, a wrong number of arguments, an empty or a
/// named argument, a key of another type than the index type, a key that is
/// not integral for the wildcard `*`, an index of another type, a method of
/// another kind of array, and a write to a `const` array. What is not read
/// is unsupported where it is written: `first`, `last`, `next` and `prev`
/// and a `foreach` for the index type `*`, `size` and a `delete` without
/// parentheses.
#[test]
fn associative_arrays_report_what_breaks_a_rule_where_it_is_written() {
    for (body, construct, message, unsupported) in [
        (
            "int x; x = a.delete(\"k\");",
            "delete",
            "the `delete` method of an associative array gives no value: it writes the array \
             it is called on, and is called as a statement",
            false,
        ),
        (
            "int x; x = a.delete();",
            "delete",
            "the `delete` method of an associative array gives no value: it writes the array \
             it is called on, and is called as a statement",
            false,
        ),
        (
            "return a.exists();",
            "a.exists()",
            "the `exists` method of an associative array takes 1 argument, not 0",
            false,
        ),
        (
            "return a.exists;",
            "exists",
            "`exists` is a method of an associative array: call it with parentheses and its required arguments",
            false,
        ),
        (
            "return a.exists(\"a\", \"b\");",
            "a.exists(\"a\", \"b\")",
            "the `exists` method of an associative array takes 1 argument, not 2",
            false,
        ),
        (
            "return a.num(1);",
            "a.num(1)",
            "the `num` method of an associative array takes no arguments, not 1",
            false,
        ),
        (
            "a.delete(\"k\", \"l\");",
            "a.delete(\"k\", \"l\")",
            "the `delete` method of an associative array takes 0 or 1 arguments, not 2",
            false,
        ),
        (
            "return a.exists(.k(\"a\"));",
            ".k(\"a\")",
            "the `exists` method takes no named argument",
            false,
        ),
        (
            "string s = \"a\"; int b[int]; return b.exists(s);",
            "s",
            "the argument of `exists` is a value of type `string`, and the method takes an \
             index of type `int`",
            false,
        ),
        (
            "string s = \"a\"; int b[int]; int x; x = b[s];",
            "s",
            "`s` is a value of type `string`, and the target has type `int`",
            false,
        ),
        (
            "string s = \"a\"; int b[int]; b.delete(s);",
            "s",
            "the argument of `delete` is a value of type `string`, and the method takes an \
             index of type `int`",
            false,
        ),
        (
            "string s = \"a\"; int w[*]; return w.exists(s);",
            "s",
            "the argument of `exists` is a value of type `string`, and the method takes an \
             integral index",
            false,
        ),
        (
            "int w[*]; return w.exists(1.5);",
            "1.5",
            "the argument of `exists` is a value of type `real`, and the method takes an \
             integral index",
            false,
        ),
        (
            "string s = \"a\"; int w[*]; return w[s];",
            "s",
            "the index of an associative array with the index type `*` shall be an integral \
             value, not a `string`",
            false,
        ),
        (
            "int w[*]; w[2.5] = 1;",
            "2.5",
            "the index of an associative array with the index type `*` shall be an integral \
             value, not a `real`",
            false,
        ),
        (
            "q.num();",
            "num",
            "`num` is not a method of a value of type `int $ [$]`",
            false,
        ),
        (
            "d.exists(0);",
            "exists",
            "`exists` is not a method of a value of type `int $ []`",
            false,
        ),
        (
            "a.push_back(1);",
            "push_back",
            "`push_back` is not a method of a value of type `int $ [string]`",
            false,
        ),
        (
            "int x; x = b[1:2];",
            "[1:2]",
            "an element of an array is selected by one index",
            false,
        ),
        (
            "int x; x = b[$];",
            "$",
            "`$` selects the last element of a queue, and `int $ [int]` is not a queue",
            false,
        ),
        (
            "c[\"k\"] = 1;",
            "c[\"k\"]",
            "cannot assign to const variable `c`",
            false,
        ),
        (
            "c.delete();",
            "c.delete",
            "cannot assign to const variable `c`",
            false,
        ),
        (
            "string s; a.first;",
            "first",
            "`first` is a method of an associative array: call it with parentheses and its \
             required arguments",
            false,
        ),
        (
            "string s; return a.first();",
            "a.first()",
            "the `first` method of an associative array takes 1 argument, not 0",
            false,
        ),
        (
            "string s; return a.first(s, s);",
            "a.first(s, s)",
            "the `first` method of an associative array takes 1 argument, not 2",
            false,
        ),
        (
            "string s; return a.first(.key(s));",
            ".key(s)",
            "the `first` method takes no named argument",
            false,
        ),
        (
            "string s; a.first(\"k\");",
            "\"k\"",
            "the argument of `first` shall be a variable of the function, which takes the key \
             the method finds",
            false,
        ),
        (
            "string s; a.last({s, \"k\"});",
            "{s, \"k\"}",
            "the argument of `last` shall be a variable of the function, which takes the key \
             the method finds",
            false,
        ),
        (
            "string s; int x; a.next(x);",
            "x",
            "the argument of `next` is a variable of type `int`, and the method writes into it \
             an index of type `string`",
            false,
        ),
        (
            "int b[int]; string s; a.prev(s); b.next(s);",
            "s",
            "the argument of `next` is a value of type `string`, and the method takes an \
             index of type `int`",
            false,
        ),
        (
            "const string k = \"k\"; a.first(k);",
            "k",
            "cannot assign to const variable `k`",
            false,
        ),
        (
            "int x; x = a.first(W);",
            "W",
            "a constant function shall only assign its own variables, its arguments and its \
             name, and `W` is none of them",
            false,
        ),
        (
            "int i; return w.first(i);",
            "first",
            "the `first` method of an associative array with the index type `*` in a constant \
             function is not supported yet",
            true,
        ),
        (
            "int n = 0; foreach (w[i]) n++;",
            "i",
            "`foreach` over an associative array with the index type `*` in a constant function \
             is not supported yet",
            true,
        ),
        (
            "int i; return q.first(i);",
            "first",
            "`first` is not a method of a value of type `int $ [$]`",
            false,
        ),
    ] {
        let source = format!(
            "module m; localparam int W = 3; function automatic int f(); int a[string]; \
             int b[int]; int w[*]; int q[$]; int d[]; const int c[string]; {body} return 1; \
             endfunction localparam int R = f(); endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(scope.get("R").and_then(Binding::value).is_none(), "{body}");
        let reported = diagnostics.all();
        assert_eq!(reported.len(), 1, "{body}: {:?}", reported);
        assert!(
            reported[0].message.contains(message),
            "{body}: {}",
            reported[0].message
        );
        assert_eq!(
            diagnostics.unsupported_constructs().len() == 1,
            unsupported,
            "{body}: {:?}",
            reported
        );
        let (start, end) = reported[0].range.as_usize();
        assert_eq!(
            &parse.source()[start..end],
            construct,
            "{body}: the range is not `{construct}`"
        );
    }
}

/// A write to an element of an associative array is typed where no value is
/// read: in an untaken call and in the initializer of a variable, its index
/// is read in the index type, and one of another type is an error at the
/// index, as where the function runs.
#[test]
fn associative_array_writes_are_typed_where_no_value_is_read() {
    for (item, name, typed) in [
        ("localparam int R = 1 ? 0 : f();", "R", Some(0)),
        ("int R = f();", "R", None),
    ] {
        let source = format!(
            "module m; function automatic int f(); int a[string]; a[\"x\"] = 1; a[\"x\"]++; \
             a[\"y\"] += a[\"x\"]; a.delete(\"y\"); return a.num() + a.exists(\"x\"); endfunction \
             {item} endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for element in common::module_items(&parse) {
            scope.add_item(&element, &mut diagnostics);
        }
        assert!(
            diagnostics.all().is_empty(),
            "{source}: {:?}",
            diagnostics.all()
        );
        assert_eq!(
            scope
                .get(name)
                .and_then(Binding::value)
                .and_then(Value::to_i128),
            typed,
            "{source}"
        );
    }
    for (locals, statement, construct, message) in [
        (
            "int a[string];",
            "a[1.5] = 1;",
            "1.5",
            "`1.5` is a value of type `real`, and the target has type `string`",
        ),
        (
            "int a[int]; string s = \"a\";",
            "a[s] = 1;",
            "s",
            "`s` is a value of type `string`, and the target has type `int`",
        ),
        (
            "int a[int]; string s = \"bad\";",
            "a[1] = s;",
            "s",
            "`s` is a value of type `string`, and the target has type `int`",
        ),
        (
            "typedef struct { int k; } row_t; row_t a[int];",
            "a[1] += a[2];",
            "a[1] += a[2]",
            "`+` needs integral or real operands",
        ),
        (
            "typedef struct { int k; } row_t; row_t a[int];",
            "++a[1];",
            "++a[1];",
            "`+` needs integral or real operands",
        ),
        (
            "typedef struct { int k; } row_t; row_t a[int];",
            "a[1]--;",
            "a[1]--;",
            "`-` needs integral or real operands",
        ),
        (
            "typedef struct { int k; } row_t; row_t a[int];",
            "for (int i = 0; i == 0; a[1]++) ;",
            "a[1]++",
            "`+` needs integral or real operands",
        ),
        (
            "int a[*];",
            "int x = a[2.5];",
            "2.5",
            "the index of an associative array with the index type `*` shall be an integral \
             value, not a `real`",
        ),
    ] {
        for item in [
            "localparam int R = 1 ? 0 : f();",
            "localparam int R = f();",
            "int R = f();",
        ] {
            let source = format!(
                "module m; function automatic int f(); {locals} {statement} return 1; endfunction \
                 {item} endmodule"
            );
            let parse = Language::SystemVerilog.parse(&source);
            assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
            let mut scope = MapScope::new();
            let mut diagnostics = Diagnostics::new();
            for element in common::module_items(&parse) {
                scope.add_item(&element, &mut diagnostics);
            }
            let [error] = diagnostics.errors() else {
                panic!("{source}: {:?}", diagnostics.all())
            };
            assert!(
                error.message.contains(message),
                "{source}: {}",
                error.message
            );
            let (start, end) = error.range.as_usize();
            assert_eq!(
                &parse.source()[start..end],
                construct,
                "{source}: the range is not `{construct}`"
            );
        }
    }
}

#[test]
fn a_runtime_initializer_can_call_a_function_with_hierarchical_reads() {
    let source = "module m; int state = 3; \
                  function automatic int f(); return m.state; endfunction \
                  int R = f(); endmodule";
    let parse = Language::SystemVerilog.parse(source);
    assert!(parse.is_ok(), "{}", parse.render("m.sv"));
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for element in common::module_items(&parse) {
        scope.add_item(&element, &mut diagnostics);
    }
    assert!(diagnostics.is_empty(), "{:?}", diagnostics.all());
    assert_eq!(scope.get("R").and_then(Binding::ty), Some(&DataType::int()));
}

#[test]
fn a_runtime_initializer_rejects_writes_to_a_const_associative_array() {
    for (statement, target) in [
        ("a[1] = 7;", "a[1]"),
        ("a[1] += 2;", "a[1]"),
        ("++a[1];", "a[1]"),
        ("a[1]--;", "a[1]"),
        ("a.delete();", "a.delete"),
        ("void'(a.delete(1));", "a.delete"),
    ] {
        let source = format!(
            "module m; function automatic int f(); const int a[int]; {statement} \
             return 0; endfunction int R = f(); endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for element in common::module_items(&parse) {
            scope.add_item(&element, &mut diagnostics);
        }
        let [error] = diagnostics.errors() else {
            panic!("{source}: {:?}", diagnostics.all());
        };
        assert!(diagnostics.unsupported_constructs().is_empty(), "{source}");
        assert_eq!(error.message, "cannot assign to const variable `a`");
        let (start, end) = error.range.as_usize();
        assert_eq!(&source[start..end], target, "{source}");
    }
}

/// A `return` of a value that is not an `int` is an error where the function
/// runs, in an untaken call and in the initializer of a variable alike: a
/// `delete` gives no value, and a `string` is no `int`.
#[test]
fn a_returned_associative_array_value_is_typed_where_no_value_is_read() {
    for (body, construct) in [
        ("int a[int]; return a.delete(0);", "a.delete(0)"),
        ("int a[int]; string s = \"bad\"; return s;", "s"),
    ] {
        for item in [
            "localparam int R = f();",
            "localparam int R = 1 ? 17 : f();",
            "int R = f();",
        ] {
            let source = format!(
                "module m; function automatic int f(); {body} endfunction {item} endmodule"
            );
            let parse = Language::SystemVerilog.parse(&source);
            assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
            let mut scope = MapScope::new();
            let mut diagnostics = Diagnostics::new();
            for element in common::module_items(&parse) {
                scope.add_item(&element, &mut diagnostics);
            }
            let [error] = diagnostics.errors() else {
                panic!("{source}: {:?}", diagnostics.all())
            };
            let (start, end) = error.range.as_usize();
            let found = &parse.source()[start..end];
            // The running call reports a `delete` at its method name.
            assert!(
                found == construct || (construct == "a.delete(0)" && found == "delete"),
                "{source}: `{found}`: {}",
                error.message
            );
        }
    }
}

#[test]
fn variable_initializers_check_reachable_function_bodies_once() {
    let declarations = r#"
        int n;
        function automatic int leaf();
            int a[int];
            string s = "bad";
            a[0] = s;
            return 0;
        endfunction
        function automatic int recur(input int i);
            begin : done
                if (i == 0) disable done;
                return recur(i - 1);
            end
            return n + leaf() + leaf();
        endfunction
    "#;
    for (initializer, errors) in [("type(leaf()) == type(int)", 0), ("recur(n)", 1)] {
        let source = format!("module m; {declarations} int v = {initializer}; endmodule");
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{diagnostics:?}"
        );
        assert_eq!(diagnostics.errors().len(), errors, "{diagnostics:?}");
        if let Some(error) = diagnostics.errors().first() {
            let (start, end) = error.range.as_usize();
            assert_eq!(&source[start..end], "s");
            assert!(error.message.contains("the target has type `int`"));
        }
    }
}

/// Each entry an associative array holds counts against the constant width
/// limit by the bits of its key and of its element, as an element appended
/// to a queue does, and a `delete` gives them back: 8192 entries of a
/// `longint` key and a `longint` element, 128 bits each, fill the limit, and
/// one more is reported.
#[test]
fn associative_arrays_count_their_entries_against_the_width_limit() {
    let source = "module m; function automatic int f(); longint a[longint]; \
                  for (longint i = 0; i < 8193; i++) a[i] = i; return a.num(); endfunction \
                  localparam int R = f(); endmodule";
    let parse = Language::SystemVerilog.parse(source);
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(
        scope.get("R").and_then(Binding::value).is_none(),
        "{source}"
    );
    assert!(
        diagnostics
            .errors()
            .iter()
            .any(|d| d.message.contains("the widest a value may be")),
        "{:?}",
        diagnostics.all()
    );
    let scope = scope_of_sv(
        "function automatic int again();
           longint a[longint];
           for (longint i = 0; i < 8192; i++) a[i] = i;
           a.delete(5);
           a[16383] = 7;
           return a.num();
         endfunction",
    );
    assert_eq!(eval_sv(&scope, "again()").to_i128(), Some(8192));
}

#[test]
fn associative_array_missing_row_reports_its_width_at_the_select() {
    for (body, expected) in [
        ("return KEY;", 0),
        ("return present.exists(KEY);", 1),
        ("return present[KEY];", 7),
        ("present[KEY] = 9; return present[0];", 9),
        ("present.delete(KEY); return present.num();", 0),
    ] {
        for length in [32768, 32769] {
            // A failed function call still has its declared return type.
            for (key, select) in [
                ("rows[5][0]", "[5]"),
                ("read_key()", "[5]"),
                ("queues[5][2][0]", "[2]"),
                ("queues[5][$][0]", "[$]"),
            ] {
                let source = format!(
                    "module m;
                       function automatic int read_key();
                         bit [31:0] rows[int][{length}]; return rows[5][0];
                       endfunction
                       function automatic int f();
                         bit [31:0] rows[int][{length}];
                         bit [31:0] queues[int][$][{length}];
                         int present[int];
                         present[0] = 7; {}
                       endfunction
                       localparam int R = f();
                     endmodule",
                    body.replace("KEY", key)
                );
                let parse = Language::SystemVerilog.parse(&source);
                assert!(parse.is_ok(), "{}", parse.render("m.sv"));
                let mut scope = MapScope::new();
                let mut diagnostics = Diagnostics::new();
                for item in common::module_items(&parse) {
                    scope.add_item(&item, &mut diagnostics);
                }
                let result = scope.get("R").and_then(Binding::value);
                if length == 32768 {
                    assert!(diagnostics.is_empty(), "{source}: {:?}", diagnostics.all());
                    assert_eq!(result.and_then(Value::to_i128), Some(expected), "{source}");
                } else {
                    assert!(result.is_none(), "{source}: {result:?}");
                    let errors = diagnostics.all();
                    let [error] = errors.as_slice() else {
                        panic!("{source}: {errors:?}");
                    };
                    assert_eq!(error.message, "the default value would be 1048608 bits wide: the widest a value may be is 1048576", "{source}");
                    let (start, end) = error.range.as_usize();
                    assert_eq!(&source[start..end], select, "{source}");
                }
            }
        }
    }
}

/// The index type an associative array declares is the keyword or the
/// typedef name in brackets (IEEE 1800-2017 §7.8), and shall be an integral
/// type or `string`: another is an error at the dimension.
#[test]
fn associative_array_index_types_are_integral_or_a_string() {
    let scope = scope_of_sv(
        "typedef int key_t; typedef enum int { E0, E1 } e_t; \
         int a[key_t]; int b[e_t]; int c[byte]; int d[*]; int e[string]; byte f[time];",
    );
    let ty = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    assert_eq!(ty("a").to_string(), "int $ [int]");
    assert_eq!(ty("b").to_string(), "int $ [enum int { E0, E1 }]");
    assert_eq!(ty("c").to_string(), "int $ [byte]");
    assert_eq!(ty("d").to_string(), "int $ [*]");
    assert_eq!(ty("e").to_string(), "int $ [string]");
    assert_eq!(ty("f").to_string(), "byte $ [time]");
    for (declarations, construct, message) in [
        (
            "int a[real];",
            "[real]",
            "the index type of an associative array shall be an integral type or `string`, not \
             `real`",
        ),
        (
            "typedef struct { int x; } s_t; int a[s_t];",
            "[s_t]",
            "the index type of an associative array shall be an integral type or `string`, not \
             `struct { int x }`",
        ),
    ] {
        assert_eq!(
            one_diagnostic(declarations),
            (message.to_owned(), construct.to_owned())
        );
    }
}

#[test]
fn associative_array_packed_keys_use_the_declared_width_and_sign() {
    let scope = scope_of_sv(
        "typedef bit signed [1:0][3:0] key_t;
         int a[bit signed [1:0][3:0]]; int b[key_t];
         typedef bit [3:0] nibble_t; int c[nibble_t [1:0]]; int d[bit [1:0][3:0]];
         function automatic int packed_keys();
           int a[bit [7:0]]; a[2] = 4; a[4] = 7;
           return 100*a.num() + 10*a[2] + a[4];
         endfunction",
    );
    assert_eq!(eval_sv(&scope, "packed_keys()").to_i128(), Some(247));
    assert_eq!(scope.get("a").unwrap().ty(), scope.get("b").unwrap().ty());
    assert_eq!(scope.get("c").unwrap().ty(), scope.get("d").unwrap().ty());
}

#[test]
fn associative_array_queue_entries_append_at_the_first_index() {
    let scope = scope_of_sv(
        r#"function automatic int first_write();
             int a[string][$]; a["k"][0] = 5;
             return 10*a["k"].size() + a["k"][0];
           endfunction
           function automatic int indexed_writes();
             int a[string][$]; a["k"][0]++; a["k"][1] = 3;
             a["k"][0] += 1;
             return 100*a["k"].size() + 10*a["k"][0] + a["k"][1];
           endfunction
           function automatic int past_end();
             int a[string][$]; a["k"][2] = 9;
             return 10*a.num() + a["k"].size();
           endfunction"#,
    );
    assert_eq!(eval_sv(&scope, "first_write()").to_i128(), Some(15));
    assert_eq!(eval_sv(&scope, "indexed_writes()").to_i128(), Some(223));
    assert_eq!(eval_sv(&scope, "past_end()").to_i128(), Some(10));
}

#[test]
fn associative_array_methods_create_missing_entries_along_the_receiver() {
    let scope = scope_of_sv(
        r#"function automatic int nested_push();
             int a[string][string][$]; a["x"]["y"].push_back(3);
             return 10*a.num() + a["x"]["y"].size();
           endfunction
           typedef struct { int q[$]; } record_t;
           function automatic int member_push();
             record_t a[string]; a["k"].q.push_back(4);
             return 10*a.num() + a["k"].q[0];
           endfunction
           function automatic int nested_delete();
             int a[string][string]; a["x"].delete("y");
             return 10*a.num() + a["x"].num();
           endfunction
           function automatic int missing_queue();
             int a[string][$][$][$]; a["k"][3][0].push_back(5);
             return 10*a.num() + a["k"].size();
           endfunction"#,
    );
    assert_eq!(eval_sv(&scope, "nested_push()").to_i128(), Some(11));
    assert_eq!(eval_sv(&scope, "member_push()").to_i128(), Some(14));
    assert_eq!(eval_sv(&scope, "nested_delete()").to_i128(), Some(10));
    assert_eq!(eval_sv(&scope, "missing_queue()").to_i128(), Some(10));
}

#[test]
fn associative_array_methods_reach_the_last_queue_element() {
    let scope = scope_of_sv(
        r#"typedef int assoc_t[string];
           function automatic int last_delete();
             assoc_t q[$]; assoc_t a; a["k"] = 5;
             q.push_back(a); q.push_back(a); q[$].delete("k");
             return 10*q[0].exists("k") + q[$].exists("k");
           endfunction
           typedef int queues_t[string][$];
           function automatic int last_push();
             queues_t q[$]; queues_t a; q.push_back(a);
             q[$]["k"].push_back(4);
             return 10*q[$].num() + q[$]["k"][0];
           endfunction"#,
    );
    assert_eq!(eval_sv(&scope, "last_delete()").to_i128(), Some(10));
    assert_eq!(eval_sv(&scope, "last_push()").to_i128(), Some(14));
}

#[test]
fn associative_array_delete_refunds_the_declared_element_width() {
    let scope = scope_of_sv(
        "function automatic int delete_one();
           shortreal a[int]; a[1] = 1.0; a.delete(1); return a.num();
         endfunction
         function automatic int delete_all();
           shortreal a[int]; a[1] = 1.0; a[2] = 2.0; a.delete(); return a.num();
         endfunction",
    );
    assert_eq!(eval_sv(&scope, "delete_one()").to_i128(), Some(0));
    assert_eq!(eval_sv(&scope, "delete_all()").to_i128(), Some(0));
}

#[test]
fn associative_array_wildcard_keys_have_one_identity_in_either_write_order() {
    let scope = scope_of_sv(common::ASSOCIATIVE_KEYS);
    for call in ["wildcard_key(0)", "wildcard_key(1)"] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(1), "{call}");
    }
}

#[test]
fn associative_array_num_evaluates_its_receiver_once() {
    for method in ["num()", "num"] {
        for (index, expected) in [("keys.pop_front()", 11), ("pick()", 12)] {
            let scope = scope_of_sv(&format!(
                "function automatic int pick(); return 1; endfunction
                 function automatic int count();
                   int a[2][int]; int keys[$] = '{{1, 0}}; int n;
                   a[1][3] = 7;
                   n = a[{index}].{method};
                   return 10*n + keys.size();
                 endfunction"
            ));
            assert_eq!(
                eval_sv(&scope, "count()").to_i128(),
                Some(expected),
                "a[{index}].{method}"
            );
        }
    }
}

#[test]
fn associative_array_exists_observes_its_argument_side_effects() {
    let scope = scope_of_sv(
        &[
            common::ASSOCIATIVE_KEYS,
            "function automatic int selected_receiver();
           int a[2][int][$]; int receivers[$] = '{1, 0}; int keys[$] = '{0, 7}; int found;
           found = a[receivers.pop_front()].exists(a[1][keys.pop_front()].pop_back());
           return 1000*found + 100*a[1].num() + 10*receivers.size() + keys.size();
         endfunction",
        ]
        .concat(),
    );
    for (call, expected) in [
        ("temporary_key()", 11),
        ("inline_key()", 11),
        ("selected_receiver()", 1111),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
    }
}

// ---- assignment patterns for an associative array (IEEE 1800-2017 §10.9.2, §7.8) ----

/// An assignment pattern gives an associative array its entries (IEEE
/// 1800-2017 §10.9.2, §7.8): each `key: value` entry gives its key an
/// entry, in the order the entries are written, the key read as an index of
/// the array is, in the index type of a declared one and integral for the
/// wildcard `*`, and the value in the element type, by an assignment and in
/// the initializer of a local, over a member of a struct and an element of
/// an array, for `int`, string and struct elements, and an empty pattern
/// gives none. A later write, `delete`, `first`, `next`, `foreach` and an
/// `input` argument read the entries as they read the entries of a write.
/// Verilator 5.050 reads the same function bodies at run time, as
/// `typing_differential.rs::assignment_patterns_for_associative_arrays_match_verilator_at_runtime`
/// compares.
#[test]
fn assignment_patterns_give_an_associative_array_its_entries() {
    let scope = scope_of_sv(common::ASSOCIATIVE_PATTERNS);
    for (call, expected) in [
        ("ap_strings()", 212),
        ("ap_initialized()", 212),
        ("ap_ints()", 257),
        ("ap_bytes()", 256),
        ("ap_enums()", 51),
        ("ap_wildcard()", 257),
        ("ap_empty()", 0),
        ("ap_structs()", 41),
        ("ap_member()", 22),
        ("ap_through_call()", 272),
        ("ap_then_written()", 123),
        ("ap_looped()", 12),
        ("ap_converted()", 38),
        ("ap_replaced()", 19),
        ("ap_in_a_branch(1)", 21),
        ("ap_in_a_branch(0)", 19),
        ("ap_in_a_loop()", 31),
        ("ap_element()", 223),
        ("ap_string_elements()", 221),
        ("ap_deleted()", 213),
        ("ap_parameter_key()", 256),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
    }
}

/// What an assignment pattern for an associative array reads that Verilator
/// 5.050 does not read (IEEE 1800-2017 §10.9.2, §7.8), checked against the
/// standard alone: an entry that is an array of a fixed size, keys of the
/// wildcard index type that keep the width they are written with, an
/// element of `real`, `shortint` and `bit` that takes its conversion, and a
/// local parameter of the type, which holds the entries a pattern gives it,
/// read by key, the default value of the element type where no entry is,
/// alone, inside a struct and inside an array.
#[test]
fn assignment_patterns_for_an_associative_array_read_what_verilator_does_not() {
    let scope = scope_of_sv(
        r#"typedef struct { int a[string]; int z; } lp_rec_t;
           localparam int A[string] = '{"x": 5, "y": 6};
           localparam int B = A["x"] * 10 + A["y"] + A["z"];
           localparam lp_rec_t R = '{a: '{"x": 3}, z: 7};
           localparam int C = R.a["x"] * 10 + R.z;
           localparam int D[2][string] = '{'{"x": 1, "y": 2}, '{"z": 3}};
           localparam int E = D[0]["y"] * 10 + D[1]["z"] + D[1]["x"];
           localparam int F[string] = '{}; localparam int G = F["x"];
           function automatic int rows_of_a_fixed_size();
             int a[string][2];
             a = '{"x": '{1, 2}, "y": '{3, 4}};
             return a.num() * 100 + a["y"][1] * 10 + a["x"][0];
           endfunction
           function automatic int wildcard_widths();
             int a[*];
             a = '{8'd3: 30, 8'shFF: 40, 16'd9: 50};
             return a.num() * 1000 + a[3] * 10 + a[9];
           endfunction
           function automatic int real_elements();
             real a[string];
             a = '{"x": 1.5, "y": 2};
             return int'(a["x"] * 10 + a["y"]);
           endfunction
           function automatic int shortint_elements();
             shortint a[string];
             a = '{"x": 70000, "y": -1};
             return a["x"] + a["y"];
           endfunction
           function automatic int bit_elements();
             bit a[string];
             a = '{"x": 1'b1, "y": 'x};
             return a["x"] * 10 + a["y"];
           endfunction"#,
    );
    for (constant, expected) in [("B", 56), ("C", 37), ("E", 23), ("G", 0)] {
        assert_eq!(
            scope.get(constant).and_then(Binding::value),
            Some(&Value::int(expected, 32, Sign::Signed)),
            "{constant}"
        );
    }
    for (call, expected) in [
        ("rows_of_a_fixed_size()", 241),
        ("wildcard_widths()", 3350),
        ("real_elements()", 17),
        ("shortint_elements()", 4463),
        ("bit_elements()", 10),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
    }
}

/// A `default: value` entry of an assignment pattern for an associative
/// array gives no key an entry (IEEE 1800-2017 §10.9, §7.8): its value,
/// read in the element type, is what a read of a key without an entry takes
/// from then on, in place of the default value of the element type, written
/// alone, after the entries and before them. `num`, `exists`, `first` and
/// `foreach` see the entries alone. `++`, a compound assignment and a write
/// to a member, to bits and through a method of an element the key has none
/// of start from it; `delete` leaves it; a copy of the array and an `input`
/// argument take it; a pattern without one ends it. `==` compares the
/// entries alone. Verilator 5.050 reads the same function bodies at run
/// time, as
/// `typing_differential.rs::defaults_of_associative_array_patterns_match_verilator_at_runtime`
/// compares.
#[test]
fn a_default_entry_gives_an_associative_array_what_a_key_without_an_entry_reads() {
    let scope = scope_of_sv(common::ASSOCIATIVE_DEFAULTS);
    for (call, expected) in common::ASSOCIATIVE_DEFAULT_RESULTS {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
    }
}

#[test]
fn associative_defaults_fill_the_parts_of_aggregate_elements() {
    let scope = scope_of_sv(
        "typedef struct { int x; int y; } pair_t;
         localparam int A[int][2] = '{default: 7};
         localparam pair_t S[int] = '{default: 7};
         localparam int ROW = A[1][0] * 10 + A[1][1];
         localparam int RECORD = S[1].x * 10 + S[1].y;",
    );
    for name in ["ROW", "RECORD"] {
        assert_eq!(eval_sv(&scope, name).to_i128(), Some(77), "{name}");
    }
}

#[test]
fn associative_defaults_charge_the_completed_write_to_a_missing_key() {
    let scope = scope_of_sv(
        r#"localparam string BIG = {65536{"x"}};
           typedef struct { string s; int n; } record_t;
           function automatic int write_whole();
             string a[int] = '{default: BIG};
             a[0] = "y";
             return a[0].len();
           endfunction
           function automatic int pop_default();
             string a[int][$] = '{default: '{BIG, "y"}};
             string removed = a[0].pop_front();
             return removed.len() + a[0][0].len();
           endfunction
           function automatic int shorten_member();
             record_t a[int] = '{default: '{BIG, 7}};
             a[0].s = "y";
             return a[0].n;
           endfunction
           function automatic int pop_small_element();
             string a[int][$] = '{default: '{BIG, "y"}};
             string removed = a[0].pop_back();
             return removed.len();
           endfunction"#,
    );
    for (call, expected) in [
        ("write_whole()", 1),
        ("pop_default()", 65537),
        ("shorten_member()", 7),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
    }
    // Removing the one-byte string still leaves BIG in both the default
    // and the new entry. Count the key and the retained default queue too.
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "pop_small_element()", &mut diagnostics).is_none());
    assert_eq!(
        diagnostics.messages(),
        ["the constant would be 1048616 bits wide: the widest a value may be is 1048576"]
    );
}

/// What the `default` of an assignment pattern for an associative array
/// reads that Verilator 5.050 does not read as this crate does (IEEE
/// 1800-2017 §10.9, §7.8), checked against the standard alone: a local
/// parameter of the type, alone, inside a struct and inside an array, whose
/// keys without an entry read the value of its `default`; a read of such a
/// key, which gives the key no entry, where Verilator gives it one; an
/// entry that is an array of a fixed size; a key that is not known, which
/// names no entry and reads the `default`; a `default` with an `x` and a
/// `z`, read as it is written; and a bit-vector query and `inside`, which
/// read the elements of the entries and not the `default`. The value counts
/// against the width limit as an element without a key does: 8191 entries
/// of a `longint` key and a `longint` element fit beside it, and one more
/// is reported.
#[test]
fn a_default_of_an_associative_array_reads_what_verilator_does_not() {
    let scope = scope_of_sv(
        r#"typedef struct { int a[string]; int z; } ld_rec_t;
           localparam int A[string] = '{"x": 5, default: 7};
           localparam int B = A["x"] * 10 + A["q"];
           localparam ld_rec_t R = '{a: '{default: 3}, z: 7};
           localparam int C = R.a["k"] * 10 + R.z;
           localparam int D[2][string] = '{'{"x": 1, default: 2}, '{default: 4}};
           localparam int E = D[0]["x"] * 100 + D[0]["y"] * 10 + D[1]["x"];
           localparam logic [3:0] F[int] = '{default: 4'b1x0z};
           localparam bit G = F[0] === 4'b1x0z;
           localparam int H = $countones(A) * 10 + (7 inside {A});
           function automatic int read_gives_no_entry();
             int a[string] = '{"x": 1, default: 9};
             int r = a["q"];
             return r * 10 + a.num();
           endfunction
           function automatic int rows_of_a_fixed_size();
             int a[int][2] = '{default: '{3, 4}};
             a[7][0] = 1;
             return a.num() * 1000 + a[7][0] * 100 + a[7][1] * 10 + a[8][0];
           endfunction
           function automatic int key_not_known();
             int a[integer] = '{1: 1, default: 9};
             integer k = 'x;
             a[k] = 5;
             return a[k] * 10 + a.num();
           endfunction
           function automatic int fits_the_limit();
             longint a[longint] = '{default: 1};
             for (longint i = 0; i < 8191; i++) a[i] = i;
             return a.num();
           endfunction"#,
    );
    for (constant, expected) in [("B", 57), ("C", 37), ("E", 124), ("H", 20)] {
        assert_eq!(
            scope.get(constant).and_then(Binding::value),
            Some(&Value::int(expected, 32, Sign::Signed)),
            "{constant}"
        );
    }
    assert_eq!(
        scope.get("G").and_then(Binding::value),
        Some(&Value::bit(true))
    );
    for (call, expected) in [
        ("read_gives_no_entry()", 91),
        ("rows_of_a_fixed_size()", 1143),
        ("key_not_known()", 91),
        ("fits_the_limit()", 8191),
    ] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
    }
    let source = "module m; function automatic int f(); longint a[longint] = '{default: 1}; \
                  for (longint i = 0; i < 8192; i++) a[i] = i; return a.num(); endfunction \
                  localparam int R = f(); endmodule";
    let parse = Language::SystemVerilog.parse(source);
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    assert!(
        scope.get("R").and_then(Binding::value).is_none(),
        "{source}"
    );
    assert!(
        diagnostics
            .errors()
            .iter()
            .any(|d| d.message.contains("the widest a value may be")),
        "{:?}",
        diagnostics.all()
    );
}

/// An assignment pattern for an associative array reports where it is
/// written what breaks a rule (IEEE 1800-2017 §10.9.2, §7.8): a pattern
/// with a value that has no key, a key that is not known, a key two entries
/// give a value, a key of another type than the index type, a key that is
/// not integral for the wildcard `*`, a value that cannot take the element
/// type, the value of a `default` that cannot, and a second `default`. A
/// data type as a key is not read yet, and a pattern that mixes values
/// without a key and entries with one is unsupported, as it is for any
/// array.
#[test]
fn assignment_patterns_for_an_associative_array_report_what_breaks_a_rule_where_it_is_written() {
    for (locals, body, construct, message, unsupported) in [
        (
            "int a[string];",
            "a = '{1, 2};",
            "'{1, 2}",
            "an assignment pattern for an associative array gives each entry its key, as \
             `key: value`",
            false,
        ),
        (
            "int a[string];",
            "int b[string]; b = '{}; a = '{3}; a = b;",
            "'{3}",
            "an assignment pattern for an associative array gives each entry its key, as \
             `key: value`",
            false,
        ),
        (
            "int a[string];",
            "a = '{\"x\": 1, 2};",
            "2",
            "an assignment pattern that mixes values with no key and entries with a key",
            true,
        ),
        (
            "int a[integer];",
            "a = '{5: 1, 'x: 2};",
            "'x",
            "the key `'x` of an entry of an assignment pattern has an `x` or a `z`",
            false,
        ),
        (
            "int a[integer];",
            "a = '{5: 1, 4'bz100: 2};",
            "4'bz100",
            "the key `4'bz100` of an entry of an assignment pattern has an `x` or a `z`",
            false,
        ),
        (
            "int a[string];",
            "a = '{\"x\": 1, \"x\": 2};",
            "\"x\"",
            "two entries of the assignment pattern give a value to the key `\"x\"` of \
             `int $ [string]`",
            false,
        ),
        (
            "int a[byte];",
            "a = '{200: 1, -56: 2};",
            "-56",
            "two entries of the assignment pattern give a value to the key `-56` of \
             `int $ [byte]`",
            false,
        ),
        (
            "int a[string];",
            "a = '{default: 1, \"x\": 1, default: 2};",
            "default: 2",
            "the assignment pattern has a `default` entry already",
            false,
        ),
        (
            "parameter string S = \"s\"; int a[string];",
            "a = '{\"x\": 1, default: S};",
            "S",
            "`S` is a value of type `string`, and this element of the assignment pattern has \
             type `int`",
            false,
        ),
        (
            "int a[string];",
            "a = '{default: '{1, 2}};",
            "'{1, 2}",
            "the assignment pattern has 2 values, and `int` has 32 elements",
            false,
        ),
        (
            "int a[string];",
            "a = '{int: 5, \"x\": 1};",
            "int",
            "a data type as the key of an entry of an assignment pattern for an associative \
             array",
            true,
        ),
        (
            "typedef int t_t; int a[string];",
            "a = '{t_t: 5, \"x\": 1};",
            "t_t",
            "a data type as the key of an entry of an assignment pattern for an associative \
             array",
            true,
        ),
        (
            "parameter string S = \"k\"; int a[int];",
            "a = '{S: 1};",
            "S",
            "`S` is a value of type `string`, and the target has type `int`",
            false,
        ),
        (
            "parameter string S = \"k\"; int w[*];",
            "w = '{S: 1};",
            "S",
            "the index of an associative array with the index type `*` shall be an integral \
             value, not a `string`",
            false,
        ),
        (
            "int w[*];",
            "w = '{1.5: 1};",
            "1.5",
            "the index of an associative array with the index type `*` shall be an integral \
             value, not a `real`",
            false,
        ),
        (
            "parameter string S = \"s\"; int a[string];",
            "a = '{\"x\": 1, \"y\": S};",
            "S",
            "`S` is a value of type `string`, and this element of the assignment pattern has \
             type `int`",
            false,
        ),
        (
            "int a[string];",
            "a = '{\"x\": '{1, 2}};",
            "'{1, 2}",
            "the assignment pattern has 2 values, and `int` has 32 elements",
            false,
        ),
    ] {
        let source = format!(
            "module m; function automatic int f(); {locals} {body} return 1; endfunction \
             localparam int R = f(); endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{body}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert!(scope.get("R").and_then(Binding::value).is_none(), "{body}");
        let reported = diagnostics.all();
        assert_eq!(reported.len(), 1, "{body}: {:?}", reported);
        assert!(
            reported[0].message.contains(message),
            "{body}: {}",
            reported[0].message
        );
        assert_eq!(
            diagnostics.unsupported_constructs().len() == 1,
            unsupported,
            "{body}: {:?}",
            reported
        );
        let (start, end) = reported[0].range.as_usize();
        assert_eq!(
            &parse.source()[start..end],
            construct,
            "{body}: the range is not `{construct}`"
        );
    }
}

/// An assignment pattern for an associative array is typed where no value is
/// read: in an untaken call and in the initializer of a runtime variable,
/// each key in the index type and each value in the element type, the value
/// of a `default` among them, and a key or a value of another type and a
/// second `default` are errors where they are written, as where the
/// function runs.
#[test]
fn assignment_patterns_for_an_associative_array_are_typed_where_no_value_is_read() {
    for (item, name, typed) in [
        ("localparam int R = 1 ? 0 : f();", "R", Some(0)),
        ("int R = f();", "R", None),
    ] {
        let source = format!(
            "module m; function automatic int f(); int a[string]; int b[string] = '{{\"z\": 3}}; \
             int c[string] = '{{default: 4}}; \
             a = '{{\"x\": 1, \"y\": 2}}; c = '{{\"w\": 1, default: 5}}; \
             return a.num() + b.num() + c[\"v\"]; endfunction \
             {item} endmodule"
        );
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for element in common::module_items(&parse) {
            scope.add_item(&element, &mut diagnostics);
        }
        assert!(
            diagnostics.all().is_empty(),
            "{source}: {:?}",
            diagnostics.all()
        );
        assert_eq!(
            scope
                .get(name)
                .and_then(Binding::value)
                .and_then(Value::to_i128),
            typed,
            "{source}"
        );
    }
    for (declaration, construct, message) in [
        ("int a[string] = '{\"x\": 1, \"y\": 2};", "", ""),
        ("int a[string] = '{};", "", ""),
        ("int a[string] = '{\"x\": 1, default: 2};", "", ""),
        ("byte a[*] = '{default: 300};", "", ""),
        (
            "string a[string] = '{default: 1.5};",
            "1.5",
            "`1.5` is a value of type `real`, and this element of the assignment pattern has \
             type `string`",
        ),
        (
            "int a[string] = '{default: 1, default: 2};",
            "default: 2",
            "the assignment pattern has a `default` entry already",
        ),
        (
            "parameter string S = \"k\"; int a[int] = '{S: 1};",
            "S",
            "`S` is a value of type `string`, and the target has type `int`",
        ),
        (
            "string a[string] = '{\"x\": 1.5};",
            "1.5",
            "`1.5` is a value of type `real`, and this element of the assignment pattern has \
             type `string`",
        ),
        (
            "parameter string S = \"k\"; int w[*] = '{S: 1};",
            "S",
            "the index of an associative array with the index type `*` shall be an integral \
             value, not a `string`",
        ),
        (
            "int a[string] = '{1, 2};",
            "'{1, 2}",
            "an assignment pattern for an associative array gives each entry its key, as \
             `key: value`",
        ),
    ] {
        let source = format!("module m;\n{declaration}\nendmodule\n");
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{declaration}: {}", parse.render("m.sv"));
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        let reported = diagnostics.all();
        if message.is_empty() {
            assert!(reported.is_empty(), "{declaration}: {:?}", reported);
            continue;
        }
        let [reported] = reported[..] else {
            panic!("{declaration}: {:?}", reported);
        };
        assert!(
            reported.message.contains(message),
            "{declaration}: {}",
            reported.message
        );
        let (start, end) = reported.range.as_usize();
        assert_eq!(
            &source[start..end],
            construct,
            "{declaration}: the range is not `{construct}`"
        );
    }
}

#[test]
fn assignment_patterns_report_duplicate_assoc_keys_where_no_value_is_read() {
    for (index_type, pattern, second_key) in [
        ("string", "'{\"x\": 1, \"x\": 2}", "\"x\""),
        ("byte", "'{200: 1, -56: 2}", "-56"),
    ] {
        for source in [
            format!("module m; int a[{index_type}] = {pattern}; endmodule"),
            format!(
                "module m; function automatic int f(); int a[{index_type}]; \
                 a = {pattern}; return 1; endfunction \
                 localparam int R = 1 ? 0 : f(); endmodule"
            ),
        ] {
            let parse = Language::SystemVerilog.parse(&source);
            assert!(parse.is_ok(), "{source}: {}", parse.render("m.sv"));
            let mut scope = MapScope::new();
            let mut diagnostics = Diagnostics::new();
            for item in common::module_items(&parse) {
                scope.add_item(&item, &mut diagnostics);
            }
            let [reported] = diagnostics.all()[..] else {
                panic!("{source}: {:?}", diagnostics.all());
            };
            let message = format!(
                "two entries of the assignment pattern give a value to the key `{second_key}`"
            );
            assert!(
                reported.message.contains(&message),
                "{source}: {reported:?}"
            );
            let start = source.rfind(second_key).unwrap();
            assert_eq!(
                reported.range.as_usize(),
                (start, start + second_key.len()),
                "{source}: expected the diagnostic at the second key"
            );
        }
    }
}

/// `inside` takes a singular operand (IEEE 1800-2017 §11.4.13, §6.4): an
/// unpacked array or struct is an error at the operand. A member that is an
/// unpacked array is traversed down to its singular elements, and the
/// operand is inside it when it is inside one of them.
#[test]
fn inside_traverses_an_unpacked_array_member_and_rejects_an_aggregate_operand() {
    let scope = scope_of_sv(
        "localparam int D[2] = '{5, 6}; localparam int F[2] = '{5, 6}; \
         localparam int M[2][2] = '{'{1, 2}, '{3, 4}}; localparam int Q[$] = '{8, 9}; \
         localparam string SS[2] = '{\"ab\", \"cd\"}; localparam string S = \"cd\"; \
         localparam int A[int] = '{10: 5, 20: 6}; localparam int EMPTY[int] = '{}; \
         localparam int N[2][string] = '{'{\"a\": 11}, '{\"b\": 12}};",
    );
    let one = || Value::int(1, 1, Sign::Unsigned);
    let zero = || Value::int(0, 1, Sign::Unsigned);
    for expression in [
        "5 inside {D}",
        "6 inside {D}",
        "4 inside {M}",
        "1 inside {7, M}",
        "9 inside {Q}",
        "S inside {SS}",
        "6 inside {A}",
        "12 inside {N}",
    ] {
        assert_eq!(eval_sv(&scope, expression), one(), "{expression}");
    }
    for expression in [
        "7 inside {D}",
        "5 inside {M}",
        "7 inside {Q}",
        "\"zz\" inside {SS}",
        "20 inside {A}",
        "13 inside {N}",
        "0 inside {EMPTY}",
    ] {
        assert_eq!(eval_sv(&scope, expression), zero(), "{expression}");
    }
    one_error_at(
        "localparam int D[2] = '{5, 6}; localparam int F[2] = '{5, 6}; localparam R = D inside {F};",
        "D",
        "an operand of `inside` shall be integral",
    );
    one_error_at(
        "localparam int D[2] = '{5, 6}; localparam R = 5 inside {[D:7]};",
        "D",
        "an operand of `inside` shall be integral",
    );
}

/// `case ... inside` follows the same rule (§12.5.4): an aggregate selector
/// is an error at the selector, and an array item is traversed.
#[test]
fn a_case_inside_traverses_an_array_item_and_rejects_an_aggregate_selector() {
    let scope = scope_of_sv(
        "function automatic int pick(input int x); int a[2] = '{5, 6}; \
         int keyed[int] = '{10: 15, 20: 16}; \
         int rows[string][2] = '{\"row\": '{25, 26}}; \
         case (x) inside a: return 1; keyed: return 2; rows: return 3; \
           default: return 0; endcase endfunction \
         localparam int HIT = pick(6), MISS = pick(7);",
    );
    assert_eq!(eval_sv(&scope, "HIT").to_i128(), Some(1));
    assert_eq!(eval_sv(&scope, "MISS").to_i128(), Some(0));
    for (call, expected) in [("pick(16)", 2), ("pick(20)", 0), ("pick(26)", 3)] {
        assert_eq!(eval_sv(&scope, call).to_i128(), Some(expected), "{call}");
    }
    one_error_at(
        "localparam int A[2] = '{1, 2}; \
         function automatic int f(); case (A) inside 1: return 1; default: return 0; endcase endfunction \
         localparam P = f();",
        "A",
        "the selector of `case ... inside` shall be integral or a string",
    );
}
