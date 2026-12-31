use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::Result;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;

use crate::config::Config;
use crate::markdown::ParsedDocument;
use crate::theme::Theme;

/// Render Markdown text to ANSI (when `use_color` is true) or plain text.
/// Returns `(rendered_output, total_line_count)`.
#[allow(clippy::too_many_arguments)]
pub fn render_preview_text(
    source_path: &Path,
    raw_text: &str,
    width: u16,
    height: usize,
    scroll: usize,
    theme_override: Option<&str>,
    use_color: bool,
    config: &Config,
) -> (String, usize) {
    let doc = ParsedDocument::parse(source_path.to_path_buf(), raw_text.to_string());

    let theme_name = theme_override.unwrap_or(&config.theme);
    let theme = Theme::by_name(theme_name).with_overrides(&config.theme_overrides);

    let mut code_cache = HashMap::new();
    let rows = doc.render_visual_rows(
        &theme,
        &HashSet::new(),
        &config.kitty.heading_scales,
        false, // Single-height headings for pipes and external pagers
        false, // No raw Kitty image payloads in ANSI streams
        0,
        width.max(20),
        None,
        &[],
        &mut code_cache,
        config.show_code_line_numbers,
        config.wrap_lines,
        config.render_mermaid,
    );

    let total_lines = rows.len();
    let start = scroll.min(total_lines);
    let end = if height == 0 {
        total_lines
    } else {
        start.saturating_add(height).min(total_lines)
    };

    let mut out = String::new();
    for (idx, row) in rows[start..end].iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        if use_color {
            push_ansi_line(&mut out, &row.line);
        } else {
            push_plain_line(&mut out, &row.line);
        }
    }
    (out, total_lines)
}

/// Pipe rendered text into `$PAGER` (falling back to `less -R`), or print to stdout
/// if no external pager can be spawned.
pub fn pipe_to_external_pager(rendered: &str) -> Result<()> {
    let pager_cmd = std::env::var("PAGER")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "less -R".to_string());

    let mut parts = pager_cmd.split_whitespace();
    let Some(bin) = parts.next() else {
        println!("{rendered}");
        return Ok(());
    };
    let mut args: Vec<&str> = parts.collect();
    if bin.ends_with("less")
        && !args
            .iter()
            .any(|a| a.contains('R') || *a == "--RAW-CONTROL-CHARS")
    {
        args.push("-R");
    }

    match Command::new(bin).args(&args).stdin(Stdio::piped()).spawn() {
        Ok(mut child) => {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(rendered.as_bytes());
                let _ = stdin.write_all(b"\n");
            }
            let _ = child.wait();
            Ok(())
        }
        Err(_) => {
            println!("{rendered}");
            Ok(())
        }
    }
}

fn push_plain_line(out: &mut String, line: &Line<'_>) {
    for span in &line.spans {
        out.push_str(&span.content);
    }
}

fn push_ansi_line(out: &mut String, line: &Line<'_>) {
    for span in &line.spans {
        let code = style_to_sgr(span.style);
        if code.is_empty() {
            out.push_str(&span.content);
        } else {
            out.push_str(&code);
            out.push_str(&span.content);
            out.push_str("\x1b[0m");
        }
    }
}

fn style_to_sgr(style: Style) -> String {
    let mut codes: Vec<String> = Vec::new();
    if style.add_modifier.contains(Modifier::BOLD) {
        codes.push("1".to_string());
    }
    if style.add_modifier.contains(Modifier::DIM) {
        codes.push("2".to_string());
    }
    if style.add_modifier.contains(Modifier::ITALIC) {
        codes.push("3".to_string());
    }
    if style.add_modifier.contains(Modifier::UNDERLINED) {
        codes.push("4".to_string());
    }
    if style.add_modifier.contains(Modifier::CROSSED_OUT) {
        codes.push("9".to_string());
    }
    if let Some(fg) = style.fg {
        push_color_code(&mut codes, fg, false);
    }
    if let Some(bg) = style.bg {
        push_color_code(&mut codes, bg, true);
    }
    if codes.is_empty() {
        String::new()
    } else {
        format!("\x1b[{}m", codes.join(";"))
    }
}

fn push_color_code(codes: &mut Vec<String>, color: Color, is_bg: bool) {
    let base = if is_bg { 48 } else { 38 };
    match color {
        Color::Rgb(r, g, b) => codes.push(format!("{base};2;{r};{g};{b}")),
        Color::Indexed(i) => codes.push(format!("{base};5;{i}")),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_preview_contains_text_without_ansi_escapes() {
        let cfg = Config::default();
        let (out, total) = render_preview_text(
            Path::new("sample.md"),
            "# Heading\n\nHello **world**!\n",
            80,
            0,
            0,
            None,
            false,
            &cfg,
        );
        assert!(total > 0);
        assert!(out.contains("Heading"));
        assert!(out.contains("Hello"));
        assert!(out.contains("world"));
        assert!(!out.contains('\x1b'));
    }

    #[test]
    fn color_preview_emits_sgr_and_never_osc_queries() {
        let cfg = Config::default();
        let (out, _) = render_preview_text(
            Path::new("sample.md"),
            "# Heading\n\nSome `inline` text.\n",
            80,
            0,
            0,
            Some("nord"),
            true,
            &cfg,
        );
        assert!(out.contains("\x1b["));
        assert!(!out.contains("\x1b]"));
    }

    #[test]
    fn preview_scroll_and_height_slice_accurately() {
        let cfg = Config::default();
        let md = (1..=12)
            .map(|i| format!("Line {i}"))
            .collect::<Vec<_>>()
            .join("\n\n");
        let (full, total) =
            render_preview_text(Path::new("lines.md"), &md, 80, 0, 0, None, false, &cfg);
        let all_lines: Vec<&str> = full.split('\n').collect();
        assert_eq!(all_lines.len(), total);

        let (sliced, sliced_total) =
            render_preview_text(Path::new("lines.md"), &md, 80, 3, 2, None, false, &cfg);
        assert_eq!(sliced_total, total);
        let sliced_lines: Vec<&str> = sliced.split('\n').collect();
        assert_eq!(sliced_lines, &all_lines[2..5]);
    }
}
