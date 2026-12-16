use crossterm::{
    cursor::Show,
    event::{DisableMouseCapture, EnableMouseCapture},
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::io;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

const RAW: u8 = 1;
const SCREEN: u8 = 2;
const MOUSE: u8 = 4;

pub struct Session {
    state: Arc<AtomicU8>,
}

impl Session {
    pub fn new() -> Self {
        let state = Arc::new(AtomicU8::new(0));
        let panic_state = Arc::clone(&state);
        let owner = std::thread::current().id();
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if std::thread::current().id() == owner {
                let _ = restore(&panic_state);
            }
            hook(info);
        }));
        Self { state }
    }

    pub fn enter(&mut self) -> io::Result<()> {
        self.state.fetch_or(RAW, Ordering::Relaxed);
        terminal::enable_raw_mode()?;
        self.state.fetch_or(SCREEN, Ordering::Relaxed);
        execute!(io::stdout(), EnterAlternateScreen)?;
        self.state.fetch_or(MOUSE, Ordering::Relaxed);
        execute!(io::stdout(), EnableMouseCapture)?;
        Ok(())
    }

    pub fn leave(&mut self) -> io::Result<()> {
        restore(&self.state)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.leave();
    }
}

fn restore(state: &AtomicU8) -> io::Result<()> {
    let flags = state.swap(0, Ordering::Relaxed);
    if flags == 0 {
        return Ok(());
    }
    let mut output = io::stdout();
    let mouse = if flags & MOUSE != 0 {
        execute!(output, DisableMouseCapture)
    } else {
        Ok(())
    };
    let screen = if flags & SCREEN != 0 {
        execute!(output, LeaveAlternateScreen)
    } else {
        Ok(())
    };
    let cursor = execute!(output, Show);
    let raw = if flags & RAW != 0 {
        terminal::disable_raw_mode()
    } else {
        Ok(())
    };
    mouse.and(screen).and(cursor).and(raw)
}
