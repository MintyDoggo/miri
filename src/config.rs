use config::{Config, ConfigError, File};
use serde::{Deserialize, Deserializer, Serialize};
use std::path::{Path, PathBuf};

use crate::service_state::Mode;

struct MiriDefaults;

impl MiriDefaults {
    const DEFAULT_WORKSPACE_MODE: Mode = Mode::Master;
    const MASTER_WIDTH_PERCENTAGE: f64 = 50.0;
    const MASTER_MAXIMIZE_SINGLE_WINDOW: bool = true;
    const SCROLL_MAINTAIN_FOCUS_ON_NEW_WINDOW: bool = false;
    const SCROLL_SPREAD_WINDOWS_ON_ENTER: bool = false;
    const SCROLL_COLUMN_WIDTH_PERCENTAGE: f64 = 50.0;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GlobalConfig {
    #[serde(deserialize_with = "deserialize_mode")]
    pub default_workspace_mode: Mode,
}

impl Default for GlobalConfig {
    fn default() -> Self {
        Self {
            default_workspace_mode: MiriDefaults::DEFAULT_WORKSPACE_MODE,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MasterConfig {
    pub column_width_percentage: f64,
    pub maximize_single_window: bool,
}

impl Default for MasterConfig {
    fn default() -> Self {
        Self {
            column_width_percentage: MiriDefaults::MASTER_WIDTH_PERCENTAGE,
            maximize_single_window: MiriDefaults::MASTER_MAXIMIZE_SINGLE_WINDOW,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScrollConfig {
    pub maintain_focus_on_new_window: bool,
    pub spread_windows_on_enter: bool,
    pub column_width_percentage: f64,
}

impl Default for ScrollConfig {
    fn default() -> Self {
        Self {
            maintain_focus_on_new_window: MiriDefaults::SCROLL_MAINTAIN_FOCUS_ON_NEW_WINDOW,
            spread_windows_on_enter: MiriDefaults::SCROLL_SPREAD_WINDOWS_ON_ENTER,
            column_width_percentage: MiriDefaults::SCROLL_COLUMN_WIDTH_PERCENTAGE,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MiriConfig {
    pub global: GlobalConfig,
    pub master: MasterConfig,
    pub scroll: ScrollConfig,
}

impl Default for MiriConfig {
    fn default() -> Self {
        Self {
            global: GlobalConfig::default(),
            master: MasterConfig::default(),
            scroll: ScrollConfig::default(),
        }
    }
}

impl MiriConfig {
    pub fn load() -> Self {
        match Self::try_load() {
            Ok(config) => config,
            Err(e) => {
                let config_path = Self::default_config_path();
                eprintln!("Warning: failed to load {}: {}", config_path.display(), e);
                eprintln!("Falling back to default configuration.");
                Self::default()
            }
        }
    }

    pub fn try_load() -> Result<Self, ConfigError> {
        Self::from_file(Self::default_config_path())
    }

    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self, ConfigError> {
        let path = path.as_ref();
        if !path.exists() {
            return Ok(Self::default());
        }
        let config = Config::builder().add_source(File::from(path.to_path_buf())).build()?;
        config.try_deserialize()
    }

    pub fn default_config_path() -> PathBuf {
        match std::env::var("HOME") {
            Ok(home) => PathBuf::from(home).join(".config").join("miri").join("config.toml"),
            Err(_) => PathBuf::from(".config/miri/config.toml"),
        }
    }
}

fn deserialize_mode<'deserialize, D>(deserializer: D) -> Result<Mode, D::Error>
where
    D: Deserializer<'deserialize>,
{
    match Option::<String>::deserialize(deserializer)? {
        Some(s) => match s.to_lowercase().as_str() {
            "scroll" => Ok(Mode::Scroll),
            "master" => Ok(Mode::Master),
            _ => Ok(MiriDefaults::DEFAULT_WORKSPACE_MODE),
        },
        None => Ok(MiriDefaults::DEFAULT_WORKSPACE_MODE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_config_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("miri-config-test-{}-{}.toml", name, std::process::id()))
    }

    #[test]
    fn from_file_rejects_invalid_toml() {
        let path = temp_config_path("invalid");
        fs::write(&path, "[global]\ndefault_workspace_mode = [\n").unwrap();
        let result = MiriConfig::from_file(&path);
        let _ = fs::remove_file(&path);
        assert!(result.is_err());
    }

    #[test]
    fn from_file_parses_valid_config() {
        let path = temp_config_path("valid");
        fs::write(
            &path,
            "[global]\ndefault_workspace_mode = \"scroll\"\n\n[master]\ncolumn_width_percentage = 60.0\n",
        )
        .unwrap();
        let result = MiriConfig::from_file(&path).unwrap();
        let _ = fs::remove_file(&path);
        assert!(matches!(result.global.default_workspace_mode, Mode::Scroll));
        assert_eq!(result.master.column_width_percentage, 60.0);
    }
}
