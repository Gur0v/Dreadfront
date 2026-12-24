//! Finds the mods in the player's mods folder, puts them in order and loads them.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use sim::{Rules, Stack};
use toml::{Table, Value};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const MOST_MODS: usize = 64;
const MOST_BYTES: u64 = 256 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Mod {
    /// Its folder's name.
    pub id: String,
    pub name: String,
    pub about: String,
    pub author: String,
    /// What the player chose. With an error, it's left out all the same.
    pub on: bool,
    /// Why it can't be used.
    pub error: Option<String>,
    /// Settings it replaces that a mod above it had changed too.
    pub clashes: Vec<String>,
    /// Its rules as written, or why it can't be on, whatever the other mods are.
    file: Result<String, String>,
}

/// `mod.toml`
#[derive(Deserialize)]
struct Label {
    name: String,
    #[serde(default)]
    about: String,
    #[serde(default)]
    author: String,
    game: String,
}

/// `mods.toml`: the order, and what's on.
#[derive(Default, Deserialize, Serialize)]
struct Saved {
    mods: Vec<Choice>,
}

#[derive(Deserialize, Serialize)]
struct Choice {
    id: String,
    on: bool,
}

pub struct Mods {
    pub list: Vec<Mod>,
    folder: Option<PathBuf>,
    /// From when the game started or the player last changed something, so that a refresh keeps it
    /// even if it couldn't be saved.
    saved: Saved,
    rules: Rc<Rules>,
    error: Option<String>,
    /// What went wrong with reading or saving the choice, until the player changes something.
    choice_error: Option<String>,
}

impl Mods {
    /// Reads the folder, and never creates it.
    pub fn open(folder: Option<PathBuf>) -> Self {
        let mut mods = Self {
            list: Vec::new(),
            folder,
            saved: Saved::default(),
            rules: Rules::base(),
            error: None,
            choice_error: None,
        };
        let saved = mods.choices().map_or(Ok(None), |path| read(&path));
        let saved = saved.and_then(|text| {
            text.map_or(Ok(Saved::default()), |t| toml::from_str(&t).map_err(|e| one_line(&e.to_string())))
        });
        match saved {
            Ok(saved) => mods.saved = saved,
            Err(why) => mods.choice_error = Some(format!("Can't tell which mods were on: {why}")),
        }
        mods.refresh();
        mods
    }

    pub fn folder() -> Option<PathBuf> {
        std::env::var_os("DREADFRONT_MODS").filter(|f| !f.is_empty()).map(PathBuf::from).or_else(usual_folder)
    }

    pub fn path(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// Where the order and what's on is saved: next to the usual folder, but inside any other.
    fn choices(&self) -> Option<PathBuf> {
        let folder = self.folder.as_deref()?;
        let usual = usual_folder().is_some_and(|usual| usual == folder);
        Some(if usual { folder.parent()? } else { folder }.join("mods.toml"))
    }

    /// Reads the folder again. Whether anything changed.
    pub fn refresh(&mut self) -> bool {
        self.error = None;
        let mut list = match self.folder.as_deref().map(find) {
            Some(Ok(list)) => list,
            Some(Err(why)) => {
                self.error = Some(format!("Can't read the mods folder: {why}"));
                Vec::new()
            }
            None => Vec::new(),
        };
        if list.len() > MOST_MODS {
            list.truncate(MOST_MODS);
            self.error = Some(format!("Only the first {MOST_MODS} mods are listed"));
        }
        let place = |m: &Mod| self.saved.mods.iter().position(|c| c.id == m.id);
        list.sort_by_cached_key(|m| place(m).unwrap_or(usize::MAX));
        for m in &mut list {
            m.on = m.file.is_ok() && place(m).is_some_and(|i| self.saved.mods[i].on);
        }
        let before = std::mem::replace(&mut self.list, list);
        self.check();
        before != self.list
    }

    pub fn switch(&mut self, id: &str, on: bool) {
        if let Some(m) = self.list.iter_mut().find(|m| m.id == id && m.file.is_ok()) {
            m.on = on;
            self.changed();
        }
    }

    /// Swaps it with the one above.
    pub fn raise(&mut self, id: &str) {
        if let Some(i) = self.list.iter().position(|m| m.id == id).filter(|&i| i > 0) {
            self.list.swap(i, i - 1);
            self.changed();
        }
    }

    /// The base game's, with the mods that are on and work.
    pub fn rules(&self) -> Rc<Rules> {
        self.rules.clone()
    }

    pub fn error(&self) -> Option<&str> {
        self.choice_error.as_deref().or(self.error.as_deref())
    }

    fn changed(&mut self) {
        // Mods that can't be read right now, or aren't there, come back as they were.
        let old = std::mem::take(&mut self.saved.mods);
        let was_on = |id: &str| old.iter().any(|c| c.id == id && c.on);
        let choice = |m: &Mod| Choice { id: m.id.clone(), on: m.on || m.file.is_err() && was_on(&m.id) };
        self.saved.mods = self.list.iter().map(choice).collect();
        let gone = |c: &Choice| self.list.iter().all(|m| m.id != c.id);
        self.saved.mods.extend(old.into_iter().filter(gone));
        self.check();
        self.choice_error = self.save().err().map(|why| format!("Can't save which mods are on: {why}"));
    }

    fn save(&self) -> Result<(), String> {
        let Some(path) = self.choices() else { return Ok(()) };
        let text = toml::to_string(&self.saved).map_err(|e| e.to_string())?;
        let new = path.with_extension("toml.new");
        path.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(&new, text))
            .and_then(|()| fs::rename(&new, &path))
            .map_err(|e| e.to_string())
    }

    /// Puts the mods that are on on top of each other, and tries the others on their own.
    fn check(&mut self) {
        let names: Vec<_> = self.list.iter().map(|m| m.name.clone()).collect();
        let mut stack = Stack::default();
        // Which mods changed each setting so far.
        let mut changed = HashMap::<String, Vec<usize>>::new();
        self.rules = Rules::base();
        for (i, m) in self.list.iter_mut().enumerate() {
            m.clashes.clear();
            let file = match &m.file {
                Ok(file) => file,
                Err(why) => {
                    m.error = Some(why.clone());
                    continue;
                }
            };
            let mut with = if m.on { stack.clone() } else { Stack::default() };
            let tried = with.add(file).and_then(|replaced| Ok((replaced, with.rules()?)));
            let (replaced, rules) = match tried {
                Ok(works) => works,
                Err(why) => {
                    m.error = Some(format!("rules.toml: {}", one_line(&why)));
                    continue;
                }
            };
            m.error = None;
            if !m.on {
                continue;
            }
            (stack, self.rules) = (with, rules.into());
            for setting in replaced {
                if let Some(by) = changed.get(&setting) {
                    let by: Vec<_> = by.iter().map(|&i| &*names[i]).collect();
                    m.clashes.push(format!("{}, also changed by {}", clean(&setting, 100), by.join(", ")));
                }
            }
            note(&file.parse().expect("it was just added"), "", i, &mut changed);
        }
    }
}

/// Notes that mod `by` changes all these settings, and the tables they're in.
fn note(table: &Table, path: &str, by: usize, changed: &mut HashMap<String, Vec<usize>>) {
    for (key, value) in table {
        let path = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
        if let Value::Table(inner) = value {
            note(inner, &path, by, changed);
        }
        changed.entry(path).or_default().push(by);
    }
}

fn usual_folder() -> Option<PathBuf> {
    let home = std::env::home_dir().filter(|home| home.is_absolute());
    let given = |name| std::env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
    let data = if cfg!(windows) {
        given("APPDATA")
    } else if cfg!(target_os = "macos") {
        home.map(|home| home.join("Library/Application Support"))
    } else {
        given("XDG_DATA_HOME").or_else(|| home.map(|home| home.join(".local/share")))
    };
    data.map(|data| data.join("dreadfront").join("mods"))
}

/// Every mod in the folder, by name. One more than fit at most.
fn find(folder: &Path) -> Result<Vec<Mod>, String> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut folders: Vec<_> = entries
        .flatten()
        .filter(|e| !e.file_name().as_encoded_bytes().starts_with(b".") && e.path().is_dir())
        .map(|e| {
            let name = e.file_name();
            let id = clean(&name.to_string_lossy(), 64);
            let odd = name.to_str() != Some(&id);
            (id, odd, e.path())
        })
        .collect();
    folders.sort();
    // Only odd names can be the same once cleaned.
    folders.dedup_by(|a, b| a.0 == b.0);
    folders.truncate(MOST_MODS + 1);
    Ok(folders.into_iter().map(|(id, odd, path)| load(id, odd, &path)).collect())
}

fn load(id: String, odd: bool, folder: &Path) -> Mod {
    let label = read(&folder.join("mod.toml")).and_then(|text| {
        let text = text.ok_or("There's no mod.toml in its folder")?;
        toml::from_str::<Label>(&text).map_err(|e| format!("mod.toml: {}", one_line(&e.to_string())))
    });
    let mut loaded = Mod {
        name: id.clone(),
        id,
        about: String::new(),
        author: String::new(),
        on: false,
        error: None,
        clashes: Vec::new(),
        file: Ok(String::new()),
    };
    loaded.file = label.and_then(|label| {
        let name = clean(&label.name, 40);
        if !name.is_empty() {
            loaded.name = name;
        }
        (loaded.about, loaded.author) = (clean(&label.about, 200), clean(&label.author, 40));
        if odd {
            return Err("Its folder needs a shorter name without unusual characters".into());
        }
        if label.game != VERSION {
            return Err(format!("Made for Dreadfront {}, this is {VERSION}", clean(&label.game, 20)));
        }
        Ok(read(&folder.join("rules.toml"))?.unwrap_or_default())
    });
    loaded
}

/// What's in a file, if there is one. Anything but a plain file could hang the game.
fn read(path: &Path) -> Result<Option<String>, String> {
    let name = path.file_name().unwrap_or_default().display();
    let unreadable = |e| format!("{name} can't be read: {e}");
    match fs::symlink_metadata(path) {
        Ok(about) if about.is_file() => {}
        Ok(_) => return Err(format!("{name} isn't a plain file")),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(unreadable(e)),
    }
    let mut bytes = Vec::new();
    File::open(path).and_then(|f| f.take(MOST_BYTES + 1).read_to_end(&mut bytes)).map_err(unreadable)?;
    if bytes.len() as u64 > MOST_BYTES {
        return Err(format!("{name} is larger than {} KB", MOST_BYTES / 1024));
    }
    String::from_utf8(bytes).map(Some).map_err(|_| format!("{name} isn't UTF-8 text"))
}

/// One line without control characters, cut to a length.
fn clean(text: &str, most: usize) -> String {
    let line = text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|word| !word.is_empty());
    line.collect::<Vec<_>>().join(" ").chars().take(most).collect()
}

/// An error without the drawing of where in the file it is, which needs several lines.
fn one_line(error: &str) -> String {
    let drawing = |line: &str| {
        line.split_once('|').is_some_and(|(n, _)| n.trim().parse::<u32>().is_ok() || n.trim().is_empty())
    };
    clean(&error.lines().filter(|line| !drawing(line)).collect::<Vec<_>>().join(": ").replace('`', "'"), 300)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A fresh folder for one test, gone at its end.
    pub struct Folder(PathBuf);

    impl Folder {
        pub fn new(test: &str) -> Self {
            let path = std::env::temp_dir().join(format!("dreadfront-mods-{}-{test}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        pub fn add(&self, id: &str, rules: impl AsRef<[u8]>) {
            fs::create_dir_all(self.0.join(id)).unwrap();
            let label = format!("name = 'The {id}'\ngame = '{VERSION}'");
            fs::write(self.0.join(id).join("mod.toml"), label).unwrap();
            fs::write(self.0.join(id).join("rules.toml"), rules).unwrap();
        }

        pub fn open(&self) -> Mods {
            Mods::open(Some(self.0.clone()))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn ids(mods: &Mods) -> Vec<&str> {
        mods.list.iter().map(|m| &*m.id).collect()
    }

    fn win_share(mods: &Mods) -> u64 {
        mods.rules().game.win_share
    }

    #[test]
    fn broken_mods_say_why() {
        let folder = Folder::new("broken");
        folder.add("good", "match.win_share = 70");
        folder.add("syntax", "a = = 1");
        folder.add("rules", "match.win_share = 500");
        folder.add("big", "#".repeat(MOST_BYTES as usize + 1));
        folder.add("latin", b"# \xe9");
        folder.add("old", "");
        fs::write(folder.0.join("old/mod.toml"), "name = \"Old\\nmod\\u0007\"\ngame = '0.0.1'").unwrap();
        folder.add("unnamed", "");
        fs::write(folder.0.join("unnamed/mod.toml"), format!("game = '{VERSION}'")).unwrap();
        folder.add("odd  name", "");
        folder.add("device", "");
        fs::remove_file(folder.0.join("device/rules.toml")).unwrap();
        fs::create_dir(folder.0.join("device/rules.toml")).unwrap();
        fs::create_dir(folder.0.join("empty")).unwrap();

        let mut mods = folder.open();
        for (id, why) in [
            ("syntax", "rules.toml: TOML parse error at line 1"),
            ("rules", "rules.toml: match.win_share is 500"),
            ("big", "rules.toml is larger than 256 KB"),
            ("latin", "rules.toml isn't UTF-8 text"),
            ("old", "Made for Dreadfront 0.0.1, this is "),
            ("unnamed", "missing field 'name'"),
            ("odd name", "Its folder needs a shorter name"),
            ("device", "rules.toml isn't a plain file"),
            ("empty", "There's no mod.toml"),
        ] {
            mods.switch(id, true);
            let m = mods.list.iter().find(|m| m.id == id).unwrap();
            let error = m.error.as_deref().unwrap();
            assert!(error.contains(why) && !error.contains(char::is_control), "{id}: {error}");
        }
        assert_eq!(mods.list.iter().find(|m| m.id == "old").unwrap().name, "Old mod");
        assert!(!mods.list.iter().find(|m| m.id == "old").unwrap().on);

        mods.switch("good", true);
        assert_eq!((win_share(&mods), mods.error()), (70, None), "the others don't stop it");
    }

    #[test]
    fn the_lower_mod_wins_and_the_clash_is_told() {
        let folder = Folder::new("clash");
        folder.add("a", "match.win_share = 60\nbuildings.city.price = 'x0.5'");
        folder.add("b", "match = { win_share = 70, boats = 5 }\nbuildings.city.price = 1");
        let mut mods = folder.open();
        assert_eq!((ids(&mods), win_share(&mods)), (vec!["a", "b"], 80), "new mods are off");
        mods.switch("b", true);
        assert!(mods.list[1].clashes.is_empty(), "only the base game is below it");
        mods.switch("a", true);
        assert_eq!(win_share(&mods), 70);
        assert!(mods.list[0].clashes.is_empty());
        assert_eq!(
            mods.list[1].clashes,
            ["match.win_share, also changed by The a", "buildings.city.price, also changed by The a"]
        );

        mods.raise("b");
        assert_eq!((ids(&mods), win_share(&mods)), (vec!["b", "a"], 60));
        assert_eq!(mods.list[1].clashes, ["match.win_share, also changed by The b"], "x0.5 keeps the price");
        mods.raise("b");
        assert_eq!(ids(&mods), ["b", "a"], "already first");
    }

    #[test]
    fn a_mod_that_breaks_is_left_out() {
        let folder = Folder::new("left-out");
        folder.add("a", "match.win_share = 90");
        folder.add("b", "match = { win_share = '+15', boats = 9 }");
        folder.add("c", "match.building_gap = 20");
        let mut mods = folder.open();
        assert!(mods.list.iter().all(|m| m.error.is_none()), "each works alone");
        ["a", "b", "c"].into_iter().for_each(|id| mods.switch(id, true));
        assert!(mods.list[1].error.as_deref().unwrap().contains("win_share is 105"));
        let rules = mods.rules();
        assert_eq!((rules.game.win_share, rules.game.boats, rules.game.building_gap), (90, 3, 20));
        mods.switch("a", false);
        assert_eq!((win_share(&mods), mods.list[1].error.as_ref()), (95, None));
    }

    #[test]
    fn the_choice_is_kept() {
        let folder = Folder::new("kept");
        folder.add("a", "");
        folder.add("b", "match.win_share = 70");
        let mut mods = folder.open();
        assert!(!folder.0.join("mods.toml").exists(), "nothing changed yet");
        mods.switch("b", true);
        mods.raise("b");
        assert_eq!(mods.error(), None);

        folder.add("0", "");
        let mut mods = folder.open();
        assert_eq!((ids(&mods), win_share(&mods)), (vec!["b", "a", "0"], 70), "new ones go last");
        assert!(!mods.refresh());
        folder.add("b", "match.win_share = 75");
        assert!(mods.refresh() && win_share(&mods) == 75);

        // One that's broken or gone for a while is on again afterwards.
        let label = folder.0.join("b/mod.toml");
        let good = fs::read(&label).unwrap();
        for broken in [Some("= ="), None] {
            match broken {
                Some(text) => fs::write(&label, text).unwrap(),
                None => fs::rename(folder.0.join("b"), folder.0.join(".b")).unwrap(),
            }
            mods.refresh();
            mods.switch("a", true);
            assert_eq!(win_share(&mods), 80);
            if broken.is_none() {
                fs::rename(folder.0.join(".b"), folder.0.join("b")).unwrap();
            }
            fs::write(&label, &good).unwrap();
            assert_eq!(win_share(&folder.open()), 75);
        }

        fs::write(folder.0.join("mods.toml"), "mods = 3").unwrap();
        let mut mods = folder.open();
        mods.refresh();
        assert!(mods.error().is_some() && ids(&mods) == ["0", "a", "b"]);
    }

    #[test]
    fn without_a_folder_there_are_no_mods() {
        let folder = Folder::new("none");
        let missing = folder.0.join("missing");
        for path in [None, Some(missing.clone())] {
            let mods = Mods::open(path);
            assert!(mods.list.is_empty() && mods.error().is_none());
        }
        assert!(!missing.exists());
    }

    #[test]
    fn the_example_works() {
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mods/reinforcements");
        let example = load("reinforcements".into(), false, &example);
        let mut stack = Stack::default();
        stack.add(&example.file.unwrap()).unwrap();
        let action = &stack.rules().unwrap().actions[0];
        assert_eq!((&*action.name, action.gives.troops), ("Reinforcements", 250_000));
    }
}
