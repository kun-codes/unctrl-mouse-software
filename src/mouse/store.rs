use serde::{Deserialize, Serialize};
use std::fs;
use xdg::BaseDirectories;

const PREFIX_NAME: &str = "unctrl";
const FILE_NAME: &str = "settings.toml";

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub enum LiftOffDistance {
    MM1,
    MM2,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub struct Settings {
    pub lift_off_distance: LiftOffDistance,
    pub deep_sleep: bool,
    pub motion_sync: bool,
    pub jitter: bool,
    pub dpi_stages: [u32; 6],
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            lift_off_distance: LiftOffDistance::MM1,
            deep_sleep: false,
            motion_sync: false,
            jitter: false,
            dpi_stages: [800, 1600, 3200, 6400, 10000, 26000],
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("settings file I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("settings file is not valid TOML: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("settings could not be written as TOML: {0}")]
    Serialize(#[from] toml::ser::Error),
}

pub fn load_settings() -> Result<Settings, Error> {
    let dirs = BaseDirectories::with_prefix(PREFIX_NAME);
    match dirs.find_config_file(FILE_NAME) {
        None => Ok(Settings::default()),
        Some(path) => {
            let text = fs::read_to_string(path)?;
            Ok(toml::from_str(&text)?)
        }
    }
}

pub fn save_settings(settings: &Settings) -> Result<(), Error> {
    let dirs = BaseDirectories::with_prefix(PREFIX_NAME);
    let path = dirs.place_config_file(FILE_NAME)?;
    fs::write(path, toml::to_string_pretty(settings)?)?;
    Ok(())
}
