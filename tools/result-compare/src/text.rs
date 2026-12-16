//! Compares two simulation logs line by line under a normalisation list.
//! The list, with the reason for each entry, is in `docs/comparison.md`.

/// One entry of the normalisation list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Normalisation {
    /// A carriage return before a line feed is dropped.
    LineEndings,
    /// White space at the end of a line is dropped.
    TrailingWhitespace,
    /// Empty lines at the end of the log are dropped.
    TrailingBlankLines,
    /// The lines the simulators print themselves, rather than the design,
    /// are dropped: the names are in `docs/comparison.md`.
    SimulatorLines,
}

pub const ALL: [Normalisation; 4] = [
    Normalisation::LineEndings,
    Normalisation::TrailingWhitespace,
    Normalisation::TrailingBlankLines,
    Normalisation::SimulatorLines,
];

/// The lines Icarus Verilog 13.0 and Verilator 5.x print around a dump file
/// and a `$finish`, observed under the pinned versions.
const SIMULATOR_LINES: [&str; 6] = [
    "VCD info:",
    "$finish called at ",
    "SDF WARNING:",
    "- Verilator:",
    "- S i m u l a t i o n",
    ": Verilog $finish",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub normalisations: Vec<Normalisation>,
    /// Lines containing any of these texts are dropped.
    pub ignored: Vec<String>,
    /// Every `from` is replaced by its `to` in every line.
    pub replacements: Vec<(String, String)>,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            normalisations: ALL.to_vec(),
            ignored: Vec::new(),
            replacements: Vec::new(),
        }
    }
}

impl Options {
    fn enabled(&self, normalisation: Normalisation) -> bool {
        self.normalisations.contains(&normalisation)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Divergence {
    /// The first differing line, counted in the reference after
    /// normalisation.
    pub line: usize,
    pub reference: Option<String>,
    pub actual: Option<String>,
}

pub fn normalise(text: &str, options: &Options) -> Vec<String> {
    let text = match options.enabled(Normalisation::LineEndings) {
        true => text.replace("\r\n", "\n"),
        false => text.to_string(),
    };
    let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
    if text.ends_with('\n') {
        lines.pop();
    }
    lines.retain(|line| {
        !options.ignored.iter().any(|ignored| line.contains(ignored))
            && !(options.enabled(Normalisation::SimulatorLines)
                && SIMULATOR_LINES.iter().any(|pattern| line.contains(pattern)))
    });
    if !options.replacements.is_empty() {
        lines = lines
            .into_iter()
            .map(|line| {
                options.replacements.iter().fold(line, |line, (from, to)| {
                    line.replace(from.as_str(), to.as_str())
                })
            })
            .collect();
    }
    if options.enabled(Normalisation::TrailingWhitespace) {
        for line in &mut lines {
            *line = line.trim_end().to_string();
        }
    }
    if options.enabled(Normalisation::TrailingBlankLines) {
        while lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }
    }
    lines
}

pub fn compare(reference: &str, actual: &str, options: &Options) -> Result<usize, Divergence> {
    let reference = normalise(reference, options);
    let actual = normalise(actual, options);
    for index in 0..reference.len().max(actual.len()) {
        let left = reference.get(index);
        let right = actual.get(index);
        if left != right {
            return Err(Divergence {
                line: index + 1,
                reference: left.cloned(),
                actual: right.cloned(),
            });
        }
    }
    Ok(reference.len())
}
