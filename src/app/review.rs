use super::{worker_error, App, Mode};
use crate::core::error::Result;
use crate::core::recovery::{self, ChangePlan, Outcome, Snapshot};
use crate::core::shell::Shell;
use crate::core::shell_plan::{self, Operation, ShellTarget};
use crate::core::themes::{self, Theme, ThemeClient};
use std::path::PathBuf;
use tokio::task::JoinHandle;

pub struct Reviewed {
    pub plan: ChangePlan,
    pub details: String,
    pub shell: String,
    pub origin: Mode,
}

pub enum Review {
    Idle,
    Preparing {
        task: JoinHandle<Result<Reviewed>>,
        origin: Mode,
        label: String,
    },
    Ready(Box<Reviewed>),
    Committing {
        task: JoinHandle<Result<Outcome>>,
        label: String,
        target: PathBuf,
        origin: Mode,
    },
}

impl Review {
    pub fn origin(&self) -> Option<Mode> {
        match self {
            Self::Idle => None,
            Self::Preparing { origin, .. } | Self::Committing { origin, .. } => Some(*origin),
            Self::Ready(review) => Some(review.origin),
        }
    }
}

struct Preparation {
    operation: Operation,
    origin: Mode,
    theme: Option<Theme>,
    target: PathBuf,
    shell: Shell,
    paths: super::AppPaths,
    client: ThemeClient,
    columns: u16,
}

impl Preparation {
    async fn prepare(self) -> Result<Reviewed> {
        let op = self.operation;
        let target = ShellTarget::read(&self.target)?;
        if let Some(bytes) = &target.bytes {
            shell_plan::managed_range(shell_plan::decode(bytes)?)?;
        }
        let mut plan = ChangePlan {
            operation: op,
            target,
            after: None,
            snapshot: None,
            label: op.title().into(),
            consume: false,
            notice: None,
            legacy: None,
            restore_mode: None,
            theme_id: None,
        };
        if op == Operation::Apply {
            let theme = self
                .theme
                .ok_or_else(|| shell_plan::shell_error("Select a theme first"))?;
            if !self.paths.data.is_absolute() {
                return Err(shell_plan::shell_error(
                    "No durable application data directory is available",
                ));
            }
            let resolved = self
                .client
                .resolve(&theme, &self.paths.cache, &self.paths.data, false)
                .await?;
            themes::validate_portable(&resolved.bytes)?;
            let executable = shell_plan::find_renderer()?;
            let stamp = recovery::executable_stamp(&executable)?;
            let scratch = super::preview_state::scratch(&resolved.bytes)?;
            crate::preview::render(&executable, scratch.path(), self.shell.name(), self.columns)
                .await?;
            let destination = self
                .paths
                .data
                .join("applied")
                .join(format!("{}.omp.json", resolved.digest()));
            let init = shell_plan::init_line(&self.shell, &executable, &destination)?;
            plan.after = shell_plan::propose(plan.target.bytes.as_deref(), op, Some(&init))?;
            plan.label = format!("Apply {}", theme.name);
            plan.theme_id = Some(theme.id());
            plan.snapshot = Some(Snapshot {
                bytes: resolved.bytes,
                source: resolved.source,
                destination,
                executable,
                executable_stamp: stamp,
            });
        } else if op == Operation::Undo {
            recovery::prepare_undo(&mut plan, &self.paths.data)?;
        } else {
            plan.after = shell_plan::propose(plan.target.bytes.as_deref(), op, None)?;
            if op == Operation::HardRevert {
                if plan.after != plan.target.bytes {
                    if let Some(bytes) = &plan.after {
                        shell_plan::check_shell_syntax(&self.shell, bytes).await?;
                    }
                }
                plan.notice = Some("Removes the managed block and matching Oh My Posh lines, including matching comments.".into());
            }
        }
        let details = shell_plan::diff(plan.target.bytes.as_deref(), plan.after.as_deref());
        Ok(Reviewed {
            plan,
            details,
            shell: self.shell.name().into(),
            origin: self.origin,
        })
    }
}

impl App {
    pub fn prepare_review(&mut self, operation: Operation) {
        if !matches!(self.review, Review::Idle) {
            return;
        }
        let origin = self.mode;
        let target = match &self.shell_target {
            Ok(target) => target.clone(),
            Err(e) => {
                self.show_message(e.clone(), true, origin);
                return;
            }
        };
        let theme = self.preview_theme().cloned();
        if operation == Operation::Apply && theme.is_none() {
            return;
        }
        let prepare = Preparation {
            operation,
            origin,
            theme,
            target,
            shell: self.shell.clone(),
            paths: self.paths.clone(),
            client: self.client.clone(),
            columns: self.preview_columns(),
        };
        self.review = Review::Preparing {
            task: tokio::spawn(prepare.prepare()),
            origin,
            label: operation.title().into(),
        };
        self.mode = Mode::Review;
        self.scroll = 0;
        self.review_can_confirm = false;
    }

    pub fn cancel_review(&mut self) {
        if matches!(self.review, Review::Committing { .. }) {
            return;
        }
        let origin = self.review.origin();
        if let Review::Preparing { task, .. } = std::mem::replace(&mut self.review, Review::Idle) {
            task.abort();
        }
        if let Some(origin) = origin {
            self.mode = origin;
        }
        self.scroll = 0;
    }

    pub fn confirm_review(&mut self) {
        if !self.review_can_confirm || !matches!(self.review, Review::Ready(_)) {
            return;
        }
        let Review::Ready(review) = std::mem::replace(&mut self.review, Review::Idle) else {
            return;
        };
        let Reviewed { plan, origin, .. } = *review;
        if self.dry_run {
            self.show_message(
                "Dry run complete. No shell file was changed.",
                false,
                origin,
            );
            return;
        }
        let label = plan.label.clone();
        let target = plan.target.resolved.clone();
        let data = self.paths.data.clone();
        self.review = Review::Committing {
            task: tokio::task::spawn_blocking(move || recovery::commit(plan, &data, false)),
            label,
            target,
            origin,
        };
    }

    pub async fn poll_review(&mut self) {
        let completed = match &self.review {
            Review::Preparing { task, .. } => task.is_finished(),
            Review::Committing { task, .. } => task.is_finished(),
            _ => false,
        };
        if !completed {
            return;
        }
        match std::mem::replace(&mut self.review, Review::Idle) {
            Review::Preparing { task, origin, .. } => {
                match task.await.map_err(worker_error).and_then(|result| result) {
                    Ok(review) if review.plan.after == review.plan.target.bytes => {
                        self.show_message("No changes needed.", false, origin);
                    }
                    Ok(review) => {
                        self.review = Review::Ready(Box::new(review));
                    }
                    Err(error) => self.show_message(error.to_string(), true, origin),
                }
            }
            Review::Committing {
                task,
                label,
                target,
                origin,
            } => {
                match task.await.map_err(worker_error).and_then(|result| result) {
                    Ok(outcome) => {
                        self.reconcile_active();
                        if let Some(active) = &self.theme_state.active {
                            self.config.last_applied = self
                                .theme_state
                                .themes
                                .iter()
                                .find(|theme| theme.id() == *active)
                                .map(|theme| theme.name.clone())
                                .or(self.config.last_applied.take());
                            self.save_config();
                        }
                        let result = if outcome.changed {
                            format!("{label} completed.\n{}\nOpen a new terminal. Use u to review undo.", target.display())
                        } else {
                            "No change needed.".into()
                        };
                        let message = outcome.warning.map_or_else(
                            || result.clone(),
                            |warning| format!("{result}\n{warning}"),
                        );
                        self.show_message(message, false, origin);
                    }
                    Err(error) => self.show_message(error.to_string(), true, origin),
                }
            }
            _ => {}
        }
    }
}
