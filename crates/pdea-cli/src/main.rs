//! Report and benchmark the experimental packed layouts.
//!
//! The same source builds for the host and for wasm32-wasip1, so the two
//! timings measure one implementation.

use pdea_core::{Exact128E12, Exact128E8, Exact64E7, Exact64E8};
use std::env;
use std::hint::black_box;
use std::process::ExitCode;
use std::time::Instant;

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("about") => {
            println!("{}", about_line());
            ExitCode::SUCCESS
        }
        Some("bounds") => {
            bounds();
            ExitCode::SUCCESS
        }
        Some("digest") => {
            digest();
            ExitCode::SUCCESS
        }
        Some("selftest") => {
            let code = pdea_core::selftest();
            if code == 0 {
                println!("selftest ok");
                ExitCode::SUCCESS
            } else {
                eprintln!("selftest failed at step {code}");
                ExitCode::from(1)
            }
        }
        Some("bench") => {
            bench(parse_iters(&mut args));
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{}", about_line());
            eprintln!("usage: pdea about|bounds|digest|selftest|bench [--iters N]");
            ExitCode::from(2)
        }
    }
}

fn about_line() -> &'static str {
    if cfg!(target_arch = "wasm32") {
        "pdea 0.0.0 — experimental exact rational arithmetic; target=wasm32-wasip1"
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64", target_env = "musl")) {
        "pdea 0.0.0 — experimental exact rational arithmetic; PF=linux-amd64 VARIANT=musl"
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        "pdea 0.0.0 — experimental exact rational arithmetic; PF=linux-amd64"
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        "pdea 0.0.0 — experimental exact rational arithmetic; PF=linux-arm64"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "pdea 0.0.0 — experimental exact rational arithmetic; PF=macos-arm64"
    } else {
        "pdea 0.0.0 — experimental exact rational arithmetic; PF=unknown"
    }
}

fn parse_iters(args: &mut impl Iterator<Item = String>) -> u64 {
    let mut iters = 200_000u64;
    while let Some(arg) = args.next() {
        if arg == "--iters" {
            if let Some(text) = args.next() {
                if let Ok(value) = text.parse() {
                    iters = value;
                }
            }
        }
    }
    iters.max(1)
}

fn target_name() -> &'static str {
    if cfg!(target_arch = "wasm32") { "wasm32" } else { "native" }
}

fn bounds() {
    macro_rules! show {
        ($t:ty) => {{
            let layout = <$t>::layout();
            let mut max_dec = vec![0u8; 1600];
            let mut min_frac = vec![0u8; 64];
            let mut structural = vec![0u8; 80];
            let max_len = <$t>::write_max_decimal(&mut max_dec).expect("max decimal");
            let min_len = <$t>::write_min_fraction(&mut min_frac).expect("min fraction");
            let structural_len = <$t>::write_structural_count(&mut structural).expect("count");
            let (canonical, samples) = <$t>::sample_canonical(20_000, 0x51_7A_u64);
            println!("profile {}", <$t>::name());
            println!("  fields sign=1 exp={} len={} payload={}", layout.exp_bits, layout.len_bits, layout.payload_bits);
            println!("  exponent {}..={}", layout.exp_min, layout.exp_max);
            println!("  max_component_bits {} balanced_component_bits {}", layout.max_component_bits, layout.balanced_component_bits);
            println!("  MAX {}", String::from_utf8_lossy(&max_dec[..max_len]));
            println!("  MIN {}", String::from_utf8_lossy(&min_frac[..min_len]));
            println!("  structural_patterns {} canonical_sample {}/{}", String::from_utf8_lossy(&structural[..structural_len]), canonical, samples);
        }};
    }
    show!(Exact64E7);
    show!(Exact64E8);
    show!(Exact128E8);
    show!(Exact128E12);
}

fn digest() {
    macro_rules! one {
        ($t:ty) => {{
            let tenth = <$t>::from_ratio_i128(1, 10).unwrap();
            let fifth = <$t>::from_ratio_i128(1, 5).unwrap();
            let third = <$t>::from_ratio_i128(1, 3).unwrap();
            let three = <$t>::from_i128(3).unwrap();
            let one = <$t>::from_i128(1).unwrap();
            let sixty = <$t>::from_i128(60).unwrap();
            println!("{} zero {:?}", <$t>::name(), <$t>::zero());
            println!("{} twelve {:?}", <$t>::name(), <$t>::from_i128(12).unwrap());
            println!("{} add_tenths {:?}", <$t>::name(), tenth.add(fifth).unwrap());
            println!("{} mul_third {:?}", <$t>::name(), third.mul(three).unwrap());
            println!("{} div_step {:?}", <$t>::name(), one.div(sixty).unwrap());
            println!("{} max {:?}", <$t>::name(), <$t>::max_value().unwrap());
            println!("{} min {:?}", <$t>::name(), <$t>::min_positive().unwrap());
        }};
    }
    one!(Exact64E7);
    one!(Exact64E8);
    one!(Exact128E8);
    one!(Exact128E12);
}

fn bench(iters: u64) {
    macro_rules! ops {
        ($t:ty) => {{
            let name = <$t>::name();
            let third = <$t>::from_ratio_i128(1, 3).unwrap();
            let fifth = <$t>::from_ratio_i128(1, 5).unwrap();
            let tenth = <$t>::from_ratio_i128(1, 10).unwrap();
            let three = <$t>::from_i128(3).unwrap();
            let one = <$t>::from_i128(1).unwrap();
            let sixty = <$t>::from_i128(60).unwrap();
            let dy_hi = <$t>::try_from_parts(false, 1, 1, 20).unwrap();
            let dy_lo = <$t>::try_from_parts(false, 1, 1, 10).unwrap();
            let med = <$t>::try_from_parts(false, (1u128 << 20) + 1, 1, 0).unwrap();
            timed(iters, name, "add_small", || black_box(black_box(third).add(black_box(fifth)).unwrap()));
            timed(iters, name, "add_tenths", || black_box(black_box(tenth).add(black_box(fifth)).unwrap()));
            timed(iters, name, "mul_third", || black_box(black_box(third).mul(black_box(three)).unwrap()));
            timed(iters, name, "div_step", || black_box(black_box(one).div(black_box(sixty)).unwrap()));
            timed(iters, name, "add_dyadic", || black_box(black_box(dy_hi).add(black_box(dy_lo)).unwrap()));
            timed(iters, name, "mul_20bit", || black_box(black_box(med).mul(black_box(med)).unwrap()));
            let wide_n = (1u128 << 50) + 1;
            if let Ok(wide) = <$t>::try_from_parts(false, wide_n, 1, 0) {
                if wide.mul(wide).is_ok() {
                    timed(iters, name, "mul_50bit", || black_box(black_box(wide).mul(black_box(wide)).unwrap()));
                }
            }
            timed(iters, name, "cmp_small", || black_box(black_box(third).cmp_total(black_box(fifth)).unwrap()));
        }};
    }
    ops!(Exact64E7);
    ops!(Exact64E8);
    ops!(Exact128E8);
    ops!(Exact128E12);
}

fn timed<T>(iters: u64, profile: &str, op: &str, mut body: impl FnMut() -> T) {
    // Constructing values inside the closure would time the parser too.
    // Callers close over already-built values. Two discarded rounds warm
    // the instruction cache; the reported figure is the median of five.
    // The returned value is black-boxed so a pure operation stays in the loop.
    for _ in 0..2 {
        for _ in 0..iters.min(10_000) {
            black_box(body());
        }
    }
    let mut samples = [0u64; 5];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..iters {
            black_box(body());
        }
        *sample = start.elapsed().as_nanos() as u64;
    }
    samples.sort_unstable();
    let median = samples[2];
    let per = median as f64 / iters as f64;
    let spread = if median == 0 { 0.0 } else { (samples[4] - samples[0]) as f64 / median as f64 };
    let cores = env::var("PERFORMANCE_CORES").unwrap_or_else(|_| "unpinned".to_string());
    println!(
        "target={target} cores={cores} profile={profile} op={op} iters={iters} ns_per_op={per:.2} spread={spread:.3}",
        target = target_name(),
    );
}

#[cfg(test)]
mod tests {
    use super::about_line;

    #[test]
    fn about_names_this_build() {
        let line = about_line();
        assert!(line.starts_with("pdea 0.0.0 — experimental exact rational arithmetic; "));
        assert!(line.contains("PF=") || line.contains("target=wasm32"));
    }
}
