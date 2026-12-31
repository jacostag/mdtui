use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use fff_search::file_picker::FilePicker;
use fff_search::frecency::FrecencyTracker;
use fff_search::query_tracker::QueryTracker;
use fff_search::{
    FFFMode, FilePickerOptions, FuzzySearchOptions, PaginationArgs, QueryParser, SharedFilePicker,
    SharedFrecency, SharedQueryTracker,
};
use ignore::WalkBuilder;

use crate::config::Config;

/// Scope for fuzzy file finding and live content grep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchScope {
    RootFolder,
    CurrentFolder,
}

impl SearchScope {
    pub fn toggle(self) -> Self {
        match self {
            Self::RootFolder => Self::CurrentFolder,
            Self::CurrentFolder => Self::RootFolder,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::RootFolder => "ROOT",
            Self::CurrentFolder => "DIR",
        }
    }
}

/// A search hit returned by file finder, recent files, or live grep.
#[derive(Debug, Clone)]
pub struct SearchHit {
    pub path: PathBuf,
    pub display: String,
    pub line: Option<usize>,
    pub snippet: Option<String>,
}

/// Wrapper around `dmtrKovalenko/fff` (`fff-search`) tailored for Markdown files only,
/// with an in-memory content cache for fast debounced `live_grep`.
pub struct FffSearchEngine {
    root: PathBuf,
    picker: SharedFilePicker,
    frecency: SharedFrecency,
    query_tracker: SharedQueryTracker,
    recent_history: Vec<PathBuf>,
    content_cache: RefCell<HashMap<PathBuf, String>>,
}

impl FffSearchEngine {
    pub fn new(root: PathBuf) -> Self {
        let picker = SharedFilePicker::default();
        let frecency = SharedFrecency::default();
        let query_tracker = SharedQueryTracker::default();

        let state_dir = Config::state_dir();
        let _ = fs::create_dir_all(&state_dir);

        if let Ok(ft) = FrecencyTracker::open(state_dir.join("frecency")) {
            let _ = frecency.init(ft);
        }
        if let Ok(qt) = QueryTracker::open(state_dir.join("queries")) {
            let _ = query_tracker.init(qt);
        }

        let _ = FilePicker::new_with_shared_state(
            picker.clone(),
            frecency.clone(),
            FilePickerOptions {
                base_path: root.to_string_lossy().to_string(),
                mode: FFFMode::Ai,
                ..Default::default()
            },
        );
        // Kick off a brief wait so immediate searches have results without blocking startup.
        picker.wait_for_scan(Duration::from_millis(250));

        Self {
            root,
            picker,
            frecency,
            query_tracker,
            recent_history: Vec::new(),
            content_cache: RefCell::new(HashMap::new()),
        }
    }

    pub fn invalidate_path(&self, path: &Path) {
        self.content_cache.borrow_mut().remove(path);
    }

    pub fn invalidate_cache(&self) {
        self.content_cache.borrow_mut().clear();
    }

    pub fn record_access(&mut self, path: &Path) {
        self.recent_history.retain(|p| p != path);
        self.recent_history.insert(0, path.to_path_buf());
        self.recent_history.truncate(100);

        if let Ok(mut guard) = self.frecency.write()
            && let Some(ft) = guard.as_mut()
        {
            let _ = ft.track_access(path);
        }
    }

    pub fn rescan(&self) {
        self.invalidate_cache();
        let _ = self.picker.trigger_full_rescan_async(&self.frecency);
    }

    pub fn recent_files(&self, config: &Config, scope_dir: Option<&Path>) -> Vec<SearchHit> {
        self.recent_history
            .iter()
            .filter(|p| config.is_markdown_path(p) && p.is_file())
            .filter(|p| scope_dir.map(|d| p.starts_with(d)).unwrap_or(true))
            .map(|p| SearchHit {
                path: p.clone(),
                display: relative_display(&self.root, p),
                line: None,
                snippet: None,
            })
            .collect()
    }

    /// Fuzzy search Markdown files using `fff-search` with scope filtering.
    pub fn find_files(
        &self,
        query: &str,
        config: &Config,
        scope_dir: Option<&Path>,
    ) -> Vec<SearchHit> {
        if let Ok(picker_guard) = self.picker.read()
            && let Some(picker) = picker_guard.as_ref()
        {
            let qt_guard = self.query_tracker.read().ok();
            let qt_ref = qt_guard.as_ref().and_then(|g| g.as_ref());
            let parser = QueryParser::default();
            let parsed = parser.parse(query);
            let results = picker.fuzzy_search(
                &parsed,
                qt_ref,
                FuzzySearchOptions {
                    max_threads: 0,
                    current_file: None,
                    pagination: PaginationArgs {
                        offset: 0,
                        limit: 200,
                    },
                    ..Default::default()
                },
            );

            let hits: Vec<SearchHit> = results
                .items
                .into_iter()
                .filter_map(|item| {
                    let rel = item.relative_path(picker).to_string();
                    let full = self.root.join(&rel);
                    if !config.is_markdown_path(&full) {
                        return None;
                    }
                    if !config.show_dotfiles && has_hidden_component(&full, &self.root) {
                        return None;
                    }
                    if let Some(dir) = scope_dir
                        && !full.starts_with(dir)
                    {
                        return None;
                    }
                    Some(SearchHit {
                        path: full,
                        display: rel,
                        line: None,
                        snippet: None,
                    })
                })
                .collect();

            if !hits.is_empty() || !query.is_empty() {
                return hits;
            }
        }

        // Graceful fallback walk while initial scan is warming up.
        walk_markdown_files(scope_dir.unwrap_or(&self.root), &self.root, config)
            .into_iter()
            .filter(|p| {
                let rel = relative_display(&self.root, p);
                fuzzy_subsequence_match(query, &rel)
            })
            .take(150)
            .map(|p| SearchHit {
                display: relative_display(&self.root, &p),
                path: p,
                line: None,
                snippet: None,
            })
            .collect()
    }

    /// Live content search across Markdown files in the active scope using an in-memory cache.
    pub fn live_grep(
        &self,
        query: &str,
        config: &Config,
        scope_dir: Option<&Path>,
    ) -> Vec<SearchHit> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let search_root = scope_dir.unwrap_or(&self.root);
        let paths = walk_markdown_files(search_root, &self.root, config);
        let mut cache = self.content_cache.borrow_mut();
        let mut hits = Vec::new();

        for path in paths {
            if !cache.contains_key(&path) {
                if let Ok(content) = fs::read_to_string(&path) {
                    cache.insert(path.clone(), content);
                } else {
                    continue;
                }
            }
            let Some(content) = cache.get(&path) else {
                continue;
            };
            let rel = relative_display(&self.root, &path);
            for (idx, line) in content.lines().enumerate() {
                if line.to_ascii_lowercase().contains(&q) {
                    hits.push(SearchHit {
                        path: path.clone(),
                        display: format!("{rel}:{}", idx + 1),
                        line: Some(idx + 1),
                        snippet: Some(line.trim().chars().take(120).collect()),
                    });
                    if hits.len() >= 200 {
                        return hits;
                    }
                }
            }
        }
        hits
    }
}

pub fn walk_markdown_files(dir: &Path, root: &Path, config: &Config) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut builder = WalkBuilder::new(dir);
    builder.hidden(!config.show_dotfiles);
    builder.git_ignore(true);
    builder.git_global(true);
    builder.git_exclude(true);
    for entry in builder.build().flatten() {
        if entry.file_type().is_some_and(|ft| ft.is_file()) {
            let path = entry.path();
            if config.is_markdown_path(path)
                && (config.show_dotfiles || !has_hidden_component(path, root))
            {
                files.push(path.to_path_buf());
            }
        }
    }
    files.sort();
    files
}

pub fn relative_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .to_string()
}

fn has_hidden_component(path: &Path, root: &Path) -> bool {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .any(|c| {
            c.as_os_str()
                .to_str()
                .is_some_and(|s| s.starts_with('.') && s != "." && s != "..")
        })
}

fn fuzzy_subsequence_match(query: &str, haystack: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let mut h_chars = haystack
        .to_ascii_lowercase()
        .chars()
        .collect::<Vec<_>>()
        .into_iter();
    for qc in query.to_ascii_lowercase().chars() {
        if !h_chars.any(|hc| hc == qc) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_dir(prefix: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("{prefix}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn search_scope_toggles_and_labels() {
        assert_eq!(SearchScope::RootFolder.label(), "ROOT");
        assert_eq!(SearchScope::CurrentFolder.label(), "DIR");
        assert_eq!(SearchScope::RootFolder.toggle(), SearchScope::CurrentFolder);
        assert_eq!(SearchScope::CurrentFolder.toggle(), SearchScope::RootFolder);
    }

    #[test]
    fn walk_markdown_files_filters_extensions_and_dotfiles() {
        let root = temp_dir("mdtui-search-walk");
        fs::create_dir_all(root.join("sub")).expect("mkdir sub");
        fs::create_dir_all(root.join(".hidden")).expect("mkdir .hidden");
        fs::write(root.join("a.md"), "# A").expect("write a.md");
        fs::write(root.join("sub/b.markdown"), "# B").expect("write b.markdown");
        fs::write(root.join("ignore.txt"), "txt").expect("write ignore.txt");
        fs::write(root.join(".secret.md"), "# Secret").expect("write .secret.md");
        fs::write(root.join(".hidden/c.md"), "# C").expect("write c.md");

        let mut cfg = Config {
            show_dotfiles: false,
            ..Config::default()
        };
        let visible = walk_markdown_files(&root, &root, &cfg);
        assert_eq!(
            visible,
            vec![root.join("a.md"), root.join("sub/b.markdown")]
        );

        cfg.show_dotfiles = true;
        let with_hidden = walk_markdown_files(&root, &root, &cfg);
        assert!(with_hidden.contains(&root.join(".secret.md")));
        assert!(with_hidden.contains(&root.join(".hidden/c.md")));
        assert!(!with_hidden.contains(&root.join("ignore.txt")));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn live_grep_and_recent_files_work_with_scope_and_invalidation() {
        let root = temp_dir("mdtui-search-grep");
        let sub = root.join("sub");
        fs::create_dir_all(&sub).expect("mkdir sub");
        let a = root.join("alpha.md");
        let b = sub.join("beta.md");
        fs::write(&a, "Hello needle here\n").expect("write alpha");
        fs::write(&b, "Second NEEDLE line\n").expect("write beta");

        let cfg = Config::default();
        let mut engine = FffSearchEngine::new(root.clone());

        assert!(engine.live_grep("   ", &cfg, None).is_empty());

        let all_hits = engine.live_grep("needle", &cfg, None);
        assert_eq!(all_hits.len(), 2);

        let scoped_hits = engine.live_grep("needle", &cfg, Some(&sub));
        assert_eq!(scoped_hits.len(), 1);
        assert_eq!(scoped_hits[0].path, b);

        fs::write(&a, "Updated content with beacon\n").expect("update alpha");
        engine.invalidate_path(&a);
        let after = engine.live_grep("beacon", &cfg, None);
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].path, a);

        engine.record_access(&a);
        engine.record_access(&b);
        engine.record_access(&a);
        let recent = engine.recent_files(&cfg, None);
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].path, a);
        assert_eq!(recent[1].path, b);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn fuzzy_subsequence_match_checks_order() {
        assert!(fuzzy_subsequence_match("", "anything.md"));
        assert!(fuzzy_subsequence_match("rm", "README.md"));
        assert!(fuzzy_subsequence_match("snb", "src/notes/beta.md"));
        assert!(!fuzzy_subsequence_match("mr", "notes.md"));
    }
}
