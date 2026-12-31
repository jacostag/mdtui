use super::*;

impl ParsedDocument {
    pub fn parse(path: PathBuf, raw_text: String) -> Self {
        let base_dir = path.parent().map(Path::to_path_buf);
        let mut blocks = Vec::new();

        // Extract optional leading YAML frontmatter (`---\n...\n---\n`).
        let (body_offset, body) =
            if let Some((fm_lines, rest_start)) = extract_frontmatter(&raw_text) {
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
        let mut item_state: Option<(usize, Option<u64>, Option<char>, usize)> = None;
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
        let mut table_header_runs: Vec<Vec<StyledRun>> = Vec::new();
        let mut table_rows_runs: Vec<Vec<Vec<StyledRun>>> = Vec::new();
        let mut table_cur_row: Vec<String> = Vec::new();
        let mut table_cur_row_runs: Vec<Vec<StyledRun>> = Vec::new();
        let mut table_cur_cell = String::new();
        let mut table_cur_cell_runs: Vec<StyledRun> = Vec::new();
        let mut table_cur_link: Option<String> = None;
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
                        table_cur_row_runs.clear();
                    }
                    Event::End(TagEnd::TableHead) => {
                        table_header = std::mem::take(&mut table_cur_row);
                        table_header_runs = std::mem::take(&mut table_cur_row_runs);
                        table_in_head = false;
                    }
                    Event::Start(Tag::TableRow) => {
                        table_cur_row.clear();
                        table_cur_row_runs.clear();
                    }
                    Event::End(TagEnd::TableRow) => {
                        table_rows.push(std::mem::take(&mut table_cur_row));
                        table_rows_runs.push(std::mem::take(&mut table_cur_row_runs));
                    }
                    Event::Start(Tag::TableCell) => {
                        table_cur_cell.clear();
                        table_cur_cell_runs.clear();
                        table_cur_link = None;
                    }
                    Event::End(TagEnd::TableCell) => {
                        table_cur_row.push(std::mem::take(&mut table_cur_cell).trim().to_string());
                        table_cur_row_runs.push(std::mem::take(&mut table_cur_cell_runs));
                    }
                    Event::Start(Tag::Link { dest_url, .. }) => {
                        table_cur_link = Some(dest_url.to_string());
                    }
                    Event::End(TagEnd::Link) => {
                        table_cur_link = None;
                    }
                    Event::Text(t) => {
                        table_cur_cell.push_str(&t);
                        table_cur_cell_runs.push(StyledRun {
                            text: t.to_string(),
                            bold: false,
                            italic: false,
                            strikethrough: false,
                            code: false,
                            link: table_cur_link.clone(),
                        });
                    }
                    Event::Code(t) => {
                        table_cur_cell.push_str(&t);
                        table_cur_cell_runs.push(StyledRun {
                            text: t.to_string(),
                            bold: false,
                            italic: false,
                            strikethrough: false,
                            code: true,
                            link: table_cur_link.clone(),
                        });
                    }
                    Event::SoftBreak | Event::HardBreak => {
                        table_cur_cell.push(' ');
                        table_cur_cell_runs.push(StyledRun {
                            text: " ".to_string(),
                            bold: false,
                            italic: false,
                            strikethrough: false,
                            code: false,
                            link: table_cur_link.clone(),
                        });
                    }
                    Event::End(TagEnd::Table) => {
                        in_table = false;
                        if table_in_head && !table_cur_row.is_empty() {
                            table_header = std::mem::take(&mut table_cur_row);
                            table_header_runs = std::mem::take(&mut table_cur_row_runs);
                        }
                        let header_runs = std::mem::take(&mut table_header_runs);
                        let rows_runs = std::mem::take(&mut table_rows_runs);
                        let table_runs: Vec<StyledRun> = header_runs
                            .iter()
                            .chain(rows_runs.iter().flatten())
                            .flatten()
                            .cloned()
                            .collect();
                        let linked_imgs =
                            linked_image_blocks(&table_runs, base_dir.as_deref(), table_start_line);
                        blocks.push(DocBlock::Table {
                            alignments: std::mem::take(&mut table_alignments),
                            header: std::mem::take(&mut table_header),
                            rows: std::mem::take(&mut table_rows),
                            header_runs,
                            rows_runs,
                            source_line: table_start_line,
                        });
                        blocks.push(DocBlock::Blank);
                        blocks.extend(linked_imgs);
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
                                let start_line = in_paragraph_start.take().unwrap_or(src_line);
                                let linked_imgs =
                                    linked_image_blocks(&runs, base_dir.as_deref(), start_line);
                                blocks.push(DocBlock::Paragraph {
                                    runs,
                                    source_line: start_line,
                                });
                                blocks.push(DocBlock::Blank);
                                blocks.extend(linked_imgs);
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
                            let quote_runs: Vec<StyledRun> =
                                lines.iter().flatten().cloned().collect();
                            let linked_imgs = linked_image_blocks(
                                &quote_runs,
                                base_dir.as_deref(),
                                quote_start_line,
                            );
                            blocks.push(DocBlock::Blockquote {
                                callout,
                                lines,
                                source_line: quote_start_line,
                            });
                            blocks.push(DocBlock::Blank);
                            blocks.extend(linked_imgs);
                        }
                    }
                    TagEnd::Item => {
                        if let Some((depth, ordered_index, mut task, start_line)) =
                            item_state.take()
                        {
                            let mut runs = std::mem::take(&mut cur_runs);
                            if task.is_none() {
                                task = extract_custom_task_marker(&mut runs);
                            }
                            let linked_imgs =
                                linked_image_blocks(&runs, base_dir.as_deref(), start_line);
                            blocks.push(DocBlock::ListItem {
                                depth,
                                ordered_index,
                                task,
                                runs,
                                source_line: start_line,
                            });
                            blocks.extend(linked_imgs);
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
                        *task = Some(if checked { 'x' } else { ' ' });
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
}

pub(super) fn extract_frontmatter(raw: &str) -> Option<(Vec<String>, usize)> {
    let rest = raw
        .strip_prefix("---\n")
        .or_else(|| raw.strip_prefix("---\r\n"))?;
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

/// Detect custom `[?] ` (pending) or `[/] ` (partial) task markers at the start of a list item.
pub(super) fn extract_custom_task_marker(runs: &mut Vec<StyledRun>) -> Option<char> {
    let mut joined = String::new();
    for r in runs.iter() {
        if r.code || r.link.is_some() {
            break;
        }
        joined.push_str(&r.text);
        if joined.len() >= 4 {
            break;
        }
    }
    let marker = if joined.starts_with("[?] ") {
        '?'
    } else if joined.starts_with("[/] ") {
        '/'
    } else {
        return None;
    };
    let mut to_strip = 4usize;
    for r in runs.iter_mut() {
        if to_strip == 0 {
            break;
        }
        let len = r.text.len();
        if len <= to_strip {
            r.text.clear();
            to_strip -= len;
        } else {
            r.text = r.text[to_strip..].to_string();
            to_strip = 0;
        }
    }
    runs.retain(|r| !r.text.is_empty());
    Some(marker)
}

pub(super) fn is_image_link(url: &str) -> bool {
    let clean = url.split(['#', '?']).next().unwrap_or(url);
    let ext = Path::new(clean)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    matches!(
        ext.as_deref(),
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp")
    )
}

/// Emit inline `DocBlock::Image` previews for local `[text](image.png)` links in a block.
pub(super) fn linked_image_blocks(
    runs: &[StyledRun],
    base_dir: Option<&Path>,
    source_line: usize,
) -> Vec<DocBlock> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for run in runs {
        let Some(ref url) = run.link else {
            continue;
        };
        if !is_image_link(url) || !seen.insert(url.clone()) {
            continue;
        }
        if let Some(local_path) = resolve_local_image(base_dir, url) {
            let alt = if run.text.trim().is_empty() {
                "image".to_string()
            } else {
                run.text.trim().to_string()
            };
            out.push(DocBlock::Image {
                alt,
                url: url.clone(),
                local_path: Some(local_path),
                source_line,
            });
            out.push(DocBlock::Blank);
        }
    }
    out
}

pub(super) fn resolve_local_image(base_dir: Option<&Path>, url: &str) -> Option<PathBuf> {
    if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("data:") {
        return None;
    }
    let trimmed = url
        .trim()
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
        .unwrap_or(url.trim());
    let without_scheme = trimmed.strip_prefix("file://").unwrap_or(trimmed);
    let clean = without_scheme.split('#').next().unwrap_or(without_scheme);
    let decoded = crate::app::percent_decode(clean);
    let path = Path::new(&decoded);
    if path.is_absolute() {
        Some(path.to_path_buf())
    } else {
        base_dir.map(|d| d.join(path))
    }
}

pub(super) fn heading_level_num(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}
