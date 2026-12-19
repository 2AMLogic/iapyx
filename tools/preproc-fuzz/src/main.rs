//! The fuzz target of `iapyx-preproc`: builds programs out of directive
//! fragments and random bytes, preprocesses each, and checks what must hold
//! for every input: no panic, a source map that covers the output and names
//! only files and expansions that exist, and no more output than the limit.
//!
//! Run for a bounded time with `--seconds`; a failure prints the input as a
//! Rust byte string and writes it next to the working directory, and
//! `--replay FILE` runs one input again.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use iapyx_preproc::{preprocess_with, Loader, Options};

/// The fragments a generated program is spliced from.
const FRAGMENTS: &[&str] = &[
    "`define A 1\n",
    "`define B(x) [x]\n",
    "`define C(x = `A) `\"x:`A`\" \\\n  `B(x)\n",
    "`define D(a,b) a``b\n",
    "`undef A\n",
    "`undefineall\n",
    "`ifdef A\n",
    "`ifndef B\n",
    "`elsif `A + 1 > 1 && \"a\" == \"a\"\n",
    "`else\n",
    "`endif\n",
    "`include \"inc.vh\"\n",
    "`include `\"inc.vh`\"\n",
    "`include <none.vh>\n",
    "`line 7 \"x.v\" 0\n",
    "`timescale 10 ns / 1 ps\n",
    "`default_nettype none\n",
    "`pragma p a = 1, (b, \"c\")\n",
    "`begin_keywords \"1364-2005\"\n",
    "`resetall\n",
    "`unconnected_drive pull1\n",
    "module m;\n",
    "endmodule\n",
    "wire w = `A;\n",
    "`B(`C(`D(`A, 2)))\n",
    "$display(`\"s `A t`\", `__LINE__, `__FILE__);\n",
    "/* `ifdef A `endif */\n",
    "// `else\n",
    "\"a`A\\\"b\"\n",
    "`NOPE\n",
    "`\n",
    "``\n",
    "`\"\n",
    "`\\`\"\n",
    "\\\n",
    "é   \n",
    "a``b `A``_x\n",
    "`define\n",
    "`D(1,2,3)\n",
    "`B\n",
    "(",
    ")",
    ",",
    "\"",
    "\\",
    "/",
    "\0\u{7f}",
];

/// A small deterministic generator, so a seed replays a run exactly.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn generate(rng: &mut Rng) -> String {
    let count = 1 + rng.below(14);
    let mut text = String::new();
    for _ in 0..count {
        match rng.below(8) {
            0..=5 => text.push_str(FRAGMENTS[rng.below(FRAGMENTS.len())]),
            6 => text.push(char::from_u32(rng.below(0x80) as u32).unwrap_or('x')),
            _ => text.push_str(&FRAGMENTS[rng.below(FRAGMENTS.len())].repeat(1 + rng.below(3))),
        }
    }
    let bytes = text.into_bytes();
    let mut mutated = bytes;
    for _ in 0..rng.below(4) {
        if mutated.is_empty() {
            break;
        }
        let at = rng.below(mutated.len());
        mutated[at] = (rng.next() & 0xff) as u8;
    }
    String::from_utf8_lossy(&mutated).into_owned()
}

#[derive(Default)]
struct Sources(Vec<(PathBuf, Vec<u8>)>);

impl Loader for Sources {
    fn load(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.0
            .iter()
            .find(|(name, _)| name == path)
            .map(|(_, text)| text.clone())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path.display().to_string()))
    }

    fn exists(&self, path: &Path) -> bool {
        self.0.iter().any(|(name, _)| name == path)
    }
}

/// What must hold for every input.
fn check(text: &str) -> Result<(), String> {
    let limit = 64 * 1024;
    let sources = Sources(vec![
        (
            PathBuf::from("inc.vh"),
            b"`define FROM_INC `A\nwire i;\n".to_vec(),
        ),
        (PathBuf::from("none.vh"), b"`include \"inc.vh\"\n".to_vec()),
        (PathBuf::from("top.v"), text.as_bytes().to_vec()),
    ]);
    let options = Options {
        include_paths: vec![PathBuf::from(".")],
        max_output: limit,
        ..Options::default()
    };
    let result = preprocess_with(&sources, &[PathBuf::from("top.v")], &options);
    result.map.check()?;
    if result.text.len() > limit + 1 {
        return Err(format!(
            "{} bytes of output past the limit of {limit}",
            result.text.len()
        ));
    }
    if let Some(last) = result.map.origin(result.text.len().saturating_sub(1)) {
        let file = result.map.file(last.span.file);
        if last.span.end as usize > file.text().len() {
            return Err("an origin ends past its file".into());
        }
    }
    for diagnostic in &result.diagnostics {
        for position in std::iter::once(&diagnostic.primary)
            .chain(diagnostic.notes.iter().map(|note| &note.position))
        {
            let Some(span) = position.span else {
                return Err(format!("a diagnostic names no line: {position}"));
            };
            let file = result.map.file(span.file);
            let physical = file.line_of(span.start as usize);
            if physical == 0 || physical as usize > file.text().lines().count() + 1 {
                return Err(format!("a diagnostic names {} outside its file", position));
            }
        }
    }
    Ok(())
}

fn literal(text: &str) -> String {
    format!("{text:?}")
}

fn main() {
    let mut seconds: u64 = 60;
    let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut replay: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--seconds" => {
                seconds = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .expect("--seconds N")
            }
            "--seed" => seed = args.next().and_then(|v| v.parse().ok()).expect("--seed N"),
            "--replay" => replay = Some(PathBuf::from(args.next().expect("--replay FILE"))),
            other => {
                eprintln!(
                    "preproc-fuzz: unknown argument {other}; --seconds N, --seed N, --replay FILE"
                );
                std::process::exit(2);
            }
        }
    }
    if let Some(path) = replay {
        let text = std::fs::read_to_string(&path).expect("the input to replay");
        match check(&text) {
            Ok(()) => println!("preproc-fuzz: {}: holds", path.display()),
            Err(problem) => {
                println!("preproc-fuzz: {}: {problem}", path.display());
                std::process::exit(1);
            }
        }
        return;
    }
    let started = Instant::now();
    let mut rng = Rng(seed | 1);
    let mut runs = 0u64;
    while started.elapsed() < Duration::from_secs(seconds) {
        let text = generate(&mut rng);
        runs += 1;
        let outcome = std::panic::catch_unwind(|| check(&text));
        let problem = match outcome {
            Err(_) => Some("panic".to_owned()),
            Ok(Err(problem)) => Some(problem),
            Ok(Ok(())) => None,
        };
        if let Some(problem) = problem {
            let path = PathBuf::from(format!("preproc-fuzz-crash-{seed:x}-{runs}.v"));
            std::fs::write(&path, &text).ok();
            println!(
                "preproc-fuzz: {problem} after {runs} inputs (seed {seed:x}); input written to {}:\n{}",
                path.display(),
                literal(&text)
            );
            std::process::exit(1);
        }
    }
    println!("preproc-fuzz: {runs} inputs in {seconds} s (seed {seed:x}), no panic");
}
