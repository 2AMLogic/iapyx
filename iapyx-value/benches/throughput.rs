//! Throughput of wide bitwise and arithmetic operators.
//!
//! Run with `cargo bench -p iapyx-value --bench throughput`. Every figure is
//! single-threaded, on one core, and printed with the machine so a recorded
//! number carries its context.

use std::hint::black_box;
use std::time::Instant;

use iapyx_value::{Sign, Vec2, Vec4};

fn gib_per_second(bits: usize, iterations: usize, elapsed: std::time::Duration) -> f64 {
    let total = bits as f64 * iterations as f64;
    total / elapsed.as_secs_f64() / 1e9
}

fn time<F: FnMut()>(bits: usize, mut f: F) -> f64 {
    // Warm up, then scale the iteration count until the run takes about 50 ms.
    for _ in 0..3 {
        f();
    }
    let mut iterations = 1usize;
    loop {
        let start = Instant::now();
        for _ in 0..iterations {
            f();
        }
        let elapsed = start.elapsed();
        if elapsed.as_millis() >= 50 {
            return gib_per_second(bits, iterations, elapsed);
        }
        iterations = iterations.saturating_mul(2).max(1) + 1;
    }
}

fn pattern(width: u32, seed: u64, unknown: bool) -> Vec4 {
    let mut x = seed | 1;
    let lanes = (width as usize).div_ceil(64);
    let mut a = Vec::new();
    let mut b = Vec::new();
    for _ in 0..lanes {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let lo = x;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let hi = x;
        if unknown {
            a.push(lo | hi);
            b.push(lo | !hi);
        } else {
            a.push(!lo);
            b.push(lo);
        }
    }
    Vec4::from_planes(width, &a, &b)
}

fn main() {
    let cpu = std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|t| {
            t.lines()
                .find(|l| l.starts_with("model name"))
                .map(|l| l.split(':').nth(1).unwrap_or("").trim().to_string())
        })
        .unwrap_or_else(|| "unknown".to_string());
    println!("CPU: {cpu}");
    println!("threads: 1");
    println!("compiler: {}", rustc_version());
    println!();
    println!(
        "{:>8} {:>5} {:>12} {:>12} {:>12} {:>12} {:>12} {:>12}",
        "bits", "x/z", "and", "or", "xor", "add", "mul", "shr>>3"
    );
    println!(
        "{:>8} {:>5} {:>12} {:>12} {:>12} {:>12} {:>12} {:>12}",
        "", "", "Gbit/s", "Gbit/s", "Gbit/s", "Gbit/s", "Gbit/s", "Gbit/s"
    );
    for &width in &[64usize, 512, 4096, 65536] {
        for &unknown in &[false, true] {
            let a = pattern(width as u32, 0x9e3779b9, unknown);
            let b = pattern(width as u32, 0x510e527f, unknown);
            let w = width as u32;
            let amount = Vec4::from_u64(8, 3);
            let and = time(width, || {
                black_box(a.and(black_box(&b), black_box(w), Sign::Unsigned));
            });
            let or = time(width, || {
                black_box(a.or(black_box(&b), black_box(w), Sign::Unsigned));
            });
            let xor = time(width, || {
                black_box(a.xor(black_box(&b), black_box(w), Sign::Unsigned));
            });
            let add = time(width, || {
                black_box(a.add(black_box(&b), black_box(w), Sign::Unsigned));
            });
            let mul = time(width, || {
                black_box(a.mul(black_box(&b), black_box(w), Sign::Unsigned));
            });
            let shr = time(width, || {
                black_box(a.shr_arithmetic(black_box(&amount), black_box(w), Sign::Signed));
            });
            println!("{width:>8} {:>5} {and:>12.1} {or:>12.1} {xor:>12.1} {add:>12.1} {mul:>12.1} {shr:>12.1}", if unknown { "yes" } else { "no" });
        }
    }
    println!();
    println!("two-state fast path (Vec2)");
    println!("{:>8} {:>12} {:>12} {:>12}", "bits", "and", "add", "mul");
    for &width in &[64usize, 4096, 65536] {
        let a = Vec2::from_vec4(&pattern(width as u32, 0x9e3779b9, false)).unwrap();
        let b = Vec2::from_vec4(&pattern(width as u32, 0x510e527f, false)).unwrap();
        let w = width as u32;
        let and = time(width, || {
            black_box(a.and(black_box(&b), black_box(w), Sign::Unsigned));
        });
        let add = time(width, || {
            black_box(a.add(black_box(&b), black_box(w), Sign::Unsigned));
        });
        let mul = time(width, || {
            black_box(a.mul(black_box(&b), black_box(w), Sign::Unsigned));
        });
        println!("{width:>8} {and:>12.1} {add:>12.1} {mul:>12.1}");
    }
}

fn rustc_version() -> String {
    std::process::Command::new("rustc")
        .arg("--version")
        .output()
        .ok()
        .map_or_else(
            || "unknown".to_string(),
            |o| String::from_utf8_lossy(&o.stdout).trim().to_string(),
        )
}
