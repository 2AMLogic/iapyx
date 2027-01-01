//! The data types of an elaborated design: what a net, a variable or a
//! port holds, and the properties that travel with a net.

use std::fmt;
use std::ops::RangeInclusive;

pub use iapyx_value::strength::{Drive, Strength};

/// One dimension of a packed or an unpacked array: its two bounds as
/// written (IEEE 1364-2005 clause 3; IEEE 1800 §6.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dim {
    pub left: i64,
    pub right: i64,
}

impl Dim {
    pub const fn new(left: i64, right: i64) -> Self {
        Dim { left, right }
    }

    /// How many indices the dimension has; never zero.
    pub fn size(&self) -> u128 {
        u128::from(self.left.abs_diff(self.right)) + 1
    }

    /// The bounds from the smaller to the larger.
    pub fn range(&self) -> RangeInclusive<i64> {
        self.left.min(self.right)..=self.left.max(self.right)
    }

    /// Whether the left bound is the smaller, `[0:7]`.
    pub fn is_ascending(&self) -> bool {
        self.left <= self.right
    }
}

impl fmt::Display for Dim {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}:{}]", self.left, self.right)
    }
}

/// What one element of a type is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Element {
    /// A four-state bit vector: `reg`, `logic` and every net type.
    Logic,
    /// A two-state bit vector, `bit` (IEEE 1800 §6.3.1).
    Bit,
    /// `integer`: 32 bits, four-state, signed.
    Integer,
    /// `time`: 64 bits, four-state, unsigned.
    Time,
    /// `byte`, `shortint`, `int` and `longint`: two-state atoms of 8, 16,
    /// 32 and 64 bits (IEEE 1800 §6.3.2).
    Byte,
    ShortInt,
    Int,
    LongInt,
    /// `real`, `shortreal` and `realtime`.
    Real,
    ShortReal,
    RealTime,
    /// `string`.
    String,
    /// An event, what an `event` declaration names; it holds no value.
    Event,
    /// A type elaboration could not read; it was reported.
    Error,
}

impl Element {
    /// The bits one element takes in a packed value, `None` for a real, a
    /// string or an unread type.
    pub fn bits(self) -> Option<u32> {
        Some(match self {
            Element::Logic | Element::Bit => 1,
            Element::Integer | Element::Int => 32,
            Element::Time | Element::LongInt => 64,
            Element::Byte => 8,
            Element::ShortInt => 16,
            Element::Real
            | Element::ShortReal
            | Element::RealTime
            | Element::String
            | Element::Event
            | Element::Error => return None,
        })
    }

    /// Whether an element can hold `x` or `z`.
    pub fn is_four_state(self) -> bool {
        matches!(self, Element::Logic | Element::Integer | Element::Time)
    }

    /// Whether an element is a floating-point number.
    pub fn is_real(self) -> bool {
        matches!(self, Element::Real | Element::ShortReal | Element::RealTime)
    }

    /// Whether the element is signed unless a declaration says otherwise.
    pub fn is_signed_by_default(self) -> bool {
        matches!(
            self,
            Element::Integer | Element::Byte | Element::ShortInt | Element::Int | Element::LongInt
        )
    }

    /// The keyword the language uses for the element.
    pub fn name(self) -> &'static str {
        match self {
            Element::Logic => "logic",
            Element::Bit => "bit",
            Element::Integer => "integer",
            Element::Time => "time",
            Element::Byte => "byte",
            Element::ShortInt => "shortint",
            Element::Int => "int",
            Element::LongInt => "longint",
            Element::Real => "real",
            Element::ShortReal => "shortreal",
            Element::RealTime => "realtime",
            Element::String => "string",
            Element::Event => "event",
            Element::Error => "<unread type>",
        }
    }
}

/// The type of a net, a variable or a port: an element, its packed
/// dimensions, leftmost first, and its unpacked dimensions, leftmost
/// first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Type {
    pub element: Element,
    pub packed: Vec<Dim>,
    pub unpacked: Vec<Dim>,
    pub signed: bool,
}

impl Type {
    pub const ERROR: Type = Type {
        element: Element::Error,
        packed: Vec::new(),
        unpacked: Vec::new(),
        signed: false,
    };

    /// A scalar of the element, with the signedness the element's keyword
    /// gives it.
    pub const fn of(element: Element) -> Type {
        Type {
            element,
            packed: Vec::new(),
            unpacked: Vec::new(),
            signed: matches!(
                element,
                Element::Integer
                    | Element::Byte
                    | Element::ShortInt
                    | Element::Int
                    | Element::LongInt
            ),
        }
    }

    /// A four-state vector, `reg` or `logic`, with its packed dimensions.
    pub fn logic(packed: Vec<Dim>, signed: bool) -> Type {
        Type {
            element: Element::Logic,
            packed,
            unpacked: Vec::new(),
            signed,
        }
    }

    /// Whether the type's value is a bit vector.
    pub fn is_vector(&self) -> bool {
        self.element.bits().is_some()
    }

    /// Whether the type was not read.
    pub fn is_error(&self) -> bool {
        self.element == Element::Error
    }

    /// Type equivalence for the elaborated types (IEEE 1800 §6.22.2).
    /// Packed integral types compare by width, state space and signedness.
    /// Fixed unpacked dimensions compare by size in each dimension.
    pub fn equivalent(&self, other: &Self) -> bool {
        if self.is_error() || other.is_error() {
            return false;
        }
        if self == other {
            return true;
        }
        if !self
            .unpacked
            .iter()
            .map(Dim::size)
            .eq(other.unpacked.iter().map(Dim::size))
        {
            return false;
        }
        if self.is_vector() && other.is_vector() {
            return self.signed == other.signed
                && self.element.is_four_state() == other.element.is_four_state()
                && self
                    .width()
                    .is_some_and(|width| Some(width) == other.width());
        }
        self.element == other.element
            || matches!(
                (self.element, other.element),
                (Element::Real, Element::RealTime) | (Element::RealTime, Element::Real)
            )
    }

    /// The bits of one element of the unpacked array: the element's bits
    /// times every packed dimension.
    pub fn width(&self) -> Option<u64> {
        let bits = self.element.bits()? as u64;
        self.packed.iter().try_fold(bits, |width, dim| {
            width.checked_mul(u64::try_from(dim.size()).ok()?)
        })
    }

    /// The range a select of a value of the type reads (IEEE 1800 §11.5.1):
    /// the leftmost packed dimension, or the bits of an integer atom type,
    /// which is selected from as if `[n-1:0]` were declared (§7.4.1). `None`
    /// for a scalar, and for a type that holds no bits.
    pub fn select_range(&self) -> Option<Dim> {
        if let Some(range) = self.packed.first() {
            return Some(*range);
        }
        match self.element {
            Element::Logic | Element::Bit => None,
            atom => Some(Dim::new(i64::from(atom.bits()?) - 1, 0)),
        }
    }

    /// How many elements the unpacked dimensions hold, `None` when an
    /// array is not of a fixed size.
    pub fn elements(&self) -> Option<u64> {
        self.unpacked.iter().try_fold(1u64, |count, dim| {
            count.checked_mul(u64::try_from(dim.size()).ok()?)
        })
    }

    /// The type as a diagnostic prints it.
    pub fn name(&self) -> String {
        let mut text = String::new();
        if self.signed && !self.element.is_signed_by_default() {
            text.push_str("signed ");
        }
        text.push_str(self.element.name());
        for dim in &self.packed {
            text.push(' ');
            text.push_str(&dim.to_string());
        }
        for dim in &self.unpacked {
            text.push(' ');
            text.push_str(&dim.to_string());
        }
        text
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name())
    }
}

/// The direction of a port (IEEE 1364-2005 §12.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    Input,
    Output,
    Inout,
    Ref,
}

impl Direction {
    pub fn name(self) -> &'static str {
        match self {
            Direction::Input => "input",
            Direction::Output => "output",
            Direction::Inout => "inout",
            Direction::Ref => "ref",
        }
    }

    /// Whether the port drives a value onto its actual. A ref port
    /// accesses the actual variable directly.
    pub fn is_driven(self) -> bool {
        matches!(self, Direction::Output | Direction::Inout)
    }
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The type of a net (IEEE 1364-2005 clause 3, clause 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NetType {
    Wire,
    Tri,
    Tri0,
    Tri1,
    Wand,
    Wor,
    Triand,
    Trior,
    Supply0,
    Supply1,
    Trireg,
    Uwire,
    /// The `interconnect` of IEEE 1800.
    Interconnect,
}

impl NetType {
    /// A net type keyword.
    pub(crate) fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "wire" => NetType::Wire,
            "tri" => NetType::Tri,
            "tri0" => NetType::Tri0,
            "tri1" => NetType::Tri1,
            "wand" => NetType::Wand,
            "wor" => NetType::Wor,
            "triand" => NetType::Triand,
            "trior" => NetType::Trior,
            "supply0" => NetType::Supply0,
            "supply1" => NetType::Supply1,
            "trireg" => NetType::Trireg,
            "uwire" => NetType::Uwire,
            "interconnect" => NetType::Interconnect,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            NetType::Wire => "wire",
            NetType::Tri => "tri",
            NetType::Tri0 => "tri0",
            NetType::Tri1 => "tri1",
            NetType::Wand => "wand",
            NetType::Wor => "wor",
            NetType::Triand => "triand",
            NetType::Trior => "trior",
            NetType::Supply0 => "supply0",
            NetType::Supply1 => "supply1",
            NetType::Trireg => "trireg",
            NetType::Uwire => "uwire",
            NetType::Interconnect => "interconnect",
        }
    }

    /// Whether the net keeps a charge, as a `trireg` does.
    pub fn has_charge(self) -> bool {
        matches!(self, NetType::Trireg)
    }

    /// Whether the net type resolves to a fixed value whatever drives it.
    pub fn is_supply(self) -> bool {
        matches!(self, NetType::Supply0 | NetType::Supply1)
    }
}

impl fmt::Display for NetType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The charge strength of a `trireg`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Charge {
    Small,
    Medium,
    Large,
}

/// A unit of time as a time scale or a time literal writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TimeUnit {
    S,
    Ms,
    Us,
    Ns,
    Ps,
    Fs,
}

impl TimeUnit {
    pub fn name(self) -> &'static str {
        match self {
            TimeUnit::S => "s",
            TimeUnit::Ms => "ms",
            TimeUnit::Us => "us",
            TimeUnit::Ns => "ns",
            TimeUnit::Ps => "ps",
            TimeUnit::Fs => "fs",
        }
    }

    /// The unit a time literal, a `timescale` directive or a `timeunit`
    /// declaration writes: `s`, `ms`, `us`, `ns`, `ps` or `fs`, in lower
    /// case only.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "s" => TimeUnit::S,
            "ms" => TimeUnit::Ms,
            "us" => TimeUnit::Us,
            "ns" => TimeUnit::Ns,
            "ps" => TimeUnit::Ps,
            "fs" => TimeUnit::Fs,
            _ => return None,
        })
    }

    /// The unit's power of ten: `-9` for `ns`.
    pub fn exponent(self) -> i32 {
        match self {
            TimeUnit::S => 0,
            TimeUnit::Ms => -3,
            TimeUnit::Us => -6,
            TimeUnit::Ns => -9,
            TimeUnit::Ps => -12,
            TimeUnit::Fs => -15,
        }
    }
}

/// A time scale's unit or precision: a magnitude of 1, 10 or 100, and a
/// unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Scale {
    pub magnitude: u8,
    pub unit: TimeUnit,
}

impl Scale {
    /// The power of ten of a second this is: `-8` for 10ns.
    pub(crate) fn exponent(self) -> i32 {
        // The magnitude is 1, 10 or 100, so its logarithm is 0, 1 or 2.
        self.unit.exponent() + self.magnitude.ilog10() as i32
    }

    /// Reads `1ns`, `10 us` or `100ps`.
    pub fn parse(text: &str) -> Option<Scale> {
        let text = text.trim();
        let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
        let magnitude = match digits.as_str() {
            "1" => 1,
            "10" => 10,
            "100" => 100,
            _ => return None,
        };
        let unit = TimeUnit::parse(text[digits.len()..].trim())?;
        Some(Scale { magnitude, unit })
    }

    /// The number of femtoseconds, at most 10^15, that the scale stands
    /// for.
    pub fn femtoseconds(self) -> u64 {
        10u64.pow((self.unit.exponent() + 15) as u32) * self.magnitude as u64
    }
}

/// The time unit and precision a module's delays are read in (IEEE
/// 1364-2005 clause 19; IEEE 1800 §3.14.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TimeScale {
    pub unit: Scale,
    pub precision: Scale,
}

impl fmt::Display for TimeScale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}{}/{}{}",
            self.unit.magnitude,
            self.unit.unit.name(),
            self.precision.magnitude,
            self.precision.unit.name()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dimension_counts_both_ways_round() {
        assert_eq!(Dim::new(7, 0).size(), 8);
        assert_eq!(Dim::new(0, 7).size(), 8);
        assert_eq!(Dim::new(3, 3).size(), 1);
        assert_eq!(Dim::new(-1, -8).size(), 8);
        assert_eq!(Dim::new(0, 3).range(), 0..=3);
        assert_eq!(Dim::new(3, 0).range(), 0..=3);
        assert!(Dim::new(0, 7).is_ascending());
        assert!(!Dim::new(7, 0).is_ascending());
        assert_eq!(Dim::new(7, 0).to_string(), "[7:0]");
    }

    #[test]
    fn a_width_is_the_element_times_its_packed_dimensions() {
        assert_eq!(Type::of(Element::Integer).width(), Some(32));
        assert_eq!(Type::of(Element::Time).width(), Some(64));
        assert_eq!(Type::of(Element::Real).width(), None);
        assert_eq!(
            Type::logic(vec![Dim::new(3, 0), Dim::new(7, 0)], false).width(),
            Some(32)
        );
        assert_eq!(Type::logic(vec![], false).width(), Some(1));
        assert_eq!(Type::ERROR.width(), None);
        assert_eq!(Type::of(Element::Int).name(), "int");
        assert_eq!(
            Type::logic(vec![Dim::new(7, 0)], true).to_string(),
            "signed logic [7:0]"
        );
        assert_eq!(
            Type {
                unpacked: vec![Dim::new(0, 3)],
                ..Type::of(Element::Real)
            }
            .to_string(),
            "real [0:3]"
        );
        let array = Type {
            unpacked: vec![Dim::new(0, 3), Dim::new(0, 7)],
            ..Type::logic(vec![Dim::new(7, 0)], false)
        };
        assert_eq!(array.width(), Some(8));
        assert_eq!(array.elements(), Some(32));
    }

    #[test]
    fn a_select_reads_the_leftmost_packed_dimension_or_the_bits_of_an_atom() {
        let range = |ty: Type| ty.select_range();
        assert_eq!(
            range(Type::logic(vec![Dim::new(0, 3), Dim::new(7, 0)], false)),
            Some(Dim::new(0, 3))
        );
        // A range of one index is still one, where a scalar has none.
        assert_eq!(
            range(Type::logic(vec![Dim::new(0, 0)], false)),
            Some(Dim::new(0, 0))
        );
        assert_eq!(range(Type::logic(vec![], false)), None);
        assert_eq!(range(Type::of(Element::Bit)), None);
        assert_eq!(range(Type::of(Element::Byte)), Some(Dim::new(7, 0)));
        assert_eq!(range(Type::of(Element::Integer)), Some(Dim::new(31, 0)));
        assert_eq!(range(Type::of(Element::Time)), Some(Dim::new(63, 0)));
        for element in [Element::Real, Element::String, Element::Event] {
            assert_eq!(range(Type::of(element)), None);
        }
        assert_eq!(range(Type::ERROR), None);
    }

    #[test]
    fn an_atom_type_is_signed_unless_declared_unsigned() {
        assert!(Type::of(Element::Integer).signed);
        assert!(Type::of(Element::Byte).signed);
        assert!(!Type::of(Element::Time).signed);
        assert!(!Type::of(Element::Logic).signed);
        assert!(Type::of(Element::Logic).element.is_four_state());
        assert!(!Type::of(Element::Bit).element.is_four_state());
        assert!(Type::of(Element::RealTime).element.is_real());
    }

    #[test]
    fn a_scale_is_one_ten_or_a_hundred_of_a_unit() {
        let scale = Scale::parse("10 ps").unwrap();
        assert_eq!((scale.magnitude, scale.unit), (10, TimeUnit::Ps));
        assert_eq!(scale.femtoseconds(), 10_000);
        let second = Scale::parse("1s").unwrap().femtoseconds();
        assert_eq!(second, 1_000_000_000_000_000);
        assert_eq!(Scale::parse("100fs").unwrap().femtoseconds(), 100);
        assert_eq!(Scale::parse("2ns"), None);
        assert_eq!(Scale::parse("1nsx"), None);
        assert_eq!(Scale::parse("ns"), None);
        assert_eq!(Scale::parse("1NS"), None);
    }

    #[test]
    fn a_time_unit_reads_in_lower_case_only() {
        let units = [
            ("s", TimeUnit::S),
            ("ms", TimeUnit::Ms),
            ("us", TimeUnit::Us),
            ("ns", TimeUnit::Ns),
            ("ps", TimeUnit::Ps),
            ("fs", TimeUnit::Fs),
        ];
        for (name, unit) in units {
            assert_eq!(TimeUnit::parse(name), Some(unit));
            assert_eq!(unit.name(), name);
            assert_eq!(TimeUnit::parse(&name.to_ascii_uppercase()), None);
        }
        for unknown in ["", "n", "sec", "ys", "nS", "ns "] {
            assert_eq!(TimeUnit::parse(unknown), None);
        }
    }
}
