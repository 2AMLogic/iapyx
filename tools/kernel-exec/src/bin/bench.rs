#[cfg(any(feature = "jit", feature = "aot"))]
use kernel_exec_proto::Body;
use kernel_exec_proto::{Design, Engine, Lanes, Rng};
use std::time::{Duration, Instant};

struct Row {
    lanes: Lanes,
    processes: usize,
    backend: &'static str,
    build: Duration,
    detail: String,
    run: Duration,
    evaluations: u64,
}

#[cfg_attr(feature = "aot", allow(dead_code))]
enum Built {
    Interp(Engine),
    #[cfg(feature = "jit")]
    Jit(Box<kernel_exec_proto::jit::Jit>, Engine),
    #[cfg(feature = "aot")]
    Aot(
        Box<kernel_exec_proto::aot::Aot>,
        Engine,
        kernel_exec_proto::aot::AotTiming,
    ),
}

fn build(backend: &str, design: &Design, lanes: Lanes, state: &[u64]) -> (Built, Duration) {
    match backend {
        "interpreter" => {
            let (mut engine, t) = Engine::interpreter(design, lanes);
            engine.set_state(state);
            (Built::Interp(engine), t)
        }
        #[cfg(feature = "jit")]
        "jit" => {
            let (jit, t) = kernel_exec_proto::jit::compile(design, lanes).expect("jit");
            let bodies = jit.fns.iter().map(|&f| Body::Native(f)).collect();
            let mut engine = Engine::new(design, lanes);
            engine.set_state(state);
            engine.install(bodies);
            (Built::Jit(Box::new(jit), engine), t)
        }
        #[cfg(feature = "aot")]
        "aot" => {
            let (aot, t) = kernel_exec_proto::aot::compile(design, lanes).expect("aot");
            let bodies = aot.fns.iter().map(|&f| Body::Native(f)).collect();
            let mut engine = Engine::new(design, lanes);
            engine.set_state(state);
            engine.install(bodies);
            let total = t.emit + t.cc + t.load;
            (Built::Aot(Box::new(aot), engine, t), total)
        }
        other => panic!("unknown backend {other}"),
    }
}

fn engine(b: &mut Built) -> &mut Engine {
    match b {
        Built::Interp(e) => e,
        #[cfg(feature = "jit")]
        Built::Jit(_, e) => e,
        #[cfg(feature = "aot")]
        Built::Aot(_, e, _) => e,
    }
}

fn random_state(design: &Design, lanes: Lanes, rng: &mut Rng) -> Vec<u64> {
    let nwords = lanes.words(design.width);
    let mut s = vec![0u64; 2 * design.nvars * nwords];
    for var in 0..design.nvars {
        for plane in 0..2 {
            for w in 0..nwords {
                let i = (plane * design.nvars + var) * nwords + w;
                let v = rng.next_u64();
                let x = 0u64;
                s[i] = if var == 0 {
                    if plane == 0 {
                        0
                    } else {
                        v & kernel_exec_proto::mask(design.width)
                    }
                } else if plane == 0 {
                    x
                } else {
                    v
                };
            }
        }
    }
    s
}

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

fn ms(d: Duration) -> String {
    format!("{:.3}", d.as_secs_f64() * 1e3)
}

fn cpu_model() -> String {
    std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("model name"))
                .map(|l| l.split(':').nth(1).unwrap_or("").trim().to_string())
        })
        .unwrap_or_else(|| "unknown".to_string())
}

fn flag<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> T {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn list<T: std::str::FromStr + Clone>(args: &[String], name: &str, default: &[T]) -> Vec<T> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(|v| v.split(',').filter_map(|p| p.parse().ok()).collect())
        .unwrap_or_else(|| default.to_vec())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let processes: Vec<usize> = list(&args, "--processes", &[64, 1024, 16384]);
    let widths: Vec<usize> = list(&args, "--width", &[32]);
    let lane_sets: Vec<usize> = list(&args, "--lanes", &[1, 64]);
    let evaluations: u64 = flag(&args, "--evals", 20_000_000u64);
    let repeats: usize = flag(&args, "--repeats", 3usize);
    let backends: Vec<String> = {
        let mut b = vec!["interpreter".to_string()];
        if cfg!(feature = "jit") {
            b.push("jit".to_string());
        }
        if cfg!(feature = "aot") {
            b.push("aot".to_string());
        }
        b
    };
    let requested: Vec<String> = list(&args, "--backends", &backends);
    let backends: Vec<String> = backends
        .into_iter()
        .filter(|b| requested.contains(b))
        .collect();

    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    println!("cpu: {}", cpu_model());
    println!("logical cpus: {threads} (benchmark itself: 1 thread)");
    #[cfg(feature = "aot")]
    println!("cc: {} (-O2)", kernel_exec_proto::aot::cc_version());
    println!();

    let mut rows = Vec::new();
    for &lanes_n in &lane_sets {
        let lanes = if lanes_n == 1 {
            Lanes::One
        } else {
            Lanes::SixtyFour
        };
        for &width in &widths {
            for &p in &processes {
                let design = kernel_exec_proto::design(p, width, 42);
                let per_clock = design.processes.len() as u64;
                let cycles = (evaluations / per_clock).max(1);
                let mut rng = Rng::new(7);
                let state = random_state(&design, lanes, &mut rng);
                for backend in &backends {
                    let mut builds = Vec::new();
                    let mut runs = Vec::new();
                    let mut evaluations = 0u64;
                    #[cfg_attr(not(feature = "aot"), allow(unused_mut))]
                    let mut detail = String::new();
                    for _ in 0..repeats {
                        let (mut built, t) = build(backend, &design, lanes, &state);
                        builds.push(t);
                        let start = Instant::now();
                        engine(&mut built).run(cycles);
                        runs.push(start.elapsed());
                        evaluations = engine(&mut built).evaluations;
                        match &built {
                            #[cfg(feature = "aot")]
                            Built::Aot(_, _, t) => {
                                detail = format!(
                                    "emit {} ms, cc {} ms, load {} ms",
                                    ms(t.emit),
                                    ms(t.cc),
                                    ms(t.load)
                                );
                            }
                            _ => {}
                        }
                    }
                    let run = runs.into_iter().min().unwrap();
                    let evals = evaluations;
                    rows.push(Row {
                        lanes,
                        processes: p,
                        backend: match backend.as_str() {
                            "interpreter" => "interpreter",
                            #[cfg(feature = "jit")]
                            "jit" => "jit",
                            #[cfg(feature = "aot")]
                            "aot" => "aot",
                            _ => "interpreter",
                        },
                        build: median(builds),
                        detail,
                        run,
                        evaluations: evals,
                    });
                }
            }
        }
    }

    println!("| lanes | processes | backend | build (ms) | breakdown | run (ms) | ns/evaluation | million evaluations/s |");
    println!("|---:|---:|---|---:|---|---:|---:|---:|");
    for r in &rows {
        let ns = r.run.as_secs_f64() * 1e9 / r.evaluations as f64;
        println!(
            "| {} | {} | {} | {} | {} | {} | {:.2} | {:.1} |",
            r.lanes.count(),
            r.processes,
            r.backend,
            ms(r.build),
            r.detail,
            ms(r.run),
            ns,
            r.evaluations as f64 / r.run.as_secs_f64() / 1e6
        );
    }
}
