//! The declarations of the typedef `Via` that the class-array fixtures
//! `array_base` and `array_qualifier` write into their programs.

/// The dimension of a fixed-size array, of a queue, of a dynamic array and
/// of an associative array (§7.4, §7.5, §7.8, §7.10).
pub const DIMENSIONS: [&str; 4] = ["[2]", "[$]", "[]", "[int]"];

/// `Via` is a typedef of `element` that declares `dimension`, which is
/// empty for a scalar.
pub fn typedef(element: &str, dimension: &str) -> String {
    format!("typedef {element} Via{dimension};")
}

/// `Via` is a second typedef, of a typedef of `element` that declares
/// `dimension`.
pub fn second_typedef(element: &str, dimension: &str) -> String {
    format!("typedef {element} Arr{dimension}; typedef Arr Via;")
}
