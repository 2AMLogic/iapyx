//! The VPI value formats. The expected values marked "Icarus" were read from
//! Icarus Verilog 13.0 (`v13_0`, the pin of `tools/oracle/pins.toml`) by a
//! VPI module that calls `vpi_get_value` and `vpi_put_value` with
//! `vpiNoDelay` on a variable of the stated width.

use iapyx::vpi_value::{
    get, put_real, put_vector, Format, Object, Put, PutError, SimTime, Value, VecVal,
};
use iapyx_value::{Bit, Sign, Vec4};
use proptest::prelude::*;

fn bits(text: &str) -> Vec4 {
    Vec4::parse(text).expect("a binary literal")
}

fn read(value: &Vec4, sign: Sign, format: Format) -> Value {
    get(Object::Vector(value, sign), format)
}

fn text(value: &Vec4, sign: Sign, format: Format) -> String {
    match read(value, sign, format) {
        Value::Str(text) => String::from_utf8(text).expect("ASCII"),
        other => panic!("not a string: {other:?}"),
    }
}

fn int(value: &Vec4, sign: Sign) -> i32 {
    match read(value, sign, Format::Int) {
        Value::Int(int) => int,
        other => panic!("not an integer: {other:?}"),
    }
}

fn real(value: &Vec4, sign: Sign) -> f64 {
    match read(value, sign, Format::Real) {
        Value::Real(real) => real,
        other => panic!("not a real: {other:?}"),
    }
}

fn written(width: u32, put: Put<'_>) -> String {
    put_vector(width, put).expect("accepted").to_string()
}

#[test]
fn reads_of_unknown_bits_match_icarus() {
    // Value, octal, decimal, hexadecimal, integer.
    let cases = [
        ("xxxxxxxx", "xxx", "x", "xx", 0),
        ("zzzzzzzz", "zzz", "z", "zz", 0),
        ("0000000x", "00X", "X", "0X", 0),
        ("0000000z", "00Z", "Z", "0Z", 0),
        ("xxxxzzzz", "xXz", "X", "xz", 0),
        ("000000xz", "00X", "X", "0X", 0),
        ("00000xz1", "00X", "X", "0X", 1),
        ("zz00001zzz", "zZ1z", "Z", "z0Z", 8),
        ("xxxxxxxxxx", "xxxx", "x", "xxx", 0),
    ];
    for (value, oct, dec, hex, integer) in cases {
        let value = bits(value);
        for sign in [Sign::Unsigned, Sign::Signed] {
            assert_eq!(text(&value, sign, Format::BinStr), value.to_string());
            assert_eq!(text(&value, sign, Format::OctStr), oct, "{value:?}");
            assert_eq!(text(&value, sign, Format::DecStr), dec, "{value:?}");
            assert_eq!(text(&value, sign, Format::HexStr), hex, "{value:?}");
        }
        assert_eq!(int(&value, Sign::Unsigned), integer, "{value:?}");
    }
}

#[test]
fn integer_reads_take_the_low_32_bits_as_icarus_does() {
    assert_eq!(int(&Vec4::ones(8), Sign::Signed), -1);
    assert_eq!(int(&Vec4::ones(8), Sign::Unsigned), 255);
    assert_eq!(int(&Vec4::ones(32), Sign::Unsigned), -1);
    assert_eq!(int(&Vec4::from_u64(33, 0x1_0000_0005), Sign::Unsigned), 5);
    assert_eq!(int(&Vec4::from_u64(33, 0x1_ffff_fffb), Sign::Signed), -5);
    let wide = Vec4::from_u64(40, 0x41_0042_0000);
    assert_eq!(int(&wide, Sign::Unsigned), 0x0042_0000);
    // The x is made 0 and the sign bit that remains is extended.
    assert_eq!(int(&bits("1000000x"), Sign::Signed), -128);
    assert_eq!(int(&bits("x000"), Sign::Signed), 0);
    assert_eq!(int(&Vec4::zero(0), Sign::Signed), 0);
}

#[test]
fn decimal_and_real_reads_keep_every_bit() {
    let minus_three = Vec4::from_real(100, -3.0, false);
    assert_eq!(text(&minus_three, Sign::Signed, Format::DecStr), "-3");
    assert_eq!(real(&minus_three, Sign::Signed), -3.0);
    let ones = Vec4::ones(64);
    assert_eq!(
        text(&ones, Sign::Unsigned, Format::DecStr),
        "18446744073709551615"
    );
    assert_eq!(real(&ones, Sign::Unsigned), 18_446_744_073_709_551_615.0);
    assert_eq!(
        real(&Vec4::from_u64(33, 0x1_0000_0005), Sign::Unsigned),
        4_294_967_301.0
    );
    assert_eq!(real(&Vec4::ones(2000), Sign::Unsigned), f64::INFINITY);
}

#[test]
fn real_reads_take_unknown_bits_as_zero() {
    // §6.12.2. Icarus agrees on the first two and reads -0 for the third.
    assert_eq!(real(&bits("xxxxzzzz"), Sign::Unsigned), 0.0);
    assert_eq!(real(&bits("zz00001zzz"), Sign::Unsigned), 8.0);
    assert_eq!(real(&bits("1000000x"), Sign::Signed), -128.0);
}

#[test]
fn string_reads_match_icarus() {
    let string = |value: &Vec4| text(value, Sign::Unsigned, Format::String);
    assert_eq!(string(&Vec4::from_u64(32, 0x0041_0042)), "A B");
    assert_eq!(string(&Vec4::from_u64(40, 0x41_0042_0000)), "A B  ");
    assert_eq!(string(&Vec4::zero(16)), "");
    assert_eq!(string(&Vec4::unknown(8)), "");
    // Widths that are no multiple of 8: the top byte holds what is left.
    assert_eq!(string(&Vec4::from_u64(12, 0x800)), "\u{8} ");
    assert_eq!(string(&Vec4::from_u64(12, 0x142)), "\u{1}B");
}

#[test]
fn binary_writes() {
    let write = |text: &str| written(8, Put::BinStr(text.as_bytes()));
    // As Icarus: short strings extend, long ones keep their low bits.
    assert_eq!(write("1"), "00000001");
    assert_eq!(write("11"), "00000011");
    assert_eq!(write("x1"), "xxxxxxx1");
    assert_eq!(write("z1"), "zzzzzzz1");
    assert_eq!(write("0x"), "0000000x");
    assert_eq!(write("111100001111"), "00001111");
    assert_eq!(write("XZxz"), "xxxxxzxz");
    assert_eq!(write("X"), "xxxxxxxx");
    assert_eq!(write("Z"), "zzzzzzzz");
}

#[test]
fn malformed_binary_strings_are_errors() {
    // Icarus warns and writes all x for `12ab`, `?` and ` 1`, takes `-1` as
    // all ones, and aborts on an empty string and on `1_0`.
    let error = |text: &[u8]| put_vector(8, Put::BinStr(text)).expect_err("refused");
    assert_eq!(error(b""), PutError::Empty);
    for (text, at, byte) in [
        (&b"12ab"[..], 1, b'2'),
        (b"1_0", 1, b'_'),
        (b"?", 0, b'?'),
        (b" 1", 0, b' '),
        (b"-1", 0, b'-'),
        // A digit that the width would cut off is still checked.
        (b"2000000000", 0, b'2'),
        (b"1\xff", 1, 0xff),
    ] {
        assert_eq!(error(text), PutError::BadDigit { at, byte });
    }
    assert_eq!(
        error(b"_").to_string(),
        "byte 0 of the binary string, '_', is not 0, 1, x or z"
    );
}

#[test]
fn integer_and_real_writes_extend_like_icarus() {
    let ones = |width| Vec4::ones(width);
    for width in [64, 100] {
        assert_eq!(put_vector(width, Put::Int(-1)), Ok(ones(width)));
        assert_eq!(put_vector(width, Put::Real(-1.0)), Ok(ones(width)));
        assert_eq!(put_vector(width, Put::Int(5)), Ok(Vec4::from_u64(width, 5)));
        assert_eq!(
            put_vector(width, Put::Real(-2.5)),
            put_vector(width, Put::Int(-3))
        );
    }
    assert_eq!(
        put_vector(100, Put::Int(i32::MIN)),
        Ok(Vec4::from_real(100, -2_147_483_648.0, false))
    );
    assert_eq!(written(8, Put::Int(-1)), "11111111");
    assert_eq!(written(8, Put::Int(i32::MIN)), "00000000");
    assert_eq!(written(8, Put::Real(2.5)), "00000011");
    assert_eq!(written(8, Put::Real(-2.5)), "11111101");
    assert_eq!(
        put_vector(100, Put::Real(1e20)),
        Ok(Vec4::from_u128(100, 100_000_000_000_000_000_000))
    );
    for real in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(put_vector(100, Put::Real(real)), Ok(Vec4::unknown(100)));
    }
}

#[test]
fn string_writes_match_icarus() {
    let write = |width, text: &str| put_vector(width, Put::String(text.as_bytes()));
    let value = |width, value| Ok(Vec4::from_u64(width, value));
    assert_eq!(write(8, "AB"), value(8, 0x42));
    assert_eq!(write(8, ""), value(8, 0));
    assert_eq!(write(12, "A"), value(12, 0x041));
    assert_eq!(write(12, "AB"), value(12, 0x142));
    assert_eq!(write(12, "ABC"), value(12, 0x243));
    assert_eq!(write(32, "A"), value(32, 0x41));
    assert_eq!(
        write(100, "hello"),
        Ok(Vec4::from_u128(100, 0x68_656c_6c6f))
    );
}

#[test]
fn vector_words_and_their_order() {
    // Bit 0 upwards: 0, 1, x, z, then the word boundary.
    let mut value = Vec4::zero(65);
    for (i, bit) in [
        (1, Bit::One),
        (2, Bit::X),
        (3, Bit::Z),
        (31, Bit::One),
        (32, Bit::X),
        (63, Bit::Z),
        (64, Bit::One),
    ] {
        value.set_bit(i, bit);
    }
    let word = |aval, bval| VecVal { aval, bval };
    let expected = [
        word(0x8000_0006, 0x0000_000c),
        word(0x0000_0001, 0x8000_0001),
        word(0x0000_0001, 0x0000_0000),
    ];
    assert_eq!(
        read(&value, Sign::Unsigned, Format::Vector),
        Value::Vector(expected.to_vec())
    );
    assert_eq!(put_vector(65, Put::Vector(&expected)), Ok(value));
    // Bits above the width are ignored, and are 0 in what is read.
    let full = word(u32::MAX, u32::MAX);
    for (width, top) in [(31, 0x7fff_ffff), (32, u32::MAX), (33, 1), (64, u32::MAX)] {
        let words = vec![full; (width as usize).div_ceil(32)];
        let value = put_vector(width, Put::Vector(&words)).expect("accepted");
        assert_eq!(value, Vec4::unknown(width));
        let Value::Vector(read) = read(&value, Sign::Unsigned, Format::Vector) else {
            panic!("not a vector");
        };
        assert_eq!(read.len(), words.len());
        assert_eq!(read.last(), Some(&word(top, top)));
    }
}

#[test]
fn a_vector_of_the_wrong_length_is_an_error() {
    for found in [0, 1, 3] {
        let words = vec![VecVal::default(); found];
        assert_eq!(
            put_vector(33, Put::Vector(&words)),
            Err(PutError::WordCount { expected: 2, found })
        );
    }
}

#[test]
fn real_reads_at_the_signed_64_bit_minimum() {
    let min = i64::MIN as f64;
    let read = |real, format| get(Object::Real(real), format);
    // Pinned Icarus returns exactly 64 binary digits and 16 hex digits.
    assert_eq!(
        read(min, Format::BinStr),
        Value::Str(b"1000000000000000000000000000000000000000000000000000000000000000".to_vec())
    );
    assert_eq!(
        read(min, Format::HexStr),
        Value::Str(b"8000000000000000".to_vec())
    );
    assert_eq!(
        read(min, Format::Vector),
        Value::Vector(vec![
            VecVal { aval: 0, bval: 0 },
            VecVal {
                aval: 0x8000_0000,
                bval: 0
            },
        ])
    );
    // The next more negative real needs 65 bits, as does -2^64.
    assert_eq!(
        read(min.next_down(), Format::HexStr),
        Value::Str(b"17ffffffffffff800".to_vec())
    );
    assert_eq!(
        read(min * 2.0, Format::HexStr),
        Value::Str(b"10000000000000000".to_vec())
    );
}

#[test]
fn binary_writes_to_reals_use_the_whole_input() {
    let write = |text: &str| put_real(Put::BinStr(text.as_bytes()));
    // 2^100 plus half a unit in the last place. The low bit breaks the tie.
    let halfway = format!("1{}1{}", "0".repeat(52), "0".repeat(46));
    let high = 2f64.powi(100);
    assert_eq!(write(&format!("{halfway}Z")), Ok(high));
    assert_eq!(write(&format!("{halfway}1")), Ok(high.next_up()));
    assert_eq!(write("1Z_?"), Err(PutError::BadDigit { at: 2, byte: b'_' }));
}

#[test]
fn real_objects() {
    let read = |real, format| get(Object::Real(real), format);
    let str = |text: &str| Value::Str(text.as_bytes().to_vec());
    assert_eq!(read(2.5, Format::Real), Value::Real(2.5));
    // Icarus rounds halfway cases away from zero for integer and binary reads.
    assert_eq!(read(2.5, Format::Int), Value::Int(3));
    assert_eq!(read(-2.5, Format::Int), Value::Int(-3));
    assert_eq!(read(2.5, Format::BinStr), str("11"));
    assert_eq!(
        read(-2.5, Format::BinStr),
        str(&format!("{}01", "1".repeat(62)))
    );
    assert_eq!(read(-2.5, Format::DecStr), str("-3"));
    assert_eq!(read(-0.4, Format::DecStr), str("0"));
    assert_eq!(read(2.5, Format::HexStr), str("3"));
    assert_eq!(read(1e20, Format::DecStr), str("100000000000000000000"));
    assert_eq!(read(-1e20, Format::DecStr), str("-100000000000000000000"));
    assert_eq!(
        read(-2.5, Format::Vector),
        Value::Vector(vec![
            VecVal {
                aval: 0xffff_fffd,
                bval: 0
            },
            VecVal {
                aval: u32::MAX,
                bval: 0
            },
        ])
    );
    // Icarus reports octal and string reads of a real as unsupported.
    // iapyx formats the rounded integer in octal and the real itself as text.
    assert_eq!(read(2.5, Format::OctStr), str("3"));
    assert_eq!(read(8.5, Format::OctStr), str("11"));
    assert_eq!(read(2.5, Format::String), str("2.5"));
    assert_eq!(read(1.0 / 3.0, Format::String), str("0.3333333333333333"));
    assert_eq!(read(1e20, Format::String), str("1e+20"));
    for real in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(read(real, Format::Int), Value::Int(0));
        assert_eq!(read(real, Format::DecStr), str("x"));
    }
    assert_eq!(read(f64::NEG_INFINITY, Format::String), str("-inf"));

    assert_eq!(put_real(Put::Real(2.5)), Ok(2.5));
    assert!(put_real(Put::Real(f64::NAN)).expect("kept").is_nan());
    assert_eq!(put_real(Put::Int(-7)), Ok(-7.0));
    // As Icarus, x is 0.
    assert_eq!(put_real(Put::BinStr(b"1x1")), Ok(5.0));
    assert_eq!(put_real(Put::BinStr(b"")), Err(PutError::Empty));
    assert_eq!(put_real(Put::String(b"2")), Err(PutError::NotForReal));
    assert_eq!(put_real(Put::Vector(&[])), Err(PutError::NotForReal));
}

#[test]
fn simulation_time_halves() {
    for (time, high, low) in [
        (0, 0, 0),
        (u64::from(u32::MAX), 0, u32::MAX),
        (1 << 32, 1, 0),
        ((1 << 32) + 1, 1, 1),
        (u64::MAX, u32::MAX, u32::MAX),
    ] {
        assert_eq!(SimTime::from(time), SimTime { high, low });
        assert_eq!(u64::from(SimTime { high, low }), time);
    }
}

fn any_vector() -> impl Strategy<Value = Vec4> {
    let bit = prop_oneof![Just(Bit::Zero), Just(Bit::One), Just(Bit::X), Just(Bit::Z)];
    proptest::collection::vec(bit, 1..=260).prop_map(|bits| Vec4::from_bits(&bits))
}

proptest! {
    #[test]
    fn binary_and_vector_round_trip(value in any_vector()) {
        let width = value.width();
        let Value::Str(text) = read(&value, Sign::Unsigned, Format::BinStr) else {
            panic!("not a string");
        };
        prop_assert_eq!(put_vector(width, Put::BinStr(&text)), Ok(value.clone()));
        let Value::Vector(words) = read(&value, Sign::Unsigned, Format::Vector) else {
            panic!("not a vector");
        };
        prop_assert_eq!(put_vector(width, Put::Vector(&words)), Ok(value));
    }
}
