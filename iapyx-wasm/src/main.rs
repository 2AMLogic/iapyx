//! Zero-dependency WASI WebAssembly front-end runner for `iapyx`.
//!
//! Reads a JSON request from standard input containing multi-file Verilog /
//! SystemVerilog sources, `-D` macro defines, language mode (`IEEE 1800` or
//! `Verilog-2005`), `--top` module selector, and `--stop-after` stage.
//! Executes the real `iapyx-preproc`, `iapyx-syntax`, `iapyx-value`,
//! `iapyx::names`, and `iapyx::elab` pipeline completely in memory and emits
//! deterministic RFC 8259 JSON to standard output using only the Rust standard
//! library.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use iapyx::design::{
    Code, Const, Construct, DefKind, Design, Diagnostic, Dim, InstanceId, Loc, ObjKind, Object,
    ObjectId, ParameterOrigin, ProcessKind, ScopeId, Severity, SourceUnit, Sources, SubroutineId,
    SubroutineKind,
};
use iapyx::elab::{elaborate, SourceFile};
use iapyx::names;
use iapyx_preproc::{preprocess_with, Loader, Options};
use iapyx_syntax::{Language, Parse, SyntaxElement, SyntaxKind, SyntaxNode};
use iapyx_value::{Bit, Vec4};

/// Exit status matching `iapyx`: no error was reported.
const ACCEPTED: u8 = 0;
/// Exit status matching `iapyx`: errors were reported, none of them unsupported constructs.
const REJECTED: u8 = 1;
/// Exit status matching `iapyx`: at least one error is a construct not elaborated yet.
const UNSUPPORTED: u8 = 3;

fn main() -> ExitCode {
    let mut input = String::new();
    if let Err(err) = io::stdin().read_to_string(&mut input) {
        eprintln!("[stdin] failed to read JSON request: {err}");
        return ExitCode::FAILURE;
    }
    match run_workbench_json(&input) {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    Parsing,
    #[default]
    Elaboration,
    Simulation,
}

impl Stage {
    fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "elaboration" | "elab" => Ok(Self::Elaboration),
            "parsing" | "parse" | "syntax" => Ok(Self::Parsing),
            "simulation" | "sim" => Ok(Self::Simulation),
            other => Err(format!(
                "[request] unknown stop_after stage {other:?}; expected \"elaboration\" or \"parsing\""
            )),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Parsing => "parsing",
            Self::Elaboration => "elaboration",
            Self::Simulation => "simulation",
        }
    }
}

#[derive(Clone, Debug)]
struct InputFile {
    name: String,
    content: String,
    include_only: Option<bool>,
}

#[derive(Clone, Debug)]
struct Request {
    language: Language,
    top: Option<String>,
    stop_after: Stage,
    defines: Vec<(String, String)>,
    files: Vec<InputFile>,
}

impl Default for Request {
    fn default() -> Self {
        Self {
            language: Language::SystemVerilog,
            top: None,
            stop_after: Stage::Elaboration,
            defines: Vec::new(),
            files: Vec::new(),
        }
    }
}

// ---- In-memory virtual file loader for `iapyx_preproc` ---------------------

struct MemoryLoader {
    files: HashMap<String, Vec<u8>>,
}

impl MemoryLoader {
    fn new(inputs: &[InputFile]) -> Self {
        let mut files = HashMap::with_capacity(inputs.len());
        for file in inputs {
            let key = Self::normalize(Path::new(&file.name));
            files.insert(key, file.content.as_bytes().to_vec());
        }
        Self { files }
    }

    fn normalize(path: &Path) -> String {
        let mut parts: Vec<String> = Vec::new();
        for comp in path.components() {
            match comp {
                Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
                Component::ParentDir => {
                    parts.pop();
                }
                Component::Normal(seg) => {
                    parts.push(seg.to_string_lossy().into_owned());
                }
            }
        }
        parts.join("/")
    }
}

impl Loader for MemoryLoader {
    fn load(&self, path: &Path) -> io::Result<Vec<u8>> {
        let key = Self::normalize(path);
        self.files.get(&key).cloned().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("virtual file `{}` not found", path.display()),
            )
        })
    }

    fn exists(&self, path: &Path) -> bool {
        let key = Self::normalize(path);
        self.files.contains_key(&key)
    }
}

// ---- Pure-std RFC 8259 JSON value parser -----------------------------------

#[derive(Clone, Debug, PartialEq)]
enum JsonVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(Vec<(String, JsonVal)>),
}

impl JsonVal {
    fn as_obj(&self) -> Option<&[(String, JsonVal)]> {
        match self {
            Self::Obj(entries) => Some(entries),
            _ => None,
        }
    }

    fn get(&self, key: &str) -> Option<&JsonVal> {
        self.as_obj()?
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    fn as_arr(&self) -> Option<&[JsonVal]> {
        match self {
            Self::Arr(items) => Some(items),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn parse(input: &'a str) -> Result<JsonVal, String> {
        let mut p = Self {
            bytes: input.as_bytes(),
            pos: 0,
        };
        p.skip_ws();
        let val = p.parse_value(0)?;
        p.skip_ws();
        if p.pos != p.bytes.len() {
            return Err(format!(
                "[json] unexpected trailing characters at byte {}",
                p.pos
            ));
        }
        Ok(val)
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r')
        {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonVal, String> {
        if depth > 64 {
            return Err("[json] maximum nesting depth exceeded".to_owned());
        }
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'"') => self.parse_string().map(JsonVal::Str),
            Some(b't') => {
                self.expect_kw(b"true")?;
                Ok(JsonVal::Bool(true))
            }
            Some(b'f') => {
                self.expect_kw(b"false")?;
                Ok(JsonVal::Bool(false))
            }
            Some(b'n') => {
                self.expect_kw(b"null")?;
                Ok(JsonVal::Null)
            }
            Some(b'-' | b'0'..=b'9') => self.parse_number().map(JsonVal::Num),
            Some(ch) => Err(format!(
                "[json] unexpected byte {:?} at offset {}",
                ch as char, self.pos
            )),
            None => Err("[json] unexpected end of JSON input".to_owned()),
        }
    }

    fn expect_kw(&mut self, kw: &[u8]) -> Result<(), String> {
        if self.bytes.get(self.pos..self.pos + kw.len()) == Some(kw) {
            self.pos += kw.len();
            Ok(())
        } else {
            Err(format!("[json] invalid literal at offset {}", self.pos))
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        let mut val = 0u16;
        for _ in 0..4 {
            let Some(&b) = self.bytes.get(self.pos) else {
                return Err("[json] truncated \\uXXXX escape".to_owned());
            };
            self.pos += 1;
            let digit = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => return Err("[json] non-hex digit in \\uXXXX escape".to_owned()),
            };
            val = (val << 4) | u16::from(digit);
        }
        Ok(val)
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1; // opening quote
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    let Some(&esc) = self.bytes.get(self.pos) else {
                        return Err("[json] unterminated string escape".to_owned());
                    };
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\x08'),
                        b'f' => out.push('\x0c'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                    return Err(
                                        "[json] lone high surrogate in \\u escape".to_owned()
                                    );
                                }
                                self.pos += 2;
                                let low = self.parse_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return Err(
                                        "[json] invalid low surrogate in \\u escape".to_owned()
                                    );
                                }
                                let scalar = 0x10000
                                    + (((u32::from(code) - 0xD800) << 10)
                                        | (u32::from(low) - 0xDC00));
                                let ch = char::from_u32(scalar)
                                    .ok_or_else(|| "[json] invalid unicode scalar".to_owned())?;
                                out.push(ch);
                            } else {
                                let ch = char::from_u32(u32::from(code)).ok_or_else(|| {
                                    "[json] lone low surrogate in \\u escape".to_owned()
                                })?;
                                out.push(ch);
                            }
                        }
                        other => {
                            return Err(format!("[json] invalid escape \\{}", other as char));
                        }
                    }
                }
                0x00..=0x1f => {
                    return Err(format!(
                        "[json] unescaped control byte {b:#04x} at offset {}",
                        self.pos
                    ));
                }
                _ => {
                    let start = self.pos;
                    self.pos += 1;
                    while self.pos < self.bytes.len() {
                        let nb = self.bytes[self.pos];
                        if nb == b'"' || nb == b'\\' || nb < 0x20 {
                            break;
                        }
                        self.pos += 1;
                    }
                    let chunk = std::str::from_utf8(&self.bytes[start..self.pos])
                        .map_err(|_| format!("[json] invalid UTF-8 at offset {start}"))?;
                    out.push_str(chunk);
                }
            }
        }
        Err("[json] unterminated string literal".to_owned())
    }

    fn parse_number(&mut self) -> Result<f64, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(format!("[json] invalid number at offset {start}")),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("[json] missing fraction digits at {}", self.pos));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("[json] missing exponent digits at {}", self.pos));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let slice = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "[json] non-ASCII number".to_owned())?;
        slice
            .parse::<f64>()
            .map_err(|e| format!("[json] invalid number {slice:?}: {e}"))
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonVal, String> {
        self.pos += 1;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Arr(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonVal::Arr(items));
                }
                other => {
                    return Err(format!(
                        "[json] expected ',' or ']' in array at {}, got {:?}",
                        self.pos,
                        other.map(|b| b as char)
                    ));
                }
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonVal, String> {
        self.pos += 1;
        self.skip_ws();
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Obj(entries));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(format!(
                    "[json] expected string object key at offset {}",
                    self.pos
                ));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("[json] expected ':' after key {key:?}"));
            }
            self.pos += 1;
            let val = self.parse_value(depth)?;
            entries.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonVal::Obj(entries));
                }
                other => {
                    return Err(format!(
                        "[json] expected ',' or '}}' in object at {}, got {:?}",
                        self.pos,
                        other.map(|b| b as char)
                    ));
                }
            }
        }
    }
}

fn parse_define_text(raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let stripped = trimmed.strip_prefix("-D").unwrap_or(trimmed).trim();
    if stripped.is_empty() {
        return None;
    }
    match stripped.split_once('=') {
        Some((name, value)) => Some((name.trim().to_owned(), value.trim().to_owned())),
        None => Some((stripped.to_owned(), String::new())),
    }
}

fn parse_request(input: &str) -> Result<Request, String> {
    let root = JsonParser::parse(input)?;
    let Some(_) = root.as_obj() else {
        return Err("[request] top-level JSON request must be an object".to_owned());
    };

    let mut req = Request::default();

    if let Some(lang_val) = root.get("language") {
        if let Some(s) = lang_val.as_str() {
            req.language = match s.trim().to_ascii_lowercase().as_str() {
                "" | "systemverilog" | "sv" | "ieee1800" | "1800" => Language::SystemVerilog,
                "verilog" | "verilog2005" | "verilog-2005" | "v2005" | "ieee1364" | "1364" => {
                    Language::Verilog2005
                }
                other => {
                    return Err(format!(
                        "[request] unknown language {other:?}; expected \"systemverilog\" or \"verilog2005\""
                    ));
                }
            };
        }
    }
    if let Some(v_flag) = root.get("verilog").and_then(JsonVal::as_bool) {
        if v_flag {
            req.language = Language::Verilog2005;
        }
    }

    if let Some(top_val) = root.get("top") {
        if let Some(s) = top_val.as_str() {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                req.top = Some(trimmed.to_owned());
            }
        }
    }

    if let Some(stage_val) = root.get("stop_after") {
        if let Some(s) = stage_val.as_str() {
            req.stop_after = Stage::parse(s)?;
        }
    }

    if let Some(defs_val) = root.get("defines") {
        if let Some(arr) = defs_val.as_arr() {
            for item in arr {
                match item {
                    JsonVal::Str(s) => {
                        if let Some(pair) = parse_define_text(s) {
                            req.defines.push(pair);
                        }
                    }
                    JsonVal::Obj(_) => {
                        let name = item
                            .get("name")
                            .and_then(JsonVal::as_str)
                            .unwrap_or("")
                            .trim();
                        if !name.is_empty() {
                            let val = item.get("value").and_then(JsonVal::as_str).unwrap_or("");
                            req.defines.push((name.to_owned(), val.to_owned()));
                        }
                    }
                    _ => {}
                }
            }
        } else if let Some(raw_str) = defs_val.as_str() {
            for token in raw_str.split_whitespace() {
                if let Some(pair) = parse_define_text(token) {
                    req.defines.push(pair);
                }
            }
        }
    }

    if let Some(files_val) = root.get("files") {
        let arr = files_val
            .as_arr()
            .ok_or_else(|| "[request] `files` must be an array".to_owned())?;
        for (idx, item) in arr.iter().enumerate() {
            let Some(_) = item.as_obj() else {
                return Err(format!("[request] `files[{idx}]` must be an object"));
            };
            let name = item
                .get("name")
                .and_then(JsonVal::as_str)
                .unwrap_or("")
                .trim();
            if name.is_empty() {
                return Err(format!(
                    "[request] `files[{idx}].name` must be a non-empty file name"
                ));
            }
            let content = item
                .get("content")
                .and_then(JsonVal::as_str)
                .ok_or_else(|| format!("[request] `files[{idx}].content` must be a string"))?;
            let include_only = item.get("include_only").and_then(JsonVal::as_bool);
            req.files.push(InputFile {
                name: name.to_owned(),
                content: content.to_owned(),
                include_only,
            });
        }
    } else if let Some(source) = root.get("source").and_then(JsonVal::as_str) {
        let default_name = if req.language.is_systemverilog() {
            "top.sv"
        } else {
            "top.v"
        };
        req.files.push(InputFile {
            name: default_name.to_owned(),
            content: source.to_owned(),
            include_only: Some(false),
        });
    }

    if req.files.is_empty() {
        return Err("[request] no source files provided in `files`".to_owned());
    }

    Ok(req)
}

fn is_header_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".svh") || lower.ends_with(".vh") || lower.ends_with(".inc")
}

// ---- Diagnostics & formatting helpers --------------------------------------

struct UnifiedNote {
    file: Option<String>,
    line: Option<u32>,
    column: Option<u32>,
    message: String,
}

struct UnifiedExpansion {
    macro_name: String,
    use_file: String,
    use_line: u32,
    use_column: u32,
    def_file: String,
    def_line: u32,
    def_column: u32,
}

struct UnifiedDiagnostic {
    sort_key: (u8, u32, u32, u32),
    stage: &'static str,
    severity: &'static str,
    code: &'static str,
    section: Option<&'static str>,
    section_citation: Option<&'static str>,
    file: Option<String>,
    line: Option<u32>,
    column: Option<u32>,
    source_line: Option<String>,
    message: String,
    expansions: Vec<UnifiedExpansion>,
    notes: Vec<UnifiedNote>,
}

fn syntax_diagnostic(unit: u32, found: &iapyx_syntax::Diagnostic) -> Diagnostic {
    let (start, end) = found.range.as_usize();
    let mut diagnostic = Diagnostic::error(
        Code::Syntax,
        Loc::new(unit, start, end),
        found.message.clone(),
    );
    diagnostic.severity = match found.severity {
        iapyx_syntax::Severity::Error => Severity::Error,
        iapyx_syntax::Severity::Warning => Severity::Warning,
    };
    diagnostic
}

fn collect_preproc_diagnostics(
    diags: &[iapyx_preproc::Diagnostic],
    out: &mut Vec<UnifiedDiagnostic>,
) {
    for (idx, d) in diags.iter().enumerate() {
        let severity = match d.severity {
            iapyx_preproc::Severity::Error => "error",
            iapyx_preproc::Severity::Warning => "warning",
        };
        let has_span = d.primary.span.is_some();
        let file = Some(d.primary.name.clone());
        let line = has_span.then_some(d.primary.line);
        let column = has_span.then_some(d.primary.column);
        let notes = d
            .notes
            .iter()
            .map(|n| {
                let ns = n.position.span.is_some();
                UnifiedNote {
                    file: Some(n.position.name.clone()),
                    line: ns.then_some(n.position.line),
                    column: ns.then_some(n.position.column),
                    message: n.message.clone(),
                }
            })
            .collect();
        out.push(UnifiedDiagnostic {
            sort_key: (0, idx as u32, d.primary.line, d.primary.column),
            stage: "preproc",
            severity,
            code: "directive",
            section: Some("macros"),
            section_citation: Some("IEEE 1364-2005 §19; IEEE 1800 §22"),
            file,
            line,
            column,
            source_line: None,
            message: d.message.clone(),
            expansions: Vec::new(),
            notes,
        });
    }
}

fn collect_design_diagnostics(
    stage_label: &'static str,
    diags: &[Diagnostic],
    sources: &Sources,
    out: &mut Vec<UnifiedDiagnostic>,
) {
    let mut ordered: Vec<&Diagnostic> = diags.iter().collect();
    ordered.sort_by_key(|d| {
        d.loc
            .map_or((u32::MAX, u32::MAX, u32::MAX), |l| (l.unit, l.start, l.end))
    });

    for d in ordered {
        let place = d.loc.and_then(|loc| sources.place(loc));
        let (file, line, column, source_line, expansions) = match place {
            Some(p) => {
                let exps = p
                    .expansions
                    .into_iter()
                    .map(|e| UnifiedExpansion {
                        macro_name: e.name,
                        use_file: e.use_site.file,
                        use_line: e.use_site.line,
                        use_column: e.use_site.column,
                        def_file: e.definition.file,
                        def_line: e.definition.line,
                        def_column: e.definition.column,
                    })
                    .collect();
                (
                    Some(p.position.file),
                    Some(p.position.line),
                    Some(p.position.column),
                    Some(p.line),
                    exps,
                )
            }
            None => (None, None, None, None, Vec::new()),
        };

        let notes = d
            .notes
            .iter()
            .map(|n| match sources.position(n.loc) {
                Some(pos) => UnifiedNote {
                    file: Some(pos.file),
                    line: Some(pos.line),
                    column: Some(pos.column),
                    message: n.message.clone(),
                },
                None => UnifiedNote {
                    file: None,
                    line: None,
                    column: None,
                    message: n.message.clone(),
                },
            })
            .collect();

        let sort_key = d.loc.map_or((1, u32::MAX, u32::MAX, u32::MAX), |l| {
            (1, l.unit, l.start, l.end)
        });

        out.push(UnifiedDiagnostic {
            sort_key,
            stage: if d.code == Code::Syntax {
                "syntax"
            } else {
                stage_label
            },
            severity: d.severity.as_str(),
            code: d.code.token(),
            section: d.section.map(|s| s.id()),
            section_citation: d.section.map(|s| s.citation()),
            file,
            line,
            column,
            source_line,
            message: d.message.clone(),
            expansions,
            notes,
        });
    }
}

// ---- `iapyx-value` 4-state formatting helpers ------------------------------

/// Formats a `Vec4` in IEEE 1364/1800 4-state hexadecimal:
/// - `'0'..='9' | 'a'..='f'` when all bits in the nibble are known
/// - `'x'` / `'z'` when every bit in the nibble is `x` / `z`
/// - `'X'` / `'Z'` when a nibble mixes known bits with `x` (or `z` with no `x`)
fn vec4_to_hex(v: &Vec4) -> String {
    let w = v.width();
    if w == 0 {
        return String::new();
    }
    let nibbles = w.div_ceil(4);
    let mut out = String::with_capacity(nibbles as usize);
    for nib in (0..nibbles).rev() {
        let base = nib * 4;
        let top = (base + 4).min(w);
        let count = top - base;
        let mut x_cnt = 0u32;
        let mut z_cnt = 0u32;
        let mut val = 0u8;
        for bit_idx in base..top {
            match v.bit(bit_idx) {
                Bit::Zero => {}
                Bit::One => val |= 1u8 << (bit_idx - base),
                Bit::X => x_cnt += 1,
                Bit::Z => z_cnt += 1,
            }
        }
        let ch = if x_cnt == count {
            'x'
        } else if z_cnt == count {
            'z'
        } else if x_cnt > 0 {
            'X'
        } else if z_cnt > 0 {
            'Z'
        } else if val < 10 {
            (b'0' + val) as char
        } else {
            (b'a' + (val - 10)) as char
        };
        out.push(ch);
    }
    out
}

fn vec4_grouped_bits(v: &Vec4, max_bits: u32) -> String {
    let w = v.width();
    if w == 0 {
        return String::new();
    }
    let shown = w.min(max_bits);
    let mut out = String::new();
    if w > shown {
        out.push_str("...");
    }
    for i in (0..shown).rev() {
        out.push(v.bit(i).as_char());
        if i > 0 && i % 4 == 0 {
            out.push('_');
        }
    }
    out
}

fn vec4_decimal_str(v: &Vec4, signed: bool) -> Option<String> {
    let w = v.width();
    if w == 0 || w > 128 || !v.is_two_state() {
        return None;
    }
    let raw = v.to_u128()?;
    if !signed {
        return Some(raw.to_string());
    }
    if w == 128 {
        return Some((raw as i128).to_string());
    }
    let sign_bit = 1u128 << (w - 1);
    if raw & sign_bit == 0 {
        Some(raw.to_string())
    } else {
        let mask = (1u128 << w) - 1;
        let extended = raw | !mask;
        Some((extended as i128).to_string())
    }
}

struct FormattedConst {
    kind: &'static str,
    width: Option<u32>,
    signed: Option<bool>,
    two_state: Option<bool>,
    bits: Option<String>,
    hex: Option<String>,
    decimal: Option<String>,
    display: String,
}

fn format_const_value(design: &Design, c: &Const) -> FormattedConst {
    match c {
        Const::Int { value, signed } => {
            let w = value.width();
            let two_state = value.is_two_state();
            let hex = vec4_to_hex(value);
            let bits = vec4_grouped_bits(value, 64);
            let decimal = vec4_decimal_str(value, *signed);
            let sign_tag = if *signed { "s" } else { "" };
            let display = match &decimal {
                Some(dec) if w <= 64 => format!("{w}'{sign_tag}h{hex} ({dec})"),
                Some(dec) => format!("{w}'{sign_tag}d{dec}"),
                None => format!("{w}'{sign_tag}b{bits}"),
            };
            FormattedConst {
                kind: "int",
                width: Some(w),
                signed: Some(*signed),
                two_state: Some(two_state),
                bits: Some(bits),
                hex: Some(hex),
                decimal,
                display,
            }
        }
        Const::Fill(bit) => FormattedConst {
            kind: "fill",
            width: Some(1),
            signed: Some(false),
            two_state: Some(matches!(bit, Bit::Zero | Bit::One)),
            bits: Some(bit.as_char().to_string()),
            hex: Some(bit.as_char().to_string()),
            decimal: match bit {
                Bit::Zero => Some("0".to_owned()),
                Bit::One => Some("1".to_owned()),
                Bit::X | Bit::Z => None,
            },
            display: format!("'{}", bit.as_char()),
        },
        Const::Real(val) => FormattedConst {
            kind: "real",
            width: None,
            signed: Some(true),
            two_state: Some(true),
            bits: None,
            hex: None,
            decimal: None,
            display: format!("{val}"),
        },
        Const::Str(bytes) => {
            let mut text = String::from("\"");
            for &b in bytes {
                match b {
                    b'"' => text.push_str("\\\""),
                    b'\\' => text.push_str("\\\\"),
                    b'\n' => text.push_str("\\n"),
                    b'\t' => text.push_str("\\t"),
                    0x20..=0x7e => text.push(b as char),
                    _ => {
                        let _ = write!(text, "\\x{b:02x}");
                    }
                }
            }
            text.push('"');
            FormattedConst {
                kind: "string",
                width: Some((bytes.len() * 8) as u32),
                signed: Some(false),
                two_state: Some(true),
                bits: None,
                hex: None,
                decimal: None,
                display: text,
            }
        }
        Const::Time { value, unit } => FormattedConst {
            kind: "time",
            width: None,
            signed: Some(false),
            two_state: Some(true),
            bits: None,
            hex: None,
            decimal: None,
            display: format!("{value}{}", unit.name()),
        },
        Const::Type(ty) => {
            let t = design.r#type(*ty);
            FormattedConst {
                kind: "type",
                width: t.width().and_then(|w| u32::try_from(w).ok()),
                signed: Some(t.signed),
                two_state: Some(!t.element.is_four_state()),
                bits: None,
                hex: None,
                decimal: None,
                display: format!("type {}", t.name()),
            }
        }
        Const::Array(elements) => {
            let mut parts = Vec::with_capacity(elements.len().min(16));
            for elem in elements.iter().take(16) {
                parts.push(format_const_value(design, elem).display);
            }
            if elements.len() > 16 {
                parts.push(format!("... (+{})", elements.len() - 16));
            }
            FormattedConst {
                kind: "array",
                width: None,
                signed: None,
                two_state: None,
                bits: None,
                hex: None,
                decimal: None,
                display: format!("'{{{}}}", parts.join(", ")),
            }
        }
    }
}

fn format_dims(dims: &[Dim]) -> String {
    dims.iter().map(Dim::to_string).collect::<Vec<_>>().join("")
}

fn origin_name(origin: ParameterOrigin) -> &'static str {
    match origin {
        ParameterOrigin::Default => "default",
        ParameterOrigin::Positional => "positional",
        ParameterOrigin::Named => "named",
        ParameterOrigin::Defparam => "defparam",
    }
}

fn def_kind_name(kind: DefKind) -> &'static str {
    match kind {
        DefKind::Module => "module",
        DefKind::Macromodule => "macromodule",
        DefKind::Interface => "interface",
        DefKind::Program => "program",
        DefKind::Gate(_) => "gate",
        DefKind::Udp => "udp",
    }
}

fn construct_name(construct: Construct) -> &'static str {
    match construct {
        Construct::VariableInit => "var_init",
        Construct::Initial => "initial",
        Construct::Always => "always",
        Construct::AlwaysComb => "always_comb",
        Construct::AlwaysFF => "always_ff",
        Construct::AlwaysLatch => "always_latch",
        Construct::Final => "final",
    }
}

// ---- Lossless CST iterative summary ----------------------------------------

struct CstOutlineItem {
    kind: String,
    name: Option<String>,
    file: Option<String>,
    line: Option<u32>,
    column: Option<u32>,
    byte_len: usize,
    child_nodes: usize,
}

struct CstSummary {
    lossless_roundtrip: bool,
    parsed_bytes: usize,
    total_nodes: usize,
    total_tokens: usize,
    code_tokens: usize,
    trivia_tokens: usize,
    max_depth: usize,
    module_names: Vec<String>,
    node_counts: Vec<(String, usize)>,
    token_counts: Vec<(String, usize)>,
    outline: Vec<CstOutlineItem>,
}

fn extract_decl_name(node: &SyntaxNode) -> Option<String> {
    node.child_text(SyntaxKind::NAME)
        .or_else(|| node.descendant_text(SyntaxKind::NAME))
        .map(str::to_owned)
}

fn summarize_cst(parse: &Parse, unit: &SourceUnit) -> CstSummary {
    let root = parse.syntax();
    let lossless_roundtrip = root.text() == parse.source();
    let parsed_bytes = parse.source().len();

    let mut total_nodes = 0usize;
    let mut total_tokens = 0usize;
    let mut code_tokens = 0usize;
    let mut trivia_tokens = 0usize;
    let mut max_depth = 0usize;
    let mut node_hist: HashMap<SyntaxKind, usize> = HashMap::new();
    let mut tok_hist: HashMap<SyntaxKind, usize> = HashMap::new();

    // Iterative traversal to avoid deep recursion on arbitrarily nested expressions.
    let mut stack: Vec<(SyntaxNode, usize)> = vec![(root.clone(), 1)];
    while let Some((node, depth)) = stack.pop() {
        total_nodes += 1;
        if depth > max_depth {
            max_depth = depth;
        }
        *node_hist.entry(node.kind()).or_insert(0) += 1;

        let mut child_nodes = Vec::new();
        for elem in node.children_with_tokens() {
            match elem {
                SyntaxElement::Node(child) => child_nodes.push(child),
                SyntaxElement::Token(tok) => {
                    total_tokens += 1;
                    if tok.is_trivia() {
                        trivia_tokens += 1;
                    } else {
                        code_tokens += 1;
                        *tok_hist.entry(tok.kind()).or_insert(0) += 1;
                    }
                }
            }
        }
        for child in child_nodes.into_iter().rev() {
            stack.push((child, depth + 1));
        }
    }

    let mut module_names = Vec::new();
    let mut seen_modules = HashSet::new();
    let mut outline = Vec::new();

    for top_child in root.children() {
        let kind = top_child.kind();
        let name = extract_decl_name(&top_child);
        if kind == SyntaxKind::MODULE_DECL {
            if let Some(ref mname) = name {
                let clean = mname.trim().to_owned();
                if seen_modules.insert(clean.clone()) {
                    module_names.push(clean);
                }
            }
        }
        if outline.len() < 64 {
            let (start, end) = top_child.text_range().as_usize();
            let place = unit.place(start);
            let child_count = top_child.children().count();
            outline.push(CstOutlineItem {
                kind: format!("{kind:?}"),
                name,
                file: place.as_ref().map(|p| p.position.file.clone()),
                line: place.as_ref().map(|p| p.position.line),
                column: place.as_ref().map(|p| p.position.column),
                byte_len: end.saturating_sub(start),
                child_nodes: child_count,
            });
        }
    }

    let mut node_counts: Vec<(String, usize)> = node_hist
        .into_iter()
        .map(|(k, c)| (format!("{k:?}"), c))
        .collect();
    node_counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    node_counts.truncate(18);

    let mut token_counts: Vec<(String, usize)> = tok_hist
        .into_iter()
        .map(|(k, c)| (format!("{k:?}"), c))
        .collect();
    token_counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    token_counts.truncate(18);

    CstSummary {
        lossless_roundtrip,
        parsed_bytes,
        total_nodes,
        total_tokens,
        code_tokens,
        trivia_tokens,
        max_depth,
        module_names,
        node_counts,
        token_counts,
        outline,
    }
}

// ---- `iapyx::names` summary (packages, typedef structs/enums, references) --

struct NamesTypeMember {
    name: String,
    kind: &'static str,
}

struct NamesItemSummary {
    name: String,
    kind: String,
    scope_name: String,
    file: Option<String>,
    line: Option<u32>,
    column: Option<u32>,
    members: Vec<NamesTypeMember>,
}

struct NamesSummary {
    elements_count: usize,
    scopes_count: usize,
    symbols_count: usize,
    references_total: usize,
    references_resolved: usize,
    unresolved_count: usize,
    packages: Vec<String>,
    typedefs_and_aggregates: Vec<NamesItemSummary>,
}

fn summarize_names(preprocessed_text: &str, language: Language, unit: &SourceUnit) -> NamesSummary {
    let unit_name = if unit.name().is_empty() {
        "unit.sv"
    } else {
        unit.name()
    };
    let resolved = names::Design::resolve(vec![names::SourceFile::new(
        unit_name,
        preprocessed_text.to_owned(),
        language,
    )]);

    let mut packages = Vec::new();
    for el in resolved.elements() {
        if el.kind == names::ElementKind::Package && el.name != "std" {
            packages.push(el.name.clone());
        }
    }

    let references_total = resolved.references().len();
    let references_resolved = resolved
        .references()
        .iter()
        .filter(|r| r.target.is_some())
        .count();

    let mut typedefs_and_aggregates = Vec::new();
    for sym in resolved.symbols() {
        let scope = resolved.scope(sym.scope);
        // Skip built-in `std` package symbols unless defined in user text.
        if scope.name.as_deref() == Some("std") {
            continue;
        }
        let include_sym = matches!(
            sym.kind,
            names::SymbolKind::Typedef { .. } | names::SymbolKind::TypeParam { .. }
        ) || (scope.kind == names::ScopeKind::Package
            && !matches!(sym.kind, names::SymbolKind::Element(_)));

        if !include_sym || typedefs_and_aggregates.len() >= 48 {
            continue;
        }

        let start = sym.node.text_range().start.as_usize();
        let place = unit.place(start);
        let member_scope_id = match sym.kind {
            names::SymbolKind::Typedef { members } => members.or(sym.members),
            _ => sym.members,
        };
        let mut members = Vec::new();
        if let Some(msid) = member_scope_id {
            let mscope = resolved.scope(msid);
            for msym_id in mscope.symbols.values() {
                let msym = resolved.symbol(*msym_id);
                members.push(NamesTypeMember {
                    name: msym.name.clone(),
                    kind: msym.kind.as_str(),
                });
            }
        }
        let scope_label = match (scope.kind, scope.name.as_deref()) {
            (names::ScopeKind::Unit, _) => "$unit".to_owned(),
            (_, Some(n)) => format!("{} {n}", scope.kind.as_str()),
            (k, None) => k.as_str().to_owned(),
        };
        typedefs_and_aggregates.push(NamesItemSummary {
            name: sym.name.clone(),
            kind: sym.kind.as_str().to_owned(),
            scope_name: scope_label,
            file: place.as_ref().map(|p| p.position.file.clone()),
            line: place.as_ref().map(|p| p.position.line),
            column: place.as_ref().map(|p| p.position.column),
            members,
        });
    }

    NamesSummary {
        elements_count: resolved.elements().len(),
        scopes_count: resolved.scopes().len(),
        symbols_count: resolved.symbols().len(),
        references_total,
        references_resolved,
        unresolved_count: resolved.diagnostics().len(),
        packages,
        typedefs_and_aggregates,
    }
}

// ---- Main pipeline execution -----------------------------------------------

pub fn run_workbench_json(stdin_json: &str) -> Result<String, String> {
    let req = parse_request(stdin_json)?;

    if req.stop_after == Stage::Simulation {
        // Mirror `iapyx --stop-after simulation` honestly.
        let mut j = JsonWriter::new();
        j.begin_obj();
        j.field_u8("exit_code", UNSUPPORTED);
        j.field_str("status", "UNSUPPORTED");
        j.field_str("stage", "simulation");
        j.field_str(
            "language",
            if req.language.is_systemverilog() {
                "systemverilog"
            } else {
                "verilog2005"
            },
        );
        j.field_str(
            "kernel_notice",
            "iapyx: the simulation kernel is not built yet; a run stops after parsing or elaboration",
        );
        j.end_obj();
        return Ok(j.finish());
    }

    let has_non_header = req.files.iter().any(|f| {
        f.include_only == Some(false) || (f.include_only.is_none() && !is_header_filename(&f.name))
    });
    let mut root_paths: Vec<PathBuf> = req
        .files
        .iter()
        .filter(|f| match f.include_only {
            Some(true) => false,
            Some(false) => true,
            None => !has_non_header || !is_header_filename(&f.name),
        })
        .map(|f| PathBuf::from(MemoryLoader::normalize(Path::new(&f.name))))
        .collect();
    if root_paths.is_empty() {
        for f in &req.files {
            root_paths.push(PathBuf::from(MemoryLoader::normalize(Path::new(&f.name))));
        }
    }

    let loader = MemoryLoader::new(&req.files);
    let options = Options {
        include_paths: vec![PathBuf::from(".")],
        defines: req.defines.clone(),
        max_output: 16 << 20, // 16 MiB cap in browser WASM
    };

    let preprocessed = preprocess_with(&loader, &root_paths, &options);
    let preproc_errors = preprocessed.has_errors();
    let macros = preprocessed.macros.clone();
    let preprocessed_text = preprocessed.text;
    let map = Arc::new(preprocessed.map);

    let parse = req.language.parse(&preprocessed_text);
    let unit = SourceUnit::preprocessed(Arc::from(preprocessed_text.as_str()), map);

    let cst = summarize_cst(&parse, &unit);
    let names_summary = summarize_names(&preprocessed_text, req.language, &unit);

    let mut unified_diags = Vec::new();
    collect_preproc_diagnostics(&preprocessed.diagnostics, &mut unified_diags);

    if req.stop_after == Stage::Parsing {
        let mut sources = Sources::new();
        let unit_id = sources.add(unit);
        let syntax_diags: Vec<Diagnostic> = parse
            .diagnostics()
            .iter()
            .map(|d| syntax_diagnostic(unit_id, d))
            .collect();
        let has_syntax_errors = syntax_diags.iter().any(|d| d.severity == Severity::Error);
        collect_design_diagnostics("syntax", &syntax_diags, &sources, &mut unified_diags);
        unified_diags.sort_by_key(|d| d.sort_key);

        let exit_code = if preproc_errors || has_syntax_errors {
            REJECTED
        } else {
            ACCEPTED
        };
        return Ok(serialize_response(
            &req,
            exit_code,
            &preprocessed_text,
            &macros,
            &cst,
            &names_summary,
            None,
            &unified_diags,
        ));
    }

    let elaborated = elaborate(
        vec![SourceFile::with_source(parse, unit)],
        req.top.as_deref(),
    );

    let mut found_errors = false;
    let mut found_unread = false;
    for d in &elaborated.diagnostics {
        let is_err = d.severity == Severity::Error;
        let is_unread = d.code == Code::Unsupported;
        found_errors |= is_err;
        found_unread |= is_err && is_unread;
    }

    collect_design_diagnostics(
        "elab",
        &elaborated.diagnostics,
        &elaborated.design.sources,
        &mut unified_diags,
    );
    unified_diags.sort_by_key(|d| d.sort_key);

    let exit_code = if found_unread {
        UNSUPPORTED
    } else if preproc_errors || found_errors {
        REJECTED
    } else {
        ACCEPTED
    };

    Ok(serialize_response(
        &req,
        exit_code,
        &preprocessed_text,
        &macros,
        &cst,
        &names_summary,
        Some(&elaborated.design),
        &unified_diags,
    ))
}

#[allow(clippy::too_many_arguments)]
fn serialize_response(
    req: &Request,
    exit_code: u8,
    preprocessed_text: &str,
    macros: &[String],
    cst: &CstSummary,
    names_summary: &NamesSummary,
    design_opt: Option<&Design>,
    diagnostics: &[UnifiedDiagnostic],
) -> String {
    let status = match exit_code {
        ACCEPTED => "ACCEPTED",
        REJECTED => "REJECTED",
        UNSUPPORTED => "UNSUPPORTED",
        _ => "USAGE_ERROR",
    };

    let error_count = diagnostics.iter().filter(|d| d.severity == "error").count();
    let warning_count = diagnostics
        .iter()
        .filter(|d| d.severity == "warning")
        .count();
    let unsupported_count = diagnostics
        .iter()
        .filter(|d| d.code == "unsupported")
        .count();

    let mut j = JsonWriter::new();
    j.begin_obj();

    j.field_u8("exit_code", exit_code);
    j.field_str("status", status);
    j.field_str(
        "language",
        if req.language.is_systemverilog() {
            "systemverilog"
        } else {
            "verilog2005"
        },
    );
    j.field_str("stage", req.stop_after.as_str());
    j.field_opt_str("requested_top", req.top.as_deref());
    j.field_bool(
        "design_complete",
        design_opt.is_some_and(Design::is_complete) && exit_code == ACCEPTED,
    );
    j.field_usize("error_count", error_count);
    j.field_usize("warning_count", warning_count);
    j.field_usize("unsupported_count", unsupported_count);

    j.key("module_candidates");
    j.begin_arr();
    for m in &cst.module_names {
        j.val_str(m);
    }
    j.end_arr();

    // Preprocessor output & active macros
    j.key("preprocessor");
    j.begin_obj();
    j.field_usize("input_files", req.files.len());
    j.field_usize("expanded_bytes", preprocessed_text.len());
    j.field_usize("expanded_lines", preprocessed_text.lines().count());
    j.key("active_macros");
    j.begin_arr();
    for m in macros {
        j.val_str(m);
    }
    j.end_arr();
    j.field_str("text", preprocessed_text);
    j.end_obj();

    // Lossless CST summary
    j.key("syntax");
    j.begin_obj();
    j.field_bool("lossless_roundtrip", cst.lossless_roundtrip);
    j.field_usize("parsed_bytes", cst.parsed_bytes);
    j.field_usize("total_nodes", cst.total_nodes);
    j.field_usize("total_tokens", cst.total_tokens);
    j.field_usize("code_tokens", cst.code_tokens);
    j.field_usize("trivia_tokens", cst.trivia_tokens);
    j.field_usize("max_depth", cst.max_depth);

    j.key("top_node_kinds");
    j.begin_arr();
    for (kind, count) in &cst.node_counts {
        j.begin_obj();
        j.field_str("kind", kind);
        j.field_usize("count", *count);
        j.end_obj();
    }
    j.end_arr();

    j.key("top_token_kinds");
    j.begin_arr();
    for (kind, count) in &cst.token_counts {
        j.begin_obj();
        j.field_str("kind", kind);
        j.field_usize("count", *count);
        j.end_obj();
    }
    j.end_arr();

    j.key("outline");
    j.begin_arr();
    for item in &cst.outline {
        j.begin_obj();
        j.field_str("kind", &item.kind);
        j.field_opt_str("name", item.name.as_deref());
        j.field_opt_str("file", item.file.as_deref());
        j.field_opt_u32("line", item.line);
        j.field_opt_u32("column", item.column);
        j.field_usize("byte_len", item.byte_len);
        j.field_usize("child_nodes", item.child_nodes);
        j.end_obj();
    }
    j.end_arr();
    j.end_obj();

    // Name resolution (`iapyx::names`) summary
    j.key("names");
    j.begin_obj();
    j.field_usize("elements_count", names_summary.elements_count);
    j.field_usize("scopes_count", names_summary.scopes_count);
    j.field_usize("symbols_count", names_summary.symbols_count);
    j.field_usize("references_total", names_summary.references_total);
    j.field_usize("references_resolved", names_summary.references_resolved);
    j.field_usize("unresolved_count", names_summary.unresolved_count);
    j.key("packages");
    j.begin_arr();
    for pkg in &names_summary.packages {
        j.val_str(pkg);
    }
    j.end_arr();
    j.key("items");
    j.begin_arr();
    for item in &names_summary.typedefs_and_aggregates {
        j.begin_obj();
        j.field_str("name", &item.name);
        j.field_str("kind", &item.kind);
        j.field_str("scope", &item.scope_name);
        j.field_opt_str("file", item.file.as_deref());
        j.field_opt_u32("line", item.line);
        j.field_opt_u32("column", item.column);
        j.key("members");
        j.begin_arr();
        for mem in &item.members {
            j.begin_obj();
            j.field_str("name", &mem.name);
            j.field_str("kind", mem.kind);
            j.end_obj();
        }
        j.end_arr();
        j.end_obj();
    }
    j.end_arr();
    j.end_obj();

    // Unified sorted diagnostics
    j.key("diagnostics");
    j.begin_arr();
    for d in diagnostics {
        j.begin_obj();
        j.field_str("stage", d.stage);
        j.field_str("severity", d.severity);
        j.field_str("code", d.code);
        j.field_opt_str("section", d.section);
        j.field_opt_str("section_citation", d.section_citation);
        j.field_opt_str("file", d.file.as_deref());
        j.field_opt_u32("line", d.line);
        j.field_opt_u32("column", d.column);
        j.field_opt_str("source_line", d.source_line.as_deref());
        j.field_str("message", &d.message);

        j.key("expansions");
        j.begin_arr();
        for e in &d.expansions {
            j.begin_obj();
            j.field_str("macro_name", &e.macro_name);
            j.field_str("use_file", &e.use_file);
            j.field_u32("use_line", e.use_line);
            j.field_u32("use_column", e.use_column);
            j.field_str("def_file", &e.def_file);
            j.field_u32("def_line", e.def_line);
            j.field_u32("def_column", e.def_column);
            j.end_obj();
        }
        j.end_arr();

        j.key("notes");
        j.begin_arr();
        for n in &d.notes {
            j.begin_obj();
            j.field_opt_str("file", n.file.as_deref());
            j.field_opt_u32("line", n.line);
            j.field_opt_u32("column", n.column);
            j.field_str("message", &n.message);
            j.end_obj();
        }
        j.end_arr();
        j.end_obj();
    }
    j.end_arr();

    // Elaborated design tables (`iapyx::design::Design`)
    j.key("elaboration");
    if let Some(design) = design_opt {
        write_elaborated_design(&mut j, design);
    } else {
        j.val_null();
    }

    j.end_obj();
    j.finish()
}

fn write_elaborated_design(j: &mut JsonWriter, design: &Design) {
    // Index scopes and subroutines per instance so we include generate-block
    // scopes, localparams, signals, and functions cleanly under each instance.
    let mut subroutine_own_scopes: HashSet<ScopeId> = HashSet::new();
    let mut subroutines_by_instance: BTreeMap<usize, Vec<SubroutineId>> = BTreeMap::new();
    for (idx, sub) in design.subroutines().iter().enumerate() {
        subroutine_own_scopes.insert(sub.own);
        subroutines_by_instance
            .entry(sub.instance.index())
            .or_default()
            .push(SubroutineId::from(idx as u32));
    }

    let mut scopes_by_instance: BTreeMap<usize, Vec<ScopeId>> = BTreeMap::new();
    let mut generate_scope_count = 0usize;
    for (idx, scope) in design.scopes().iter().enumerate() {
        let sid = ScopeId::from(idx as u32);
        if subroutine_own_scopes.contains(&sid) {
            continue;
        }
        let inst = design.instance(scope.instance);
        if inst.scope != Some(sid) && !scope.name.is_empty() {
            generate_scope_count += 1;
        }
        scopes_by_instance
            .entry(scope.instance.index())
            .or_default()
            .push(sid);
    }

    let mut total_params = 0usize;
    let mut total_ports = 0usize;
    let mut total_signals = 0usize;
    for (idx, inst) in design.instances().iter().enumerate() {
        let iid = InstanceId::from(idx as u32);
        total_ports += design.def(inst.def).ports.len();
        if let Some(sids) = scopes_by_instance.get(&iid.index()) {
            for &sid in sids {
                for &oid in &design.scope(sid).objects {
                    match design.object(oid).kind {
                        ObjKind::Param { .. } | ObjKind::Specparam { .. } => total_params += 1,
                        ObjKind::Net(_) | ObjKind::Var | ObjKind::Event => total_signals += 1,
                    }
                }
            }
        }
    }

    let module_instance_count = design
        .instances()
        .iter()
        .filter(|inst| !matches!(design.def(inst.def).kind, DefKind::Gate(_)))
        .count();
    let gate_instance_count = design.instances().len() - module_instance_count;

    j.begin_obj();

    j.key("counts");
    j.begin_obj();
    j.field_usize("roots", design.roots().len());
    j.field_usize("instances", design.instances().len());
    j.field_usize("module_instances", module_instance_count);
    j.field_usize("gate_instances", gate_instance_count);
    j.field_usize("generate_scopes", generate_scope_count);
    j.field_usize("parameters", total_params);
    j.field_usize("ports", total_ports);
    j.field_usize("signals", total_signals);
    j.field_usize("processes", design.processes().len());
    j.field_usize("subroutines", design.subroutines().len());
    j.field_usize("exprs", design.exprs().len());
    j.field_usize("stmts", design.stmts().len());
    j.end_obj();

    j.key("roots");
    j.begin_arr();
    for &root in design.roots() {
        j.val_usize(root.index());
    }
    j.end_arr();

    j.key("definitions");
    j.begin_arr();
    for def in design.defs() {
        if matches!(def.kind, DefKind::Gate(_)) {
            continue;
        }
        let pos = def.loc.and_then(|l| design.position(l));
        j.begin_obj();
        j.field_str("name", &def.name);
        j.field_str("kind", def_kind_name(def.kind));
        j.field_usize("port_count", def.ports.len());
        j.field_usize("param_count", def.params.len());
        j.field_opt_str("file", pos.as_ref().map(|p| p.file.as_str()));
        j.field_opt_u32("line", pos.as_ref().map(|p| p.line));
        j.field_opt_u32("column", pos.as_ref().map(|p| p.column));
        j.end_obj();
    }
    j.end_arr();

    j.key("instances");
    j.begin_arr();
    for (idx, inst) in design.instances().iter().enumerate() {
        let iid = InstanceId::from(idx as u32);
        let def = design.def(inst.def);
        let def_name = match def.kind {
            DefKind::Gate(g) => g.name(),
            _ => def.name.as_str(),
        };
        let inst_path = design.instance_path(iid);
        let pos = design.position(inst.loc);
        let enclosing_scope_path = inst.parent_scope.and_then(|ps| {
            let sp = design.scope_path(ps);
            let parent_inst_path = inst.parent.map(|pi| design.instance_path(pi));
            if parent_inst_path.as_deref() == Some(sp.as_str()) {
                None
            } else {
                Some(sp)
            }
        });

        j.begin_obj();
        j.field_usize("id", idx);
        j.field_str("name", &inst.name);
        j.field_str("path", &inst_path);
        j.field_str("def_name", def_name);
        j.field_str("def_kind", def_kind_name(def.kind));
        j.field_opt_usize("parent_id", inst.parent.map(InstanceId::index));
        j.field_opt_str("generate_scope", enclosing_scope_path.as_deref());
        let ts_text = inst.time_scale.map(|ts| ts.to_string());
        j.field_opt_str("time_scale", ts_text.as_deref());
        j.field_opt_str("file", pos.as_ref().map(|p| p.file.as_str()));
        j.field_opt_u32("line", pos.as_ref().map(|p| p.line));
        j.field_opt_u32("column", pos.as_ref().map(|p| p.column));

        j.key("children");
        j.begin_arr();
        for &cid in &inst.children {
            j.val_usize(cid.index());
        }
        j.end_arr();

        // Lowered ports of this instance
        j.key("ports");
        j.begin_arr();
        for (p_idx, port) in def.ports.iter().enumerate() {
            let bound_obj: Option<&Object> = inst
                .scope
                .and_then(|sc| {
                    let oname = port.object_name();
                    (!oname.is_empty()).then(|| design.lookup(sc, oname))?
                })
                .map(|oid| design.object(oid));
            let select_binding = design
                .port_select(iid, p_idx)
                .map(|eid| design.expr_text(eid));
            let connected_expr = inst
                .connections
                .get(p_idx)
                .and_then(|c| c.expr)
                .map(|eid| design.expr_text(eid));
            let p_pos = design.position(port.loc);

            j.begin_obj();
            j.field_usize("index", p_idx);
            j.field_str("name", &port.name);
            j.field_opt_str(
                "direction",
                port.direction
                    .or_else(|| bound_obj.and_then(|o| o.port))
                    .map(|d| d.name()),
            );
            if let Some(obj) = bound_obj {
                let ty = design.r#type(obj.ty);
                let obj_kind = match &obj.kind {
                    ObjKind::Net(nt) => nt.name(),
                    ObjKind::Var => "var",
                    _ => "port",
                };
                j.field_str("storage_kind", obj_kind);
                j.field_str("data_type", &ty.name());
                j.field_str("element", ty.element.name());
                j.field_bool("signed", ty.signed);
                j.field_bool("four_state", ty.element.is_four_state());
                j.field_str("packed_dims", &format_dims(&ty.packed));
                j.field_str("unpacked_dims", &format_dims(&ty.unpacked));
                j.field_opt_u64("width_bits", ty.width());
            } else {
                j.field_str("storage_kind", "unbound");
                j.field_Opt_type_fallback(&select_binding);
            }
            let binding_str = select_binding.unwrap_or_else(|| port.object_name().to_owned());
            j.field_str("binding", &binding_str);
            j.field_opt_str("connected_expr", connected_expr.as_deref());
            j.field_bool("has_default", port.default);
            j.field_opt_str("file", p_pos.as_ref().map(|p| p.file.as_str()));
            j.field_opt_u32("line", p_pos.as_ref().map(|p| p.line));
            j.field_opt_u32("column", p_pos.as_ref().map(|p| p.column));
            j.end_obj();
        }
        j.end_arr();

        let inst_scopes = scopes_by_instance
            .get(&idx)
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        // Resolved parameters, localparams & specparams across this instance & its generate scopes
        j.key("parameters");
        j.begin_arr();
        for &sid in inst_scopes {
            let scope_path = design.scope_path(sid);
            for &oid in &design.scope(sid).objects {
                let obj = design.object(oid);
                match &obj.kind {
                    ObjKind::Param {
                        local,
                        value,
                        origin,
                        ..
                    } => {
                        write_param_entry(
                            j,
                            design,
                            oid,
                            obj,
                            &scope_path,
                            if *local { "localparam" } else { "parameter" },
                            origin_name(*origin),
                            value.as_ref(),
                        );
                    }
                    ObjKind::Specparam { value, .. } => {
                        write_param_entry(
                            j,
                            design,
                            oid,
                            obj,
                            &scope_path,
                            "specparam",
                            "default",
                            value.as_ref(),
                        );
                    }
                    _ => {}
                }
            }
        }
        j.end_arr();

        // Lowered nets, variables, and named events
        j.key("signals");
        j.begin_arr();
        for &sid in inst_scopes {
            let scope_path = design.scope_path(sid);
            for &oid in &design.scope(sid).objects {
                let obj = design.object(oid);
                let kind_str = match &obj.kind {
                    ObjKind::Net(nt) => nt.name(),
                    ObjKind::Var => "var",
                    ObjKind::Event => "event",
                    ObjKind::Param { .. } | ObjKind::Specparam { .. } => continue,
                };
                let ty = design.r#type(obj.ty);
                let opos = design.position(obj.loc);
                j.begin_obj();
                j.field_str("name", &obj.name);
                j.field_str("path", &design.object_path(oid));
                j.field_str("scope_path", &scope_path);
                j.field_str("kind", kind_str);
                j.field_bool("implicit", obj.implicit);
                j.field_opt_str("port_direction", obj.port.map(|d| d.name()));
                j.field_str("data_type", &ty.name());
                j.field_str("element", ty.element.name());
                j.field_bool("signed", ty.signed);
                j.field_bool("four_state", ty.element.is_four_state());
                j.field_str("packed_dims", &format_dims(&ty.packed));
                j.field_str("unpacked_dims", &format_dims(&ty.unpacked));
                j.field_opt_u64("width_bits", ty.width());
                j.field_opt_u64("elements", ty.elements());
                j.field_opt_str("file", opos.as_ref().map(|p| p.file.as_str()));
                j.field_opt_u32("line", opos.as_ref().map(|p| p.line));
                j.field_opt_u32("column", opos.as_ref().map(|p| p.column));
                j.end_obj();
            }
        }
        j.end_arr();

        // Nested generate / named scopes inside this instance
        j.key("scopes");
        j.begin_arr();
        for &sid in inst_scopes {
            if Some(sid) == inst.scope {
                continue;
            }
            let sc = design.scope(sid);
            if sc.name.is_empty() {
                continue;
            }
            let spos = design.position(sc.loc);
            j.begin_obj();
            j.field_str("name", &sc.name);
            j.field_str("path", &design.scope_path(sid));
            j.field_usize("object_count", sc.objects.len());
            j.field_opt_str("file", spos.as_ref().map(|p| p.file.as_str()));
            j.field_opt_u32("line", spos.as_ref().map(|p| p.line));
            j.field_opt_u32("column", spos.as_ref().map(|p| p.column));
            j.end_obj();
        }
        j.end_arr();

        // Elaborated processes
        j.key("processes");
        j.begin_arr();
        for pid in design.processes_of(iid) {
            let proc = design.process(pid);
            let ppos = design.position(proc.loc);
            let (pkind, summary) = match &proc.kind {
                ProcessKind::Procedural { construct, body } => {
                    (construct_name(*construct), design.stmt_text(*body))
                }
                ProcessKind::Continuous { assigns, .. } => {
                    let joined = assigns
                        .iter()
                        .map(|a| {
                            format!("{} = {}", design.expr_text(a.lhs), design.expr_text(a.rhs))
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    ("assign", joined)
                }
                ProcessKind::Gate { instance, .. } => {
                    let ginst = design.instance(*instance);
                    let gdef = design.def(ginst.def);
                    let terms = ginst
                        .connections
                        .iter()
                        .filter_map(|c| c.expr.map(|e| design.expr_text(e)))
                        .collect::<Vec<_>>()
                        .join(", ");
                    ("gate", format!("{} {} ({terms})", gdef.name, ginst.name))
                }
            };
            j.begin_obj();
            j.field_usize("id", pid.index());
            j.field_str("kind", pkind);
            j.field_str("scope_path", &design.scope_path(proc.scope));
            j.field_str("summary", &summary);
            j.field_opt_str("file", ppos.as_ref().map(|p| p.file.as_str()));
            j.field_opt_u32("line", ppos.as_ref().map(|p| p.line));
            j.field_opt_u32("column", ppos.as_ref().map(|p| p.column));
            j.end_obj();
        }
        j.end_arr();

        // Subroutines (tasks & functions)
        j.key("subroutines");
        j.begin_arr();
        if let Some(subs) = subroutines_by_instance.get(&idx) {
            for &sub_id in subs {
                let sub = design.subroutine(sub_id);
                let spos = design.position(sub.loc);
                let skind = match sub.kind {
                    SubroutineKind::Task => "task",
                    SubroutineKind::Function { returns: None } => "void_function",
                    SubroutineKind::Function { .. } => "function",
                };
                let sig = sub
                    .arguments
                    .iter()
                    .map(|arg| {
                        format!(
                            "{} {} {}",
                            arg.direction,
                            design.r#type(design.object(arg.object).ty),
                            arg.name
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                j.begin_obj();
                j.field_str("name", &sub.name);
                j.field_str("kind", skind);
                j.field_bool("automatic", sub.automatic);
                j.field_str("signature", &sig);
                j.field_bool("body_lowered", sub.body.is_some());
                j.field_opt_str("file", spos.as_ref().map(|p| p.file.as_str()));
                j.field_opt_u32("line", spos.as_ref().map(|p| p.line));
                j.field_opt_u32("column", spos.as_ref().map(|p| p.column));
                j.end_obj();
            }
        }
        j.end_arr();

        j.end_obj();
    }
    j.end_arr();

    j.end_obj();
}

#[allow(clippy::too_many_arguments)]
fn write_param_entry(
    j: &mut JsonWriter,
    design: &Design,
    oid: ObjectId,
    obj: &Object,
    scope_path: &str,
    param_kind: &str,
    origin: &str,
    value: Option<&Const>,
) {
    let ty = design.r#type(obj.ty);
    let pos = design.position(obj.loc);
    j.begin_obj();
    j.field_str("name", &obj.name);
    j.field_str("path", &design.object_path(oid));
    j.field_str("scope_path", scope_path);
    j.field_str("kind", param_kind);
    j.field_str("origin", origin);
    j.field_str("declared_type", &ty.name());
    if let Some(val) = value {
        let formatted = format_const_value(design, val);
        j.field_str("value_kind", formatted.kind);
        j.field_opt_u32("width_bits", formatted.width);
        j.field_opt_bool("signed", formatted.signed);
        j.field_opt_bool("two_state", formatted.two_state);
        j.field_opt_str("bits", formatted.bits.as_deref());
        j.field_opt_str("hex", formatted.hex.as_deref());
        j.field_opt_str("decimal", formatted.decimal.as_deref());
        j.field_str("display", &formatted.display);
    } else {
        j.field_str("value_kind", "unresolved");
        j.field_opt_u32("width_bits", ty.width().and_then(|w| u32::try_from(w).ok()));
        j.field_opt_bool("signed", Some(ty.signed));
        j.field_opt_bool("two_state", Some(!ty.element.is_four_state()));
        j.field_opt_str("bits", None);
        j.field_opt_str("hex", None);
        j.field_opt_str("decimal", None);
        j.field_str("display", "<unresolved>");
    }
    j.field_opt_str("file", pos.as_ref().map(|p| p.file.as_str()));
    j.field_opt_u32("line", pos.as_ref().map(|p| p.line));
    j.field_opt_u32("column", pos.as_ref().map(|p| p.column));
    j.end_obj();
}

// ---- Pure-std RFC 8259 JSON writer -----------------------------------------

struct JsonWriter {
    buf: String,
    need_comma: Vec<bool>,
    after_key: bool,
}

impl JsonWriter {
    fn new() -> Self {
        Self {
            buf: String::with_capacity(16384),
            need_comma: Vec::with_capacity(16),
            after_key: false,
        }
    }

    fn pre_value(&mut self) {
        if self.after_key {
            self.after_key = false;
            return;
        }
        if let Some(comma) = self.need_comma.last_mut() {
            if *comma {
                self.buf.push(',');
            } else {
                *comma = true;
            }
        }
    }

    fn begin_obj(&mut self) {
        self.pre_value();
        self.buf.push('{');
        self.need_comma.push(false);
    }

    fn end_obj(&mut self) {
        self.need_comma.pop();
        self.buf.push('}');
    }

    fn begin_arr(&mut self) {
        self.pre_value();
        self.buf.push('[');
        self.need_comma.push(false);
    }

    fn end_arr(&mut self) {
        self.need_comma.pop();
        self.buf.push(']');
    }

    fn key(&mut self, k: &str) {
        if let Some(comma) = self.need_comma.last_mut() {
            if *comma {
                self.buf.push(',');
            } else {
                *comma = true;
            }
        }
        write_escaped_str(&mut self.buf, k);
        self.buf.push(':');
        self.after_key = true;
    }

    fn val_str(&mut self, v: &str) {
        self.pre_value();
        write_escaped_str(&mut self.buf, v);
    }

    fn val_bool(&mut self, v: bool) {
        self.pre_value();
        self.buf.push_str(if v { "true" } else { "false" });
    }

    fn val_null(&mut self) {
        self.pre_value();
        self.buf.push_str("null");
    }

    fn val_usize(&mut self, v: usize) {
        self.pre_value();
        let _ = write!(self.buf, "{v}");
    }

    fn val_u64(&mut self, v: u64) {
        self.pre_value();
        let _ = write!(self.buf, "{v}");
    }

    fn val_u32(&mut self, v: u32) {
        self.pre_value();
        let _ = write!(self.buf, "{v}");
    }

    fn val_u8(&mut self, v: u8) {
        self.pre_value();
        let _ = write!(self.buf, "{v}");
    }

    fn field_str(&mut self, k: &str, v: &str) {
        self.key(k);
        self.val_str(v);
    }

    fn field_opt_str(&mut self, k: &str, v: Option<&str>) {
        self.key(k);
        match v {
            Some(s) => self.val_str(s),
            None => self.val_null(),
        }
    }

    fn field_bool(&mut self, k: &str, v: bool) {
        self.key(k);
        self.val_bool(v);
    }

    fn field_opt_bool(&mut self, k: &str, v: Option<bool>) {
        self.key(k);
        match v {
            Some(b) => self.val_bool(b),
            None => self.val_null(),
        }
    }

    fn field_usize(&mut self, k: &str, v: usize) {
        self.key(k);
        self.val_usize(v);
    }

    fn field_opt_usize(&mut self, k: &str, v: Option<usize>) {
        self.key(k);
        match v {
            Some(n) => self.val_usize(n),
            None => self.val_null(),
        }
    }

    fn field_opt_u64(&mut self, k: &str, v: Option<u64>) {
        self.key(k);
        match v {
            Some(n) => self.val_u64(n),
            None => self.val_null(),
        }
    }

    fn field_u32(&mut self, k: &str, v: u32) {
        self.key(k);
        self.val_u32(v);
    }

    fn field_opt_u32(&mut self, k: &str, v: Option<u32>) {
        self.key(k);
        match v {
            Some(n) => self.val_u32(n),
            None => self.val_null(),
        }
    }

    fn field_u8(&mut self, k: &str, v: u8) {
        self.key(k);
        self.val_u8(v);
    }

    #[allow(non_snake_case)]
    fn field_Opt_type_fallback(&mut self, select_binding: &Option<String>) {
        self.field_str(
            "data_type",
            if select_binding.is_some() {
                "port expression"
            } else {
                "<unbound>"
            },
        );
        self.field_str("element", "logic");
        self.field_bool("signed", false);
        self.field_bool("four_state", true);
        self.field_str("packed_dims", "");
        self.field_str("unpacked_dims", "");
        self.field_opt_u64("width_bits", None);
    }

    fn finish(self) -> String {
        self.buf
    }
}

fn write_escaped_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_request_json(
        language: &str,
        top: Option<&str>,
        stop_after: &str,
        defines: &[&str],
        files: &[(&str, &str)],
    ) -> String {
        let mut j = JsonWriter::new();
        j.begin_obj();
        j.field_str("language", language);
        j.field_opt_str("top", top);
        j.field_str("stop_after", stop_after);
        j.key("defines");
        j.begin_arr();
        for d in defines {
            j.val_str(d);
        }
        j.end_arr();
        j.key("files");
        j.begin_arr();
        for (name, content) in files {
            j.begin_obj();
            j.field_str("name", name);
            j.field_str("content", content);
            j.end_obj();
        }
        j.end_arr();
        j.end_obj();
        j.finish()
    }

    #[test]
    fn preset_1_parameterized_generate_datapath_elaborates_cleanly_to_accepted() {
        let macros_svh = r#"`ifndef DATAPATH_MACROS_SVH
`define DATAPATH_MACROS_SVH
`ifndef LANES
  `define LANES 4
`endif
`ifndef PIPE_OUTPUT
  `define PIPE_OUTPUT 1
`endif
`define CLAMP_MAX(w) ((1 << ((w) - 1)) - 1)
`endif
"#;
        let datapath_sv = r#"`include "datapath_macros.svh"

module mac_lane #(
  parameter int DATA_W = 16,
  parameter int ACC_W  = 18,
  parameter int LANE_ID = 0,
  parameter logic [7:0] INIT_MASK = 8'b1010_xz01
) (
  input  logic                     clk,
  input  logic                     rst_n,
  input  logic signed [DATA_W-1:0] sample_i,
  input  logic signed [DATA_W-1:0] weight_i,
  output logic signed [ACC_W-1:0]  lane_sum_o
);
  localparam int COEFF_BIAS = (LANE_ID + 1) * 3;
  logic signed [ACC_W-1:0] prod_q;

  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n)
      prod_q <= '0;
    else
      prod_q <= (sample_i * weight_i) + COEFF_BIAS;
  end

  assign lane_sum_o = prod_q;
endmodule

module datapath_top #(
  parameter int LANES  = `LANES,
  parameter int DATA_W = 16,
  parameter bit PIPE_REG = `PIPE_OUTPUT
) (
  input  logic                           clk,
  input  logic                           rst_n,
  input  logic signed [LANES*DATA_W-1:0] samples_flat_i,
  input  logic signed [DATA_W-1:0]       shared_weight_i,
  output logic signed [DATA_W+clog2_safe(LANES)-1:0] total_o
);
  function automatic int clog2_safe(input int depth);
    int v;
    int bits;
    begin
      v = (depth <= 1) ? 1 : (depth - 1);
      bits = 0;
      while (v > 0) begin
        bits = bits + 1;
        v = v >> 1;
      end
      return (depth <= 1) ? 1 : bits;
    end
  endfunction

  localparam int GUARD_BITS = clog2_safe(LANES);
  localparam int ACC_W      = DATA_W + GUARD_BITS;
  localparam int SAT_LIMIT  = `CLAMP_MAX(DATA_W);

  logic signed [ACC_W-1:0] lane_sums [0:LANES-1];
  logic signed [ACC_W-1:0] tree_acc;

  for (genvar g = 0; g < LANES; g = g + 1) begin : lane
    mac_lane #(
      .DATA_W(DATA_W),
      .ACC_W(ACC_W),
      .LANE_ID(g)
    ) u_lane (
      .clk(clk),
      .rst_n(rst_n),
      .sample_i(samples_flat_i[g*DATA_W +: DATA_W]),
      .weight_i(shared_weight_i),
      .lane_sum_o(lane_sums[g])
    );
  end

  always_comb begin
    tree_acc = '0;
    for (int i = 0; i < LANES; i = i + 1) begin
      tree_acc = tree_acc + lane_sums[i];
    end
  end

  if (PIPE_REG) begin : gen_out_reg
    logic signed [ACC_W-1:0] out_q;
    always_ff @(posedge clk or negedge rst_n) begin
      if (!rst_n)
        out_q <= '0;
      else
        out_q <= tree_acc;
    end
    assign total_o = out_q;
  end else begin : gen_comb_bypass
    assign total_o = tree_acc;
  end
endmodule
"#;
        let req = make_request_json(
            "systemverilog",
            None,
            "elaboration",
            &["LANES=4", "PIPE_OUTPUT=1"],
            &[
                ("datapath_macros.svh", macros_svh),
                ("datapath.sv", datapath_sv),
            ],
        );
        let out = run_workbench_json(&req).expect("preset 1 runs");
        let parsed = JsonParser::parse(&out).expect("valid RFC 8259 JSON");
        assert_eq!(
            parsed.get("status").and_then(JsonVal::as_str),
            Some("ACCEPTED"),
            "{out}"
        );
        assert_eq!(parsed.get("exit_code"), Some(&JsonVal::Num(0.0)));
        assert_eq!(parsed.get("design_complete"), Some(&JsonVal::Bool(true)));
        // 1 root + 4 generated mac_lane instances = 5 instances, ACC_W = 18, 4-state hex "aX"
        assert!(out.contains("\"module_instances\":5"), "{out}");
        assert!(out.contains("\"datapath_top.lane[3].u_lane\""), "{out}");
        assert!(
            out.contains("\"hex\":\"aX\""),
            "4-state Vec4 hex formatting: {out}"
        );
        assert!(out.contains("\"ACC_W\""), "{out}");
        assert!(out.contains("(18)"), "{out}");

        // Overriding -D LANES=8 expands to 9 instances (1 top + 8 lanes) and ACC_W = 19!
        let req8 = make_request_json(
            "systemverilog",
            Some("datapath_top"),
            "elaboration",
            &["LANES=8", "PIPE_OUTPUT=0"],
            &[
                ("datapath_macros.svh", macros_svh),
                ("datapath.sv", datapath_sv),
            ],
        );
        let out8 = run_workbench_json(&req8).expect("8-lane run succeeds");
        let parsed8 = JsonParser::parse(&out8).expect("valid JSON");
        assert_eq!(
            parsed8.get("status").and_then(JsonVal::as_str),
            Some("ACCEPTED")
        );
        assert!(out8.contains("\"module_instances\":9"), "{out8}");
        assert!(out8.contains("(19)"), "{out8}");
        assert!(out8.contains("\"gen_comb_bypass\""), "{out8}");
    }

    #[test]
    fn preset_2_sv_package_struct_enum_pipeline_resolves_names_and_reports_unsupported_in_elab() {
        let pkg_sv = r#"package pipe_pkg;
  parameter int DATA_W = 16;

  typedef enum logic [1:0] {
    OP_NOP = 2'b00,
    OP_ADD = 2'b01,
    OP_XOR = 2'b10,
    OP_SUB = 2'b11
  } alu_op_e;

  typedef struct packed {
    logic                 valid;
    alu_op_e              op;
    logic [DATA_W-1:0]    lhs;
    logic [DATA_W-1:0]    rhs;
  } issue_pkt_t;
endpackage
"#;
        let pipe_sv = r#"module decode_stage #(parameter int W = 16) (
  input  logic         clk,
  input  logic         rst_n,
  input  logic         valid_i,
  input  logic [1:0]   op_i,
  input  logic [W-1:0] a_i,
  input  logic [W-1:0] b_i,
  output logic         valid_o,
  output logic [1:0]   op_o,
  output logic [W-1:0] a_o,
  output logic [W-1:0] b_o
);
  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      valid_o <= 1'b0;
      op_o    <= 2'b00;
      a_o     <= '0;
      b_o     <= '0;
    end else begin
      valid_o <= valid_i;
      op_o    <= op_i;
      a_o     <= a_i;
      b_o     <= b_i;
    end
  end
endmodule

module execute_stage #(parameter int W = 16) (
  input  logic         clk,
  input  logic         rst_n,
  input  logic         valid_i,
  input  logic [1:0]   op_i,
  input  logic [W-1:0] a_i,
  input  logic [W-1:0] b_i,
  output logic         valid_o,
  output logic [W-1:0] result_o
);
  logic [W-1:0] alu_y;
  always_comb begin
    case (op_i)
      2'b01:   alu_y = a_i + b_i;
      2'b10:   alu_y = a_i ^ b_i;
      2'b11:   alu_y = a_i - b_i;
      default: alu_y = a_i;
    endcase
  end
  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      valid_o  <= 1'b0;
      result_o <= '0;
    end else begin
      valid_o  <= valid_i;
      result_o <= alu_y;
    end
  end
endmodule

module writeback_stage #(parameter int W = 16) (
  input  logic         clk,
  input  logic         rst_n,
  input  logic         valid_i,
  input  logic [W-1:0] result_i,
  output logic         retire_valid_o,
  output logic [W-1:0] retire_data_o
);
  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      retire_valid_o <= 1'b0;
      retire_data_o  <= '0;
    end else begin
      retire_valid_o <= valid_i;
      retire_data_o  <= result_i;
    end
  end
endmodule

module pipeline_top #(parameter int W = 16) (
  input  logic         clk,
  input  logic         rst_n,
  input  logic         issue_valid_i,
  input  logic [1:0]   issue_op_i,
  input  logic [W-1:0] issue_a_i,
  input  logic [W-1:0] issue_b_i,
  output logic         retire_valid_o,
  output logic [W-1:0] retire_data_o
);
  import pipe_pkg::*;

  issue_pkt_t tap_pkt;
  logic         d_valid, x_valid;
  logic [1:0]   d_op;
  logic [W-1:0] d_a, d_b, x_res;

  decode_stage #(.W(W)) u_decode (
    .clk(clk), .rst_n(rst_n),
    .valid_i(issue_valid_i), .op_i(issue_op_i), .a_i(issue_a_i), .b_i(issue_b_i),
    .valid_o(d_valid), .op_o(d_op), .a_o(d_a), .b_o(d_b)
  );

  execute_stage #(.W(W)) u_execute (
    .clk(clk), .rst_n(rst_n),
    .valid_i(d_valid), .op_i(d_op), .a_i(d_a), .b_i(d_b),
    .valid_o(x_valid), .result_o(x_res)
  );

  writeback_stage #(.W(W)) u_writeback (
    .clk(clk), .rst_n(rst_n),
    .valid_i(x_valid), .result_i(x_res),
    .retire_valid_o(retire_valid_o), .retire_data_o(retire_data_o)
  );
endmodule
"#;
        let req = make_request_json(
            "systemverilog",
            None,
            "elaboration",
            &[],
            &[("pipe_pkg.sv", pkg_sv), ("pipeline_top.sv", pipe_sv)],
        );
        let out = run_workbench_json(&req).expect("preset 2 runs");
        let parsed = JsonParser::parse(&out).expect("valid JSON");
        // iapyx::elab honestly reports UNSUPPORTED (exit 3) on [packages] while elaborating all 4 pipeline instances!
        assert_eq!(
            parsed.get("status").and_then(JsonVal::as_str),
            Some("UNSUPPORTED")
        );
        assert_eq!(parsed.get("exit_code"), Some(&JsonVal::Num(3.0)));
        assert!(out.contains("\"module_instances\":4"), "{out}");
        // iapyx::names resolves pipe_pkg, alu_op_e, issue_pkt_t with 0 unresolved names!
        assert!(out.contains("\"unresolved_count\":0"), "{out}");
        assert!(out.contains("\"pipe_pkg\""), "{out}");
        assert!(out.contains("\"issue_pkt_t\""), "{out}");
        assert!(out.contains("\"OP_XOR\""), "{out}");

        // Stopping after parsing returns 0 ACCEPTED!
        let parse_req = make_request_json(
            "systemverilog",
            None,
            "parsing",
            &[],
            &[("pipe_pkg.sv", pkg_sv), ("pipeline_top.sv", pipe_sv)],
        );
        let parse_out = run_workbench_json(&parse_req).expect("parsing stage runs");
        let parse_json = JsonParser::parse(&parse_out).expect("valid JSON");
        assert_eq!(
            parse_json.get("status").and_then(JsonVal::as_str),
            Some("ACCEPTED")
        );
    }

    #[test]
    fn preset_3_verilog2005_defparam_and_hierarchical_resolution_accepted() {
        let v2005 = r#"`timescale 1ns/1ps

module tap_stage (clk, rst, din, dout);
  parameter WIDTH = 8;
  parameter GAIN  = 1;

  input                  clk;
  input                  rst;
  input      [WIDTH-1:0] din;
  output     [WIDTH-1:0] dout;

  reg [WIDTH-1:0] acc;
  // `priority` is a legal identifier in IEEE 1364-2005 Verilog (--verilog),
  // whereas IEEE 1800 SystemVerilog reserves `priority` as a keyword!
  wire [WIDTH-1:0] priority;
  assign priority = din * GAIN;

  always @(posedge clk) begin
    if (rst)
      acc <= 0;
    else
      acc <= acc + priority;
  end

  assign dout = acc;
endmodule

module legacy_filter_top (clk, rst, sample_in, filtered_out, tap0_probe, parity_xor_o);
  input         clk;
  input         rst;
  input  [11:0] sample_in;
  output [11:0] filtered_out;
  output [11:0] tap0_probe;
  output        parity_xor_o;

  wire [11:0] mid_bus;

  defparam u_stage0.WIDTH = 12;
  defparam u_stage0.GAIN  = 3;
  defparam u_stage1.WIDTH = 12;
  defparam u_stage1.GAIN  = 5;

  tap_stage u_stage0 (
    .clk(clk),
    .rst(rst),
    .din(sample_in),
    .dout(mid_bus)
  );

  tap_stage u_stage1 (
    .clk(clk),
    .rst(rst),
    .din(mid_bus),
    .dout(filtered_out)
  );

  // Hierarchical signal resolution into child scope + IEEE 1364 gate primitive
  assign tap0_probe = u_stage0.acc;
  xor u_parity_gate (parity_xor_o, u_stage0.acc[0], u_stage1.acc[0]);
endmodule
"#;
        let req = make_request_json(
            "verilog2005",
            None,
            "elaboration",
            &[],
            &[("legacy_filter.v", v2005)],
        );
        let out = run_workbench_json(&req).expect("preset 3 runs");
        let parsed = JsonParser::parse(&out).expect("valid JSON");
        assert_eq!(
            parsed.get("status").and_then(JsonVal::as_str),
            Some("ACCEPTED"),
            "{out}"
        );
        assert_eq!(parsed.get("exit_code"), Some(&JsonVal::Num(0.0)));
        assert!(out.contains("\"origin\":\"defparam\""), "{out}");
        assert!(out.contains("\"gate_instances\":1"), "{out}");
        assert!(out.contains("\"1ns/1ps\""), "{out}");

        // Under SystemVerilog mode, `wire [WIDTH-1:0] priority;` hits the IEEE 1800 reserved keyword `priority`!
        let sv_req = make_request_json(
            "systemverilog",
            None,
            "elaboration",
            &[],
            &[("legacy_filter.v", v2005)],
        );
        let sv_out = run_workbench_json(&sv_req).expect("sv mode runs");
        let sv_parsed = JsonParser::parse(&sv_out).expect("valid JSON");
        assert_ne!(
            sv_parsed.get("status").and_then(JsonVal::as_str),
            Some("ACCEPTED"),
            "{sv_out}"
        );
        assert!(sv_out.contains("\"code\":\"syntax\""), "{sv_out}");
    }

    #[test]
    fn preset_4_width_type_and_port_mismatch_diagnostics_rejected_with_locations() {
        let diag_sv = r#"`define BIND_BAD_TAP(dst, src) assign dst = src

module byte_lane (
  input  logic       clk,
  input  logic [7:0] din,
  output logic [7:0] dout
);
  always_ff @(posedge clk) dout <= din;
endmodule

module diagnostic_showcase (
  input  logic        clk,
  input  logic [31:0] wide_in,
  output logic [19:0] bad_narrow_out
);
  logic [7:0] history_ring [0:3];
  logic [7:0] tap_mirror;

  // 1. Instance-array width mismatch: 4 lanes * 8 bits expects 8 or 32 bits, got 20 bits
  // 2. Unknown named port `.nonexistent_en(1'b1)`
  byte_lane u_lanes [3:0] (
    .clk(clk),
    .din(wide_in),
    .dout(bad_narrow_out),
    .nonexistent_en(1'b1)
  );

  // 3. Assignment type incompatibility: scalar 8-bit vector assigned to unpacked array [0:3]
  always_ff @(posedge clk) begin
    history_ring <= wide_in[7:0];
  end

  // 4. Undeclared identifier on RHS inside macro expansion
  `BIND_BAD_TAP(tap_mirror, missing_bus_sig);
endmodule
"#;
        let req = make_request_json(
            "systemverilog",
            None,
            "elaboration",
            &[],
            &[("diagnostic_showcase.sv", diag_sv)],
        );
        let out = run_workbench_json(&req).expect("preset 4 runs");
        let parsed = JsonParser::parse(&out).expect("valid JSON");
        assert_eq!(
            parsed.get("status").and_then(JsonVal::as_str),
            Some("REJECTED"),
            "{out}"
        );
        assert_eq!(parsed.get("exit_code"), Some(&JsonVal::Num(1.0)));
        assert!(out.contains("\"file\":\"diagnostic_showcase.sv\""), "{out}");
        assert!(out.contains("\"macro_name\":\"BIND_BAD_TAP\""), "{out}");
    }
}
