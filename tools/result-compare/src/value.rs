//! Four-state values as a value change dump carries them (IEEE 1364-2005,
//! clause 18, and clause 4 for the four levels).

/// One bit of a four-state value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bit {
    Zero,
    One,
    X,
    Z,
}

impl Bit {
    pub fn parse(character: char) -> Option<Bit> {
        match character {
            '0' => Some(Bit::Zero),
            '1' => Some(Bit::One),
            'x' => Some(Bit::X),
            'z' => Some(Bit::Z),
            _ => None,
        }
    }

    pub fn as_char(self) -> char {
        match self {
            Bit::Zero => '0',
            Bit::One => '1',
            Bit::X => 'x',
            Bit::Z => 'z',
        }
    }
}

/// The value of a variable at one moment: a vector of bits, a real number
/// or a string (IEEE 1364-2005, clause 18.2.5).
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bits(Vec<Bit>),
    Real(f64),
    Text(String),
}

impl Value {
    pub fn display(&self) -> String {
        match self {
            Value::Bits(bits) => bits.iter().map(|bit| bit.as_char()).collect(),
            Value::Real(real) => real.to_string(),
            Value::Text(text) => text.clone(),
        }
    }
}
