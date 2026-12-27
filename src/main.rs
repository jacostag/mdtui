mod app;
mod config;
mod harper;
mod kitty;
mod markdown;
mod preview;
mod search;
mod theme;
mod ui;
mod watcher;

use std::io;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use anyhow::Result;
use clap::Parser;
use crossterm::event::{self, Event, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use crate::app::{App, AppAction};
use crate::config::Config;

/// Mdtui — a fast Markdown TUI viewer & searcher built with Ratatui & fff-search.
#[derive(Parser, Debug)]
#[command(name = "mdtui", version, about)]
struct Cli {
    /// Directory or Markdown file to open (defaults to current directory)
    #[arg(default_value = ".")]
    path: PathBuf,

    /// Render a Markdown file as 24-bit ANSI to stdout (for Yazi previewers / pipes)
    #[arg(long)]
    preview: bool,

    /// Column width for --preview layout (tables, rules, code headers)
    #[arg(long, default_value_t = 80)]
    width: u16,

    /// Maximum lines to output in --preview mode (0 = unlimited)
    #[arg(long, default_value_t = 0)]
    height: usize,

    /// Number of rendered lines to skip in --preview mode
    #[arg(long, default_value_t = 0)]
    scroll: usize,

    /// Override theme name for --preview mode (defaults to config.toml theme)
    #[arg(long)]
    theme: Option<String>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let config = Config::load();

    if cli.preview {
        let rendered = preview::render_preview(
            &cli.path,
            cli.width,
            cli.height,
            cli.scroll,
            cli.theme.as_deref(),
            &config,
        )?;
        println!("{rendered}");
        return Ok(());
    }

    // Ensure terminal state is restored if a panic occurs.
    let orig_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = restore_terminal();
        orig_hook(info);
    }));

    let mut terminal = setup_terminal()?;
    let mut app = App::new(cli.path, config);

    let run_res = run_event_loop(&mut terminal, &mut app);
    let _ = restore_terminal();
    run_res
}

fn setup_terminal() -> Result<Terminal<CrosstermBackend<io::Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    Ok(Terminal::new(backend)?)
}

fn restore_terminal() -> Result<()> {
    disable_raw_mode()?;
    execute!(io::stdout(), LeaveAlternateScreen)?;
    Ok(())
}

fn run_event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> Result<()> {
    loop {
        app.tick();

        let mut osc66_overlays = Vec::new();
        terminal.draw(|frame| {
            osc66_overlays = ui::render(frame, app);
        })?;
        // Emit deferred Kitty OSC 66 text-sizing sequences after Ratatui flushes its grid.
        let _ = kitty::flush_osc66_overlays(&osc66_overlays);

        if event::poll(Duration::from_millis(80))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    match app.handle_key(key) {
                        AppAction::None => {}
                        AppAction::Quit => break,
                        AppAction::OpenEditor { path, line } => {
                            launch_editor_suspended(terminal, app, &path, line)?;
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn launch_editor_suspended(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
    path: &std::path::Path,
    line: usize,
) -> Result<()> {
    let (editor, args) = app.config.resolve_editor_command(path, line);
    restore_terminal()?;
    let status = Command::new(&editor).args(&args).status();
    *terminal = setup_terminal()?;
    terminal.clear()?;
    match status {
        Ok(s) if s.success() => {
            app.reload_active_file();
        }
        Ok(s) => {
            app.reload_active_file();
            app.status_message = format!("{editor} exited with {s}");
        }
        Err(e) => {
            app.status_message = format!("Failed to launch {editor}: {e}");
        }
    }
    Ok(())
}
