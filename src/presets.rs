//! User presets: one shareable JSON file per preset.
use crate::controls::{is_discrete, param_id, Patch, N, SPECS};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const EXTENSION: &str = "birdpreset";
const FORMAT: &str = "bird-preset";
const VERSION: u32 = 1;
const MAX_NAME: usize = 48;
const MAX_FILE: u64 = 1 << 20;

pub fn to_json(name: &str, patch: &Patch) -> String {
    let params: serde_json::Map<String, serde_json::Value> = (0..N)
        .map(|i| (param_id(i), (patch.values[i] as f64).into()))
        .collect();
    let preset = serde_json::json!({
        "format": FORMAT,
        "version": VERSION,
        "name": name,
        "params": params,
    });
    format!("{preset:#}\n")
}
/// Missing parameters keep their defaults and unknown ones are ignored, so files
/// from older and newer versions load.
pub fn from_json(text: &str) -> Option<(Option<String>, Patch)> {
    let json: serde_json::Value = serde_json::from_str(text).ok()?;
    if json.get("format")?.as_str()? != FORMAT {
        return None;
    }
    let params = json.get("params")?.as_object()?;
    let mut patch = Patch::default();
    for i in 0..N {
        if let Some(value) = params.get(&param_id(i)).and_then(|v| v.as_f64()) {
            let value = (value as f32).clamp(SPECS[i].min, SPECS[i].max);
            patch.values[i] = if is_discrete(i) { value.round() } else { value };
        }
    }
    let name = json.get("name").and_then(|n| n.as_str()).map(clean_name);
    Some((name.filter(|n| !n.is_empty()), patch))
}
fn clean_name(name: &str) -> String {
    let printable: String = name.chars().filter(|c| !c.is_control()).collect();
    printable.trim().chars().take(MAX_NAME).collect()
}
fn file_name(name: &str) -> String {
    // Windows also refuses these characters, and a name ending in a dot or space. Only there, so file names
    // already saved on a Mac stay the same.
    let unsafe_chars = if cfg!(windows) { "/\\:*?\"<>|" } else { "/\\:" };
    let safe: String = name
        .chars()
        .map(|c| if unsafe_chars.contains(c) { '-' } else { c })
        .collect();
    let safe = if cfg!(windows) {
        safe.trim_end_matches(['.', ' '])
    } else {
        &safe
    };
    format!("{}.{EXTENSION}", safe.trim_start_matches('.'))
}

pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub patch: Patch,
}
#[derive(Debug, PartialEq, Eq)]
pub enum SaveError {
    NoName,
    /// A preset with this file name exists; save again with `replace`.
    Exists,
    Failed,
}
fn user_folder() -> Option<PathBuf> {
    let var = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Audio/Presets/SpaceKidLabs/BIRD"))
    } else if cfg!(target_os = "windows") {
        // Windows sets no HOME, so BIRD used to have no folder and every save failed.
        var("APPDATA")
            .map(|a| a.join("Audio").join("Presets"))
            .or_else(|| {
                var("USERPROFILE").map(|u| {
                    u.join("AppData")
                        .join("Roaming")
                        .join("Audio")
                        .join("Presets")
                })
            })
            .map(|p| p.join("SpaceKidLabs").join("BIRD"))
    } else {
        var("XDG_DATA_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".local/share")))
            .map(|d| d.join("SpaceKidLabs/BIRD/Presets"))
    }
}
/// The preset files of one folder. `None` is a library without a folder.
#[derive(Default)]
pub struct Library {
    dir: Option<PathBuf>,
    pub entries: Vec<Entry>,
}
impl Library {
    /// `~/Library/Audio/Presets/SpaceKidLabs/BIRD` on macOS,
    /// `%APPDATA%\Audio\Presets\SpaceKidLabs\BIRD` on Windows (where JUCE plugins
    /// such as FakePiano keep theirs), `~/.local/share/SpaceKidLabs/BIRD/Presets` elsewhere.
    pub fn user() -> Self {
        Self::new(user_folder())
    }
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self::new(Some(dir.into()))
    }
    fn new(dir: Option<PathBuf>) -> Self {
        let mut library = Self {
            dir,
            entries: Vec::new(),
        };
        library.refresh();
        library
    }
    pub fn folder(&self) -> Option<&Path> {
        self.dir.as_deref()
    }
    /// Rereads the folder, so files dropped into it show up.
    pub fn refresh(&mut self) {
        self.entries.clear();
        let Some(files) = self.dir.as_ref().and_then(|dir| fs::read_dir(dir).ok()) else {
            return;
        };
        for path in files.flatten().map(|f| f.path()) {
            let is_preset = path.extension().is_some_and(|e| e == EXTENSION)
                && fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE);
            if !is_preset {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            if let Some((name, patch)) = from_json(&text) {
                let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                self.entries.push(Entry {
                    name: name.unwrap_or_else(|| stem.into_owned()),
                    path,
                    patch,
                });
            }
        }
        self.entries
            .sort_by_key(|e| (e.name.to_lowercase(), e.path.clone()));
    }
    /// Returns the saved preset's index.
    pub fn save(&mut self, name: &str, patch: &Patch, replace: bool) -> Result<usize, SaveError> {
        let name = clean_name(name);
        let file = file_name(&name);
        if name.is_empty() || file.starts_with('.') || file.starts_with(&format!(".{EXTENSION}")) {
            return Err(SaveError::NoName);
        }
        let dir = self.dir.clone().ok_or(SaveError::Failed)?;
        let path = dir.join(file);
        if path.exists() && !replace {
            return Err(SaveError::Exists);
        }
        // Written beside the target first, so a failed save leaves the old file whole.
        let partial = path.with_extension("partial");
        fs::create_dir_all(&dir)
            .and_then(|_| fs::write(&partial, to_json(&name, patch)))
            .and_then(|_| fs::rename(&partial, &path))
            .map_err(|_| {
                let _ = fs::remove_file(&partial);
                SaveError::Failed
            })?;
        self.refresh();
        self.entries
            .iter()
            .position(|e| e.path == path)
            .or_else(|| self.entries.iter().position(|e| e.name == name))
            .ok_or(SaveError::Failed)
    }
    pub fn delete(&mut self, index: usize) -> bool {
        let deleted = self
            .entries
            .get(index)
            .is_some_and(|e| fs::remove_file(&e.path).is_ok());
        self.refresh();
        deleted
    }
    pub fn find(&self, patch: &Patch) -> Option<usize> {
        self.entries.iter().position(|e| e.patch.matches(patch))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::{preset, Control::*};

    struct Folder(PathBuf);
    impl Folder {
        fn new(test: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("bird-{test}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn saved_presets_load_in_another_instance_and_from_a_copied_file() {
        let (one, two) = (Folder::new("one"), Folder::new("two"));
        let mut library = Library::at(&one.0);
        let patch = preset(6);
        let saved = library.save("Rust / 2: \"hé\"", &patch, false).unwrap();
        let entry = &library.entries[saved];
        assert_eq!(entry.name, "Rust / 2: \"hé\"");
        assert_eq!(entry.patch.values, patch.values);
        let elsewhere = Library::at(&one.0);
        assert_eq!(elsewhere.find(&patch), Some(0));
        fs::create_dir_all(&two.0).unwrap();
        fs::copy(&entry.path, two.0.join("renamed.birdpreset")).unwrap();
        let mac = Library::at(&two.0);
        assert_eq!(mac.entries[0].patch.values, patch.values);
        assert_eq!(mac.entries[0].name, "Rust / 2: \"hé\"");
    }
    #[test]
    fn overwriting_is_explicit_and_deleting_removes_the_file() {
        let folder = Folder::new("replace");
        let mut library = Library::at(&folder.0);
        assert_eq!(library.save("Moss", &preset(1), false), Ok(0));
        assert_eq!(
            library.save("Moss", &preset(2), false),
            Err(SaveError::Exists)
        );
        assert_eq!(library.entries[0].patch.values, preset(1).values);
        assert_eq!(library.save("Moss", &preset(2), true), Ok(0));
        assert_eq!(library.entries[0].patch.values, preset(2).values);
        assert_eq!(library.save("Bark", &preset(3), false), Ok(0));
        assert!(library.delete(1));
        assert_eq!(library.entries.len(), 1);
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
        for name in ["", "  ", "\n", "..", "."] {
            assert_eq!(
                library.save(name, &preset(1), false),
                Err(SaveError::NoName),
                "{name:?}"
            );
        }
    }
    #[test]
    fn files_from_older_and_newer_versions_load() {
        let text = r#"{"format":"bird-preset","version":7,"name":"Old",
            "params":{"exciter":2.0,"gain":-900,"decay_a":"long","from_the_future":3}}"#;
        let (name, patch) = from_json(text).unwrap();
        assert_eq!(name.as_deref(), Some("Old"));
        assert_eq!(patch.get(Exciter), 2.);
        assert_eq!(patch.get(Gain), -48.);
        assert_eq!(patch.get(DecayA), SPECS[DecayA as usize].default);
        assert_eq!(patch.get(Scan), SPECS[Scan as usize].default);
    }
    #[test]
    fn other_files_are_skipped() {
        let folder = Folder::new("other");
        fs::create_dir_all(folder.0.join("folder.birdpreset")).unwrap();
        fs::write(folder.0.join("a.birdpreset"), "not json").unwrap();
        fs::write(
            folder.0.join("b.birdpreset"),
            "{\"format\":\"x\",\"params\":{}}",
        )
        .unwrap();
        fs::write(
            folder.0.join("c.txt"),
            to_json("Text file", &Patch::default()),
        )
        .unwrap();
        assert!(Library::at(&folder.0).entries.is_empty());
        assert!(Library::at(folder.0.join("missing")).entries.is_empty());
    }
}
