//! Tells apart builds of this crate that lay things out differently in memory. The game and the
//! native mods it loads have to come from the same one.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::{env, fs, process::Command};

fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(folder).expect("the sources are there").flatten();
    for path in entries.map(|e| e.path()) {
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

fn main() {
    let mut found = Vec::new();
    for folder in ["src", "../tile/src"] {
        println!("cargo::rerun-if-changed={folder}");
        sources(Path::new(folder), &mut found);
    }
    found.sort();
    let mut hash = DefaultHasher::new();
    for path in found {
        // Windows may check them out with other line ends.
        fs::read_to_string(path).expect("the sources are text").replace('\r', "").hash(&mut hash);
    }
    let rustc = env::var_os("RUSTC").expect("cargo sets it");
    let version = Command::new(rustc).arg("-vV").output().expect("rustc runs").stdout;
    let version = String::from_utf8_lossy(&version);
    version.hash(&mut hash);
    env::var("TARGET").expect("cargo sets it").hash(&mut hash);
    let release = version.lines().find_map(|l| l.strip_prefix("release: ")).unwrap_or("?");
    println!("cargo::rustc-env=SIM_BUILD=Rust {release}, {:016x}", hash.finish());
}
