//! Checks that one board is selected and that the compiler targets its chip, and
//! sets the linker options.

use std::env;

/// Board features, their `target-cpu` and the RAM of the chip in bytes.
const BOARDS: &[(&str, &str, u32)] = &[
    ("nano", "atmega328p", 2048),
    ("mega2560", "atmega2560", 8192),
    ("trinket", "attiny85", 512),
];

fn main() {
    println!("cargo::rerun-if-changed=build.rs");

    // The library also builds for the host, where no board is involved.
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("avr") {
        return;
    }

    let selected: Vec<_> = BOARDS
        .iter()
        .filter(|(board, ..)| {
            env::var_os(format!("CARGO_FEATURE_{}", board.to_uppercase())).is_some()
        })
        .collect();

    let [(board, cpu, ram)] = selected[..] else {
        println!("cargo::error=select exactly one board feature; see the README");
        return;
    };

    // With several `target-cpu` flags, the last one takes effect.
    let flags = env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default();
    let target_cpu = flags
        .split('\x1f')
        .filter_map(|flag| flag.trim_start_matches("-C").strip_prefix("target-cpu="))
        .next_back();

    if target_cpu != Some(*cpu) {
        println!(
            "cargo::error=board `{board}` needs target-cpu={cpu}, but the compiler targets {}; see the README",
            target_cpu.unwrap_or("no specific chip"),
        );
    }

    // A stack that grows into the static variables corrupts them silently, so
    // keep a quarter of the RAM for it. Larger variables fail to link.
    let max_static = ram / 4 * 3;
    println!("cargo::rustc-link-arg-bins=-Wl,--defsym=__DATA_REGION_LENGTH__={max_static}");
    // Use the shorter relative calls where possible.
    println!("cargo::rustc-link-arg-bins=-mrelax");
}
