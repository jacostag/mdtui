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

static SYNTAX_SET: OnceLock<SyntaxSet> = OnceLock::new();
static THEME_SET: OnceLock<ThemeSet> = OnceLock::new();

fn syntax_set() -> &'static SyntaxSet {
    SYNTAX_SET.get_or_init(SyntaxSet::load_defaults_newlines)
}

fn theme_set() -> &'static ThemeSet {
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
        task: Option<bool>,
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
            Self::Paragraph { runs, .. } | Self::ListItem { runs, .. } => runs
                .iter()
                .map(|r| r.text.as_str())
                .collect::<String>(),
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

#[derive(Debug, Clone)]
pub struct VisualRow {
    pub line: Line<'static>,
    pub source_line: usize,
    pub block_index: usize,
    pub kind: VisualRowKind,
    pub links: Vec<String>,
    pub plain_text: String,
}

impl ParsedDocument {
    pub fn parse(path: PathBuf, raw_text: String) -> Self {
        let base_dir = path.parent().map(Path::to_path_buf);
        let mut blocks = Vec::new();

        // Extract optional leading YAML frontmatter (`---\n...\n---\n`).
        let (body_offset, body) = if let Some((fm_lines, rest_start)) = extract_frontmatter(&raw_text)
        {
            blocks.push(DocBlock::Frontmatter {
                source_line: 1,
                lines: fm_lines,
            });
            blocks.push(DocBlock::Blank);
            (rest_start, &raw_text[rest_start..])
        } else {
            (0usize, raw_text.as_str())
        };

        let mut options = Options::empty();
        options.insert(Options::ENABLE_TABLES);
        options.insert(Options::ENABLE_TASKLISTS);
        options.insert(Options::ENABLE_STRIKETHROUGH);
        options.insert(Options::ENABLE_FOOTNOTES);
        options.insert(Options::ENABLE_HEADING_ATTRIBUTES);

        let parser = Parser::new_ext(body, options).into_offset_iter();

        let mut cur_runs: Vec<StyledRun> = Vec::new();
        let mut bold = false;
        let mut italic = false;
        let mut strikethrough = false;
        let mut active_link: Option<String> = None;

        let mut heading_state: Option<(u8, usize)> = None;
        let mut list_stack: Vec<Option<u64>> = Vec::new();
        let mut item_state: Option<(usize, Option<u64>, Option<bool>, usize)> = None;
        let mut code_state: Option<(Option<String>, String, usize)> = None;
        let mut quote_depth = 0usize;
        let mut quote_lines: Vec<Vec<StyledRun>> = Vec::new();
        let mut quote_start_line = 1usize;
        let mut in_paragraph_start: Option<usize> = None;
        let mut image_state: Option<(String, String, usize)> = None;

        // Table state
        let mut in_table = false;
        let mut table_alignments: Vec<Alignment> = Vec::new();
        let mut table_header: Vec<String> = Vec::new();
        let mut table_rows: Vec<Vec<String>> = Vec::new();
        let mut table_cur_row: Vec<String> = Vec::new();
        let mut table_cur_cell = String::new();
        let mut table_in_head = false;
        let mut table_start_line = 1usize;

        let line_of = |offset: usize, base: usize, full: &str| -> usize {
            let abs = (base + offset).min(full.len());
            full[..abs].bytes().filter(|&b| b == b'\n').count() + 1
        };

        for (event, range) in parser {
            let src_line = line_of(range.start, body_offset, &raw_text);

            // Handle image alt-text capture
            if let Some((ref url, ref mut alt, start_line)) = image_state {
                match event {
                    Event::Text(t) | Event::Code(t) => alt.push_str(&t),
                    Event::End(TagEnd::Image) => {
                        let local_path = resolve_local_image(base_dir.as_deref(), url);
                        blocks.push(DocBlock::Image {
                            alt: if alt.is_empty() {
                                "image".to_string()
                            } else {
                                alt.clone()
                            },
                            url: url.clone(),
                            local_path,
                            source_line: start_line,
                        });
                        blocks.push(DocBlock::Blank);
                        image_state = None;
                    }
                    _ => {}
                }
                continue;
            }

            // Handle table cell capture
            if in_table {
                match event {
                    Event::Start(Tag::TableHead) => {
                        table_in_head = true;
                        table_cur_row.clear();
                    }
                    Event::End(TagEnd::TableHead) => {
                        table_header = std::mem::take(&mut table_cur_row);
                        table_in_head = false;
                    }
                    Event::Start(Tag::TableRow) => table_cur_row.clear(),
                    Event::End(TagEnd::TableRow) => {
                        table_rows.push(std::mem::take(&mut table_cur_row));
                    }
                    Event::Start(Tag::TableCell) => table_cur_cell.clear(),
                    Event::End(TagEnd::TableCell) => {
                        table_cur_row.push(std::mem::take(&mut table_cur_cell).trim().to_string());
                    }
                    Event::Text(t) | Event::Code(t) => table_cur_cell.push_str(&t),
                    Event::SoftBreak | Event::HardBreak => table_cur_cell.push(' '),
                    Event::End(TagEnd::Table) => {
                        in_table = false;
                        if table_in_head && !table_cur_row.is_empty() {
                            table_header = std::mem::take(&mut table_cur_row);
                        }
                        blocks.push(DocBlock::Table {
                            alignments: std::mem::take(&mut table_alignments),
                            header: std::mem::take(&mut table_header),
                            rows: std::mem::take(&mut table_rows),
                            source_line: table_start_line,
                        });
                        blocks.push(DocBlock::Blank);
                    }
                    _ => {}
                }
                continue;
            }

            match event {
                Event::Start(tag) => match tag {
                    Tag::Heading { level, .. } => {
                        heading_state = Some((heading_level_num(level), src_line));
                        cur_runs.clear();
                    }
                    Tag::Paragraph => {
                        if quote_depth == 0 && item_state.is_none() {
                            in_paragraph_start = Some(src_line);
                            cur_runs.clear();
                        }
                    }
                    Tag::BlockQuote(_) => {
                        if quote_depth == 0 {
                            quote_start_line = src_line;
                            quote_lines.clear();
                            cur_runs.clear();
                        }
                        quote_depth += 1;
                    }
                    Tag::List(start) => {
                        list_stack.push(start);
                    }
                    Tag::Item => {
                        let depth = list_stack.len().saturating_sub(1);
                        let ordered_index = list_stack.last_mut().and_then(|opt| {
                            opt.as_mut().map(|n| {
                                let cur = *n;
                                *n += 1;
                                cur
                            })
                        });
                        item_state = Some((depth, ordered_index, None, src_line));
                        cur_runs.clear();
                    }
                    Tag::CodeBlock(kind) => {
                        let lang = match kind {
                            CodeBlockKind::Fenced(l) => {
                                let s = l.split_whitespace().next().unwrap_or("").trim();
                                if s.is_empty() {
                                    None
                                } else {
                                    Some(s.to_string())
                                }
                            }
                            CodeBlockKind::Indented => None,
                        };
                        code_state = Some((lang, String::new(), src_line));
                    }
                    Tag::Table(aligns) => {
                        in_table = true;
                        table_alignments = aligns;
                        table_header.clear();
                        table_rows.clear();
                        table_cur_row.clear();
                        table_start_line = src_line;
                    }
                    Tag::Image { dest_url, .. } => {
                        image_state = Some((dest_url.to_string(), String::new(), src_line));
                    }
                    Tag::Link { dest_url, .. } => {
                        active_link = Some(dest_url.to_string());
                    }
                    Tag::Strong => bold = true,
                    Tag::Emphasis => italic = true,
                    Tag::Strikethrough => strikethrough = true,
                    _ => {}
                },
                Event::End(tag_end) => match tag_end {
                    TagEnd::Heading(_) => {
                        if let Some((level, start_line)) = heading_state.take() {
                            let runs = std::mem::take(&mut cur_runs);
                            let text = runs.iter().map(|r| r.text.as_str()).collect::<String>();
                            blocks.push(DocBlock::Heading {
                                level,
                                text,
                                runs,
                                source_line: start_line,
                            });
                            blocks.push(DocBlock::Blank);
                        }
                    }
                    TagEnd::Paragraph => {
                        if quote_depth > 0 {
                            if !cur_runs.is_empty() {
                                quote_lines.push(std::mem::take(&mut cur_runs));
                            }
                        } else if item_state.is_none() {
                            let runs = std::mem::take(&mut cur_runs);
                            if !runs.is_empty() {
                                blocks.push(DocBlock::Paragraph {
                                    runs,
                                    source_line: in_paragraph_start.take().unwrap_or(src_line),
                                });
                                blocks.push(DocBlock::Blank);
                            }
                        }
                    }
                    TagEnd::BlockQuote(_) => {
                        quote_depth = quote_depth.saturating_sub(1);
                        if quote_depth == 0 {
                            if !cur_runs.is_empty() {
                                quote_lines.push(std::mem::take(&mut cur_runs));
                            }
                            let mut lines = std::mem::take(&mut quote_lines);
                            let callout = lines.first().and_then(|first| {
                                let joined =
                                    first.iter().map(|r| r.text.as_str()).collect::<String>();
                                CalloutKind::from_marker(&joined)
                            });
                            if callout.is_some() && !lines.is_empty() {
                                lines.remove(0);
                            }
                            blocks.push(DocBlock::Blockquote {
                                callout,
                                lines,
                                source_line: quote_start_line,
                            });
                            blocks.push(DocBlock::Blank);
                        }
                    }
                    TagEnd::Item => {
                        if let Some((depth, ordered_index, task, start_line)) = item_state.take() {
                            let runs = std::mem::take(&mut cur_runs);
                            blocks.push(DocBlock::ListItem {
                                depth,
                                ordered_index,
                                task,
                                runs,
                                source_line: start_line,
                            });
                        }
                    }
                    TagEnd::List(_) => {
                        list_stack.pop();
                        if list_stack.is_empty() {
                            blocks.push(DocBlock::Blank);
                        }
                    }
                    TagEnd::CodeBlock => {
                        if let Some((lang, code, start_line)) = code_state.take() {
                            blocks.push(DocBlock::CodeBlock {
                                lang,
                                code,
                                source_line: start_line,
                            });
                            blocks.push(DocBlock::Blank);
                        }
                    }
                    TagEnd::Link => active_link = None,
                    TagEnd::Strong => bold = false,
                    TagEnd::Emphasis => italic = false,
                    TagEnd::Strikethrough => strikethrough = false,
                    _ => {}
                },
                Event::Text(text) => {
                    if let Some((_, ref mut buf, _)) = code_state {
                        buf.push_str(&text);
                    } else {
                        cur_runs.push(StyledRun {
                            text: text.to_string(),
                            bold,
                            italic,
                            strikethrough,
                            code: false,
                            link: active_link.clone(),
                        });
                    }
                }
                Event::Code(text) => {
                    cur_runs.push(StyledRun {
                        text: text.to_string(),
                        bold,
                        italic,
                        strikethrough,
                        code: true,
                        link: active_link.clone(),
                    });
                }
                Event::TaskListMarker(checked) => {
                    if let Some((_, _, ref mut task, _)) = item_state {
                        *task = Some(checked);
                    }
                }
                Event::SoftBreak => {
                    if quote_depth > 0 {
                        quote_lines.push(std::mem::take(&mut cur_runs));
                    } else if code_state.is_none() {
                        cur_runs.push(StyledRun {
                            text: " ".to_string(),
                            bold,
                            italic,
                            strikethrough,
                            code: false,
                            link: active_link.clone(),
                        });
                    }
                }
                Event::HardBreak => {
                    if quote_depth > 0 {
                        quote_lines.push(std::mem::take(&mut cur_runs));
                    } else {
                        cur_runs.push(StyledRun {
                            text: " ".to_string(),
                            bold,
                            italic,
                            strikethrough,
                            code: false,
                            link: None,
                        });
                    }
                }
                Event::Rule => {
                    blocks.push(DocBlock::Rule {
                        source_line: src_line,
                    });
                    blocks.push(DocBlock::Blank);
                }
                _ => {}
            }
        }

        // Collect heading outline entries
        let headings = blocks
            .iter()
            .enumerate()
            .filter_map(|(idx, b)| match b {
                DocBlock::Heading {
                    level,
                    text,
                    source_line,
                    ..
                } => Some(HeadingEntry {
                    block_index: idx,
                    level: *level,
                    text: text.clone(),
                    source_line: *source_line,
                }),
                _ => None,
            })
            .collect();

        let word_count = raw_text.split_whitespace().count();
        let read_time_minutes = (word_count / 225).max(usize::from(word_count > 0));

        Self {
            path,
            raw_text,
            blocks,
            headings,
            word_count,
            read_time_minutes,
        }
    }

    /// Build visual rows ready for Ratatui rendering, honoring folded heading indices,
    /// Kitty OSC 66 heading scales, search highlights, and Harper lint diagnostics.
    #[allow(clippy::too_many_arguments)]
    pub fn render_visual_rows(
        &self,
        theme: &Theme,
        folded_headings: &HashSet<usize>,
        heading_scales: &[HeadingScale; 6],
        text_sizing_enabled: bool,
        images_enabled: bool,
        max_image_rows: usize,
        viewport_width: u16,
        search_query: Option<&str>,
        diagnostics: &[LintDiagnostic],
        code_cache: &mut HashMap<(usize, String), Vec<Line<'static>>>,
    ) -> Vec<VisualRow> {
        let mut rows = Vec::new();
        let mut folded_level: Option<u8> = None;
        let query_lower = search_query
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(str::to_ascii_lowercase);
        let mut lint_severity: HashMap<usize, bool> = HashMap::new();
        for d in diagnostics {
            let entry = lint_severity.entry(d.line).or_insert(false);
            *entry = *entry || d.is_error;
        }
        let max_w = viewport_width.max(20) as usize;

        for (block_idx, block) in self.blocks.iter().enumerate() {
            // Respect hierarchical heading folding
            if let Some(level) = block.heading_level() {
                if let Some(fl) = folded_level {
                    if level <= fl {
                        folded_level = None;
                    } else {
                        continue;
                    }
                }
                if folded_headings.contains(&block_idx) {
                    folded_level = Some(level);
                }
            } else if folded_level.is_some() {
                continue;
            }

            let src_line = block.source_line().unwrap_or(1);
            let lint_color = lint_severity
                .get(&src_line)
                .map(|&is_err| if is_err { theme.lint_error } else { theme.lint_warn });

            match block {
                DocBlock::Frontmatter { lines, .. } => {
                    rows.push(VisualRow {
                        line: Line::from(Span::styled(
                            "─── frontmatter ───",
                            Style::default().fg(theme.muted).add_modifier(Modifier::ITALIC),
                        )),
                        source_line: src_line,
                        block_index: block_idx,
                        kind: VisualRowKind::Normal,
                        links: Vec::new(),
                        plain_text: "frontmatter".to_string(),
                    });
                    for fm in lines {
                        rows.push(VisualRow {
                            line: Line::from(Span::styled(
                                format!("  {fm}"),
                                Style::default().fg(theme.muted).bg(theme.code_bg),
                            )),
                            source_line: src_line,
                            block_index: block_idx,
                            kind: VisualRowKind::Normal,
                            links: Vec::new(),
                            plain_text: fm.clone(),
                        });
                    }
                }
                DocBlock::Heading {
                    level,
                    text,
                    runs,
                    ..
                } => {
                    let is_folded = folded_headings.contains(&block_idx);
                    let marker = if is_folded { "▸ " } else { "▾ " };
                    let color = theme.heading_color(*level);
                    let scale = heading_scales[(level.saturating_sub(1) as usize).min(5)];
                    let effective_rows = scale.effective_rows(text_sizing_enabled);
                    let hashes = "#".repeat(*level as usize);
                    let display = format!("{marker}{hashes} {text}");
                    let links: Vec<String> = runs.iter().filter_map(|r| r.link.clone()).collect();

                    let mut style = Style::default().fg(color).add_modifier(Modifier::BOLD);
                    if let Some(lc) = lint_color {
                        style = style.underline_color(lc).add_modifier(Modifier::UNDERLINED);
                    }
                    let line = highlight_search(
                        Line::from(Span::styled(display.clone(), style)),
                        query_lower.as_deref(),
                        theme,
                    );
                    rows.push(VisualRow {
                        line,
                        source_line: src_line,
                        block_index: block_idx,
                        kind: VisualRowKind::Heading {
                            level: *level,
                            text: display.clone(),
                            scale,
                        },
                        links,
                        plain_text: display,
                    });
                    // Reserve extra rows so Ratatui scrolling matches OSC 66 height.
                    for _ in 1..effective_rows {
                        rows.push(VisualRow {
                            line: Line::from(""),
                            source_line: src_line,
                            block_index: block_idx,
                            kind: VisualRowKind::HeadingPad,
                            links: Vec::new(),
                            plain_text: String::new(),
                        });
                    }
                }
                DocBlock::Paragraph { runs, .. } => {
                    let (line, plain, links) = runs_to_line(runs, theme, lint_color, "");
                    let line = highlight_search(line, query_lower.as_deref(), theme);
                    rows.push(VisualRow {
                        line,
                        source_line: src_line,
                        block_index: block_idx,
                        kind: VisualRowKind::Normal,
                        links,
                        plain_text: plain,
                    });
                }
                DocBlock::ListItem {
                    depth,
                    ordered_index,
                    task,
                    runs,
                    ..
                } => {
                    let indent = "  ".repeat(*depth);
                    let bullet = match (task, ordered_index) {
                        (Some(true), _) => format!("{indent}[✓] "),
                        (Some(false), _) => format!("{indent}[ ] "),
                        (None, Some(n)) => format!("{indent}{n}. "),
                        (None, None) => format!("{indent}• "),
                    };
                    let marker_color = if *task == Some(true) {
                        theme.task_done
                    } else {
                        theme.list_marker
                    };
                    let (mut line, plain, links) = runs_to_line(runs, theme, lint_color, "");
                    line.spans
                        .insert(0, Span::styled(bullet.clone(), Style::default().fg(marker_color)));
                    let line = highlight_search(line, query_lower.as_deref(), theme);
                    rows.push(VisualRow {
                        line,
                        source_line: src_line,
                        block_index: block_idx,
                        kind: VisualRowKind::Normal,
                        links,
                        plain_text: format!("{bullet}{plain}"),
                    });
                }
                DocBlock::CodeBlock { lang, code, .. } => {
                    let header_label = lang
                        .as_deref()
                        .map(|l| format!("┌─ {l} "))
                        .unwrap_or_else(|| "┌─ code ".to_string());
                    let pad = "─".repeat(max_w.saturating_sub(header_label.chars().count() + 1).min(60));
                    rows.push(VisualRow {
                        line: Line::from(Span::styled(
                            format!("{header_label}{pad}"),
                            Style::default().fg(theme.muted).bg(theme.code_bg),
                        )),
                        source_line: src_line,
                        block_index: block_idx,
                        kind: VisualRowKind::Normal,
                        links: Vec::new(),
                        plain_text: header_label,
                    });

                    let cache_key = (block_idx, theme.name.to_string());
                    let highlighted = code_cache
                        .entry(cache_key)
                        .or_insert_with(|| highlight_code(code, lang.as_deref(), theme))
                        .clone();
                    for (offset, code_line) in highlighted.into_iter().enumerate() {
                        let plain = code_line
                            .spans
                            .iter()
                            .map(|s| s.content.as_ref())
                            .collect::<String>();
                        rows.push(VisualRow {
                            line: highlight_search(code_line, query_lower.as_deref(), theme),
                            source_line: src_line + offset + 1,
                            block_index: block_idx,
                            kind: VisualRowKind::Normal,
                            links: Vec::new(),
                            plain_text: plain,
                        });
                    }
                    let footer = "└".to_string() + &"─".repeat(max_w.saturating_sub(2).min(66));
                    rows.push(VisualRow {
                        line: Line::from(Span::styled(
                            footer,
                            Style::default().fg(theme.muted).bg(theme.code_bg),
                        )),
                        source_line: src_line,
                        block_index: block_idx,
                        kind: VisualRowKind::Normal,
                        links: Vec::new(),
                        plain_text: String::new(),
                    });
                }
                DocBlock::Blockquote { callout, lines, .. } => {
                    let bar_color = callout.map(|c| c.color(theme)).unwrap_or(theme.quote);
                    if let Some(kind) = callout {
                        let header = format!("▌ {} {}", kind.icon(), kind.label());
                        rows.push(VisualRow {
                            line: Line::from(Span::styled(
                                header.clone(),
                                Style::default()
                                    .fg(bar_color)
                                    .add_modifier(Modifier::BOLD),
                            )),
                            source_line: src_line,
                            block_index: block_idx,
                            kind: VisualRowKind::Normal,
                            links: Vec::new(),
                            plain_text: header,
                        });
                    }
                    for (idx, qruns) in lines.iter().enumerate() {
                        let (mut line, plain, links) = runs_to_line(qruns, theme, lint_color, "");
                        line.spans
                            .insert(0, Span::styled("▌ ", Style::default().fg(bar_color)));
                        for sp in line.spans.iter_mut().skip(1) {
                            if sp.style.fg.is_none() || sp.style.fg == Some(theme.fg) {
                                sp.style = sp.style.fg(theme.quote).add_modifier(Modifier::ITALIC);
                            }
                        }
                        rows.push(VisualRow {
                            line: highlight_search(line, query_lower.as_deref(), theme),
                            source_line: src_line + idx,
                            block_index: block_idx,
                            kind: VisualRowKind::Normal,
                            links,
                            plain_text: plain,
                        });
                    }
                }
                DocBlock::Table {
                    alignments,
                    header,
                    rows: trows,
                    ..
                } => {
                    let cols = header
                        .len()
                        .max(trows.iter().map(Vec::len).max().unwrap_or(0));
                    let mut widths = vec![3usize; cols];
                    for (i, h) in header.iter().enumerate() {
                        widths[i] = widths[i].max(h.chars().count());
                    }
                    for r in trows {
                        for (i, c) in r.iter().enumerate() {
                            widths[i] = widths[i].max(c.chars().count());
                        }
                    }

                    let format_row = |cells: &[String]| -> String {
                        let mut out = String::from("│");
                        for (i, w) in widths.iter().enumerate() {
                            let val = cells.get(i).map(String::as_str).unwrap_or("");
                            let align = alignments.get(i).copied().unwrap_or(Alignment::None);
                            out.push(' ');
                            match align {
                                Alignment::Right => out.push_str(&format!("{val:>w$}")),
                                Alignment::Center => out.push_str(&format!("{val:^w$}")),
                                Alignment::Left | Alignment::None => {
                                    out.push_str(&format!("{val:<w$}"))
                                }
                            }
                            out.push_str(" │");
                        }
                        out
                    };

                    let sep = |left: char, mid: char, right: char| -> String {
                        let mut s = String::new();
                        s.push(left);
                        for (i, w) in widths.iter().enumerate() {
                            s.push_str(&"─".repeat(*w + 2));
                            if i + 1 < widths.len() {
                                s.push(mid);
                            }
                        }
                        s.push(right);
                        s
                    };

                    rows.push(VisualRow {
                        line: Line::from(Span::styled(
                            sep('┌', '┬', '┐'),
                            Style::default().fg(theme.border),
                        )),
                        source_line: src_line,
                        block_index: block_idx,
                        kind: VisualRowKind::Normal,
                        links: Vec::new(),
                        plain_text: String::new(),
                    });
                    if !header.is_empty() {
                        let hline = format_row(header);
                        rows.push(VisualRow {
                            line: highlight_search(
                                Line::from(Span::styled(
                                    hline.clone(),
                                    Style::default()
                                        .fg(theme.accent)
                                        .add_modifier(Modifier::BOLD),
                                )),
                                query_lower.as_deref(),
                                theme,
                            ),
                            source_line: src_line,
                            block_index: block_idx,
                            kind: VisualRowKind::Normal,
                            links: Vec::new(),
                            plain_text: hline,
                        });
                        rows.push(VisualRow {
                            line: Line::from(Span::styled(
                                sep('├', '┼', '┤'),
                                Style::default().fg(theme.border),
                            )),
                            source_line: src_line,
                            block_index: block_idx,
                            kind: VisualRowKind::Normal,
                            links: Vec::new(),
                            plain_text: String::new(),
                        });
                    }
                    for (ridx, r) in trows.iter().enumerate() {
                        let rline = format_row(r);
                        rows.push(VisualRow {
                            line: highlight_search(
                                Line::from(Span::styled(
                                    rline.clone(),
                                    Style::default().fg(theme.fg),
                                )),
                                query_lower.as_deref(),
                                theme,
                            ),
                            source_line: src_line + ridx + 1,
                            block_index: block_idx,
                            kind: VisualRowKind::Normal,
                            links: Vec::new(),
                            plain_text: rline,
                        });
                    }
                    rows.push(VisualRow {
                        line: Line::from(Span::styled(
                            sep('└', '┴', '┘'),
                            Style::default().fg(theme.border),
                        )),
                        source_line: src_line,
                        block_index: block_idx,
                        kind: VisualRowKind::Normal,
                        links: Vec::new(),
                        plain_text: String::new(),
                    });
                }
                DocBlock::Image {
                    alt,
                    url,
                    local_path,
                    ..
                } => {
                    let can_render = images_enabled && local_path.as_ref().is_some_and(|p| p.is_file());
                    if can_render {
                        let h = max_image_rows.max(4);
                        for row_offset in 0..h {
                            let text = if row_offset == 0 {
                                format!("🖼  {alt}")
                            } else {
                                String::new()
                            };
                            rows.push(VisualRow {
                                line: Line::from(Span::styled(
                                    text.clone(),
                                    Style::default().fg(theme.muted),
                                )),
                                source_line: src_line,
                                block_index: block_idx,
                                kind: VisualRowKind::ImagePlaceholder {
                                    path: local_path.clone(),
                                    height_rows: h,
                                    row_offset,
                                },
                                links: Vec::new(),
                                plain_text: text,
                            });
                        }
                    } else {
                        let placeholder = format!("🖼  [{alt}] ({url})");
                        rows.push(VisualRow {
                            line: Line::from(Span::styled(
                                placeholder.clone(),
                                Style::default()
                                    .fg(theme.muted)
                                    .add_modifier(Modifier::ITALIC),
                            )),
                            source_line: src_line,
                            block_index: block_idx,
                            kind: VisualRowKind::Normal,
                            links: vec![url.clone()],
                            plain_text: placeholder,
                        });
                    }
                }
                DocBlock::Rule { .. } => {
                    let rule = "─".repeat(max_w.min(80));
                    rows.push(VisualRow {
                        line: Line::from(Span::styled(rule, Style::default().fg(theme.border))),
                        source_line: src_line,
                        block_index: block_idx,
                        kind: VisualRowKind::Normal,
                        links: Vec::new(),
                        plain_text: "---".to_string(),
                    });
                }
                DocBlock::Blank => {
                    rows.push(VisualRow {
                        line: Line::from(""),
                        source_line: src_line,
                        block_index: block_idx,
                        kind: VisualRowKind::Normal,
                        links: Vec::new(),
                        plain_text: String::new(),
                    });
                }
            }
        }

        rows
    }
}

fn runs_to_line(
    runs: &[StyledRun],
    theme: &Theme,
    lint_color: Option<Color>,
    prefix: &str,
) -> (Line<'static>, String, Vec<String>) {
    let mut spans = Vec::new();
    let mut plain = String::from(prefix);
    let mut links = Vec::new();

    if !prefix.is_empty() {
        spans.push(Span::styled(prefix.to_string(), Style::default().fg(theme.fg)));
    }

    for run in runs {
        let mut style = Style::default().fg(theme.fg);
        if run.bold {
            style = style.add_modifier(Modifier::BOLD);
        }
        if run.italic {
            style = style.add_modifier(Modifier::ITALIC);
        }
        if run.strikethrough {
            style = style.add_modifier(Modifier::CROSSED_OUT);
        }
        if run.code {
            style = style.fg(theme.code_fg).bg(theme.code_bg);
        }
        if let Some(ref url) = run.link {
            style = style.fg(theme.link).add_modifier(Modifier::UNDERLINED);
            if !links.contains(url) {
                links.push(url.clone());
            }
        }
        if let Some(lc) = lint_color {
            style = style.underline_color(lc).add_modifier(Modifier::UNDERLINED);
        }
        plain.push_str(&run.text);
        spans.push(Span::styled(run.text.clone(), style));
    }

    (Line::from(spans), plain, links)
}

fn highlight_code(code: &str, lang: Option<&str>, theme: &Theme) -> Vec<Line<'static>> {
    let ss = syntax_set();
    let ts = theme_set();
    let st = ts
        .themes
        .get(theme.syntect_theme_name())
        .or_else(|| ts.themes.values().next());

    let syntax = lang
        .and_then(|l| ss.find_syntax_by_token(l))
        .unwrap_or_else(|| ss.find_syntax_plain_text());

    let Some(st) = st else {
        return code
            .lines()
            .map(|l| {
                Line::from(Span::styled(
                    format!("│ {l}"),
                    Style::default().fg(theme.code_fg).bg(theme.code_bg),
                ))
            })
            .collect();
    };

    let mut highlighter = HighlightLines::new(syntax, st);
    let mut out = Vec::new();
    for line in code.lines() {
        let mut spans = vec![Span::styled(
            "│ ",
            Style::default().fg(theme.muted).bg(theme.code_bg),
        )];
        if let Ok(ranges) = highlighter.highlight_line(line, ss) {
            for (style, text) in ranges {
                let fg = Color::Rgb(style.foreground.r, style.foreground.g, style.foreground.b);
                spans.push(Span::styled(
                    text.to_string(),
                    Style::default().fg(fg).bg(theme.code_bg),
                ));
            }
        } else {
            spans.push(Span::styled(
                line.to_string(),
                Style::default().fg(theme.code_fg).bg(theme.code_bg),
            ));
        }
        out.push(Line::from(spans));
    }
    out
}

fn highlight_search(line: Line<'static>, query_lower: Option<&str>, theme: &Theme) -> Line<'static> {
    let Some(q) = query_lower else {
        return line;
    };
    if q.is_empty() {
        return line;
    }
    let mut new_spans = Vec::new();
    for span in line.spans {
        let text = span.content.into_owned();
        let lower = text.to_ascii_lowercase();
        if !lower.contains(q) {
            new_spans.push(Span::styled(text, span.style));
            continue;
        }
        let mut start = 0usize;
        while let Some(rel) = lower[start..].find(q) {
            let abs = start + rel;
            if abs > start {
                new_spans.push(Span::styled(text[start..abs].to_string(), span.style));
            }
            let end = (abs + q.len()).min(text.len());
            new_spans.push(Span::styled(
                text[abs..end].to_string(),
                span.style
                    .bg(theme.search_match_bg)
                    .fg(theme.search_match_fg)
                    .add_modifier(Modifier::BOLD),
            ));
            start = end;
        }
        if start < text.len() {
            new_spans.push(Span::styled(text[start..].to_string(), span.style));
        }
    }
    Line::from(new_spans)
}

fn extract_frontmatter(raw: &str) -> Option<(Vec<String>, usize)> {
    let rest = raw.strip_prefix("---\n").or_else(|| raw.strip_prefix("---\r\n"))?;
    let end_marker = rest.find("\n---\n").or_else(|| rest.find("\n---\r\n"))?;
    let fm_text = &rest[..end_marker];
    let header_len = raw.len() - rest.len();
    let after_marker = if rest[end_marker..].starts_with("\n---\r\n") {
        end_marker + 6
    } else {
        end_marker + 5
    };
    let lines = fm_text.lines().map(ToOwned::to_owned).collect();
    Some((lines, header_len + after_marker))
}

fn resolve_local_image(base_dir: Option<&Path>, url: &str) -> Option<PathBuf> {
    if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("data:") {
        return None;
    }
    let clean = url.split('#').next().unwrap_or(url);
    let path = Path::new(clean);
    if path.is_absolute() {
        Some(path.to_path_buf())
    } else {
        base_dir.map(|d| d.join(path))
    }
}

fn heading_level_num(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}
