//! Loads mods that are native Rust libraries. They run as part of the game and can do whatever it
//! can, so only what the player said they trust may come here.

use std::ffi::{CStr, c_char};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::mem::ManuallyDrop;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use libloading::Library;
use sim::Script;

/// What makes a mod's script for a new match.
#[derive(Clone, Copy)]
pub struct Native(fn() -> Result<Box<dyn Script>, String>);

/// How the copies of libraries start.
const COPY: &str = ".loaded-";

impl Native {
    /// What a native mod's file is called on this system.
    pub fn file() -> String {
        format!("native.{}", std::env::consts::DLL_EXTENSION)
    }

    /// Loads exactly these bytes from a copy in the folder. If the mod's own file were in use,
    /// building it again would change the code while it runs.
    pub fn load(library: &[u8], folder: &Path) -> Result<Self, String> {
        static COPIES: AtomicU32 = AtomicU32::new(0);
        // Windows keeps copies until the game ends. Those still in use can't be removed.
        for old in fs::read_dir(folder).into_iter().flatten().flatten() {
            if old.file_name().to_string_lossy().starts_with(COPY) {
                let _ = fs::remove_file(old.path());
            }
        }
        let count = COPIES.fetch_add(1, Ordering::Relaxed);
        let copy = folder.join(format!("{COPY}{}-{count}-{}", std::process::id(), Self::file()));
        let written = OpenOptions::new().write(true).create_new(true).open(&copy);
        let written = written.and_then(|mut file| file.write_all(library));
        let loaded =
            written.map_err(|e| format!("Can't copy its library: {e}")).and_then(|()| Self::open(&copy));
        let _ = fs::remove_file(&copy);
        loaded
    }

    fn open(path: &Path) -> Result<Self, String> {
        // A name without a folder would be looked for elsewhere.
        let path = path.canonicalize().map_err(|e| e.to_string())?;
        // SAFETY: The player chose to run this library's code, and it has `native_mod!` in it, or it
        // lacks the function below.
        let library = unsafe { Library::new(path) }.map_err(|e| e.to_string())?;
        // Scripts and everything they made point into it, so it stays until the game ends.
        let library = ManuallyDrop::new(library);
        let missing = |_| "It has no `sim::native_mod!`".to_owned();
        // SAFETY: `native_mod!` gives it this type, which is the same in every build.
        let build = unsafe { library.get::<extern "C" fn() -> *const c_char>(b"dreadfront_build") }
            .map_err(missing)?;
        // SAFETY: It's a pointer to a constant `CStr`.
        let build = unsafe { CStr::from_ptr(build()) };
        if build != sim::BUILD {
            let text = |build: &CStr| build.to_string_lossy().into_owned();
            return Err(format!("Built with ({}), but this game needs ({})", text(build), text(sim::BUILD)));
        }
        // SAFETY: `native_mod!` gives it this type, and the same compiler built the same sources, so
        // both sides agree on what it and all it hands over look like.
        let script = unsafe { library.get::<fn() -> Result<Box<dyn Script>, String>>(b"dreadfront_script") };
        Ok(Self(*script.map_err(missing)?))
    }

    pub fn script(self) -> Result<Box<dyn Script>, String> {
        (self.0)()
    }
}
