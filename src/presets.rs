//! User presets: one shareable JSON file per preset.
use crate::{
    controls::{is_discrete, param_id, Patch, N, SPECS},
    fx::{self, FxPatch},
};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const EXTENSION: &str = "birdpreset";
const FORMAT: &str = "bird-preset";
const VERSION: u32 = 1;
const MAX_NAME: usize = 48;
const MAX_FILE: u64 = 1 << 20;

pub fn to_json(name: &str, patch: &Patch, fx_patch: &FxPatch) -> String {
    let params: serde_json::Map<String, serde_json::Value> = (0..N)
        .map(|i| (param_id(i), (patch.values[i] as f64).into()))
        .collect();
    let slots = fx::clean_slots(fx_patch.slots);
    let effects: Vec<serde_json::Value> = (0..fx::N)
        .map(|i| {
            let s = fx_patch.settings[i];
            serde_json::json!({
                "id": fx::SPECS[i].name,
                "on": s.on,
                "mode": s.mode,
                "knobs": s.k.iter().map(|&v| v as f64).collect::<Vec<_>>(),
                "mix": s.mix as f64,
            })
        })
        .collect();
    let preset = serde_json::json!({
        "format": FORMAT,
        "version": VERSION,
        "name": name,
        "params": params,
        "fx": {
            "slots": slots,
            "effects": effects,
        },
    });
    format!("{preset:#}\n")
}
/// Missing parameters keep their defaults and unknown ones are ignored, so files
/// from older and newer versions load.
pub fn from_json(text: &str) -> Option<(Option<String>, Patch, FxPatch)> {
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
    let mut fx_patch = FxPatch::default();
    if let Some(fx_obj) = json.get("fx").and_then(|v| v.as_object()) {
        if let Some(arr) = fx_obj.get("slots").and_then(|v| v.as_array()) {
            let mut slots = [0u8; fx::SLOTS];
            for (slot, val) in slots.iter_mut().zip(arr.iter()) {
                if let Some(n) = val.as_u64() {
                    *slot = n.min(255) as u8;
                }
            }
            fx_patch.slots = fx::clean_slots(slots);
        }
        if let Some(effs) = fx_obj.get("effects").and_then(|v| v.as_array()) {
            for eff in effs {
                let Some(obj) = eff.as_object() else {
                    continue;
                };
                let Some(id) = obj.get("id").and_then(|v| v.as_str()) else {
                    continue;
                };
                let Some(idx) = fx::SPECS.iter().position(|s| s.name == id) else {
                    continue;
                };
                let spec = &fx::SPECS[idx];
                let st = &mut fx_patch.settings[idx];
                if let Some(on) = obj.get("on").and_then(|v| v.as_bool()) {
                    st.on = on;
                }
                if let Some(m) = obj.get("mode").and_then(|v| v.as_u64()) {
                    st.mode = (m as usize).min(spec.modes.len() - 1);
                }
                if let Some(ks) = obj.get("knobs").and_then(|v| v.as_array()) {
                    for (j, val) in ks.iter().enumerate().take(fx::KNOBS) {
                        if let Some(v) = val.as_f64() {
                            let k = &spec.knobs[j];
                            st.k[j] = (v as f32).clamp(k.min, k.max);
                        }
                    }
                }
                if let Some(mix) = obj.get("mix").and_then(|v| v.as_f64()) {
                    st.mix = (mix as f32).clamp(0., 100.);
                }
            }
        }
    }
    let name = json.get("name").and_then(|n| n.as_str()).map(clean_name);
    Some((name.filter(|n| !n.is_empty()), patch, fx_patch))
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
    let safe = safe.trim_start_matches('.');
    if cfg!(windows) {
        format!("{}.{EXTENSION}", windows_safe(safe))
    } else {
        format!("{safe}.{EXTENSION}")
    }
}

pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub patch: Patch,
    pub fx: FxPatch,
}
#[derive(Debug, PartialEq, Eq)]
pub enum SaveError {
    NoName,
    /// A preset with this file name exists; save again with `replace`.
    Exists,
    Failed,
}
/// An absolute path from the environment.
fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

/// The home folder other hosts see. A sandboxed Mac host (GarageBand) sets HOME to its
/// container, `~/Library/Containers/<app>/Data`; presets saved there would not show up in any
/// other host, so the real home is used whenever the sandbox lets the plugin see its
/// `Library/Audio`.
fn mac_home(home: PathBuf) -> PathBuf {
    let in_container = home.ends_with("Data")
        && home
            .ancestors()
            .nth(2)
            .is_some_and(|c| c.ends_with("Library/Containers"));
    match home.ancestors().nth(4) {
        Some(real) if in_container && real.join("Library/Audio").is_dir() => real.to_path_buf(),
        _ => home,
    }
}

/// The data folder other hosts see. Inside a Flatpak, XDG_DATA_HOME is the app's own
/// `~/.var/app/<id>/data`; presets saved there would not show up in other hosts, so the
/// host's folder is used whenever the sandbox lets the plugin see it.
fn linux_data_home() -> Option<PathBuf> {
    let home_data = || env_path("HOME").map(|h| h.join(".local/share"));
    if std::env::var_os("FLATPAK_ID").is_some() {
        if let Some(host) = env_path("HOST_XDG_DATA_HOME")
            .or_else(home_data)
            .filter(|d| d.is_dir())
        {
            return Some(host);
        }
    }
    env_path("XDG_DATA_HOME").or_else(home_data)
}

/// Windows can't make a file whose name up to the first dot is CON, PRN, AUX, NUL, COM1–COM9
/// or LPT1–LPT9, whatever follows; such a name gets a `_` in front.
fn windows_safe(stem: &str) -> String {
    let first = stem.split('.').next().unwrap_or_default();
    let first = first.trim_end().to_ascii_uppercase();
    let numbered = first.len() == 4
        && (first.starts_with("COM") || first.starts_with("LPT"))
        && matches!(first.as_bytes()[3], b'1'..=b'9');
    if numbered || matches!(first.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        format!("_{stem}")
    } else {
        stem.to_owned()
    }
}

fn user_folder() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        env_path("HOME").map(|h| mac_home(h).join("Library/Audio/Presets/SpaceKidLabs/BIRD"))
    } else if cfg!(target_os = "windows") {
        // Windows sets no HOME, so BIRD used to have no folder and every save failed.
        env_path("APPDATA")
            .map(|a| a.join("Audio").join("Presets"))
            .or_else(|| {
                env_path("USERPROFILE").map(|u| {
                    u.join("AppData")
                        .join("Roaming")
                        .join("Audio")
                        .join("Presets")
                })
            })
            .map(|p| p.join("SpaceKidLabs").join("BIRD"))
    } else {
        linux_data_home().map(|d| d.join("SpaceKidLabs/BIRD/Presets"))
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
            if let Some((name, patch, fx)) = from_json(&text) {
                let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                self.entries.push(Entry {
                    name: name.unwrap_or_else(|| stem.into_owned()),
                    path,
                    patch,
                    fx,
                });
            }
        }
        self.entries
            .sort_by_key(|e| (e.name.to_lowercase(), e.path.clone()));
    }
    /// Returns the saved preset's index.
    pub fn save(
        &mut self,
        name: &str,
        patch: &Patch,
        fx: &FxPatch,
        replace: bool,
    ) -> Result<usize, SaveError> {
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
            .and_then(|_| fs::write(&partial, to_json(&name, patch, fx)))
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
    pub fn find(&self, patch: &Patch, fx: &FxPatch) -> Option<usize> {
        self.entries
            .iter()
            .position(|e| e.patch.matches(patch) && e.fx.matches(fx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::{preset, Control::*};

    #[test]
    fn windows_reserved_names_get_a_prefix() {
        assert_eq!(windows_safe("con"), "_con");
        assert_eq!(windows_safe("Nul.old"), "_Nul.old");
        assert_eq!(windows_safe("COM7"), "_COM7");
        assert_eq!(windows_safe("COM0"), "COM0");
        assert_eq!(windows_safe("Console"), "Console");
        assert_eq!(windows_safe("Ñandú"), "Ñandú");
    }

    #[test]
    fn a_mac_sandbox_container_leads_back_to_the_real_home() {
        let real = std::env::temp_dir().join(format!("skl-home-{}", std::process::id()));
        let container = real.join("Library/Containers/com.apple.garageband10/Data");
        fs::create_dir_all(&container).unwrap();
        assert_eq!(
            mac_home(container.clone()),
            container,
            "no Library/Audio to see"
        );
        fs::create_dir_all(real.join("Library/Audio")).unwrap();
        assert_eq!(mac_home(container), real);
        assert_eq!(mac_home(real.clone()), real);
        let _ = fs::remove_dir_all(&real);
    }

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
        let mut fx = FxPatch {
            slots: [1, 3, 0, 0, 0],
            ..Default::default()
        };
        fx.settings[0].k[0] = 24.0;
        let saved = library
            .save("Rust / 2: \"hé\"", &patch, &fx, false)
            .unwrap();
        let entry = &library.entries[saved];
        assert_eq!(entry.name, "Rust / 2: \"hé\"");
        assert_eq!(entry.patch.values, patch.values);
        assert!(entry.fx.matches(&fx));
        let elsewhere = Library::at(&one.0);
        assert_eq!(elsewhere.find(&patch, &fx), Some(0));
        fs::create_dir_all(&two.0).unwrap();
        fs::copy(&entry.path, two.0.join("renamed.birdpreset")).unwrap();
        let mac = Library::at(&two.0);
        assert_eq!(mac.entries[0].patch.values, patch.values);
        assert!(mac.entries[0].fx.matches(&fx));
        assert_eq!(mac.entries[0].name, "Rust / 2: \"hé\"");
    }
    #[test]
    fn overwriting_is_explicit_and_deleting_removes_the_file() {
        let folder = Folder::new("replace");
        let mut library = Library::at(&folder.0);
        let fx = FxPatch::default();
        assert_eq!(library.save("Moss", &preset(1), &fx, false), Ok(0));
        assert_eq!(
            library.save("Moss", &preset(2), &fx, false),
            Err(SaveError::Exists)
        );
        assert_eq!(library.entries[0].patch.values, preset(1).values);
        assert_eq!(library.save("Moss", &preset(2), &fx, true), Ok(0));
        assert_eq!(library.entries[0].patch.values, preset(2).values);
        assert_eq!(library.save("Bark", &preset(3), &fx, false), Ok(0));
        assert!(library.delete(1));
        assert_eq!(library.entries.len(), 1);
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
        for name in ["", "  ", "\n", "..", "."] {
            assert_eq!(
                library.save(name, &preset(1), &fx, false),
                Err(SaveError::NoName),
                "{name:?}"
            );
        }
    }
    #[test]
    fn files_from_older_and_newer_versions_load() {
        let text = r#"{"format":"bird-preset","version":7,"name":"Old",
            "params":{"exciter":2.0,"gain":-900,"decay_a":"long","from_the_future":3}}"#;
        let (name, patch, fx) = from_json(text).unwrap();
        assert_eq!(name.as_deref(), Some("Old"));
        assert_eq!(patch.get(Exciter), 2.);
        assert_eq!(patch.get(Gain), -48.);
        assert_eq!(patch.get(DecayA), SPECS[DecayA as usize].default);
        assert_eq!(patch.get(Scan), SPECS[Scan as usize].default);
        assert_eq!(fx.slots, [0; fx::SLOTS]);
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
            to_json("Text file", &Patch::default(), &FxPatch::default()),
        )
        .unwrap();
        assert!(Library::at(&folder.0).entries.is_empty());
        assert!(Library::at(folder.0.join("missing")).entries.is_empty());
    }
}
