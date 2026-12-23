//! Has the shaders compiled by the nightly toolchain that rust-gpu needs.

use std::path::Path;
use std::process::{Command, Stdio};

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for input in ["crates/shaders", "crates/tile", "Cargo.toml", "Cargo.lock"] {
        println!("cargo::rerun-if-changed={}", root.join(input).display());
    }
    let shaders = Path::new(&std::env::var_os("OUT_DIR").expect("set by cargo")).join("shaders.spv");
    let mut cargo = Command::new("cargo");
    // Ours are for the stable toolchain; rustup picks the other one by folder.
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy();
        let ours = ["RUSTC", "RUSTDOC", "RUSTFLAGS", "RUSTUP_TOOLCHAIN", "CARGO"].contains(&&*name);
        if ours || name.starts_with("CARGO_") && name != "CARGO_HOME" || name.starts_with("RUSTC_") {
            cargo.env_remove(&key);
        }
    }
    let status = cargo
        .current_dir(root.join("crates/shaders/builder"))
        .args(["run", "--release", "--locked", "--target-dir"])
        .arg(root.join("target/shader-builder"))
        .arg("--")
        .arg(&shaders)
        .stdout(Stdio::null())
        .status()
        .expect("cargo runs");
    assert!(status.success(), "the shaders don't compile; rust-gpu needs rustup to fetch its nightly");
}
