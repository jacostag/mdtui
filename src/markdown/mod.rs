use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use syntect::easy::HighlightLines;
use syntect::highlighting::ThemeSet;
use syntect::parsing::SyntaxSet;

use crate::config::HeadingScale;
use crate::harper::LintDiagnostic;
use crate::theme::Theme;

mod parser;
mod render;
#[cfg(test)]
mod tests;

pub use render::expand_inline_links;
static SYNTAX_SET: OnceLock<SyntaxSet> = OnceLock::new();
static THEME_SET: OnceLock<ThemeSet> = OnceLock::new();

pub(super) fn syntax_set() -> &'static SyntaxSet {
    SYNTAX_SET.get_or_init(SyntaxSet::load_defaults_newlines)
}

pub(super) fn theme_set() -> &'static ThemeSet {
    THEME_SET.get_or_init(ThemeSet::load_defaults)
}

/// Kind of GitHub-style alert/callout block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalloutKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

impl CalloutKind {
    pub fn from_marker(line: &str) -> Option<Self> {
        let trimmed = line.trim();
        match trimmed {
            "[!NOTE]" => Some(Self::Note),
            "[!TIP]" => Some(Self::Tip),
            "[!IMPORTANT]" => Some(Self::Important),
            "[!WARNING]" => Some(Self::Warning),
            "[!CAUTION]" => Some(Self::Caution),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Note => "NOTE",
            Self::Tip => "TIP",
            Self::Important => "IMPORTANT",
            Self::Warning => "WARNING",
            Self::Caution => "CAUTION",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Note => "ℹ",
            Self::Tip => "✦",
            Self::Important => "!",
            Self::Warning => "⚠",
            Self::Caution => "✖",
        }
    }

    pub fn color(self, theme: &Theme) -> Color {
        match self {
            Self::Note => theme.note,
            Self::Tip => theme.tip,
            Self::Important => theme.important,
            Self::Warning => theme.warning,
            Self::Caution => theme.caution,
        }
    }
}

/// An inline text run preserving styling and optional hyperlink destination.
#[derive(Debug, Clone)]
pub struct StyledRun {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strikethrough: bool,
    pub code: bool,
    pub link: Option<String>,
}

/// A parsed heading entry used for folding and the document outline panel.
#[derive(Debug, Clone)]
pub struct HeadingEntry {
    pub block_index: usize,
    pub level: u8,
    pub text: String,
    /// 1-indexed source line number.
    pub source_line: usize,
}

/// Structured Markdown block element with source line tracking.
#[derive(Debug, Clone)]
pub enum DocBlock {
    Frontmatter {
        source_line: usize,
        lines: Vec<String>,
    },
    Heading {
        level: u8,
        text: String,
        runs: Vec<StyledRun>,
        source_line: usize,
    },
    Paragraph {
        runs: Vec<StyledRun>,
        source_line: usize,
    },
    ListItem {
        depth: usize,
        ordered_index: Option<u64>,
        /// Task checkbox state: `' '` undone, `'x'` done, `'?'` pending, `'/'` partial.
        task: Option<char>,
        runs: Vec<StyledRun>,
        source_line: usize,
    },
    CodeBlock {
        lang: Option<String>,
        code: String,
        source_line: usize,
    },
    Blockquote {
        callout: Option<CalloutKind>,
        lines: Vec<Vec<StyledRun>>,
        source_line: usize,
    },
    Table {
        alignments: Vec<Alignment>,
        header: Vec<String>,
        rows: Vec<Vec<String>>,
        header_runs: Vec<Vec<StyledRun>>,
        rows_runs: Vec<Vec<Vec<StyledRun>>>,
        source_line: usize,
    },
    Image {
        alt: String,
        url: String,
        local_path: Option<PathBuf>,
        source_line: usize,
    },
    Rule {
        source_line: usize,
    },
    Blank,
}

impl DocBlock {
    pub fn source_line(&self) -> Option<usize> {
        match self {
            Self::Frontmatter { source_line, .. }
            | Self::Heading { source_line, .. }
            | Self::Paragraph { source_line, .. }
            | Self::ListItem { source_line, .. }
            | Self::CodeBlock { source_line, .. }
            | Self::Blockquote { source_line, .. }
            | Self::Table { source_line, .. }
            | Self::Image { source_line, .. }
            | Self::Rule { source_line } => Some(*source_line),
            Self::Blank => None,
        }
    }

    pub fn heading_level(&self) -> Option<u8> {
        match self {
            Self::Heading { level, .. } => Some(*level),
            _ => None,
        }
    }

    pub fn plain_text(&self) -> String {
        match self {
            Self::Frontmatter { lines, .. } => lines.join("\n"),
            Self::Heading { text, .. } => text.clone(),
            Self::Paragraph { runs, .. } | Self::ListItem { runs, .. } => {
                runs.iter().map(|r| r.text.as_str()).collect::<String>()
            }
            Self::CodeBlock { code, .. } => code.clone(),
            Self::Blockquote { lines, .. } => lines
                .iter()
                .map(|l| l.iter().map(|r| r.text.as_str()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n"),
            Self::Table { header, rows, .. } => {
                let mut out = header.join(" | ");
                for row in rows {
                    out.push('\n');
                    out.push_str(&row.join(" | "));
                }
                out
            }
            Self::Image { alt, url, .. } => format!("{alt} ({url})"),
            Self::Rule { .. } => "---".to_string(),
            Self::Blank => String::new(),
        }
    }
}

/// Complete parsed Markdown document with metadata and reading stats.
#[derive(Debug, Clone)]
pub struct ParsedDocument {
    pub path: PathBuf,
    pub raw_text: String,
    pub blocks: Vec<DocBlock>,
    pub headings: Vec<HeadingEntry>,
    pub word_count: usize,
    pub read_time_minutes: usize,
}

/// A single rendered visual row mapped back to source line, heading, link, or image.
#[derive(Debug, Clone)]
pub enum VisualRowKind {
    Normal,
    /// Top row of a heading; if `text_sizing` is active and `scale.scale > 1`,
    /// this row triggers an OSC 66 overlay and is followed by `scale - 1` `HeadingPad` rows.
    Heading {
        level: u8,
        text: String,
        scale: HeadingScale,
    },
    HeadingPad,
    ImagePlaceholder {
        path: Option<PathBuf>,
        height_rows: usize,
        /// Row offset inside the image placeholder block (0 = top row).
        row_offset: usize,
    },
}

/// A clickable hyperlink span on a single rendered `VisualRow` (0-indexed display columns).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkSpan {
    pub start_col: usize,
    pub end_col: usize,
    pub target: String,
}

#[derive(Debug, Clone)]
pub struct VisualRow {
    pub line: Line<'static>,
    pub source_line: usize,
    pub block_index: usize,
    pub kind: VisualRowKind,
    pub links: Vec<String>,
    pub link_spans: Vec<LinkSpan>,
    pub plain_text: String,
}
