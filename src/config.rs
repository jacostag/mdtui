use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde::{Deserialize, Serialize};

/// Top-level XDG TOML configuration (`~/.config/mdtui/config.toml`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme: String,
    /// Query terminal foreground, background, and ANSI 0..15 palette via OSC 4/10/11.
    pub use_terminal_theme: bool,
    pub theme_overrides: HashMap<String, String>,
    pub markdown_extensions: Vec<String>,
    pub show_dotfiles: bool,
    pub sidebar_open: bool,
    /// Close the file explorer sidebar automatically after opening a file from it.
    pub sidebar_autoclose: bool,
    pub sidebar_width: u16,
    pub outline_width: u16,
    /// Horizontal padding columns inside the Markdown viewer.
    pub reading_padding: u16,
    /// Optional maximum reading column width for centering on wide screens (0 disables centering).
    pub max_reading_width: u16,
    /// Show muted line numbers inside fenced code blocks.
    pub show_code_line_numbers: bool,
    /// Wrap long lines inside fenced code blocks to the viewport width.
    pub wrap_lines: bool,
    /// Render supported fenced `mermaid` blocks as Unicode box-drawing diagrams.
    pub render_mermaid: bool,
    /// Remember each file's last scroll/cursor position during the session.
    pub remember_file_position: bool,
    /// Enable the virtual tasks view (`ft` / `SPC x`) scanning current directory and subdirectories.
    pub tasks_view_enabled: bool,
    /// Show a live Markdown preview pane inside ff/fg search modals on wide terminals.
    pub search_preview: bool,
    pub statusbar: StatusBarConfig,
    pub cursor: CursorConfig,
    pub kitty: KittyConfig,
    pub editor: EditorConfig,
    pub harper: HarperConfig,
    pub keybindings: KeybindingsConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: "catppuccin-mocha".to_string(),
            use_terminal_theme: false,
            theme_overrides: HashMap::new(),
            markdown_extensions: vec![
                "md".to_string(),
                "markdown".to_string(),
                "mdx".to_string(),
                "mkd".to_string(),
            ],
            show_dotfiles: false,
            sidebar_open: true,
            sidebar_autoclose: true,
            sidebar_width: 30,
            outline_width: 28,
            reading_padding: 2,
            max_reading_width: 96,
            show_code_line_numbers: true,
            wrap_lines: true,
            render_mermaid: true,
            remember_file_position: true,
            tasks_view_enabled: true,
            search_preview: true,
            statusbar: StatusBarConfig::default(),
            cursor: CursorConfig::default(),
            kitty: KittyConfig::default(),
            editor: EditorConfig::default(),
            harper: HarperConfig::default(),
            keybindings: KeybindingsConfig::default(),
        }
    }
}

/// Customizable status bar segments for left and right sides.
///
/// Supported segment tokens: `"theme"`, `"stats"`, `"message"`, `"file"`,
/// `"kitty"`, `"harper"`, `"position"`, `"percent"`, `"line"`,
/// `"total_lines"`, `"line_total"`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StatusBarConfig {
    pub left: Vec<String>,
    pub right: Vec<String>,
}

impl Default for StatusBarConfig {
    fn default() -> Self {
        Self {
            left: vec![
                "theme".to_string(),
                "stats".to_string(),
                "message".to_string(),
            ],
            right: vec![
                "kitty".to_string(),
                "harper".to_string(),
                "position".to_string(),
            ],
        }
    }
}

/// Customizable active-line visual indicators inside the Markdown viewer.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CursorConfig {
    /// Show the left gutter indicator (`▍`) on the active line.
    pub show_indicator: bool,
    /// Apply a subtle tinted background across the active line.
    pub highlight_line: bool,
    /// Place the terminal cursor on the active line.
    pub show_cursor: bool,
    /// Optional hex color override (e.g. `"#313244"`) for `highlight_line`.
    pub highlight_color: Option<String>,
}

impl Default for CursorConfig {
    fn default() -> Self {
        Self {
            show_indicator: true,
            highlight_line: true,
            show_cursor: false,
            highlight_color: None,
        }
    }
}

/// Protocol override mode for Kitty graphics and OSC 66 text sizing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProtocolMode {
    #[default]
    Auto,
    On,
    Off,
}

/// Kitty OSC 66 scale parameters for a heading level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeadingScale {
    /// Integer cell scale factor (1..=7). The heading occupies `scale` rows.
    pub scale: u8,
    /// Optional fractional numerator (0..=15). 0 means unused.
    pub num: u8,
    /// Optional fractional denominator (0..=15). 0 means unused.
    pub den: u8,
}

impl HeadingScale {
    pub const fn new(scale: u8, num: u8, den: u8) -> Self {
        Self { scale, num, den }
    }

    pub fn effective_rows(&self, text_sizing_enabled: bool) -> usize {
        if text_sizing_enabled && self.scale > 1 {
            self.scale.min(7) as usize
        } else {
            1
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct KittyConfig {
    pub text_sizing: ProtocolMode,
    pub images: ProtocolMode,
    /// Maximum rendered height of an image as a percentage of viewport height.
    pub max_image_height_percent: u16,
    /// H1..H6 OSC 66 scaling hierarchy.
    pub heading_scales: [HeadingScale; 6],
}

impl Default for KittyConfig {
    fn default() -> Self {
        Self {
            text_sizing: ProtocolMode::Auto,
            images: ProtocolMode::Auto,
            max_image_height_percent: 45,
            heading_scales: [
                HeadingScale::new(3, 0, 0), // H1: scale 3
                HeadingScale::new(2, 0, 0), // H2: scale 2
                HeadingScale::new(2, 3, 4), // H3: scale 2, fractional 3/4
                HeadingScale::new(1, 0, 0), // H4: scale 1 (styled/colored)
                HeadingScale::new(1, 0, 0), // H5: scale 1 (styled/colored)
                HeadingScale::new(1, 0, 0), // H6: scale 1 (styled/colored)
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct EditorConfig {
    /// Explicit Markdown editor command (falls back to $EDITOR, then $VISUAL, then nvim/vim/nano).
    pub markdown_editor: Option<String>,
    /// Optional argument template supporting `{line}` and `{file}` placeholders.
    pub args_template: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HarperConfig {
    /// English dialect: "American", "British", "Canadian", "Australian".
    pub dialect: String,
    /// Optional path to a newline-delimited persistent user dictionary file.
    pub user_dictionary: Option<PathBuf>,
}

impl Default for HarperConfig {
    fn default() -> Self {
        Self {
            dialect: "American".to_string(),
            user_dictionary: None,
        }
    }
}

/// Configurable shortcut bindings (displayed dynamically in the `?` help overlay).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct KeybindingsConfig {
    pub quit: String,
    pub help: String,
    pub toggle_sidebar: String,
    pub toggle_outline: String,
    pub toggle_dotfiles: String,
    pub find_files: String,
    pub live_grep: String,
    pub recent_files: String,
    pub tasks_view: String,
    pub search_in_file: String,
    pub next_match: String,
    pub prev_match: String,
    pub toggle_search_scope: String,
    pub fold_toggle: String,
    pub fold_all: String,
    pub unfold_all: String,
    pub fold_level_prefix: String,
    pub toggle_harper: String,
    pub reload_config: String,
    pub open_editor: String,
    pub yank_section: String,
    pub theme_picker: String,
    pub history_back: String,
    pub history_forward: String,
    pub top: String,
    pub bottom: String,
    pub link_hints: String,
    pub next_header: String,
    pub prev_header: String,
    pub center_cursor: String,
    pub scroll_viewport_down: String,
    pub scroll_viewport_up: String,
}

impl Default for KeybindingsConfig {
    fn default() -> Self {
        Self {
            quit: "q".to_string(),
            help: "?".to_string(),
            toggle_sidebar: "Ctrl+b / SPC e".to_string(),
            toggle_outline: "t / go".to_string(),
            toggle_dotfiles: ".".to_string(),
            find_files: "ff".to_string(),
            live_grep: "fg".to_string(),
            recent_files: "fr".to_string(),
            tasks_view: "ft / SPC x".to_string(),
            search_in_file: "/".to_string(),
            next_match: "n".to_string(),
            prev_match: "N".to_string(),
            toggle_search_scope: "Tab / Ctrl+s".to_string(),
            fold_toggle: "za".to_string(),
            fold_all: "zM".to_string(),
            unfold_all: "zR".to_string(),
            fold_level_prefix: "z1..z4".to_string(),
            toggle_harper: "SPC g".to_string(),
            reload_config: "SPC r".to_string(),
            open_editor: "e".to_string(),
            yank_section: "Y".to_string(),
            theme_picker: "SPC t".to_string(),
            history_back: "Ctrl+o".to_string(),
            history_forward: "Ctrl+p / Ctrl+i".to_string(),
            top: "gg".to_string(),
            bottom: "G".to_string(),
            link_hints: "fl".to_string(),
            next_header: "]]".to_string(),
            prev_header: "[[".to_string(),
            center_cursor: "zz".to_string(),
            scroll_viewport_down: "Ctrl+e".to_string(),
            scroll_viewport_up: "Ctrl+y".to_string(),
        }
    }
}

impl Config {
    pub fn config_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("mdtui").join("config.toml"))
    }

    pub fn state_dir() -> PathBuf {
        dirs::state_dir()
            .or_else(dirs::data_local_dir)
            .unwrap_or_else(std::env::temp_dir)
            .join("mdtui")
    }

    pub fn default_dictionary_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("mdtui")
            .join("dictionary.txt")
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        if !path.exists() {
            return Self::default();
        }
        fs::read_to_string(&path)
            .ok()
            .and_then(|raw| toml::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::config_path().context("Could not resolve XDG config directory")?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let encoded = toml::to_string_pretty(self)?;
        fs::write(path, encoded)?;
        Ok(())
    }

    pub fn is_markdown_path(&self, path: &Path) -> bool {
        path.extension()
            .and_then(|e| e.to_str())
            .map(|ext| {
                let lower = ext.to_ascii_lowercase();
                self.markdown_extensions
                    .iter()
                    .any(|allowed| allowed.eq_ignore_ascii_case(&lower))
            })
            .unwrap_or(false)
    }

    /// Resolve the editor command and arguments for launching at `line` (1-indexed).
    /// Chain: `config.editor.markdown_editor` -> `$EDITOR` -> `$VISUAL` -> `nvim` / `vim` / `nano`.
    pub fn resolve_editor_command(&self, file: &Path, line: usize) -> (String, Vec<String>) {
        let editor = self
            .editor
            .markdown_editor
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                std::env::var("EDITOR")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            })
            .or_else(|| {
                std::env::var("VISUAL")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            })
            .unwrap_or_else(find_fallback_editor);

        let file_str = file.to_string_lossy().to_string();
        let line_str = line.max(1).to_string();

        if let Some(template) = &self.editor.args_template {
            let args = template
                .iter()
                .map(|a| a.replace("{line}", &line_str).replace("{file}", &file_str))
                .collect();
            return (editor, args);
        }

        let bin_name = Path::new(&editor)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&editor)
            .to_ascii_lowercase();

        let args = match bin_name.as_str() {
            "nvim" | "vim" | "vi" | "nano" | "kak" | "emacs" | "emacsclient" => {
                vec![format!("+{line_str}"), file_str]
            }
            "hx" | "helix" | "micro" => {
                vec![format!("{file_str}:{line_str}")]
            }
            "code" | "codium" | "cursor" | "zed" => {
                vec!["--goto".to_string(), format!("{file_str}:{line_str}")]
            }
            _ => vec![file_str],
        };

        (editor, args)
    }

    /// Return ordered `(key, description)` pairs for the live `?` help overlay.
    pub fn help_entries(&self) -> Vec<(String, &'static str)> {
        let kb = &self.keybindings;
        vec![
            ("j/k, ↑/↓".into(), "Move cursor down / up"),
            (
                format!("{} / {}", kb.scroll_viewport_down, kb.scroll_viewport_up),
                "Scroll viewport down / up",
            ),
            ("Ctrl+d / Ctrl+u".into(), "Half-page down / up"),
            (
                format!("{} / {}", kb.top, kb.bottom),
                "Jump to top / bottom",
            ),
            (
                format!("{} / {}", kb.next_header, kb.prev_header),
                "Jump to next / previous header",
            ),
            ("SPC SPC".into(), "Jump to next header (same as ]])"),
            (kb.center_cursor.clone(), "Center cursor on screen"),
            ("H / M / L".into(), "Move cursor to top / middle / bottom"),
            ("Ctrl+h / Ctrl+l".into(), "Switch pane focus left / right"),
            (
                "Tab / Shift+Tab".into(),
                "Cycle open panes (or task state on task row)",
            ),
            ("Enter".into(), "Follow link / toggle heading fold"),
            (
                kb.link_hints.clone(),
                "Show link & heading hints (URL / md / wiki)",
            ),
            (
                format!("{} / {}", kb.history_back, kb.history_forward),
                "Jump history back / forward",
            ),
            (kb.toggle_sidebar.clone(), "Toggle file explorer sidebar"),
            (
                kb.toggle_outline.clone(),
                "Toggle document outline (Ctrl+l focus, Enter jump)",
            ),
            (kb.toggle_dotfiles.clone(), "Toggle dotfiles in explorer"),
            (kb.find_files.clone(), "Fuzzy find Markdown files (fff)"),
            (kb.live_grep.clone(), "Live content grep (fff)"),
            (kb.recent_files.clone(), "Recent files / frecency (fff)"),
            (
                kb.tasks_view.clone(),
                "Virtual tasks view (current dir + subdirs)",
            ),
            (kb.search_in_file.clone(), "Search in current file"),
            (
                format!("{} / {}", kb.next_match, kb.prev_match),
                "Next / previous match",
            ),
            (
                kb.toggle_search_scope.clone(),
                "Toggle search scope (folder ↔ root)",
            ),
            (kb.fold_toggle.clone(), "Toggle fold on current heading"),
            (
                format!("{} / {}", kb.fold_all, kb.unfold_all),
                "Fold all / unfold all",
            ),
            (kb.fold_level_prefix.clone(), "Fold to heading level 1..4"),
            (
                kb.toggle_harper.clone(),
                "Toggle Harper grammar & spell check",
            ),
            (kb.reload_config.clone(), "Reload config.toml"),
            (
                kb.open_editor.clone(),
                "Open file in editor at current line",
            ),
            (kb.yank_section.clone(), "Yank current section to clipboard"),
            (kb.theme_picker.clone(), "Open live theme picker"),
            (kb.help.clone(), "Toggle this help overlay"),
            (kb.quit.clone(), "Quit mdtui"),
        ]
    }
}

fn find_fallback_editor() -> String {
    for candidate in ["nvim", "vim", "nano", "vi"] {
        if let Some(paths) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&paths) {
                let full = dir.join(candidate);
                if full.is_file() {
                    return candidate.to_string();
                }
            }
        }
    }
    "vi".to_string()
}

/// Logical actions wired from `[keybindings]` in `config.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    Quit,
    Help,
    ToggleSidebar,
    ToggleOutline,
    ToggleDotfiles,
    FindFiles,
    LiveGrep,
    RecentFiles,
    TasksView,
    SearchInFile,
    NextMatch,
    PrevMatch,
    FoldToggle,
    FoldAll,
    UnfoldAll,
    FoldLevel(u8),
    ToggleHarper,
    ReloadConfig,
    OpenEditor,
    YankSection,
    ThemePicker,
    HistoryBack,
    HistoryForward,
    Top,
    Bottom,
    LinkHints,
    NextHeader,
    PrevHeader,
    CenterCursor,
    ScrollViewportDown,
    ScrollViewportUp,
}

impl KeybindingsConfig {
    fn bindings(&self) -> [(&str, KeyAction); 30] {
        [
            (&self.quit, KeyAction::Quit),
            (&self.help, KeyAction::Help),
            (&self.toggle_sidebar, KeyAction::ToggleSidebar),
            (&self.toggle_outline, KeyAction::ToggleOutline),
            (&self.toggle_dotfiles, KeyAction::ToggleDotfiles),
            (&self.find_files, KeyAction::FindFiles),
            (&self.live_grep, KeyAction::LiveGrep),
            (&self.recent_files, KeyAction::RecentFiles),
            (&self.tasks_view, KeyAction::TasksView),
            (&self.search_in_file, KeyAction::SearchInFile),
            (&self.next_match, KeyAction::NextMatch),
            (&self.prev_match, KeyAction::PrevMatch),
            (&self.fold_toggle, KeyAction::FoldToggle),
            (&self.fold_all, KeyAction::FoldAll),
            (&self.unfold_all, KeyAction::UnfoldAll),
            (&self.toggle_harper, KeyAction::ToggleHarper),
            (&self.reload_config, KeyAction::ReloadConfig),
            (&self.open_editor, KeyAction::OpenEditor),
            (&self.yank_section, KeyAction::YankSection),
            (&self.theme_picker, KeyAction::ThemePicker),
            (&self.history_back, KeyAction::HistoryBack),
            (&self.history_forward, KeyAction::HistoryForward),
            (&self.top, KeyAction::Top),
            (&self.bottom, KeyAction::Bottom),
            (&self.link_hints, KeyAction::LinkHints),
            (&self.next_header, KeyAction::NextHeader),
            (&self.prev_header, KeyAction::PrevHeader),
            (&self.center_cursor, KeyAction::CenterCursor),
            (&self.scroll_viewport_down, KeyAction::ScrollViewportDown),
            (&self.scroll_viewport_up, KeyAction::ScrollViewportUp),
        ]
    }

    pub fn match_action(&self, pending: Option<char>, key: KeyEvent) -> Option<KeyAction> {
        if pending.is_some()
            && self.fold_level_prefix.contains("..")
            && let Some((start, end)) = parse_prefix_range(&self.fold_level_prefix)
            && pending == Some(start.0)
            && let KeyCode::Char(c) = key.code
            && c >= start.1
            && c <= end
            && !key.modifiers.contains(KeyModifiers::CONTROL)
        {
            return c.to_digit(10).map(|d| KeyAction::FoldLevel(d as u8));
        }
        for (spec, action) in self.bindings() {
            if spec_matches(spec, pending, key) {
                return Some(action);
            }
        }
        None
    }

    pub fn is_prefix(&self, ch: char) -> bool {
        if parse_prefix_range(&self.fold_level_prefix).is_some_and(|((p, _), _)| p == ch) {
            return true;
        }
        self.bindings().into_iter().any(|(spec, _)| {
            spec.split(" / ").any(|alt| {
                let alt = alt.trim();
                if let Some(rest) = alt.strip_prefix("SPC ") {
                    return ch == ' ' && !rest.is_empty();
                }
                !alt.starts_with("Ctrl+") && alt.chars().count() == 2 && alt.starts_with(ch)
            })
        })
    }
}

fn parse_prefix_range(spec: &str) -> Option<((char, char), char)> {
    let (lhs, rhs) = spec.split_once("..")?;
    let mut lc = lhs.trim().chars();
    let p = lc.next()?;
    let start = lc.next()?;
    let end = rhs
        .trim()
        .chars()
        .nth(1)
        .or_else(|| rhs.trim().chars().next())?;
    Some(((p, start), end))
}

fn spec_matches(spec: &str, pending: Option<char>, key: KeyEvent) -> bool {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    spec.split(" / ").any(|alt| {
        let alt = alt.trim();
        if let Some(rest) = alt.strip_prefix("Ctrl+") {
            return pending.is_none()
                && ctrl
                && rest.chars().count() == 1
                && matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&rest.chars().next().unwrap()));
        }
        if let Some(rest) = alt.strip_prefix("SPC ") {
            return pending == Some(' ')
                && !ctrl
                && rest.chars().count() == 1
                && key.code == KeyCode::Char(rest.chars().next().unwrap());
        }
        let mut chars = alt.chars();
        match (chars.next(), chars.next(), chars.next()) {
            (Some(c), None, None) => pending.is_none() && !ctrl && key.code == KeyCode::Char(c),
            (Some(p), Some(k), None) => pending == Some(p) && !ctrl && key.code == KeyCode::Char(k),
            _ => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keybindings_dispatch_defaults_and_custom_remaps() {
        let kb = KeybindingsConfig::default();
        let ctrl_b = KeyEvent::new(KeyCode::Char('b'), KeyModifiers::CONTROL);
        let key_e = KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE);
        assert_eq!(
            kb.match_action(None, ctrl_b),
            Some(KeyAction::ToggleSidebar)
        );
        assert_eq!(
            kb.match_action(Some(' '), key_e),
            Some(KeyAction::ToggleSidebar)
        );
        assert_eq!(
            kb.match_action(
                Some('z'),
                KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE)
            ),
            Some(KeyAction::FoldLevel(2))
        );
        assert!(kb.is_prefix('f'));
        assert!(kb.is_prefix(' '));

        let custom = KeybindingsConfig {
            quit: "Q".into(),
            find_files: "sf".into(),
            ..Default::default()
        };
        assert_eq!(
            custom.match_action(None, KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE)),
            None
        );
        assert_eq!(
            custom.match_action(None, KeyEvent::new(KeyCode::Char('Q'), KeyModifiers::NONE)),
            Some(KeyAction::Quit)
        );
        assert!(custom.is_prefix('s'));
        assert_eq!(
            custom.match_action(
                Some('s'),
                KeyEvent::new(KeyCode::Char('f'), KeyModifiers::NONE)
            ),
            Some(KeyAction::FindFiles)
        );
    }

    #[test]
    fn example_config_parses_cleanly() {
        let cfg: Config = toml::from_str(include_str!("../config.example.toml"))
            .expect("config.example.toml must parse");
        let def = Config::default();
        assert_eq!(cfg.theme, def.theme);
        assert_eq!(cfg.use_terminal_theme, def.use_terminal_theme);
        assert_eq!(cfg.markdown_extensions, def.markdown_extensions);
        assert_eq!(cfg.sidebar_width, def.sidebar_width);
        assert_eq!(cfg.outline_width, def.outline_width);
        assert_eq!(cfg.max_reading_width, def.max_reading_width);
        assert_eq!(cfg.render_mermaid, def.render_mermaid);
        assert_eq!(
            cfg.kitty.heading_scales.len(),
            def.kitty.heading_scales.len()
        );
    }
}
