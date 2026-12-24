//! `nexus --root <folder on the card> --run <folder in memory>`
//!
//! The exit code tells `pylon` what to do next: 0 give the device back to MPC OS, 10 power off, 20 start again; anything
//! else is a crash.
//!
//! A core usually takes over from the one before without stopping anything. One that lays out the shared memory anew cannot:
//! its package says `"args": ["--fresh"]`, and the whole set is started again, in about a second, state and all.

#![deny(unsafe_op_in_unsafe_fn)]

mod change;
mod commands;
mod core;
mod resume;
mod sys;

use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let (Some(root), Some(run)) = (get("--root"), get("--run")) else {
        eprintln!("nexus {}: the core of PROTOSS. It is started by pylon:\n  nexus --root <card> --run <memory>", env!("CARGO_PKG_VERSION"));
        std::process::exit(2);
    };
    sys::catch_term();
    let fresh = args.iter().any(|a| a == "--fresh");
    let n = match get("--resume") {
        Some(_) if fresh => std::process::exit(20),
        Some(f) => core::Nexus::resume(&root, &run, &f),
        None => core::Nexus::boot(&root, &run),
    };
    match n {
        Ok(mut n) => std::process::exit(n.live()),
        Err(e) => {
            eprintln!("nexus: {e}");
            std::process::exit(1);
        }
    }
}
