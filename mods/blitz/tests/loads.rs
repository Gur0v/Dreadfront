//! Loads the library as the game does.

use std::path::PathBuf;

use native::Native;
use sim::{Difficulty, Role, Rules, World};

/// Cargo has just built the library, but where depends on its version, and older ones may be there,
/// too. Those don't load.
fn library() -> Native {
    let name = format!("{}blitz.{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_EXTENSION);
    let test = std::env::current_exe().unwrap();
    let mut folders: Vec<PathBuf> = test.ancestors().skip(1).take(5).map(PathBuf::from).collect();
    let beside = test.ancestors().nth(3).and_then(|f| f.read_dir().ok()).into_iter().flatten().flatten();
    folders.extend(beside.map(|f| f.path().join("out")));
    let files = folders.iter().map(|f| f.join(&name)).filter(|f| f.exists());
    let tried: Vec<_> =
        files.map(|f| Native::load(&std::fs::read(&f).unwrap(), &std::env::temp_dir())).collect();
    *tried
        .iter()
        .flatten()
        .next()
        .unwrap_or_else(|| panic!("{:?}", tried.iter().map(|t| t.as_ref().err()).collect::<Vec<_>>()))
}

#[test]
fn nations_think_differently_with_it() {
    let land = |script: Option<Native>| {
        let roles = [[Role::Nation; 8].as_slice(), &[Role::Tribe; 20]].concat();
        let mut world = World::new(Rules::base(), 512, 256, 5, Difficulty::Easy, &roles);
        world.scripts = script.map(|s| Some(s.script().unwrap())).into_iter().collect();
        for _ in 0..2500 {
            world.step(&[]);
        }
        assert!(world.scripts.iter().all(Option::is_some), "{:?}", world.messages);
        world.checksum()
    };
    let native = library();
    let with = land(Some(native));
    assert_ne!(with, land(None), "it changes what they do");
    assert_eq!(with, land(Some(native)), "but the same way each time");
}
