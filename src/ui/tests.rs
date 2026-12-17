use super::*;
use crate::app::{fixture_app, PreviewStatus, Review, View};
use crate::core::{
    recovery::ChangePlan,
    shell_plan::{self, Operation, ShellTarget},
    themes::Theme,
};
use crate::input::{handle_key_event, handle_mouse};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::{
    backend::TestBackend,
    style::Color,
    text::{Line, Span, Text},
    Terminal,
};

fn fixture(root: &tempfile::TempDir, names: &[&str]) -> App {
    let themes = names
        .iter()
        .map(|name| Theme::from_filename(&format!("{name}.omp.json")).unwrap())
        .collect();
    let mut app = fixture_app(root, themes, Default::default());
    app.config.hide_font_warning = true;
    app
}

fn render(terminal: &mut Terminal<TestBackend>, app: &mut App, width: u16, height: u16) -> String {
    terminal.backend_mut().resize(width, height);
    app.update_dimensions(width, screens::main_screen::preview_width(width));
    terminal.draw(|frame| draw(frame, app)).unwrap();
    let buffer = terminal.backend().buffer();
    let mut screen = String::new();
    for y in 0..height {
        for x in 0..width {
            screen.push_str(buffer.cell((x, y)).unwrap().symbol());
        }
        screen.push('\n');
    }
    screen
}

fn press(app: &mut App, key: KeyCode) {
    handle_key_event(app, KeyEvent::new(key, KeyModifiers::NONE));
}

#[tokio::test]
async fn test_ui_snapshot() {
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&root, &["theme1", "theme2"]);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    insta::assert_snapshot!(render(&mut terminal, &mut app, 80, 24));
}

#[tokio::test]
async fn browser_uses_available_columns_without_changing_selection() {
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&root, &["alpha", "beta-very-long-theme-name"]);
    let mut terminal = Terminal::new(TestBackend::new(60, 16)).unwrap();
    press(&mut app, KeyCode::Down);
    let selected = app.selected_theme().unwrap().id();
    app.theme_state.active = Some(selected.clone());
    let name = app.selected_theme().unwrap().name.clone();
    app.config.favourites.insert(name);

    for (width, height) in [(60, 16), (71, 16), (72, 16), (80, 24), (120, 30), (220, 45)] {
        let screen = render(&mut terminal, &mut app, width, height);
        assert!(screen.contains("> [AF] beta"), "{screen}");
        assert!(
            screen.contains("?: help") && screen.contains("Enter: apply"),
            "{screen}"
        );
        assert_eq!(screen.contains("preview:"), width >= 72, "{screen}");
        assert_eq!(app.selected_theme().unwrap().id(), selected);
    }
    let screen = render(&mut terminal, &mut app, 60, 16);
    assert!(screen.contains("beta-very-long-theme-name") && screen.contains("Tab: preview"));
    press(&mut app, KeyCode::Tab);
    let screen = render(&mut terminal, &mut app, 60, 16);
    assert!(screen.contains("preview: beta-very-long-theme-name"));
    assert!(screen.contains("Tab: list") && !screen.contains("themes ("));
    assert_eq!(app.preview_state.preview_width, 58);
    assert!(render(&mut terminal, &mut app, 120, 30).contains("themes ("));
    assert!(render(&mut terminal, &mut app, 60, 16).contains("Tab: list"));
    press(&mut app, KeyCode::Char('/'));
    assert!(render(&mut terminal, &mut app, 60, 16).contains("themes ("));
    press(&mut app, KeyCode::Enter);
    assert!(render(&mut terminal, &mut app, 60, 16).contains("Tab: list"));
    assert_eq!(app.selected_theme().unwrap().id(), selected);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char(' '));
    assert!(render(&mut terminal, &mut app, 60, 16).contains("preview: beta"));
}

fn open_review(app: &mut App, path: &std::path::Path, details: String) {
    let plan = ChangePlan {
        operation: Operation::Apply,
        target: ShellTarget::read(path).unwrap(),
        after: None,
        snapshot: None,
        label: "Apply alpha".into(),
        consume: false,
        notice: None,
        legacy: None,
        restore_mode: None,
        theme_id: None,
    };
    app.review = Review::Ready(Box::new(crate::app::Reviewed {
        plan,
        details,
        shell: "Bash".into(),
        origin: Mode::Normal,
    }));
    app.mode = Mode::Review;
}

#[tokio::test]
async fn review_reaches_every_diff_row_with_actions_pinned() {
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&root, &["alpha", "beta"]);
    let selected = app.selected_theme().unwrap().id();
    let mut terminal = Terminal::new(TestBackend::new(60, 16)).unwrap();
    let directory = root.path().join("長いディレクトリ名".repeat(5));
    std::fs::create_dir(&directory).unwrap();
    let path = directory.join("end-of-review-path");
    let original = b"# original\n";
    std::fs::write(&path, original).unwrap();
    let after: String = (0..160)
        .map(|row| format!("change_{row:03}_end\n"))
        .collect();
    open_review(
        &mut app,
        &path,
        shell_plan::diff(Some(original), Some(after.as_bytes())),
    );

    for (width, height) in [(32, 8), (60, 16), (80, 24), (120, 30), (220, 45)] {
        press(&mut app, KeyCode::Home);
        let mut visited = String::new();
        loop {
            let previous = app.scroll;
            let screen = render(&mut terminal, &mut app, width, height);
            assert!(screen.contains("Apply alpha"), "{screen}");
            assert!(screen.contains("Enter: confirm   Esc: cancel"), "{screen}");
            assert!(app.review_can_confirm);
            visited.push_str(&screen);
            if app.scroll < previous {
                break;
            }
            press(&mut app, KeyCode::PageDown);
        }
        assert!(visited.contains("長 い"));
        assert!(visited
            .replace(['\n', '│', ' '], "")
            .contains("end-of-review-path"));
        for row in 0..160 {
            assert!(
                visited.contains(&format!("change_{row:03}_end")),
                "row {row} at {width}×{height}"
            );
        }
        assert_eq!(app.selected_theme().unwrap().id(), selected);
    }
    for (width, height) in [(31, 8), (32, 7), (17, 5)] {
        let screen = render(&mut terminal, &mut app, width, height);
        assert!(
            screen.contains("Resize or Esc") && !screen.contains("confirm"),
            "{screen}"
        );
        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.review, Review::Ready(_)));
        assert_eq!(std::fs::read(&path).unwrap(), original);
    }
    let screen = render(&mut terminal, &mut app, 60, 16);
    assert!(screen.contains("Esc: cancel") && screen.contains("Enter: confirm"));
    press(&mut app, KeyCode::End);
    let screen = render(&mut terminal, &mut app, 60, 16);
    assert!(screen.contains("change_159_end"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.mode, Mode::Normal);
    assert_eq!(app.selected_theme().unwrap().id(), selected);
}

#[tokio::test]
async fn dialog_scroll_handles_more_than_u16_rows() {
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&root, &[]);
    let mut terminal = Terminal::new(TestBackend::new(60, 16)).unwrap();
    app.show_message(
        format!("Previous detail\n{}last detail", "row\n".repeat(66_000)),
        true,
        Mode::Normal,
    );
    press(&mut app, KeyCode::End);
    let screen = render(&mut terminal, &mut app, 60, 16);
    assert!(screen.contains("last detail") && screen.contains("/66002"));
    assert!(app.scroll > usize::from(u16::MAX));
}

#[tokio::test]
async fn help_and_multiline_errors_scroll_and_clamp_on_resize() {
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&root, &["alpha"]);
    let mut terminal = Terminal::new(TestBackend::new(60, 16)).unwrap();
    press(&mut app, KeyCode::Char('?'));
    let first = render(&mut terminal, &mut app, 60, 16);
    assert!(first.contains(" Help ") && first.contains("Esc: close"));
    assert!(first.contains("1-9/") && !first.contains("Ctrl+C"));
    press(&mut app, KeyCode::PageDown);
    assert_eq!(app.scroll, 9);
    let wheel = MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column: 12,
        row: 5,
        modifiers: KeyModifiers::NONE,
    };
    handle_mouse(&mut app, wheel);
    assert_eq!(app.scroll, 10);
    press(&mut app, KeyCode::End);
    let end = render(&mut terminal, &mut app, 60, 16);
    assert!(end.contains("Ctrl+C") && end.contains("Esc: close"));
    let expanded = render(&mut terminal, &mut app, 220, 45);
    assert_eq!(app.scroll, 0);
    assert!(expanded.contains("Select a theme") && expanded.contains("Ctrl+C"));
    press(&mut app, KeyCode::Esc);

    app.show_message(
        format!(
            "Failure on the first line\n{}\nFinal diagnostic",
            "界e\u{301}".repeat(250)
        ),
        true,
        Mode::Normal,
    );
    let error = render(&mut terminal, &mut app, 60, 16);
    assert!(error.contains("Failure on the first line") && error.contains("界 e\u{301}"));
    press(&mut app, KeyCode::End);
    let end = render(&mut terminal, &mut app, 60, 16);
    assert!(end.contains("Final diagnostic") && end.contains("Esc: close"));
    press(&mut app, KeyCode::PageUp);
    assert_eq!(app.scroll, 0);
}

#[tokio::test]
async fn preview_and_input_respect_wide_graphemes() {
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&root, &["alpha"]);
    let mut terminal = Terminal::new(TestBackend::new(60, 16)).unwrap();
    render(&mut terminal, &mut app, 60, 16);
    press(&mut app, KeyCode::Tab);
    let line = Line::from(vec![
        Span::styled("abc界e", Color::Green),
        Span::styled(format!("\u{301}{}TAIL", "🧪".repeat(30)), Color::Yellow),
    ]);
    app.preview_state.status = PreviewStatus::Ready {
        text: Text::from(line),
        output: String::new(),
        fallback: false,
        revision: "0".repeat(64),
    };
    press(&mut app, KeyCode::Char('>'));
    let screen = render(&mut terminal, &mut app, 60, 16);
    let prompt = screen.lines().nth(4).unwrap();
    assert!(prompt.starts_with("│ e\u{301}🧪"), "{screen}");
    assert_eq!(
        terminal.backend().buffer().cell((2, 4)).unwrap().fg,
        Color::Green
    );
    assert!(screen.contains("5-62/70") && !prompt.contains("5-62/70"));
    for _ in 0..20 {
        press(&mut app, KeyCode::Char('>'));
    }
    let screen = render(&mut terminal, &mut app, 60, 16);
    assert!(screen.lines().nth(4).unwrap().contains("TAIL"));
    assert_eq!(app.preview_state.scroll_offset, 12);

    press(&mut app, KeyCode::Char('/'));
    app.search_state.search_query = format!("{}e\u{301}", "界".repeat(60));
    let screen = render(&mut terminal, &mut app, 60, 16);
    assert!(screen.lines().nth(1).unwrap().contains("e\u{301}_"));
    press(&mut app, KeyCode::Backspace);
    assert!(app.search_state.search_query.ends_with("界"));

    app.apply_search(String::new());
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('p'));
    app.immersive_state.imm_input = format!("{}e\u{301}", "界".repeat(60));
    let screen = render(&mut terminal, &mut app, 60, 16);
    assert!(screen.contains("Ctrl+A: apply"));
    assert!(screen.lines().last().unwrap().contains("e\u{301}█"));
    press(&mut app, KeyCode::Backspace);
    assert!(app.immersive_state.imm_input.ends_with("界"));
}

#[tokio::test]
async fn empty_and_offline_views_are_explained_in_text() {
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&root, &["alpha"]);
    let mut terminal = Terminal::new(TestBackend::new(60, 16)).unwrap();
    app.toggle_view(View::Favourites);
    assert!(render(&mut terminal, &mut app, 60, 16).contains("No favourites"));
    app.toggle_view(View::Recent);
    assert!(render(&mut terminal, &mut app, 60, 16).contains("No recent themes"));
    app.toggle_view(View::Recent);
    app.apply_search("nothing".into());
    assert!(render(&mut terminal, &mut app, 60, 16).contains("No matching themes"));
    app.apply_search(String::new());
    app.offline = true;
    assert!(render(&mut terminal, &mut app, 60, 16).contains("[!] alpha"));
    press(&mut app, KeyCode::Tab);
    assert!(render(&mut terminal, &mut app, 60, 16).contains("Theme file unavailable offline"));
    press(&mut app, KeyCode::Tab);
    app.replace_catalogue(Vec::new());
    app.catalogue_notice = Some("Catalogue unavailable. Press r to retry.".into());
    let screen = render(&mut terminal, &mut app, 60, 16);
    assert!(screen.contains("Could not load themes") && screen.contains("r to retry"));
}
