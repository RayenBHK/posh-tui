mod immersive_state;
mod preview_state;
mod review;
mod search_state;
mod theme_state;

pub use immersive_state::ImmersiveState;
pub use preview_state::{PreviewState, PreviewStatus};
pub use review::Review;
#[cfg(test)]
pub(crate) use review::Reviewed;
pub use search_state::SearchState;
pub use theme_state::{ThemeState, View};

use crate::core::config::Config;
use crate::core::error::{PoshError, Result};
use crate::core::shell::Shell;
use crate::core::shell_plan::{managed_range, ShellTarget};
use crate::core::themes::{self, Theme, ThemeClient};
use crate::search::FuzzySearch;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Search,
    Help,
    Immersive,
    Review,
    Message,
}

#[derive(Clone)]
pub struct ImmLine {
    pub kind: ImmKind,
    pub content: String,
}

#[derive(Clone, PartialEq)]
pub enum ImmKind {
    Prompt,
    Input,
    Output,
}

#[derive(Clone, Default)]
pub struct AppPaths {
    pub config: PathBuf,
    pub cache: PathBuf,
    pub data: PathBuf,
}

pub struct App {
    pub theme_state: ThemeState,
    pub preview_state: PreviewState,
    pub search_state: SearchState,
    pub immersive_state: ImmersiveState,
    pub mode: Mode,
    pub should_quit: bool,
    pub message: String,
    pub message_is_err: bool,
    pub message_return: Mode,
    pub config: Config,
    saved_config: Config,
    config_write_enabled: bool,
    config_save_at: Option<Instant>,
    pub config_warning: Option<String>,
    pub catalogue_notice: Option<String>,
    pub offline: bool,
    pub local_themes: std::collections::HashSet<themes::ThemeId>,
    pub paths: AppPaths,
    pub shell: Shell,
    pub shell_target: std::result::Result<PathBuf, String>,
    pub client: ThemeClient,
    pub dry_run: bool,
    pub refresh: Option<JoinHandle<Result<Vec<Theme>>>>,
    pub review: Review,
    pub immersive_theme: Option<Theme>,
    pub compact_preview: bool,
    pub scroll: usize,
    pub dialog_rows: usize,
    pub review_can_confirm: bool,
}

impl App {
    pub fn new(
        paths: AppPaths,
        config: Config,
        client: ThemeClient,
        shell: Shell,
        shell_target: std::result::Result<PathBuf, String>,
        dry_run: bool,
    ) -> Self {
        Self {
            theme_state: ThemeState::default(),
            preview_state: PreviewState::default(),
            search_state: SearchState {
                search_query: String::new(),
                fuzzy: FuzzySearch::new(vec![]),
            },
            immersive_state: ImmersiveState {
                imm_input: String::new(),
                imm_history: Vec::new(),
                imm_cursor_tick: 0,
            },
            mode: Mode::Normal,
            should_quit: false,
            message: String::new(),
            message_is_err: false,
            message_return: Mode::Normal,
            saved_config: config.clone(),
            config,
            config_write_enabled: true,
            config_save_at: None,
            config_warning: None,
            catalogue_notice: None,
            offline: false,
            local_themes: Default::default(),
            paths,
            shell,
            shell_target,
            client,
            dry_run,
            refresh: None,
            review: Review::Idle,
            immersive_theme: None,
            compact_preview: false,
            scroll: 0,
            dialog_rows: 0,
            review_can_confirm: false,
        }
    }

    pub fn initial_catalogue(&mut self) {
        let (cached, notice) = themes::cached_catalogue(&self.paths.cache, &self.paths.data);
        self.catalogue_notice = notice;
        self.local_themes = themes::local_themes(&self.paths.cache, &self.paths.data)
            .iter()
            .map(Theme::id)
            .collect();
        self.replace_catalogue(cached);
        if let Ok(path) = &self.shell_target {
            if let Err(error) =
                crate::core::recovery::recover_pending(&self.paths.data, path, self.dry_run)
            {
                if self.mode == Mode::Normal {
                    self.show_message(
                        format!("Shell recovery needs attention: {error}"),
                        true,
                        Mode::Normal,
                    );
                }
            }
        }
        self.reconcile_active();
        self.select_initial_active();
    }

    pub fn reconcile_active(&mut self) {
        self.theme_state.active = self.shell_target.as_ref().ok().and_then(|path| {
            let target = ShellTarget::read(path).ok()?;
            let text = std::str::from_utf8(target.bytes.as_deref()?).ok()?;
            let block = &text[managed_range(text).ok()??];
            if let Some(id) = crate::core::recovery::recorded_theme(&self.paths.data, &target) {
                return Some(id);
            }
            // Legacy cache path. Match a complete filename only within the managed block.
            self.theme_state
                .themes
                .iter()
                .find(|theme| {
                    let path = self.paths.cache.join(&theme.filename);
                    path.to_str().is_some_and(|path| block.contains(path))
                        && theme.name == self.config.last_applied.as_deref().unwrap_or("")
                })
                .map(Theme::id)
        });
    }

    pub fn save_config(&mut self) {
        if self.config_write_enabled && !self.dry_run && self.config != self.saved_config {
            self.config_save_at = Some(Instant::now() + Duration::from_millis(300));
        }
    }

    pub fn disable_config_save(&mut self, error: impl std::fmt::Display) {
        self.config_write_enabled = false;
        self.config_warning = Some(format!(
            "Preferences preserved. Fix the config and restart: {error}"
        ));
    }

    pub fn flush_config(&mut self, force: bool) {
        if !self.config_write_enabled || self.dry_run || self.config == self.saved_config {
            return;
        }
        if !force && self.config_save_at.is_none_or(|at| at > Instant::now()) {
            return;
        }
        self.config_save_at = None;
        match self.config.save(&self.paths.config) {
            Ok(()) => {
                self.saved_config = self.config.clone();
                self.config_warning = None;
            }
            Err(e) => self.config_warning = Some(format!("Could not save preferences: {e}")),
        }
    }

    pub fn show_message(&mut self, message: impl Into<String>, is_error: bool, origin: Mode) {
        self.message = message.into();
        self.message_is_err = is_error;
        self.message_return = origin;
        self.mode = Mode::Message;
        self.scroll = 0;
    }

    pub fn start_refresh(&mut self) {
        if self.refresh.is_some() {
            return;
        }
        let client = self.client.clone();
        self.refresh = Some(tokio::spawn(async move { client.catalogue().await }));
    }

    pub async fn poll_refresh(&mut self) {
        if !self.refresh.as_ref().is_some_and(JoinHandle::is_finished) {
            return;
        }
        let Some(task) = self.refresh.take() else {
            return;
        };
        match task.await {
            Ok(Ok(mut themes)) if !themes.is_empty() => {
                self.offline = false;
                self.catalogue_notice = if self.dry_run {
                    None
                } else {
                    themes::save_catalogue(&self.paths.cache, &themes)
                        .err()
                        .map(|e| format!("Loaded, but could not save catalogue: {e}"))
                };
                for local in themes::local_themes(&self.paths.cache, &self.paths.data) {
                    if !themes.iter().any(|entry| entry.id() == local.id()) {
                        themes.push(local);
                    }
                }
                self.replace_catalogue(themes);
                self.reconcile_active();
            }
            Ok(Ok(_)) => {
                self.offline = true;
                self.catalogue_notice = Some("Empty catalogue response. Press r to retry.".into())
            }
            Ok(Err(e)) => {
                self.offline = true;
                self.catalogue_notice =
                    Some(format!("Catalogue unavailable: {e}. Press r to retry."))
            }
            Err(e) => {
                self.catalogue_notice = Some(format!("Refresh stopped: {e}. Press r to retry."))
            }
        }
    }

    pub fn tick(&mut self) {
        self.flush_config(false);
        self.immersive_state.imm_cursor_tick = (self.immersive_state.imm_cursor_tick + 1) % 60;
    }

    pub fn preview_theme(&self) -> Option<&Theme> {
        if self.is_immersive() {
            self.immersive_theme.as_ref()
        } else {
            self.selected_theme()
        }
    }

    pub fn is_immersive(&self) -> bool {
        self.mode == Mode::Immersive
            || self.review.origin() == Some(Mode::Immersive)
            || (self.mode == Mode::Message && self.message_return == Mode::Immersive)
    }

    pub fn cancel_background(&mut self) {
        if let Some(task) = self.refresh.take() {
            task.abort();
        }
        self.cancel_preview();
        self.cancel_review();
        self.cancel_editor();
    }
}

pub fn load_config(path: &Path) -> (Config, Option<String>) {
    match Config::load(path) {
        Ok(config) => (config, None),
        Err(e) => (Config::default(), Some(format!("{}: {e}", path.display()))),
    }
}

fn worker_error(e: tokio::task::JoinError) -> PoshError {
    PoshError::Theme(format!("Background work stopped: {e}"))
}

#[cfg(test)]
pub(crate) fn dummy_themes() -> Vec<Theme> {
    ["catppuccin", "tokyo-night", "agnoster"]
        .iter()
        .map(|name| Theme::from_filename(&format!("{name}.omp.json")).unwrap())
        .collect()
}

#[cfg(test)]
pub(crate) fn fixture_app(root: &tempfile::TempDir, themes: Vec<Theme>, config: Config) -> App {
    let paths = AppPaths {
        config: root.path().join("config.toml"),
        cache: root.path().join("themes"),
        data: root.path().join("data"),
    };
    let mut app = App::new(
        paths,
        config,
        ThemeClient::new("http://127.0.0.1:1", "http://127.0.0.1:1", Duration::ZERO).unwrap(),
        Shell::Bash,
        Ok(root.path().join(".bashrc")),
        false,
    );
    app.replace_catalogue(themes);
    app.preview_state.deadline = None;
    app
}
