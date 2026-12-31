use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use anyhow::Result;

/// A single grammar or spelling issue reported by Harper.
#[derive(Debug, Clone)]
pub struct LintDiagnostic {
    /// 1-indexed line number in the Markdown file.
    pub line: usize,
    /// 1-indexed column number in the Markdown file.
    pub col: usize,
    /// Byte span start in the original UTF-8 file text.
    pub byte_start: usize,
    /// Byte span end in the original UTF-8 file text.
    pub byte_end: usize,
    pub original_text: String,
    pub message: String,
    pub kind: String,
    /// True for Spelling/Typo errors (rendered in red), false for grammar/style suggestions (amber).
    pub is_error: bool,
    pub suggestions: Vec<String>,
}

/// Result delivered asynchronously by the Harper background worker.
#[derive(Debug, Clone)]
pub struct LintResult {
    pub file: PathBuf,
    pub diagnostics: Vec<LintDiagnostic>,
}

/// Whether this binary was compiled with the `harper` feature enabled.
pub fn is_available() -> bool {
    cfg!(feature = "harper")
}

/// Spawn an asynchronous Harper lint job for `file` with contents `text`.
pub fn lint_async(
    file: PathBuf,
    text: String,
    dialect_name: String,
    dict_path: PathBuf,
) -> Receiver<LintResult> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let diagnostics = run_lint(&text, &dialect_name, &dict_path);
        let _ = tx.send(LintResult { file, diagnostics });
    });
    rx
}

/// Apply a quick-fix replacement directly to the Markdown file on disk.
pub fn apply_quick_fix(file: &Path, diag: &LintDiagnostic, replacement: &str) -> Result<String> {
    let raw = fs::read_to_string(file)?;
    if diag.byte_end > raw.len() || diag.byte_start > diag.byte_end {
        return Ok(raw);
    }
    let mut updated = String::with_capacity(raw.len() + replacement.len());
    updated.push_str(&raw[..diag.byte_start]);
    updated.push_str(replacement);
    updated.push_str(&raw[diag.byte_end..]);
    fs::write(file, &updated)?;
    Ok(updated)
}

/// Append a word to the persistent user dictionary file so Harper ignores it in future checks.
pub fn add_to_user_dictionary(dict_path: &Path, word: &str) -> Result<()> {
    let word = word.trim();
    if word.is_empty() {
        return Ok(());
    }
    if let Some(parent) = dict_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut existing = fs::read_to_string(dict_path).unwrap_or_default();
    if existing.lines().any(|l| l.trim() == word) {
        return Ok(());
    }
    if !existing.is_empty() && !existing.ends_with('\n') {
        existing.push('\n');
    }
    existing.push_str(word);
    existing.push('\n');
    fs::write(dict_path, existing)?;
    Ok(())
}

#[cfg(feature = "harper")]
fn run_lint(text: &str, dialect_name: &str, dict_path: &Path) -> Vec<LintDiagnostic> {
    use harper_core::linting::{LintGroup, Linter};
    use harper_core::parsers::Markdown;
    use harper_core::spell::{FstDictionary, MutableDictionary};
    use harper_core::{Dialect, Document};
    use std::sync::Arc;

    let dialect = match dialect_name.to_ascii_lowercase().as_str() {
        "british" => Dialect::British,
        "canadian" => Dialect::Canadian,
        "australian" => Dialect::Australian,
        _ => Dialect::American,
    };

    let base_dict = FstDictionary::curated();
    let user_words = load_user_words(dict_path);
    let mut merged = harper_core::spell::MergedDictionary::new();
    merged.add_dictionary(base_dict);
    if !user_words.is_empty() {
        let mut custom = MutableDictionary::new();
        for w in user_words {
            custom.append_word_str(&w, Default::default());
        }
        merged.add_dictionary(Arc::new(custom));
    }
    let dict = Arc::new(merged);

    let parser = Markdown::default();
    let document = Document::new(text, &parser, dict.as_ref());
    let mut linter = LintGroup::new_curated(dict, dialect);
    let lints = linter.lint(&document);

    // Precompute byte offsets for each char index so we can map spans accurately.
    let char_to_byte: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(text.len()))
        .collect();

    lints
        .into_iter()
        .map(|lint| {
            let start_ch = lint.span.start.min(char_to_byte.len().saturating_sub(1));
            let end_ch = lint.span.end.min(char_to_byte.len().saturating_sub(1));
            let byte_start = char_to_byte[start_ch];
            let byte_end = char_to_byte[end_ch].max(byte_start);
            let (line, col) = byte_to_line_col(text, byte_start);
            let original_text = text.get(byte_start..byte_end).unwrap_or("").to_string();
            let suggestions = lint.suggestions.iter().map(|s| s.to_string()).collect();

            let is_error = matches!(
                lint.lint_kind,
                harper_core::linting::LintKind::Spelling | harper_core::linting::LintKind::Typo
            );
            LintDiagnostic {
                line,
                col,
                byte_start,
                byte_end,
                original_text,
                message: lint.message,
                kind: format!("{:?}", lint.lint_kind),
                is_error,
                suggestions,
            }
        })
        .collect()
}

#[cfg(not(feature = "harper"))]
fn run_lint(_text: &str, _dialect_name: &str, _dict_path: &Path) -> Vec<LintDiagnostic> {
    Vec::new()
}

#[cfg(feature = "harper")]
fn load_user_words(dict_path: &Path) -> Vec<String> {
    fs::read_to_string(dict_path)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(ToOwned::to_owned)
        .collect()
}

#[cfg(feature = "harper")]
fn byte_to_line_col(text: &str, byte_idx: usize) -> (usize, usize) {
    let prefix = &text[..byte_idx.min(text.len())];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
    let col = prefix
        .rsplit('\n')
        .next()
        .map(|s| s.chars().count() + 1)
        .unwrap_or(1);
    (line, col)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    fn temp_dir(prefix: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("{prefix}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn is_available_matches_feature_flag() {
        assert_eq!(is_available(), cfg!(feature = "harper"));
    }

    #[test]
    fn apply_quick_fix_replaces_valid_span_and_ignores_oob() {
        let dir = temp_dir("mdtui-harper-fix");
        let file = dir.join("note.md");
        fs::write(&file, "Hello wrold!").expect("write note");

        let diag = LintDiagnostic {
            line: 1,
            col: 7,
            byte_start: 6,
            byte_end: 11,
            original_text: "wrold".to_string(),
            message: "typo".to_string(),
            kind: "Spelling".to_string(),
            is_error: true,
            suggestions: vec!["world".to_string()],
        };
        let updated = apply_quick_fix(&file, &diag, "world").expect("apply fix");
        assert_eq!(updated, "Hello world!");
        assert_eq!(
            fs::read_to_string(&file).expect("read note"),
            "Hello world!"
        );

        let oob = LintDiagnostic {
            byte_start: 5,
            byte_end: 999,
            ..diag
        };
        let unchanged = apply_quick_fix(&file, &oob, "nope").expect("oob noop");
        assert_eq!(unchanged, "Hello world!");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn add_to_user_dictionary_creates_dedups_and_skips_blanks() {
        let dir = temp_dir("mdtui-harper-dict");
        let dict = dir.join("nested").join("dictionary.txt");

        add_to_user_dictionary(&dict, "   ").expect("ignore blanks");
        assert!(!dict.exists());

        add_to_user_dictionary(&dict, "mdtui").expect("add first");
        add_to_user_dictionary(&dict, "mdtui").expect("dedup");
        add_to_user_dictionary(&dict, " ratatui ").expect("trim & add second");

        let content = fs::read_to_string(&dict).expect("read dict");
        assert_eq!(content, "mdtui\nratatui\n");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lint_async_matches_feature_state() {
        let dir = temp_dir("mdtui-harper-lint");
        let dict = dir.join("dictionary.txt");
        let rx = lint_async(
            dir.join("test.md"),
            "This is a mispelled word in a sentence.".to_string(),
            "American".to_string(),
            dict,
        );
        let result = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("harper lint result");
        if cfg!(feature = "harper") {
            assert!(!result.diagnostics.is_empty());
        } else {
            assert!(result.diagnostics.is_empty());
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
