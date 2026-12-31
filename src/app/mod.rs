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

mod input;
mod media;
mod navigation;
#[cfg(test)]
mod tests;

pub use navigation::{
    active_outline_index, generate_hint_labels, heading_slug, percent_decode,
    replace_task_marker_on_line,
};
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
            .or_else(|| app.tree.iter().find(|e| !e.is_dir).map(|e| e.path.clone()));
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

    pub(super) fn ensure_search_engine(&mut self) -> &mut FffSearchEngine {
        let root = self.root.clone();
        self.search_engine
            .get_or_insert_with(|| FffSearchEngine::new(root))
    }

    /// Periodic poll for async Harper results, debounced live grep, and live file watcher events.
    /// Returns `true` when UI state changed and a redraw is needed.
    pub fn tick(&mut self) -> bool {
        let mut dirty = false;

        if let Some(rx) = &self.harper_rx
            && let Ok(result) = rx.try_recv()
        {
            self.harper_loading = false;
            let matches_active = self.doc.as_ref().is_some_and(|d| d.path == result.file);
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

        // Fire debounced live_grep (~70ms after last keystroke)
        if let Some((_, _, scheduled)) = &self.pending_grep
            && scheduled.elapsed() >= Duration::from_millis(70)
            && let Some((query, scope, _)) = self.pending_grep.take()
        {
            let scope_dir = match scope {
                SearchScope::RootFolder => None,
                SearchScope::CurrentFolder => Some(self.current_dir.clone()),
            };
            let config = self.config.clone();
            let new_hits =
                self.ensure_search_engine()
                    .live_grep(&query, &config, scope_dir.as_deref());
            if let Overlay::Search { hits, selected, .. } = &mut self.overlay {
                *hits = new_hits;
                *selected = 0;
            }
            self.update_search_preview();
            dirty = true;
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

    pub fn reload_config(&mut self) {
        let new_config = Config::load();
        let (theme, palette) = resolve_theme(&new_config, self.terminal_palette.clone());
        self.theme = theme;
        self.terminal_palette = palette;
        self.kitty =
            KittyCapabilities::detect(new_config.kitty.text_sizing, new_config.kitty.images);
        self.config = new_config;
        self.code_cache.clear();
        self.rebuild_tree();
        self.rebuild_visual_rows();
        self.needs_terminal_clear = true;
        self.status_message = "Config reloaded".to_string();
    }

    pub fn open_file(&mut self, path: &Path, target_line: Option<usize>, push_history: bool) {
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if self.config.remember_file_position
            && let Some(doc) = &self.doc
        {
            let prev_key = fs::canonicalize(&doc.path).unwrap_or_else(|_| doc.path.clone());
            self.file_positions
                .insert(prev_key, (self.scroll, self.active_row));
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
        } else if self.config.remember_file_position
            && let Some(&(s, a)) = self.file_positions.get(&canonical)
        {
            let max_idx = self.visual_rows.len().saturating_sub(1);
            self.scroll = s.min(max_idx);
            self.active_row = a.min(max_idx);
            self.sync_outline_to_scroll();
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
            self.active_row = self
                .active_row
                .min(self.visual_rows.len().saturating_sub(1));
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
        let folded = self.fold_state.get(&doc.path).cloned().unwrap_or_default();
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
    pub(super) fn collect_tree_dir(
        &self,
        dir: &Path,
        depth: usize,
        out: &mut Vec<TreeEntry>,
    ) -> bool {
        let Ok(rd) = fs::read_dir(dir) else {
            return false;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| {
            let is_file = e.file_type().map(|t| t.is_file()).unwrap_or(true);
            (
                is_file,
                e.file_name().to_string_lossy().to_ascii_lowercase(),
            )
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

    pub(super) fn dir_has_markdown(&self, dir: &Path) -> bool {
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

    pub(super) fn find_default_readme(&self) -> Option<PathBuf> {
        for name in ["README.md", "readme.md", "README.markdown"] {
            let candidate = self.root.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }

    pub(super) fn open_search(&mut self, mode: SearchMode) {
        let scope = SearchScope::CurrentFolder;
        let scope_dir = self.current_dir.clone();
        let config = self.config.clone();
        let hits = match mode {
            SearchMode::Files => {
                self.ensure_search_engine()
                    .find_files("", &config, Some(&scope_dir))
            }
            SearchMode::Recent => self
                .ensure_search_engine()
                .recent_files(&config, Some(&scope_dir)),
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
        if let Some((cached_path, cached_line, _)) = &self.search_preview_cache
            && *cached_path == path
            && *cached_line == line
        {
            return;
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

    pub(super) fn open_tasks_view(&mut self) {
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

    pub(super) fn open_theme_picker(&mut self) {
        let themes: Vec<&'static str> = Theme::all_names().to_vec();
        let selected = themes
            .iter()
            .position(|&t| t == self.theme.name)
            .unwrap_or(0);
        self.overlay = Overlay::ThemePicker { themes, selected };
    }

    pub(super) fn toggle_harper(&mut self) {
        if !harper::is_available() {
            self.status_message = "Harper feature is disabled in this build".to_string();
            return;
        }
        self.harper_enabled = true;
        self.run_harper_async();
        self.overlay = Overlay::Harper { selected: 0 };
    }

    pub(super) fn run_harper_async(&mut self) {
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
