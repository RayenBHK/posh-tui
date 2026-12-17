mod app;
mod core;
mod input;
mod preview;
mod search;
mod terminal;
mod ui;

use app::{App, AppPaths, Mode, Review};
use clap::{CommandFactory, Parser};
use clap_complete::{generate, Shell as CompletionShell};
use core::config::Config;
use core::shell::Shell;
use core::themes::ThemeClient;
use crossterm::event::{self, Event, KeyCode};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::{io, path::PathBuf, time::Duration};

#[derive(Parser, Debug)]
#[command(name = "posh-tui", author, version, about, long_about = None)]
pub struct Cli {
    /// Review shell changes without writing persistent files
    #[arg(long)]
    dry_run: bool,

    /// Generate shell completions
    #[arg(long, value_enum)]
    generate_completions: Option<CompletionShell>,
}

#[tokio::main]
async fn main() -> core::error::Result<()> {
    let cli = Cli::parse();
    if let Some(shell) = cli.generate_completions {
        let mut command = Cli::command();
        let name = command.get_name().to_string();
        generate(shell, &mut command, name, &mut io::stdout());
        return Ok(());
    }

    let config_path = Config::config_path();
    let (config, error) = match &config_path {
        Ok(path) => app::load_config(path),
        Err(e) => (Config::default(), Some(e.to_string())),
    };
    let paths = AppPaths {
        config: config_path.unwrap_or_default(),
        cache: dirs_next::cache_dir()
            .unwrap_or_else(|| PathBuf::from(".cache"))
            .join("posh-tui/themes"),
        data: dirs_next::data_dir()
            .map(|dir| dir.join("posh-tui"))
            .unwrap_or_default(),
    };
    let detected = Shell::detect();
    let target = detected
        .as_ref()
        .map_err(ToString::to_string)
        .and_then(|s| s.rc_path().map_err(|e| e.to_string()));
    let mut app = App::new(
        paths,
        config,
        ThemeClient::production()?,
        detected.unwrap_or(Shell::Unknown("unconfigured shell".into())),
        target,
        cli.dry_run,
    );
    if let Some(error) = error {
        app.disable_config_save(&error);
        app.show_message(
            format!(
                "Preferences are in read-only recovery mode. Fix the file and restart.\n{error}"
            ),
            true,
            Mode::Normal,
        );
    }
    app.initial_catalogue();
    let mut session = terminal::Session::new();
    session.enter()?;
    let mut term = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let result = run_app(&mut term, &mut session, &mut app).await;
    app.cancel_background();
    app.flush_config(true);
    let cleanup = session.leave();
    result?;
    cleanup?;
    if let Some(warning) = app.config_warning {
        eprintln!("{warning}");
    }
    Ok(())
}

async fn run_app(
    term: &mut Terminal<CrosstermBackend<io::Stdout>>,
    session: &mut terminal::Session,
    app: &mut App,
) -> core::error::Result<()> {
    let mut start = true;
    loop {
        app.poll_refresh().await;
        app.poll_review().await;
        if app.should_quit && !matches!(app.review, Review::Committing { .. }) {
            return Ok(());
        }
        if app.mode == Mode::Normal {
            if let Some(result) = app.take_editor().await {
                match result {
                    Ok(draft) => {
                        let editor = std::env::var("VISUAL")
                            .or_else(|_| std::env::var("EDITOR"))
                            .unwrap_or_else(|_| "nano".into());
                        let command = draft.command(&editor);
                        if let Ok(mut command) = command {
                            app.cancel_preview();
                            session.leave()?;
                            let status = command.status();
                            session.enter()?;
                            term.clear()?;
                            match draft.finish(status) {
                                Ok(()) => app.schedule_preview(true, true),
                                Err(e) => app.show_message(e.to_string(), true, Mode::Normal),
                            }
                        } else if let Err(error) = command {
                            app.show_message(
                                format!("{error}. Draft preserved at {}", draft.path.display()),
                                true,
                                Mode::Normal,
                            );
                        }
                    }
                    Err(e) => app.show_message(e.to_string(), true, Mode::Normal),
                }
            }
        }
        let size = term.size()?;
        app.update_dimensions(
            size.width,
            ui::screens::main_screen::preview_width(size.width),
        );
        app.poll_preview().await;
        app.tick();
        term.draw(|frame| ui::draw(frame, app))?;
        if start {
            app.start_refresh();
            start = false;
        }
        if !event::poll(Duration::from_millis(33))? {
            continue;
        }
        match event::read()? {
            Event::Key(key) => {
                if app.review_can_confirm && key.code == KeyCode::Enter {
                    let size = term.size()?;
                    app.review_can_confirm = ui::overlays::has_room(size.width, size.height);
                }
                input::handle_key_event(app, key);
            }
            Event::Mouse(mouse) => input::handle_mouse(app, mouse),
            Event::Resize(..) => term.autoresize()?,
            _ => {}
        }
    }
}
