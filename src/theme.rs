use std::collections::HashMap;
use std::io::Write;
use std::time::{Duration, Instant};

use ratatui::style::Color;

/// Terminal colors queried via OSC 10 (fg), OSC 11 (bg), and OSC 4 (ANSI 0..15).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TerminalPalette {
    pub fg: Option<Color>,
    pub bg: Option<Color>,
    pub ansi: [Option<Color>; 16],
}

/// Built-in and customizable color palette for Mdtui.
#[derive(Debug, Clone)]
pub struct Theme {
    pub name: &'static str,
    pub display_name: &'static str,
    pub is_light: bool,
    pub bg: Color,
    pub bg_alt: Color,
    pub fg: Color,
    pub muted: Color,
    pub border: Color,
    pub border_focused: Color,
    pub selection_bg: Color,
    pub selection_fg: Color,
    pub accent: Color,
    pub headings: [Color; 6],
    pub link: Color,
    pub code_fg: Color,
    pub code_bg: Color,
    pub quote: Color,
    pub list_marker: Color,
    pub task_done: Color,
    pub note: Color,
    pub tip: Color,
    pub important: Color,
    pub warning: Color,
    pub caution: Color,
    pub search_match_bg: Color,
    pub search_match_fg: Color,
    pub lint_error: Color,
    pub lint_warn: Color,
    pub status_bg: Color,
    pub status_fg: Color,
}

impl Theme {
    pub fn all_names() -> &'static [&'static str] {
        &[
            "catppuccin-mocha",
            "catppuccin-latte",
            "tokyo-night",
            "gruvbox-dark",
            "nord",
            "dracula",
            "rose-pine",
            "one-dark",
            "solarized-dark",
            "solarized-light",
        ]
    }

    pub fn by_name(name: &str) -> Self {
        match name.to_ascii_lowercase().as_str() {
            "catppuccin-latte" => Self::catppuccin_latte(),
            "tokyo-night" => Self::tokyo_night(),
            "gruvbox-dark" => Self::gruvbox_dark(),
            "nord" => Self::nord(),
            "dracula" => Self::dracula(),
            "rose-pine" => Self::rose_pine(),
            "one-dark" => Self::one_dark(),
            "solarized-dark" => Self::solarized_dark(),
            "solarized-light" => Self::solarized_light(),
            _ => Self::catppuccin_mocha(),
        }
    }

    pub fn with_overrides(mut self, overrides: &HashMap<String, String>) -> Self {
        for (key, value) in overrides {
            let Some(color) = parse_hex(value) else {
                continue;
            };
            match key.as_str() {
                "bg" => self.bg = color,
                "bg_alt" => self.bg_alt = color,
                "fg" => self.fg = color,
                "muted" => self.muted = color,
                "border" => self.border = color,
                "border_focused" => self.border_focused = color,
                "selection_bg" => self.selection_bg = color,
                "selection_fg" => self.selection_fg = color,
                "accent" => self.accent = color,
                "h1" => self.headings[0] = color,
                "h2" => self.headings[1] = color,
                "h3" => self.headings[2] = color,
                "h4" => self.headings[3] = color,
                "h5" => self.headings[4] = color,
                "h6" => self.headings[5] = color,
                "link" => self.link = color,
                "code_fg" => self.code_fg = color,
                "code_bg" => self.code_bg = color,
                "quote" => self.quote = color,
                "list_marker" => self.list_marker = color,
                "lint_error" => self.lint_error = color,
                "lint_warn" => self.lint_warn = color,
                "status_bg" => self.status_bg = color,
                "status_fg" => self.status_fg = color,
                _ => {}
            }
        }
        self
    }

    pub fn from_terminal_palette(palette: &TerminalPalette, fallback: &Theme) -> Self {
        let (Some(fg), Some(bg)) = (palette.fg, palette.bg) else {
            return fallback.clone();
        };
        let is_light = is_light_color(bg);
        let slot = |i: usize, fb: Color| palette.ansi[i].unwrap_or(fb);
        let mix = |a: Color, b: Color, t: f32| blend_colors(a, b, t).unwrap_or(b);

        let red = slot(1, fallback.caution);
        let green = slot(2, fallback.tip);
        let yellow = slot(3, fallback.warning);
        let blue = slot(4, fallback.accent);
        let magenta = slot(5, fallback.important);
        let cyan = slot(6, fallback.link);
        let bright_red = slot(9, red);
        let bright_green = slot(10, green);
        let bright_yellow = slot(11, yellow);
        let bright_blue = slot(12, blue);
        let bright_magenta = slot(13, magenta);
        let bright_cyan = slot(14, cyan);

        let bg_alt = mix(fg, bg, if is_light { 0.05 } else { 0.04 });
        let code_bg = mix(fg, bg, if is_light { 0.07 } else { 0.08 });
        let border = mix(fg, bg, if is_light { 0.22 } else { 0.20 });
        let selection_bg = mix(fg, bg, if is_light { 0.14 } else { 0.16 });
        let muted = mix(fg, bg, 0.45);
        let status_bg = bg_alt;
        let status_fg = mix(fg, bg, 0.85);

        Self {
            name: "terminal",
            display_name: "Terminal",
            is_light,
            bg,
            bg_alt,
            fg,
            muted,
            border,
            border_focused: bright_magenta,
            selection_bg,
            selection_fg: fg,
            accent: bright_blue,
            headings: [
                bright_red,
                bright_yellow,
                yellow,
                bright_green,
                bright_blue,
                bright_magenta,
            ],
            link: bright_cyan,
            code_fg: green,
            code_bg,
            quote: muted,
            list_marker: magenta,
            task_done: green,
            note: blue,
            tip: green,
            important: magenta,
            warning: yellow,
            caution: red,
            search_match_bg: bright_yellow,
            search_match_fg: bg,
            lint_error: bright_red,
            lint_warn: yellow,
            status_bg,
            status_fg,
        }
    }

    pub fn heading_color(&self, level: u8) -> Color {
        let idx = (level.clamp(1, 6) - 1) as usize;
        self.headings[idx]
    }

    pub fn syntect_theme_name(&self) -> &'static str {
        if self.is_light {
            "base16-ocean.light"
        } else {
            "base16-ocean.dark"
        }
    }

    /// Blend a callout accent color softly into the theme background for tinted alert boxes.
    pub fn callout_tint(&self, accent: Color) -> Color {
        let (Color::Rgb(ar, ag, ab), Color::Rgb(br, bg, bb)) = (accent, self.bg) else {
            return self.bg_alt;
        };
        let alpha = if self.is_light { 0.10 } else { 0.14 };
        let inv = 1.0 - alpha;
        let r = (ar as f32 * alpha + br as f32 * inv)
            .round()
            .clamp(0.0, 255.0) as u8;
        let g = (ag as f32 * alpha + bg as f32 * inv)
            .round()
            .clamp(0.0, 255.0) as u8;
        let b = (ab as f32 * alpha + bb as f32 * inv)
            .round()
            .clamp(0.0, 255.0) as u8;
        Color::Rgb(r, g, b)
    }

    pub fn catppuccin_mocha() -> Self {
        Self {
            name: "catppuccin-mocha",
            display_name: "Catppuccin Mocha",
            is_light: false,
            bg: rgb(0x1e1e2e),
            bg_alt: rgb(0x181825),
            fg: rgb(0xcdd6f4),
            muted: rgb(0x6c7086),
            border: rgb(0x45475a),
            border_focused: rgb(0xcba6f7),
            selection_bg: rgb(0x313244),
            selection_fg: rgb(0xcdd6f4),
            accent: rgb(0x89b4fa),
            headings: [
                rgb(0xf38ba8), // H1
                rgb(0xfab387), // H2
                rgb(0xf9e2af), // H3
                rgb(0xa6e3a1), // H4
                rgb(0x89b4fa), // H5
                rgb(0xcba6f7), // H6
            ],
            link: rgb(0x89dceb),
            code_fg: rgb(0xa6e3a1),
            code_bg: rgb(0x11111b),
            quote: rgb(0x9399b2),
            list_marker: rgb(0xf5c2e7),
            task_done: rgb(0xa6e3a1),
            note: rgb(0x89b4fa),
            tip: rgb(0xa6e3a1),
            important: rgb(0xcba6f7),
            warning: rgb(0xf9e2af),
            caution: rgb(0xf38ba8),
            search_match_bg: rgb(0xf9e2af),
            search_match_fg: rgb(0x11111b),
            lint_error: rgb(0xf38ba8),
            lint_warn: rgb(0xfab387),
            status_bg: rgb(0x181825),
            status_fg: rgb(0xbac2de),
        }
    }

    pub fn catppuccin_latte() -> Self {
        Self {
            name: "catppuccin-latte",
            display_name: "Catppuccin Latte",
            is_light: true,
            bg: rgb(0xeff1f5),
            bg_alt: rgb(0xe6e9ef),
            fg: rgb(0x4c4f69),
            muted: rgb(0x8c8fa1),
            border: rgb(0xbcc0cc),
            border_focused: rgb(0x8839ef),
            selection_bg: rgb(0xccd0da),
            selection_fg: rgb(0x4c4f69),
            accent: rgb(0x1e66f5),
            headings: [
                rgb(0xd20f39),
                rgb(0xfe640b),
                rgb(0xdf8e1d),
                rgb(0x40a02b),
                rgb(0x1e66f5),
                rgb(0x8839ef),
            ],
            link: rgb(0x04a5e5),
            code_fg: rgb(0x40a02b),
            code_bg: rgb(0xdce0e8),
            quote: rgb(0x6c6f85),
            list_marker: rgb(0xea76cb),
            task_done: rgb(0x40a02b),
            note: rgb(0x1e66f5),
            tip: rgb(0x40a02b),
            important: rgb(0x8839ef),
            warning: rgb(0xdf8e1d),
            caution: rgb(0xd20f39),
            search_match_bg: rgb(0xdf8e1d),
            search_match_fg: rgb(0xeff1f5),
            lint_error: rgb(0xd20f39),
            lint_warn: rgb(0xfe640b),
            status_bg: rgb(0xdce0e8),
            status_fg: rgb(0x4c4f69),
        }
    }

    pub fn tokyo_night() -> Self {
        Self {
            name: "tokyo-night",
            display_name: "Tokyo Night",
            is_light: false,
            bg: rgb(0x1a1b26),
            bg_alt: rgb(0x16161e),
            fg: rgb(0xc0caf5),
            muted: rgb(0x565f89),
            border: rgb(0x3b4261),
            border_focused: rgb(0x7aa2f7),
            selection_bg: rgb(0x283457),
            selection_fg: rgb(0xc0caf5),
            accent: rgb(0x7aa2f7),
            headings: [
                rgb(0xf7768e),
                rgb(0xff9e64),
                rgb(0xe0af68),
                rgb(0x9ece6a),
                rgb(0x7aa2f7),
                rgb(0xbb9af7),
            ],
            link: rgb(0x7dcfff),
            code_fg: rgb(0x9ece6a),
            code_bg: rgb(0x15161e),
            quote: rgb(0x9aa5ce),
            list_marker: rgb(0xbb9af7),
            task_done: rgb(0x9ece6a),
            note: rgb(0x7aa2f7),
            tip: rgb(0x9ece6a),
            important: rgb(0xbb9af7),
            warning: rgb(0xe0af68),
            caution: rgb(0xf7768e),
            search_match_bg: rgb(0xe0af68),
            search_match_fg: rgb(0x1a1b26),
            lint_error: rgb(0xf7768e),
            lint_warn: rgb(0xff9e64),
            status_bg: rgb(0x16161e),
            status_fg: rgb(0xa9b1d6),
        }
    }

    pub fn gruvbox_dark() -> Self {
        Self {
            name: "gruvbox-dark",
            display_name: "Gruvbox Dark",
            is_light: false,
            bg: rgb(0x282828),
            bg_alt: rgb(0x1d2021),
            fg: rgb(0xebdbb2),
            muted: rgb(0x928374),
            border: rgb(0x504945),
            border_focused: rgb(0xfabd2f),
            selection_bg: rgb(0x3c3836),
            selection_fg: rgb(0xfbf1c7),
            accent: rgb(0x83a598),
            headings: [
                rgb(0xfb4934),
                rgb(0xfe8019),
                rgb(0xfabd2f),
                rgb(0xb8bb26),
                rgb(0x83a598),
                rgb(0xd3869b),
            ],
            link: rgb(0x8ec07c),
            code_fg: rgb(0xb8bb26),
            code_bg: rgb(0x1d2021),
            quote: rgb(0xa89984),
            list_marker: rgb(0xfe8019),
            task_done: rgb(0xb8bb26),
            note: rgb(0x83a598),
            tip: rgb(0xb8bb26),
            important: rgb(0xd3869b),
            warning: rgb(0xfabd2f),
            caution: rgb(0xfb4934),
            search_match_bg: rgb(0xfabd2f),
            search_match_fg: rgb(0x1d2021),
            lint_error: rgb(0xfb4934),
            lint_warn: rgb(0xfe8019),
            status_bg: rgb(0x1d2021),
            status_fg: rgb(0xd5c4a1),
        }
    }

    pub fn nord() -> Self {
        Self {
            name: "nord",
            display_name: "Nord",
            is_light: false,
            bg: rgb(0x2e3440),
            bg_alt: rgb(0x272c36),
            fg: rgb(0xeceff4),
            muted: rgb(0x616e88),
            border: rgb(0x4c566a),
            border_focused: rgb(0x88c0d0),
            selection_bg: rgb(0x3b4252),
            selection_fg: rgb(0xeceff4),
            accent: rgb(0x88c0d0),
            headings: [
                rgb(0xbf616a),
                rgb(0xd08770),
                rgb(0xebcb8b),
                rgb(0xa3be8c),
                rgb(0x88c0d0),
                rgb(0xb48ead),
            ],
            link: rgb(0x81a1c1),
            code_fg: rgb(0xa3be8c),
            code_bg: rgb(0x242933),
            quote: rgb(0xd8dee9),
            list_marker: rgb(0x88c0d0),
            task_done: rgb(0xa3be8c),
            note: rgb(0x88c0d0),
            tip: rgb(0xa3be8c),
            important: rgb(0xb48ead),
            warning: rgb(0xebcb8b),
            caution: rgb(0xbf616a),
            search_match_bg: rgb(0xebcb8b),
            search_match_fg: rgb(0x2e3440),
            lint_error: rgb(0xbf616a),
            lint_warn: rgb(0xd08770),
            status_bg: rgb(0x242933),
            status_fg: rgb(0xd8dee9),
        }
    }

    pub fn dracula() -> Self {
        Self {
            name: "dracula",
            display_name: "Dracula",
            is_light: false,
            bg: rgb(0x282a36),
            bg_alt: rgb(0x21222c),
            fg: rgb(0xf8f8f2),
            muted: rgb(0x6272a4),
            border: rgb(0x44475a),
            border_focused: rgb(0xbd93f9),
            selection_bg: rgb(0x44475a),
            selection_fg: rgb(0xf8f8f2),
            accent: rgb(0xbd93f9),
            headings: [
                rgb(0xff5555),
                rgb(0xffb86c),
                rgb(0xf1fa8c),
                rgb(0x50fa7b),
                rgb(0x8be9fd),
                rgb(0xbd93f9),
            ],
            link: rgb(0x8be9fd),
            code_fg: rgb(0x50fa7b),
            code_bg: rgb(0x1e1f29),
            quote: rgb(0xbdbdbd),
            list_marker: rgb(0xff79c6),
            task_done: rgb(0x50fa7b),
            note: rgb(0x8be9fd),
            tip: rgb(0x50fa7b),
            important: rgb(0xbd93f9),
            warning: rgb(0xf1fa8c),
            caution: rgb(0xff5555),
            search_match_bg: rgb(0xf1fa8c),
            search_match_fg: rgb(0x282a36),
            lint_error: rgb(0xff5555),
            lint_warn: rgb(0xffb86c),
            status_bg: rgb(0x21222c),
            status_fg: rgb(0xf8f8f2),
        }
    }

    pub fn rose_pine() -> Self {
        Self {
            name: "rose-pine",
            display_name: "Rosé Pine",
            is_light: false,
            bg: rgb(0x191724),
            bg_alt: rgb(0x1f1d2e),
            fg: rgb(0xe0def4),
            muted: rgb(0x6e6a86),
            border: rgb(0x403d52),
            border_focused: rgb(0xc4a7e7),
            selection_bg: rgb(0x26233a),
            selection_fg: rgb(0xe0def4),
            accent: rgb(0xebbcba),
            headings: [
                rgb(0xeb6f92),
                rgb(0xf6c177),
                rgb(0xebbcba),
                rgb(0x9ccfd8),
                rgb(0x31748f),
                rgb(0xc4a7e7),
            ],
            link: rgb(0x9ccfd8),
            code_fg: rgb(0x9ccfd8),
            code_bg: rgb(0x14121f),
            quote: rgb(0x908caa),
            list_marker: rgb(0xeb6f92),
            task_done: rgb(0x9ccfd8),
            note: rgb(0x9ccfd8),
            tip: rgb(0x31748f),
            important: rgb(0xc4a7e7),
            warning: rgb(0xf6c177),
            caution: rgb(0xeb6f92),
            search_match_bg: rgb(0xf6c177),
            search_match_fg: rgb(0x191724),
            lint_error: rgb(0xeb6f92),
            lint_warn: rgb(0xf6c177),
            status_bg: rgb(0x1f1d2e),
            status_fg: rgb(0xe0def4),
        }
    }

    pub fn one_dark() -> Self {
        Self {
            name: "one-dark",
            display_name: "One Dark",
            is_light: false,
            bg: rgb(0x282c34),
            bg_alt: rgb(0x21252b),
            fg: rgb(0xabb2bf),
            muted: rgb(0x5c6370),
            border: rgb(0x3e4451),
            border_focused: rgb(0x61afef),
            selection_bg: rgb(0x3e4451),
            selection_fg: rgb(0xffffff),
            accent: rgb(0x61afef),
            headings: [
                rgb(0xe06c75),
                rgb(0xd19a66),
                rgb(0xe5c07b),
                rgb(0x98c379),
                rgb(0x61afef),
                rgb(0xc678dd),
            ],
            link: rgb(0x56b6c2),
            code_fg: rgb(0x98c379),
            code_bg: rgb(0x1e2227),
            quote: rgb(0x7f848e),
            list_marker: rgb(0xc678dd),
            task_done: rgb(0x98c379),
            note: rgb(0x61afef),
            tip: rgb(0x98c379),
            important: rgb(0xc678dd),
            warning: rgb(0xe5c07b),
            caution: rgb(0xe06c75),
            search_match_bg: rgb(0xe5c07b),
            search_match_fg: rgb(0x21252b),
            lint_error: rgb(0xe06c75),
            lint_warn: rgb(0xd19a66),
            status_bg: rgb(0x21252b),
            status_fg: rgb(0xabb2bf),
        }
    }

    pub fn solarized_dark() -> Self {
        Self {
            name: "solarized-dark",
            display_name: "Solarized Dark",
            is_light: false,
            bg: rgb(0x002b36),
            bg_alt: rgb(0x073642),
            fg: rgb(0x839496),
            muted: rgb(0x586e75),
            border: rgb(0x073642),
            border_focused: rgb(0x268bd2),
            selection_bg: rgb(0x073642),
            selection_fg: rgb(0xeee8d5),
            accent: rgb(0x268bd2),
            headings: [
                rgb(0xdc322f),
                rgb(0xcb4b16),
                rgb(0xb58900),
                rgb(0x859900),
                rgb(0x268bd2),
                rgb(0x6c71c4),
            ],
            link: rgb(0x2aa198),
            code_fg: rgb(0x859900),
            code_bg: rgb(0x00212b),
            quote: rgb(0x657b83),
            list_marker: rgb(0xd33682),
            task_done: rgb(0x859900),
            note: rgb(0x268bd2),
            tip: rgb(0x859900),
            important: rgb(0x6c71c4),
            warning: rgb(0xb58900),
            caution: rgb(0xdc322f),
            search_match_bg: rgb(0xb58900),
            search_match_fg: rgb(0x002b36),
            lint_error: rgb(0xdc322f),
            lint_warn: rgb(0xcb4b16),
            status_bg: rgb(0x073642),
            status_fg: rgb(0x93a1a1),
        }
    }

    pub fn solarized_light() -> Self {
        Self {
            name: "solarized-light",
            display_name: "Solarized Light",
            is_light: true,
            bg: rgb(0xfdf6e3),
            bg_alt: rgb(0xeee8d5),
            fg: rgb(0x657b83),
            muted: rgb(0x93a1a1),
            border: rgb(0xd6ccb6),
            border_focused: rgb(0x268bd2),
            selection_bg: rgb(0xeee8d5),
            selection_fg: rgb(0x073642),
            accent: rgb(0x268bd2),
            headings: [
                rgb(0xdc322f),
                rgb(0xcb4b16),
                rgb(0xb58900),
                rgb(0x859900),
                rgb(0x268bd2),
                rgb(0x6c71c4),
            ],
            link: rgb(0x2aa198),
            code_fg: rgb(0x859900),
            code_bg: rgb(0xeee8d5),
            quote: rgb(0x586e75),
            list_marker: rgb(0xd33682),
            task_done: rgb(0x859900),
            note: rgb(0x268bd2),
            tip: rgb(0x859900),
            important: rgb(0x6c71c4),
            warning: rgb(0xb58900),
            caution: rgb(0xdc322f),
            search_match_bg: rgb(0xb58900),
            search_match_fg: rgb(0xfdf6e3),
            lint_error: rgb(0xdc322f),
            lint_warn: rgb(0xcb4b16),
            status_bg: rgb(0xeee8d5),
            status_fg: rgb(0x586e75),
        }
    }
}

const fn rgb(hex: u32) -> Color {
    Color::Rgb(
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
    )
}

pub fn parse_hex(input: &str) -> Option<Color> {
    let trimmed = input.trim().trim_start_matches('#');
    if trimmed.len() != 6 {
        return None;
    }
    let val = u32::from_str_radix(trimmed, 16).ok()?;
    Some(rgb(val))
}

/// Blend `alpha` of `a` into `(1 - alpha)` of `b`.
fn blend_colors(a: Color, b: Color, alpha: f32) -> Option<Color> {
    let (Color::Rgb(ar, ag, ab), Color::Rgb(br, bg, bb)) = (a, b) else {
        return None;
    };
    let inv = 1.0 - alpha;
    let r = (ar as f32 * alpha + br as f32 * inv)
        .round()
        .clamp(0.0, 255.0) as u8;
    let g = (ag as f32 * alpha + bg as f32 * inv)
        .round()
        .clamp(0.0, 255.0) as u8;
    let b = (ab as f32 * alpha + bb as f32 * inv)
        .round()
        .clamp(0.0, 255.0) as u8;
    Some(Color::Rgb(r, g, b))
}

fn is_light_color(color: Color) -> bool {
    let Color::Rgb(r, g, b) = color else {
        return false;
    };
    // Perceived luminance (Rec. 601)
    (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) > 128.0
}

/// Parse an X11-style `rgb:R/G/B` channel string (1..=4 hex digits per channel).
fn parse_osc_rgb(spec: &str) -> Option<Color> {
    let rest = spec.strip_prefix("rgb:")?;
    let mut parts = rest.split('/');
    let r = parse_osc_channel(parts.next()?)?;
    let g = parse_osc_channel(parts.next()?)?;
    let b = parse_osc_channel(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some(Color::Rgb(r, g, b))
}

fn parse_osc_channel(hex: &str) -> Option<u8> {
    if hex.is_empty() || hex.len() > 4 {
        return None;
    }
    let val = u16::from_str_radix(hex, 16).ok()?;
    let max = ((1u32 << (hex.len() * 4)) - 1) as f32;
    Some(((val as f32 / max) * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// Parse concatenated OSC 4/10/11 replies terminated by BEL (`\x07`) or ST (`\x1b\\`).
pub fn parse_osc_replies(raw: &str) -> TerminalPalette {
    let mut palette = TerminalPalette::default();
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == 0x1b && bytes[i + 1] == b']' {
            let start = i + 2;
            let mut end = start;
            let mut next = bytes.len();
            while end < bytes.len() {
                if bytes[end] == 0x07 {
                    next = end + 1;
                    break;
                }
                if bytes[end] == 0x1b && end + 1 < bytes.len() && bytes[end + 1] == b'\\' {
                    next = end + 2;
                    break;
                }
                end += 1;
            }
            if end < bytes.len() {
                let payload = &raw[start..end];
                if let Some(rgb_spec) = payload.strip_prefix("10;") {
                    palette.fg = parse_osc_rgb(rgb_spec);
                } else if let Some(rgb_spec) = payload.strip_prefix("11;") {
                    palette.bg = parse_osc_rgb(rgb_spec);
                } else if let Some(rest) = payload.strip_prefix("4;")
                    && let Some((idx_str, rgb_spec)) = rest.split_once(';')
                    && let Ok(idx) = idx_str.parse::<usize>()
                    && idx < 16
                {
                    palette.ansi[idx] = parse_osc_rgb(rgb_spec);
                }
                i = next;
                continue;
            }
        }
        i += 1;
    }
    palette
}

fn contains_da1_reply(buf: &[u8]) -> bool {
    let mut i = 0;
    while i + 2 < buf.len() {
        if buf[i] == 0x1b && buf[i + 1] == b'[' && buf[i + 2] == b'?' {
            let mut j = i + 3;
            while j < buf.len() && (buf[j].is_ascii_digit() || buf[j] == b';') {
                j += 1;
            }
            if j < buf.len() && buf[j] == b'c' {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Query terminal foreground, background, and ANSI 0..15 colors using OSC 10, 11, and 4.
/// Must be called while the terminal is in raw mode. Returns `None` if OSC 10 or 11 fails.
#[cfg(unix)]
pub fn query_terminal_palette(timeout: Duration) -> Option<TerminalPalette> {
    #[repr(C)]
    struct PollFd {
        fd: i32,
        events: i16,
        revents: i16,
    }
    const POLLIN: i16 = 0x0001;
    unsafe extern "C" {
        fn poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32;
        fn read(fd: i32, buf: *mut std::ffi::c_void, count: usize) -> isize;
    }

    let mut out = std::io::stdout().lock();
    let mut query = String::from("\x1b]10;?\x07\x1b]11;?\x07");
    for idx in 0..16 {
        query.push_str(&format!("\x1b]4;{idx};?\x07"));
    }
    query.push_str("\x1b[c");
    out.write_all(query.as_bytes()).ok()?;
    out.flush().ok()?;
    drop(out);

    let deadline = Instant::now() + timeout;
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 512];
    while Instant::now() < deadline {
        let remaining_ms = deadline
            .saturating_duration_since(Instant::now())
            .as_millis()
            .clamp(1, i32::MAX as u128) as i32;
        let mut pfd = PollFd {
            fd: 0,
            events: POLLIN,
            revents: 0,
        };
        let ready = unsafe { poll(&mut pfd, 1, remaining_ms) };
        if ready <= 0 {
            break;
        }
        let n = unsafe { read(0, chunk.as_mut_ptr().cast(), chunk.len()) };
        if n <= 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n as usize]);
        if contains_da1_reply(&buf) {
            break;
        }
    }

    let palette = parse_osc_replies(&String::from_utf8_lossy(&buf));
    if palette.fg.is_some() && palette.bg.is_some() {
        Some(palette)
    } else {
        None
    }
}

#[cfg(not(unix))]
pub fn query_terminal_palette(_timeout: Duration) -> Option<TerminalPalette> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callout_tint_blends_dark_and_light() {
        let dark = Theme::catppuccin_mocha();
        let tint_dark = dark.callout_tint(dark.note);
        match (tint_dark, dark.bg, dark.note) {
            (Color::Rgb(tr, tg, tb), Color::Rgb(br, bg, bb), Color::Rgb(ar, ag, ab)) => {
                // Blended channel should lie between bg and accent (or equal when equal).
                assert!(tr >= br.min(ar) && tr <= br.max(ar));
                assert!(tg >= bg.min(ag) && tg <= bg.max(ag));
                assert!(tb >= bb.min(ab) && tb <= bb.max(ab));
                assert_ne!(tint_dark, dark.bg);
            }
            _ => panic!("expected RGB colors"),
        }

        let light = Theme::catppuccin_latte();
        let tint_light = light.callout_tint(light.warning);
        assert!(matches!(tint_light, Color::Rgb(_, _, _)));
        assert_ne!(tint_light, light.bg);
    }

    #[test]
    fn callout_tint_non_rgb_falls_back() {
        let dark = Theme::catppuccin_mocha();
        assert_eq!(dark.callout_tint(Color::Blue), dark.bg_alt);
    }

    #[test]
    fn parse_osc_replies_handles_bel_and_st() {
        let sample = "\x1b]10;rgb:ffff/ffff/ffff\x07\x1b]11;rgb:1e1e/1e1e/2e2e\x1b\\\x1b]4;1;rgb:ff/00/80\x07\x1b]4;12;rgb:8/9/a\x1b\\";
        let pal = parse_osc_replies(sample);
        assert_eq!(pal.fg, Some(Color::Rgb(255, 255, 255)));
        assert_eq!(pal.bg, Some(Color::Rgb(30, 30, 46)));
        assert_eq!(pal.ansi[1], Some(Color::Rgb(255, 0, 128)));
        assert_eq!(pal.ansi[12], Some(Color::Rgb(136, 153, 170)));
        assert_eq!(pal.ansi[0], None);
    }

    #[test]
    fn from_terminal_palette_detects_light_and_falls_back() {
        let fallback = Theme::catppuccin_mocha();
        let empty = TerminalPalette::default();
        assert_eq!(
            Theme::from_terminal_palette(&empty, &fallback).name,
            fallback.name
        );

        let light_pal = TerminalPalette {
            fg: Some(Color::Rgb(20, 20, 20)),
            bg: Some(Color::Rgb(245, 245, 240)),
            ansi: [None; 16],
        };
        let resolved = Theme::from_terminal_palette(&light_pal, &fallback);
        assert_eq!(resolved.name, "terminal");
        assert!(resolved.is_light);
        assert_eq!(resolved.caution, fallback.caution);
        assert_eq!(resolved.fg, Color::Rgb(20, 20, 20));
        assert_eq!(resolved.bg, Color::Rgb(245, 245, 240));
    }

    #[test]
    fn da1_sentinel_detection() {
        assert!(contains_da1_reply(b"\x1b]10;rgb:00/00/00\x07\x1b[?62;22c"));
        assert!(!contains_da1_reply(b"\x1b]10;rgb:00/00/00\x07"));
    }
}
