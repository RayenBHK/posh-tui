use crate::core::error::{PoshError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const CONFIG_FILE: &str = "config.toml";
const APP_DIR: &str = "posh-tui";
const MAX_RECENT: usize = 10;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Config {
    #[serde(default)]
    pub hide_font_warning: bool,

    #[serde(default)]
    pub last_applied: Option<String>,

    #[serde(default)]
    pub favourites: HashSet<String>,

    #[serde(default = "default_zoom")]
    pub zoom_factor: f32,

    #[serde(default)]
    pub recent: Vec<String>,

    #[serde(flatten)]
    extra: toml::Table,
}

fn default_zoom() -> f32 {
    1.0
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hide_font_warning: false,
            last_applied: None,
            favourites: HashSet::new(),
            zoom_factor: 1.0,
            recent: Vec::new(),
            extra: toml::Table::new(),
        }
    }
}

impl Config {
    pub fn config_path() -> Result<PathBuf> {
        let dir = dirs_next::config_dir()
            .ok_or_else(|| PoshError::Config("cannot find config directory".into()))?
            .join(APP_DIR);
        Ok(dir.join(CONFIG_FILE))
    }

    pub fn load(path: &Path) -> Result<Self> {
        let contents = match std::fs::read_to_string(path) {
            Ok(contents) => contents,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                if std::fs::symlink_metadata(path).is_ok() {
                    return Err(err.into());
                }
                return Ok(Self::default());
            }
            Err(err) => return Err(err.into()),
        };
        let mut config: Config = toml::from_str(&contents)?;
        if let Some(version) = config.extra.get("schema_version") {
            if version.as_integer() != Some(1) {
                return Err(PoshError::Config("unsupported preferences schema".into()));
            }
        }
        config.zoom_factor = if config.zoom_factor.is_finite() {
            config.zoom_factor.clamp(0.5, 3.0)
        } else {
            default_zoom()
        };
        let mut seen = HashSet::new();
        config.recent.retain(|name| seen.insert(name.clone()));
        config.recent.truncate(MAX_RECENT);
        Ok(config)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let contents = toml::to_string_pretty(self)?;
        let target = crate::core::storage::resolve_file(path)?;
        match std::fs::symlink_metadata(&target) {
            Ok(meta) if !meta.is_file() || meta.permissions().readonly() => {
                return Err(PoshError::Config(
                    "preferences path is not a writable regular file".into(),
                ));
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(err.into()),
        }
        crate::core::storage::atomic_write(&target, contents.as_bytes())?;
        Ok(())
    }

    pub fn push_recent(&mut self, name: &str) {
        self.recent.retain(|n| n != name);
        self.recent.insert(0, name.to_string());
        self.recent.truncate(MAX_RECENT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_unknown_preferences_and_normalizes_supported_values() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("config.toml");
        std::fs::write(
            &path,
            r#"recent = ["a", "a", "b"]
zoom_factor = inf
unknown = "preserve"
"#,
        )
        .unwrap();
        let mut config = Config::load(&path).unwrap();
        assert_eq!(config.zoom_factor, 1.0);
        assert_eq!(config.recent, ["a", "b"]);
        config.hide_font_warning = true;
        config.save(&path).unwrap();
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains(r#"unknown = "preserve""#));
    }

    #[tokio::test]
    async fn malformed_and_future_preferences_are_preserved_during_a_session() {
        for original in ["invalid =", "schema_version = 2"] {
            let root = tempfile::tempdir().unwrap();
            let path = root.path().join("config.toml");
            std::fs::write(&path, original).unwrap();
            let (config, warning) = crate::app::load_config(&path);
            let mut app = crate::app::fixture_app(&root, crate::app::dummy_themes(), config);
            app.disable_config_save(warning.unwrap());
            app.change_zoom(0.25);
            app.flush_config(true);
            assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        }
    }

    #[test]
    fn directory_and_unwritable_paths_report_errors() {
        let root = tempfile::tempdir().unwrap();
        assert!(Config::load(root.path()).is_err());
        let parent = root.path().join("file");
        std::fs::write(&parent, "keep").unwrap();
        assert!(Config::default().save(&parent.join("config.toml")).is_err());
        assert_eq!(std::fs::read_to_string(&parent).unwrap(), "keep");
    }

    #[test]
    fn test_defaults_on_missing_file() {
        // Config::load() must not panic even if no config file exists on disk
        let root = tempfile::tempdir().unwrap();
        let cfg = Config::load(&root.path().join("config.toml")).unwrap();
        // zoom_factor defaults to 1.0 which is a sensible positive value
        assert!(cfg.zoom_factor > 0.0);
    }

    #[test]
    fn test_push_recent_dedup() {
        let mut cfg = Config::default();
        cfg.recent.clear();
        cfg.push_recent("catppuccin");
        cfg.push_recent("catppuccin");
        let count = cfg
            .recent
            .iter()
            .filter(|n| n.as_str() == "catppuccin")
            .count();
        assert_eq!(count, 1);
    }

    #[test]
    fn test_push_recent_truncate() {
        let mut cfg = Config::default();
        cfg.recent.clear();
        for i in 0..12 {
            cfg.push_recent(&format!("theme-{}", i));
        }
        assert!(cfg.recent.len() <= MAX_RECENT);
    }

    #[test]
    fn test_push_recent_order() {
        let mut cfg = Config::default();
        cfg.recent.clear();
        cfg.push_recent("a");
        cfg.push_recent("b");
        // most recently pushed item should be at the front
        assert_eq!(cfg.recent.first().map(|s| s.as_str()), Some("b"));
    }
}
