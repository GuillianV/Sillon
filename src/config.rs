//! Réglages enregistrés dans `config.json`.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::hotkeys::Hotkey;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Next,
    Previous,
    PlayPause,
    VolumeUp,
    VolumeDown,
    Like,
    ToggleWindow,
}

impl Action {
    pub const ALL: [Action; 7] = [
        Action::Next,
        Action::Previous,
        Action::PlayPause,
        Action::VolumeUp,
        Action::VolumeDown,
        Action::Like,
        Action::ToggleWindow,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Action::Next => "Morceau suivant",
            Action::Previous => "Morceau précédent",
            Action::PlayPause => "Lecture / pause",
            Action::VolumeUp => "Volume +",
            Action::VolumeDown => "Volume −",
            Action::Like => "J'aime",
            Action::ToggleWindow => "Afficher / cacher la fenêtre",
        }
    }
}

pub type Hotkeys = BTreeMap<Action, Hotkey>;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub light_style: bool,
    pub ad_filter: bool,
    pub hotkeys: Hotkeys,
    pub window: Option<WindowState>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            light_style: true,
            ad_filter: true,
            hotkeys: default_hotkeys(),
            window: None,
        }
    }
}

pub fn default_hotkeys() -> Hotkeys {
    const VK_F9: u16 = 0x78;
    let ctrl = |vk| Hotkey {
        ctrl: true,
        alt: false,
        shift: false,
        vk,
    };
    BTreeMap::from([
        (Action::Previous, ctrl(VK_F9)),
        (Action::PlayPause, ctrl(VK_F9 + 1)),
        (Action::Next, ctrl(VK_F9 + 2)),
    ])
}

/// Dossier des données. `SILLON_DATA_DIR` permet un profil séparé pour les essais.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("SILLON_DATA_DIR") {
        return PathBuf::from(dir);
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Sillon")
}

impl Config {
    /// Lit les réglages. Un fichier abîmé est mis de côté, pas écrasé.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|_| {
            let _ = fs::rename(path, path.with_extension("json.bak"));
            Self::default()
        })
    }

    /// Écrit dans un fichier temporaire puis renomme, pour ne jamais laisser
    /// un fichier à moitié écrit.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sillon-test-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir.join("config.json")
    }

    #[test]
    fn missing_file_gives_defaults() {
        assert_eq!(Config::load(&temp_file("missing")), Config::default());
    }

    #[test]
    fn broken_file_is_kept_aside() {
        let path = temp_file("broken");
        fs::write(&path, "{pas du json").unwrap();
        assert_eq!(Config::load(&path), Config::default());
        let backup = fs::read_to_string(path.with_extension("json.bak")).unwrap();
        assert_eq!(backup, "{pas du json");
    }

    #[test]
    fn partial_file_is_completed() {
        let path = temp_file("partial");
        fs::write(&path, r#"{"light_style": false}"#).unwrap();
        let config = Config::load(&path);
        assert!(!config.light_style);
        // Réglages écrits avant l'arrivée du filtre.
        assert!(config.ad_filter);
        assert_eq!(config.hotkeys, default_hotkeys());
    }

    #[test]
    fn save_then_load_round_trips() {
        let path = temp_file("roundtrip");
        let mut config = Config::default();
        config.hotkeys.remove(&Action::Next);
        config.window = Some(WindowState {
            x: -10,
            y: 20,
            width: 900,
            height: 600,
            maximized: true,
        });
        config.save(&path).unwrap();
        config.save(&path).unwrap(); // Écrase un fichier existant.
        assert_eq!(Config::load(&path), config);
    }
}
