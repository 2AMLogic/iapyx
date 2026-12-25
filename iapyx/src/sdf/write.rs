//! Prints the tables back as SDF.

use std::fmt::Write;

use super::*;

impl SdfFile {
    /// The tables as the text of an SDF file. Reading it gives the same
    /// tables apart from positions. A `TIMINGENV` section is not kept by the
    /// reader and so is not written.
    pub fn to_sdf(&self) -> String {
        let header = &self.header;
        let divider = header.divider.unwrap_or('.');
        let writer = Writer {
            divider,
            scale: header.timescale.unwrap_or_default().exponent(),
        };
        let mut out = String::from("(DELAYFILE\n");
        let quoted = |out: &mut String, name: &str, value: &Option<String>| {
            if let Some(value) = value {
                let _ = writeln!(out, "  ({name} \"{value}\")");
            }
        };
        let plain = |out: &mut String, name: &str, value: &Option<String>| {
            if let Some(value) = value {
                let _ = writeln!(out, "  ({name} {value})");
            }
        };
        quoted(&mut out, "SDFVERSION", &header.sdf_version);
        quoted(&mut out, "DESIGN", &header.design);
        quoted(&mut out, "DATE", &header.date);
        quoted(&mut out, "VENDOR", &header.vendor);
        quoted(&mut out, "PROGRAM", &header.program);
        quoted(&mut out, "VERSION", &header.program_version);
        plain(&mut out, "DIVIDER", &header.divider.map(String::from));
        plain(&mut out, "VOLTAGE", &header.voltage);
        quoted(&mut out, "PROCESS", &header.process);
        plain(&mut out, "TEMPERATURE", &header.temperature);
        if let Some(Timescale { magnitude, unit }) = header.timescale {
            let unit = match unit {
                TimeUnit::Us => "us",
                TimeUnit::Ns => "ns",
                TimeUnit::Ps => "ps",
            };
            let _ = writeln!(out, "  (TIMESCALE {magnitude}{unit})");
        }
        for cell in &self.cells {
            writer.cell(&mut out, cell);
        }
        out.push_str(")\n");
        out
    }
}

struct Writer {
    divider: char,
    scale: u32,
}

/// `value / 10^scale` as an exact decimal.
fn decimal(value: i64, scale: u32) -> String {
    let unit = 10u64.pow(scale);
    let magnitude = value.unsigned_abs();
    let sign = if value < 0 { "-" } else { "" };
    let (whole, part) = (magnitude / unit, magnitude % unit);
    if part == 0 {
        return format!("{sign}{whole}");
    }
    let part = format!("{part:0width$}", width = scale as usize);
    format!("{sign}{whole}.{}", part.trim_end_matches('0'))
}

/// A name with every character that is not a word character escaped.
fn escaped(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if !(c.is_ascii_alphanumeric() || c == '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A value in its parentheses.
fn value(value: Value, scale: u32) -> String {
    match value {
        Value::Empty => "()".to_string(),
        Value::Single(v) => format!("({})", decimal(v, scale)),
        Value::Triple(members) => {
            let [min, typ, max] = members.map(|m| m.map_or(String::new(), |v| decimal(v, scale)));
            format!("({min}:{typ}:{max})")
        }
    }
}

fn condition(keyword: &str, condition: &Condition) -> String {
    let label = condition
        .label
        .as_ref()
        .map_or(String::new(), |label| format!(" \"{label}\""));
    format!("{keyword}{label} {}", condition.text)
}

impl Writer {
    fn path(&self, path: &Path) -> String {
        let mut out = String::new();
        for (index, segment) in path.0.iter().enumerate() {
            if index > 0 {
                out.push(self.divider);
            }
            out.push_str(&escaped(&segment.name));
            match segment.select {
                None => {}
                Some(Select::Bit(bit)) => {
                    let _ = write!(out, "[{bit}]");
                }
                Some(Select::Range(left, right)) => {
                    let _ = write!(out, "[{left}:{right}]");
                }
            }
        }
        out
    }

    fn port(&self, spec: &PortSpec) -> String {
        let port = self.path(&spec.port);
        match spec.edge {
            None => port,
            Some(edge) => {
                let name = Edge::ALL
                    .iter()
                    .find(|(_, e)| *e == edge)
                    .map_or("", |(n, _)| n);
                format!("({name} {port})")
            }
        }
    }

    fn check_port(&self, port: &CheckPort) -> String {
        match &port.condition {
            None => self.port(&port.port),
            Some(c) => format!("({} {})", condition("COND", c), self.port(&port.port)),
        }
    }

    fn values(&self, values: &[DelayValue]) -> String {
        let one = |v: Value| value(v, self.scale);
        values
            .iter()
            .map(|v| match *v {
                DelayValue::Delay(d) => format!(" {}", one(d)),
                DelayValue::Pulse(d, p) => format!(" ({} {})", one(d), one(p)),
                DelayValue::RejectError(d, r, e) => {
                    format!(" ({} {} {})", one(d), one(r), one(e))
                }
            })
            .collect()
    }

    fn cell(&self, out: &mut String, cell: &Cell) {
        let instance = match &cell.instance {
            Instance::Here => String::new(),
            Instance::Wildcard => " *".to_string(),
            Instance::Path(path) => format!(" {}", self.path(path)),
        };
        let _ = writeln!(
            out,
            "  (CELL\n    (CELLTYPE \"{}\")\n    (INSTANCE{instance})",
            cell.cell_type
        );
        if !cell.delays.is_empty() {
            out.push_str("    (DELAY\n");
            // The open ABSOLUTE or INCREMENT list.
            let mut open = None;
            for entry in &cell.delays {
                let mode = match entry.kind {
                    DelayKind::Define { mode, .. } => Some(mode),
                    _ => None,
                };
                if mode != open {
                    if open.is_some() {
                        out.push_str("      )\n");
                    }
                    match mode {
                        Some(DelayMode::Absolute) => out.push_str("      (ABSOLUTE\n"),
                        Some(DelayMode::Increment) => out.push_str("      (INCREMENT\n"),
                        None => {}
                    }
                    open = mode;
                }
                self.delay(out, &entry.kind);
            }
            if open.is_some() {
                out.push_str("      )\n");
            }
            out.push_str("    )\n");
        }
        if !cell.checks.is_empty() {
            out.push_str("    (TIMINGCHECK\n");
            for check in &cell.checks {
                self.check(out, &check.kind);
            }
            out.push_str("    )\n");
        }
        if !cell.labels.is_empty() {
            self.labels(out, &cell.labels);
        }
        out.push_str("  )\n");
    }

    fn labels(&self, out: &mut String, labels: &[Label]) {
        out.push_str("    (LABEL\n");
        for run in labels.chunk_by(|a, b| a.mode == b.mode) {
            out.push_str(match run[0].mode {
                DelayMode::Absolute => "      (ABSOLUTE\n",
                DelayMode::Increment => "      (INCREMENT\n",
            });
            for label in run {
                let _ = writeln!(
                    out,
                    "        ({}{})",
                    escaped(&label.name),
                    self.values(&label.values)
                );
            }
            out.push_str("      )\n");
        }
        out.push_str("    )\n");
    }

    fn delay(&self, out: &mut String, kind: &DelayKind) {
        match kind {
            DelayKind::PathPulse(pulse) => self.pulse(out, "PATHPULSE", pulse, self.scale),
            DelayKind::PathPulsePercent(pulse) => self.pulse(out, "PATHPULSEPERCENT", pulse, 15),
            DelayKind::Define { delay, .. } => {
                let text = match delay {
                    DelayDef::Iopath {
                        condition: guard,
                        input,
                        output,
                        ignored_retain,
                        values,
                    } => {
                        let retain: String = ignored_retain
                            .iter()
                            .map(|list| format!(" (RETAIN{})", self.values(list)))
                            .collect();
                        let path = format!(
                            "(IOPATH {} {}{retain}{})",
                            self.port(input),
                            self.path(output),
                            self.values(values)
                        );
                        match guard {
                            PathCondition::None => path,
                            PathCondition::Cond(c) => {
                                format!("({} {path})", condition("COND", c))
                            }
                            PathCondition::CondElse => format!("(CONDELSE {path})"),
                        }
                    }
                    DelayDef::Port { port, values } => {
                        format!("(PORT {}{})", self.path(port), self.values(values))
                    }
                    DelayDef::Interconnect {
                        source,
                        load,
                        values,
                    } => format!(
                        "(INTERCONNECT {} {}{})",
                        self.path(source),
                        self.path(load),
                        self.values(values)
                    ),
                    DelayDef::NetDelay { net, values } => {
                        format!("(NETDELAY {}{})", self.path(net), self.values(values))
                    }
                    DelayDef::Device { port, values } => {
                        let port = port
                            .as_ref()
                            .map_or(String::new(), |p| format!(" {}", self.path(p)));
                        format!("(DEVICE{port}{})", self.values(values))
                    }
                };
                let _ = writeln!(out, "        {text}");
            }
        }
    }

    fn pulse(&self, out: &mut String, keyword: &str, pulse: &PathPulse, scale: u32) {
        let path = pulse
            .path
            .as_ref()
            .map_or(String::new(), |(input, output)| {
                format!(" {} {}", self.path(input), self.path(output))
            });
        let error = pulse
            .error
            .map_or(String::new(), |e| format!(" {}", value(e, scale)));
        let _ = writeln!(
            out,
            "      ({keyword}{path} {}{error})",
            value(pulse.reject, scale)
        );
    }

    fn check(&self, out: &mut String, kind: &CheckKind) {
        let v = |limit: Value| value(limit, self.scale);
        let events = |stamp: &Option<Condition>, check: &Option<Condition>| {
            let mut out = String::new();
            for (keyword, c) in [("SCOND", stamp), ("CCOND", check)] {
                if let Some(c) = c {
                    let _ = write!(out, " ({})", condition(keyword, c));
                }
            }
            out
        };
        let pair =
            |a: &CheckPort, b: &CheckPort| format!("{} {}", self.check_port(a), self.check_port(b));
        let text = match kind {
            CheckKind::Setup {
                data,
                reference,
                limit,
            } => format!("SETUP {} {}", pair(data, reference), v(*limit)),
            CheckKind::Hold {
                data,
                reference,
                limit,
            } => format!("HOLD {} {}", pair(data, reference), v(*limit)),
            CheckKind::SetupHold {
                data,
                reference,
                setup,
                hold,
                stamp,
                check,
            } => format!(
                "SETUPHOLD {} {} {}{}",
                pair(data, reference),
                v(*setup),
                v(*hold),
                events(stamp, check)
            ),
            CheckKind::Recovery {
                control,
                reference,
                limit,
            } => format!("RECOVERY {} {}", pair(control, reference), v(*limit)),
            CheckKind::Removal {
                control,
                reference,
                limit,
            } => format!("REMOVAL {} {}", pair(control, reference), v(*limit)),
            CheckKind::Recrem {
                control,
                reference,
                recovery,
                removal,
                stamp,
                check,
            } => format!(
                "RECREM {} {} {}{}",
                pair(control, reference),
                v(*recovery),
                v(*removal),
                events(stamp, check)
            ),
            CheckKind::Skew {
                stamp,
                check,
                limit,
            } => format!("SKEW {} {}", pair(stamp, check), v(*limit)),
            CheckKind::Width { port, limit } => {
                format!("WIDTH {} {}", self.check_port(port), v(*limit))
            }
            CheckKind::Period { port, limit } => {
                format!("PERIOD {} {}", self.check_port(port), v(*limit))
            }
            CheckKind::NoChange {
                control,
                data,
                setup,
                hold,
            } => format!(
                "NOCHANGE {} {} {}",
                pair(control, data),
                v(*setup),
                v(*hold)
            ),
        };
        let _ = writeln!(out, "      ({text})");
    }
}
