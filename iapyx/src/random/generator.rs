//! The generator behind `$urandom`, `$urandom_range`, `srandom`,
//! `get_randstate` and `set_randstate` (IEEE 1800-2017 §18.13), and the
//! seeding of one generator from another (§18.14).
//!
//! The standard leaves the algorithm, the default seed and the form of a
//! saved state to the implementation. iapyx uses SplitMix64 (G. L. Steele
//! Jr., D. Lea and C. H. Flood, "Fast splittable pseudorandom number
//! generators", OOPSLA 2014), written here from its published definition:
//! a 64-bit counter and a bijective mix of it. See `docs/random-functions.md`.

use std::fmt;

/// The odd increment of the counter, 2⁶⁴ divided by the golden ratio.
const INCREMENT: u64 = 0x9e37_79b9_7f4a_7c15;

/// Characters of a saved state: the counter in hexadecimal.
const STATE_DIGITS: usize = 16;

/// The random number generator of one process, object or initialization
/// context.
///
/// Each module, interface and program instance and each package has an
/// initialization generator, `Generator::new(root_seed)`. [`Self::spawn`]
/// seeds the generator of a static process or a static object from it, and
/// that of a dynamic process or an object from the creating process.
///
/// ```
/// use iapyx::random::Generator;
///
/// let mut initialization = Generator::new(1);
/// let mut process = initialization.spawn();
/// let mut object = process.spawn();
/// let state = object.get_randstate();
/// let draw = object.urandom(None);
/// object.set_randstate(&state).unwrap();
/// assert_eq!(object.urandom(None), draw);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Generator {
    counter: u64,
}

/// A string that [`Generator::get_randstate`] cannot have returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidState;

impl fmt::Display for InvalidState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a random state is {STATE_DIGITS} hexadecimal digits")
    }
}

impl std::error::Error for InvalidState {}

impl Generator {
    /// A generator at the start of the stream of `seed`.
    pub fn new(seed: u32) -> Self {
        Self {
            counter: u64::from(seed),
        }
    }

    /// `srandom(seed)`: restart at the start of the stream of `seed`
    /// (§18.13.3). The argument is the 32 bits of the HDL `int`.
    pub fn srandom(&mut self, seed: u32) {
        *self = Self::new(seed);
    }

    /// The generator of a child process or a new object, seeded with the
    /// next draw of this one (§18.14). Advances this stream by one draw.
    pub fn spawn(&mut self) -> Self {
        Self::new(self.next())
    }

    /// `$urandom` and `$urandom(seed)` (§18.13.1). A seed restarts this
    /// generator, as [`Self::srandom`] does, before the draw.
    pub fn urandom(&mut self, seed: Option<u32>) -> u32 {
        if let Some(seed) = seed {
            self.srandom(seed);
        }
        self.next()
    }

    /// `$urandom_range(max, min)` (§18.13.2): uniform over both bounds and
    /// all between them. An absent `min` is zero, and reversed bounds are
    /// swapped.
    ///
    /// Takes one draw, and another for each draw rejected: see the note on
    /// bias in `docs/random-functions.md`.
    pub fn urandom_range(&mut self, max: u32, min: Option<u32>) -> u32 {
        let min = min.unwrap_or(0);
        let (low, high) = (min.min(max), min.max(max));
        // From 1 to 2^32 values.
        let span = u64::from(high - low) + 1;
        // The largest multiple of `span` that 32 bits of draw can reach.
        // Below it, every remainder has the same number of preimages.
        let limit = (1 << 32) / span * span;
        loop {
            let draw = u64::from(self.next());
            if draw < limit {
                // The remainder is at most `high - low`.
                return low + (draw % span) as u32;
            }
        }
    }

    /// `get_randstate()` (§18.13.4): the state as a string.
    pub fn get_randstate(&self) -> String {
        format!("{:0STATE_DIGITS$x}", self.counter)
    }

    /// `set_randstate(state)` (§18.13.5): resume from a saved state. A
    /// string of another form is refused and the state is kept.
    pub fn set_randstate(&mut self, state: &str) -> Result<(), InvalidState> {
        // `from_str_radix` alone would also take a sign and a short string.
        if state.len() != STATE_DIGITS || !state.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(InvalidState);
        }
        self.counter = u64::from_str_radix(state, 16).map_err(|_| InvalidState)?;
        Ok(())
    }

    // The top half of the next SplitMix64 output.
    fn next(&mut self) -> u32 {
        self.counter = self.counter.wrapping_add(INCREMENT);
        let mut mix = self.counter;
        mix = (mix ^ (mix >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mix = (mix ^ (mix >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mix ^= mix >> 31;
        (mix >> 32) as u32
    }
}
