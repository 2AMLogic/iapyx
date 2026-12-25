//! The preprocessor: directives resolved, macros expanded, files included,
//! conditionals decided, and every byte of the result mapped back to where
//! it came from.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::diagnostic::{Diagnostic, Diagnostics, Severity};
use crate::directive;
use crate::expr;
use crate::macros::{tokenize, ItemKind, Macro, Param, Traced};
use crate::scan::{self, Cursor};
use crate::source::{Expansion, ExpansionId, FileId, Origin, SourceMap, Sources, Span};

const MAX_DEPTH: usize = 256;
const OPENERS: &[&str] = &[
    "module",
    "macromodule",
    "interface",
    "program",
    "package",
    "config",
    "primitive",
    "checker",
];
const CLOSERS: &[&str] = &[
    "endmodule",
    "endinterface",
    "endprogram",
    "endpackage",
    "endconfig",
    "endprimitive",
    "endchecker",
];
const CONDITIONALS: &[&str] = &["ifdef", "ifndef", "elsif", "else", "endif"];
const OPERATORS: &[&str] = &[
    "<<<", ">>>", "&&", "||", "==", "!=", "<=", ">=", "<<", ">>", "~&", "~|", "~^", "^~", "!", "~",
    "+", "-", "*", "/", "%", "&", "|", "^", "<", ">",
];

/// Reads a file the sources name.
pub trait Loader {
    /// Reads a root file named by the caller.
    fn load(&self, path: &Path) -> io::Result<Vec<u8>>;

    /// Reads a file selected by an include directive. Filesystem loaders can
    /// restrict which inputs a source file may open. Root and include reads
    /// are cached separately.
    fn load_include(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.load(path)
    }

    /// Whether include lookup finds this path. By default only regular files
    /// are found. A read error on a found path is reported at the directive.
    fn exists(&self, path: &Path) -> bool {
        path.is_file()
    }
}

/// Reads files from the file system.
#[derive(Debug, Default)]
pub struct FsLoader;

impl Loader for FsLoader {
    fn load(&self, path: &Path) -> io::Result<Vec<u8>> {
        fs::read(path)
    }

    fn exists(&self, path: &Path) -> bool {
        // Search passes over directories. Special files are found so the
        // checked reader can accept the null device or report a read error.
        fs::metadata(path).is_ok_and(|found| !found.is_dir())
    }

    fn load_include(&self, path: &Path) -> io::Result<Vec<u8>> {
        check_include_type(&fs::metadata(path)?)?;
        let mut options = fs::File::options();
        options.read(true);
        #[cfg(unix)]
        {
            use rustix::fs::OFlags;
            use std::os::unix::fs::OpenOptionsExt;
            // A FIFO substituted after lookup must not block the open.
            options.custom_flags((OFlags::NONBLOCK | OFlags::NOCTTY).bits() as i32);
        }
        let mut file = options.open(path)?;
        let metadata = file.metadata()?;
        // Validate the opened file as the path could have changed.
        check_include_type(&metadata)?;
        let mut bytes = Vec::new();
        if metadata.is_file() {
            file.read_to_end(&mut bytes)?;
        }
        Ok(bytes)
    }
}

fn check_include_type(metadata: &fs::Metadata) -> io::Result<()> {
    if metadata.is_file() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{FileTypeExt, MetadataExt};
        if metadata.file_type().is_char_device()
            && fs::metadata("/dev/null").is_ok_and(|null| {
                null.file_type().is_char_device() && null.rdev() == metadata.rdev()
            })
        {
            return Ok(());
        }
    }
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "include requires a regular file or the null device",
    ))
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Directories `include searches after the directory of the including
    /// file, in order.
    pub include_paths: Vec<PathBuf>,
    /// Text macros defined before any file is read, as `-D` gives them.
    pub defines: Vec<(String, String)>,
    /// The most text a run may produce, as a guard against a macro that
    /// expands without bound.
    pub max_output: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            include_paths: Vec::new(),
            defines: Vec::new(),
            max_output: 1 << 30,
        }
    }
}

/// The result of preprocessing a set of files.
#[derive(Debug)]
pub struct Preprocessed {
    /// The text for the parser: directives resolved, every position mapped.
    pub text: String,
    pub map: SourceMap,
    pub diagnostics: Vec<Diagnostic>,
    /// The text macros defined when the last file ended, by name.
    pub macros: Vec<String>,
}

impl Preprocessed {
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(Diagnostic::is_error)
    }
}

/// Preprocesses files read from the file system, in order, as one
/// compilation unit: a macro defined in one is known to the next.
pub fn preprocess(files: &[PathBuf], options: &Options) -> Preprocessed {
    preprocess_with(&FsLoader, files, options)
}

/// Preprocesses files through a loader.
pub fn preprocess_with(loader: &dyn Loader, files: &[PathBuf], options: &Options) -> Preprocessed {
    let mut engine = Engine::new(loader, options);
    for (name, value) in &options.defines {
        engine.predefine(name, value);
    }
    for file in files {
        engine.root(file);
    }
    let len = engine.out.len();
    let mut macros = engine.macros.keys().cloned().collect::<Vec<_>>();
    macros.sort();
    Preprocessed {
        text: engine.out,
        map: SourceMap::finish(engine.sources, engine.segments, len),
        diagnostics: engine.diags.into_vec(),
        macros,
    }
}

struct Level {
    text: Arc<str>,
    pos: usize,
    /// The file the text was loaded from, for a file.
    file: Option<FileId>,
    /// The expansion the text belongs to: its own for a macro expansion,
    /// the enclosing one for text being expanded inside it.
    expansion: Option<ExpansionId>,
    /// Whether the text is the body of that expansion, against the
    /// arguments of its use or an expression being expanded inside it.
    own: bool,
    /// The origins of the text, for anything that is not a file.
    traced: Option<Traced>,
    /// The output length when the level was entered, to see whether it
    /// produced anything.
    mark: usize,
    /// The whole macro use that produced the level.
    site: Origin,
}

#[derive(Clone, Copy)]
struct Cond {
    /// Whether the text around the `ifdef was being kept.
    parent_active: bool,
    active: bool,
    /// Whether a branch of this group has been taken.
    taken: bool,
    in_else: bool,
    tick: Origin,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ReadKind {
    Root,
    Include,
}

struct Engine<'a> {
    sources: Sources,
    macros: HashMap<String, Macro>,
    loader: &'a dyn Loader,
    options: &'a Options,
    loaded: HashMap<(PathBuf, ReadKind), FileId>,
    out: String,
    segments: Vec<(usize, Origin)>,
    stack: Vec<Level>,
    conds: Vec<Cond>,
    /// A space to put before the next thing written, where a directive or an
    /// empty expansion was removed.
    pending: Option<Origin>,
    /// How many macro strings `" are open.
    string_depth: u32,
    string_open: Origin,
    /// Whether text being captured keeps its line breaks (false) or folds
    /// them into spaces, as an argument's text does.
    squash: bool,
    /// How many design elements are open around the text being read.
    design_depth: u32,
    last_word: String,
    /// Whether the text being read continues an escaped identifier (IEEE
    /// 1800-2023 §5.6.1), which runs to the next white space: no keyword is
    /// read inside one, and no comment or string literal starts in one. White
    /// space written to the output ends it.
    escaped: bool,
    diags: Diagnostics,
    halted: bool,
}

impl<'a> Engine<'a> {
    fn new(loader: &'a dyn Loader, options: &'a Options) -> Self {
        Engine {
            sources: Sources::default(),
            macros: HashMap::new(),
            loader,
            options,
            loaded: HashMap::new(),
            out: String::new(),
            segments: Vec::new(),
            stack: Vec::new(),
            conds: Vec::new(),
            pending: None,
            string_depth: 0,
            string_open: Origin {
                span: Span::new(0, 0, 0),
                expansion: None,
            },
            squash: false,
            design_depth: 0,
            last_word: String::new(),
            escaped: false,
            diags: Diagnostics::new(),
            halted: false,
        }
    }

    fn predefine(&mut self, name: &str, value: &str) {
        let text = format!("{name} {value}\n");
        let file = self
            .sources
            .add_file(PathBuf::from("<command line>"), text.clone());
        let origin = Origin {
            span: Span::new(file, 0, 0),
            expansion: None,
        };
        if scan::identifier_len(name) != name.len() || name.is_empty() {
            self.error(origin, format!("`{name}` is not a macro name"));
            return;
        }
        if directive::is_directive(name) {
            self.error(
                origin,
                format!("`{name}` is a compiler directive and cannot be a macro name"),
            );
            return;
        }
        let offset = name.len() + 1;
        let body = tokenize(
            value,
            &|at| Origin {
                span: Span::new(file, offset + at, offset + at),
                expansion: None,
            },
            &|_| None,
        );
        self.macros.insert(
            name.to_owned(),
            Macro {
                name_span: Span::new(file, 0, name.len()),
                params: None,
                body,
            },
        );
    }

    fn root(&mut self, path: &Path) {
        let file = match self.load(path, ReadKind::Root) {
            Ok(file) => file,
            Err(message) => {
                self.diags
                    .push(Diagnostic::at_path(Severity::Error, path, message));
                return;
            }
        };
        self.stack.push(Level {
            text: self.sources.file(file).text().clone(),
            pos: 0,
            file: Some(file),
            expansion: None,
            own: false,
            traced: None,
            mark: self.out.len(),
            site: Origin {
                span: Span::new(file, 0, 0),
                expansion: None,
            },
        });
        while !self.stack.is_empty() && !self.halted {
            self.step();
        }
        self.stack.clear();
        if self.string_depth > 0 {
            self.error(
                self.string_open,
                "a macro string that starts with `\" is never closed",
            );
            self.string_depth = 0;
        }
        for cond in std::mem::take(&mut self.conds) {
            self.warning(cond.tick, "this `ifdef` or `ifndef` has no `endif`");
        }
        self.pending = None;
        self.design_depth = 0;
        self.escaped = false;
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            if let Some((_, origin)) = self.segments.last().copied() {
                self.push_raw("\n", origin);
            }
        }
    }

    /// Reads a file and adds it to the sources. A file that cannot be read
    /// is not added: the error names it and says why, for the caller to
    /// report where it asked for the file.
    fn load(&mut self, path: &Path, kind: ReadKind) -> Result<FileId, String> {
        let key = (path.to_path_buf(), kind);
        if let Some(&file) = self.loaded.get(&key) {
            return Ok(file);
        }
        let bytes = match kind {
            ReadKind::Root => self.loader.load(path),
            ReadKind::Include => self.loader.load_include(path),
        }
        .map_err(|error| format!("cannot read {}: {}", path.display(), error))?;
        let text = String::from_utf8(bytes)
            .map_err(|_| format!("{} is not UTF-8 text", path.display()))?;
        let file = self.sources.add_file(path.to_path_buf(), text);
        self.loaded.insert(key, file);
        Ok(file)
    }

    fn skipping(&self) -> bool {
        self.conds.iter().any(|cond| !cond.active)
    }

    fn current_expansion(&self) -> Option<ExpansionId> {
        self.stack.last().and_then(|level| level.expansion)
    }

    fn innermost_file(&self) -> Option<(FileId, usize)> {
        self.stack
            .iter()
            .rev()
            .find_map(|level| level.file.map(|file| (file, level.pos)))
    }

    fn top_text(&self) -> Arc<str> {
        self.stack
            .last()
            .map_or_else(|| Arc::from(""), |level| level.text.clone())
    }

    fn top_pos(&self) -> usize {
        self.stack.last().map_or(0, |level| level.pos)
    }

    fn tick_origin(&self, at: usize) -> Origin {
        let Some(level) = self.stack.last() else {
            return Origin {
                span: Span::new(0, 0, 0),
                expansion: None,
            };
        };
        match (level.file, &level.traced) {
            (Some(file), _) => Origin {
                span: Span::new(file, at, at),
                expansion: None,
            },
            (None, Some(traced)) => traced.origin_at(at),
            (None, None) => Origin {
                span: Span::new(0, 0, 0),
                expansion: None,
            },
        }
    }

    fn run_origins(&self, start: usize, end: usize) -> Vec<(std::ops::Range<usize>, Origin)> {
        let Some(level) = self.stack.last() else {
            return Vec::new();
        };
        match (level.file, &level.traced) {
            (Some(file), _) => vec![(
                start..end,
                Origin {
                    span: Span::new(file, start, end),
                    expansion: None,
                },
            )],
            (None, Some(traced)) => traced.runs(start..end),
            (None, None) => Vec::new(),
        }
    }

    fn set_pos(&mut self, cursor: &Cursor) {
        if let Some(level) = self.stack.last_mut() {
            level.pos = cursor.pos;
        }
    }

    fn error(&mut self, origin: Origin, message: impl Into<String>) {
        self.diags.push(Diagnostic::at(
            &self.sources,
            Severity::Error,
            origin,
            message,
        ));
    }

    fn warning(&mut self, origin: Origin, message: impl Into<String>) {
        self.diags.push(Diagnostic::at(
            &self.sources,
            Severity::Warning,
            origin,
            message,
        ));
    }

    fn push_raw(&mut self, text: &str, origin: Origin) {
        if self.out.len() + text.len() > self.options.max_output {
            self.halted = true;
            self.error(
                origin,
                "the preprocessed text grew past the limit; a macro may expand without bound",
            );
            return;
        }
        if self.string_depth == 0 && text.bytes().any(scan::is_space_or_newline) {
            self.escaped = false;
        }
        let start = self.out.len();
        self.out.push_str(text);
        if self.segments.last().is_none_or(|(_, last)| *last != origin) {
            self.segments.push((start, origin));
        }
    }

    /// Writes text to the output. A line break becomes a space inside a macro
    /// string, and in text being captured for an argument.
    fn emit(&mut self, text: &str, origin: Origin) {
        if text.is_empty() {
            return;
        }
        let folded: Option<String> = (self.string_depth > 0 || self.squash)
            .then(|| {
                text.chars()
                    .filter(|&c| c != '\r')
                    .map(|c| if c == '\n' { ' ' } else { c })
                    .collect::<String>()
            })
            .filter(|folded| folded != text);
        self.emit_verbatim(folded.as_deref().unwrap_or(text), origin);
    }

    fn emit_verbatim(&mut self, text: &str, origin: Origin) {
        if self.string_depth == 0 {
            // White space would end the escaped identifier the text
            // continues.
            if self.escaped
                || text.bytes().any(|byte| byte == b'\n')
                || text.bytes().all(scan::is_space_or_newline)
            {
                self.pending = None;
            } else if let Some(origin) = self.pending.take() {
                self.push_raw(" ", origin);
            }
        }
        self.push_raw(text, origin);
    }

    fn emit_newlines(&mut self, count: u32, origin: Origin) {
        if count > 0 {
            self.emit(&"\n".repeat(count as usize), origin);
        }
    }

    /// Copies `[start..end)` of the top level to the output, without reading
    /// it for design-element keywords: `step` does that for the source text
    /// it copies, and a directive that is passed through has none, in its
    /// arguments or in the comments on its line.
    fn copy(&mut self, start: usize, end: usize) {
        let text = self.top_text();
        let string_literal = text.as_bytes()[start] == b'"';
        let runs = self.run_origins(start, end);
        for (range, origin) in runs {
            if string_literal {
                // The string decoder consumes its escaped line breaks (IEEE 1800 §5.9).
                self.emit_verbatim(&text[range], origin);
            } else {
                self.emit(&text[range], origin);
            }
        }
        self.set_pos(&Cursor::new(&text, end));
    }

    fn step(&mut self) {
        let Some(level) = self.stack.last() else {
            return;
        };
        if level.pos >= level.text.len() {
            self.pop_level();
            return;
        }
        if self.skipping() {
            self.skip_step();
            return;
        }
        let text = level.text.clone();
        let start = level.pos;
        let rest = &text[start..];
        let byte = rest.as_bytes()[0];
        if byte == b'`' {
            self.tick();
            return;
        }
        if byte == b'"' && self.string_depth > 0 {
            let origin = self.tick_origin(start);
            self.stack.last_mut().expect("a level").pos = start + 1;
            self.emit("\\\"", origin);
            return;
        }
        // A design-element keyword opens or closes one only as a token of the
        // source. The text of a string literal, of a comment and of a macro
        // string is copied without being read for one, and so is an escaped
        // identifier, which runs to the next white space whatever it holds
        // (IEEE 1800-2023 §5.6.1).
        let escaped = self.escaped && self.string_depth == 0;
        let (length, source) = match byte {
            b'"' if !escaped => (scan::string_len(rest).0, false),
            b'/' if !escaped => match scan::comment_len(rest) {
                Some((length, _)) => (length, false),
                None => (scan::source_len(rest, false), true),
            },
            _ if scan::is_space_or_newline(byte) => (scan::blank_len(rest), true),
            _ => (scan::source_len(rest, escaped), true),
        };
        self.copy(start, start + length);
        if source && self.string_depth == 0 && !self.squash {
            self.escaped = self.note_words(&rest[..length], escaped);
        }
    }

    fn pop_level(&mut self) {
        if let Some(level) = self.stack.pop() {
            if level.expansion.is_some() && self.out.len() == level.mark && !self.skipping() {
                self.pending = Some(level.site);
            }
        }
    }

    fn skip_step(&mut self) {
        let text = self.top_text();
        let start = self.top_pos();
        let rest = &text[start..];
        let origin = self.tick_origin(start);
        match rest.as_bytes()[0] {
            b'\n' => {
                self.stack.last_mut().expect("a level").pos = start + 1;
                self.emit("\n", origin);
            }
            b'`' => {
                let mut cursor = Cursor::new(&text, start);
                cursor.bump();
                if let Some(name) = cursor.identifier() {
                    self.set_pos(&cursor);
                    if CONDITIONALS.contains(&name) {
                        self.conditional(name, &mut cursor, origin);
                    }
                } else {
                    self.set_pos(&cursor);
                }
            }
            b'/' if scan::comment_len(rest).is_some() => {
                let (length, terminated) = scan::comment_len(rest).expect("a comment");
                if !terminated {
                    self.error(origin, "a block comment that starts here is never closed");
                }
                let lines = scan::count_newlines(&rest[..length]);
                self.stack.last_mut().expect("a level").pos = start + length;
                self.emit_newlines(lines, origin);
            }
            b'"' => {
                let (length, _) = scan::string_len(rest);
                self.stack.last_mut().expect("a level").pos = start + length;
            }
            _ => {
                let length = scan::plain_len(rest);
                let lines = scan::count_newlines(&rest[..length]);
                self.stack.last_mut().expect("a level").pos = start + length;
                self.emit_newlines(lines, origin);
            }
        }
    }

    /// Reads source text for the keywords that open and close a design
    /// element. An escaped identifier (IEEE 1800-2023 §5.6.1) is one word
    /// that is no keyword, whatever it spells; `escaped` says one is open
    /// where `text` starts. Returns whether one is open where `text` ends.
    fn note_words(&mut self, text: &str, mut escaped: bool) -> bool {
        let bytes = text.as_bytes();
        let mut index = 0;
        while index < bytes.len() {
            if escaped || bytes[index] == b'\\' {
                self.last_word.clear();
                index += scan::escaped_len(&text[index..]);
                if index == bytes.len() {
                    return true;
                }
                escaped = false;
                continue;
            }
            if scan::is_ident_start(bytes[index]) {
                let length = scan::identifier_len(&text[index..]);
                let word = &text[index..index + length];
                if OPENERS.contains(&word) && self.last_word != "extern" {
                    self.design_depth += 1;
                } else if CLOSERS.contains(&word) {
                    self.design_depth = self.design_depth.saturating_sub(1);
                }
                self.last_word = word.to_owned();
                index += length;
            } else {
                if !scan::is_space_or_newline(bytes[index]) {
                    self.last_word.clear();
                }
                index += 1;
            }
        }
        false
    }

    fn tick(&mut self) {
        let text = self.top_text();
        let start = self.top_pos();
        let origin = self.tick_origin(start);
        let mut cursor = Cursor::new(&text, start);
        cursor.bump();
        match cursor.peek() {
            Some(b'"') => {
                cursor.bump();
                if self.string_depth == 0 {
                    self.string_open = origin;
                    self.string_depth = 1;
                } else {
                    self.string_depth -= 1;
                }
                self.emit("\"", origin);
            }
            Some(b'`') => {
                cursor.bump();
                self.paste();
            }
            Some(b'\\')
                if self.string_depth > 0
                    && matches!(
                        (cursor.peek_at(1), cursor.peek_at(2)),
                        (Some(b'`'), Some(b'"')) | (Some(b'"'), _)
                    ) =>
            {
                cursor.pos += if cursor.peek_at(1) == Some(b'`') {
                    3
                } else {
                    2
                };
                self.emit("\\\"", origin);
            }
            Some(byte) if scan::is_ident_start(byte) => {
                let name = cursor.identifier().expect("an identifier");
                self.set_pos(&cursor);
                self.named(name, origin, start);
                return;
            }
            _ => {
                self.error(
                    origin,
                    "a backtick begins a compiler directive or a text macro; neither follows here",
                );
                self.emit("`", origin);
            }
        }
        self.set_pos(&cursor);
    }

    /// A `` `` `` joins what precedes it to what follows without a space.
    fn paste(&mut self) {
        while self.out.ends_with([' ', '\t']) {
            self.out.pop();
        }
        while self.segments.len() > 1
            && self
                .segments
                .last()
                .is_some_and(|(start, _)| *start >= self.out.len())
        {
            self.segments.pop();
        }
        if let Some(level) = self.stack.last_mut() {
            while matches!(
                level.text.as_bytes().get(level.pos),
                Some(b' ') | Some(b'\t')
            ) {
                level.pos += 1;
            }
        }
        self.pending = None;
    }

    fn named(&mut self, name: &str, origin: Origin, tick: usize) {
        if directive::is_directive(name) {
            self.directive(name, origin, tick);
        } else {
            self.macro_use(name, origin);
        }
    }

    fn to_line_end(cursor: &mut Cursor) {
        while !cursor.at_line_end() {
            cursor.pos += 1;
        }
    }

    /// Ends a directive whose arguments the cursor has read. A block comment
    /// that is not closed on the directive's line ends the directive at its
    /// first line break: the comment is skipped, so the text after its `*/`
    /// is read as source on the line it was written on. A block comment that
    /// never closes is an error naming where it starts. Returns the line
    /// breaks inside the comment skipped here.
    fn end_directive(&mut self, cursor: &mut Cursor) -> u32 {
        let before = cursor.lines;
        cursor.skip_comment_past_line();
        if let Some(at) = cursor.unclosed.take() {
            self.error(
                self.tick_origin(at),
                "a block comment that starts here is never closed",
            );
        }
        cursor.lines - before
    }

    fn finish(&mut self, cursor: &mut Cursor, origin: Origin) {
        self.end_directive(cursor);
        self.emit_newlines(cursor.lines, origin);
        self.pending = Some(origin);
        self.set_pos(cursor);
    }

    fn directive(&mut self, name: &str, origin: Origin, tick: usize) {
        let text = self.top_text();
        let mut cursor = Cursor::new(&text, self.top_pos());
        match name {
            "define" => self.define(&mut cursor, origin),
            "undef" => self.undefine(&mut cursor, origin),
            "undefineall" => {
                self.macros.clear();
                self.finish(&mut cursor, origin);
            }
            "ifdef" | "ifndef" => self.conditional(name, &mut cursor, origin),
            "elsif" => self.conditional(name, &mut cursor, origin),
            "else" => self.conditional(name, &mut cursor, origin),
            "endif" => self.conditional(name, &mut cursor, origin),
            "include" => self.include(&mut cursor, origin),
            "line" => self.line(&mut cursor, origin),
            "__FILE__" | "__LINE__" => {
                if let Some((file, pos)) = self.innermost_file() {
                    let source = self.sources.file(file);
                    let (line, reported) = source.reported(pos);
                    let literal = if name == "__FILE__" {
                        format!(
                            "\"{}\"",
                            reported.replace('\\', "\\\\").replace('"', "\\\"")
                        )
                    } else {
                        line.to_string()
                    };
                    self.emit(&literal, origin);
                }
                self.set_pos(&cursor);
            }
            other => self.pass_through(other, &mut cursor, origin, tick),
        }
    }

    /// A `define reads a block comment whole, whatever lines it spans, and
    /// it becomes one space, as Verilator does. IEEE 1364-2005 §19.3.1 does
    /// not say whether such a comment ends the text; Icarus Verilog ends it
    /// at the comment's first line, a disagreement recorded in the README.
    /// A block comment that never closes is still an error.
    fn define(&mut self, cursor: &mut Cursor, origin: Origin) {
        cursor.skip_blank_whole_comments();
        let Some(name) = cursor.identifier() else {
            self.error(origin, "`define` needs a macro name");
            Self::to_line_end(cursor);
            self.finish(cursor, origin);
            return;
        };
        let name_origin = self.tick_origin(cursor.pos - name.len());
        let name_span = name_origin.span;
        if directive::is_directive(name) {
            self.error(
                name_origin,
                format!("`{name}` is a compiler directive and cannot be a macro name"),
            );
        }
        let mut params: Option<Vec<Param>> = None;
        if cursor.peek() == Some(b'(') {
            cursor.bump();
            let mut list: Vec<Param> = Vec::new();
            loop {
                cursor.skip_blank_whole_comments();
                let Some(param) = cursor.identifier() else {
                    self.error(
                        self.tick_origin(cursor.pos),
                        "expected a formal argument name",
                    );
                    Self::to_line_end(cursor);
                    break;
                };
                if list.iter().any(|known| known.name == param) {
                    self.error(
                        self.tick_origin(cursor.pos - param.len()),
                        format!("`{param}` is a formal argument twice"),
                    );
                }
                cursor.skip_blank_whole_comments();
                let default = if cursor.eat(b'=') {
                    cursor.skip_space();
                    Some(self.default_text(cursor))
                } else {
                    None
                };
                list.push(Param {
                    name: param.to_owned(),
                    default,
                });
                cursor.skip_blank_whole_comments();
                match cursor.peek() {
                    Some(b',') => {
                        cursor.bump();
                    }
                    Some(b')') => {
                        cursor.bump();
                        break;
                    }
                    _ => {
                        self.error(
                            self.tick_origin(cursor.pos),
                            "expected `,` or `)` after a formal argument",
                        );
                        Self::to_line_end(cursor);
                        break;
                    }
                }
            }
            params = Some(list);
        }
        let (body, lines) = self.body(cursor, params.as_deref().unwrap_or(&[]));
        self.finish(cursor, origin);
        self.emit_newlines(lines, origin);
        if !directive::is_directive(name) {
            self.macros.insert(
                name.to_owned(),
                Macro {
                    name_span,
                    params,
                    body,
                },
            );
        }
    }

    fn default_text(&mut self, cursor: &mut Cursor) -> Traced {
        let text = cursor.text.to_owned();
        let mut traced = Traced::default();
        let mut depth = 0usize;
        while let Some(byte) = cursor.peek() {
            let start = cursor.pos;
            let rest = &text[start..];
            let replacement = match byte {
                b'\n' => break,
                b'(' | b'[' | b'{' => {
                    depth += 1;
                    cursor.pos += 1;
                    ""
                }
                b')' if depth == 0 => break,
                b')' | b']' | b'}' => {
                    depth = depth.saturating_sub(1);
                    cursor.pos += 1;
                    ""
                }
                b',' if depth == 0 => break,
                b'"' => {
                    let (length, _) = scan::string_len(rest);
                    cursor.pos += length;
                    ""
                }
                b'\\' if scan::continuation_len(rest).is_some() => {
                    cursor.pos += scan::continuation_len(rest).expect("a continuation");
                    cursor.lines += 1;
                    " "
                }
                b'/' if scan::comment_len(rest).is_some() => {
                    cursor.skip_comment();
                    " "
                }
                _ if scan::is_space(byte) => {
                    cursor.skip_space();
                    " "
                }
                _ => {
                    cursor.pos += argument_plain_len(rest).max(1);
                    ""
                }
            };
            for (range, origin) in self.run_origins(start, cursor.pos) {
                traced.push(
                    if replacement.is_empty() {
                        &text[range]
                    } else {
                        " "
                    },
                    origin,
                );
                if !replacement.is_empty() {
                    break;
                }
            }
        }
        traced.trim();
        traced
    }

    fn body(&mut self, cursor: &mut Cursor, params: &[Param]) -> (Vec<crate::macros::Item>, u32) {
        let text = cursor.text.to_owned();
        let mut traced = Traced::default();
        let mut lines = 0;
        cursor.skip_space();
        while let Some(byte) = cursor.peek() {
            let start = cursor.pos;
            let rest = &text[start..];
            match byte {
                b'\n' => break,
                b'\r' => cursor.pos += 1,
                b'\\' => match scan::continuation_len(rest) {
                    Some(length) => {
                        cursor.pos += length;
                        lines += 1;
                        self.push_traced(&mut traced, &text, start, start, "\n");
                    }
                    None => {
                        cursor.pos += 1;
                        self.push_traced(&mut traced, &text, start, cursor.pos, "");
                    }
                },
                b'/' => match scan::comment_len(rest) {
                    Some((length, _)) if rest.starts_with("//") => {
                        cursor.pos += length;
                        break;
                    }
                    Some((length, terminated)) => {
                        if !terminated {
                            cursor.unclosed.get_or_insert(start);
                        }
                        lines += scan::count_newlines(&rest[..length]);
                        cursor.pos += length;
                        self.push_traced(&mut traced, &text, start, start, " ");
                    }
                    None => {
                        cursor.pos += 1;
                        self.push_traced(&mut traced, &text, start, cursor.pos, "");
                    }
                },
                b'"' if start > 0 && text.as_bytes()[start - 1] == b'`' => {
                    cursor.pos += 1;
                    self.push_traced(&mut traced, &text, start, cursor.pos, "");
                }
                b'"' => {
                    let (length, terminated) = scan::string_len(rest);
                    cursor.pos += length;
                    self.push_traced(&mut traced, &text, start, cursor.pos, "");
                    if !terminated {
                        self.error(self.tick_origin(start), "a string in macro text must end on the same line; the text of a macro shall not be split across string literals");
                        break;
                    }
                }
                _ => {
                    let length = body_plain_len(rest);
                    cursor.pos += length;
                    self.push_traced(&mut traced, &text, start, cursor.pos, "");
                }
            }
        }
        traced.trim_end_space();
        let items = tokenize(&traced.text, &|at| traced.origin_at(at), &|word| {
            params.iter().position(|param| param.name == word)
        });
        (items, lines)
    }

    /// Copies `[start..end)` of the top level into `traced`, or `replacement`
    /// in place of it when the run stands for something else.
    fn push_traced(
        &self,
        traced: &mut Traced,
        text: &str,
        start: usize,
        end: usize,
        replacement: &str,
    ) {
        if !replacement.is_empty() {
            traced.push(replacement, self.tick_origin(start));
            return;
        }
        for (range, origin) in self.run_origins(start, end) {
            traced.push(&text[range], origin);
        }
    }

    fn undefine(&mut self, cursor: &mut Cursor, origin: Origin) {
        cursor.skip_blank();
        match cursor.identifier() {
            None => {
                self.error(origin, "`undef` needs a macro name");
                Self::to_line_end(cursor);
            }
            Some(name) => {
                if directive::is_directive(name) {
                    self.error(
                        self.tick_origin(cursor.pos - name.len()),
                        format!("`{name}` is a compiler directive and cannot be a macro name"),
                    );
                } else {
                    self.macros.remove(name);
                }
                cursor.skip_blank();
                if !cursor.at_line_end() {
                    self.error(
                        self.tick_origin(cursor.pos),
                        "unexpected text after `undef`",
                    );
                    Self::to_line_end(cursor);
                }
            }
        }
        self.finish(cursor, origin);
    }

    fn conditional(&mut self, name: &str, cursor: &mut Cursor, origin: Origin) {
        let active_before = !self.skipping();
        match name {
            "ifdef" | "ifndef" => {
                // In skipped text only the nesting of the group matters, and
                // a block comment there is skipped whole, as the text around
                // it is: both references keep the group either way.
                let skip = |cursor: &mut Cursor<'_>| {
                    if active_before {
                        cursor.skip_blank();
                    } else {
                        cursor.skip_blank_whole_comments();
                    }
                };
                skip(cursor);
                match cursor.identifier() {
                    None => {
                        if active_before {
                            self.error(origin, format!("`{name}` needs a macro name"));
                            Self::to_line_end(cursor);
                        }
                    }
                    Some(macro_name) => {
                        let on = self.defined(macro_name) != (name == "ifndef");
                        self.conds.push(Cond {
                            parent_active: active_before,
                            active: active_before && on,
                            taken: on,
                            in_else: false,
                            tick: origin,
                        });
                        if active_before {
                            self.pending = Some(origin);
                        }
                    }
                }
                skip(cursor);
                self.end_directive(cursor);
                self.emit_newlines(cursor.lines, origin);
                self.set_pos(cursor);
            }
            "elsif" => {
                let Some(top) = self.conds.last().copied() else {
                    if active_before {
                        self.error(origin, "`elsif` without a matching `ifdef` or `ifndef`");
                        Self::to_line_end(cursor);
                    }
                    self.end_directive(cursor);
                    self.emit_newlines(cursor.lines, origin);
                    self.set_pos(cursor);
                    return;
                };
                if top.in_else && active_before {
                    self.error(origin, "`elsif` after `else`");
                }
                if top.parent_active && !top.taken {
                    let raw = self.expression(cursor);
                    self.end_directive(cursor);
                    self.set_pos(cursor);
                    self.emit_newlines(cursor.lines, origin);
                    let value = self
                        .expand_captured(raw)
                        .and_then(|text| expr::evaluate(&text, &|name| self.defined(name)));
                    match value {
                        Ok(value) => {
                            let top = self.conds.last_mut().expect("a condition");
                            top.active = value;
                            top.taken |= value;
                        }
                        Err(message) => {
                            self.conds.last_mut().expect("a condition").active = false;
                            self.error(origin, format!("in this `elsif`: {message}"));
                        }
                    }
                } else {
                    self.conds.last_mut().expect("a condition").active = false;
                }
                if !self.skipping() {
                    self.pending = Some(origin);
                }
            }
            "else" => {
                let repeated = match self.conds.last_mut() {
                    None => {
                        if active_before {
                            self.error(origin, "`else` without a matching `ifdef` or `ifndef`");
                        }
                        false
                    }
                    Some(top) => {
                        top.active = top.parent_active && !top.taken;
                        std::mem::replace(&mut top.in_else, true)
                    }
                };
                if repeated && active_before {
                    self.error(origin, "`else` after `else`");
                }
                if !self.skipping() {
                    self.pending = Some(origin);
                }
            }
            _ => {
                if self.conds.pop().is_none() && active_before {
                    self.error(origin, "`endif` without a matching `ifdef` or `ifndef`");
                }
                if !self.skipping() {
                    self.pending = Some(origin);
                }
            }
        }
    }

    fn defined(&self, name: &str) -> bool {
        self.macros.contains_key(name) || name == "__FILE__" || name == "__LINE__"
    }

    /// Reads the constant expression of an `elsif` as written, up to the
    /// first text that cannot continue it, which is a block comment that is
    /// not closed on the directive's line. The cursor's line breaks are the
    /// caller's to emit.
    fn expression(&mut self, cursor: &mut Cursor) -> Traced {
        let text = cursor.text.to_owned();
        let mut raw = Traced::default();
        cursor.skip_blank();
        loop {
            if cursor.at_line_end() {
                break;
            }
            let start = cursor.pos;
            let rest = &text[start..];
            let byte = rest.as_bytes()[0];
            if scan::is_space(byte) {
                cursor.pos += 1;
                continue;
            }
            if scan::comment_len(rest).is_some() {
                if scan::block_comment_past_line(rest).is_some() {
                    break;
                }
                cursor.skip_comment();
                continue;
            }
            let length = match byte {
                b'`' => {
                    let Some(name_length) = rest[1..]
                        .bytes()
                        .next()
                        .filter(|&b| scan::is_ident_start(b))
                        .map(|_| scan::identifier_len(&rest[1..]))
                    else {
                        break;
                    };
                    let mut end = start + 1 + name_length;
                    let mut probe = Cursor::new(&text, end);
                    probe.skip_blank_lines();
                    if probe.peek() == Some(b'(') {
                        probe.bump();
                        let _ = self.arguments(&mut probe);
                        end = probe.pos;
                    }
                    Some(end - start)
                }
                b'"' => Some(scan::string_len(rest).0),
                b'0'..=b'9' | b'\'' => Some(number_len(rest)),
                b if scan::is_ident_start(b) => Some(scan::identifier_len(rest)),
                b'(' | b')' => Some(1),
                _ => OPERATORS
                    .iter()
                    .find(|op| rest.starts_with(**op))
                    .map(|op| op.len()),
            };
            let Some(length) = length else {
                break;
            };
            cursor.lines += scan::count_newlines(&rest[..length]);
            cursor.pos = start + length;
            for (range, origin) in self.run_origins(start, cursor.pos) {
                raw.push(&text[range], origin);
            }
        }
        raw
    }

    fn expand_captured(&mut self, raw: Traced) -> Result<String, String> {
        let site = raw.origin_at(0);
        let level = Level {
            text: Arc::from(raw.text.as_str()),
            pos: 0,
            file: None,
            expansion: self.current_expansion(),
            own: false,
            traced: Some(raw),
            mark: self.out.len(),
            site,
        };
        Ok(self.capture(level, true).text)
    }

    /// Runs the engine over `level` until it is exhausted and returns what it
    /// wrote, in place of the output.
    fn capture(&mut self, level: Level, squash: bool) -> Traced {
        // The same bound `push_level` applies: a capture recurses through
        // `step`, so it must be counted before the Rust stack is.
        if self.stack.len() >= MAX_DEPTH {
            self.error(level.site, "macros or files are nested too deeply");
            self.halted = true;
            return Traced::default();
        }
        let saved_out = std::mem::take(&mut self.out);
        let saved_segments = std::mem::take(&mut self.segments);
        let saved_pending = self.pending.take();
        let saved_depth = self.string_depth;
        let saved_squash = self.squash;
        let saved_words = std::mem::take(&mut self.last_word);
        let saved_design = self.design_depth;
        let saved_escaped = self.escaped;
        self.squash = squash;
        self.string_depth = 0;
        self.escaped = false;
        let saved_conds = std::mem::take(&mut self.conds);
        let depth = self.stack.len();
        self.stack.push(level);
        while self.stack.len() > depth && !self.halted {
            self.step();
        }
        if self.string_depth > 0 {
            self.error(
                self.string_open,
                "a macro string that starts with `\" is never closed",
            );
            self.string_depth = 0;
        }
        self.stack.truncate(depth);
        let text = std::mem::replace(&mut self.out, saved_out);
        let segments = std::mem::replace(&mut self.segments, saved_segments);
        self.conds = saved_conds;
        self.pending = saved_pending;
        self.string_depth = saved_depth;
        self.squash = saved_squash;
        self.last_word = saved_words;
        self.design_depth = saved_design;
        self.escaped = saved_escaped;
        let mut traced = Traced::default();
        for (index, (start, origin)) in segments.iter().enumerate() {
            let end = segments
                .get(index + 1)
                .map_or(text.len(), |(next, _)| *next);
            if start < &end {
                traced.push(&text[*start..end], *origin);
            }
        }
        traced
    }

    /// The actual arguments of a use, after its `(`: each as written, with
    /// comments gone and line breaks folded into spaces.
    fn arguments(&mut self, cursor: &mut Cursor) -> Vec<Traced> {
        let text = cursor.text.to_owned();
        let mut args = Vec::new();
        let mut current = Traced::default();
        let mut depth = 1usize;
        loop {
            let Some(byte) = cursor.peek() else {
                self.error(
                    self.tick_origin(cursor.pos),
                    "the argument list of a macro use is never closed",
                );
                break;
            };
            let start = cursor.pos;
            let rest = &text[start..];
            let replacement = match byte {
                b'(' | b'[' | b'{' => {
                    depth += 1;
                    cursor.pos += 1;
                    ""
                }
                b')' => {
                    depth -= 1;
                    cursor.pos += 1;
                    if depth == 0 {
                        break;
                    }
                    ""
                }
                b']' | b'}' => {
                    depth = depth.saturating_sub(1).max(1);
                    cursor.pos += 1;
                    ""
                }
                b',' if depth == 1 => {
                    cursor.pos += 1;
                    current.trim();
                    args.push(std::mem::take(&mut current));
                    continue;
                }
                b'"' => {
                    let (length, _) = scan::string_len(rest);
                    cursor.pos += length;
                    ""
                }
                b'\\' if scan::continuation_len(rest).is_some() => {
                    cursor.pos += scan::continuation_len(rest).expect("a continuation");
                    cursor.lines += 1;
                    " "
                }
                b'/' if scan::comment_len(rest).is_some() => {
                    let (length, _) = scan::comment_len(rest).expect("a comment");
                    cursor.lines += scan::count_newlines(&rest[..length]);
                    cursor.pos += length;
                    " "
                }
                b'\n' => {
                    cursor.pos += 1;
                    " "
                }
                _ if scan::is_space(byte) => {
                    cursor.skip_space();
                    " "
                }
                _ => {
                    cursor.pos += argument_plain_len(rest).max(1);
                    ""
                }
            };
            for (range, origin) in self.run_origins(start, cursor.pos) {
                current.push(
                    if replacement.is_empty() {
                        &text[range]
                    } else {
                        " "
                    },
                    origin,
                );
                if !replacement.is_empty() {
                    break;
                }
            }
        }
        current.trim();
        args.push(current);
        args
    }

    fn pre_expand(&mut self, argument: &Traced, enclosing: ExpansionId) -> Traced {
        if !argument.text.contains('`') {
            return argument.clone();
        }
        let level = Level {
            text: Arc::from(argument.text.as_str()),
            pos: 0,
            file: None,
            expansion: Some(enclosing),
            own: false,
            traced: Some(argument.clone()),
            mark: self.out.len(),
            site: argument.origin_at(0),
        };
        let mut expanded = self.capture(level, true);
        expanded.trim();
        expanded
    }

    fn substitute(
        &mut self,
        definition: &Macro,
        args: &[Traced],
        expansion: ExpansionId,
    ) -> Traced {
        let params = definition.params.as_deref().unwrap_or(&[]);
        let mut expanded: Vec<Option<Traced>> = vec![None; params.len().max(args.len())];
        let mut out = Traced::default();
        for item in &definition.body {
            match &item.kind {
                ItemKind::Arg(index) => {
                    let index = *index;
                    let source = expanded[index].get_or_insert_with(|| {
                        if let Some(argument) =
                            args.get(index).filter(|argument| !argument.is_empty())
                        {
                            return self.pre_expand(argument, expansion);
                        }
                        match params.get(index).and_then(|param| param.default.clone()) {
                            Some(default) => self.pre_expand(&default, expansion),
                            None => Traced::default(),
                        }
                    });
                    for (range, origin) in source.runs(0..source.text.len()) {
                        out.push(&source.text[range], origin);
                    }
                }
                ItemKind::Text(text) | ItemKind::Space(text) => out.push(text, item.origin),
            }
        }
        out
    }

    /// Expands one use whose name the cursor has just read: collects the
    /// actual arguments, checks their count and substitutes them. On an
    /// error the use expands to nothing.
    fn expand_use(
        &mut self,
        name: &str,
        cursor: &mut Cursor,
        tick: Origin,
    ) -> Option<(Traced, Origin, ExpansionId)> {
        let text = cursor.text.to_owned();
        let after_name = cursor.pos;
        let Some(definition) = self.macros.get(name).cloned() else {
            self.error(tick, format!("text macro `{name}` is not defined"));
            return None;
        };
        let mut args = Vec::new();
        if let Some(params) = &definition.params {
            cursor.skip_blank_lines();
            if cursor.peek() != Some(b'(') {
                self.error(
                    tick,
                    format!(
                        "macro `{name}` takes arguments, so its name must be followed by `(…)`"
                    ),
                );
                cursor.pos = after_name;
                return None;
            }
            cursor.bump();
            args = self.arguments(cursor);
            if args.len() == 1 && args[0].is_empty() && params.is_empty() {
                args.clear();
            }
            if args.len() > params.len() {
                self.error(
                    tick,
                    format!(
                        "macro `{name}` takes {} argument{}, not {}",
                        params.len(),
                        if params.len() == 1 { "" } else { "s" },
                        args.len()
                    ),
                );
                return None;
            }
            if params[args.len()..]
                .iter()
                .any(|param| param.default.is_none())
            {
                self.error(tick, format!("macro `{name}` is used with too few arguments, and a formal argument without a default is left out"));
                return None;
            }
        }
        let use_end = cursor.pos;
        let newlines = scan::count_newlines(&text[after_name..use_end]) + cursor.lines;
        self.emit_newlines(newlines, tick);
        let site = match self
            .run_origins(after_name - name.len() - 1, use_end)
            .first()
        {
            Some((_, site)) if self.stack.last().is_some_and(|level| level.file.is_some()) => {
                Origin {
                    span: Span::new(site.span.file, after_name - name.len() - 1, use_end),
                    expansion: None,
                }
            }
            Some((_, site)) => *site,
            None => tick,
        };
        let expansion = self.sources.add_expansion(Expansion {
            name: name.to_owned(),
            use_site: site,
            definition: definition.name_span,
            parent: self.current_expansion(),
        });
        Some((
            self.substitute(&definition, &args, expansion),
            site,
            expansion,
        ))
    }

    fn push_level(&mut self, level: Level) {
        if self.stack.len() >= MAX_DEPTH {
            self.error(level.site, "macros or files are nested too deeply");
            self.halted = true;
            return;
        }
        self.stack.push(level);
    }

    fn expansion_level(&self, mut traced: Traced, site: Origin, expansion: ExpansionId) -> Level {
        traced.enter_expansion(expansion);
        Level {
            text: Arc::from(traced.text.as_str()),
            pos: 0,
            file: None,
            expansion: Some(expansion),
            own: true,
            traced: Some(traced),
            mark: self.out.len(),
            site,
        }
    }

    /// Whether an expansion of a macro named `name` is in progress, in which
    /// case a use of it is left as written (IEEE 1364-2005 §19.3.1: a text
    /// macro shall not be expanded recursively).
    fn expanding(&self, name: &str) -> bool {
        self.stack.iter().any(|level| {
            level.own
                && level
                    .expansion
                    .is_some_and(|id| self.sources.expansion(id).name == name)
        })
    }

    fn macro_use(&mut self, name: &str, origin: Origin) {
        if self.expanding(name) {
            self.emit(name, origin);
            return;
        }
        let text = self.top_text();
        let mut cursor = Cursor::new(&text, self.top_pos());
        let Some((traced, site, expansion)) = self.expand_use(name, &mut cursor, origin) else {
            self.set_pos(&cursor);
            self.pending = Some(origin);
            return;
        };
        self.set_pos(&cursor);
        if traced.text.is_empty() {
            self.pending = Some(site);
            return;
        }
        self.push_level(self.expansion_level(traced, site, expansion));
    }

    fn include(&mut self, cursor: &mut Cursor, origin: Origin) {
        cursor.skip_blank();
        let operand = match cursor.peek() {
            Some(b'`') => {
                let tick = self.tick_origin(cursor.pos);
                cursor.bump();
                match cursor.identifier() {
                    None => {
                        self.error(tick, "expected a file name after `include`");
                        None
                    }
                    Some(name) => {
                        self.expand_use(name, cursor, tick)
                            .map(|(traced, site, expansion)| {
                                self.capture(self.expansion_level(traced, site, expansion), true)
                                    .text
                            })
                    }
                }
            }
            Some(b'"') => cursor.string().map(|name| format!("\"{name}\"")),
            Some(b'<') => {
                cursor.bump();
                let start = cursor.pos;
                while matches!(cursor.peek(), Some(b) if b != b'>' && b != b'\n') {
                    cursor.pos += 1;
                }
                if cursor.eat(b'>') {
                    Some(format!("<{}>", &cursor.text[start..cursor.pos - 1]))
                } else {
                    self.error(
                        self.tick_origin(start),
                        "expected `>` to close the file name",
                    );
                    None
                }
            }
            _ => {
                self.error(
                    self.tick_origin(cursor.pos),
                    "expected a file name in quotes after `include`",
                );
                None
            }
        };
        let Some(operand) = operand else {
            Self::to_line_end(cursor);
            self.finish(cursor, origin);
            return;
        };
        let operand = operand.trim();
        let name = match (operand.starts_with('<'), operand.starts_with('"')) {
            (true, _) => (true, operand[1..operand.len().saturating_sub(1)].to_owned()),
            (_, true) => (
                false,
                operand[1..operand.len().saturating_sub(1)].to_owned(),
            ),
            _ => (false, operand.to_owned()),
        };
        cursor.skip_blank();
        if !cursor.at_line_end() {
            self.error(
                self.tick_origin(cursor.pos),
                "unexpected text after `include`",
            );
            Self::to_line_end(cursor);
        }
        let including = self
            .innermost_file()
            .map(|(file, _)| self.sources.file(file).path().to_path_buf());
        let resolved = self.resolve_include(&name.1, name.0, including.as_deref());
        let file = match resolved {
            None => {
                self.error(origin, format!("cannot find the include file `{}`", name.1));
                None
            }
            Some(path) => match self.load(&path, ReadKind::Include) {
                Ok(file) => Some(file),
                Err(message) => {
                    self.error(origin, message);
                    None
                }
            },
        };
        self.finish(cursor, origin);
        if let Some(file) = file {
            self.push_level(Level {
                text: self.sources.file(file).text().clone(),
                pos: 0,
                file: Some(file),
                expansion: None,
                own: false,
                traced: None,
                mark: self.out.len(),
                site: origin,
            });
        }
    }

    fn resolve_include(
        &self,
        name: &str,
        angle: bool,
        including: Option<&Path>,
    ) -> Option<PathBuf> {
        let path = Path::new(name);
        if path.is_absolute() {
            return self.loader.exists(path).then(|| path.to_path_buf());
        }
        let mut candidates = Vec::new();
        if !angle {
            candidates.push(path.to_path_buf());
            if let Some(dir) = including.and_then(Path::parent) {
                candidates.push(dir.join(path));
            }
        }
        candidates.extend(self.options.include_paths.iter().map(|dir| dir.join(path)));
        candidates
            .into_iter()
            .find(|candidate| self.loader.exists(candidate))
    }

    fn line(&mut self, cursor: &mut Cursor, origin: Origin) {
        cursor.skip_blank();
        let number = if cursor.peek() == Some(b'-') {
            self.error(
                self.tick_origin(cursor.pos),
                "the line number of `line` is a positive integer",
            );
            while cursor.identifier().is_some() || cursor.number().is_some() || cursor.eat(b'-') {}
            None
        } else {
            cursor.number()
        };
        if number.is_none() {
            self.error(self.tick_origin(cursor.pos), "`line` needs a line number");
        }
        cursor.skip_blank();
        let file = cursor.string();
        if file.is_none() {
            self.error(
                self.tick_origin(cursor.pos),
                "`line` needs a file name in quotes",
            );
        }
        cursor.skip_blank();
        if !matches!(cursor.number(), Some("0" | "1" | "2")) {
            self.error(
                self.tick_origin(cursor.pos),
                "`line` ends with a level of 0, 1 or 2",
            );
        }
        cursor.skip_blank();
        if !cursor.at_line_end() {
            self.error(self.tick_origin(cursor.pos), "unexpected text after `line`");
            Self::to_line_end(cursor);
        }
        if let (Some(number), Some(file)) = (number, file) {
            if let Some((file_id, pos)) = self.innermost_file() {
                let text = self.sources.file(file_id).text().clone();
                let from = text[pos..]
                    .find('\n')
                    .map_or(text.len(), |offset| pos + offset + 1);
                let number = number.replace('_', "").parse::<u32>().unwrap_or(1);
                self.sources
                    .file_mut(file_id)
                    .add_override(from, number, Some(file.to_owned()));
            }
        }
        self.finish(cursor, origin);
    }

    fn pass_through(&mut self, name: &str, cursor: &mut Cursor, origin: Origin, tick: usize) {
        match directive::check(name, cursor) {
            Ok(None) => {}
            Ok(Some(warning)) => self.warning(origin, warning),
            Err(message) => {
                self.error(origin, format!("malformed `{name}` directive: {message}"));
                Self::to_line_end(cursor);
            }
        }
        if name == "resetall" && self.design_depth > 0 {
            self.error(origin, "`resetall` is not allowed inside a design element");
        }
        self.copy(tick, cursor.pos);
        let lines = self.end_directive(cursor);
        self.emit_newlines(lines, origin);
        self.set_pos(cursor);
    }
}

fn body_plain_len(text: &str) -> usize {
    text.bytes()
        .take_while(|&byte| !matches!(byte, b'"' | b'/' | b'\\' | b'\n' | b'\r'))
        .count()
}

fn argument_plain_len(text: &str) -> usize {
    text.bytes()
        .take_while(|&byte| {
            !matches!(
                byte,
                b'(' | b')' | b'[' | b']' | b'{' | b'}' | b',' | b'"' | b'`' | b'/' | b'\\'
            ) && !scan::is_space_or_newline(byte)
        })
        .count()
}

/// The length of the number literal at the start of `text`: as many bytes
/// as the evaluation of an `elsif` expression reads as one number.
pub(crate) fn number_len(text: &str) -> usize {
    scan::number_span(text).end
}
