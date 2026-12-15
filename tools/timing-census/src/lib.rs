use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const TABLE_BEGIN: &str = "<!-- timing-census:begin -->";
pub const TABLE_END: &str = "<!-- timing-census:end -->";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Verilog,
    Liberty,
    Sdf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Verilog,
    Specify,
    Checks,
    Primitives,
    Annotation,
    Liberty,
}

impl Group {
    pub fn title(self) -> &'static str {
        match self {
            Group::Verilog => "Verilog models scanned",
            Group::Specify => "Specify blocks and module paths (IEEE 1364-2001 clause 14)",
            Group::Checks => "Timing checks (IEEE 1364-2001 clause 15)",
            Group::Primitives => {
                "Gate, switch, net and UDP constructs (IEEE 1364-2001 clauses 3, 6, 7, 8)"
            }
            Group::Annotation => "SDF annotation (IEEE 1364-2001 clauses 16 and 17.2.9; IEEE 1497)",
            Group::Liberty => "Liberty timing views, the source of generated SDF",
        }
    }
}

pub struct Construct {
    pub id: &'static str,
    pub label: &'static str,
    pub reference: &'static str,
    pub group: Group,
}

const fn c(
    id: &'static str,
    label: &'static str,
    reference: &'static str,
    group: Group,
) -> Construct {
    Construct {
        id,
        label,
        reference,
        group,
    }
}

pub const CONSTRUCTS: &[Construct] = &[
    c("v.files", "Verilog files scanned", "-", Group::Verilog),
    c(
        "v.modules",
        "`module` definitions",
        "1364-2001 §12.1",
        Group::Verilog,
    ),
    c(
        "v.specify",
        "`specify` blocks",
        "1364-2001 §14.1",
        Group::Specify,
    ),
    c(
        "v.specparam",
        "`specparam` declarations",
        "1364-2001 §3.11.3",
        Group::Specify,
    ),
    c(
        "v.path",
        "module paths, all kinds",
        "1364-2001 §14.2",
        Group::Specify,
    ),
    c(
        "v.path_parallel",
        "parallel connection paths (`=>`)",
        "1364-2001 §14.2.5",
        Group::Specify,
    ),
    c(
        "v.path_full",
        "full connection paths (`*>`)",
        "1364-2001 §14.2.5",
        Group::Specify,
    ),
    c(
        "v.path_edge",
        "edge-sensitive paths",
        "1364-2001 §14.2.3",
        Group::Specify,
    ),
    c(
        "v.path_datasrc",
        "data-source suffix (`out : data`, `+:`, `-:`)",
        "1364-2001 §14.2.3",
        Group::Specify,
    ),
    c(
        "v.path_polarity",
        "polarity-sensitive paths (`+=>`, `-=>`, `+:`, `-:`)",
        "1364-2001 §14.2.7",
        Group::Specify,
    ),
    c(
        "v.path_if",
        "state-dependent paths (`if`)",
        "1364-2001 §14.2.4",
        Group::Specify,
    ),
    c(
        "v.ifnone",
        "`ifnone` paths",
        "1364-2001 §14.2.4",
        Group::Specify,
    ),
    c(
        "v.delay_1",
        "path delays with one value",
        "1364-2001 §14.3.1",
        Group::Specify,
    ),
    c(
        "v.delay_2",
        "path delays with two values (rise, fall)",
        "1364-2001 §14.3.1",
        Group::Specify,
    ),
    c(
        "v.delay_3",
        "path delays with three values (rise, fall, turn-off)",
        "1364-2001 §14.3.1",
        Group::Specify,
    ),
    c(
        "v.delay_6_12",
        "path delays with six or twelve values",
        "1364-2001 §14.3.1",
        Group::Specify,
    ),
    c(
        "v.mintypmax",
        "min:typ:max delay triples",
        "1364-2001 §14.3.1, 4.3",
        Group::Specify,
    ),
    c(
        "v.pathpulse",
        "`PATHPULSE$` specparams",
        "1364-2001 §14.6.1",
        Group::Specify,
    ),
    c(
        "v.pulsestyle",
        "`pulsestyle_ondetect` / `pulsestyle_onevent`",
        "1364-2001 §14.6.4.1",
        Group::Specify,
    ),
    c(
        "v.showcancelled",
        "`showcancelled` / `noshowcancelled`",
        "1364-2001 §14.6.4.2",
        Group::Specify,
    ),
    c("v.setup", "`$setup`", "1364-2001 §15.2.1", Group::Checks),
    c("v.hold", "`$hold`", "1364-2001 §15.2.2", Group::Checks),
    c(
        "v.setuphold",
        "`$setuphold`",
        "1364-2001 §15.2.3",
        Group::Checks,
    ),
    c(
        "v.removal",
        "`$removal`",
        "1364-2001 §15.2.4",
        Group::Checks,
    ),
    c(
        "v.recovery",
        "`$recovery`",
        "1364-2001 §15.2.5",
        Group::Checks,
    ),
    c("v.recrem", "`$recrem`", "1364-2001 §15.2.6", Group::Checks),
    c("v.skew", "`$skew`", "1364-2001 §15.3.1", Group::Checks),
    c(
        "v.timeskew",
        "`$timeskew`",
        "1364-2001 §15.3.2",
        Group::Checks,
    ),
    c(
        "v.fullskew",
        "`$fullskew`",
        "1364-2001 §15.3.3",
        Group::Checks,
    ),
    c("v.width", "`$width`", "1364-2001 §15.3.4", Group::Checks),
    c("v.period", "`$period`", "1364-2001 §15.3.5", Group::Checks),
    c(
        "v.nochange",
        "`$nochange`",
        "1364-2001 §15.3.6",
        Group::Checks,
    ),
    c(
        "v.notifier",
        "timing checks with a notifier argument",
        "1364-2001 §15.5",
        Group::Checks,
    ),
    c(
        "v.cond_event",
        "conditioned events (`&&&`)",
        "1364-2001 §15.6",
        Group::Checks,
    ),
    c(
        "v.edge_spec",
        "`edge [ ]` edge-control specifiers",
        "1364-2001 §15.4",
        Group::Checks,
    ),
    c(
        "v.delayed_sig",
        "delayed reference or data arguments",
        "1364-2001 §15.8",
        Group::Checks,
    ),
    c(
        "v.gate",
        "logic gate primitives (`and` ... `notif1`)",
        "1364-2001 §7.2-7.4",
        Group::Primitives,
    ),
    c(
        "v.gate_delay",
        "gate primitives with a `#` delay",
        "1364-2001 §7.1.3, 7.14",
        Group::Primitives,
    ),
    c(
        "v.switch",
        "MOS, CMOS and bidirectional switch primitives",
        "1364-2001 §7.5-7.7",
        Group::Primitives,
    ),
    c(
        "v.pull",
        "`pullup` / `pulldown` sources",
        "1364-2001 §7.8",
        Group::Primitives,
    ),
    c(
        "v.strength",
        "drive strength specifications",
        "1364-2001 §7.1.2, 7.9",
        Group::Primitives,
    ),
    c(
        "v.assign_delay",
        "continuous assignments with a `#` delay",
        "1364-2001 §6.1.3",
        Group::Primitives,
    ),
    c(
        "v.net_delay",
        "net declarations with a `#` delay",
        "1364-2001 §6.1.3, 7.14",
        Group::Primitives,
    ),
    c(
        "v.supply",
        "`supply0` / `supply1` nets",
        "1364-2001 §3.7.5",
        Group::Primitives,
    ),
    c(
        "v.tri",
        "`tri0` / `tri1` / `trireg` nets",
        "1364-2001 §3.7.3, 3.7.4",
        Group::Primitives,
    ),
    c(
        "v.wired",
        "`wand` / `wor` / `triand` / `trior` nets",
        "1364-2001 §3.7.2",
        Group::Primitives,
    ),
    c(
        "v.udp",
        "user-defined primitives",
        "1364-2001 §8.1",
        Group::Primitives,
    ),
    c(
        "v.udp_edge",
        "edge-sensitive UDP table rows",
        "1364-2001 §8.4",
        Group::Primitives,
    ),
    c(
        "v.sdf_annotate",
        "`$sdf_annotate` calls",
        "1364-2001 §17.2.9",
        Group::Annotation,
    ),
    c("sdf.files", "SDF files scanned", "-", Group::Annotation),
    c(
        "sdf.DELAYFILE",
        "`DELAYFILE`",
        "SDF 3.0 ch. 3, 4",
        Group::Annotation,
    ),
    c(
        "sdf.ABSOLUTE",
        "`ABSOLUTE` delays",
        "SDF 3.0 ch. 3",
        Group::Annotation,
    ),
    c(
        "sdf.INCREMENT",
        "`INCREMENT` delays",
        "SDF 3.0 ch. 3",
        Group::Annotation,
    ),
    c("sdf.IOPATH", "`IOPATH`", "SDF 3.0 ch. 3", Group::Annotation),
    c("sdf.COND", "`COND`", "SDF 3.0 ch. 3", Group::Annotation),
    c(
        "sdf.CONDELSE",
        "`CONDELSE`",
        "SDF 3.0 ch. 3",
        Group::Annotation,
    ),
    c(
        "sdf.RETAIN",
        "`RETAIN` output retain delays",
        "SDF 3.0 ch. 3",
        Group::Annotation,
    ),
    c(
        "sdf.INTERCONNECT",
        "`INTERCONNECT`",
        "SDF 3.0 ch. 3",
        Group::Annotation,
    ),
    c("sdf.PORT", "`PORT`", "SDF 3.0 ch. 3", Group::Annotation),
    c(
        "sdf.NETDELAY",
        "`NETDELAY`",
        "SDF 3.0 ch. 3",
        Group::Annotation,
    ),
    c("sdf.DEVICE", "`DEVICE`", "SDF 3.0 ch. 3", Group::Annotation),
    c(
        "sdf.PATHPULSE",
        "`PATHPULSE`",
        "SDF 3.0 ch. 3",
        Group::Annotation,
    ),
    c(
        "sdf.PATHPULSEPERCENT",
        "`PATHPULSEPERCENT`",
        "SDF 3.0 ch. 3",
        Group::Annotation,
    ),
    c(
        "sdf.TIMINGCHECK",
        "`TIMINGCHECK`",
        "SDF 3.0 ch. 3",
        Group::Annotation,
    ),
    c("sdf.SETUP", "`SETUP`", "SDF 3.0 ch. 3", Group::Annotation),
    c("sdf.HOLD", "`HOLD`", "SDF 3.0 ch. 3", Group::Annotation),
    c(
        "sdf.SETUPHOLD",
        "`SETUPHOLD`",
        "SDF 3.0 ch. 3",
        Group::Annotation,
    ),
    c(
        "sdf.RECOVERY",
        "`RECOVERY`",
        "SDF 3.0 ch. 3",
        Group::Annotation,
    ),
    c(
        "sdf.REMOVAL",
        "`REMOVAL`",
        "SDF 3.0 ch. 3",
        Group::Annotation,
    ),
    c("sdf.RECREM", "`RECREM`", "SDF 3.0 ch. 3", Group::Annotation),
    c("sdf.WIDTH", "`WIDTH`", "SDF 3.0 ch. 3", Group::Annotation),
    c("sdf.PERIOD", "`PERIOD`", "SDF 3.0 ch. 3", Group::Annotation),
    c("sdf.SKEW", "`SKEW`", "SDF 3.0 ch. 3", Group::Annotation),
    c(
        "sdf.NOCHANGE",
        "`NOCHANGE`",
        "SDF 3.0 ch. 3",
        Group::Annotation,
    ),
    c(
        "sdf.TIMINGENV",
        "`TIMINGENV`",
        "SDF 3.0 ch. 3",
        Group::Annotation,
    ),
    c(
        "sdf.PATHCONSTRAINT",
        "`PATHCONSTRAINT`",
        "SDF 3.0 ch. 3",
        Group::Annotation,
    ),
    c(
        "sdf.mintypmax",
        "min:typ:max value triples",
        "SDF 3.0 ch. 3",
        Group::Annotation,
    ),
    c("lib.files", "Liberty files scanned", "-", Group::Liberty),
    c(
        "lib.timing",
        "`timing()` groups",
        "Liberty `timing()` group",
        Group::Liberty,
    ),
    c(
        "lib.related_pin.timing",
        "`related_pin` in `timing()` groups",
        "Liberty `timing()` group",
        Group::Liberty,
    ),
    c(
        "lib.when.timing",
        "`when` in `timing()` groups",
        "Liberty `timing()` group",
        Group::Liberty,
    ),
    c(
        "lib.three_state.pin",
        "`three_state` in `pin()` groups",
        "Liberty `pin()` group",
        Group::Liberty,
    ),
];

const SCOPED_ATTRIBUTES: &[&str] = &["related_pin", "when", "three_state"];

const CHECKS: &[(&str, usize, bool)] = &[
    ("$setup", 3, false),
    ("$hold", 3, false),
    ("$setuphold", 4, true),
    ("$recovery", 3, false),
    ("$removal", 3, false),
    ("$recrem", 4, true),
    ("$skew", 3, false),
    ("$timeskew", 3, false),
    ("$fullskew", 4, false),
    ("$width", 3, false),
    ("$period", 2, false),
    ("$nochange", 4, false),
];

const GATES: &[&str] = &[
    "and", "or", "xor", "nand", "nor", "xnor", "buf", "not", "bufif0", "bufif1", "notif0", "notif1",
];

const SWITCHES: &[&str] = &[
    "tran", "tranif0", "tranif1", "rtran", "rtranif0", "rtranif1", "cmos", "rcmos", "pmos", "nmos",
    "rpmos", "rnmos",
];

const STRENGTHS: &[&str] = &[
    "strong0", "strong1", "pull0", "pull1", "weak0", "weak1", "highz0", "highz1",
];

const NET_TYPES: &[&str] = &[
    "wire", "tri", "wand", "wor", "tri0", "tri1", "trireg", "triand", "trior", "supply0",
    "supply1", "uwire",
];

const GROUP_ORDER: &[Group] = &[
    Group::Verilog,
    Group::Specify,
    Group::Checks,
    Group::Primitives,
    Group::Annotation,
    Group::Liberty,
];

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Census {
    pub occurrences: BTreeMap<String, u64>,
    pub files_with: BTreeMap<String, u64>,
}

impl Census {
    fn hit(&mut self, id: &str, n: usize) {
        if n > 0 {
            *self.occurrences.entry(id.to_string()).or_insert(0) += n as u64;
        }
    }

    pub fn absorb(&mut self, file: Census) {
        for (id, n) in file.occurrences {
            if n > 0 {
                *self.occurrences.entry(id.clone()).or_insert(0) += n;
                *self.files_with.entry(id).or_insert(0) += 1;
            }
        }
    }

    pub fn get(&self, id: &str) -> u64 {
        self.occurrences.get(id).copied().unwrap_or(0)
    }
}

pub fn kind_of(path: &Path) -> Option<Kind> {
    let name = path.file_name()?.to_str()?;
    if name.ends_with(".lib.json") || name.ends_with(".lib") {
        Some(Kind::Liberty)
    } else if name.ends_with(".sdf") {
        Some(Kind::Sdf)
    } else if name.ends_with(".v") {
        Some(Kind::Verilog)
    } else {
        None
    }
}

pub fn scan_source(src: &str, kind: Kind, census: &mut Census) {
    match kind {
        Kind::Verilog => scan_verilog(src, census),
        Kind::Liberty => scan_liberty(src, census),
        Kind::Sdf => scan_sdf(src, census),
    }
}

pub fn scan_path(root: &Path) -> Result<Census, String> {
    scan_selected(root, None, None)
}

pub const RECORDED_RECIPE: &[(&str, &str, &str)] = &[
    ("sky130_fd_sc_hd", "sky130/cells", "v"),
    ("sky130_fd_sc_hd", "sky130/models", "v"),
    (
        "sky130_fd_sc_hd",
        "sky130/cells",
        "lib:tt_025C_1v80.lib.json",
    ),
    ("gf180mcu_fd_sc_mcu7t5v0", "gf7/cells", "v"),
    ("gf180mcu_fd_sc_mcu7t5v0", "gf7/models", "v"),
    (
        "gf180mcu_fd_sc_mcu7t5v0",
        "gf7/cells",
        "lib:tt_025C_5v00.lib",
    ),
    ("gf180mcu_fd_sc_mcu9t5v0", "gf9/cells", "v"),
    ("gf180mcu_fd_sc_mcu9t5v0", "gf9/models", "v"),
    (
        "gf180mcu_fd_sc_mcu9t5v0",
        "gf9/cells",
        "lib:tt_025C_5v00.lib",
    ),
    (
        "ihp-sg13g2",
        "ihp/ihp-sg13g2/libs.ref/sg13g2_stdcell/verilog",
        "v",
    ),
    (
        "ihp-sg13g2",
        "ihp/ihp-sg13g2/libs.ref/sg13g2_stdcell/lib",
        "lib:typ_1p20V_25C.lib",
    ),
];

pub fn recorded_census(root: &Path) -> Result<Vec<(String, Census)>, String> {
    let mut labels: Vec<String> = Vec::new();
    let mut censuses: Vec<Census> = Vec::new();
    for (label, relative, filter) in RECORDED_RECIPE {
        let (kind_name, suffix) = match filter.split_once(':') {
            Some((kind, suffix)) => (kind, Some(suffix)),
            None => (*filter, None),
        };
        let kind = match kind_name {
            "v" => Kind::Verilog,
            "lib" => Kind::Liberty,
            _ => Kind::Sdf,
        };
        let scanned = scan_selected_files(&root.join(relative), Some(kind), suffix)?;
        let i = match labels.iter().position(|l| l == label) {
            Some(i) => i,
            None => {
                labels.push(label.to_string());
                censuses.push(Census::default());
                labels.len() - 1
            }
        };
        for (_, one) in scanned {
            censuses[i].absorb(one);
        }
    }
    Ok(labels.into_iter().zip(censuses).collect())
}

pub fn scan_selected(
    root: &Path,
    kind: Option<Kind>,
    suffix: Option<&str>,
) -> Result<Census, String> {
    let mut total = Census::default();
    for (_, one) in scan_selected_files(root, kind, suffix)? {
        total.absorb(one);
    }
    Ok(total)
}

pub fn scan_selected_files(
    root: &Path,
    kind: Option<Kind>,
    suffix: Option<&str>,
) -> Result<Vec<(PathBuf, Census)>, String> {
    let mut files = Vec::new();
    collect_files(root, &mut files).map_err(|e| format!("{}: {e}", root.display()))?;
    files.sort();
    let mut scanned = Vec::new();
    for path in files {
        let selected = match kind_of(&path) {
            Some(found) if kind.is_none_or(|k| k == found) => Some(found),
            _ => None,
        };
        let name_matches = suffix.is_none_or(|s| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(s))
        });
        if let (Some(found), true) = (selected, name_matches) {
            let src = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let mut one = Census::default();
            scan_source(&src, found, &mut one);
            scanned.push((path, one));
        }
    }
    Ok(scanned)
}

fn collect_files(root: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if root.is_dir() {
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            collect_files(&entry.path(), out)?;
        }
    } else if root.is_file() {
        out.push(root.to_path_buf());
    } else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no such file or directory",
        ));
    }
    Ok(())
}

fn strip_comments(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'/' {
            while i < b.len() && b[i] != b'\n' {
                out.push(b' ');
                i += 1;
            }
        } else if b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'*' {
            out.push(b' ');
            out.push(b' ');
            i += 2;
            while i < b.len() {
                if b[i] == b'*' && i + 1 < b.len() && b[i + 1] == b'/' {
                    out.push(b' ');
                    out.push(b' ');
                    i += 2;
                    break;
                }
                out.push(if b[i] == b'\n' { b'\n' } else { b' ' });
                i += 1;
            }
        } else if b[i] == b'"' {
            out.push(b[i]);
            i += 1;
            while i < b.len() && b[i] != b'"' && b[i] != b'\n' {
                if b[i] == b'\\' && i + 1 < b.len() {
                    out.push(b[i]);
                    i += 1;
                }
                out.push(b[i]);
                i += 1;
            }
            if i < b.len() && b[i] == b'"' {
                out.push(b[i]);
                i += 1;
            }
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn is_ident_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn keyword_positions(text: &str, kw: &str) -> Vec<usize> {
    let b = text.as_bytes();
    let mut positions = Vec::new();
    let mut start = 0;
    while let Some(rel) = text[start..].find(kw) {
        let pos = start + rel;
        let end = pos + kw.len();
        let before_ok = pos == 0 || !is_ident_char(b[pos - 1]);
        let after_ok = end >= b.len() || !is_ident_char(b[end]);
        if before_ok && after_ok {
            positions.push(pos);
        }
        start = end;
    }
    positions
}

fn count_keyword(text: &str, kw: &str) -> usize {
    keyword_positions(text, kw).len()
}

/// Whether the text after a gate keyword has the shape of a gate instantiation
/// (`[strength] [#delay] [name[range]] (`), as opposed to the `or` separator in
/// an event control (`@(a or b)`), which shares the keyword (§9.7.5 vs §7.1).
fn gate_instance_follows(b: &[u8], from: usize) -> bool {
    let at = |i: usize| b.get(i).copied();
    let mut i = skip_ws(b, from);
    if at(i) == Some(b'(') {
        let Some(close) = close_paren(b, i + 1) else {
            return false;
        };
        let j = skip_ws(b, close + 1);
        if matches!(at(j), Some(b';') | Some(b',')) {
            return true;
        }
        i = j;
    }
    if at(i) == Some(b'#') {
        i = skip_ws(b, i + 1);
        if at(i) == Some(b'(') {
            let Some(close) = close_paren(b, i + 1) else {
                return false;
            };
            i = skip_ws(b, close + 1);
        } else {
            while i < b.len() && (is_ident_char(b[i]) || b[i] == b'.') {
                i += 1;
            }
            i = skip_ws(b, i);
        }
    }
    if at(i).is_some_and(|c| c.is_ascii_alphabetic() || c == b'_' || c == b'\\') {
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'[' && b[i] != b'(' {
            i += 1;
        }
        i = skip_ws(b, i);
        if at(i) == Some(b'[') {
            match b[i..].iter().position(|&c| c == b']') {
                Some(r) => i = skip_ws(b, i + r + 1),
                None => return false,
            }
        }
    }
    at(i) == Some(b'(')
}

fn count_gate_instances(text: &str, kw: &str) -> usize {
    let b = text.as_bytes();
    keyword_positions(text, kw)
        .into_iter()
        .filter(|&p| gate_instance_follows(b, p + kw.len()))
        .count()
}

fn count_followed_by(text: &str, kws: &[&str], ch: u8) -> usize {
    let b = text.as_bytes();
    let mut n = 0;
    for kw in kws {
        for pos in keyword_positions(text, kw) {
            let mut i = skip_ws(b, pos + kw.len());
            if i < b.len() && b[i] == b'(' {
                match close_paren(b, i + 1) {
                    Some(close) => i = skip_ws(b, close + 1),
                    None => continue,
                }
            }
            if i < b.len() && b[i] == ch {
                n += 1;
            }
        }
    }
    n
}

fn keyword_spans(text: &str, open_kw: &str, close_kw: &str) -> Vec<(usize, usize)> {
    let closes = keyword_positions(text, close_kw);
    let mut spans = Vec::new();
    for open in keyword_positions(text, open_kw) {
        match closes.iter().find(|c| **c > open) {
            Some(close) => spans.push((open, close + close_kw.len())),
            None => spans.push((open, text.len())),
        }
    }
    spans
}

fn close_paren(b: &[u8], from: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, &c) in b.iter().enumerate().skip(from) {
        match c {
            b'(' => depth += 1,
            b')' => {
                if depth == 0 {
                    return Some(i);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

fn open_paren(b: &[u8], before: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = before;
    while i > 0 {
        i -= 1;
        match b[i] {
            b')' => depth += 1,
            b'(' => {
                if depth == 0 {
                    return Some(i);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

fn split_args(text: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut depth = 0usize;
    let mut current = String::new();
    for ch in text.chars() {
        match ch {
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth -= 1;
                current.push(ch);
            }
            ',' if depth == 0 => args.push(std::mem::take(&mut current)),
            _ => current.push(ch),
        }
    }
    args.push(current);
    args
}

fn ends_with_digit(s: &[u8]) -> bool {
    s.iter()
        .rev()
        .find(|c| !c.is_ascii_whitespace())
        .is_some_and(|c| c.is_ascii_digit())
}

fn starts_with_digit(b: &[u8], mut i: usize) -> Option<usize> {
    i = skip_ws(b, i);
    if i < b.len() && b[i].is_ascii_digit() {
        Some(i)
    } else {
        None
    }
}

fn has_mintypmax(s: &str) -> bool {
    count_mintypmax(s) > 0
}

fn count_mintypmax(s: &str) -> usize {
    let b = s.as_bytes();
    let mut n = 0;
    for i in 0..b.len() {
        if b[i] == b':' && ends_with_digit(&b[..i]) {
            let second = match starts_with_digit(b, i + 1) {
                Some(j) => {
                    let mut k = j;
                    while k < b.len() && (b[k].is_ascii_digit() || b[k] == b'.') {
                        k += 1;
                    }
                    k
                }
                None => continue,
            };
            let mut l = skip_ws(b, second);
            if l < b.len() && b[l] == b':' {
                l += 1;
                if starts_with_digit(b, l).is_some() {
                    n += 1;
                }
            }
        }
    }
    n
}

fn delay_arity(delay: &str) -> usize {
    let b = delay.as_bytes();
    match delay.find('(') {
        Some(open) => match close_paren(b, open + 1) {
            Some(close) => {
                let inner = &delay[open + 1..close];
                split_args(inner).len()
            }
            None => 1,
        },
        None => 1,
    }
}

fn starts_with_edge(lhs: &str) -> bool {
    let lhs = lhs.trim_start();
    ["posedge", "negedge", "edge"]
        .iter()
        .any(|e| lhs.starts_with(e) && !lhs[e.len()..].starts_with(is_ident_char_str))
}

fn is_ident_char_str(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$'
}

fn is_udp_symbol(c: u8) -> bool {
    matches!(
        c,
        b'0' | b'1' | b'x' | b'X' | b'z' | b'Z' | b'?' | b'b' | b'B' | b'*'
    )
}

fn count_udp_edges(text: &str, spans: &[(usize, usize)]) -> usize {
    let b = text.as_bytes();
    let mut n = 0;
    for &(a, z) in spans {
        let mut i = a;
        while i + 2 < z {
            if b[i] == b'(' {
                let j = skip_ws(b, i + 1);
                if j + 1 < z && is_udp_symbol(b[j]) && is_udp_symbol(b[j + 1]) {
                    let k = skip_ws(b, j + 2);
                    if k < z && b[k] == b')' {
                        n += 1;
                        i = k + 1;
                        continue;
                    }
                }
            }
            i += 1;
        }
    }
    n
}

fn attribute_value(text: &str, from: usize) -> Option<String> {
    let b = text.as_bytes();
    let mut i = skip_ws(b, from);
    if i < b.len() && b[i] == b'"' {
        i += 1;
    }
    i = skip_ws(b, i);
    if i >= b.len() || b[i] != b':' {
        return None;
    }
    i = skip_ws(b, i + 1);
    if i < b.len() && b[i] == b'"' {
        i += 1;
    }
    let start = i;
    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
        i += 1;
    }
    if i == start {
        None
    } else {
        Some(text[start..i].to_string())
    }
}

pub fn scan_verilog(src: &str, census: &mut Census) {
    let text = strip_comments(src);
    let b = text.as_bytes();
    census.hit("v.files", 1);
    census.hit("v.modules", count_keyword(&text, "module"));

    let specify = keyword_spans(&text, "specify", "endspecify");
    census.hit("v.specify", specify.len());
    let in_specify = |pos: usize| specify.iter().any(|&(a, z)| pos >= a && pos < z);
    for (kw, id) in [
        ("if", "v.path_if"),
        ("ifnone", "v.ifnone"),
        ("specparam", "v.specparam"),
        ("pulsestyle_ondetect", "v.pulsestyle"),
        ("pulsestyle_onevent", "v.pulsestyle"),
        ("showcancelled", "v.showcancelled"),
        ("noshowcancelled", "v.showcancelled"),
    ] {
        census.hit(
            id,
            keyword_positions(&text, kw)
                .into_iter()
                .filter(|&p| in_specify(p))
                .count(),
        );
    }
    let mut start = 0;
    while let Some(rel) = text[start..].find("PATHPULSE$") {
        let pos = start + rel;
        if pos == 0 || !is_ident_char(b[pos - 1]) {
            census.hit("v.pathpulse", 1);
        }
        start = pos + "PATHPULSE$".len();
    }

    for op in ["=>", "*>"] {
        let mut start = 0;
        while let Some(rel) = text[start..].find(op) {
            let pos = start + rel;
            classify_path(&text, pos, op.len(), census);
            start = pos + op.len();
        }
    }

    for (name, notifier_idx, has_delayed) in CHECKS {
        let id = format!("v.{}", &name[1..]);
        let positions = keyword_positions(&text, name);
        census.hit(&id, positions.len());
        let mut notifiers = 0;
        let mut delayed = 0;
        for pos in positions {
            let open = skip_ws(b, pos + name.len());
            if open >= b.len() || b[open] != b'(' {
                continue;
            }
            let close = match close_paren(b, open + 1) {
                Some(x) => x,
                None => continue,
            };
            let args = split_args(&text[open + 1..close]);
            if args.len() > *notifier_idx && !args[*notifier_idx].trim().is_empty() {
                notifiers += 1;
            }
            if *has_delayed
                && args.len() > 8
                && (!args[7].trim().is_empty() || !args[8].trim().is_empty())
            {
                delayed += 1;
            }
        }
        census.hit("v.notifier", notifiers);
        census.hit("v.delayed_sig", delayed);
    }
    census.hit("v.cond_event", text.matches("&&&").count());
    census.hit(
        "v.edge_spec",
        keyword_positions(&text, "edge")
            .into_iter()
            .filter(|&p| {
                let i = skip_ws(b, p + "edge".len());
                i < b.len() && b[i] == b'['
            })
            .count(),
    );
    census.hit("v.sdf_annotate", count_keyword(&text, "$sdf_annotate"));

    census.hit(
        "v.gate",
        GATES.iter().map(|g| count_gate_instances(&text, g)).sum(),
    );
    census.hit("v.gate_delay", count_followed_by(&text, GATES, b'#'));
    census.hit(
        "v.switch",
        SWITCHES.iter().map(|g| count_keyword(&text, g)).sum(),
    );
    census.hit(
        "v.pull",
        ["pullup", "pulldown"]
            .iter()
            .map(|g| count_keyword(&text, g))
            .sum(),
    );
    census.hit(
        "v.strength",
        STRENGTHS.iter().map(|g| count_keyword(&text, g)).sum(),
    );
    census.hit(
        "v.assign_delay",
        count_followed_by(&text, &["assign"], b'#'),
    );
    census.hit("v.net_delay", count_followed_by(&text, NET_TYPES, b'#'));
    census.hit(
        "v.supply",
        ["supply0", "supply1"]
            .iter()
            .map(|g| count_keyword(&text, g))
            .sum(),
    );
    census.hit(
        "v.tri",
        ["tri0", "tri1", "trireg"]
            .iter()
            .map(|g| count_keyword(&text, g))
            .sum(),
    );
    census.hit(
        "v.wired",
        ["wand", "wor", "triand", "trior"]
            .iter()
            .map(|g| count_keyword(&text, g))
            .sum(),
    );
    let primitives = keyword_spans(&text, "primitive", "endprimitive");
    census.hit("v.udp", primitives.len());
    census.hit("v.udp_edge", count_udp_edges(&text, &primitives));
}

fn classify_path(text: &str, op_pos: usize, op_len: usize, census: &mut Census) {
    let b = text.as_bytes();
    census.hit("v.path", 1);
    census.hit(
        if b[op_pos] == b'*' {
            "v.path_full"
        } else {
            "v.path_parallel"
        },
        1,
    );
    let open = match open_paren(b, op_pos) {
        Some(x) => x,
        None => return,
    };
    let close = match close_paren(b, op_pos + op_len - 1) {
        Some(x) => x,
        None => return,
    };
    let lhs = text[open + 1..op_pos].trim();
    let rhs = text[op_pos + op_len..close].trim();
    if starts_with_edge(lhs) {
        census.hit("v.path_edge", 1);
    }
    let mut polarity = lhs.ends_with('+') || lhs.ends_with('-');
    if let Some(colon) = rhs.find(':') {
        census.hit("v.path_datasrc", 1);
        let head = rhs[..colon].trim_end();
        polarity |= head.ends_with('+') || head.ends_with('-');
    }
    census.hit("v.path_polarity", usize::from(polarity));
    let after = text[close + 1..].trim_start();
    if let Some(rest) = after.strip_prefix('=') {
        let end = rest.find(';').unwrap_or(rest.len());
        let delay = &rest[..end];
        let arity = delay_arity(delay);
        census.hit(
            match arity {
                1 => "v.delay_1",
                2 => "v.delay_2",
                3 => "v.delay_3",
                _ => "v.delay_6_12",
            },
            1,
        );
        if has_mintypmax(delay) {
            census.hit("v.mintypmax", 1);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum LibertyHit<'a> {
    Group(&'a str),
    Attribute {
        name: &'a str,
        group: Option<&'a str>,
        after: usize,
    },
}

struct LibertyFrame<'a> {
    name: Option<&'a str>,
    list: bool,
}

fn string_end(b: &[u8], open: usize) -> usize {
    let mut i = open + 1;
    while i < b.len() && b[i] != b'"' && b[i] != b'\n' {
        i += if b[i] == b'\\' { 2 } else { 1 };
    }
    (i + 1).min(b.len())
}

fn paren_end(b: &[u8], open: usize) -> usize {
    let mut i = open + 1;
    let mut depth = 0usize;
    while i < b.len() {
        match b[i] {
            b'"' => i = string_end(b, i),
            b'(' => {
                depth += 1;
                i += 1;
            }
            b')' => {
                if depth == 0 {
                    return i + 1;
                }
                depth -= 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    b.len()
}

fn word_end(b: &[u8], start: usize) -> usize {
    let mut i = start;
    while i < b.len() && is_ident_char(b[i]) {
        i += 1;
    }
    i
}

fn enclosing<'a>(frames: &[LibertyFrame<'a>]) -> Option<&'a str> {
    frames.iter().rev().find_map(|f| f.name)
}

fn liberty_hits(text: &str) -> Vec<LibertyHit<'_>> {
    let b = text.as_bytes();
    let at = |i: usize| b.get(i).copied();
    let mut hits = Vec::new();
    let mut frames: Vec<LibertyFrame> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'"' => {
                let end = string_end(b, i);
                let colon = skip_ws(b, end);
                if at(colon) != Some(b':') {
                    i = end;
                    continue;
                }
                let close = end.saturating_sub(1);
                let key = &text[(i + 1).min(close)..close];
                let value = skip_ws(b, colon + 1);
                match at(value) {
                    Some(b'{') | Some(b'[') => {
                        let list = at(value) == Some(b'[');
                        let name = key.split_once(',').map_or(key, |(name, _)| name);
                        frames.push(LibertyFrame {
                            name: Some(name),
                            list,
                        });
                        if !list {
                            hits.push(LibertyHit::Group(name));
                        }
                        i = value + 1;
                    }
                    _ => {
                        hits.push(LibertyHit::Attribute {
                            name: key,
                            group: enclosing(&frames),
                            after: close,
                        });
                        i = value;
                    }
                }
            }
            b'{' => {
                let name = frames.last().filter(|f| f.list).and_then(|f| f.name);
                if let Some(name) = name {
                    hits.push(LibertyHit::Group(name));
                }
                frames.push(LibertyFrame { name, list: false });
                i += 1;
            }
            b'[' => {
                frames.push(LibertyFrame {
                    name: None,
                    list: true,
                });
                i += 1;
            }
            b'}' | b']' => {
                frames.pop();
                i += 1;
            }
            c if is_ident_char(c) => {
                let end = word_end(b, i);
                let name = &text[i..end];
                let after = skip_ws(b, end);
                match at(after) {
                    Some(b'(') => {
                        let close = paren_end(b, after);
                        let brace = skip_ws(b, close);
                        if at(brace) == Some(b'{') {
                            hits.push(LibertyHit::Group(name));
                            frames.push(LibertyFrame {
                                name: Some(name),
                                list: false,
                            });
                            i = brace + 1;
                        } else {
                            i = close;
                        }
                    }
                    Some(b':') => {
                        hits.push(LibertyHit::Attribute {
                            name,
                            group: enclosing(&frames),
                            after: end,
                        });
                        i = after + 1;
                    }
                    _ => i = end,
                }
            }
            _ => i += 1,
        }
    }
    hits
}

pub fn scan_liberty(src: &str, census: &mut Census) {
    let text = strip_comments(src);
    census.hit("lib.files", 1);
    for hit in liberty_hits(&text) {
        match hit {
            LibertyHit::Group("timing") => census.hit("lib.timing", 1),
            LibertyHit::Attribute { name, after, .. }
                if matches!(name, "timing_type" | "timing_sense") =>
            {
                if let Some(value) = attribute_value(&text, after) {
                    census.hit(&format!("lib.{name}.{value}"), 1);
                }
            }
            LibertyHit::Attribute {
                name,
                group: Some(group),
                ..
            } if SCOPED_ATTRIBUTES.contains(&name) => {
                census.hit(&format!("lib.{name}.{group}"), 1);
            }
            _ => {}
        }
    }
}

pub fn scan_sdf(src: &str, census: &mut Census) {
    let text = strip_comments(src);
    let b = text.as_bytes();
    census.hit("sdf.files", 1);
    census.hit("sdf.mintypmax", count_mintypmax(&text));
    for i in 0..b.len() {
        if b[i] != b'(' {
            continue;
        }
        let start = skip_ws(b, i + 1);
        let mut j = start;
        while j < b.len() && (b[j].is_ascii_uppercase() || b[j].is_ascii_digit() || b[j] == b'_') {
            j += 1;
        }
        if j > start {
            census.hit(&format!("sdf.{}", &text[start..j]), 1);
        }
    }
}

fn dynamic_label(id: &str) -> (String, String) {
    if let Some(rest) = id.strip_prefix("lib.") {
        if let Some((attr, value)) = rest.split_once('.') {
            if SCOPED_ATTRIBUTES.contains(&attr) {
                return (
                    format!("`{attr}` in `{value}()` groups"),
                    format!("Liberty `{value}()` group"),
                );
            }
            return (
                format!("`{attr}` = `{value}`"),
                "Liberty `timing()` group".to_string(),
            );
        }
    }
    if let Some(rest) = id.strip_prefix("sdf.") {
        return (format!("`{rest}`"), "SDF 3.0 ch. 3, 4".to_string());
    }
    (id.to_string(), "-".to_string())
}

fn dynamic_rank(id: &str) -> u8 {
    match id
        .strip_prefix("lib.")
        .and_then(|rest| rest.split_once('.'))
    {
        Some((attr, _)) if SCOPED_ATTRIBUTES.contains(&attr) => 0,
        Some(_) => 1,
        None => 2,
    }
}

fn dynamic_group(id: &str) -> Option<Group> {
    if id.starts_with("lib.") {
        Some(Group::Liberty)
    } else if id.starts_with("sdf.") {
        Some(Group::Annotation)
    } else {
        None
    }
}

fn cell(id: &str, census: &Census) -> String {
    let n = census.get(id);
    if id.ends_with(".files") || n == 0 {
        return n.to_string();
    }
    let files = census.files_with.get(id).copied().unwrap_or(0);
    if files <= 1 {
        format!("{n} (1 file)")
    } else {
        format!("{n} ({files} files)")
    }
}

pub fn render_row(label: &str, reference: &str, id: &str, libs: &[(String, Census)]) -> String {
    let mut line = format!("| {label} | {reference} |");
    for (_, census) in libs {
        line.push_str(&format!(" {} |", cell(id, census)));
    }
    line.push('\n');
    line
}

pub fn render_table(libs: &[(String, Census)]) -> String {
    let mut out = String::new();
    out.push_str("| Construct | Reference |");
    for (label, _) in libs {
        out.push_str(&format!(" {label} |"));
    }
    out.push('\n');
    out.push_str("|---|---|");
    for _ in libs {
        out.push_str("---:|");
    }
    out.push('\n');
    let mut dynamic: Vec<String> = libs
        .iter()
        .flat_map(|(_, census)| census.occurrences.keys().cloned())
        .filter(|id| dynamic_group(id).is_some() && !CONSTRUCTS.iter().any(|c| c.id == id))
        .collect();
    dynamic.sort_by_key(|id| (dynamic_rank(id), id.clone()));
    dynamic.dedup();
    for group in GROUP_ORDER {
        let mut line = format!("| **{}** | |", group.title());
        for _ in libs {
            line.push_str(" |");
        }
        out.push_str(&line);
        out.push('\n');
        for c in CONSTRUCTS.iter().filter(|c| c.group == *group) {
            out.push_str(&render_row(c.label, c.reference, c.id, libs));
        }
        for id in dynamic
            .iter()
            .filter(|id| dynamic_group(id) == Some(*group))
        {
            let (label, reference) = dynamic_label(id);
            out.push_str(&render_row(&label, &reference, id, libs));
        }
    }
    out
}

pub fn extract_table(doc: &str) -> Option<&str> {
    let begin = doc.find(TABLE_BEGIN)? + TABLE_BEGIN.len();
    let end = doc[begin..].find(TABLE_END)? + begin;
    Some(doc[begin..end].trim_matches('\n'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE_V: &str = r#"
`timescale 1ns/1ps
// comment with => $setup specify
/* block $hold */
module demo (input a, b, clk, output y /* => */);
  supply1 vdd;
  wire (supply1) #1 p;
  assign #2 w = a & b;
  and #3 g1 (n1, a, b);
  bufif0 (strong0, weak1) #4 t1 (y, n1, b);
  pullup (p);
  reg notifier;
  specify
    specparam t_r = 1:2:3;
    if (b) (a => y) = (t_r, 2:3:4);
    ifnone (a => y) = 1;
    (b +=> y) = (1, 2);
    (posedge clk => (y : a)) = (1:2:3, 4:5:6);
    (negedge clk *> (y -: 1'b0)) = 0;
    (clk, a *> y) = (1, 2, 3);
    specparam PATHPULSE$a$y = (1, 2);
    pulsestyle_ondetect y;
    showcancelled y;
    $setuphold (posedge clk, posedge a, 1:2:3, 4:5:6, notifier,,, delayed_clk, delayed_a);
    $width (posedge clk &&& en, 1.0, 0, notifier);
    $period (negedge clk, 2);
  endspecify
  initial $sdf_annotate("demo.sdf");
endmodule
primitive dff_udp (q, clk, d, notifier);
  output q; reg q;
  input clk, d, notifier;
  table
    (01) 0 : ? : 0 ;
    r ? ? : ? : - ;
  endtable
endprimitive
"#;

    fn census_of(src: &str, kind: Kind) -> Census {
        let mut census = Census::default();
        scan_source(src, kind, &mut census);
        census
    }

    #[test]
    fn strip_comments_keeps_strings_and_lines() {
        let out = strip_comments("a // x => y\nb /* p\n q */ c \"s // t\" d");
        assert_eq!(out, "a          \nb     \n      c \"s // t\" d");
    }

    #[test]
    fn or_in_event_control_is_not_a_gate() {
        let src = "module m (input clk, d, rst, output reg q);\n  always @(posedge clk or negedge rst) q <= d;\n  always @(a or b[3] or (c)) q <= d;\nendmodule";
        assert_eq!(census_of(src, Kind::Verilog).get("v.gate"), 0);
        let gates = "or g1 (y, a, b); or (y, a, b); and #3 (strong0, weak1) x[1:0] (y, a, b); nor (strong0, weak1) #2 (y, a, b);";
        assert_eq!(census_of(gates, Kind::Verilog).get("v.gate"), 4);
    }

    #[test]
    fn timing_check_arguments_use_the_standard_positions() {
        let v = |s: &str, id: &str| census_of(s, Kind::Verilog).get(id);
        // delayed data only: argument 8
        let d = "module m; specify $setuphold (posedge clk, posedge d, 1, 1, notif,,,, delayed_d); endspecify endmodule";
        assert_eq!(v(d, "v.delayed_sig"), 1);
        assert_eq!(v(d, "v.notifier"), 1);
        // timecheck_cond only: no delayed signal
        let c = "module m; specify $setuphold (posedge clk, posedge d, 1, 1, notif,, en, ); endspecify endmodule";
        assert_eq!(v(c, "v.delayed_sig"), 0);
        // $timeskew has one limit, so its notifier is argument 3
        let t =
            "module m; specify $timeskew (posedge clk, posedge d, 1, notif); endspecify endmodule";
        assert_eq!(v(t, "v.notifier"), 1);
    }

    #[test]
    fn count_keyword_respects_identifier_boundaries() {
        assert_eq!(count_keyword("$setup $setuphold setup", "$setup"), 1);
        assert_eq!(count_keyword("module endmodule modules", "module"), 1);
    }

    #[test]
    fn verilog_fixture_counts_each_construct() {
        let c = census_of(FIXTURE_V, Kind::Verilog);
        for (id, want) in [
            ("v.files", 1),
            ("v.modules", 1),
            ("v.specify", 1),
            ("v.specparam", 2),
            ("v.path", 6),
            ("v.path_parallel", 4),
            ("v.path_full", 2),
            ("v.path_edge", 2),
            ("v.path_datasrc", 2),
            ("v.path_polarity", 2),
            ("v.path_if", 1),
            ("v.ifnone", 1),
            ("v.delay_1", 2),
            ("v.delay_2", 3),
            ("v.delay_3", 1),
            ("v.mintypmax", 2),
            ("v.pathpulse", 1),
            ("v.pulsestyle", 1),
            ("v.showcancelled", 1),
            ("v.setuphold", 1),
            ("v.width", 1),
            ("v.period", 1),
            ("v.notifier", 2),
            ("v.delayed_sig", 1),
            ("v.cond_event", 1),
            ("v.gate", 2),
            ("v.gate_delay", 2),
            ("v.switch", 0),
            ("v.pull", 1),
            ("v.strength", 2),
            ("v.assign_delay", 1),
            ("v.net_delay", 1),
            ("v.supply", 2),
            ("v.udp", 1),
            ("v.udp_edge", 1),
            ("v.sdf_annotate", 1),
            ("v.edge_spec", 0),
        ] {
            assert_eq!(c.get(id), want, "{id}");
        }
    }

    #[test]
    fn comments_are_not_counted() {
        let c = census_of(
            "// (a => b) = 1; $setup(x, y, 1)\nmodule m; endmodule\n",
            Kind::Verilog,
        );
        assert_eq!(c.get("v.path"), 0);
        assert_eq!(c.get("v.setup"), 0);
        assert_eq!(c.get("v.modules"), 1);
    }

    #[test]
    fn behavioural_if_is_not_a_state_dependent_path() {
        let c = census_of(
            "module m; always @(*) if (a) y = b; endmodule",
            Kind::Verilog,
        );
        assert_eq!(c.get("v.path_if"), 0);
    }

    const FIXTURE_LIB: &str = r#"
library (demo) {
  /* timing () { related_pin : "A"; when : "x"; } */
  cell (inv) {
    function : "(A) { when } related_pin";
    leakage_power () { related_pin : "A"; when : "!A"; value : "1"; }
    leakage_power () { when : "A"; value : "2"; }
    pin (A) { direction : input;
      internal_power () { related_pin : "Y"; when : "!Y";
        fall_power (scalar) { values ("1"); } }
    }
    pin (Y) { direction : output; three_state : "EN";
      timing () { related_pin : "A"; timing_sense : negative_unate;
                   when : "!EN"; cell_rise (scalar) { values ("1"); } }
      timing () { related_pin : "A"; timing_type : setup_rising; }
      internal_power () { related_pin : "A"; when : "A";
        rise_power (scalar) { values ("1"); } }
    }
  }
}
"#;

    const FIXTURE_LIB_JSON: &str = r#"
{ "area": 1.0,
  "leakage_power": [ { "value": 0.1, "when": "!A1" }, { "value": 0.2, "when": "A1" } ],
  "pin,A": { "direction": "input", "function": "(A1) { when } related_pin",
    "internal_power": [ { "related_pin": "Y", "when": "!Y",
      "fall_power,pwr_tin": { "values": [ [ 1 ] ] } } ] },
  "pin,Y": { "three_state": "EN", "direction": "output",
    "timing": [ { "related_pin": "A", "timing_sense": "positive_unate" },
                { "related_pin": "B", "when": "!EN",
                  "cell_rise,del_1_7_7": { "values": [ [ 1 ] ] } } ],
    "internal_power": [ { "related_pin": "A", "when": "A" } ] }
}
"#;

    fn assert_occurrences(c: &Census, want: &[(&str, u64)]) {
        let want: BTreeMap<String, u64> = want.iter().map(|(id, n)| (id.to_string(), *n)).collect();
        assert_eq!(c.occurrences, want);
    }

    #[test]
    fn liberty_fixture_attributes_each_hit_to_its_group() {
        assert_occurrences(
            &census_of(FIXTURE_LIB, Kind::Liberty),
            &[
                ("lib.files", 1),
                ("lib.timing", 2),
                ("lib.related_pin.timing", 2),
                ("lib.related_pin.internal_power", 2),
                ("lib.related_pin.leakage_power", 1),
                ("lib.when.timing", 1),
                ("lib.when.internal_power", 2),
                ("lib.when.leakage_power", 2),
                ("lib.three_state.pin", 1),
                ("lib.timing_sense.negative_unate", 1),
                ("lib.timing_type.setup_rising", 1),
            ],
        );
    }

    #[test]
    fn json_fixture_attributes_each_hit_to_its_group() {
        assert_occurrences(
            &census_of(FIXTURE_LIB_JSON, Kind::Liberty),
            &[
                ("lib.files", 1),
                ("lib.timing", 2),
                ("lib.related_pin.timing", 2),
                ("lib.related_pin.internal_power", 2),
                ("lib.when.timing", 1),
                ("lib.when.internal_power", 2),
                ("lib.when.leakage_power", 2),
                ("lib.three_state.pin", 1),
                ("lib.timing_sense.positive_unate", 1),
            ],
        );
    }

    #[test]
    fn liberty_hits_name_the_enclosing_group() {
        let src = r#"
when : "top";
library (demo) {
  pin (A[3:0]) { three_state : "EN"; }
  cell (x) { area : 1; related_pin : "A"; values (1); }
  bundle (a, b) { timing () { related_pin : "B"; when : "!(A[0])"; } }
}
"#;
        let shape: Vec<String> = liberty_hits(&strip_comments(src))
            .into_iter()
            .map(|hit| match hit {
                LibertyHit::Group(name) => format!("{name} () {{"),
                LibertyHit::Attribute { name, group, .. } => {
                    format!("{name} in {}", group.unwrap_or("no group"))
                }
            })
            .collect();
        assert_eq!(
            shape,
            [
                "when in no group",
                "library () {",
                "pin () {",
                "three_state in pin",
                "cell () {",
                "area in cell",
                "related_pin in cell",
                "bundle () {",
                "timing () {",
                "related_pin in timing",
                "when in timing",
            ]
        );
    }

    #[test]
    fn table_renders_scoped_liberty_rows_before_the_remainder() {
        let a = census_of(FIXTURE_LIB, Kind::Liberty);
        let b = Census::default();
        let table = render_table(&[("lib-a".to_string(), a), ("lib-b".to_string(), b)]);
        let lines: Vec<&str> = table.lines().collect();
        let row = |label: &str| {
            lines
                .iter()
                .position(|l| l.starts_with(&format!("| {label} |")))
                .unwrap_or_else(|| panic!("no {label} row"))
        };
        assert_eq!(
            lines[row("`when` in `timing()` groups")],
            "| `when` in `timing()` groups | Liberty `timing()` group | 1 (1 file) | 0 |"
        );
        assert_eq!(
            lines[row("`three_state` in `pin()` groups")],
            "| `three_state` in `pin()` groups | Liberty `pin()` group | 1 (1 file) | 0 |"
        );
        assert_eq!(
            lines[row("`when` in `leakage_power()` groups")],
            "| `when` in `leakage_power()` groups | Liberty `leakage_power()` group | 2 (1 file) | 0 |"
        );
        assert!(row("`timing()` groups") < row("`when` in `timing()` groups"));
        assert!(row("`when` in `timing()` groups") < row("`when` in `leakage_power()` groups"));
        assert!(row("`when` in `leakage_power()` groups") < row("`timing_type` = `setup_rising`"));
    }

    #[test]
    fn sdf_fixture_counts_keywords_and_triples() {
        let src = r#"
(DELAYFILE
  (SDFVERSION "3.0") ; header
  (CELL (CELLTYPE "dff") (INSTANCE top/u1)
    (DELAY (ABSOLUTE
      (COND en (IOPATH CLK Q (1:2:3) (4:5:6)))
      (INTERCONNECT a b (0.1))))
    (TIMINGCHECK (SETUPHOLD D CLK (1) (2)))
    (TIMINGENV (PATHCONSTRAINT a b (3))))))
"#;
        let c = census_of(src, Kind::Sdf);
        for (id, want) in [
            ("sdf.files", 1),
            ("sdf.DELAYFILE", 1),
            ("sdf.ABSOLUTE", 1),
            ("sdf.IOPATH", 1),
            ("sdf.COND", 1),
            ("sdf.INTERCONNECT", 1),
            ("sdf.TIMINGCHECK", 1),
            ("sdf.SETUPHOLD", 1),
            ("sdf.mintypmax", 2),
            ("sdf.INCREMENT", 0),
        ] {
            assert_eq!(c.get(id), want, "{id}");
        }
    }

    #[test]
    fn scan_path_aggregates_files_and_walks_directories() {
        let dir = std::env::temp_dir().join(format!("timing-census-test-{}", std::process::id()));
        let sub = dir.join("sub");
        fs::create_dir_all(&sub).unwrap();
        fs::write(
            dir.join("a.v"),
            "module a; specify (x => y) = 1; endspecify endmodule",
        )
        .unwrap();
        fs::write(
            sub.join("b.v"),
            "module b; specify (x => y) = 1; endspecify endmodule",
        )
        .unwrap();
        fs::write(sub.join("ignore.txt"), FIXTURE_V).unwrap();
        let c = scan_path(&dir).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(c.get("v.files"), 2);
        assert_eq!(c.get("v.path"), 2);
        assert_eq!(c.files_with["v.path"], 2);
        assert_eq!(c.files_with.get("v.setuphold"), None);
    }

    #[test]
    fn table_renders_counts_and_file_counts() {
        let a = census_of(FIXTURE_V, Kind::Verilog);
        let b = Census::default();
        let table = render_table(&[("lib-a".to_string(), a), ("lib-b".to_string(), b)]);
        assert!(table.starts_with("| Construct | Reference | lib-a | lib-b |\n"));
        assert!(table.contains(
            "| **Specify blocks and module paths (IEEE 1364-2001 clause 14)** | | | |\n"
        ));
        assert!(table.contains("| `$setuphold` | 1364-2001 §15.2.3 | 1 (1 file) | 0 |\n"));
        assert!(table.contains("| SDF files scanned | - | 0 | 0 |\n"));
        assert!(table.lines().all(|l| l.ends_with('|')));
    }

    #[test]
    fn extract_table_reads_between_markers() {
        let doc = format!("intro\n{TABLE_BEGIN}\n| a |\n{TABLE_END}\noutro");
        assert_eq!(extract_table(&doc), Some("| a |"));
        assert_eq!(extract_table("no markers"), None);
    }
}
