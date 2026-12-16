use super::error::{PoshError, Result};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
    Unknown(String),
}

impl Shell {
    pub fn detect() -> Result<Self> {
        let shell = std::env::var("SHELL").map_err(|_| {
            PoshError::Shell("$SHELL is unset. Shell editing requires Bash, Zsh or Fish.".into())
        })?;
        Ok(
            match Path::new(&shell).file_name().and_then(|name| name.to_str()) {
                Some("bash") => Self::Bash,
                Some("zsh") => Self::Zsh,
                Some("fish") => Self::Fish,
                _ => Self::Unknown(shell),
            },
        )
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Fish => "fish",
            Self::Unknown(name) => name,
        }
    }

    pub fn rc_path(&self) -> Result<PathBuf> {
        let home = dirs_next::home_dir()
            .ok_or_else(|| PoshError::Shell("Home directory is unavailable".into()))?;
        let absolute_env = |name| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        match self {
            Self::Bash => Ok(home.join(".bashrc")),
            Self::Zsh => Ok(absolute_env("ZDOTDIR").unwrap_or(home).join(".zshrc")),
            Self::Fish => Ok(absolute_env("XDG_CONFIG_HOME")
                .unwrap_or_else(|| home.join(".config"))
                .join("fish/config.fish")),
            Self::Unknown(name) => Err(PoshError::Shell(format!(
                "Unsupported shell {name}. Use Bash, Zsh or Fish to edit startup files."
            ))),
        }
    }

    pub fn preview_shell(&self) -> (&str, bool) {
        match self {
            Self::Unknown(_) => ("bash", true),
            _ => (self.name(), false),
        }
    }
}
