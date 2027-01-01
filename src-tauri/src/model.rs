//! Shared types.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// An emulator's program name: `name.exe` on Windows, `name` elsewhere (inside its `.app` on macOS).
macro_rules! exe {
    ($name:literal) => {
        if cfg!(windows) {
            concat!($name, ".exe")
        } else {
            $name
        }
    };
}

/// Add a system here to support a new emulator.
pub struct System {
    pub id: &'static str,
    pub extensions: &'static [&'static str],
    pub emulator_exe: &'static str,
    pub launch_args: &'static [&'static str],
    /// Folder name on thumbnails.libretro.com, if it has one.
    pub libretro_name: Option<&'static str>,
}

pub const SYSTEMS: &[System] = &[
    System { id: "gba", extensions: &["gba"], emulator_exe: exe!("mGBA"), launch_args: &["-f"], libretro_name: Some("Nintendo - Game Boy Advance") },
    System { id: "ds", extensions: &["nds", "dsi", "srl"], emulator_exe: exe!("melonDS"), launch_args: &["-f"], libretro_name: Some("Nintendo - Nintendo DS") },
    System { id: "3ds", extensions: &["3ds", "cci", "cxi", "zcci", "zcxi", "3dsx"], emulator_exe: exe!("azahar"), launch_args: &["-f"], libretro_name: Some("Nintendo - Nintendo 3DS") },
    System { id: "switch", extensions: &["nsp", "xci"], emulator_exe: exe!("Ryujinx"), launch_args: &["--fullscreen"], libretro_name: None },
];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Game {
    /// Stable across rescans.
    pub id: String,
    pub title: String,
    pub file_name: String,
    pub path: String,
    /// A `System::id`.
    pub system: String,
    /// Size of the game file in bytes; 0 if not known yet. Helps recognise a moved file.
    pub size: u64,
    /// Absolute path of the thumbnail inside the app data folder.
    pub cover: Option<String>,
    pub custom_cover: bool,
    /// The box art server had nothing for this game, so it is not asked again until a Rescan.
    pub cover_missing: bool,
    /// Unix seconds.
    pub last_played: Option<u64>,
    pub play_seconds: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub rom_dirs: Vec<String>,
    /// System id -> emulator exe path.
    pub emulators: BTreeMap<String, String>,
    /// "style:colours:mode", see ui/themes.js. "dark" and "light" still work.
    pub theme: String,
    /// CSS hex colour.
    pub accent: String,
    /// Cover width in CSS pixels.
    pub cover_size: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { rom_dirs: vec![], emulators: BTreeMap::new(), theme: "dark".into(), accent: "#4f8cff".into(), cover_size: 170 }
    }
}

/// The appearance part of `Settings`, saved on its own by the themes window.
#[derive(Clone, Debug, Deserialize)]
pub struct Look {
    pub theme: String,
    pub accent: String,
    pub cover_size: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Library {
    pub games: Vec<Game>,
    pub settings: Settings,
}
