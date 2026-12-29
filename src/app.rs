use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use arboard::Clipboard;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui_image::picker::Picker;
use ratatui_image::protocol::StatefulProtocol;

use crate::config::{Config, KeyAction};
use crate::harper::{self, LintDiagnostic, LintResult};
use crate::kitty::{self, GifAnimation, GifOverlay, KittyCapabilities};
use crate::markdown::{DocBlock, ParsedDocument, VisualRow};
use crate::search::{self, FffSearchEngine, SearchHit, SearchScope};
use crate::theme::{self, TerminalPalette, Theme};
use crate::watcher::{FileWatcher, WatchEvent};

/// Screen rects captured during rendering for mouse hit-testing.
#[derive(Debug, Clone, Copy, Default)]
pub struct LayoutRects {
    pub sidebar: Option<Rect>,
    pub viewer: Option<Rect>,
    pub viewer_inner: Option<Rect>,
    pub outline: Option<Rect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Sidebar,
    Viewer,
    Outline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    Files,
    Grep,
    Recent,
}

impl SearchMode {
    pub fn title(self) -> &'static str {
        match self {
            Self::Files => "Find Markdown Files (fff)",
            Self::Grep => "Live Content Search",
            Self::Recent => "Recent Files (frecency)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskFilter {
    All,
    Open,
    Done,
}

impl TaskFilter {
    pub fn cycle(self) -> Self {
        match self {
            Self::All => Self::Open,
            Self::Open => Self::Done,
            Self::Done => Self::All,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Open => "Open",
            Self::Done => "Done",
        }
    }

    pub fn matches(self, state: char) -> bool {
        match self {
            Self::All => true,
            Self::Open => state != 'x',
            Self::Done => state == 'x',
        }
    }
}

#[derive(Debug, Clone)]
pub struct TaskEntry {
    pub path: PathBuf,
    pub display: String,
    pub line: usize,
    pub state: char,
    pub text: String,
}

#[derive(Debug, Clone)]
pub enum Overlay {
    None,
    Search {
        mode: SearchMode,
        scope: SearchScope,
        query: String,
        hits: Vec<SearchHit>,
        selected: usize,
    },
    Tasks {
        filter: TaskFilter,
        items: Vec<TaskEntry>,
        selected: usize,
    },
    InFileSearch {
        query: String,
        prev_query: Option<String>,
        prev_scroll: usize,
    },
    ThemePicker {
        themes: Vec<&'static str>,
        selected: usize,
    },
    Harper {
        selected: usize,
    },
    Help,
}

#[derive(Debug, Clone)]
pub struct TreeEntry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub depth: usize,
}

#[derive(Debug, Clone)]
struct JumpPoint {
    path: PathBuf,
    source_line: usize,
    scroll: usize,
    active_row: usize,
}

pub enum AppAction {
    None,
    Quit,
    OpenEditor { path: PathBuf, line: usize },
}

pub struct App {
    pub config: Config,
    pub theme: Theme,
    terminal_palette: Option<TerminalPalette>,
    pub kitty: KittyCapabilities,
    pub root: PathBuf,
    pub current_dir: PathBuf,
    pub active_pane: Pane,
    pub sidebar_open: bool,
    pub outline_open: bool,
    pub overlay: Overlay,
    pub layout_rects: LayoutRects,

    // File explorer
    pub tree: Vec<TreeEntry>,
    pub tree_selected: usize,
    pub expanded_dirs: HashSet<PathBuf>,

    // Active document & viewing state
    pub doc: Option<ParsedDocument>,
    pub visual_rows: Vec<VisualRow>,
    pub scroll: usize,
    /// Focused visual row used by gutter indicator (`▍`), folding, link open, and yank.
    pub active_row: usize,
    pub viewport_height: usize,
    pub viewport_width: u16,
    pub outline_selected: usize,

    // In-memory fold state per file for the current session
    pub fold_state: HashMap<PathBuf, HashSet<usize>>,

    // In-file search
    pub in_file_query: Option<String>,
    pub search_matches: Vec<usize>,
    pub match_cursor: usize,

    // Jump history (Ctrl+O / Ctrl+I)
    history_back: Vec<JumpPoint>,
    history_forward: Vec<JumpPoint>,
    // Session memory of last (scroll, active_row) per file
    file_positions: HashMap<PathBuf, (usize, usize)>,

    // Search engine (fff-search, lazy-initialized in stdin/pager mode)
    pub search_engine: Option<FffSearchEngine>,
    pending_grep: Option<(String, SearchScope, Instant)>,

    // Live split preview cache for Overlay::Search
    pub search_preview_cache: Option<(PathBuf, Option<usize>, Vec<Line<'static>>)>,

    // Cached syntect-highlighted code blocks per (block_index, theme_name)
    code_cache: HashMap<(usize, String), Vec<Line<'static>>>,

    // Harper grammar & spelling
    pub harper_enabled: bool,
    pub harper_loading: bool,
    pub diagnostics: Vec<LintDiagnostic>,
    harper_rx: Option<Receiver<LintResult>>,

    // Image protocol cache (Kitty graphics via ratatui-image)
    pub image_picker: Option<Picker>,
    pub image_cache: HashMap<PathBuf, StatefulProtocol>,
    pub gif_cache: HashMap<PathBuf, Option<GifAnimation>>,
    pub gif_overlays: Vec<GifOverlay>,
    next_gif_id: u32,

    // File watcher
    watcher: Option<FileWatcher>,
    config_watcher: Option<FileWatcher>,

    // Pending multi-key vim prefix (`g`, `f`, `z`, ` `, `]`, `[`)
    pub pending_key: Option<char>,

    // Link hints mode (`fl`)
    pub link_hints_active: bool,
    pub link_hint_input: String,
    pub link_hints: Vec<LinkHint>,

    // Trigger a clean terminal/Kitty graphics clear before the next draw
    pub needs_terminal_clear: bool,
    // Deferred editor open triggered by clicking or hinting a non-Markdown text file
    pub pending_editor: Option<(PathBuf, usize)>,

    // Active Vim-style visual selection (`v` / `V`) in the viewer
    pub visual_selection: Option<VisualSelection>,

    // Status message
    pub status_message: String,
    clipboard: Option<Clipboard>,
}

/// Active visual selection state inside the Markdown viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisualSelection {
    pub anchor: usize,
    pub linewise: bool,
}

/// An active link hint badge mapped to a visible `VisualRow` and column.
#[derive(Debug, Clone)]
pub struct LinkHint {
    pub row_index: usize,
    pub col: usize,
    pub target: String,
    pub label: String,
}

impl App {
    pub fn new(initial_path: PathBuf, config: Config) -> Self {
        let canonical = fs::canonicalize(&initial_path).unwrap_or(initial_path);
        let (root, initial_file) = if canonical.is_file() {
            let parent = canonical
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."));
            (parent, Some(canonical))
        } else {
            (canonical, None)
        };

        let (theme, terminal_palette) = resolve_theme(&config, None);
        let kitty = KittyCapabilities::detect(config.kitty.text_sizing, config.kitty.images);
        let image_picker = if kitty.images {
            Some(Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks()))
        } else {
            None
        };

        let mut expanded_dirs = HashSet::new();
        expanded_dirs.insert(root.clone());

        let search_engine = Some(FffSearchEngine::new(root.clone()));
        let watcher = FileWatcher::start(&root);
        let config_watcher = Config::config_path()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .filter(|d| d.exists())
            .and_then(|d| FileWatcher::start(&d));
        let sidebar_open = if initial_file.is_some() {
            false
        } else {
            config.sidebar_open
        };
        let current_dir = root.clone();

        let mut app = Self {
            config,
            theme,
            terminal_palette,
            kitty,
            root,
            current_dir,
            active_pane: if sidebar_open {
                Pane::Sidebar
            } else {
                Pane::Viewer
            },
            sidebar_open,
            outline_open: false,
            overlay: Overlay::None,
            layout_rects: LayoutRects::default(),
            tree: Vec::new(),
            tree_selected: 0,
            expanded_dirs,
            doc: None,
            visual_rows: Vec::new(),
            scroll: 0,
            active_row: 0,
            viewport_height: 30,
            viewport_width: 80,
            outline_selected: 0,
            fold_state: HashMap::new(),
            in_file_query: None,
            search_matches: Vec::new(),
            match_cursor: 0,
            history_back: Vec::new(),
            history_forward: Vec::new(),
            file_positions: HashMap::new(),
            search_engine,
            pending_grep: None,
            search_preview_cache: None,
            code_cache: HashMap::new(),
            harper_enabled: false,
            harper_loading: false,
            diagnostics: Vec::new(),
            harper_rx: None,
            image_picker,
            image_cache: HashMap::new(),
            gif_cache: HashMap::new(),
            gif_overlays: Vec::new(),
            next_gif_id: 1,
            watcher,
            config_watcher,
            pending_key: None,
            link_hints_active: false,
            link_hint_input: String::new(),
            link_hints: Vec::new(),
            needs_terminal_clear: false,
            pending_editor: None,
            visual_selection: None,
            status_message: "Press ? for shortcuts".to_string(),
            clipboard: Clipboard::new().ok(),
        };

        app.rebuild_tree();

        // Open explicit file, or auto-select README.md, or first Markdown file.
        let target = initial_file
            .or_else(|| app.find_default_readme())
            .or_else(|| {
                app.tree
                    .iter()
                    .find(|e| !e.is_dir)
                    .map(|e| e.path.clone())
            });
        if let Some(path) = target {
            app.open_file(&path, None, false);
            app.active_pane = Pane::Viewer;
        }

        app
    }

    /// Construct an App instance backed by in-memory Markdown text (e.g. piped stdin).
    pub fn new_from_text(label: &str, raw_text: String, config: Config) -> Self {
        let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let (theme, terminal_palette) = resolve_theme(&config, None);
        let kitty = KittyCapabilities::detect(config.kitty.text_sizing, config.kitty.images);
        let image_picker = if kitty.images {
            Some(Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks()))
        } else {
            None
        };
        let doc = ParsedDocument::parse(PathBuf::from(label), raw_text);

        let mut app = Self {
            config,
            theme,
            terminal_palette,
            kitty,
            root: root.clone(),
            current_dir: root,
            active_pane: Pane::Viewer,
            sidebar_open: false,
            outline_open: false,
            overlay: Overlay::None,
            layout_rects: LayoutRects::default(),
            tree: Vec::new(),
            tree_selected: 0,
            expanded_dirs: HashSet::new(),
            doc: Some(doc),
            visual_rows: Vec::new(),
            scroll: 0,
            active_row: 0,
            viewport_height: 30,
            viewport_width: 80,
            outline_selected: 0,
            fold_state: HashMap::new(),
            in_file_query: None,
            search_matches: Vec::new(),
            match_cursor: 0,
            history_back: Vec::new(),
            history_forward: Vec::new(),
            file_positions: HashMap::new(),
            search_engine: None,
            pending_grep: None,
            search_preview_cache: None,
            code_cache: HashMap::new(),
            harper_enabled: false,
            harper_loading: false,
            diagnostics: Vec::new(),
            harper_rx: None,
            image_picker,
            image_cache: HashMap::new(),
            gif_cache: HashMap::new(),
            gif_overlays: Vec::new(),
            next_gif_id: 1,
            watcher: None,
            config_watcher: None,
            pending_key: None,
            link_hints_active: false,
            link_hint_input: String::new(),
            link_hints: Vec::new(),
            needs_terminal_clear: false,
            pending_editor: None,
            visual_selection: None,
            status_message: "Pager mode (q to quit, / search, za fold)".to_string(),
            clipboard: Clipboard::new().ok(),
        };
        app.rebuild_visual_rows();
        app
    }

    fn ensure_search_engine(&mut self) -> &mut FffSearchEngine {
        let root = self.root.clone();
        self.search_engine
            .get_or_insert_with(|| FffSearchEngine::new(root))
    }

    /// Periodic poll for async Harper results, debounced live grep, and live file watcher events.
    /// Returns `true` when UI state changed and a redraw is needed.
    pub fn tick(&mut self) -> bool {
        let mut dirty = false;

        if let Some(rx) = &self.harper_rx {
            if let Ok(result) = rx.try_recv() {
                self.harper_loading = false;
                let matches_active = self
                    .doc
                    .as_ref()
                    .is_some_and(|d| d.path == result.file);
                if matches_active {
                    let count = result.diagnostics.len();
                    self.diagnostics = result.diagnostics;
                    self.status_message = if count == 0 {
                        "Harper: no issues found".to_string()
                    } else {
                        format!("Harper: {count} issue(s) — press Enter to fix, a to ignore word")
                    };
                    self.rebuild_visual_rows();
                }
                self.harper_rx = None;
                dirty = true;
            }
        }

        // Fire debounced live_grep (~70ms after last keystroke)
        if let Some((_, _, scheduled)) = &self.pending_grep {
            if scheduled.elapsed() >= Duration::from_millis(70) {
                if let Some((query, scope, _)) = self.pending_grep.take() {
                    let scope_dir = match scope {
                        SearchScope::RootFolder => None,
                        SearchScope::CurrentFolder => Some(self.current_dir.clone()),
                    };
                    let config = self.config.clone();
                    let new_hits = self
                        .ensure_search_engine()
                        .live_grep(&query, &config, scope_dir.as_deref());
                    if let Overlay::Search { hits, selected, .. } = &mut self.overlay {
                        *hits = new_hits;
                        *selected = 0;
                    }
                    self.update_search_preview();
                    dirty = true;
                }
            }
        }

        let mut reload_active = false;
        let mut rebuild_tree = false;
        let mut modified_paths = Vec::new();
        if let Some(watcher) = &self.watcher {
            while let Some(ev) = watcher.try_recv() {
                match ev {
                    WatchEvent::FileModified(path) => {
                        modified_paths.push(path.clone());
                        if self.doc.as_ref().is_some_and(|d| d.path == path) {
                            reload_active = true;
                        } else if self.config.is_markdown_path(&path) {
                            rebuild_tree = true;
                        }
                    }
                    WatchEvent::TreeChanged => {
                        rebuild_tree = true;
                    }
                }
            }
        }

        if let Some(engine) = &self.search_engine {
            for p in &modified_paths {
                engine.invalidate_path(p);
            }
        }
        if rebuild_tree {
            self.rebuild_tree();
            if let Some(engine) = &self.search_engine {
                engine.rescan();
            }
            dirty = true;
        }
        if reload_active {
            self.reload_active_file();
            dirty = true;
        }

        if let (Some(cw), Some(cfg_path)) = (&self.config_watcher, Config::config_path()) {
            let mut should_reload_cfg = false;
            while let Some(ev) = cw.try_recv() {
                if matches!(ev, WatchEvent::FileModified(ref p) if p == &cfg_path) {
                    should_reload_cfg = true;
                }
            }
            if should_reload_cfg {
                self.reload_config();
                dirty = true;
            }
        }

        dirty
    }

    pub fn update_viewport(&mut self, width: u16, height: u16) {
        let new_w = width.max(20);
        let new_h = height.max(5) as usize;
        if self.viewport_width != new_w || self.viewport_height != new_h {
            self.viewport_width = new_w;
            self.viewport_height = new_h;
            self.rebuild_visual_rows();
        }
    }

    pub fn handle_mouse(&mut self, mouse: MouseEvent) -> bool {
        let col = mouse.column;
        let row = mouse.row;
        let in_rect = |r: Option<Rect>| -> Option<Rect> {
            let rect = r?;
            if col >= rect.x
                && col < rect.x.saturating_add(rect.width)
                && row >= rect.y
                && row < rect.y.saturating_add(rect.height)
            {
                Some(rect)
            } else {
                None
            }
        };

        // Wheel events scroll the active modal or the hovered pane.
        match mouse.kind {
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let down = mouse.kind == MouseEventKind::ScrollDown;
                if !matches!(self.overlay, Overlay::None) {
                    let key = if down {
                        KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)
                    } else {
                        KeyEvent::new(KeyCode::Up, KeyModifiers::NONE)
                    };
                    self.handle_overlay_key(key);
                    return true;
                }
                if in_rect(self.layout_rects.sidebar).is_some() {
                    if !self.tree.is_empty() {
                        if down {
                            self.tree_selected = (self.tree_selected + 1).min(self.tree.len() - 1);
                        } else {
                            self.tree_selected = self.tree_selected.saturating_sub(1);
                        }
                        return true;
                    }
                    return false;
                }
                if in_rect(self.layout_rects.outline).is_some() {
                    let count = self.doc.as_ref().map(|d| d.headings.len()).unwrap_or(0);
                    if count > 0 {
                        if down {
                            self.outline_selected = (self.outline_selected + 1).min(count - 1);
                        } else {
                            self.outline_selected = self.outline_selected.saturating_sub(1);
                        }
                        return true;
                    }
                    return false;
                }
                self.scroll_by(if down { 3 } else { -3 });
                return true;
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if !matches!(self.overlay, Overlay::None) {
                    return false;
                }
                if let Some(rect) = in_rect(self.layout_rects.sidebar) {
                    self.active_pane = Pane::Sidebar;
                    let idx = row.saturating_sub(rect.y + 1) as usize;
                    if idx < self.tree.len() {
                        self.tree_selected = idx;
                        let entry = self.tree[idx].clone();
                        if entry.is_dir {
                            if !self.expanded_dirs.insert(entry.path.clone()) {
                                self.expanded_dirs.remove(&entry.path);
                            }
                            self.current_dir = entry.path;
                            self.rebuild_tree();
                        } else {
                            self.open_file(&entry.path, None, true);
                            if self.config.sidebar_autoclose {
                                self.sidebar_open = false;
                            }
                            self.active_pane = Pane::Viewer;
                        }
                    }
                    return true;
                }
                if let Some(rect) = in_rect(self.layout_rects.outline) {
                    self.active_pane = Pane::Outline;
                    let idx = row.saturating_sub(rect.y + 1) as usize;
                    if let Some(target_line) = self
                        .doc
                        .as_ref()
                        .and_then(|d| d.headings.get(idx))
                        .map(|h| h.source_line)
                    {
                        self.outline_selected = idx;
                        self.scroll_to_source_line(target_line);
                        self.active_pane = Pane::Viewer;
                    }
                    return true;
                }
                if let Some(inner) = in_rect(self.layout_rects.viewer_inner) {
                    self.active_pane = Pane::Viewer;
                    let clicked = self.scroll + row.saturating_sub(inner.y) as usize;
                    if clicked < self.visual_rows.len() {
                        self.active_row = clicked;
                        self.sync_outline_to_scroll();
                        let gutter_w: u16 = if inner.width > 6 { 2 } else { 0 };
                        let click_col = col.saturating_sub(inner.x + gutter_w) as usize;
                        let clicked_target = self.visual_rows[clicked]
                            .link_spans
                            .iter()
                            .find(|ls| click_col >= ls.start_col && click_col < ls.end_col)
                            .map(|ls| ls.target.clone());
                        if let Some(target) = clicked_target {
                            self.follow_link(&target);
                        }
                    }
                    return true;
                }
                if in_rect(self.layout_rects.viewer).is_some() {
                    self.active_pane = Pane::Viewer;
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> AppAction {
        // Clear pending multi-key prefix on Escape
        if key.code == KeyCode::Esc {
            self.pending_key = None;
            let prev_overlay = std::mem::replace(&mut self.overlay, Overlay::None);
            if let Overlay::InFileSearch {
                prev_query,
                prev_scroll,
                ..
            } = prev_overlay
            {
                self.in_file_query = prev_query;
                self.rebuild_visual_rows();
                self.scroll = prev_scroll.min(self.visual_rows.len().saturating_sub(1));
                self.active_row = self.scroll;
                self.needs_terminal_clear = true;
                return AppAction::None;
            }
            if !matches!(prev_overlay, Overlay::None) {
                self.needs_terminal_clear = true;
                return AppAction::None;
            }
            if self.visual_selection.take().is_some() {
                self.status_message = "Selection cleared".to_string();
                return AppAction::None;
            }
            if self.in_file_query.is_some() {
                self.in_file_query = None;
                self.search_matches.clear();
                self.rebuild_visual_rows();
                return AppAction::None;
            }
        }

        // Cancel link hints mode on Escape
        if key.code == KeyCode::Esc && self.link_hints_active {
            self.link_hints_active = false;
            self.link_hint_input.clear();
            self.link_hints.clear();
            self.status_message = "Link hints canceled".to_string();
            return AppAction::None;
        }

        // Route keys while link hints overlay is active
        if self.link_hints_active {
            match key.code {
                KeyCode::Backspace => {
                    self.link_hint_input.pop();
                }
                KeyCode::Char(c) if c.is_ascii_alphabetic() => {
                    self.link_hint_input.push(c.to_ascii_lowercase());
                    if let Some(target) = self
                        .link_hints
                        .iter()
                        .find(|h| h.label == self.link_hint_input)
                        .map(|h| h.target.clone())
                    {
                        self.link_hints_active = false;
                        self.link_hint_input.clear();
                        self.link_hints.clear();
                        self.follow_link(&target);
                    } else if !self
                        .link_hints
                        .iter()
                        .any(|h| h.label.starts_with(&self.link_hint_input))
                    {
                        self.link_hints_active = false;
                        self.link_hint_input.clear();
                        self.link_hints.clear();
                        self.status_message = "No matching link hint".to_string();
                    }
                }
                _ => {
                    self.link_hints_active = false;
                    self.link_hint_input.clear();
                    self.link_hints.clear();
                }
            }
            return AppAction::None;
        }

        // Route keys to active modal overlay first
        if !matches!(self.overlay, Overlay::None) {
            return self.handle_overlay_key(key);
        }

        // Global Ctrl shortcuts not represented in [keybindings]
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('c') => return AppAction::Quit,
                KeyCode::Tab => {
                    self.jump_forward();
                    return AppAction::None;
                }
                KeyCode::Char('d') => {
                    self.scroll_by((self.viewport_height / 2).max(1) as isize);
                    return AppAction::None;
                }
                KeyCode::Char('u') => {
                    self.scroll_by(-((self.viewport_height / 2).max(1) as isize));
                    return AppAction::None;
                }
                KeyCode::Char('h') => {
                    self.switch_pane_left();
                    return AppAction::None;
                }
                KeyCode::Char('l') => {
                    self.switch_pane_right();
                    return AppAction::None;
                }
                _ => {}
            }
        }

        // Handle pending multi-key sequences (`g`, `f`, `z`, ` `, `]`, `[`, or remapped prefixes)
        if let Some(prefix) = self.pending_key.take() {
            if (prefix, key.code) == (' ', KeyCode::Char(' ')) {
                self.jump_next_header();
                return AppAction::None;
            }
            if let Some(action) = self.config.keybindings.match_action(Some(prefix), key) {
                return self.dispatch_key_action(action);
            }
            return AppAction::None;
        }

        // Configurable bindings from [keybindings]
        if let Some(action) = self.config.keybindings.match_action(None, key) {
            return self.dispatch_key_action(action);
        }

        if !key.modifiers.contains(KeyModifiers::CONTROL) {
            if let KeyCode::Char(c) = key.code {
                if self.config.keybindings.is_prefix(c) {
                    self.pending_key = Some(c);
                    return AppAction::None;
                }
            }
        }

        // Single-key non-remapped global actions
        match key.code {
            KeyCode::Tab => {
                if !self.toggle_task_at_cursor(true) {
                    self.cycle_pane(true);
                }
                return AppAction::None;
            }
            KeyCode::BackTab => {
                self.cycle_pane(false);
                return AppAction::None;
            }
            KeyCode::Char('v') if self.active_pane == Pane::Viewer => {
                if self.visual_selection.is_some_and(|s| !s.linewise) {
                    self.visual_selection = None;
                    self.status_message = "Selection cleared".to_string();
                } else {
                    self.visual_selection = Some(VisualSelection {
                        anchor: self.active_row,
                        linewise: false,
                    });
                    self.status_message = "VISUAL: j/k move, y copy, Esc cancel".to_string();
                }
                return AppAction::None;
            }
            KeyCode::Char('V') if self.active_pane == Pane::Viewer => {
                if self.visual_selection.is_some_and(|s| s.linewise) {
                    self.visual_selection = None;
                    self.status_message = "Selection cleared".to_string();
                } else {
                    self.visual_selection = Some(VisualSelection {
                        anchor: self.active_row,
                        linewise: true,
                    });
                    self.status_message = "V-LINE: j/k move, y copy, Esc cancel".to_string();
                }
                return AppAction::None;
            }
            KeyCode::Char('y')
                if self.active_pane == Pane::Viewer && self.visual_selection.is_some() =>
            {
                self.yank_visual_selection();
                return AppAction::None;
            }
            KeyCode::Enter
                if self.active_pane == Pane::Viewer && self.visual_selection.is_some() =>
            {
                self.yank_visual_selection();
                return AppAction::None;
            }
            _ => {}
        }

        // Pane-specific navigation
        match self.active_pane {
            Pane::Sidebar => self.handle_sidebar_key(key),
            Pane::Outline => self.handle_outline_key(key),
            Pane::Viewer => self.handle_viewer_key(key),
        }

        AppAction::None
    }

    fn dispatch_key_action(&mut self, action: KeyAction) -> AppAction {
        match action {
            KeyAction::Quit => return AppAction::Quit,
            KeyAction::Help => self.overlay = Overlay::Help,
            KeyAction::ToggleSidebar => self.toggle_sidebar(),
            KeyAction::ToggleOutline => self.toggle_outline(),
            KeyAction::ToggleDotfiles => {
                self.config.show_dotfiles = !self.config.show_dotfiles;
                self.rebuild_tree();
                self.status_message = if self.config.show_dotfiles {
                    "Showing dotfiles".to_string()
                } else {
                    "Hiding dotfiles".to_string()
                };
            }
            KeyAction::FindFiles => self.open_search(SearchMode::Files),
            KeyAction::LiveGrep => self.open_search(SearchMode::Grep),
            KeyAction::RecentFiles => self.open_search(SearchMode::Recent),
            KeyAction::TasksView => self.open_tasks_view(),
            KeyAction::SearchInFile => {
                self.overlay = Overlay::InFileSearch {
                    query: self.in_file_query.clone().unwrap_or_default(),
                    prev_query: self.in_file_query.clone(),
                    prev_scroll: self.scroll,
                };
            }
            KeyAction::NextMatch => self.jump_search_match(true),
            KeyAction::PrevMatch => self.jump_search_match(false),
            KeyAction::FoldToggle => self.toggle_fold_current(),
            KeyAction::FoldAll => self.fold_all(),
            KeyAction::UnfoldAll => self.unfold_all(),
            KeyAction::FoldLevel(level) => self.fold_to_level(level),
            KeyAction::ToggleHarper => self.toggle_harper(),
            KeyAction::ReloadConfig => self.reload_config(),
            KeyAction::OpenEditor => {
                if let Some(doc) = &self.doc {
                    let line = self.current_source_line();
                    return AppAction::OpenEditor {
                        path: doc.path.clone(),
                        line,
                    };
                }
            }
            KeyAction::YankSection => self.yank_current_section(),
            KeyAction::ThemePicker => self.open_theme_picker(),
            KeyAction::HistoryBack => self.jump_back(),
            KeyAction::HistoryForward => self.jump_forward(),
            KeyAction::Top => {
                self.scroll = 0;
                self.active_row = 0;
                self.sync_outline_to_scroll();
            }
            KeyAction::Bottom => self.scroll_to_bottom(),
            KeyAction::LinkHints => self.activate_link_hints(),
            KeyAction::NextHeader => self.jump_next_header(),
            KeyAction::PrevHeader => self.jump_prev_header(),
            KeyAction::CenterCursor => self.center_cursor(),
            KeyAction::ScrollViewportDown => self.scroll_viewport_only(1),
            KeyAction::ScrollViewportUp => self.scroll_viewport_only(-1),
        }
        AppAction::None
    }

    pub fn reload_config(&mut self) {
        let new_config = Config::load();
        let (theme, palette) = resolve_theme(&new_config, self.terminal_palette.clone());
        self.theme = theme;
        self.terminal_palette = palette;
        self.kitty = KittyCapabilities::detect(new_config.kitty.text_sizing, new_config.kitty.images);
        self.config = new_config;
        self.code_cache.clear();
        self.rebuild_tree();
        self.rebuild_visual_rows();
        self.needs_terminal_clear = true;
        self.status_message = "Config reloaded".to_string();
    }

    fn handle_sidebar_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if !self.tree.is_empty() {
                    self.tree_selected = (self.tree_selected + 1).min(self.tree.len() - 1);
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.tree_selected = self.tree_selected.saturating_sub(1);
            }
            KeyCode::Char('l') | KeyCode::Right => {
                if let Some(entry) = self.tree.get(self.tree_selected).cloned() {
                    if entry.is_dir {
                        if !self.expanded_dirs.insert(entry.path.clone()) {
                            self.expanded_dirs.remove(&entry.path);
                        }
                        self.current_dir = entry.path;
                        self.rebuild_tree();
                    } else {
                        self.open_file(&entry.path, None, true);
                        self.active_pane = Pane::Viewer;
                    }
                }
            }
            KeyCode::Enter => {
                if let Some(entry) = self.tree.get(self.tree_selected).cloned() {
                    if entry.is_dir {
                        if !self.expanded_dirs.insert(entry.path.clone()) {
                            self.expanded_dirs.remove(&entry.path);
                        }
                        self.current_dir = entry.path;
                        self.rebuild_tree();
                    } else {
                        self.open_file(&entry.path, None, true);
                        if self.config.sidebar_autoclose {
                            self.sidebar_open = false;
                            self.needs_terminal_clear = true;
                        }
                        self.active_pane = Pane::Viewer;
                    }
                }
            }
            KeyCode::Char('h') | KeyCode::Left => {
                if let Some(entry) = self.tree.get(self.tree_selected).cloned() {
                    if entry.is_dir && self.expanded_dirs.contains(&entry.path) {
                        self.expanded_dirs.remove(&entry.path);
                        self.rebuild_tree();
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_outline_key(&mut self, key: KeyEvent) {
        let count = self.doc.as_ref().map(|d| d.headings.len()).unwrap_or(0);
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if count > 0 {
                    self.outline_selected = (self.outline_selected + 1).min(count - 1);
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.outline_selected = self.outline_selected.saturating_sub(1);
            }
            KeyCode::Enter => {
                if let Some(target_line) = self
                    .doc
                    .as_ref()
                    .and_then(|d| d.headings.get(self.outline_selected))
                    .map(|h| h.source_line)
                {
                    self.push_jump_history();
                    self.scroll_to_source_line(target_line);
                    self.active_pane = Pane::Viewer;
                }
            }
            _ => {}
        }
    }

    fn handle_viewer_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.move_cursor_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_cursor_by(-1),
            KeyCode::Char('H') => self.move_cursor_screen_pos(0),
            KeyCode::Char('M') => self.move_cursor_screen_pos(1),
            KeyCode::Char('L') => self.move_cursor_screen_pos(2),
            KeyCode::PageDown => self.scroll_by(self.viewport_height.max(1) as isize),
            KeyCode::PageUp => self.scroll_by(-(self.viewport_height.max(1) as isize)),
            KeyCode::Enter => self.activate_link_at_cursor(),
            _ => {}
        }
    }

    fn handle_overlay_key(&mut self, key: KeyEvent) -> AppAction {
        let mut reload_active = false;
        match &mut self.overlay {
            Overlay::Help => {
                if matches!(
                    key.code,
                    KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter | KeyCode::Esc
                ) {
                    self.overlay = Overlay::None;
                }
            }
            Overlay::InFileSearch { query, .. } => {
                let live_q = match key.code {
                    KeyCode::Enter => {
                        let q = query.trim().to_string();
                        self.in_file_query = if q.is_empty() { None } else { Some(q) };
                        self.overlay = Overlay::None;
                        self.rebuild_visual_rows();
                        if !self.search_matches.is_empty() {
                            self.jump_search_match(true);
                        }
                        None
                    }
                    KeyCode::Backspace => {
                        query.pop();
                        Some(query.trim().to_string())
                    }
                    KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                        query.push(c);
                        Some(query.trim().to_string())
                    }
                    _ => None,
                };
                if let Some(q) = live_q {
                    self.in_file_query = if q.is_empty() { None } else { Some(q) };
                    self.rebuild_visual_rows();
                    if let Some(&first) = self.search_matches.first() {
                        self.scroll = first;
                        self.active_row = first;
                        self.match_cursor = 0;
                        self.sync_outline_to_scroll();
                    }
                }
            }
            Overlay::ThemePicker { themes, selected } => {
                let is_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                let move_down = matches!(key.code, KeyCode::Down | KeyCode::Char('j'))
                    || (is_ctrl && key.code == KeyCode::Char('n'));
                let move_up = matches!(key.code, KeyCode::Up | KeyCode::Char('k'))
                    || (is_ctrl && key.code == KeyCode::Char('p'));
                if move_down {
                    if !themes.is_empty() {
                        *selected = (*selected + 1) % themes.len();
                        let name = themes[*selected];
                        self.theme =
                            Theme::by_name(name).with_overrides(&self.config.theme_overrides);
                        self.rebuild_visual_rows();
                    }
                } else if move_up {
                    if !themes.is_empty() {
                        *selected = if *selected == 0 {
                            themes.len() - 1
                        } else {
                            *selected - 1
                        };
                        let name = themes[*selected];
                        self.theme =
                            Theme::by_name(name).with_overrides(&self.config.theme_overrides);
                        self.rebuild_visual_rows();
                    }
                } else if key.code == KeyCode::Enter {
                    let name = themes[*selected].to_string();
                    self.config.theme = name.clone();
                    self.config.use_terminal_theme = false;
                    let _ = self.config.save();
                    self.status_message = format!("Theme set to {}", self.theme.display_name);
                    self.overlay = Overlay::None;
                }
            }
            Overlay::Tasks {
                filter,
                items,
                selected,
            } => {
                let is_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                let visible_idx: Vec<usize> = items
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| filter.matches(t.state))
                    .map(|(i, _)| i)
                    .collect();
                let move_down = matches!(key.code, KeyCode::Down | KeyCode::Char('j'))
                    || (is_ctrl && key.code == KeyCode::Char('n'));
                let move_up = matches!(key.code, KeyCode::Up | KeyCode::Char('k'))
                    || (is_ctrl && key.code == KeyCode::Char('p'));
                if move_down {
                    if !visible_idx.is_empty() {
                        *selected = (*selected + 1).min(visible_idx.len() - 1);
                    }
                } else if move_up {
                    *selected = selected.saturating_sub(1);
                } else {
                    match key.code {
                        KeyCode::Char('q') => {
                            self.overlay = Overlay::None;
                            self.needs_terminal_clear = true;
                        }
                        KeyCode::Char('f') => {
                            *filter = filter.cycle();
                            *selected = 0;
                        }
                        KeyCode::Char('o') => {
                            if let Some(&idx) = visible_idx.get(*selected) {
                                let target = items[idx].clone();
                                self.overlay = Overlay::None;
                                self.open_file(&target.path, Some(target.line), true);
                                self.active_pane = Pane::Viewer;
                            }
                        }
                        KeyCode::Enter | KeyCode::Tab => {
                            let cycle_all = key.code == KeyCode::Tab;
                            if let Some(&idx) = visible_idx.get(*selected) {
                                let path = items[idx].path.clone();
                                let line_no = items[idx].line;
                                let cur = items[idx].state;
                                let next = if cycle_all {
                                    match cur {
                                        ' ' => 'x',
                                        'x' => '?',
                                        '?' => '/',
                                        _ => ' ',
                                    }
                                } else if cur == 'x' {
                                    ' '
                                } else {
                                    'x'
                                };
                                if let Ok(raw) = fs::read_to_string(&path) {
                                    if let Some(updated) =
                                        replace_task_marker_on_line(&raw, line_no, next)
                                    {
                                        if fs::write(&path, updated).is_ok() {
                                            items[idx].state = next;
                                            if self
                                                .doc
                                                .as_ref()
                                                .is_some_and(|d| d.path == path)
                                            {
                                                reload_active = true;
                                            }
                                            self.status_message = format!("Task marked [{next}]");
                                            if !filter.matches(next) && *selected > 0 {
                                                *selected = selected.saturating_sub(1);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            Overlay::Harper { selected } => {
                let is_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                let move_down = matches!(key.code, KeyCode::Down)
                    || matches!(key.code, KeyCode::Char('j'))
                    || (is_ctrl && key.code == KeyCode::Char('n'));
                let move_up = matches!(key.code, KeyCode::Up)
                    || matches!(key.code, KeyCode::Char('k'))
                    || (is_ctrl && key.code == KeyCode::Char('p'));
                if move_down {
                    if !self.diagnostics.is_empty() {
                        *selected = (*selected + 1).min(self.diagnostics.len() - 1);
                        let line = self.diagnostics[*selected].line;
                        self.scroll_to_source_line(line);
                    }
                } else if move_up {
                    if !self.diagnostics.is_empty() {
                        *selected = selected.saturating_sub(1);
                        let line = self.diagnostics[*selected].line;
                        self.scroll_to_source_line(line);
                    }
                } else {
                    match key.code {
                        KeyCode::Enter => {
                            let idx = *selected;
                            if let (Some(doc), Some(diag)) = (
                                self.doc.as_ref().map(|d| d.path.clone()),
                                self.diagnostics.get(idx).cloned(),
                            ) {
                                if let Some(fix) = diag.suggestions.first() {
                                    match harper::apply_quick_fix(&doc, &diag, fix) {
                                        Ok(_) => {
                                            self.status_message = format!(
                                                "Applied Harper fix: \"{}\" → \"{fix}\"",
                                                diag.original_text
                                            );
                                            self.reload_active_file();
                                            self.run_harper_async();
                                        }
                                        Err(e) => {
                                            self.status_message = format!("Harper fix failed: {e}");
                                        }
                                    }
                                } else {
                                    self.scroll_to_source_line(diag.line);
                                    self.overlay = Overlay::None;
                                }
                            }
                        }
                        KeyCode::Char('a') => {
                            if let Some(diag) = self.diagnostics.get(*selected).cloned() {
                                let dict_path = self
                                    .config
                                    .harper
                                    .user_dictionary
                                    .clone()
                                    .unwrap_or_else(Config::default_dictionary_path);
                                let _ = harper::add_to_user_dictionary(
                                    &dict_path,
                                    &diag.original_text,
                                );
                                self.status_message =
                                    format!("Added \"{}\" to user dictionary", diag.original_text);
                                self.run_harper_async();
                            }
                        }
                        KeyCode::Char('q') => {
                            self.overlay = Overlay::None;
                        }
                        _ => {}
                    }
                }
            }
            Overlay::Search {
                mode,
                scope,
                query,
                hits,
                selected,
            } => {
                let mut refresh = false;
                let mut selection_changed = false;
                let is_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                if key.code == KeyCode::Tab || (is_ctrl && key.code == KeyCode::Char('s')) {
                    *scope = scope.toggle();
                    refresh = true;
                } else if matches!(key.code, KeyCode::Down)
                    || (is_ctrl && matches!(key.code, KeyCode::Char('j') | KeyCode::Char('n')))
                {
                    if !hits.is_empty() {
                        *selected = (*selected + 1).min(hits.len() - 1);
                        selection_changed = true;
                    }
                } else if matches!(key.code, KeyCode::Up)
                    || (is_ctrl && matches!(key.code, KeyCode::Char('k') | KeyCode::Char('p')))
                {
                    let prev = *selected;
                    *selected = selected.saturating_sub(1);
                    selection_changed = *selected != prev;
                } else {
                    match key.code {
                        KeyCode::Enter => {
                            if let Some(hit) = hits.get(*selected).cloned() {
                                self.overlay = Overlay::None;
                                self.open_file(&hit.path, hit.line, true);
                                self.active_pane = Pane::Viewer;
                                return AppAction::None;
                            }
                        }
                        KeyCode::Backspace => {
                            query.pop();
                            refresh = true;
                        }
                        KeyCode::Char(c) if !is_ctrl => {
                            query.push(c);
                            refresh = true;
                        }
                        _ => {}
                    }
                }

                if refresh {
                    let scope_dir = match *scope {
                        SearchScope::RootFolder => None,
                        SearchScope::CurrentFolder => Some(self.current_dir.clone()),
                    };
                    match *mode {
                        SearchMode::Grep => {
                            if query.trim().is_empty() {
                                self.pending_grep = None;
                                hits.clear();
                                *selected = 0;
                                selection_changed = true;
                            } else {
                                self.pending_grep =
                                    Some((query.clone(), *scope, Instant::now()));
                            }
                        }
                        SearchMode::Files => {
                            let root = self.root.clone();
                            let engine = self
                                .search_engine
                                .get_or_insert_with(|| FffSearchEngine::new(root));
                            *hits = engine.find_files(query, &self.config, scope_dir.as_deref());
                            *selected = 0;
                            selection_changed = true;
                        }
                        SearchMode::Recent => {
                            let root = self.root.clone();
                            let engine = self
                                .search_engine
                                .get_or_insert_with(|| FffSearchEngine::new(root));
                            *hits = engine.recent_files(&self.config, scope_dir.as_deref());
                            *selected = 0;
                            selection_changed = true;
                        }
                    }
                }

                if selection_changed {
                    self.update_search_preview();
                }
            }
            Overlay::None => {}
        }
        if reload_active {
            self.reload_active_file();
        }
        AppAction::None
    }

    pub fn open_file(&mut self, path: &Path, target_line: Option<usize>, push_history: bool) {
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if self.config.remember_file_position {
            if let Some(doc) = &self.doc {
                let prev_key = fs::canonicalize(&doc.path).unwrap_or_else(|_| doc.path.clone());
                self.file_positions
                    .insert(prev_key, (self.scroll, self.active_row));
            }
        }
        if push_history {
            self.push_jump_history();
        }

        let Ok(raw) = fs::read_to_string(path) else {
            self.status_message = format!("Failed to read {}", path.display());
            return;
        };

        if let Some(parent) = path.parent() {
            self.current_dir = parent.to_path_buf();
        }
        let parsed = ParsedDocument::parse(path.to_path_buf(), raw);
        self.ensure_search_engine().record_access(path);
        self.doc = Some(parsed);
        self.code_cache.clear();
        self.scroll = 0;
        self.active_row = 0;
        self.outline_selected = 0;
        self.in_file_query = None;
        self.search_matches.clear();
        self.match_cursor = 0;
        self.diagnostics.clear();
        self.harper_rx = None;
        self.harper_loading = false;
        self.link_hints_active = false;
        self.link_hint_input.clear();
        self.link_hints.clear();
        self.visual_selection = None;
        self.needs_terminal_clear = true;
        self.rebuild_visual_rows();

        if let Some(line) = target_line {
            self.scroll_to_source_line(line);
        } else if self.config.remember_file_position {
            if let Some(&(s, a)) = self.file_positions.get(&canonical) {
                let max_idx = self.visual_rows.len().saturating_sub(1);
                self.scroll = s.min(max_idx);
                self.active_row = a.min(max_idx);
                self.sync_outline_to_scroll();
            }
        }
        if self.harper_enabled {
            self.run_harper_async();
        }
        self.status_message = format!("Opened {}", search::relative_display(&self.root, path));
    }

    pub fn reload_active_file(&mut self) {
        let Some(path) = self.doc.as_ref().map(|d| d.path.clone()) else {
            return;
        };
        let prev_scroll = self.scroll;
        if let Ok(raw) = fs::read_to_string(&path) {
            self.doc = Some(ParsedDocument::parse(path, raw));
            self.code_cache.clear();
            self.rebuild_visual_rows();
            self.scroll = prev_scroll.min(self.visual_rows.len().saturating_sub(1));
            self.active_row = self.active_row.min(self.visual_rows.len().saturating_sub(1));
            self.sync_outline_to_scroll();
            if self.harper_enabled {
                self.run_harper_async();
            }
            self.status_message = "Reloaded file".to_string();
        }
    }

    pub fn rebuild_visual_rows(&mut self) {
        let Some(doc) = &self.doc else {
            self.visual_rows.clear();
            return;
        };
        let folded = self
            .fold_state
            .get(&doc.path)
            .cloned()
            .unwrap_or_default();
        let max_img_rows = ((self.viewport_height as u32
            * self.config.kitty.max_image_height_percent as u32)
            / 100)
            .max(6) as usize;
        self.visual_rows = doc.render_visual_rows(
            &self.theme,
            &folded,
            &self.config.kitty.heading_scales,
            self.kitty.text_sizing,
            self.kitty.images,
            max_img_rows,
            self.viewport_width,
            self.in_file_query.as_deref(),
            &self.diagnostics,
            &mut self.code_cache,
            self.config.show_code_line_numbers,
            self.config.wrap_lines,
            self.config.render_mermaid,
        );
        self.recompute_in_file_matches();
        let max_idx = self.visual_rows.len().saturating_sub(1);
        self.scroll = self.scroll.min(max_idx);
        self.active_row = self.active_row.min(max_idx);
    }

    pub fn rebuild_tree(&mut self) {
        let mut out = Vec::new();
        self.collect_tree_dir(&self.root.clone(), 0, &mut out);
        self.tree = out;
        if self.tree_selected >= self.tree.len() {
            self.tree_selected = self.tree.len().saturating_sub(1);
        }
    }

    /// Single-pass bottom-up tree builder. Returns `true` if `dir` contains at least one
    /// Markdown file anywhere inside, avoiding redundant `walk_markdown_files()` traversals.
    fn collect_tree_dir(&self, dir: &Path, depth: usize, out: &mut Vec<TreeEntry>) -> bool {
        let Ok(rd) = fs::read_dir(dir) else {
            return false;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| {
            let is_file = e.file_type().map(|t| t.is_file()).unwrap_or(true);
            (is_file, e.file_name().to_string_lossy().to_ascii_lowercase())
        });

        let mut has_md = false;
        for entry in entries {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if !self.config.show_dotfiles && name.starts_with('.') {
                continue;
            }
            if name == "target" || name == "node_modules" || name == ".git" {
                continue;
            }
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir {
                let insert_at = out.len();
                let expanded = self.expanded_dirs.contains(&path);
                let child_has_md = if expanded {
                    self.collect_tree_dir(&path, depth + 1, out)
                } else {
                    self.dir_has_markdown(&path)
                };
                if child_has_md {
                    has_md = true;
                    out.insert(
                        insert_at,
                        TreeEntry {
                            path,
                            name,
                            is_dir: true,
                            depth,
                        },
                    );
                }
            } else if self.config.is_markdown_path(&path) {
                has_md = true;
                out.push(TreeEntry {
                    path,
                    name,
                    is_dir: false,
                    depth,
                });
            }
        }
        has_md
    }

    fn dir_has_markdown(&self, dir: &Path) -> bool {
        let Ok(rd) = fs::read_dir(dir) else {
            return false;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if !self.config.show_dotfiles && name.starts_with('.') {
                continue;
            }
            if name == "target" || name == "node_modules" || name == ".git" {
                continue;
            }
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir {
                if self.dir_has_markdown(&path) {
                    return true;
                }
            } else if self.config.is_markdown_path(&path) {
                return true;
            }
        }
        false
    }

    fn find_default_readme(&self) -> Option<PathBuf> {
        for name in ["README.md", "readme.md", "README.markdown"] {
            let candidate = self.root.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }

    fn toggle_sidebar(&mut self) {
        self.sidebar_open = !self.sidebar_open;
        self.needs_terminal_clear = true;
        if self.sidebar_open {
            self.active_pane = Pane::Sidebar;
        } else if self.active_pane == Pane::Sidebar {
            self.active_pane = Pane::Viewer;
        }
    }

    fn switch_pane_left(&mut self) {
        match self.active_pane {
            Pane::Outline => self.active_pane = Pane::Viewer,
            Pane::Viewer if self.sidebar_open => self.active_pane = Pane::Sidebar,
            _ => {}
        }
    }

    fn switch_pane_right(&mut self) {
        match self.active_pane {
            Pane::Sidebar => self.active_pane = Pane::Viewer,
            Pane::Viewer if self.outline_open => self.active_pane = Pane::Outline,
            _ => {}
        }
    }

    fn cycle_pane(&mut self, forward: bool) {
        let mut panes = Vec::with_capacity(3);
        if self.sidebar_open {
            panes.push(Pane::Sidebar);
        }
        panes.push(Pane::Viewer);
        if self.outline_open {
            panes.push(Pane::Outline);
        }
        if panes.len() <= 1 {
            return;
        }
        let pos = panes
            .iter()
            .position(|&p| p == self.active_pane)
            .unwrap_or(0);
        let next = if forward {
            (pos + 1) % panes.len()
        } else {
            (pos + panes.len() - 1) % panes.len()
        };
        self.active_pane = panes[next];
    }

    fn toggle_outline(&mut self) {
        self.outline_open = !self.outline_open;
        self.needs_terminal_clear = true;
        if !self.outline_open && self.active_pane == Pane::Outline {
            self.active_pane = Pane::Viewer;
        }
    }

    fn toggle_fold_current(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        let path = doc.path.clone();
        let cur_idx = self
            .visual_rows
            .get(self.active_row)
            .map(|r| r.block_index)
            .unwrap_or(0);
        // Find the nearest heading at or above the active row.
        let heading_idx = doc
            .headings
            .iter()
            .rev()
            .find(|h| h.block_index <= cur_idx)
            .map(|h| h.block_index);
        if let Some(hidx) = heading_idx {
            let set = self.fold_state.entry(path).or_default();
            if !set.insert(hidx) {
                set.remove(&hidx);
            }
            self.rebuild_visual_rows();
        }
    }

    fn fold_all(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        let set: HashSet<usize> = doc.headings.iter().map(|h| h.block_index).collect();
        self.fold_state.insert(doc.path.clone(), set);
        self.rebuild_visual_rows();
        self.status_message = "Folded all sections".to_string();
    }

    fn unfold_all(&mut self) {
        if let Some(doc) = &self.doc {
            self.fold_state.remove(&doc.path);
            self.rebuild_visual_rows();
            self.status_message = "Unfolded all sections".to_string();
        }
    }

    fn fold_to_level(&mut self, level: u8) {
        let Some(doc) = &self.doc else {
            return;
        };
        let set: HashSet<usize> = doc
            .headings
            .iter()
            .filter(|h| h.level >= level)
            .map(|h| h.block_index)
            .collect();
        self.fold_state.insert(doc.path.clone(), set);
        self.rebuild_visual_rows();
        self.status_message = format!("Folded headings level >= H{level}");
    }

    fn open_search(&mut self, mode: SearchMode) {
        let scope = SearchScope::CurrentFolder;
        let scope_dir = self.current_dir.clone();
        let config = self.config.clone();
        let hits = match mode {
            SearchMode::Files => {
                self.ensure_search_engine()
                    .find_files("", &config, Some(&scope_dir))
            }
            SearchMode::Recent => {
                self.ensure_search_engine()
                    .recent_files(&config, Some(&scope_dir))
            }
            SearchMode::Grep => Vec::new(),
        };
        self.pending_grep = None;
        self.overlay = Overlay::Search {
            mode,
            scope,
            query: String::new(),
            hits,
            selected: 0,
        };
        self.update_search_preview();
    }

    /// Update the live Markdown preview cached for the currently highlighted search hit.
    pub fn update_search_preview(&mut self) {
        if !self.config.search_preview {
            self.search_preview_cache = None;
            return;
        }
        let target = match &self.overlay {
            Overlay::Search { hits, selected, .. } => {
                hits.get(*selected).map(|h| (h.path.clone(), h.line))
            }
            _ => None,
        };
        let Some((path, line)) = target else {
            self.search_preview_cache = None;
            return;
        };
        if let Some((cached_path, cached_line, _)) = &self.search_preview_cache {
            if *cached_path == path && *cached_line == line {
                return;
            }
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            self.search_preview_cache = None;
            return;
        };
        let doc = ParsedDocument::parse(path.clone(), raw);
        let mut temp_cache = HashMap::new();
        let rows = doc.render_visual_rows(
            &self.theme,
            &HashSet::new(),
            &self.config.kitty.heading_scales,
            false,
            false,
            0,
            60,
            None,
            &[],
            &mut temp_cache,
            self.config.show_code_line_numbers,
            self.config.wrap_lines,
            self.config.render_mermaid,
        );
        let start = line
            .and_then(|l| rows.iter().position(|r| r.source_line >= l))
            .map(|p| p.saturating_sub(3))
            .unwrap_or(0);
        let preview_lines: Vec<Line<'static>> = rows
            .into_iter()
            .skip(start)
            .take(40)
            .map(|r| r.line)
            .collect();
        self.search_preview_cache = Some((path, line, preview_lines));
        self.needs_terminal_clear = true;
    }

    fn open_tasks_view(&mut self) {
        if !self.config.tasks_view_enabled {
            self.status_message = "Tasks view is disabled in config".to_string();
            return;
        }
        let items = collect_tasks_in_dir(&self.root, &self.current_dir, &self.config);
        self.overlay = Overlay::Tasks {
            filter: TaskFilter::All,
            items,
            selected: 0,
        };
    }

    fn open_theme_picker(&mut self) {
        let themes: Vec<&'static str> = Theme::all_names().to_vec();
        let selected = themes
            .iter()
            .position(|&t| t == self.theme.name)
            .unwrap_or(0);
        self.overlay = Overlay::ThemePicker { themes, selected };
    }

    fn toggle_harper(&mut self) {
        if !harper::is_available() {
            self.status_message = "Harper feature is disabled in this build".to_string();
            return;
        }
        self.harper_enabled = true;
        self.run_harper_async();
        self.overlay = Overlay::Harper { selected: 0 };
    }

    fn run_harper_async(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        let dict_path = self
            .config
            .harper
            .user_dictionary
            .clone()
            .unwrap_or_else(Config::default_dictionary_path);
        self.harper_loading = true;
        self.harper_rx = Some(harper::lint_async(
            doc.path.clone(),
            doc.raw_text.clone(),
            self.config.harper.dialect.clone(),
            dict_path,
        ));
    }

    fn scroll_by(&mut self, delta: isize) {
        let max_scroll = self.visual_rows.len().saturating_sub(1) as isize;
        let next = (self.scroll as isize + delta).clamp(0, max_scroll) as usize;
        self.scroll = next;
        self.active_row = next;
        self.sync_outline_to_scroll();
    }

    /// Move the active cursor row up/down, scrolling the viewport only when it hits an edge.
    pub fn move_cursor_by(&mut self, delta: isize) {
        if self.visual_rows.is_empty() {
            return;
        }
        let max_row = self.visual_rows.len().saturating_sub(1) as isize;
        let next = (self.active_row as isize + delta).clamp(0, max_row) as usize;
        self.active_row = next;

        let vh = self.viewport_height.max(1);
        if self.active_row < self.scroll {
            self.scroll = self.active_row;
        } else if self.active_row >= self.scroll + vh {
            self.scroll = self.active_row + 1 - vh;
        }
        self.sync_outline_to_scroll();
    }

    /// Scroll the viewport without moving the cursor unless it leaves the visible range.
    pub fn scroll_viewport_only(&mut self, delta: isize) {
        if self.visual_rows.is_empty() {
            return;
        }
        let vh = self.viewport_height.max(1);
        let max_scroll = self.visual_rows.len().saturating_sub(1) as isize;
        self.scroll = (self.scroll as isize + delta).clamp(0, max_scroll) as usize;

        if self.active_row < self.scroll {
            self.active_row = self.scroll;
        } else if self.active_row >= self.scroll + vh {
            self.active_row = (self.scroll + vh - 1).min(self.visual_rows.len().saturating_sub(1));
        }
        self.sync_outline_to_scroll();
    }

    /// Vertically center the active cursor row in the viewer viewport (`zz`).
    pub fn center_cursor(&mut self) {
        if self.visual_rows.is_empty() {
            return;
        }
        let vh = self.viewport_height.max(1);
        let max_scroll = self.visual_rows.len().saturating_sub(vh);
        self.scroll = self.active_row.saturating_sub(vh / 2).min(max_scroll);
    }

    /// Move cursor to top (0), middle (1), or bottom (2) of the visible viewport without scrolling (`H`/`M`/`L`).
    pub fn move_cursor_screen_pos(&mut self, pos: u8) {
        if self.visual_rows.is_empty() {
            return;
        }
        let last_row = self.visual_rows.len().saturating_sub(1);
        let vh = self.viewport_height.max(1);
        let bottom = self.scroll.saturating_add(vh - 1).min(last_row);
        self.active_row = match pos {
            0 => self.scroll.min(last_row),
            1 => (self.scroll + bottom) / 2,
            _ => bottom,
        };
        self.sync_outline_to_scroll();
    }

    /// Jump cursor to the next heading below the current active row (`]]`).
    pub fn jump_next_header(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        let cur_line = self.current_source_line();
        if let Some(target_line) = doc
            .headings
            .iter()
            .find(|h| h.source_line > cur_line)
            .map(|h| h.source_line)
        {
            self.scroll_to_source_line(target_line);
        }
    }

    /// Jump cursor to the previous heading above the current active row (`[[`).
    pub fn jump_prev_header(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        let cur_line = self.current_source_line();
        if let Some(target_line) = doc
            .headings
            .iter()
            .rev()
            .find(|h| h.source_line < cur_line)
            .map(|h| h.source_line)
        {
            self.scroll_to_source_line(target_line);
        }
    }

    fn scroll_to_bottom(&mut self) {
        let end = self.visual_rows.len().saturating_sub(self.viewport_height.max(1));
        self.scroll = end;
        self.active_row = self.visual_rows.len().saturating_sub(1);
        self.sync_outline_to_scroll();
    }

    fn scroll_to_source_line(&mut self, line: usize) {
        if let Some(pos) = self
            .visual_rows
            .iter()
            .position(|r| r.source_line >= line)
        {
            self.scroll = pos;
            self.active_row = pos;
            self.sync_outline_to_scroll();
        }
    }

    /// Highlight the Outline heading matching the current reading position.
    pub fn sync_outline_to_scroll(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        if doc.headings.is_empty() {
            return;
        }
        if self.active_row == 0 {
            self.outline_selected = 0;
            return;
        }
        // Skip blank/padding rows between headings so Outline never jumps back to start mid-document.
        if let Some(row) = self.visual_rows.get(self.active_row) {
            if matches!(row.kind, crate::markdown::VisualRowKind::HeadingPad)
                || row.plain_text.is_empty()
            {
                return;
            }
        }
        let line = self.current_source_line();
        if let Some(idx) = active_outline_index(&doc.headings, line) {
            self.outline_selected = idx;
        }
    }

    pub fn current_source_line(&self) -> usize {
        self.visual_rows
            .get(self.active_row)
            .or_else(|| self.visual_rows.get(self.scroll))
            .map(|r| r.source_line)
            .unwrap_or(1)
    }

    pub fn total_source_lines(&self) -> usize {
        self.doc
            .as_ref()
            .map(|d| d.raw_text.lines().count().max(1))
            .unwrap_or(1)
    }

    pub fn scroll_percent(&self) -> u16 {
        let total = self.visual_rows.len();
        if total <= 1 {
            return 100;
        }
        let end = self.scroll.saturating_add(self.viewport_height).min(total);
        ((end as u32 * 100) / total as u32).clamp(1, 100) as u16
    }

    fn recompute_in_file_matches(&mut self) {
        self.search_matches.clear();
        let Some(q) = self.in_file_query.as_deref() else {
            return;
        };
        let q_low = q.to_ascii_lowercase();
        if q_low.is_empty() {
            return;
        }
        for (idx, row) in self.visual_rows.iter().enumerate() {
            if row.plain_text.to_ascii_lowercase().contains(&q_low) {
                self.search_matches.push(idx);
            }
        }
        self.match_cursor = 0;
    }

    fn jump_search_match(&mut self, forward: bool) {
        if self.search_matches.is_empty() {
            return;
        }
        if forward {
            self.match_cursor = (self.match_cursor + 1) % self.search_matches.len();
        } else {
            self.match_cursor = if self.match_cursor == 0 {
                self.search_matches.len() - 1
            } else {
                self.match_cursor - 1
            };
        }
        let target = self.search_matches[self.match_cursor];
        self.scroll = target;
        self.active_row = target;
        self.sync_outline_to_scroll();
        self.status_message = format!(
            "Match {}/{}",
            self.match_cursor + 1,
            self.search_matches.len()
        );
    }

    fn current_jump_point(&self) -> Option<JumpPoint> {
        let doc = self.doc.as_ref()?;
        Some(JumpPoint {
            path: doc.path.clone(),
            source_line: self.current_source_line(),
            scroll: self.scroll,
            active_row: self.active_row,
        })
    }

    fn push_jump_history(&mut self) {
        if let Some(jp) = self.current_jump_point() {
            self.history_back.push(jp);
            self.history_forward.clear();
        }
    }

    fn restore_jump_point(&mut self, jp: JumpPoint) {
        let same_file = self
            .doc
            .as_ref()
            .is_some_and(|d| d.path == jp.path);
        if !same_file {
            self.open_file(&jp.path, None, false);
        }
        let max_idx = self.visual_rows.len().saturating_sub(1);
        if jp.active_row <= max_idx && jp.scroll <= max_idx {
            self.scroll = jp.scroll;
            self.active_row = jp.active_row;
            self.sync_outline_to_scroll();
        } else {
            self.scroll_to_source_line(jp.source_line);
        }
    }

    fn jump_back(&mut self) {
        if let Some(prev) = self.history_back.pop() {
            if let Some(cur) = self.current_jump_point() {
                self.history_forward.push(cur);
            }
            self.restore_jump_point(prev);
        }
    }

    fn jump_forward(&mut self) {
        if let Some(next) = self.history_forward.pop() {
            if let Some(cur) = self.current_jump_point() {
                self.history_back.push(cur);
            }
            self.restore_jump_point(next);
        }
    }

    fn toggle_task_at_cursor(&mut self, cycle_all: bool) -> bool {
        if self.active_pane != Pane::Viewer {
            return false;
        }
        let Some(row) = self.visual_rows.get(self.active_row) else {
            return false;
        };
        let Some(doc) = &self.doc else {
            return false;
        };
        let Some(DocBlock::ListItem {
            task: Some(cur),
            source_line,
            ..
        }) = doc.blocks.get(row.block_index)
        else {
            return false;
        };
        let next = if cycle_all {
            match *cur {
                ' ' => 'x',
                'x' => '?',
                '?' => '/',
                _ => ' ',
            }
        } else if *cur == 'x' {
            ' '
        } else {
            'x'
        };
        let path = doc.path.clone();
        let line_no = *source_line;
        let Ok(raw) = fs::read_to_string(&path) else {
            return false;
        };
        let Some(updated) = replace_task_marker_on_line(&raw, line_no, next) else {
            return false;
        };
        if fs::write(&path, updated).is_ok() {
            self.reload_active_file();
            self.status_message = format!("Task marked [{next}]");
            return true;
        }
        false
    }

    fn activate_link_at_cursor(&mut self) {
        if self.toggle_task_at_cursor(false) {
            return;
        }
        let Some(row) = self
            .visual_rows
            .get(self.active_row)
            .or_else(|| self.visual_rows.get(self.scroll))
        else {
            return;
        };
        if let Some(link) = row
            .link_spans
            .first()
            .map(|l| l.target.clone())
            .or_else(|| row.links.first().cloned())
        {
            self.follow_link(&link);
        } else if matches!(row.kind, crate::markdown::VisualRowKind::Heading { .. }) {
            self.toggle_fold_current();
        }
    }

    pub fn follow_link(&mut self, link: &str) {
        if let Some(row_str) = link.strip_prefix("heading:") {
            if let Ok(row_idx) = row_str.parse::<usize>() {
                if row_idx < self.visual_rows.len() {
                    if self.active_row == row_idx {
                        self.toggle_fold_current();
                    } else {
                        self.push_jump_history();
                        self.active_row = row_idx;
                        self.sync_outline_to_scroll();
                        self.status_message = "Jumped to heading".to_string();
                    }
                }
            }
            return;
        }

        if link.starts_with("http://") || link.starts_with("https://") {
            match open_external(link) {
                Ok(_) => self.status_message = format!("Opened link: {link}"),
                Err(e) => self.status_message = format!("Failed to open link ({e}): {link}"),
            }
            return;
        }

        if let Some(wiki_raw) = link.strip_prefix("wikilink:") {
            let (page_part, anchor_part) = match wiki_raw.split_once('#') {
                Some((p, a)) => (p.trim(), Some(a.trim()).filter(|s| !s.is_empty())),
                None => (wiki_raw.trim(), None),
            };
            if page_part.is_empty() {
                if let Some(anchor) = anchor_part {
                    self.push_jump_history();
                    self.jump_to_heading_anchor(anchor);
                }
                return;
            }
            if let Some(path) = self.resolve_wikilink(page_part) {
                self.open_file(&path, None, true);
                if let Some(anchor) = anchor_part {
                    self.jump_to_heading_anchor(anchor);
                }
                return;
            }
            self.status_message = format!("Wikilink not found: [[{wiki_raw}]]");
            return;
        }

        if let Some(anchor) = link.strip_prefix('#') {
            self.push_jump_history();
            self.jump_to_heading_anchor(&percent_decode(anchor));
            return;
        }

        let trimmed = link
            .trim()
            .strip_prefix('<')
            .and_then(|s| s.strip_suffix('>'))
            .unwrap_or(link.trim());
        let without_scheme = trimmed.strip_prefix("file://").unwrap_or(trimmed);
        let (raw_path, anchor_part) = match without_scheme.split_once('#') {
            Some((p, a)) => (p, Some(percent_decode(a)).filter(|s| !s.is_empty())),
            None => (without_scheme, None),
        };
        let clean = percent_decode(raw_path);
        let mut candidates = Vec::new();
        if Path::new(&clean).is_absolute() {
            candidates.push(PathBuf::from(&clean));
        } else {
            if let Some(doc) = &self.doc {
                if let Some(parent) = doc.path.parent() {
                    candidates.push(parent.join(&clean));
                }
            }
            candidates.push(self.root.join(&clean));
        }

        // Case-insensitive filename fallback under root if exact path is missing.
        let found = candidates.into_iter().find(|c| c.is_file()).or_else(|| {
            let needle = clean.to_ascii_lowercase();
            let base = Path::new(&clean).file_name()?.to_str()?.to_ascii_lowercase();
            search::walk_markdown_files(&self.root, &self.root, &self.config)
                .into_iter()
                .find(|p| {
                    p.to_string_lossy().to_ascii_lowercase().ends_with(&needle)
                        || p.file_name()
                            .and_then(|s| s.to_str())
                            .is_some_and(|s| s.to_ascii_lowercase() == base)
                })
        });

        if let Some(candidate) = found {
                if self.config.is_markdown_path(&candidate) {
                    self.open_file(&candidate, None, true);
                    if let Some(anchor) = anchor_part {
                        self.jump_to_heading_anchor(&anchor);
                    }
                } else if is_external_open_ext(&candidate) {
                    match open_external(&candidate) {
                        Ok(_) => {
                            self.status_message =
                                format!("Opened externally: {}", candidate.display())
                        }
                        Err(e) => {
                            self.status_message =
                                format!("Failed to open ({e}): {}", candidate.display())
                        }
                    }
                } else {
                    self.pending_editor = Some((candidate, 1));
                }
                return;
        }
        self.status_message = format!("Link target not found: {link}");
    }

    fn jump_to_heading_anchor(&mut self, anchor: &str) {
        let wanted = heading_slug(anchor);
        let found = self
            .doc
            .as_ref()
            .and_then(|d| {
                d.headings
                    .iter()
                    .find(|h| heading_slug(&h.text) == wanted)
                    .map(|h| h.source_line)
            });
        if let Some(line) = found {
            self.scroll_to_source_line(line);
            self.status_message = format!("Jumped to #{anchor}");
        } else {
            self.status_message = format!("Anchor not found: #{anchor}");
        }
    }

    fn resolve_wikilink(&self, page: &str) -> Option<PathBuf> {
        let has_ext = Path::new(page).extension().is_some();
        let candidates = if has_ext {
            vec![page.to_string()]
        } else {
            let mut v = vec![format!("{page}.md")];
            for ext in &self.config.markdown_extensions {
                let c = format!("{page}.{ext}");
                if !v.contains(&c) {
                    v.push(c);
                }
            }
            v
        };

        // 1. Check relative to current document's directory first.
        if let Some(parent) = self.doc.as_ref().and_then(|d| d.path.parent()) {
            for name in &candidates {
                let p = parent.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
        }

        // 2. Check relative to workspace root.
        for name in &candidates {
            let p = self.root.join(name);
            if p.is_file() {
                return Some(p);
            }
        }

        // 3. Fallback search by filename stem across Markdown files under root.
        let needle = Path::new(page)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(page)
            .to_ascii_lowercase();
        let files = search::walk_markdown_files(&self.root, &self.root, &self.config);
        files.into_iter().find(|p| {
            p.file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case(&needle))
                || p.file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case(&needle))
        })
    }

    /// Populate 1- or 2-character home-row hint labels over all visible links and headings (`fl`).
    pub fn activate_link_hints(&mut self) {
        let start = self.scroll.min(self.visual_rows.len());
        let end = (start + self.viewport_height.max(1)).min(self.visual_rows.len());
        let mut raw_targets: Vec<(usize, usize, String)> = Vec::new();
        for (abs_idx, row) in self.visual_rows[start..end].iter().enumerate() {
            let row_idx = start + abs_idx;
            if matches!(row.kind, crate::markdown::VisualRowKind::Heading { .. })
                && row.link_spans.is_empty()
            {
                raw_targets.push((row_idx, 0, format!("heading:{row_idx}")));
            } else {
                for ls in &row.link_spans {
                    raw_targets.push((row_idx, ls.start_col, ls.target.clone()));
                }
            }
        }
        if raw_targets.is_empty() {
            self.link_hints_active = false;
            self.link_hints.clear();
            self.link_hint_input.clear();
            self.status_message = "No visible links".to_string();
            return;
        }
        let labels = generate_hint_labels(raw_targets.len());
        self.link_hints = raw_targets
            .into_iter()
            .zip(labels)
            .map(|((row_index, col, target), label)| LinkHint {
                row_index,
                col,
                target,
                label,
            })
            .collect();
        self.link_hint_input.clear();
        self.link_hints_active = true;
        self.status_message = "Hint mode: type label (Esc to cancel)".to_string();
    }

    fn yank_current_section(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        let cur_idx = self
            .visual_rows
            .get(self.active_row)
            .map(|r| r.block_index)
            .unwrap_or(0);
        let start = doc
            .headings
            .iter()
            .rev()
            .find(|h| h.block_index <= cur_idx);
        let (start_idx, level) = match start {
            Some(h) => (h.block_index, h.level),
            None => (0, 0),
        };
        let end_idx = doc
            .headings
            .iter()
            .find(|h| h.block_index > start_idx && (level == 0 || h.level <= level))
            .map(|h| h.block_index)
            .unwrap_or(doc.blocks.len());
        let text = doc.blocks[start_idx..end_idx]
            .iter()
            .map(DocBlock::plain_text)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        self.copy_to_clipboard(&text, "Copied section to clipboard");
    }

    pub fn visual_selection_range(&self) -> Option<(usize, usize)> {
        let sel = self.visual_selection?;
        if self.visual_rows.is_empty() {
            return None;
        }
        let max_idx = self.visual_rows.len() - 1;
        let a = sel.anchor.min(max_idx);
        let b = self.active_row.min(max_idx);
        Some((a.min(b), a.max(b)))
    }

    fn yank_visual_selection(&mut self) {
        let Some((start, end)) = self.visual_selection_range() else {
            self.visual_selection = None;
            return;
        };
        let text = extract_rows_plain_text(&self.visual_rows[start..=end]);
        let count = end - start + 1;
        self.visual_selection = None;
        let msg = if count == 1 {
            "Copied 1 line to clipboard".to_string()
        } else {
            format!("Copied {count} lines to clipboard")
        };
        self.copy_to_clipboard(&text, &msg);
    }

    fn copy_to_clipboard(&mut self, text: &str, ok_msg: &str) {
        if let Some(cb) = &mut self.clipboard {
            if cb.set_text(text.to_string()).is_ok() {
                self.status_message = ok_msg.to_string();
                return;
            }
        }
        // Fallback: OSC 52 terminal clipboard escape sequence (works over SSH/headless Wayland).
        use std::io::Write;
        let osc52 = format_osc52(text);
        let mut stdout = std::io::stdout();
        if stdout.write_all(osc52.as_bytes()).is_ok() && stdout.flush().is_ok() {
            self.status_message = format!("{ok_msg} (OSC 52)");
            return;
        }
        self.status_message = "Clipboard unavailable in this environment".to_string();
    }

    pub fn ensure_gif_animation(&mut self, path: &Path) -> Option<&GifAnimation> {
        if !self.kitty.animation
            || !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("gif"))
        {
            return None;
        }
        if !self.gif_cache.contains_key(path) {
            let id = self.next_gif_id;
            self.next_gif_id = self.next_gif_id.wrapping_add(1).max(1);
            let anim = kitty::load_gif_animation(path, id);
            self.gif_cache.insert(path.to_path_buf(), anim);
        }
        self.gif_cache.get(path).and_then(Option::as_ref)
    }

    pub fn ensure_image_protocol(&mut self, path: &Path) -> Option<&mut StatefulProtocol> {
        let picker = self.image_picker.as_mut()?;
        if !self.image_cache.contains_key(path) {
            let dyn_img = if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("svg") || e.eq_ignore_ascii_case("svgz"))
            {
                load_svg_image(path)?
            } else {
                image::ImageReader::open(path).ok()?.decode().ok()?
            };
            let protocol = picker.new_resize_protocol(dyn_img);
            self.image_cache.insert(path.to_path_buf(), protocol);
        }
        self.image_cache.get_mut(path)
    }
}

/// Rasterize an SVG/SVGZ file via `resvg` (transparent background, system fonts, max 1024px wide).
fn load_svg_image(path: &Path) -> Option<image::DynamicImage> {
    let data = fs::read(path).ok()?;
    let mut opt = resvg::usvg::Options::default();
    opt.fontdb_mut().load_system_fonts();
    let tree = resvg::usvg::Tree::from_data(&data, &opt).ok()?;
    let size = tree.size();
    let max_w = 1024.0f32;
    let scale = if size.width() > max_w {
        max_w / size.width()
    } else {
        1.0
    };
    let w = (size.width() * scale).ceil().max(1.0) as u32;
    let h = (size.height() * scale).ceil().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    // Un-premultiply RGBA pixels for `image::RgbaImage`.
    let mut rgba = pixmap.take();
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            px[0] = ((px[0] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[1] = ((px[1] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[2] = ((px[2] as u32 * 255 + a / 2) / a).min(255) as u8;
        }
    }
    let img = image::RgbaImage::from_raw(w, h, rgba)?;
    Some(image::DynamicImage::ImageRgba8(img))
}

/// Resolve active theme, querying OSC 4/10/11 once when `use_terminal_theme` is enabled.
fn resolve_theme(
    config: &Config,
    cached: Option<TerminalPalette>,
) -> (Theme, Option<TerminalPalette>) {
    let fallback = Theme::by_name(&config.theme);
    if !config.use_terminal_theme {
        return (fallback.with_overrides(&config.theme_overrides), cached);
    }
    let palette = cached.or_else(|| theme::query_terminal_palette(Duration::from_millis(150)));
    let base = match palette.as_ref() {
        Some(pal) => Theme::from_terminal_palette(pal, &fallback),
        None => fallback,
    };
    (base.with_overrides(&config.theme_overrides), palette)
}

/// Find the outline heading index at or immediately above `source_line`.
pub fn active_outline_index(
    headings: &[crate::markdown::HeadingEntry],
    source_line: usize,
) -> Option<usize> {
    headings
        .iter()
        .enumerate()
        .rev()
        .find(|(_, h)| h.source_line <= source_line)
        .map(|(idx, _)| idx)
        .or_else(|| (!headings.is_empty()).then_some(0))
}

/// Collect all task list items across Markdown files in `scope_dir` and subdirectories.
pub fn collect_tasks_in_dir(root: &Path, scope_dir: &Path, config: &Config) -> Vec<TaskEntry> {
    let files = search::walk_markdown_files(root, scope_dir, config);
    let mut out = Vec::new();
    for path in files {
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let display = search::relative_display(root, &path);
        let doc = ParsedDocument::parse(path.clone(), raw);
        for block in doc.blocks {
            if let DocBlock::ListItem {
                task: Some(state),
                runs,
                source_line,
                ..
            } = block
            {
                let text = runs
                    .iter()
                    .map(|r| r.text.as_str())
                    .collect::<String>()
                    .trim()
                    .to_string();
                out.push(TaskEntry {
                    path: path.clone(),
                    display: display.clone(),
                    line: source_line,
                    state,
                    text,
                });
            }
        }
    }
    out
}

/// Replace a Markdown task checkbox marker (`[ ]`, `[x]`, `[?]`, `[/]`) on a 1-indexed line.
pub fn replace_task_marker_on_line(raw: &str, source_line: usize, new_state: char) -> Option<String> {
    let mut lines: Vec<String> = raw.split('\n').map(ToOwned::to_owned).collect();
    let line = lines.get_mut(source_line.checked_sub(1)?)?;
    for pat in ["[ ]", "[x]", "[X]", "[?]", "[/]"] {
        if let Some(pos) = line.find(pat) {
            line.replace_range(pos..pos + 3, &format!("[{new_state}]"));
            return Some(lines.join("\n"));
        }
    }
    None
}

/// Decode `%XX` sequences (e.g. `%20` → space) in local Markdown link paths/anchors.
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn is_external_open_ext(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "pdf"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "svg"
            | "bmp"
            | "ico"
            | "mp3"
            | "mp4"
            | "mkv"
            | "webm"
            | "wav"
            | "ogg"
            | "zip"
            | "tar"
            | "gz"
            | "xz"
            | "7z"
            | "doc"
            | "docx"
            | "xls"
            | "xlsx"
            | "ppt"
            | "pptx"
            | "odt"
            | "ods"
            | "odp"
            | "epub"
    )
}

/// Convert a Markdown heading or fragment into a lowercase hyphenated anchor slug.
pub fn heading_slug(raw: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in raw.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            last_dash = false;
        } else if (ch.is_whitespace() || ch == '-' || ch == '_') && !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    slug
}

/// Assign 1-char home-row labels when `count <= 26`, otherwise 2-char home-row combinations.
pub fn generate_hint_labels(count: usize) -> Vec<String> {
    const KEYS: &[char] = &[
        'a', 's', 'd', 'f', 'j', 'k', 'l', 'g', 'h', 'q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o',
        'p', 'z', 'x', 'c', 'v', 'b', 'n', 'm',
    ];
    if count <= KEYS.len() {
        return KEYS.iter().take(count).map(|c| c.to_string()).collect();
    }
    let mut out = Vec::with_capacity(count);
    'outer: for a in KEYS {
        for b in KEYS {
            out.push(format!("{a}{b}"));
            if out.len() >= count {
                break 'outer;
            }
        }
    }
    out
}

/// Extract plain visible text from a slice of rendered `VisualRow`s.
fn extract_rows_plain_text(rows: &[VisualRow]) -> String {
    use crate::markdown::VisualRowKind;
    rows.iter()
        .filter(|r| !matches!(r.kind, VisualRowKind::HeadingPad))
        .map(|row| match &row.kind {
            VisualRowKind::Heading { text, .. } => text.clone(),
            _ => row
                .line
                .spans
                .iter()
                .map(|s| s.content.as_ref())
                .collect::<String>()
                .trim_end()
                .to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Format an OSC 52 escape sequence for copying `text` to the system clipboard.
fn format_osc52(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", base64_encode(text.as_bytes()))
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn open_external(target: impl AsRef<std::ffi::OsStr>) -> std::io::Result<std::process::Child> {
    let cmd = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::process::Command::new(cmd)
        .arg(target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::HeadingEntry;

    #[test]
    fn active_outline_index_tracks_current_section() {
        let headings = vec![
            HeadingEntry {
                block_index: 0,
                level: 1,
                text: "Intro".into(),
                source_line: 1,
            },
            HeadingEntry {
                block_index: 4,
                level: 2,
                text: "Setup".into(),
                source_line: 10,
            },
            HeadingEntry {
                block_index: 9,
                level: 2,
                text: "Usage".into(),
                source_line: 25,
            },
        ];

        assert_eq!(active_outline_index(&headings, 1), Some(0));
        assert_eq!(active_outline_index(&headings, 9), Some(0));
        assert_eq!(active_outline_index(&headings, 10), Some(1));
        assert_eq!(active_outline_index(&headings, 24), Some(1));
        assert_eq!(active_outline_index(&headings, 40), Some(2));
        assert_eq!(active_outline_index(&[], 5), None);
    }

    #[test]
    fn heading_slug_normalizes_titles() {
        assert_eq!(heading_slug("Hello World!"), "hello-world");
        assert_eq!(heading_slug("  Quick_Start -- Guide "), "quick-start-guide");
        assert_eq!(heading_slug("Section 2: Setup"), "section-2-setup");
    }

    #[test]
    fn generate_hint_labels_uses_one_or_two_keys() {
        let small = generate_hint_labels(5);
        assert_eq!(small.len(), 5);
        assert!(small.iter().all(|l| l.len() == 1));
        assert_eq!(small[0], "a");

        let large = generate_hint_labels(30);
        assert_eq!(large.len(), 30);
        assert!(large.iter().all(|l| l.len() == 2));
        assert_eq!(large[0], "aa");
    }

    #[test]
    fn percent_decode_handles_spaces_and_literals() {
        assert_eq!(percent_decode("My%20Doc.md"), "My Doc.md");
        assert_eq!(percent_decode("plain-file.md"), "plain-file.md");
        assert_eq!(percent_decode("100%done"), "100%done");
    }

    #[test]
    fn external_open_ext_classifies_binary_vs_text() {
        assert!(is_external_open_ext(Path::new("guide.pdf")));
        assert!(is_external_open_ext(Path::new("diagram.PNG")));
        assert!(!is_external_open_ext(Path::new("Cargo.toml")));
        assert!(!is_external_open_ext(Path::new("src/main.rs")));
    }

    #[test]
    fn replace_task_marker_updates_requested_line() {
        let raw = "# Tasks\n- [ ] first\n- [x] second\n";
        assert_eq!(
            replace_task_marker_on_line(raw, 2, '?'),
            Some("# Tasks\n- [?] first\n- [x] second\n".to_string())
        );
        assert_eq!(
            replace_task_marker_on_line(raw, 3, '/'),
            Some("# Tasks\n- [ ] first\n- [/] second\n".to_string())
        );
    }

    #[test]
    fn task_filter_matches_expected_states() {
        assert!(TaskFilter::All.matches(' '));
        assert!(TaskFilter::All.matches('x'));
        assert!(TaskFilter::Open.matches('?'));
        assert!(TaskFilter::Open.matches('/'));
        assert!(!TaskFilter::Open.matches('x'));
        assert!(TaskFilter::Done.matches('x'));
        assert!(!TaskFilter::Done.matches(' '));
    }

    #[test]
    fn wikilink_dot_dot_relative_path_appends_md() {
        let page = "../notes/search-and-folding";
        assert!(Path::new(page).extension().is_none());
        assert!(Path::new("../notes/file.md").extension().is_some());
    }

    #[test]
    fn visual_selection_range_normalizes_direction() {
        let cfg = Config::default();
        let mut app = App::new_from_text("test.md", "line1\n\nline2\n\nline3\n".to_string(), cfg);
        assert!(app.visual_rows.len() >= 3);
        app.visual_selection = Some(VisualSelection {
            anchor: 2,
            linewise: true,
        });
        app.active_row = 0;
        assert_eq!(app.visual_selection_range(), Some((0, 2)));
        app.active_row = 2;
        app.visual_selection = Some(VisualSelection {
            anchor: 0,
            linewise: false,
        });
        assert_eq!(app.visual_selection_range(), Some((0, 2)));
    }

    #[test]
    fn osc52_encodes_utf8_clipboard_payload() {
        assert_eq!(format_osc52("hi"), "\x1b]52;c;aGk=\x07");
        assert_eq!(format_osc52("mdtui"), "\x1b]52;c;bWR0dWk=\x07");
        assert_eq!(format_osc52(""), "\x1b]52;c;\x07");
    }
}
