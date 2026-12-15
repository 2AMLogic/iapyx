use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn parse_spec(arg: &str) -> Option<(String, PathBuf, Option<timing_census::Kind>, Option<String>)> {
    let (label, rest) = arg.split_once('=')?;
    let (path, filter) = match rest.split_once('@') {
        Some((path, filter)) => (path, Some(filter)),
        None => (rest, None),
    };
    let (kind, suffix) = match filter {
        Some(filter) => match filter.split_once(':') {
            Some((kind, suffix)) => (Some(parse_kind(kind)?), Some(suffix.to_string())),
            None => (Some(parse_kind(filter)?), None),
        },
        None => (None, None),
    };
    Some((label.to_string(), PathBuf::from(path), kind, suffix))
}

fn parse_kind(kind: &str) -> Option<timing_census::Kind> {
    match kind {
        "v" => Some(timing_census::Kind::Verilog),
        "lib" => Some(timing_census::Kind::Liberty),
        "sdf" => Some(timing_census::Kind::Sdf),
        _ => None,
    }
}

fn usage() -> ExitCode {
    eprintln!("usage: timing-census recorded <root>");
    eprintln!("       timing-census table <label>=<path>[@v|lib|sdf[:suffix]]...");
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let scanned = match args.as_slice() {
        [mode, root] if mode == "recorded" => timing_census::recorded_census(Path::new(root))
            .map_err(|e| eprintln!("timing-census: {e}")),
        [mode, specs @ ..] if mode == "table" => {
            let mut labels = Vec::new();
            let mut censuses: Vec<timing_census::Census> = Vec::new();
            for spec in specs {
                match parse_spec(spec) {
                    Some((label, path, kind, suffix)) => {
                        let scanned =
                            timing_census::scan_selected_files(&path, kind, suffix.as_deref());
                        let scanned = match scanned {
                            Ok(scanned) => scanned,
                            Err(e) => {
                                eprintln!("timing-census: {e}");
                                return ExitCode::FAILURE;
                            }
                        };
                        let i = match labels.iter().position(|l| *l == label) {
                            Some(i) => i,
                            None => {
                                labels.push(label);
                                censuses.push(timing_census::Census::default());
                                labels.len() - 1
                            }
                        };
                        for (_, one) in scanned {
                            censuses[i].absorb(one);
                        }
                    }
                    None => return usage(),
                }
            }
            Ok(labels.into_iter().zip(censuses).collect())
        }
        _ => return usage(),
    };
    match scanned {
        Ok(scanned) => {
            print!("{}", timing_census::render_table(&scanned));
            ExitCode::SUCCESS
        }
        Err(()) => ExitCode::FAILURE,
    }
}
