use std::collections::HashMap;

use ratatui::style::Color;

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
        let r = (ar as f32 * alpha + br as f32 * inv).round().clamp(0.0, 255.0) as u8;
        let g = (ag as f32 * alpha + bg as f32 * inv).round().clamp(0.0, 255.0) as u8;
        let b = (ab as f32 * alpha + bb as f32 * inv).round().clamp(0.0, 255.0) as u8;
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
}
