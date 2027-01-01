//! The system functions a constant expression may call, and what each gives:
//! `$signed` and `$unsigned` (IEEE 1364-2005 §5.5.2), the mathematical
//! functions and `$clog2` (IEEE 1364-2005 §17.11; IEEE 1800-2017 §20.8), the
//! array query functions (IEEE 1800-2017 §20.7), `$typename` and `$bits`
//! (IEEE 1800-2017 §20.6), the conversion functions between reals and bits (IEEE
//! 1364-2005 §17.4; IEEE 1800-2017 §20.4) and the bit query functions
//! `$countones`, `$onehot`, `$onehot0`, `$isunknown` and `$countbits` (IEEE
//! 1800-2017 §20.9). Any other system function is not a constant one and is
//! reported so.

use std::ops::RangeInclusive;

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::TextRange;
use iapyx_syntax::{Diagnostic, SyntaxKind, SyntaxNode};
use iapyx_value::{Bit, Sign, Vec4};

use crate::format::{self, Argument};
use crate::typing::data_type::{ArrayDimension, DataType, Range};
use crate::typing::evaluator::{Evaluated, Evaluator};
use crate::typing::expr::integral_bits;
use crate::typing::methods::compare_assoc_keys;
use crate::typing::value::{convert_bits, narrow_single, widen_single, Value};

/// The type `$clog2`, `$bits` and the array query functions give: `int`.
fn int(number: i128) -> Evaluated {
    Evaluated::new(DataType::int(), Some(Value::int(number, 32, Sign::Signed)))
}

/// The type a system function gives its result in a constant expression,
/// which elaboration reads beside the value: `int` for `$bits`, `$clog2`,
/// the array query functions, `$countones` and `$countbits` (IEEE
/// 1800-2017 §20.6, §20.7, §20.8, §20.9; IEEE 1364-2005 §17.11), one
/// `bit` for `$onehot`, `$onehot0` and `$isunknown` (§20.9), an
/// `integer` for `$rtoi` and a `time` for `$realtobits` (IEEE 1364-2005
/// §17.4; IEEE 1800-2017 §20.4). `name` is the function's without its `$`.
/// `None` for a function the typing layer types another way or not at all.
pub(crate) fn constant_result_type(name: &str) -> Option<DataType> {
    Some(match name {
        "bits" | "clog2" | "countones" | "countbits" => DataType::int(),
        "onehot" | "onehot0" | "isunknown" => DataType::bit(),
        "size"
        | "left"
        | "right"
        | "high"
        | "low"
        | "increment"
        | "dimensions"
        | "unpacked_dimensions" => DataType::int(),
        "rtoi" => DataType::integer(),
        "realtobits" => DataType::time(),
        _ => return None,
    })
}

/// The mathematical functions (IEEE 1364-2005 §17.11; IEEE 1800-2017
/// §20.8), of which [`TWO_ARGUMENTS`] take two arguments.
const MATHEMATICAL: [&str; 21] = [
    "ln", "log10", "exp", "sqrt", "pow", "floor", "ceil", "sin", "cos", "tan", "asin", "acos",
    "atan", "atan2", "hypot", "sinh", "cosh", "tanh", "asinh", "acosh", "atanh",
];

/// The mathematical functions of two arguments.
const TWO_ARGUMENTS: [&str; 3] = ["pow", "atan2", "hypot"];

/// How many arguments a mathematical function takes: 1, or 2 for `$pow`,
/// `$atan2` and `$hypot`. `None` for any other name. `name` is the
/// function's without its `$`.
pub(crate) fn math_arguments(name: &str) -> Option<usize> {
    MATHEMATICAL
        .contains(&name)
        .then_some(if TWO_ARGUMENTS.contains(&name) { 2 } else { 1 })
}

/// The conversions between an integer and a real and between a real and
/// its bits (IEEE 1364-2005 §17.4; IEEE 1800-2017 §20.4): `$itor`, `$rtoi`,
/// `$bitstoreal` and `$realtobits`. `name` is the function's without its
/// `$`.
pub(crate) fn is_integer_real_conversion(name: &str) -> bool {
    matches!(name, "itor" | "rtoi" | "bitstoreal" | "realtobits")
}

/// Whether `name` is a conversion between a number and its bits (IEEE
/// 1364-2005 §17.4; IEEE 1800-2017 §20.4): one [`is_integer_real_conversion`]
/// names, or `$shortrealtobits` or `$bitstoshortreal`. `name` is the
/// function's without its `$`.
pub(crate) fn is_conversion(name: &str) -> bool {
    is_integer_real_conversion(name) || matches!(name, "shortrealtobits" | "bitstoshortreal")
}

/// A system function of a number: a mathematical function or a conversion
/// (IEEE 1364-2005 §17.4, §17.11; IEEE 1800-2017 §20.4, §20.8). It takes
/// positional arguments, none named, and a bare identifier (IEEE 1800-2017
/// Annex A.8.2). `name` is the function's without its `$`.
pub(crate) fn is_number_function(name: &str) -> bool {
    math_arguments(name).is_some() || is_conversion(name)
}

/// What an argument is when a system function of a number needs one, in the
/// words of its diagnostic.
pub(crate) const NUMERIC: &str = "needs an integral or a real argument";
pub(crate) const INTEGRAL: &str = "needs an integral argument";

/// A numeric function takes positional arguments, with no empty slot
/// (IEEE 1800-2017 Annex A.8.2).
fn number_function_arguments(
    name: &str,
    args: &[ast::Arg],
    omitted: bool,
    range: TextRange,
) -> Result<(), Diagnostic> {
    if let Some(named) = args.iter().find(|arg| arg.name().is_some()) {
        return Err(Diagnostic::error(
            named.syntax().text_range(),
            format!("`${name}` takes no named argument"),
        ));
    }
    check_argument_count(name, args.len(), omitted, range)
}

/// The real a mathematical function gives of its arguments as reals (IEEE
/// 1364-2005 §17.11; IEEE 1800-2017 §20.8); `second` is unused by a
/// function of one argument. The result of a call outside the function's
/// domain, as `$ln(-1)`, is not a number.
pub(crate) fn math_value(name: &str, first: f64, second: f64) -> f64 {
    match name {
        "ln" => first.ln(),
        "log10" => first.log10(),
        "exp" => first.exp(),
        "sqrt" => first.sqrt(),
        "pow" => first.powf(second),
        "floor" => first.floor(),
        "ceil" => first.ceil(),
        "sin" => first.sin(),
        "cos" => first.cos(),
        "tan" => first.tan(),
        "asin" => first.asin(),
        "acos" => first.acos(),
        "atan" => first.atan(),
        "atan2" => first.atan2(second),
        "hypot" => first.hypot(second),
        "sinh" => first.sinh(),
        "cosh" => first.cosh(),
        "tanh" => first.tanh(),
        "asinh" => first.asinh(),
        "acosh" => first.acosh(),
        _ => first.atanh(),
    }
}

/// The `integer` `$rtoi` gives of a real (IEEE 1364-2005 §17.4; IEEE 1800-2017
/// §20.4): the real truncated toward zero, in the 32 bits of the type. A
/// NaN or an infinity is no integer: every bit is `x`.
pub(crate) fn rtoi(real: f64) -> Vec4 {
    Vec4::from_real(32, real.trunc(), false)
}

/// The `integer` `$rtoi` gives of an integral operand: keep the low 32
/// bits, extending a narrow value by its own signedness. Unknown bits
/// read as zero, as Icarus Verilog 13.0 and Verilator 5.054 read them.
pub(crate) fn rtoi_integral(bits: &Vec4, sign: Sign) -> Vec4 {
    convert_bits(bits, 32, sign, true)
}

/// The real `$bitstoreal` gives of the bits of one (IEEE 1364-2005 §17.4;
/// IEEE 1800-2017 §20.4): its low 64 bits as the bits of a real. A value
/// with an `x` or a `z` bit is not the bits of a real: not a number.
pub(crate) fn bitstoreal(bits: &Vec4) -> f64 {
    if !bits.is_two_state() {
        return f64::NAN;
    }
    bits.resized(64, Sign::Unsigned)
        .to_u128()
        .map_or(f64::NAN, |raw| f64::from_bits(raw as u64))
}

/// What a control argument of `$countbits` shall be (IEEE 1800-2017 §20.9).
const CONTROL_BIT: &str = "`$countbits` requires a control bit: '0, '1, 'x or 'z";

/// The construct the lowering of a process expression reports for a
/// reference to a string or an array of strings under a bit-vector query: a
/// legal bit-stream operand (IEEE 1800-2017 §6.24.3, §20.9) that a process
/// expression does not read, where a constant expression reads it. `name`
/// is the query's name without the `$`.
pub(crate) fn dynamic_bit_stream_operand(name: &str) -> String {
    format!("a dynamically sized bit-stream operand of `${name}`")
}

/// Whether a system name, without its `$`, is one of the tasks of IEEE 1800
/// clauses 20 and 21 or `$sdf_annotate`: a call of it is a statement and
/// returns no value. A name the standard also gives a function, `$cast` or
/// `$system`, is none of them.
pub(crate) fn is_system_task(name: &str) -> bool {
    // The tasks that print take the radix of an argument without a format as
    // a letter at the end.
    const PRINTS: [&str; 9] = [
        "display", "write", "strobe", "monitor", "fdisplay", "fwrite", "fstrobe", "fmonitor",
        "swrite",
    ];
    let family = name.strip_suffix(['b', 'h', 'o']).unwrap_or(name);
    if PRINTS.contains(&name) || PRINTS.contains(&family) {
        return true;
    }
    matches!(
        name,
        // Control of the simulation, the time scale and the severity tasks.
        "finish" | "stop" | "exit" | "printtimescale" | "timeformat"
            | "fatal" | "error" | "warning" | "info"
            // Control of the assertions and of coverage.
            | "asserton" | "assertoff" | "assertkill" | "assertcontrol"
            | "assertpasson" | "assertpassoff" | "assertfailon" | "assertfailoff"
            | "assertnonvacuouson" | "assertvacuousoff"
            | "set_coverage_db_name" | "load_coverage_db"
            // The queues of stochastic analysis, of which `$q_full` is a function.
            | "q_initialize" | "q_add" | "q_remove" | "q_exam"
            // Output, files and memories.
            | "monitoron" | "monitoroff" | "sformat" | "fclose" | "fflush"
            | "readmemb" | "readmemh" | "writememb" | "writememh" | "sdf_annotate"
            // Value change dump files.
            | "dumpfile" | "dumpvars" | "dumpoff" | "dumpon" | "dumpall" | "dumplimit"
            | "dumpflush" | "dumpports" | "dumpportsoff" | "dumpportson" | "dumpportsall"
            | "dumpportslimit" | "dumpportsflush"
    ) || is_pla_task(name)
}

/// Whether a system name, without its `$`, is one of the sixteen tasks that
/// model a programmable logic array, `$async$and$array` (IEEE 1364-2005
/// §17.5; IEEE 1800-2017 §20.16): `sync` or `async`, a logic and a format.
/// Another name with the same start, `$sync$custom`, may be the user's.
fn is_pla_task(name: &str) -> bool {
    let mut parts = name.split('$');
    matches!(parts.next(), Some("sync" | "async"))
        && matches!(parts.next(), Some("and" | "or" | "nand" | "nor"))
        && matches!(parts.next(), Some("array" | "plane"))
        && parts.next().is_none()
}

/// Zero-based argument slots to which a standard system task or function
/// can write. A dynamic cast (§6.24.2) writes only on success, and a
/// legacy random draw updates its seed (§20.15). The seed of `$urandom`
/// is an input (§18.13.1).
pub(crate) fn written_argument_positions(name: &str) -> std::ops::Range<usize> {
    match name {
        "cast" | "random" | "dist_uniform" | "dist_normal" | "dist_exponential"
        | "dist_poisson" | "dist_chi_square" | "dist_t" | "dist_erlang" => 0..1,
        // Driver counts, stochastic queues and programmable logic arrays (Clause 20).
        "countdrivers" => 1..6,
        "q_initialize" | "q_add" => 3..4,
        "q_remove" => 1..4,
        "q_exam" => 2..4,
        "q_full" => 1..2,
        _ if is_pla_task(name) => 2..3,
        // String and file I/O, memory loads and command-line input (§21.3–§21.6).
        "fgets" | "fread" | "sformat" | "swrite" | "swriteb" | "swriteh" | "swriteo" => 0..1,
        "ferror" | "readmemb" | "readmemh" | "value$plusargs" => 1..2,
        "fscanf" | "sscanf" => 2..usize::MAX,
        _ => 0..0,
    }
}

/// Functions for which `takes_value` requires no argument to supply an
/// expression value. For example, `$countdrivers` reads a net's drivers and
/// writes its optional outputs.
const NO_VALUE_ARGUMENTS: &[&str] = &[
    "bits",
    "typename",
    "cast",
    "isunbounded",
    "countdrivers",
    "time",
    "stime",
    "realtime",
];

/// Whether the name denotes a standard system function, including functions
/// that take a net, a type, or no argument at all.
pub(crate) fn is_standard_function(name: &str) -> bool {
    matches!(
        name,
        // The sampled values of an expression.
        "sampled" | "rose" | "fell" | "stable" | "changed" | "past" | "rose_gclk" | "fell_gclk"
        | "stable_gclk" | "changed_gclk" | "past_gclk" | "future_gclk" | "rising_gclk"
        | "falling_gclk" | "steady_gclk" | "changing_gclk"
        // Random numbers and the queues of stochastic analysis.
        | "random" | "urandom" | "urandom_range" | "dist_uniform" | "dist_normal"
        | "dist_exponential" | "dist_poisson" | "dist_chi_square" | "dist_t" | "dist_erlang"
        | "q_full"
        // Files, the command line and the system.
        | "fopen" | "feof" | "ferror" | "fgetc" | "fgets" | "ungetc" | "fread" | "fscanf"
        | "sscanf" | "fseek" | "ftell" | "rewind" | "test$plusargs" | "value$plusargs"
        | "system"
        // Coverage.
        | "coverage_control" | "coverage_get_max" | "coverage_get" | "coverage_merge"
        | "coverage_save"
    ) || FUNCTIONS.contains(&name)
        || NO_VALUE_ARGUMENTS.contains(&name)
}

/// Whether a system function of the standard computes with the value of its
/// argument at `index`, which a named event does not have (IEEE 1800-2017
/// clauses 16, 20 and 21). The query functions read the type of their first
/// argument, `$typename` and `$cast` take any type and `$sformatf` formats
/// what follows its format. `false` for a name the standard does not have.
pub(crate) fn takes_value(name: &str, index: usize) -> bool {
    match name {
        _ if NO_VALUE_ARGUMENTS.contains(&name) => false,
        "sformatf" => index == 0,
        _ if is_array_query(name) => index > 0,
        _ => is_standard_function(name),
    }
}

/// The functions a constant expression may call.
const FUNCTIONS: [&str; 46] = [
    "signed",
    "unsigned",
    "typename",
    "bits",
    "clog2",
    "size",
    "left",
    "right",
    "high",
    "low",
    "increment",
    "dimensions",
    "unpacked_dimensions",
    "ln",
    "log10",
    "exp",
    "sqrt",
    "pow",
    "floor",
    "ceil",
    "sin",
    "cos",
    "tan",
    "asin",
    "acos",
    "atan",
    "atan2",
    "hypot",
    "sinh",
    "cosh",
    "tanh",
    "asinh",
    "acosh",
    "atanh",
    "itor",
    "rtoi",
    "bitstoreal",
    "realtobits",
    "shortrealtobits",
    "bitstoshortreal",
    "countones",
    "onehot",
    "onehot0",
    "isunknown",
    "countbits",
    "sformatf",
];

/// Resolves a constant system function by its exact spelling (IEEE 1800-2017
/// §5.6.3). A different case or extra leading dollars can suggest a spelling.
/// Other names fall through to the runtime system functions.
pub(super) fn constant_function(name: &str) -> Result<Option<&'static str>, String> {
    let candidate = name.trim_start_matches('$');
    match FUNCTIONS
        .iter()
        .copied()
        .find(|function| function.eq_ignore_ascii_case(candidate))
    {
        Some(meant) if name.strip_prefix('$') != Some(meant) => Err(format!(
            "`{name}` is not a system function; did you mean `${meant}`?"
        )),
        function => Ok(function),
    }
}

/// Array inquiries read their first operand's type and an optional
/// dimension number's value.
pub(crate) fn is_array_query(name: &str) -> bool {
    matches!(
        name,
        "size"
            | "left"
            | "right"
            | "high"
            | "low"
            | "increment"
            | "dimensions"
            | "unpacked_dimensions"
    )
}

/// Whether the first argument can supply its type without supplying a value
/// (IEEE 1800-2017 §20.6, §20.7). Size queries may also need a dynamic value.
pub(crate) fn queries_type(name: &str) -> bool {
    matches!(name, "bits" | "typename") || is_array_query(name)
}

/// Check a system callee and its known signature before lowering its actuals.
/// A system identifier is a single token (Annex A.8.2).
pub(crate) fn check_system_call_syntax(
    callee: &ast::PathExpr,
    call: Option<&ast::Call>,
    identifier: &str,
) -> Result<(), Diagnostic> {
    let list = call.and_then(ast::Call::args);
    let omitted = list.as_ref().and_then(|list| {
        list.args()
            .find(|arg| arg.is_empty())
            .map(|arg| arg.syntax().text_range())
            .or_else(|| list.trailing_comma().map(|comma| comma.text_range()))
    });
    let range = call.map_or_else(
        || callee.syntax().text_range(),
        |call| call.syntax().text_range(),
    );
    let form = if identifier == "$typename" {
        BitQuery::validate_call(callee, call, identifier)
    } else {
        BitQuery::validate_bare(callee, call, identifier)
    };
    if let Err(error) = form {
        if callee.syntax().children().nth(1).is_some() && omitted.is_some() {
            let path = callee.segments().collect::<Vec<_>>().join(".");
            return Err(Diagnostic::error(range, format!(
                "an argument of a call of `{path}`, which is not a bare system identifier, cannot be left out"
            )));
        }
        return Err(error);
    }
    let name = identifier.strip_prefix('$').unwrap_or(identifier);
    if let Some(slot) = omitted
        .filter(|_| !matches!(name, "cast" | "sformatf") && argument_count_rule(name).is_some())
    {
        return Err(Diagnostic::error(
            slot,
            format!("an argument of the system function `{identifier}` cannot be left out"),
        ));
    }
    if queries_type(name) || matches!(name, "clog2" | "cast" | "urandom" | "value$plusargs") {
        let args: Vec<_> = list.iter().flat_map(ast::ArgList::args).collect();
        return query_arguments(name, &args, omitted.is_some(), range);
    }
    if is_number_function(name) {
        let args: Vec<_> = list.iter().flat_map(ast::ArgList::args).collect();
        return number_function_arguments(name, &args, false, range);
    }
    let count = list.iter().flat_map(ast::ArgList::args).count();
    check_argument_count(name, count, false, range)
}

/// Arity rules for system calls shared by constant evaluation and
/// elaboration (IEEE 1800 §6.24.2, §11.7, §18.13.1, §20.4,
/// §20.6–20.9, §21.3.3, §21.6).
fn argument_count_rule(name: &str) -> Option<(RangeInclusive<usize>, &'static str)> {
    Some(match name {
        "size" | "left" | "right" | "high" | "low" | "increment" => (1..=2, "one or two arguments"),
        "cast" => (2..=2, "a destination variable and a source expression"),
        "urandom" => (0..=1, "at most one argument"),
        "value$plusargs" => (2..=2, "a format string and a destination variable"),
        "countbits" => (2..=usize::MAX, "a value and one or more control bits"),
        "sformatf" => (1..=usize::MAX, "a format argument"),
        _ if math_arguments(name) == Some(2) => (2..=2, "two arguments"),
        "signed" | "unsigned" => (1..=1, "one argument"),
        _ if queries_type(name)
            || name == "clog2"
            || is_number_function(name)
            || BitQuery::from_name(name).is_some() =>
        {
            (1..=1, "one argument")
        }
        _ => return None,
    })
}

fn check_argument_count(
    name: &str,
    count: usize,
    omitted: bool,
    range: TextRange,
) -> Result<(), Diagnostic> {
    let Some((arity, required)) = argument_count_rule(name) else {
        return Ok(());
    };
    if !arity.contains(&count) || (omitted && !matches!(name, "countbits" | "sformatf")) {
        return Err(Diagnostic::error(
            range,
            format!("`${name}` takes {required}"),
        ));
    }
    if name == "countbits" && omitted {
        return Err(Diagnostic::error(
            range,
            "`$countbits` takes no empty argument",
        ));
    }
    Ok(())
}

/// The parser holds a trailing comma as a token, not a separate argument.
fn omits_argument(call: Option<&ast::Call>, args: &[ast::Arg]) -> bool {
    call.and_then(ast::Call::args)
        .is_some_and(|list| list.has_trailing_comma())
        || args.iter().any(ast::Arg::is_empty)
}

/// Check the arity of a call that accepts only positional arguments.
fn query_arguments(
    name: &str,
    args: &[ast::Arg],
    omitted: bool,
    range: TextRange,
) -> Result<(), Diagnostic> {
    check_argument_count(name, args.len(), omitted, range)?;
    if let Some(named) = args.iter().find(|arg| arg.name().is_some()) {
        return Err(Diagnostic::error(
            named.syntax().text_range(),
            format!("`${name}` takes no named argument"),
        ));
    }
    Ok(())
}

/// The bits a value of `ty` holds: an integral type's width, an array's
/// elements all together, an unpacked struct's members all together (IEEE
/// 1800-2017 §20.6.2, `$bits`). `None` when the size is not fixed or the
/// type has no bits.
pub(crate) fn bits_of(ty: &DataType) -> Option<u32> {
    if let Some(width) = ty.bit_width() {
        return Some(width);
    }
    match ty {
        DataType::Array(array) => {
            let count = array.element_count()?;
            let element = bits_of(&array.element)?;
            u32::try_from(count).ok()?.checked_mul(element)
        }
        DataType::Struct(record) => record.members.iter().try_fold(0u32, |sum, member| {
            bits_of(&member.ty).map(|bits| sum + bits)
        }),
        DataType::String => None,
        _ => None,
    }
}

/// Whether a type is a bit-stream type (IEEE 1800-2017 §6.24.3, §20.9): an
/// integral type; a value of the string type; or an array, of a fixed size,
/// dynamic, a queue or associative, or an unpacked struct whose parts all
/// are. Test the types of the parts without computing their widths: an
/// aggregate can qualify even if its total width exceeds a representable
/// bit count.
pub(super) fn is_bit_stream(ty: &DataType) -> bool {
    match ty {
        DataType::Array(array) => is_bit_stream(&array.element),
        DataType::Struct(record) if !record.packed && !record.union => record
            .members
            .iter()
            .all(|member| is_bit_stream(&member.ty)),
        DataType::String => true,
        _ => ty.is_integral(),
    }
}

/// `$clog2` of an integral value, read as unsigned over its whole width
/// (IEEE 1364-2005 §17.11; IEEE 1800-2017 §20.8). The position of the
/// highest set bit is the result for a power of two, and any lower set bit
/// rounds the logarithm up by one: 0 for 0 and for 1. `None` when a bit is
/// `x` or `z`.
pub(crate) fn clog2_of(bits: &Vec4) -> Option<i128> {
    if !bits.is_two_state() {
        return None;
    }
    let lanes = bits.one_plane();
    let Some(index) = lanes.iter().rposition(|&lane| lane != 0) else {
        return Some(0);
    };
    let lane = lanes[index];
    let high_bit = index as i128 * 64 + i128::from(lane.ilog2());
    let round_up = !lane.is_power_of_two() || lanes[..index].iter().any(|&lower| lower != 0);
    Some(high_bit + i128::from(round_up))
}

/// `$clog2` of a real: rounded to the nearest integer, away from zero at a
/// half (IEEE 1364-2005 §4.8.2), then as [`clog2_of`] reads that integer.
/// The integer is taken from the real's exponent and fraction, so one
/// above 128 bits is counted as exactly as one below: `1e40` gives 133.
/// A rounded 0 or 1 gives 0, and so does a negative value, for which the
/// standard sets no value (§17.11). `None` for a NaN or an infinity, which
/// name no integer.
fn clog2_of_real(real: f64) -> Option<i128> {
    if !real.is_finite() {
        return None;
    }
    let rounded = real.round();
    if rounded < 2.0 {
        return Some(0);
    }
    let bits = rounded.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i32 - 1023;
    let fraction = bits & ((1 << 52) - 1);
    Some(i128::from(exponent) + i128::from(fraction != 0))
}

/// Single-argument bit-vector queries (IEEE 1800-2017 §20.9).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BitQuery {
    CountOnes,
    OneHot,
    OneHot0,
    IsUnknown,
}

impl BitQuery {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        match name {
            "countones" => Some(Self::CountOnes),
            "onehot" => Some(Self::OneHot),
            "onehot0" => Some(Self::OneHot0),
            "isunknown" => Some(Self::IsUnknown),
            _ => None,
        }
    }

    /// `$countbits` and each of these system functions has a bare identifier
    /// and no `with` clause (IEEE 1800-2017 syntax 20-9). The array queries
    /// and `$sformatf` are held to the same form and language through this.
    pub(crate) fn validate_call(
        callee: &ast::PathExpr,
        call: Option<&ast::Call>,
        name: &str,
    ) -> Result<(), Diagnostic> {
        let node = callee.syntax();
        if !node.language().is_systemverilog() {
            return Err(Diagnostic::error(
                node.text_range(),
                format!("`{name}` requires SystemVerilog"),
            ));
        }
        Self::validate_bare(callee, call, name)
    }

    /// A system function with a bare identifier and no `with` clause, in
    /// any language (IEEE 1364-2005 §17; IEEE 1800-2017 syntax 20-9).
    pub(crate) fn validate_bare(
        callee: &ast::PathExpr,
        call: Option<&ast::Call>,
        name: &str,
    ) -> Result<(), Diagnostic> {
        let node = callee.syntax();
        if node
            .descendant_tokens()
            .filter(|token| !token.is_trivia())
            .nth(1)
            .is_some()
        {
            let kind = if name.strip_prefix('$').is_some_and(is_system_task) {
                "task"
            } else {
                "function"
            };
            return Err(Diagnostic::error(
                node.text_range(),
                format!("`{name}` requires a bare system {kind} identifier"),
            ));
        }
        if let Some(clause) =
            call.and_then(|call| call.syntax().child_node(SyntaxKind::WITH_CLAUSE))
        {
            return Err(Diagnostic::error(
                clause.text_range(),
                format!("`{name}` does not accept a `with` clause"),
            ));
        }
        Ok(())
    }

    /// Evaluate the query over all parts of a bit-stream, in any order
    /// (IEEE 1800-2017 §20.9, §6.24.3).
    pub(crate) fn evaluate_parts(self, parts: &[Vec4]) -> (Vec4, Sign) {
        self.of_bits(
            parts.iter().map(known_ones).sum(),
            parts.iter().any(|part| !part.is_two_state()),
        )
    }

    fn of_bits(self, ones: u64, unknown: bool) -> (Vec4, Sign) {
        let flag = match self {
            Self::CountOnes => return (Vec4::from_u64(32, ones), Sign::Signed),
            Self::OneHot => ones == 1,
            Self::OneHot0 => ones <= 1,
            Self::IsUnknown => unknown,
        };
        (Vec4::from_u64(1, u64::from(flag)), Sign::Unsigned)
    }
}

/// The bits that are one. A known one belongs to the one plane alone. X
/// (both planes) and Z (neither plane) are none of them one.
fn known_ones(bits: &Vec4) -> u64 {
    bits.one_plane()
        .iter()
        .zip(bits.zero_plane())
        .map(|(one, zero)| u64::from((one & !zero).count_ones()))
        .sum()
}

/// Collect the integral parts and string bytes of a bit-stream value for
/// the bit queries (IEEE 1800-2017 §20.9, §6.24.3), which ask nothing of
/// their order. Returns `None` for a non-bit-stream part.
fn query_parts(value: &Value) -> Option<Vec<Vec4>> {
    fn collect(value: &Value, parts: &mut Vec<Vec4>) -> Option<()> {
        match value {
            Value::Int(..) | Value::Str(..) => parts.push(integral_bits(value)?),
            Value::Array(values) | Value::Struct(values) => {
                for value in values {
                    collect(value, parts)?;
                }
            }
            Value::Assoc(entries, _) => {
                for (_, value) in entries {
                    collect(value, parts)?;
                }
            }
            Value::Real(_) => return None,
        }
        Some(())
    }
    let mut parts = Vec::new();
    collect(value, &mut parts)?;
    Some(parts)
}

/// The parts of a value of type `ty` in the order a streaming concatenation
/// takes them (IEEE 1800-2017 §11.4.14.1). An associative array gives its
/// entries in the order of its keys (§6.24.3), which its index type decides
/// and no key does alone: two keys of a wildcard index can differ in their
/// signedness. Returns `None` for a non-bit-stream part.
pub(super) fn stream_parts(value: &Value, ty: &DataType) -> Option<Vec<Vec4>> {
    fn collect(value: &Value, ty: &DataType, parts: &mut Vec<Vec4>) -> Option<()> {
        match value {
            Value::Int(..) | Value::Str(..) => parts.push(integral_bits(value)?),
            Value::Array(values) => {
                let element = ty.array()?.element_type();
                for value in values {
                    collect(value, &element, parts)?;
                }
            }
            Value::Struct(values) => {
                let DataType::Struct(record) = ty else {
                    return None;
                };
                for (value, member) in values.iter().zip(record.members.iter()) {
                    collect(value, &member.ty, parts)?;
                }
            }
            Value::Assoc(entries, _) => {
                let array = ty.array()?;
                let (sign, element) = (array.key_sign(), array.element_type());
                let mut entries: Vec<_> = entries.iter().collect();
                entries.sort_by(|(a, _), (b, _)| compare_assoc_keys(a, b, sign));
                for (_, value) in entries {
                    collect(value, &element, parts)?;
                }
            }
            Value::Real(_) => return None,
        }
        Some(())
    }
    let mut parts = Vec::new();
    collect(value, ty, &mut parts)?;
    Some(parts)
}

/// The control bit a control argument of `$countbits` names: the least
/// significant bit of its value. The standard writes the controls as the
/// constants `'0`, `'1`, `'x` and `'z` (IEEE 1800-2017 §20.9), and both
/// references read a control written wider, `1'b1` or `32'd1`, the same way.
/// `None` for a value with no bit.
pub(crate) fn control_bit(bits: &Vec4) -> Option<Bit> {
    (bits.width() > 0).then(|| bits.bit(0))
}

/// The number of bits of `bits` whose value is one of `controls`, as
/// `$countbits` counts them (IEEE 1800-2017 §20.9).
pub(crate) fn count_matching_bits(bits: &Vec4, controls: &[Bit]) -> u32 {
    (0..bits.width())
        .filter(|index| controls.contains(&bits.bit(*index)))
        .count() as u32
}

/// A dimension of a type, for the array query functions.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Dimension {
    Fixed(Range),
    /// A string value's descending packed bit range, before reading its bytes.
    PackedString,
    /// A dynamic array or queue dimension, with its length when known.
    Dynamic(Option<usize>),
    /// An associative array's index, which has no fixed bounds.
    Unbounded,
}

/// What an array query function answers of the dimensions of a type
/// (IEEE 1800-2017 §20.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArrayQuery {
    /// The value of the function.
    Value(i128),
    /// `$size` of a dimension whose size is not constant. A legal runtime
    /// query can be typed without a value.
    NotConstant,
    /// The dimension asked for is beyond those of the type.
    Fewer { count: usize },
}

/// The value an array query function gives of the dimensions of a type
/// (IEEE 1800-2017 §20.7). `dimensions` holds the unpacked ones first and
/// the packed ones after, `unpacked` of them unpacked, and `number` the
/// dimension asked for, 1 the outermost; `None` when no dimension is
/// written, which reads dimension 1, and a type with no dimension as one
/// element. `name` is the function's without its `$`.
pub(crate) fn array_query(
    name: &str,
    dimensions: &[Dimension],
    unpacked: usize,
    number: Option<usize>,
) -> ArrayQuery {
    if name == "dimensions" {
        return ArrayQuery::Value(dimensions.len() as i128);
    }
    if name == "unpacked_dimensions" {
        return ArrayQuery::Value(unpacked as i128);
    }
    let index = match number {
        Some(number) => number.checked_sub(1),
        None if dimensions.is_empty() => {
            // A type with no dimension is one element, asked without a
            // dimension.
            return ArrayQuery::Value(if name == "size" { 1 } else { 0 });
        }
        None => Some(0),
    };
    let Some(dimension) = index.and_then(|index| dimensions.get(index)) else {
        return ArrayQuery::Fewer {
            count: dimensions.len(),
        };
    };
    query_bound(name, *dimension)
}

/// The result for a single selected dimension.
fn query_bound(name: &str, dimension: Dimension) -> ArrayQuery {
    let range = match dimension {
        // A dynamic array and a queue index their elements from 0 (IEEE
        // 1800-2017 §7.5.1, §7.10.1), so the dimension is `[0:size-1]`, which
        // names no element where the array holds none.
        Dimension::Dynamic(size) => {
            return match name {
                "size" => size.map_or(ArrayQuery::NotConstant, |size| {
                    ArrayQuery::Value(size as i128)
                }),
                "left" | "low" => ArrayQuery::Value(0),
                // An unavailable length leaves the upper bound unknown; only
                // a known length, empty included, gives `size - 1`.
                "right" | "high" => size.map_or(ArrayQuery::NotConstant, |size| {
                    ArrayQuery::Value(size as i128 - 1)
                }),
                // IEEE 1800-2017 §20.7 specifies -1 at every length.
                _ => ArrayQuery::Value(-1),
            };
        }
        Dimension::Unbounded => {
            return match name {
                "size" => ArrayQuery::NotConstant,
                "left" | "low" => ArrayQuery::Value(0),
                "right" | "high" => ArrayQuery::Value(-1),
                _ => ArrayQuery::Value(1),
            }
        }
        Dimension::PackedString => {
            return match name {
                "right" | "low" => ArrayQuery::Value(0),
                "increment" => ArrayQuery::Value(1),
                _ => ArrayQuery::NotConstant,
            };
        }
        Dimension::Fixed(range) => range,
    };
    match name {
        "size" => ArrayQuery::Value(range.right.abs_diff(range.left) as i128 + 1),
        "left" => ArrayQuery::Value(range.left),
        "right" => ArrayQuery::Value(range.right),
        "high" => ArrayQuery::Value(range.left.max(range.right)),
        "low" => ArrayQuery::Value(range.left.min(range.right)),
        // A dimension written `[left:right]` with `left` at or above
        // `right` counts up, as `[3:0]` does; `[0:3]` counts down (§20.7).
        _ => ArrayQuery::Value(if range.left < range.right { -1 } else { 1 }),
    }
}

/// Unpacked dimensions come first, followed by the packed dimensions of the
/// element (IEEE 1800-2017 §20.7). An integer atom has an implicit bit range.
/// For a string expression, its value supplies the packed range (§2.6.1 of IEEE 1364-2005).
fn query_dimensions(mut ty: &DataType, is_expression: bool) -> (Vec<Dimension>, usize) {
    let mut dimensions = Vec::new();
    while let Some(array) = ty.array() {
        dimensions.extend(array.dims.iter().map(|dim| match dim {
            ArrayDimension::Fixed(range) => Dimension::Fixed(*range),
            ArrayDimension::Dynamic | ArrayDimension::Queue { .. } => Dimension::Dynamic(None),
            _ => Dimension::Unbounded,
        }));
        ty = &array.element;
    }
    let unpacked = dimensions.len();
    if is_expression && *ty == DataType::String {
        dimensions.push(Dimension::PackedString);
    }

    // Walk each packed dimension down to the element's own: an enum's base
    // type, or the implicit bit range of a packed struct or union.
    loop {
        match ty {
            DataType::Enum(enumeration) => ty = &enumeration.base,
            DataType::PackedArray(array) => {
                dimensions.extend(array.dims.iter().copied().map(Dimension::Fixed));
                ty = &array.element;
            }
            _ => break,
        }
    }
    dimensions.extend(ty.packed_dims().iter().copied().map(Dimension::Fixed));
    let implicit_width = match ty {
        DataType::Vector(vector) if vector.element.width() > 1 => Some(vector.element.width()),
        DataType::Struct(record) if record.packed => Some(record.width()),
        _ => None,
    };
    if let Some(width) = implicit_width {
        dimensions.push(Dimension::Fixed(Range::new(i128::from(width) - 1, 0)));
    }
    (dimensions, unpacked)
}

/// The bytes of an argument that is a string literal.
fn literal_bytes(arg: &ast::Arg) -> Vec<u8> {
    match arg.expr() {
        Some(ast::Expr::Str(token)) => iapyx_syntax::string::unescape(token.text()).bytes,
        _ => Vec::new(),
    }
}

impl Evaluator<'_> {
    pub(crate) fn system_function(
        &mut self,
        callee: &ast::PathExpr,
        call: Option<&ast::Call>,
        want: bool,
    ) -> Evaluated {
        let written_name = callee.name().unwrap_or_default();
        let range = call.map_or_else(
            || callee.syntax().text_range(),
            |call| call.syntax().text_range(),
        );
        let args = call.map_or_else(Vec::new, Self::arguments);
        let name = match constant_function(written_name) {
            Ok(Some(name)) => name,
            Ok(None) => {
                let name = written_name.strip_prefix('$').unwrap_or(written_name);
                return self.non_constant_function(&name.to_ascii_lowercase(), &args, range, want);
            }
            Err(message) => return self.error(range, message),
        };
        let result = if let Some(query) = BitQuery::from_name(name) {
            if let Err(diagnostic) = BitQuery::validate_call(callee, call, written_name) {
                return self.error(diagnostic.range, diagnostic.message);
            }
            self.bit_query(call, query, name, &args, range, want)
        } else if name == "countbits" {
            if let Err(diagnostic) = BitQuery::validate_call(callee, call, written_name) {
                return self.error(diagnostic.range, diagnostic.message);
            }
            self.countbits(call, &args, range, want)
        } else if matches!(name, "signed" | "unsigned") {
            // `$signed` and `$unsigned` are called by a bare identifier and
            // take no `with` clause (IEEE 1364-2005 §5.5.2; IEEE 1800-2017
            // §11.7, Annex A.8.2).
            if let Err(diagnostic) = BitQuery::validate_bare(callee, call, written_name) {
                return self.error(diagnostic.range, diagnostic.message);
            }
            if let Err(error) =
                check_argument_count(name, args.len(), omits_argument(call, &args), range)
            {
                return self.error(error.range, error.message);
            }
            self.sign_function(name, &args, range, want)
        } else if is_number_function(name) {
            Self::number_function(
                callee,
                call,
                name,
                &args,
                |arg| Ok(self.argument(arg, want)),
            )
            .unwrap_or_else(|diagnostic| self.error(diagnostic.range, diagnostic.message))
        } else {
            self.dispatch(callee, call, name, &args, range, want)
        };
        if want {
            result
        } else {
            Evaluated {
                value: None,
                ..result
            }
        }
    }

    /// A system function outside the constant ones (IEEE 1800-2017 §20.15,
    /// §21): its type is known and it has no constant value. Where a
    /// constant is required (`want`) that is an error of the language; where
    /// only the type is wanted, as in a variable or net initializer, it is
    /// not. The arguments are still read, so a name they use is checked.
    fn non_constant_function(
        &mut self,
        name: &str,
        args: &[ast::Arg],
        range: TextRange,
        want: bool,
    ) -> Evaluated {
        let ty = match name {
            "time" => Some(DataType::time()),
            "realtime" => Some(DataType::realtime()),
            "stime" | "urandom" | "urandom_range" => Some(DataType::vector(32, Sign::Unsigned)),
            "random" | "fopen" | "feof" | "fgetc" | "fgets" | "ungetc" | "fread" | "ferror"
            | "fscanf" | "sscanf" | "fseek" | "ftell" | "rewind" | "system" | "test$plusargs"
            | "value$plusargs" | "dist_uniform" | "dist_normal" | "dist_exponential"
            | "dist_poisson" | "dist_chi_square" | "dist_t" | "dist_erlang" => {
                Some(DataType::int())
            }
            _ => None,
        };
        if want {
            let message = format!("`${name}` is not a constant system function");
            if self.value_probe.is_some() && ty.is_some() {
                self.diags.runtime_value_error(range, message);
            } else {
                self.diags.error(range, message);
            }
            return Evaluated::error();
        }
        let Some(ty) = ty else {
            return self.unsupported(range, format!("the system function `${name}`"));
        };
        for arg in args {
            if self.type_or_expression(arg).ty == DataType::Error {
                return Evaluated::error();
            }
        }
        Evaluated::new(ty, None)
    }

    fn dispatch(
        &mut self,
        callee: &ast::PathExpr,
        call: Option<&ast::Call>,
        name: &str,
        args: &[ast::Arg],
        range: TextRange,
        want: bool,
    ) -> Evaluated {
        if queries_type(name) || name == "clog2" {
            // Check the language and the call form (Annex A.2.2.1, A.8.2)
            // before reading an argument.
            let written_name = callee.name().unwrap_or_default();
            let form = if name == "typename" || is_array_query(name) {
                BitQuery::validate_call(callee, call, written_name)
            } else {
                BitQuery::validate_bare(callee, call, written_name)
            };
            if let Err(diagnostic) =
                form.and_then(|()| query_arguments(name, args, omits_argument(call, args), range))
            {
                return self.error(diagnostic.range, diagnostic.message);
            }
        }
        match name {
            "typename" => self.typename(&args[0], want),
            "bits" => self.bits_function(args, range, want),
            "clog2" => self.clog2(args, range, want),
            "sformatf" => self.sformatf(callee, call, args, range, want),
            name if is_array_query(name) => self.array_query(name, args, range, want),
            _ => self.unsupported(range, format!("the system function `${name}`")),
        }
    }

    /// `$sformatf(format, ...)`: a `string` holding the text
    /// [`format::sformat`] gives of its arguments (IEEE 1800-2017 §21.3.3),
    /// with the scope and the time scale of the caller. It has a value where
    /// every argument is constant. A conversion that cannot be rendered is an
    /// error. A trailing `%` and a field held to the limit are rendered, and
    /// have no warning: a constant has nowhere to leave one.
    fn sformatf(
        &mut self,
        callee: &ast::PathExpr,
        call: Option<&ast::Call>,
        args: &[ast::Arg],
        range: TextRange,
        want: bool,
    ) -> Evaluated {
        let written_name = callee.name().unwrap_or_default();
        if let Err(diagnostic) = BitQuery::validate_call(callee, call, written_name) {
            return self.error(diagnostic.range, diagnostic.message);
        }
        if let Err(error) = check_argument_count("sformatf", args.len(), false, range) {
            return self.error(error.range, error.message);
        }
        let mut arguments = Vec::with_capacity(args.len());
        // Every argument is read, so that each one that is wrong is reported.
        let mut complete = true;
        for (index, arg) in args.iter().enumerate() {
            if arg.name().is_some() {
                return self.error(
                    arg.syntax().text_range(),
                    "`$sformatf` takes no named argument",
                );
            }
            if arg.is_empty() {
                arguments.push(Argument::Empty);
                continue;
            }
            let literal = matches!(arg.expr(), Some(ast::Expr::Str(_)));
            let evaluated = self.argument(arg, want);
            let evaluated = self.only_value(evaluated, arg.syntax().text_range());
            if evaluated.ty == DataType::Error {
                complete = false;
                continue;
            }
            // The first argument supplies the format string (§21.3.3).
            if index == 0 && evaluated.ty != DataType::String && !evaluated.ty.is_integral() {
                self.diags.error(
                    arg.syntax().text_range(),
                    "the format of `$sformatf` is a string or an integral value",
                );
                complete = false;
                continue;
            }
            if !want {
                continue;
            }
            match evaluated.value {
                Some(Value::Int(bits, sign)) => arguments.push(if literal {
                    Argument::Literal(literal_bytes(arg))
                } else if let DataType::Enum(ty) = evaluated.ty {
                    Argument::Enum(bits, ty)
                } else {
                    Argument::Vector(bits, sign)
                }),
                Some(Value::Real(value)) => arguments.push(Argument::Real(value)),
                Some(Value::Str(bytes)) => arguments.push(Argument::Str(bytes)),
                Some(aggregate @ (Value::Array(_) | Value::Struct(_) | Value::Assoc(..))) => {
                    arguments.push(Argument::Aggregate(aggregate, evaluated.ty));
                }
                // The evaluation that found no value has said why.
                None => complete = false,
            }
        }
        // A comma that ends the list leaves one more argument out.
        if call
            .and_then(ast::Call::args)
            .is_some_and(|list| list.has_trailing_comma())
        {
            arguments.push(Argument::Empty);
        }
        if !complete {
            return Evaluated::error();
        }
        if !want {
            return Evaluated::new(DataType::String, None);
        }
        let scope = self.scope.scope_name();
        let context = format::Context {
            scope: scope.as_deref(),
            ..format::Context::default()
        };
        let time_scale = || {
            let scale = self.time_scale();
            (
                scale.unit.exponent() as i8,
                scale.precision.exponent() as i8,
            )
        };
        let formatted = format::sformat_with_time_scale(&arguments, &context, Some(&time_scale));
        let mut rendered = true;
        for diagnostic in &formatted.diagnostics {
            // Every problem is named, so that a new one has to be placed.
            match diagnostic.problem {
                // The text is complete: the `%` is in it, and the field has
                // the width or precision of the limit.
                format::Problem::TrailingPercent | format::Problem::TooLarge => continue,
                format::Problem::Unsupported => {
                    let conversion = String::from_utf8_lossy(&diagnostic.conversion);
                    self.diags
                        .unsupported(range, format!("`{conversion}` in a constant `$sformatf`"));
                }
                // A stand-in such as `<%d>` is in the text.
                format::Problem::MissingArgument
                | format::Problem::UnknownConversion
                | format::Problem::Malformed
                | format::Problem::Incompatible => {
                    self.diags
                        .error(range, format!("`$sformatf`: {diagnostic}"));
                }
            }
            rendered = false;
        }
        if !rendered {
            return Evaluated::error();
        }
        Evaluated::new(
            DataType::String,
            Some(Value::Str(format::string_value(&formatted.text))),
        )
    }

    /// The arguments of a function of one argument, read each on its own.
    fn one_argument(
        &mut self,
        name: &str,
        args: &[ast::Arg],
        range: TextRange,
        want: bool,
    ) -> Option<Evaluated> {
        match args {
            [arg] => Some(self.argument(arg, want)),
            _ => {
                self.diags
                    .error(range, format!("`${name}` takes one argument"));
                None
            }
        }
    }

    /// `$signed(x)` and `$unsigned(x)` return the bits of `x` as a
    /// one-dimensional packed vector of the requested signedness
    /// (IEEE 1364-2005 §5.5.2; IEEE 1800-2017 §11.7). The one argument
    /// is given by position (Annex A.8.2).
    fn sign_function(
        &mut self,
        name: &str,
        args: &[ast::Arg],
        range: TextRange,
        want: bool,
    ) -> Evaluated {
        if let Some(named) = args.iter().find(|argument| argument.name().is_some()) {
            return self.error(
                named.syntax().text_range(),
                format!("`${name}` takes no named argument"),
            );
        }
        let Some(evaluated) = self.one_argument(name, args, range, want) else {
            return Evaluated::error();
        };
        // A type parameter used where a value would go is a type, not a value.
        let evaluated = self.only_value(evaluated, range);
        if evaluated.ty == DataType::Error {
            return Evaluated::error();
        }
        let sign = if name == "signed" {
            Sign::Signed
        } else {
            Sign::Unsigned
        };
        let Some(width) = evaluated.ty.bit_width() else {
            return self.error(
                range,
                format!(
                    "`${name}` needs an integral argument, and this is a {}",
                    evaluated.ty
                ),
            );
        };
        let ty = DataType::packed_vector_of(width, sign, evaluated.ty.is_two_state());
        let bits = evaluated.value.as_ref().and_then(integral_bits);
        Evaluated::new(ty, bits.map(|bits| Value::Int(bits, sign)))
    }

    /// A data type or expression for a type query (IEEE 1800-2017 §20.6,
    /// §20.7). A written type is a `DATA_TYPE` node. An expression supplies
    /// its self-determined type.
    pub(crate) fn type_or_expression(&mut self, arg: &ast::Arg) -> Evaluated {
        match Self::written_type(arg) {
            Some(node) => {
                // An integer atom type written directly cannot declare packed
                // dimensions (IEEE 1800-2017 Annex A.2.2.1). A named type can
                // be the element type of a packed array.
                if node.child_node(SyntaxKind::DIMENSION).is_some() {
                    if let Some(atom) = node
                        .children_with_tokens()
                        .filter_map(|element| element.into_token())
                        .find(|token| token.kind().is_integer_atom_type())
                    {
                        return self.error(
                            node.text_range(),
                            format!("`{}` takes no range", atom.text()),
                        );
                    }
                }
                let ty = self.data_type(&node);
                Evaluated::new(ty, None)
            }
            None => match arg.expr() {
                Some(ast::Expr::Node(ast::ExprKind::Type(reference))) => {
                    Evaluated::new(self.type_reference(reference.syntax()), None)
                }
                // A type named with packed dimensions after its name,
                // `T [1:0]` for a type parameter `T` (IEEE 1800-2017
                // A.2.2.1, §7.4.1): the type of a packed array of it, as
                // Verilator 5.054 reads `$bits(T [1:0])`.
                Some(ast::Expr::Node(ast::ExprKind::Path(path)))
                    if path.selects().next().is_some() =>
                {
                    self.ranged_type_name(&path)
                }
                Some(ast::Expr::Node(kind)) => self.type_query_operand(kind.syntax()),
                _ => self.argument(arg, false),
            },
        }
    }

    /// A path with selects where a type may stand, read for its type: a
    /// name of a type takes its selects as the packed dimensions of an
    /// array of the type (IEEE 1800-2017 A.2.2.1, §7.4.1), and any other
    /// path is the expression it writes.
    fn ranged_type_name(&mut self, path: &ast::PathExpr) -> Evaluated {
        let node = path.syntax();
        let mut evaluated = self.type_query_operand(node);
        if evaluated.is_type && !self.in_type_reference {
            // The ordinary path reader resolves the name and checks
            // hierarchy first. Additional dimensions belong after
            // the complete, scope-qualified type name.
            if node
                .children_with_tokens()
                .any(|child| child.kind() == SyntaxKind::DOT)
                || node
                    .children_with_tokens()
                    .skip_while(|child| child.kind() != SyntaxKind::SELECT)
                    .any(|child| child.kind() == SyntaxKind::PATH_NAME)
            {
                return self.error(
                    node.text_range(),
                    "a packed dimension must follow the complete type name qualified with `::`",
                );
            }
            evaluated.ty = self.referenced_named_type(evaluated.ty, path);
        }
        evaluated
    }

    /// The packed array a type named with a range after it is, where the
    /// syntax reads a select of a name: the value an instance gives a type
    /// parameter, `#(.T(word_t [1:0]))` (IEEE 1800-2017 §6.20.3, §7.4.1).
    /// `None` for a path that names no type.
    pub(crate) fn type_named_with_range(&mut self, path: &ast::PathExpr) -> Option<DataType> {
        let evaluated = self.ranged_type_name(path);
        evaluated.is_type.then_some(evaluated.ty)
    }

    /// Whether an argument holds a call of a function the scope declares, at
    /// any depth below a system function.
    pub(crate) fn calls_a_function(arg: &ast::Arg) -> bool {
        std::iter::once(arg.syntax().clone())
            .chain(arg.syntax().descendants())
            .any(|inner| {
                inner.kind() == SyntaxKind::CALL
                    && ast::Call::from_syntax(inner)
                        .callee()
                        .is_some_and(|callee| !callee.is_system())
            })
    }

    /// The data type an argument writes, when it is a built-in type keyword:
    /// a `DATA_TYPE` node.
    fn written_type(arg: &ast::Arg) -> Option<SyntaxNode> {
        arg.syntax()
            .children()
            .find(|child| child.kind() == SyntaxKind::DATA_TYPE)
    }

    /// §20.6.1 queries even a dynamic object's declared type without reading it.
    fn typename(&mut self, arg: &ast::Arg, want: bool) -> Evaluated {
        let ty = self.type_or_expression(arg).ty;
        if ty == DataType::Error {
            return Evaluated::error();
        }
        if !want {
            return Evaluated::new(DataType::String, None);
        }
        // Typedefs can repeat a nested aggregate many times. Stop formatting
        // as soon as the expanded name exceeds the constant width limit.
        struct Name(Vec<u8>);
        impl std::fmt::Write for Name {
            fn write_str(&mut self, text: &str) -> std::fmt::Result {
                if text.len() > super::literal::MAX_WIDTH as usize / 8 - self.0.len() {
                    return Err(std::fmt::Error);
                }
                self.0.extend_from_slice(text.as_bytes());
                Ok(())
            }
        }
        let mut name = Name(Vec::new());
        if std::fmt::write(&mut name, format_args!("{ty}")).is_err() {
            return self.error(
                arg.syntax().text_range(),
                "the type name exceeds the constant width limit",
            );
        }
        Evaluated::new(DataType::String, Some(Value::Str(name.0)))
    }

    /// `$bits(x)`: the number of bits of an expression or of a type. A value
    /// of the string type has no size of its type: it gives 8 for each of
    /// its characters, so its value is read (IEEE 1800-2017 §20.6, §6.16),
    /// and the type alone has none.
    fn bits_function(&mut self, args: &[ast::Arg], range: TextRange, want: bool) -> Evaluated {
        let [arg] = args else {
            return self.error(range, "`$bits` takes one argument");
        };
        let evaluated = self.type_or_expression(arg);
        if evaluated.ty == DataType::Error {
            return Evaluated::error();
        }
        let type_reference = matches!(arg.expr(), Some(ast::Expr::Node(ast::ExprKind::Type(_))));
        if evaluated.ty == DataType::String
            && !evaluated.is_type
            && Self::written_type(arg).is_none()
            && !type_reference
        {
            if let Some(reads) = &self.skipped_reads {
                reads
                    .borrow_mut()
                    .site()
                    .value_query_args
                    .push(arg.syntax().clone());
            }
            let characters = want
                .then(|| self.argument(arg, true).value)
                .flatten()
                .and_then(|value| match value {
                    Value::Str(bytes) => Some(bytes.len()),
                    _ => None,
                });
            return match characters {
                Some(characters) => int(characters as i128 * 8),
                None => Evaluated::new(DataType::int(), None),
            };
        }
        match bits_of(&evaluated.ty) {
            Some(width) => int(width as i128),
            None => self.error(
                arg.syntax().text_range(),
                format!(
                    "`$bits` requires a fixed-size bit-stream type at elaboration, and this is a {}",
                    evaluated.ty
                ),
            ),
        }
    }

    /// `$clog2(n)`: the ceiling of the base-two logarithm, and 0 for 0 and
    /// for 1 (IEEE 1364-2005 §17.11). An integral argument is read by its
    /// bits, and a real one is rounded to an integer first, as
    /// [`clog2_of_real`] reads it. An `x` or a `z` bit, a NaN and an
    /// infinity give an `int` every bit of which is `x`.
    fn clog2(&mut self, args: &[ast::Arg], range: TextRange, want: bool) -> Evaluated {
        let Some(evaluated) = self.one_argument("clog2", args, range, want) else {
            return Evaluated::error();
        };
        if evaluated.ty == DataType::Error {
            return Evaluated::error();
        }
        let logarithm = if evaluated.ty.is_real() {
            evaluated
                .value
                .as_ref()
                .and_then(Value::as_real)
                .map(clog2_of_real)
        } else {
            let Some(bits) = self.integral_argument("clog2", &evaluated, range) else {
                return Evaluated::error();
            };
            bits.map(|bits| clog2_of(&bits))
        };
        let Some(logarithm) = logarithm else {
            return Evaluated::new(DataType::int(), None);
        };
        match logarithm {
            Some(logarithm) => int(logarithm),
            None => Evaluated::new(DataType::int(), Some(Value::unknown(32, Sign::Signed))),
        }
    }

    /// The bits of an integral argument: `None` after a diagnostic, and
    /// `Some(None)` when the argument is typed but has no value.
    fn integral_argument(
        &mut self,
        name: &str,
        evaluated: &Evaluated,
        range: TextRange,
    ) -> Option<Option<Vec4>> {
        if evaluated.ty == DataType::Error {
            return None;
        }
        if !evaluated.ty.is_integral() {
            self.diags.error(
                range,
                format!(
                    "`${name}` needs an integral argument, and this is a {}",
                    evaluated.ty
                ),
            );
            return None;
        }
        Some(evaluated.value.as_ref().and_then(integral_bits))
    }

    /// `$size`, `$left`, `$right`, `$high`, `$low`, `$increment`,
    /// `$dimensions` and `$unpacked_dimensions` over a dimension of a type
    /// (IEEE 1800-2017 §20.7). Dimension 1 is the outermost, and the
    /// dimension asked for shall be a positive constant within the type's.
    /// A dynamic array and a queue index their elements from 0 (IEEE
    /// 1800-2017 §7.5.1, §7.10.1): where a value is asked for and the
    /// argument is an expression, the elements it holds give the outermost
    /// dimension its bounds, `[0:size-1]`. Only the queries that depend on
    /// the length need to read the expression. `$size` of an expression's
    /// dynamically sized outermost dimension can be typed without a value,
    /// as `size` is. A type operand must have fixed dimensions (§20.7).
    /// An expression may select a variable-sized dimension only if it is
    /// the outermost (§20.7.1). A string value stands as the packed constant
    /// of its characters (IEEE 1364-2005 §2.6.1), which gives the packed
    /// dimension its value reads.
    fn array_query(
        &mut self,
        name: &str,
        args: &[ast::Arg],
        range: TextRange,
        want: bool,
    ) -> Evaluated {
        let [arg, rest @ ..] = args else {
            return self.error(range, format!("`${name}` takes one or two arguments"));
        };
        if !rest.is_empty() && matches!(name, "dimensions" | "unpacked_dimensions") {
            // The two counts take no dimension number (IEEE 1800-2017 §20.7).
            return self.error(range, format!("`${name}` takes one argument"));
        }
        let evaluated = self.type_or_expression(arg);
        if evaluated.ty == DataType::Error {
            return Evaluated::error();
        }
        let is_type = evaluated.is_type
            || Self::written_type(arg).is_some()
            || matches!(arg.expr(), Some(ast::Expr::Node(ast::ExprKind::Type(_))));
        let (mut dimensions, unpacked) = query_dimensions(&evaluated.ty, !is_type);
        // The restriction is on the type operand itself, even for dimension
        // counts or a query of its fixed-size element (§20.7).
        if is_type
            && dimensions
                .iter()
                .any(|dim| !matches!(dim, Dimension::Fixed(_)))
        {
            return self.error(
                arg.syntax().text_range(),
                format!(
                    "`${name}` cannot query the dynamically sized array type `{}` directly",
                    evaluated.ty
                ),
            );
        }
        let number = match rest {
            [] => None,
            [dimension] => {
                let selector_required = self
                    .skipped_reads
                    .as_ref()
                    .is_some_and(|reads| reads.borrow().requires_query_selector(arg.syntax()));
                let deferred = !want
                    && !selector_required
                    && self.skipped_reads.as_ref().is_some_and(|reads| {
                        reads.borrow().dimension_is_deferred(dimension.syntax())
                    });
                let mut runs =
                    !deferred && (want || !Self::calls_a_function(dimension) || selector_required);
                let mut trial_read = None;
                if runs && !want {
                    // While a declaration or the default of a call is typed,
                    // its formals hold no values yet. A dimension that fails
                    // only for want of a runtime value is read when a call's
                    // arguments are bound, so defer it like a call's value.
                    // A call read for its type alone never needs it.
                    let saved = std::mem::take(self.diags);
                    let read = self.argument(dimension, true);
                    let trial = std::mem::replace(self.diags, saved);
                    if trial.has_errors()
                        && !trial.failed_constant_probe()
                        && (self.skipped_reads.is_some()
                            || self.reads_unvalued_local(dimension.syntax()))
                    {
                        runs = false;
                    } else {
                        self.diags.extend(trial);
                        trial_read = Some(read);
                    }
                }
                let mut evaluated = match trial_read {
                    Some(read) => read,
                    None => self.argument(dimension, runs),
                };
                if evaluated.ty == DataType::Error {
                    return Self::poison();
                }
                if !evaluated.ty.is_integral() || evaluated.is_type {
                    return self.error(
                        dimension.syntax().text_range(),
                        "the dimension shall be a positive constant",
                    );
                }
                let folds = !runs
                    && self
                        .skipped_reads
                        .as_ref()
                        .is_some_and(|reads| reads.borrow().folds_call_site_selector(arg.syntax()));
                if folds {
                    // Only the dimension is needed here. A skipped recursive
                    // call may have a type without a foldable value.
                    evaluated.value =
                        self.skipped_value(|probe| probe.argument(dimension, true).value);
                }
                if (deferred && !folds) || (!runs && evaluated.value.is_none()) {
                    if let Some(reads) = &self.skipped_reads {
                        // One is the only positive one-bit dimension number.
                        let count = if evaluated.ty.bit_width() == Some(1) {
                            1
                        } else {
                            dimensions.len()
                        };
                        let mut bounds = dimensions.iter().take(count).map(|&dim| {
                            matches!(dim, Dimension::Dynamic(_) | Dimension::PackedString)
                                && query_bound(name, dim) == ArrayQuery::NotConstant
                        });
                        let first = bounds.next().unwrap_or(false);
                        let needs_arguments = self.scope.is_constant_function()
                            || self.reads_unvalued_local(dimension.syntax());
                        let mut reads = reads.borrow_mut();
                        let site = reads.site();
                        if needs_arguments {
                            site.deferred_dimensions.push(dimension.syntax().clone());
                        } else {
                            site.call_site_query_args.push(arg.syntax().clone());
                        }
                        let mixed = bounds.any(|needs_length| needs_length != first);
                        if mixed {
                            site.deferred_query_args.push(arg.syntax().clone());
                        }
                        if first || mixed {
                            site.value_query_args.push(arg.syntax().clone());
                        }
                    }
                    return Evaluated::new(DataType::int(), None);
                }
                match evaluated
                    .value
                    .and_then(|value| value.to_i128())
                    .and_then(|number| usize::try_from(number).ok())
                {
                    Some(number) if number > 0 => Some(number),
                    _ => {
                        return self.array_dimension_error(
                            dimension.syntax().text_range(),
                            "the dimension shall be a positive constant",
                            want,
                        )
                    }
                }
            }
            _ => return self.error(range, format!("`${name}` takes one or two arguments")),
        };
        let selected = number.unwrap_or(1) - 1;
        // A query on an expression may select a dynamic array or queue
        // dimension only at dimension 1 (§20.7.1).
        if selected > 0 && matches!(dimensions.get(selected), Some(Dimension::Dynamic(_))) {
            let message = if name == "size" {
                format!(
                    "the size of a dimension of `{}` is not constant",
                    evaluated.ty
                )
            } else {
                format!(
                    "`${name}` of a dynamically sized dimension of `{}` is not \
                     constant and cannot be queried directly",
                    evaluated.ty
                )
            };
            return self.array_dimension_error(arg.syntax().text_range(), message, want);
        }
        // Resolve the dimension before reading the argument. Type-determined
        // queries must not evaluate an expression that happens to be an array.
        let runtime_length = matches!(
            dimensions.get(selected),
            Some(Dimension::Dynamic(_) | Dimension::PackedString)
        );
        let mut answer = array_query(name, &dimensions, unpacked, number);
        if want && runtime_length && answer == ArrayQuery::NotConstant {
            if let Err(reported) = self.read_dimension(arg, &mut dimensions[selected]) {
                return reported;
            }
            answer = array_query(name, &dimensions, unpacked, number);
        }
        match answer {
            ArrayQuery::Value(value) => int(value),
            // A legal runtime size query has type int even without a value.
            ArrayQuery::NotConstant if !want && runtime_length => {
                // The selected bound needs the argument's runtime length, so
                // a skipped read of it is a value read (§11.4.11).
                if let Some(reads) = &self.skipped_reads {
                    reads
                        .borrow_mut()
                        .site()
                        .value_query_args
                        .push(arg.syntax().clone());
                }
                Evaluated::new(DataType::int(), None)
            }
            // Legal at run time: an optional constant fold may fall back.
            ArrayQuery::NotConstant if runtime_length => {
                self.diags.runtime_value_error(
                    arg.syntax().text_range(),
                    format!(
                        "the size of a dimension of `{}` is not constant",
                        evaluated.ty
                    ),
                );
                Self::poison()
            }
            ArrayQuery::NotConstant => self.error(
                arg.syntax().text_range(),
                format!(
                    "the size of a dimension of `{}` is not constant",
                    evaluated.ty
                ),
            ),
            ArrayQuery::Fewer { count } => self.array_dimension_error(
                arg.syntax().text_range(),
                format!(
                    "`{}` has {count} dimension{}, not {}",
                    evaluated.ty,
                    if count == 1 { "" } else { "s" },
                    number.unwrap_or(1)
                ),
                want,
            ),
        }
    }

    /// Whether `node` names an argument or a variable of a function that
    /// has no value where the function is typed.
    pub(super) fn reads_unvalued_local(&self, node: &SyntaxNode) -> bool {
        std::iter::once(node.clone())
            .chain(node.descendants())
            .filter_map(ast::PathExpr::cast)
            .filter_map(|path| path.segments().next())
            .any(|name| self.scope.is_unvalued_local(&name))
    }

    fn array_dimension_error(
        &mut self,
        range: TextRange,
        message: impl Into<String>,
        want: bool,
    ) -> Evaluated {
        if want {
            if let Some(probe) = self.skipped_call_probe {
                probe.invalid_dimension.set(true);
            }
        }
        self.error(range, message)
    }

    /// Read the value only for a bound that depends on it. A runtime
    /// operand leaves the length unknown. Other errors belong to the
    /// expression itself and propagate to the query.
    fn read_dimension(
        &mut self,
        arg: &ast::Arg,
        dimension: &mut Dimension,
    ) -> Result<(), Evaluated> {
        let saved = std::mem::take(self.diags);
        let read = self.argument(arg, true);
        let trial = std::mem::replace(self.diags, saved);
        // A packed string bound needs the actual bytes. Keep the operand's
        // diagnostic when a constant read cannot supply them.
        if trial.failed_constant_probe()
            || (matches!(dimension, Dimension::PackedString) && trial.has_errors())
        {
            self.diags.extend(trial);
            return Err(Self::poison());
        }
        let mut value = read.value.as_ref();
        match dimension {
            Dimension::Dynamic(size) => {
                if let Some(Value::Array(elements)) = value {
                    *size = Some(elements.len());
                }
            }
            Dimension::PackedString => {
                // An array of strings takes its packed range from its first
                // element. A select already supplied the selected element.
                while let Some(Value::Array(elements)) = value {
                    value = elements.first();
                }
                if let Some(Value::Str(bytes)) = value {
                    // The empty packed string holds one zero byte (§2.6.1).
                    *dimension =
                        Dimension::Fixed(Range::new(bytes.len().max(1) as i128 * 8 - 1, 0));
                }
            }
            Dimension::Fixed(_) | Dimension::Unbounded => {}
        }
        Ok(())
    }

    /// Evaluate a mathematical function or numeric conversion with arguments
    /// read in the scope of the call (IEEE 1800-2017 §20.4, §20.8). Validate
    /// the form before asking the caller to read any argument. A reader
    /// that cannot supply a typed operand gives its kind for the diagnostic.
    pub(crate) fn number_function(
        callee: &ast::PathExpr,
        call: Option<&ast::Call>,
        name: &str,
        args: &[ast::Arg],
        mut read: impl FnMut(&ast::Arg) -> Result<Evaluated, &'static str>,
    ) -> Result<Evaluated, Diagnostic> {
        let written_name = callee.name().unwrap_or_default();
        // The `shortreal` conversions came with the type, in SystemVerilog.
        if matches!(name, "shortrealtobits" | "bitstoshortreal") {
            BitQuery::validate_call(callee, call, written_name)?;
        } else {
            BitQuery::validate_bare(callee, call, written_name)?;
        }
        let range = call.map_or_else(
            || callee.syntax().text_range(),
            |call| call.syntax().text_range(),
        );
        number_function_arguments(name, args, omits_argument(call, args), range)?;
        let integral_only = matches!(name, "itor" | "bitstoreal" | "bitstoshortreal");
        let need = if integral_only { INTEGRAL } else { NUMERIC };
        let mut values = Vec::with_capacity(args.len());
        for arg in args {
            let argument = if Self::written_type(arg).is_some() {
                Err("a type")
            } else {
                read(arg)
            };
            let other = match argument {
                Ok(operand) if operand.ty == DataType::Error => return Ok(Evaluated::error()),
                Ok(operand) if operand.is_type => "a type".into(),
                Ok(operand)
                    if operand.ty.is_integral() || (!integral_only && operand.ty.is_real()) =>
                {
                    values.push(operand.value);
                    continue;
                }
                Ok(operand) => format!("a {}", operand.ty),
                Err(kind) => kind.into(),
            };
            return Err(Diagnostic::error(
                arg.syntax().text_range(),
                format!("`${name}` {need}, and this is {other}"),
            ));
        }
        let real = |value: &Option<Value>| value.as_ref().and_then(Value::as_real);
        Ok(match values.as_slice() {
            [value] if is_conversion(name) => Self::conversion_function(name, value.as_ref()),
            [value] => Evaluated::new(
                DataType::real(),
                real(value).map(|value| Value::Real(math_value(name, value, 0.0))),
            ),
            [first, second] => Evaluated::new(
                DataType::real(),
                real(first)
                    .zip(real(second))
                    .map(|(first, second)| Value::Real(math_value(name, first, second))),
            ),
            _ => unreachable!("number_function_arguments checked the argument count"),
        })
    }

    fn conversion_function(name: &str, value: Option<&Value>) -> Evaluated {
        let real = value.and_then(Value::as_real);
        match name {
            "itor" => Evaluated::new(DataType::real(), real.map(Value::Real)),
            "rtoi" => Evaluated::new(
                DataType::integer(),
                value.map(|value| {
                    Value::Int(
                        match value {
                            Value::Int(bits, sign) => rtoi_integral(bits, *sign),
                            value => rtoi(value.as_real().unwrap_or(f64::NAN)),
                        },
                        Sign::Signed,
                    )
                }),
            ),
            "bitstoreal" | "bitstoshortreal" => {
                let short = name == "bitstoshortreal";
                let ty = if short {
                    DataType::shortreal()
                } else {
                    DataType::real()
                };
                let value = value.and_then(integral_bits).map(|bits| {
                    if short {
                        let real = bits
                            .resized(32, Sign::Unsigned)
                            .to_u128()
                            .map(|raw| widen_single(f32::from_bits(raw as u32)));
                        return Value::Real(real.unwrap_or(f64::NAN));
                    }
                    Value::Real(bitstoreal(&bits))
                });
                Evaluated::new(ty, value)
            }
            "realtobits" => Evaluated::new(
                DataType::time(),
                real.map(|real| {
                    Value::Int(Vec4::from_u128(64, real.to_bits() as u128), Sign::Unsigned)
                }),
            ),
            // An integral argument is rounded to `shortreal` once: by way of
            // a `real` it can land on a midpoint of two `shortreal` values.
            "shortrealtobits" => Evaluated::new(
                DataType::vector(32, Sign::Unsigned),
                value
                    .and_then(|value| value.convert_to(&DataType::shortreal()).as_real())
                    .map(|single| {
                        Value::Int(
                            Vec4::from_u128(32, u128::from(narrow_single(single).to_bits())),
                            Sign::Unsigned,
                        )
                    }),
            ),
            _ => unreachable!("a conversion of a number"),
        }
    }

    /// Check the value operand of a bit-vector query or `$countbits` and
    /// collect its bit-stream parts (IEEE 1800-2017 §20.9, §6.24.3).
    /// The inner `None` means no value was read. The outer `None` means
    /// the operand has already been diagnosed.
    fn bit_stream_parts(
        &mut self,
        name: &str,
        operand: &ast::Arg,
        evaluated: &Evaluated,
    ) -> Option<Option<Vec<Vec4>>> {
        if evaluated.ty == DataType::Error {
            return None;
        }
        if evaluated.is_type {
            self.error(
                operand.syntax().text_range(),
                format!("`${name}` requires a bit-stream expression"),
            );
            return None;
        }
        if evaluated.ty.is_integral() {
            return Some(
                evaluated
                    .value
                    .as_ref()
                    .and_then(|value| integral_bits(value).map(|bits| vec![bits])),
            );
        }
        if !is_bit_stream(&evaluated.ty) {
            self.error(
                operand.syntax().text_range(),
                format!("`${name}` requires a bit-stream expression"),
            );
            return None;
        }
        Some(evaluated.value.as_ref().and_then(query_parts))
    }

    /// A bit-vector query takes a self-determined bit-stream argument.
    fn bit_query(
        &mut self,
        call: Option<&ast::Call>,
        query: BitQuery,
        name: &str,
        args: &[ast::Arg],
        range: TextRange,
        want: bool,
    ) -> Evaluated {
        // A system function has no argument of a name (IEEE 1800-2017
        // Annex A.8.2): Icarus Verilog 13.0 and Verilator refuse it.
        if let Some(named) = args
            .first()
            .filter(|arg| args.len() == 1 && arg.name().is_some())
        {
            return self.unsupported(
                named.syntax().text_range(),
                format!("a named argument to `${name}`"),
            );
        }
        if let Err(error) =
            check_argument_count(name, args.len(), omits_argument(call, args), range)
        {
            return self.error(error.range, error.message);
        }
        let arg = &args[0];
        if !self.written_expression(arg, &format!("`${name}` requires a bit-stream expression")) {
            return Evaluated::error();
        }
        let evaluated = self.argument(arg, want);
        let Some(parts) = self.bit_stream_parts(name, arg, &evaluated) else {
            return Evaluated::error();
        };
        let result_type = constant_result_type(name).expect("the type of a bit-vector query");
        Evaluated::new(
            result_type,
            parts.map(|parts| {
                let (bits, sign) = query.evaluate_parts(&parts);
                Value::Int(bits, sign)
            }),
        )
    }

    /// `$countbits(v, '0, '1, ...)`: the number of bits of `v` whose value is
    /// one of the control bits, an `int` (IEEE 1800-2017 §20.9). The value
    /// is read as a bit-vector query reads it, and each control by its
    /// least significant bit.
    fn countbits(
        &mut self,
        call: Option<&ast::Call>,
        args: &[ast::Arg],
        range: TextRange,
        want: bool,
    ) -> Evaluated {
        if let Err(error) =
            check_argument_count("countbits", args.len(), omits_argument(call, args), range)
        {
            return self.error(error.range, error.message);
        }
        let (value, controls) = args.split_first().expect("the argument count was checked");
        for arg in args {
            if arg.name().is_some() {
                return self.unsupported(
                    arg.syntax().text_range(),
                    "a named argument to `$countbits`",
                );
            }
        }
        if !self.written_expression(value, "`$countbits` requires a bit-stream expression") {
            return Evaluated::error();
        }
        let evaluated = self.argument(value, want);
        let Some(parts) = self.bit_stream_parts("countbits", value, &evaluated) else {
            return Evaluated::error();
        };
        let mut wanted = Vec::with_capacity(controls.len());
        // A control without a constant value leaves the result unknown, and
        // the remaining controls are still checked.
        let mut known = true;
        for control in controls {
            if !self.written_expression(control, CONTROL_BIT) {
                return Evaluated::error();
            }
            let evaluated = self.argument(control, want);
            let Some(bits) = self.control_argument(control, &evaluated) else {
                return Evaluated::error();
            };
            match bits {
                Some(bits) => match control_bit(&bits) {
                    Some(bit) => wanted.push(bit),
                    None => return self.error(control.syntax().text_range(), CONTROL_BIT),
                },
                None => known = false,
            }
        }
        Evaluated::new(
            DataType::int(),
            parts.filter(|_| known).map(|parts| {
                let count: u64 = parts
                    .iter()
                    .map(|part| u64::from(count_matching_bits(part, &wanted)))
                    .sum();
                Value::int(count as i128, 32, Sign::Signed)
            }),
        )
    }

    /// The bits of a control argument of `$countbits`: an integral value,
    /// `None` after a diagnostic. A control is one of `'0`, `'1`, `'x` and
    /// `'z` (IEEE 1800-2017 §20.9), and a real or a string is none of them,
    /// an error at the control bit as Icarus Verilog 13.0 refuses the call.
    fn control_argument(
        &mut self,
        control: &ast::Arg,
        evaluated: &Evaluated,
    ) -> Option<Option<Vec4>> {
        if evaluated.ty == DataType::Error {
            return None;
        }
        if evaluated.is_type || !evaluated.ty.is_integral() {
            self.error(control.syntax().text_range(), CONTROL_BIT);
            return None;
        }
        Some(evaluated.value.as_ref().and_then(integral_bits))
    }

    /// Whether an argument of a bit-vector query or of `$countbits` writes
    /// an expression of a kind the function reads. One that writes none, a
    /// data type keyword, or a lone keyword literal such as `null`, of the
    /// `chandle` type (IEEE 1800-2017 §6.14; Annex A.8.2), is an error of
    /// the design at the argument with `message`, the words the function
    /// gives an operand of another kind; each reference refuses
    /// `$countones(int)`.
    fn written_expression(&mut self, argument: &ast::Arg, message: &str) -> bool {
        match argument.expr() {
            Some(ast::Expr::Node(_)) | Some(ast::Expr::Str(_)) => return true,
            // In an index of a queue, `$` is an `int` (§7.10.1).
            Some(ast::Expr::Token(token))
                if token.kind() == SyntaxKind::DOLLAR && self.queue_last.is_some() =>
            {
                return true;
            }
            _ => {}
        }
        self.error(argument.syntax().text_range(), message.to_owned());
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iapyx_syntax::{Language, SyntaxKind};

    // The operand can have a numeric type without having a constant value.
    // Such an operand must not manufacture a NaN or an unknown bit vector.
    #[test]
    fn number_functions_preserve_absent_operand_values() {
        for (name, operand_type, result_type) in [
            ("itor", DataType::int(), DataType::real()),
            ("rtoi", DataType::real(), DataType::integer()),
            ("realtobits", DataType::real(), DataType::time()),
            ("bitstoreal", DataType::time(), DataType::real()),
            (
                "shortrealtobits",
                DataType::shortreal(),
                DataType::vector(32, Sign::Unsigned),
            ),
            ("bitstoshortreal", DataType::int(), DataType::shortreal()),
            ("sqrt", DataType::real(), DataType::real()),
        ] {
            let source = format!("module m; localparam X = ${name}(operand); endmodule");
            let tree = Language::SystemVerilog.parse(&source).syntax();
            let call = ast::Call::from_syntax(tree.descendant(SyntaxKind::CALL).unwrap());
            let callee = call.callee().unwrap();
            let args = Evaluator::arguments(&call);
            let result = Evaluator::number_function(&callee, Some(&call), name, &args, |_| {
                Ok(Evaluated::new(operand_type.clone(), None))
            })
            .unwrap();
            assert_eq!(result.ty, result_type, "${name}");
            assert_eq!(result.value, None, "${name}");
        }
    }
}
