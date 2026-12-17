use super::{worker_error, App, ImmKind, ImmLine, Mode};
use crate::core::error::{PoshError, Result};
use crate::core::shell_plan::{find_renderer, shell_error};
use crate::core::themes::{self, ThemeId};
use ratatui::text::Text;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;

const DEBOUNCE: Duration = Duration::from_millis(150);

#[derive(PartialEq, Eq)]
struct PreviewKey {
    generation: u64,
    theme: ThemeId,
    immersive: bool,
    columns: u16,
    shell: String,
}

pub enum PreviewStatus {
    Idle,
    Loading,
    Ready {
        output: String,
        text: Text<'static>,
        fallback: bool,
        revision: String,
    },
    Failed(String),
}

pub struct EditorDraft {
    pub path: PathBuf,
    initial: Vec<u8>,
    destination: PathBuf,
}

type PreviewResult = (PreviewKey, Result<(String, String)>);

pub struct PreviewState {
    pub status: PreviewStatus,
    pub preview_width: u16,
    pub terminal_width: u16,
    pub scroll_offset: usize,
    pub deadline: Option<Instant>,
    generation: u64,
    task: Option<JoinHandle<PreviewResult>>,
    record_recent: bool,
    editor: Option<JoinHandle<Result<EditorDraft>>>,
}

impl Default for PreviewState {
    fn default() -> Self {
        Self {
            status: PreviewStatus::Idle,
            preview_width: 56,
            terminal_width: 80,
            scroll_offset: 0,
            deadline: None,
            generation: 0,
            task: None,
            record_recent: false,
            editor: None,
        }
    }
}

pub fn scratch(bytes: &[u8]) -> Result<tempfile::NamedTempFile> {
    let mut scratch = tempfile::Builder::new().suffix(".omp.json").tempfile()?;
    scratch.write_all(bytes)?;
    scratch.flush()?;
    Ok(scratch)
}

impl App {
    pub fn cancel_preview(&mut self) {
        if let Some(task) = self.preview_state.task.take() {
            task.abort();
        }
        self.preview_state.deadline = None;
        self.preview_state.generation = self.preview_state.generation.wrapping_add(1);
        self.preview_state.status = PreviewStatus::Idle;
    }

    pub fn selection_changed(&mut self) {
        if self.is_immersive() {
            return;
        }
        self.preview_state.scroll_offset = 0;
        self.schedule_preview(true, false);
    }

    pub fn schedule_preview(&mut self, recent: bool, immediate: bool) {
        self.cancel_preview();
        if self.preview_theme().is_some() {
            self.preview_state.record_recent = recent;
            self.preview_state.deadline =
                Some(Instant::now() + if immediate { Duration::ZERO } else { DEBOUNCE });
        }
    }

    pub fn preview_columns(&self) -> u16 {
        if self.is_immersive() {
            self.preview_state.terminal_width.max(1)
        } else {
            (f32::from(self.preview_state.preview_width) * self.config.zoom_factor) as u16
        }
        .max(1)
    }

    pub fn update_dimensions(&mut self, width: u16, pane: u16) {
        let previous = self.preview_columns();
        self.preview_state.terminal_width = width;
        self.preview_state.preview_width = pane;
        if self.preview_columns() != previous
            && !matches!(self.preview_state.status, PreviewStatus::Idle)
        {
            self.schedule_preview(false, true);
        }
    }

    pub fn change_zoom(&mut self, delta: f32) {
        self.config.zoom_factor = if delta == 0.0 {
            1.0
        } else {
            (self.config.zoom_factor + delta).clamp(0.5, 3.0)
        };
        self.preview_state.scroll_offset = 0;
        self.save_config();
        self.schedule_preview(false, true);
    }

    pub fn current_prompt(&self) -> &str {
        match &self.preview_state.status {
            PreviewStatus::Ready { output, .. } => output,
            _ => "",
        }
    }

    pub fn switch_immersive(&mut self, enter: bool) {
        if enter && self.selected_theme().is_none() {
            return;
        }
        self.immersive_theme = if enter {
            self.selected_theme().cloned()
        } else {
            None
        };
        self.mode = if enter { Mode::Immersive } else { Mode::Normal };
        self.immersive_state.imm_history.clear();
        self.immersive_state.imm_input.clear();
        self.schedule_preview(enter, true);
    }

    pub async fn poll_preview(&mut self) {
        if self
            .preview_state
            .deadline
            .is_some_and(|at| at <= Instant::now())
        {
            self.preview_state.deadline = None;
            let (shell, _) = self.shell.preview_shell();
            if let Some(theme) = self.preview_theme().cloned() {
                let key = PreviewKey {
                    generation: self.preview_state.generation,
                    theme: theme.id(),
                    immersive: self.is_immersive(),
                    columns: self.preview_columns(),
                    shell: shell.into(),
                };
                let paths = self.paths.clone();
                let persistent = !self.dry_run;
                let client = self.client.clone();
                self.preview_state.status = PreviewStatus::Loading;
                self.preview_state.task = Some(tokio::spawn(async move {
                    let result = async {
                        let resolved = client
                            .resolve(&theme, &paths.cache, &paths.data, persistent)
                            .await?;
                        let executable = find_renderer()?;
                        let scratch_file;
                        let path = match &resolved.source {
                            Some(source) if themes::read_theme(source)? == resolved.bytes => {
                                source.as_path()
                            }
                            _ => {
                                scratch_file = scratch(&resolved.bytes)?;
                                scratch_file.path()
                            }
                        };
                        let revision = resolved.digest();
                        let prompt =
                            crate::preview::render(&executable, path, &key.shell, key.columns)
                                .await?;
                        Ok((prompt, revision))
                    }
                    .await;
                    (key, result)
                }));
            }
        }
        if !self
            .preview_state
            .task
            .as_ref()
            .is_some_and(JoinHandle::is_finished)
        {
            return;
        }
        let Some(task) = self.preview_state.task.take() else {
            return;
        };
        match task.await {
            Ok((key, result))
                if self.preview_state.generation == key.generation
                    && self.is_immersive() == key.immersive
                    && self.preview_columns() == key.columns =>
            {
                if self
                    .preview_theme()
                    .is_none_or(|theme| theme.id() != key.theme)
                {
                    return;
                }
                match result {
                    Ok((output, revision)) => {
                        if !self.dry_run {
                            self.local_themes.insert(key.theme.clone());
                        }
                        if key.immersive {
                            if let Some(previous) = self.immersive_state.imm_history.last_mut() {
                                if previous.kind == ImmKind::Prompt {
                                    previous.content.clone_from(&output);
                                }
                            } else {
                                self.immersive_state.imm_history.push(ImmLine {
                                    kind: ImmKind::Prompt,
                                    content: output.clone(),
                                });
                            }
                        }
                        let text = crate::ui::ansi_to_text(&output);
                        let (_, fallback) = self.shell.preview_shell();
                        self.preview_state.status = PreviewStatus::Ready {
                            output,
                            text,
                            fallback,
                            revision,
                        };
                        if self.preview_state.record_recent {
                            if let Some(theme) = self
                                .theme_state
                                .themes
                                .iter()
                                .find(|theme| theme.id() == key.theme)
                            {
                                self.config.push_recent(&theme.name);
                                self.save_config();
                            }
                        }
                    }
                    Err(e) => self.preview_state.status = PreviewStatus::Failed(e.to_string()),
                }
            }
            Ok(_) => self.preview_state.status = PreviewStatus::Idle,
            Err(e) => {
                self.preview_state.status = PreviewStatus::Failed(worker_error(e).to_string())
            }
        }
    }

    pub fn prepare_editor(&mut self) {
        if self.dry_run || !self.paths.data.is_absolute() {
            self.show_message(
                "Editing is unavailable without a writable data directory and outside live mode.",
                true,
                Mode::Normal,
            );
            return;
        }
        if self.preview_state.editor.is_some() {
            return;
        }
        let Some(theme) = self.selected_theme().cloned() else {
            return;
        };
        self.cancel_preview();
        let client = self.client.clone();
        let paths = self.paths.clone();
        self.preview_state.editor = Some(tokio::spawn(async move {
            let resolved = client
                .resolve(&theme, &paths.cache, &paths.data, false)
                .await?;
            let draft_dir = paths.data.join("drafts");
            crate::core::storage::private_dir(&draft_dir)?;
            let mut draft = tempfile::Builder::new()
                .prefix("theme-")
                .suffix(".omp.json")
                .tempfile_in(draft_dir)?;
            draft.write_all(&resolved.bytes)?;
            let (_, path) = draft.keep().map_err(|e| e.error)?;
            let destination = paths.data.join("custom").join(theme.filename);
            Ok(EditorDraft {
                path,
                initial: resolved.bytes,
                destination,
            })
        }));
    }

    pub fn cancel_editor(&mut self) {
        if let Some(task) = self.preview_state.editor.take() {
            task.abort();
        }
    }

    pub async fn take_editor(&mut self) -> Option<Result<EditorDraft>> {
        if !self
            .preview_state
            .editor
            .as_ref()
            .is_some_and(JoinHandle::is_finished)
        {
            return None;
        }
        Some(
            self.preview_state
                .editor
                .take()?
                .await
                .map_err(worker_error)
                .and_then(|result| result),
        )
    }
}

impl EditorDraft {
    pub fn command(&self, editor: &str) -> Result<std::process::Command> {
        // An existing executable path is accepted verbatim, including spaces.
        let args = if std::path::Path::new(editor).is_file() {
            vec![editor.into()]
        } else {
            shlex::split(editor).ok_or_else(|| shell_error("Invalid EDITOR arguments"))?
        };
        let mut args = args.into_iter();
        let program = args.next().ok_or_else(|| shell_error("EDITOR is empty"))?;
        let mut command = std::process::Command::new(program);
        command.args(args).arg(&self.path);
        Ok(command)
    }

    pub fn finish(self, status: std::io::Result<std::process::ExitStatus>) -> Result<()> {
        let failed = |message: String| {
            PoshError::Theme(format!(
                "{message}. Draft preserved at {}",
                self.path.display()
            ))
        };
        let status = status.map_err(|e| failed(e.to_string()))?;
        if !status.success() {
            return Err(failed(format!("Editor exited with {status}")));
        }
        let bytes = themes::read_theme(&self.path).map_err(|e| failed(e.to_string()))?;
        if bytes != self.initial {
            match themes::read_theme(&self.destination) {
                Ok(current) if current == self.initial => {}
                Ok(_) => {
                    return Err(failed(
                        "The local theme changed while the editor was open".into(),
                    ))
                }
                Err(PoshError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(failed(e.to_string())),
            }
            let parent = self
                .destination
                .parent()
                .ok_or_else(|| failed("Missing local theme directory".into()))?;
            crate::core::storage::private_dir(parent).map_err(|e| failed(e.to_string()))?;
            crate::core::storage::atomic_write(&self.destination, &bytes)
                .map_err(|e| failed(e.to_string()))?;
        }
        std::fs::remove_file(&self.path)?;
        Ok(())
    }
}
