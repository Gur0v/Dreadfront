//! Finds the mods in the player's mods folder, puts them in order and loads them.

use std::collections::HashMap;
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use native::Native;
use serde::{Deserialize, Serialize};
use sim::{Rules, Script, Stack};
use toml::{Table, Value};

use crate::code::Code;
use crate::content::{Content, Files};
use crate::ui::look::Looks;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const MOST_MODS: usize = 64;
/// Of a text file.
const MOST_BYTES: u64 = 256 * 1024;
/// Of a picture, a sound or code.
const MOST_DATA: u64 = 16 * 1024 * 1024;
/// Of a library.
const MOST_LIBRARY: u64 = 64 * 1024 * 1024;
/// Icons, and also sounds.
const MOST_FILES: usize = 200;
/// All that a mod can have.
const MOST_IN_ALL: usize = 64 * 1024 * 1024;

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
    /// What's in it, or why it can't be on, whatever the other mods are.
    file: Result<Rc<Content>, String>,
    /// Changes with its files.
    stamp: u64,
    /// The mods that have to be on above it.
    needs: Vec<String>,
    /// Its library, if it's a program of its own.
    native: Option<Rc<[u8]>>,
    /// The player said that they trust that program.
    trusted: bool,
}

impl Mod {
    pub fn needs_trust(&self) -> bool {
        self.native.is_some() && !self.trusted
    }

    /// All that shows whether anything about it changed.
    fn key(&self) -> (&str, u64, bool, &Option<String>, &[String]) {
        (&self.id, self.stamp, self.on, &self.error, &self.clashes)
    }
}

/// Where a mod's code comes from.
enum Source {
    Code(Code),
    /// Also with its folder's name.
    Native(Native, String),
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
    /// The folders of mods it builds on.
    #[serde(default)]
    needs: Vec<String>,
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
    /// The print of the library that the player trusts. Any other has to be trusted anew.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trusted: Option<String>,
}

pub struct Mods {
    pub list: Vec<Mod>,
    folder: Option<PathBuf>,
    /// From when the game started or the player last changed something, so that a refresh keeps it
    /// even if it couldn't be saved.
    saved: Saved,
    rules: Rc<Rules>,
    looks: Rc<Looks>,
    map: Option<(u32, Rc<[u32]>)>,
    /// The code of the mods that are on, by their names.
    sources: Vec<(String, Source)>,
    /// The libraries that are loaded, until the game ends.
    loaded: Vec<(Rc<[u8]>, Native)>,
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
            looks: Rc::default(),
            map: None,
            sources: Vec::new(),
            loaded: Vec::new(),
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
        mods.distrust_crashed();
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

    /// Has the name of the native mod that's loading. If the game finds it when it starts, that mod
    /// ended the game, and would each time.
    fn loading(&self) -> Option<PathBuf> {
        Some(self.choices()?.with_file_name("mods.loading"))
    }

    /// Runs a native mod's code that could end the game before the player can turn it off.
    fn watched<T>(&self, id: &str, run: impl FnOnce() -> T) -> T {
        let note = self.loading();
        // Without the note, it's only less safe.
        let _ = note.as_ref().map(|note| fs::write(note, id));
        let done = run();
        let _ = note.map(fs::remove_file);
        done
    }

    fn distrust_crashed(&mut self) {
        let Some(note) = self.loading() else { return };
        let Ok(Some(id)) = read(&note) else { return };
        let _ = fs::remove_file(note);
        if let Some(choice) = self.saved.mods.iter_mut().find(|c| c.id == id) {
            (choice.on, choice.trusted) = (false, None);
            let _ = self.save();
            let id = clean(&id, 64);
            self.choice_error = Some(format!("{id} is off, because the game ended while it was loading it"));
        }
    }

    /// Reads the folder again. Whether anything changed.
    pub fn refresh(&mut self) -> bool {
        self.error = None;
        let mut list = match self.folder.as_deref().map(|folder| find(folder, &self.list)) {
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
            let choice = place(m).map(|i| &self.saved.mods[i]);
            let print = m.native.as_deref().map(print);
            m.trusted = print.is_some() && choice.is_some_and(|c| c.trusted == print);
            // One that has become a program since then has to be trusted first.
            m.on = m.file.is_ok() && choice.is_some_and(|c| c.on) && !m.needs_trust();
        }
        let before = std::mem::replace(&mut self.list, list);
        self.check();
        !before.iter().map(Mod::key).eq(self.list.iter().map(Mod::key))
    }

    pub fn switch(&mut self, id: &str, on: bool) {
        if let Some(m) = self.list.iter_mut().find(|m| m.id == id && m.file.is_ok() && !m.needs_trust()) {
            m.on = on;
            self.changed();
        }
    }

    /// Turns a mod on that's a program of its own.
    pub fn trust(&mut self, id: &str) {
        if let Some(m) = self.list.iter_mut().find(|m| m.id == id) {
            m.trusted = true;
            self.switch(id, true);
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

    pub fn looks(&self) -> Rc<Looks> {
        self.looks.clone()
    }

    /// A map from a picture: its width and tiles.
    pub fn map(&self) -> Option<&(u32, Rc<[u32]>)> {
        self.map.as_ref()
    }

    /// The code of the mods that are on, all anew for a match.
    pub fn scripts(&self) -> Vec<Option<Box<dyn Script>>> {
        let script = |(name, source): &(String, Source)| {
            let script = match source {
                Source::Code(code) => code.script(name),
                Source::Native(native, id) => self.watched(id, || native.script()),
            };
            Some(script.unwrap_or_else(|why| Box::new(Broken(name.clone(), why))))
        };
        self.sources.iter().map(script).collect()
    }

    pub fn error(&self) -> Option<&str> {
        self.choice_error.as_deref().or(self.error.as_deref())
    }

    fn changed(&mut self) {
        // Mods that can't be read right now, or aren't there, come back as they were.
        let old = std::mem::take(&mut self.saved.mods);
        let was_on = |id: &str| old.iter().any(|c| c.id == id && c.on);
        let choice = |m: &Mod| Choice {
            id: m.id.clone(),
            on: m.on || m.file.is_err() && was_on(&m.id),
            trusted: m.native.as_deref().filter(|_| m.trusted).map(print),
        };
        self.saved.mods = self.list.iter().map(choice).collect();
        // Those that are gone stay behind the one they came after.
        let mut before: Option<String> = None;
        for c in old {
            let id = c.id.clone();
            if self.list.iter().all(|m| m.id != id) {
                let after = self.saved.mods.iter().position(|s| Some(&s.id) == before.as_ref());
                self.saved.mods.insert(after.map_or(0, |i| i + 1), c);
            }
            before = Some(id);
        }
        self.check();
        self.choice_error = self.save().err().map(|why| format!("Can't save which mods are on: {why}"));
    }

    fn save(&self) -> Result<(), String> {
        let Some(path) = self.choices() else { return Ok(()) };
        let text = toml::to_string(&self.saved).map_err(|e| e.to_string())?;
        let new = path.with_extension("toml.new");
        path.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| {
                let mut file = File::create(&new)?;
                file.write_all(text.as_bytes())?;
                // Else the new file could be empty after a power cut.
                file.sync_all()
            })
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
        (self.map, self.sources) = (None, Vec::new());
        let mut looks = Looks::default();
        let mut list = std::mem::take(&mut self.list);
        let ids: Vec<_> = list.iter().map(|m| m.id.clone()).collect();
        // Which mods are on so far.
        let mut works = vec![false; list.len()];
        for (i, m) in list.iter_mut().enumerate() {
            m.clashes.clear();
            let file = match &m.file {
                Ok(file) => file.clone(),
                Err(why) => {
                    m.error = Some(why.clone());
                    continue;
                }
            };
            let place = |id: &String| ids.iter().position(|other| other == id);
            if let Some(need) = m.needs.iter().find(|&id| !place(id).is_some_and(|i| works[i])) {
                m.error = Some(place(need).map_or_else(
                    || format!("Needs the mod {need}, which isn't in the folder"),
                    |other| format!("Needs {} to be on and above it", names[other]),
                ));
                continue;
            }
            // One that builds on others only makes sense on top of them.
            let mut with = if m.on || !m.needs.is_empty() { stack.clone() } else { Stack::default() };
            let tried = with.add(&file.rules).and_then(|replaced| Ok((replaced, with.rules()?)));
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
            if let Some(bytes) = &m.native {
                let loaded = self.loaded.iter().find(|l| l.0 == *bytes).map(|l| l.1);
                let folder = self.folder.as_deref().unwrap_or(Path::new("")).join(&m.id);
                match loaded.map_or_else(|| self.watched(&m.id, || Native::load(bytes, &folder)), Ok) {
                    Ok(native) => {
                        if loaded.is_none() {
                            self.loaded.push((bytes.clone(), native));
                        }
                        self.sources.push((m.name.clone(), Source::Native(native, m.id.clone())));
                    }
                    Err(why) => {
                        m.error = Some(clean(&why, 300));
                        continue;
                    }
                }
            }
            if let Some(code) = &file.code {
                self.sources.push((m.name.clone(), Source::Code(code.clone())));
            }
            works[i] = true;
            looks.add(&file);
            self.map = file.map.clone().or(self.map.take());
            (stack, self.rules) = (with, rules.into());
            let keys = file.keys();
            let replaced = replaced.into_iter().chain(keys.iter().cloned());
            for setting in replaced {
                if let Some(by) = changed.get(&setting) {
                    let by: Vec<_> = by.iter().map(|&i| &*names[i]).collect();
                    m.clashes.push(format!("Replaces {} from {}", clean(&setting, 100), by.join(", ")));
                }
            }
            note(&file.rules.parse().expect("it was just added"), "", i, &mut changed);
            keys.into_iter().for_each(|key| changed.entry(key).or_default().push(i));
        }
        self.list = list;
        self.looks = looks.into();
    }
}

/// Stands in for code that didn't start, so that the player hears why.
struct Broken(String, String);

impl Script for Broken {
    fn name(&self) -> &str {
        &self.0
    }

    fn start(&mut self, _: &mut sim::World) -> Result<(), String> {
        Err(self.1.clone())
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

/// Every mod in the folder, by name. One more than fit at most. What hasn't changed since `before`
/// isn't worked through again.
fn find(folder: &Path, before: &[Mod]) -> Result<Vec<Mod>, String> {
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
    Ok(folders.into_iter().map(|(id, odd, path)| load(id, odd, &path, before)).collect())
}

fn load(id: String, odd: bool, folder: &Path, before: &[Mod]) -> Mod {
    let mut hash = DefaultHasher::new();
    let label = read(&folder.join("mod.toml")).and_then(|text| {
        text.hash(&mut hash);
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
        file: Err(String::new()),
        stamp: 0,
        needs: Vec::new(),
        native: None,
        trusted: false,
    };
    loaded.file = label.and_then(|label| {
        let name = clean(&label.name, 40);
        if !name.is_empty() {
            loaded.name = name;
        }
        (loaded.about, loaded.author) = (clean(&label.about, 200), clean(&label.author, 40));
        if label.needs.len() > MOST_MODS {
            return Err(format!("mod.toml: needs has more than {MOST_MODS} mods"));
        }
        loaded.needs = label.needs.iter().map(|id| clean(id, 64)).collect();
        if odd {
            return Err("Its folder needs a shorter name without unusual characters".into());
        }
        if label.game != VERSION {
            return Err(format!("Made for Dreadfront {}, but this is {VERSION}", clean(&label.game, 20)));
        }
        loaded.native = library(folder, &mut hash)?;
        let files = files(folder)?;
        files.hash(&mut hash);
        let same = before.iter().find(|m| m.id == loaded.id && m.stamp == hash.finish());
        same.map_or_else(|| Content::read(&files).map(Rc::new).map_err(|e| one_line(&e)), |m| m.file.clone())
    });
    if let Err(why) = &loaded.file {
        why.hash(&mut hash);
    }
    loaded.stamp = hash.finish();
    loaded
}

/// Tells one library from another.
fn print(library: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(library).iter().map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().concat()
}

/// The mod's library for this system.
fn library(folder: &Path, hash: &mut DefaultHasher) -> Result<Option<Rc<[u8]>>, String> {
    if let Some(library) = bytes(&folder.join(Native::file()), MOST_LIBRARY)? {
        library.hash(hash);
        return Ok(Some(library.into()));
    }
    let others = ["so", "dll", "dylib"].iter().any(|end| folder.join(format!("native.{end}")).exists());
    if others { Err(format!("Not made for this system: it has no {}", Native::file())) } else { Ok(None) }
}

/// Everything in a mod's folder that the game knows.
fn files(folder: &Path) -> Result<Files, String> {
    let mut paths: Vec<_> = [
        ("rules.toml", MOST_BYTES),
        ("looks.toml", MOST_BYTES),
        ("map.png", MOST_DATA),
        ("code.wasm", MOST_DATA),
        ("code.wat", MOST_DATA),
    ]
    .map(|(name, most)| (name.to_owned(), most))
    .into();
    for (inner, end) in [("icons", ".svg"), ("sounds", ".wav")] {
        let Ok(entries) = fs::read_dir(folder.join(inner)) else { continue };
        let names = entries.flatten().filter_map(|e| e.file_name().into_string().ok());
        let mut names: Vec<_> = names.filter(|name| name.ends_with(end)).take(MOST_FILES + 1).collect();
        if names.len() > MOST_FILES {
            return Err(format!("There are more than {MOST_FILES} files in {inner}"));
        }
        names.sort();
        paths.extend(names.into_iter().map(|name| (format!("{inner}/{name}"), MOST_DATA)));
    }
    let (mut files, mut size) = (Files::new(), 0);
    for (name, most) in paths {
        let Some(bytes) = bytes(&folder.join(&name), most)? else { continue };
        size += bytes.len();
        if size > MOST_IN_ALL {
            return Err(format!("Its files are larger than {} MB together", MOST_IN_ALL / 1024 / 1024));
        }
        files.insert(name, bytes);
    }
    Ok(files)
}

/// What's in a file, if there is one. Anything but a plain file could hang the game.
fn bytes(path: &Path, most: u64) -> Result<Option<Vec<u8>>, String> {
    let name = path.file_name().unwrap_or_default().display();
    let unreadable = |e| format!("{name} can't be read: {e}");
    match fs::symlink_metadata(path) {
        Ok(about) if about.is_file() => {}
        Ok(_) => return Err(format!("{name} isn't a plain file")),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(unreadable(e)),
    }
    let mut bytes = Vec::new();
    File::open(path).and_then(|f| f.take(most + 1).read_to_end(&mut bytes)).map_err(unreadable)?;
    if bytes.len() as u64 > most {
        return Err(format!("{name} is larger than {} KB", most / 1024));
    }
    Ok(Some(bytes))
}

fn read(path: &Path) -> Result<Option<String>, String> {
    let text = bytes(path, MOST_BYTES)?.map(String::from_utf8).transpose();
    text.map_err(|_| format!("{} isn't UTF-8 text", path.file_name().unwrap_or_default().display()))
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

        /// Puts a file into a mod's folder.
        pub fn put(&self, path: &str, bytes: impl AsRef<[u8]>) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }

        /// A folder with one of the example mods in it, which is on.
        pub fn example(id: &str) -> (Self, Mods) {
            let folder = Self::new(id);
            let mut open = vec![PathBuf::from(id)];
            while let Some(path) = open.pop() {
                let from = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../mods")).join(&path);
                if from.is_dir() {
                    open.extend(from.read_dir().unwrap().map(|f| path.join(f.unwrap().file_name())));
                } else {
                    folder.put(path.to_str().unwrap(), fs::read(from).unwrap());
                }
            }
            let mut mods = folder.open();
            mods.switch(id, true);
            assert_eq!((mods.list[0].on, &mods.list[0].error), (true, &None));
            (folder, mods)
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
            ("old", "Made for Dreadfront 0.0.1, but this is "),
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
            ["Replaces match.win_share from The a", "Replaces buildings.city.price from The a"]
        );

        mods.raise("b");
        assert_eq!((ids(&mods), win_share(&mods)), (vec!["b", "a"], 60));
        assert_eq!(mods.list[1].clashes, ["Replaces match.win_share from The b"], "x0.5 keeps the price");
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
    fn a_mod_can_need_others() {
        let folder = Folder::new("needs");
        folder.add("base", "actions.a = { name = 'A', about = 'A', icon = 'a', does = [{ gold = 1 }] }");
        let label = |needs: &str| format!("name = 'More'\ngame = '{VERSION}'\nneeds = {needs}");
        folder.add("more", "actions.a.price = 5");
        folder.put("more/mod.toml", label("['base']"));
        let mut mods = folder.open();
        let error = |mods: &Mods, id: &str| mods.list.iter().find(|m| m.id == id).unwrap().error.clone();
        let needed = Some("Needs The base to be on and above it".into());
        assert_eq!(error(&mods, "more"), needed);
        mods.switch("base", true);
        assert_eq!(error(&mods, "more"), None, "it would work now");
        mods.switch("more", true);
        assert_eq!(mods.rules().actions.len(), 1);
        mods.raise("more");
        assert_eq!((error(&mods, "more"), error(&mods, "base")), (needed.clone(), None));
        mods.raise("base");
        folder.put("base/rules.toml", "= broken");
        mods.refresh();
        assert_eq!(error(&mods, "more"), needed, "one that fails is as good as off");
        folder.put("more/mod.toml", label("['gone']"));
        mods.refresh();
        assert!(error(&mods, "more").unwrap().contains("gone, which isn't in the folder"));
    }

    #[test]
    fn a_program_that_ended_the_game_is_off_the_next_time() {
        let folder = Folder::new("crashed");
        for id in ["bad", "fine"] {
            folder.add(id, "");
            folder.put(&format!("{id}/{}", Native::file()), "not a library");
        }
        let mut mods = folder.open();
        ["bad", "fine"].into_iter().for_each(|id| mods.trust(id));
        assert!(!folder.0.join("mods.loading").exists(), "only while it loads");
        folder.put("mods.loading", "bad");
        for start in 0..2 {
            let mods = folder.open();
            assert_eq!(mods.list.iter().map(|m| m.on).collect::<Vec<_>>(), [false, true]);
            assert!(mods.list[0].needs_trust());
            assert_eq!(mods.error().is_some_and(|e| e.contains("bad is off")), start == 0);
        }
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

        // One that was gone while others were switched comes back where it was.
        mods.refresh();
        let order = ids(&mods).join(" ");
        fs::rename(folder.0.join("a"), folder.0.join(".a")).unwrap();
        mods.refresh();
        mods.switch("b", true);
        fs::rename(folder.0.join(".a"), folder.0.join("a")).unwrap();
        assert_eq!(ids(&folder.open()).join(" "), order);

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
        let (_folder, mods) = Folder::example("reinforcements");
        assert_eq!(mods.rules().actions[0].name, "Reinforcements");
    }
}
