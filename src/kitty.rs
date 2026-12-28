use std::io::{self, Write};

use ratatui::style::Color;

use crate::config::{HeadingScale, ProtocolMode};

/// Detected terminal protocol capabilities.
#[derive(Debug, Clone, Copy)]
pub struct KittyCapabilities {
    pub text_sizing: bool,
    pub images: bool,
}

impl KittyCapabilities {
    pub fn detect(text_sizing_mode: ProtocolMode, images_mode: ProtocolMode) -> Self {
        let is_kitty = std::env::var("KITTY_WINDOW_ID").is_ok()
            || std::env::var("TERM")
                .map(|t| t.contains("kitty"))
                .unwrap_or(false);
        let is_ghostty = std::env::var("TERM_PROGRAM")
            .map(|t| t.eq_ignore_ascii_case("ghostty"))
            .unwrap_or(false)
            || std::env::var("GHOSTTY_RESOURCES_DIR").is_ok();
        let is_wezterm = std::env::var("TERM_PROGRAM")
            .map(|t| t.eq_ignore_ascii_case("WezTerm"))
            .unwrap_or(false);

        let text_sizing = match text_sizing_mode {
            ProtocolMode::On => true,
            ProtocolMode::Off => false,
            ProtocolMode::Auto => is_kitty,
        };

        let images = match images_mode {
            ProtocolMode::On => true,
            ProtocolMode::Off => false,
            ProtocolMode::Auto => is_kitty || is_ghostty || is_wezterm,
        };

        Self {
            text_sizing,
            images,
        }
    }
}

/// A deferred Kitty OSC 66 text-sizing draw emitted after Ratatui flushes its buffer.
#[derive(Debug, Clone)]
pub struct Osc66Overlay {
    /// 0-indexed screen column.
    pub col: u16,
    /// 0-indexed screen row.
    pub row: u16,
    /// Maximum terminal cell width available for this heading.
    pub max_cols: u16,
    pub text: String,
    pub scale: HeadingScale,
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
}

/// Flush all queued Kitty OSC 66 overlays directly to stdout after `terminal.draw()`.
pub fn flush_osc66_overlays(overlays: &[Osc66Overlay]) -> io::Result<()> {
    if overlays.is_empty() {
        return Ok(());
    }
    let mut out = io::stdout().lock();
    // Save cursor position once
    write!(out, "\x1b7")?;
    for item in overlays {
        let sanitized = sanitize_osc_payload(&item.text, item.max_cols, item.scale.scale);
        if sanitized.is_empty() {
            continue;
        }
        // Move cursor (1-indexed ANSI CUP)
        write!(out, "\x1b[{};{}H", item.row + 1, item.col + 1)?;
        // Apply color & bold SGR
        if item.bold {
            write!(out, "\x1b[1m")?;
        }
        write_sgr_fg(&mut out, item.fg)?;
        write_sgr_bg(&mut out, item.bg)?;
        // Emit OSC 66 sequence: ESC ] 66 ; metadata ; text ST
        let meta = format_osc66_meta(item.scale);
        write!(out, "\x1b]66;{meta};{sanitized}\x1b\\")?;
        write!(out, "\x1b[0m")?;
    }
    // Restore cursor position
    write!(out, "\x1b8")?;
    out.flush()
}

/// Delete all visible Kitty graphics placements so stale images never linger after file or modal changes.
pub fn clear_graphics(images_enabled: bool) -> io::Result<()> {
    if !images_enabled {
        return Ok(());
    }
    let mut out = io::stdout().lock();
    write!(out, "\x1b_Ga=d,d=A\x1b\\")?;
    out.flush()
}

fn format_osc66_meta(scale: HeadingScale) -> String {
    let s = scale.scale.clamp(1, 7);
    if scale.num > 0 && scale.den > 0 && scale.num <= 15 && scale.den <= 15 {
        format!("s={s}:n={}:d={}", scale.num, scale.den)
    } else {
        format!("s={s}")
    }
}

/// Strip control characters and clip text so it fits within `max_cols` cells at scale `s`
/// and stays within OSC 66's 4096-byte payload cap.
fn sanitize_osc_payload(raw: &str, max_cols: u16, scale: u8) -> String {
    let s = scale.max(1) as usize;
    let max_chars = (max_cols as usize / s).max(1);
    let mut out = String::new();
    let mut chars = 0usize;
    for ch in raw.chars() {
        if ch.is_control() {
            continue;
        }
        if chars >= max_chars {
            if max_chars > 1 {
                out.pop();
                out.push('…');
            }
            break;
        }
        if out.len() + ch.len_utf8() > 4000 {
            break;
        }
        out.push(ch);
        chars += 1;
    }
    out
}

fn write_sgr_fg(out: &mut impl Write, color: Color) -> io::Result<()> {
    match color {
        Color::Rgb(r, g, b) => write!(out, "\x1b[38;2;{r};{g};{b}m"),
        Color::Indexed(i) => write!(out, "\x1b[38;5;{i}m"),
        _ => Ok(()),
    }
}

fn write_sgr_bg(out: &mut impl Write, color: Color) -> io::Result<()> {
    match color {
        Color::Rgb(r, g, b) => write!(out, "\x1b[48;2;{r};{g};{b}m"),
        Color::Indexed(i) => write!(out, "\x1b[48;5;{i}m"),
        _ => Ok(()),
    }
}
