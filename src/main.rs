use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Parser, ValueEnum};
use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use mdtui::app::{App, AppAction};
use mdtui::config::Config;
use mdtui::{kitty, preview, ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum PagingMode {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ColorMode {
    Auto,
    Always,
    Never,
}

/// Mdtui — a fast Markdown TUI viewer, searcher, and pager built with Ratatui & fff-search.
#[derive(Parser, Debug)]
#[command(name = "mdtui", version, about)]
struct Cli {
    /// Directory, Markdown file, or '-' for stdin (defaults to current directory)
    #[arg(default_value = ".")]
    path: PathBuf,

    /// Open in built-in pager mode (sidebar closed, folding & search enabled)
    #[arg(short = 'p', long)]
    pager: bool,

    /// Pipe ANSI-rendered Markdown into $PAGER (falls back to `less -R`)
    #[arg(long)]
    external_pager: bool,

    /// Control paging behavior (auto: quit if one screen or non-TTY when in pager/stdin mode)
    #[arg(long, value_enum)]
    paging: Option<PagingMode>,

    /// Control ANSI color output in preview/cat/external-pager modes
    #[arg(long, value_enum, default_value_t = ColorMode::Auto)]
    color: ColorMode,

    /// Render a Markdown file as 24-bit ANSI to stdout (for Yazi previewers / pipes)
    #[arg(long)]
    preview: bool,

    /// Column width for --preview / cat / external-pager layout (defaults to terminal width)
    #[arg(long)]
    width: Option<u16>,

    /// Maximum lines to output in --preview mode (0 = unlimited)
    #[arg(long, default_value_t = 0)]
    height: usize,

    /// Number of rendered lines to skip in --preview mode
    #[arg(long, default_value_t = 0)]
    scroll: usize,

    /// Override theme name for preview/pager mode (defaults to config.toml theme)
    #[arg(long)]
    theme: Option<String>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut config = Config::load();

    if let Some(ref theme_name) = cli.theme {
        config.theme = theme_name.clone();
        config.use_terminal_theme = false;
    }

    let stdin_is_dash = cli.path.as_os_str() == "-";
    let stdin_piped = !io::stdin().is_terminal();
    let reading_stdin = stdin_is_dash || (stdin_piped && cli.path.as_os_str() == ".");
    let stdout_tty = io::stdout().is_terminal();
    let (term_w, term_h) = crossterm::terminal::size().unwrap_or((80, 24));
    let layout_width = cli.width.unwrap_or(term_w.max(20));

    // Dedicated Yazi / pipe preview mode
    if cli.preview {
        let use_color = resolve_color(cli.color, true);
        let (label, raw) = read_input(&cli.path, reading_stdin)?;
        let (rendered, _) = preview::render_preview_text(
            &label,
            &raw,
            layout_width,
            cli.height,
            cli.scroll,
            cli.theme.as_deref(),
            use_color,
            &config,
        );
        println!("{rendered}");
        return Ok(());
    }

    // Determine whether we are acting as a bat/cat/less-style pager
    let pager_requested = cli.pager || cli.external_pager || cli.paging.is_some() || reading_stdin;
    if pager_requested {
        let paging = cli.paging.unwrap_or(PagingMode::Auto);
        let (label, raw) = read_input(&cli.path, reading_stdin)?;

        let (plain_or_ansi, total_lines) = preview::render_preview_text(
            &label,
            &raw,
            layout_width,
            0,
            cli.scroll,
            cli.theme.as_deref(),
            resolve_color(
                cli.color,
                stdout_tty || (cli.external_pager && paging != PagingMode::Never),
            ),
            &config,
        );

        let fits_one_screen = total_lines <= term_h.saturating_sub(1) as usize;
        let should_print_directly = match paging {
            PagingMode::Never => true,
            PagingMode::Auto => !stdout_tty || fits_one_screen,
            PagingMode::Always => false,
        };

        if should_print_directly {
            println!("{plain_or_ansi}");
            return Ok(());
        }

        if cli.external_pager {
            let (ansi, _) = preview::render_preview_text(
                &label,
                &raw,
                layout_width,
                0,
                cli.scroll,
                cli.theme.as_deref(),
                resolve_color(cli.color, true),
                &config,
            );
            return preview::pipe_to_external_pager(&ansi);
        }

        // Fall through to built-in Mdtui viewer in focused pager mode (sidebar closed)
        config.sidebar_open = false;
        let orig_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = restore_terminal();
            orig_hook(info);
        }));
        let mut terminal = setup_terminal()?;
        let mut app = if reading_stdin {
            App::new_from_text("stdin", raw, config)
        } else {
            App::new(cli.path, config)
        };
        let run_res = run_event_loop(&mut terminal, &mut app);
        let _ = restore_terminal();
        return run_res;
    }

    // Standard full Mdtui application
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

fn resolve_color(mode: ColorMode, default_on: bool) -> bool {
    match mode {
        ColorMode::Always => true,
        ColorMode::Never => false,
        ColorMode::Auto => default_on,
    }
}

fn read_input(path: &PathBuf, reading_stdin: bool) -> Result<(PathBuf, String)> {
    if reading_stdin {
        let mut buf = String::new();
        io::stdin()
            .read_to_string(&mut buf)
            .context("Failed to read Markdown from stdin")?;
        Ok((PathBuf::from("stdin.md"), buf))
    } else {
        let raw = fs::read_to_string(path)
            .with_context(|| format!("Failed to read {}", path.display()))?;
        Ok((path.clone(), raw))
    }
}

fn setup_terminal() -> Result<Terminal<CrosstermBackend<io::Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    Ok(Terminal::new(backend)?)
}

fn restore_terminal() -> Result<()> {
    disable_raw_mode()?;
    execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture)?;
    Ok(())
}

fn run_event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> Result<()> {
    let mut dirty = true;
    let mut prev_osc66: Vec<(u16, u16, u16, String)> = Vec::new();
    let mut prev_scroll = app.scroll;
    let mut prev_active_row = app.active_row;
    loop {
        if app.tick() {
            dirty = true;
        }

        if dirty {
            let sync = app.kitty.text_sizing || app.kitty.images;
            if sync {
                let mut out = io::stdout().lock();
                let _ = out.write_all(b"\x1b[?2026h");
                let _ = out.flush();
            }
            if app.needs_terminal_clear
                || (app.kitty.images && app.scroll != prev_scroll)
                || (sync && app.active_row != prev_active_row)
            {
                let _ = kitty::clear_graphics(app.kitty.images);
                terminal.clear()?;
                app.needs_terminal_clear = false;
            }
            let mut osc66_overlays = Vec::new();
            terminal.draw(|frame| {
                osc66_overlays = ui::render(frame, app);
            })?;
            let next_osc66: Vec<(u16, u16, u16, String)> = osc66_overlays
                .iter()
                .map(|o| (o.col, o.row, o.max_cols, o.text.clone()))
                .collect();
            // If OSC 66 placements moved or disappeared, clear once so no scaled glyphs linger.
            if !prev_osc66.is_empty() && next_osc66 != prev_osc66 {
                terminal.clear()?;
                terminal.draw(|frame| {
                    osc66_overlays = ui::render(frame, app);
                })?;
            }
            // Emit deferred Kitty OSC 66 text-sizing sequences and GIF animations after Ratatui flushes its grid.
            let _ = kitty::flush_osc66_overlays(&osc66_overlays);
            for overlay in &app.gif_overlays {
                if let Some(anim) = app.gif_cache.get(&overlay.path).and_then(Option::as_ref) {
                    let _ = kitty::draw_kitty_animation(overlay.rect, anim);
                }
            }
            if sync {
                let mut out = io::stdout().lock();
                let _ = out.write_all(b"\x1b[?2026l");
                let _ = out.flush();
            }
            prev_osc66 = next_osc66;
            prev_scroll = app.scroll;
            prev_active_row = app.active_row;
            dirty = false;
        }

        if event::poll(Duration::from_millis(50))? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    match app.handle_key(key) {
                        AppAction::None => {}
                        AppAction::Quit => break,
                        AppAction::OpenEditor { path, line } => {
                            launch_editor_suspended(terminal, app, &path, line)?;
                        }
                    }
                    if let Some((path, line)) = app.pending_editor.take() {
                        launch_editor_suspended(terminal, app, &path, line)?;
                    }
                    dirty = true;
                }
                Event::Mouse(mouse) => {
                    if app.handle_mouse(mouse) {
                        if let Some((path, line)) = app.pending_editor.take() {
                            launch_editor_suspended(terminal, app, &path, line)?;
                        }
                        dirty = true;
                    }
                }
                Event::Resize(_, _) => {
                    app.needs_terminal_clear = true;
                    dirty = true;
                }
                _ => {}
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_defaults() {
        let cli = Cli::try_parse_from(["mdtui"]).expect("default CLI args should parse");
        assert_eq!(cli.path, PathBuf::from("."));
        assert_eq!(cli.color, ColorMode::Auto);
        assert!(!cli.preview);
        assert!(!cli.pager);
        assert!(!cli.external_pager);
        assert_eq!(cli.paging, None);
        assert_eq!(cli.height, 0);
        assert_eq!(cli.scroll, 0);
        assert_eq!(cli.width, None);
        assert_eq!(cli.theme, None);
    }

    #[test]
    fn cli_parses_preview_and_pager_flags() {
        let cli = Cli::try_parse_from([
            "mdtui",
            "--preview",
            "--width",
            "100",
            "--height",
            "25",
            "--scroll",
            "5",
            "--color",
            "never",
            "--theme",
            "nord",
            "README.md",
        ])
        .expect("preview CLI args should parse");
        assert!(cli.preview);
        assert_eq!(cli.width, Some(100));
        assert_eq!(cli.height, 25);
        assert_eq!(cli.scroll, 5);
        assert_eq!(cli.color, ColorMode::Never);
        assert_eq!(cli.theme.as_deref(), Some("nord"));
        assert_eq!(cli.path, PathBuf::from("README.md"));

        let pager =
            Cli::try_parse_from(["mdtui", "-p", "--paging", "always", "--external-pager", "-"])
                .expect("pager CLI args should parse");
        assert!(pager.pager);
        assert!(pager.external_pager);
        assert_eq!(pager.paging, Some(PagingMode::Always));
        assert_eq!(pager.path, PathBuf::from("-"));
    }

    #[test]
    fn resolve_color_handles_all_modes() {
        assert!(resolve_color(ColorMode::Always, false));
        assert!(resolve_color(ColorMode::Always, true));
        assert!(!resolve_color(ColorMode::Never, false));
        assert!(!resolve_color(ColorMode::Never, true));
        assert!(resolve_color(ColorMode::Auto, true));
        assert!(!resolve_color(ColorMode::Auto, false));
    }
}
