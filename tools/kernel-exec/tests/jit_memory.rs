//! A test binary of its own: it measures the mappings of the whole process,
//! which another JIT test running beside it would disturb.
#![cfg(all(feature = "jit", target_os = "linux"))]

use kernel_exec_proto::{jit, Engine, Lanes};

/// Bytes of executable memory with no file behind it.
fn anonymous_executable_bytes() -> usize {
    let maps = std::fs::read_to_string("/proc/self/maps").expect("maps");
    maps.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let range = fields.next()?;
            let perms = fields.next()?;
            let path = fields.nth(3);
            if !perms.contains('x') || path.is_some() {
                return None;
            }
            let (start, end) = range.split_once('-')?;
            let parse = |s| usize::from_str_radix(s, 16).ok();
            Some(parse(end)? - parse(start)?)
        })
        .sum()
}

#[test]
fn dropping_compiled_code_releases_its_pages() {
    let design = kernel_exec_proto::design(4, 5, 42);
    let compile = || jit::compile(&design, Lanes::One).expect("jit").0;
    let before = anonymous_executable_bytes();
    // The probe itself must see a live module.
    let live = compile();
    assert!(anonymous_executable_bytes() > before);
    drop(live);
    for _ in 0..8 {
        // Once through an engine, once without ever being handed over.
        let mut engine = Engine::native(&design, Lanes::One, compile().into_code()).unwrap();
        engine.run(1);
        drop(engine);
        drop(compile());
    }
    assert_eq!(anonymous_executable_bytes(), before);
}
