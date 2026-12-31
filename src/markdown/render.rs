use super::*;

impl ParsedDocument {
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
        show_code_line_numbers: bool,
        wrap_lines: bool,
        render_mermaid: bool,
    ) -> Vec<VisualRow> {
        let mut rows = Vec::new();
        let mut folded_level: Option<u8> = None;
        let query_lower = search_query
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(str::to_ascii_lowercase);

        // Map each 1-indexed source line to its flagged (start_char, end_char, is_error) ranges.
        let mut lint_ranges: HashMap<usize, Vec<(usize, usize, bool)>> = HashMap::new();
        for d in diagnostics {
            let start = d.col.saturating_sub(1);
            let len = d.original_text.chars().count().max(1);
            lint_ranges
                .entry(d.line)
                .or_default()
                .push((start, start + len, d.is_error));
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
            let line_lints: &[(usize, usize, bool)] =
                lint_ranges.get(&src_line).map(Vec::as_slice).unwrap_or(&[]);
            let heading_lint_color = if line_lints.is_empty() {
                None
            } else if line_lints.iter().any(|(_, _, is_err)| *is_err) {
                Some(theme.lint_error)
            } else {
                Some(theme.lint_warn)
            };

            match block {
                DocBlock::Frontmatter { lines, .. } => {
                    rows.push(VisualRow {
                        line: Line::from(Span::styled(
                            "─── frontmatter ───",
                            Style::default()
                                .fg(theme.muted)
                                .add_modifier(Modifier::ITALIC),
                        )),
                        source_line: src_line,
                        block_index: block_idx,
                        kind: VisualRowKind::Normal,
                        links: Vec::new(),
                        link_spans: Vec::new(),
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
                            link_spans: Vec::new(),
                            plain_text: fm.clone(),
                        });
                    }
                }
                DocBlock::Heading {
                    level, text, runs, ..
                } => {
                    let is_folded = folded_headings.contains(&block_idx);
                    let marker = if is_folded { "▸ " } else { "▾ " };
                    let color = theme.heading_color(*level);
                    let scale = heading_scales[(level.saturating_sub(1) as usize).min(5)];
                    let effective_rows = scale.effective_rows(text_sizing_enabled);
                    // In Kitty OSC 66 mode, drop literal `#` hashes on all headings (H1..H6).
                    let display = if text_sizing_enabled {
                        format!("{marker}{text}")
                    } else {
                        let hashes = "#".repeat(*level as usize);
                        format!("{marker}{hashes} {text}")
                    };
                    let expanded_heading = expand_inline_links(runs);
                    let links: Vec<String> = expanded_heading
                        .iter()
                        .filter_map(|r| r.link.clone())
                        .collect();
                    let heading_link_spans = if let Some(first) = links.first() {
                        vec![LinkSpan {
                            start_col: 0,
                            end_col: display.chars().count(),
                            target: first.clone(),
                        }]
                    } else {
                        Vec::new()
                    };

                    let mut style = Style::default().fg(color).add_modifier(Modifier::BOLD);
                    if let Some(lc) = heading_lint_color {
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
                        link_spans: heading_link_spans,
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
                            link_spans: Vec::new(),
                            plain_text: String::new(),
                        });
                    }
                }
                DocBlock::Paragraph { runs, .. } => {
                    let (line, _plain, links, raw_link_spans) =
                        runs_to_line_with_spans(runs, theme, line_lints, "");
                    let wrapped = wrap_styled_line(line.spans, max_w, "");
                    let mut span_cursor = 0usize;
                    for wline in wrapped {
                        let plain = line_plain_text(&wline);
                        let row_link_spans = extract_link_spans_for_wrapped(
                            &wline,
                            theme,
                            &raw_link_spans,
                            &mut span_cursor,
                        );
                        let row_links: Vec<String> = if row_link_spans.is_empty() {
                            Vec::new()
                        } else {
                            row_link_spans.iter().map(|l| l.target.clone()).collect()
                        };
                        let _ = &links;
                        rows.push(VisualRow {
                            line: highlight_search(wline, query_lower.as_deref(), theme),
                            source_line: src_line,
                            block_index: block_idx,
                            kind: VisualRowKind::Normal,
                            links: row_links,
                            link_spans: row_link_spans,
                            plain_text: plain,
                        });
                    }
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
                        (Some('x'), _) => format!("{indent}[✓] "),
                        (Some('?'), _) => format!("{indent}[?] "),
                        (Some('/'), _) => format!("{indent}[/] "),
                        (Some(_), _) => format!("{indent}[ ] "),
                        (None, Some(n)) => format!("{indent}{n}. "),
                        (None, None) => format!("{indent}• "),
                    };
                    let continuation = " ".repeat(bullet.chars().count());
                    let marker_color = match task {
                        Some('x') => theme.task_done,
                        Some('?') => theme.warning,
                        Some('/') => theme.accent,
                        _ => theme.list_marker,
                    };
                    let (mut line, _plain, links, raw_link_spans) =
                        runs_to_line_with_spans(runs, theme, line_lints, "");
                    line.spans
                        .insert(0, Span::styled(bullet, Style::default().fg(marker_color)));
                    let wrapped = wrap_styled_line(line.spans, max_w, &continuation);
                    let mut span_cursor = 0usize;
                    for wline in wrapped {
                        let plain = line_plain_text(&wline);
                        let row_link_spans = extract_link_spans_for_wrapped(
                            &wline,
                            theme,
                            &raw_link_spans,
                            &mut span_cursor,
                        );
                        let row_links: Vec<String> = if row_link_spans.is_empty() {
                            Vec::new()
                        } else {
                            row_link_spans.iter().map(|l| l.target.clone()).collect()
                        };
                        let _ = &links;
                        rows.push(VisualRow {
                            line: highlight_search(wline, query_lower.as_deref(), theme),
                            source_line: src_line,
                            block_index: block_idx,
                            kind: VisualRowKind::Normal,
                            links: row_links,
                            link_spans: row_link_spans,
                            plain_text: plain,
                        });
                    }
                }
                DocBlock::CodeBlock { lang, code, .. } => {
                    let is_mermaid = lang
                        .as_deref()
                        .is_some_and(|l| l.eq_ignore_ascii_case("mermaid"));
                    let rendered_mermaid = if render_mermaid && is_mermaid {
                        crate::mermaid::render_mermaid(code, theme)
                    } else {
                        None
                    };
                    let header_label = if rendered_mermaid.is_some() {
                        "┌─ mermaid ".to_string()
                    } else if is_mermaid && render_mermaid {
                        "┌─ mermaid · raw ".to_string()
                    } else {
                        lang.as_deref()
                            .map(|l| format!("┌─ {l} "))
                            .unwrap_or_else(|| "┌─ code ".to_string())
                    };
                    let pad = "─".repeat(max_w.saturating_sub(header_label.chars().count() + 1));
                    rows.push(VisualRow {
                        line: Line::from(Span::styled(
                            format!("{header_label}{pad}"),
                            Style::default().fg(theme.muted).bg(theme.code_bg),
                        )),
                        source_line: src_line,
                        block_index: block_idx,
                        kind: VisualRowKind::Normal,
                        links: Vec::new(),
                        link_spans: Vec::new(),
                        plain_text: header_label,
                    });

                    if let Some(diagram_lines) = rendered_mermaid {
                        for (offset, dline) in diagram_lines.into_iter().enumerate() {
                            let plain = line_plain_text(&dline);
                            rows.push(VisualRow {
                                line: highlight_search(dline, query_lower.as_deref(), theme),
                                source_line: src_line + offset + 1,
                                block_index: block_idx,
                                kind: VisualRowKind::Normal,
                                links: Vec::new(),
                                link_spans: Vec::new(),
                                plain_text: plain,
                            });
                        }
                    } else {
                        let cache_key = (block_idx, theme.name.to_string());
                        let highlighted = code_cache
                            .entry(cache_key)
                            .or_insert_with(|| highlight_code(code, lang.as_deref(), theme))
                            .clone();
                        let num_w = highlighted.len().max(1).to_string().len();
                        let cont_indent = if show_code_line_numbers {
                            format!("│ {} │ ", " ".repeat(num_w))
                        } else {
                            "│ ".to_string()
                        };
                        for (offset, mut code_line) in highlighted.into_iter().enumerate() {
                            if show_code_line_numbers
                                && let Some(first) = code_line.spans.first_mut()
                                && first.content == "│ "
                            {
                                first.content = format!("│ {:>num_w$} │ ", offset + 1).into();
                            }
                            let lines = if wrap_lines {
                                wrap_styled_line(code_line.spans, max_w, &cont_indent)
                            } else {
                                vec![code_line]
                            };
                            for (widx, mut wline) in lines.into_iter().enumerate() {
                                if widx > 0
                                    && let Some(first) = wline.spans.first_mut()
                                {
                                    first.style =
                                        Style::default().fg(theme.muted).bg(theme.code_bg);
                                }
                                let plain = line_plain_text(&wline);
                                rows.push(VisualRow {
                                    line: highlight_search(wline, query_lower.as_deref(), theme),
                                    source_line: src_line + offset + 1,
                                    block_index: block_idx,
                                    kind: VisualRowKind::Normal,
                                    links: Vec::new(),
                                    link_spans: Vec::new(),
                                    plain_text: plain,
                                });
                            }
                        }
                    }
                    let footer = "└".to_string() + &"─".repeat(max_w.saturating_sub(2));
                    rows.push(VisualRow {
                        line: Line::from(Span::styled(
                            footer,
                            Style::default().fg(theme.muted).bg(theme.code_bg),
                        )),
                        source_line: src_line,
                        block_index: block_idx,
                        kind: VisualRowKind::Normal,
                        links: Vec::new(),
                        link_spans: Vec::new(),
                        plain_text: String::new(),
                    });
                }
                DocBlock::Blockquote { callout, lines, .. } => {
                    let bar_color = callout.map(|c| c.color(theme)).unwrap_or(theme.quote);
                    let tint_bg = callout.map(|_| theme.callout_tint(bar_color));
                    if let Some(kind) = callout {
                        let header = format!("▌ {} {}", kind.icon(), kind.label());
                        let mut style = Style::default().fg(bar_color).add_modifier(Modifier::BOLD);
                        if let Some(bg) = tint_bg {
                            style = style.bg(bg);
                        }
                        rows.push(VisualRow {
                            line: Line::from(Span::styled(header.clone(), style)),
                            source_line: src_line,
                            block_index: block_idx,
                            kind: VisualRowKind::Normal,
                            links: Vec::new(),
                            link_spans: Vec::new(),
                            plain_text: header,
                        });
                    }
                    for (idx, qruns) in lines.iter().enumerate() {
                        let qline_lints: &[(usize, usize, bool)] = lint_ranges
                            .get(&(src_line + idx))
                            .map(Vec::as_slice)
                            .unwrap_or(&[]);
                        let (mut line, _plain, links, raw_link_spans) =
                            runs_to_line_with_spans(qruns, theme, qline_lints, "");
                        let mut bar_style = Style::default().fg(bar_color);
                        if let Some(bg) = tint_bg {
                            bar_style = bar_style.bg(bg);
                        }
                        line.spans.insert(0, Span::styled("▌ ", bar_style));
                        for sp in line.spans.iter_mut().skip(1) {
                            if sp.style.fg.is_none() || sp.style.fg == Some(theme.fg) {
                                sp.style = sp.style.fg(theme.quote).add_modifier(Modifier::ITALIC);
                            }
                            if let Some(bg) = tint_bg
                                && sp.style.bg.is_none()
                            {
                                sp.style = sp.style.bg(bg);
                            }
                        }
                        let wrapped = wrap_styled_line(line.spans, max_w, "▌ ");
                        let mut span_cursor = 0usize;
                        for (widx, mut wline) in wrapped.into_iter().enumerate() {
                            if let Some(bg) = tint_bg
                                && widx > 0
                                && let Some(first) = wline.spans.first_mut()
                            {
                                first.style = first.style.fg(bar_color).bg(bg);
                            }
                            let plain = line_plain_text(&wline);
                            let row_link_spans = extract_link_spans_for_wrapped(
                                &wline,
                                theme,
                                &raw_link_spans,
                                &mut span_cursor,
                            );
                            let row_links: Vec<String> = if row_link_spans.is_empty() {
                                Vec::new()
                            } else {
                                row_link_spans.iter().map(|l| l.target.clone()).collect()
                            };
                            let _ = &links;
                            rows.push(VisualRow {
                                line: highlight_search(wline, query_lower.as_deref(), theme),
                                source_line: src_line + idx,
                                block_index: block_idx,
                                kind: VisualRowKind::Normal,
                                links: row_links,
                                link_spans: row_link_spans,
                                plain_text: plain,
                            });
                        }
                    }
                }
                DocBlock::Table {
                    alignments,
                    header,
                    rows: trows,
                    header_runs,
                    rows_runs,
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

                    let format_row_styled = |cells: &[String],
                                             cell_runs: &[Vec<StyledRun>],
                                             base_style: Style|
                     -> (
                        Line<'static>,
                        String,
                        Vec<String>,
                        Vec<LinkSpan>,
                    ) {
                        let mut spans = vec![Span::styled("│", Style::default().fg(theme.border))];
                        let mut plain = String::from("│");
                        let mut links = Vec::new();
                        let mut link_spans = Vec::new();
                        let mut col = 1usize;

                        for (i, w) in widths.iter().enumerate() {
                            let val = cells.get(i).map(String::as_str).unwrap_or("");
                            let val_w = val.chars().count();
                            let pad = w.saturating_sub(val_w);
                            let align = alignments.get(i).copied().unwrap_or(Alignment::None);
                            let (left_pad, right_pad) = match align {
                                Alignment::Right => (pad, 0),
                                Alignment::Center => (pad / 2, pad - pad / 2),
                                Alignment::Left | Alignment::None => (0, pad),
                            };

                            let lead = " ".repeat(1 + left_pad);
                            spans.push(Span::styled(lead.clone(), base_style));
                            plain.push_str(&lead);
                            col += 1 + left_pad;

                            if let Some(runs) = cell_runs.get(i) {
                                let expanded = expand_inline_links(runs);
                                for run in expanded {
                                    let len = run.text.chars().count();
                                    let style = if let Some(ref url) = run.link {
                                        if !links.contains(url) {
                                            links.push(url.clone());
                                        }
                                        link_spans.push(LinkSpan {
                                            start_col: col,
                                            end_col: col + len,
                                            target: url.clone(),
                                        });
                                        base_style.fg(theme.link).add_modifier(Modifier::UNDERLINED)
                                    } else {
                                        base_style
                                    };
                                    plain.push_str(&run.text);
                                    spans.push(Span::styled(run.text, style));
                                    col += len;
                                }
                            } else {
                                plain.push_str(val);
                                spans.push(Span::styled(val.to_string(), base_style));
                                col += val_w;
                            }

                            let trail = format!("{} │", " ".repeat(right_pad));
                            let trail_w = right_pad + 2;
                            plain.push_str(&trail);
                            spans.push(Span::styled(" ".repeat(right_pad + 1), base_style));
                            spans.push(Span::styled("│", Style::default().fg(theme.border)));
                            col += trail_w;
                        }
                        (Line::from(spans), plain, links, link_spans)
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
                        link_spans: Vec::new(),
                        plain_text: String::new(),
                    });
                    if !header.is_empty() {
                        let hstyle = Style::default()
                            .fg(theme.accent)
                            .add_modifier(Modifier::BOLD);
                        let (hline, hplain, hlinks, hlink_spans) =
                            format_row_styled(header, header_runs, hstyle);
                        rows.push(VisualRow {
                            line: highlight_search(hline, query_lower.as_deref(), theme),
                            source_line: src_line,
                            block_index: block_idx,
                            kind: VisualRowKind::Normal,
                            links: hlinks,
                            link_spans: hlink_spans,
                            plain_text: hplain,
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
                            link_spans: Vec::new(),
                            plain_text: String::new(),
                        });
                    }
                    for (ridx, r) in trows.iter().enumerate() {
                        let rruns = rows_runs.get(ridx).map(Vec::as_slice).unwrap_or(&[]);
                        let (rline, rplain, rlinks, rlink_spans) =
                            format_row_styled(r, rruns, Style::default().fg(theme.fg));
                        rows.push(VisualRow {
                            line: highlight_search(rline, query_lower.as_deref(), theme),
                            source_line: src_line + ridx + 1,
                            block_index: block_idx,
                            kind: VisualRowKind::Normal,
                            links: rlinks,
                            link_spans: rlink_spans,
                            plain_text: rplain,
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
                        link_spans: Vec::new(),
                        plain_text: String::new(),
                    });
                }
                DocBlock::Image {
                    alt,
                    url,
                    local_path,
                    ..
                } => {
                    let can_render =
                        images_enabled && local_path.as_ref().is_some_and(|p| p.is_file());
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
                                link_spans: Vec::new(),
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
                            link_spans: vec![LinkSpan {
                                start_col: 0,
                                end_col: placeholder.chars().count(),
                                target: url.clone(),
                            }],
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
                        link_spans: Vec::new(),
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
                        link_spans: Vec::new(),
                        plain_text: String::new(),
                    });
                }
            }
        }

        rows
    }
}

pub(super) fn line_plain_text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

/// Split inline runs to turn `[[wikilinks]]` and bare `http(s)://` URLs into clickable link runs.
pub fn expand_inline_links(runs: &[StyledRun]) -> Vec<StyledRun> {
    // Merge adjacent plain runs with identical style because pulldown-cmark splits on punctuation (e.g. `[`).
    let mut merged: Vec<StyledRun> = Vec::with_capacity(runs.len());
    for run in runs {
        if let Some(prev) = merged.last_mut()
            && !prev.code
            && !run.code
            && prev.link.is_none()
            && run.link.is_none()
            && prev.bold == run.bold
            && prev.italic == run.italic
            && prev.strikethrough == run.strikethrough
        {
            prev.text.push_str(&run.text);
            continue;
        }
        merged.push(run.clone());
    }

    let mut out = Vec::with_capacity(merged.len());
    for run in &merged {
        if run.code || run.link.is_some() {
            out.push(run.clone());
            continue;
        }
        let text = run.text.as_str();
        let mut idx = 0usize;
        while idx < text.len() {
            let rest = &text[idx..];
            // Find next candidate: `[[`, `https://`, or `http://`
            let wiki_pos = rest.find("[[");
            let https_pos = rest.find("https://");
            let http_pos = rest.find("http://");
            let url_pos = match (https_pos, http_pos) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };

            let next = match (wiki_pos, url_pos) {
                (Some(w), Some(u)) if w <= u => Some((w, true)),
                (Some(_), Some(u)) => Some((u, false)),
                (Some(w), None) => Some((w, true)),
                (None, Some(u)) => Some((u, false)),
                (None, None) => None,
            };

            let Some((rel, is_wiki)) = next else {
                out.push(StyledRun {
                    text: rest.to_string(),
                    ..run.clone()
                });
                break;
            };

            if rel > 0 {
                out.push(StyledRun {
                    text: rest[..rel].to_string(),
                    ..run.clone()
                });
            }

            let after = &rest[rel..];
            if is_wiki {
                if let Some(close) = after[2..].find("]]") {
                    let inner = &after[2..2 + close];
                    let (target_raw, display) = match inner.split_once('|') {
                        Some((t, alias)) => (t.trim(), alias.trim()),
                        None => (inner.trim(), inner.trim()),
                    };
                    if !target_raw.is_empty() {
                        out.push(StyledRun {
                            text: display.to_string(),
                            link: Some(format!("wikilink:{target_raw}")),
                            ..run.clone()
                        });
                        idx += rel + 2 + close + 2;
                        continue;
                    }
                }
                // Unclosed `[[`: emit literally and continue past it.
                out.push(StyledRun {
                    text: "[[".to_string(),
                    ..run.clone()
                });
                idx += rel + 2;
            } else {
                let raw_end = after
                    .find(|c: char| c.is_whitespace() || matches!(c, ')' | ']' | '>' | '"' | '\''))
                    .unwrap_or(after.len());
                let mut url = &after[..raw_end];
                // Trim trailing sentence punctuation commonly attached to bare URLs.
                while let Some(last) = url.chars().last() {
                    if matches!(last, '.' | ',' | ';' | ':' | '!' | '?') {
                        url = &url[..url.len() - last.len_utf8()];
                    } else {
                        break;
                    }
                }
                if url.len() > 8 {
                    out.push(StyledRun {
                        text: url.to_string(),
                        link: Some(url.to_string()),
                        ..run.clone()
                    });
                    idx += rel + url.len();
                } else {
                    out.push(StyledRun {
                        text: after[..raw_end.max(1)].to_string(),
                        ..run.clone()
                    });
                    idx += rel + raw_end.max(1);
                }
            }
        }
    }
    out
}

/// Split inline runs at word-level Harper diagnostic boundaries so only flagged words
/// receive red (`lint_error`) or amber (`lint_warn`) underlines.
pub(super) fn runs_to_line_with_spans(
    runs: &[StyledRun],
    theme: &Theme,
    line_lints: &[(usize, usize, bool)],
    prefix: &str,
) -> (Line<'static>, String, Vec<String>, Vec<String>) {
    let expanded = expand_inline_links(runs);
    let mut spans = Vec::new();
    let mut plain = String::from(prefix);
    let mut links = Vec::new();
    let mut ordered_link_targets = Vec::new();

    if !prefix.is_empty() {
        spans.push(Span::styled(
            prefix.to_string(),
            Style::default().fg(theme.fg),
        ));
    }

    let mut char_cursor = prefix.chars().count();
    for run in &expanded {
        let mut base_style = Style::default().fg(theme.fg);
        if run.bold {
            base_style = base_style.add_modifier(Modifier::BOLD);
        }
        if run.italic {
            base_style = base_style.add_modifier(Modifier::ITALIC);
        }
        if run.strikethrough {
            base_style = base_style.add_modifier(Modifier::CROSSED_OUT);
        }
        if run.code {
            base_style = base_style.fg(theme.code_fg).bg(theme.code_bg);
        }
        if let Some(ref url) = run.link {
            base_style = base_style.fg(theme.link).add_modifier(Modifier::UNDERLINED);
            if !links.contains(url) {
                links.push(url.clone());
            }
            ordered_link_targets.push(url.clone());
        }

        plain.push_str(&run.text);
        let run_len = run.text.chars().count();
        let run_start = char_cursor;
        let run_end = char_cursor + run_len;
        char_cursor = run_end;

        if line_lints.is_empty() || run_len == 0 {
            spans.push(Span::styled(run.text.clone(), base_style));
            continue;
        }

        // Check if any diagnostic overlaps this run.
        let has_overlap = line_lints
            .iter()
            .any(|&(s, e, _)| s < run_end && e > run_start);
        if !has_overlap {
            spans.push(Span::styled(run.text.clone(), base_style));
            continue;
        }

        // Group contiguous characters sharing the same underline color.
        let mut seg = String::new();
        let mut seg_lint: Option<Color> = None;
        let mut has_seg = false;
        for (idx, ch) in run.text.chars().enumerate() {
            let abs = run_start + idx;
            let mut ch_lint: Option<Color> = None;
            for &(s, e, is_err) in line_lints {
                if abs >= s && abs < e {
                    if is_err {
                        ch_lint = Some(theme.lint_error);
                        break;
                    } else if ch_lint.is_none() {
                        ch_lint = Some(theme.lint_warn);
                    }
                }
            }
            if has_seg && ch_lint != seg_lint {
                let mut st = base_style;
                if let Some(lc) = seg_lint {
                    st = st.underline_color(lc).add_modifier(Modifier::UNDERLINED);
                }
                spans.push(Span::styled(std::mem::take(&mut seg), st));
            }
            seg.push(ch);
            seg_lint = ch_lint;
            has_seg = true;
        }
        if !seg.is_empty() {
            let mut st = base_style;
            if let Some(lc) = seg_lint {
                st = st.underline_color(lc).add_modifier(Modifier::UNDERLINED);
            }
            spans.push(Span::styled(seg, st));
        }
    }

    (Line::from(spans), plain, links, ordered_link_targets)
}

/// Extract column-accurate `LinkSpan`s from a wrapped `Line` by grouping contiguous link-styled spans.
pub(super) fn extract_link_spans_for_wrapped(
    line: &Line<'_>,
    theme: &Theme,
    ordered_targets: &[String],
    cursor: &mut usize,
) -> Vec<LinkSpan> {
    if ordered_targets.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut col = 0usize;
    let mut active_start: Option<usize> = None;
    let mut active_end = 0usize;
    for sp in &line.spans {
        let len = sp.content.chars().count();
        let is_link =
            sp.style.fg == Some(theme.link) && sp.style.add_modifier.contains(Modifier::UNDERLINED);
        if is_link && len > 0 {
            if active_start.is_none() {
                active_start = Some(col);
            }
            active_end = col + len;
        } else if let Some(s) = active_start.take() {
            let target = ordered_targets
                .get(*cursor)
                .or_else(|| ordered_targets.last())
                .cloned();
            if let Some(t) = target {
                out.push(LinkSpan {
                    start_col: s,
                    end_col: active_end,
                    target: t,
                });
                if *cursor + 1 < ordered_targets.len() {
                    *cursor += 1;
                }
            }
        }
        col += len;
    }
    if let Some(s) = active_start {
        let target = ordered_targets
            .get(*cursor)
            .or_else(|| ordered_targets.last())
            .cloned();
        if let Some(t) = target {
            out.push(LinkSpan {
                start_col: s,
                end_col: active_end,
                target: t,
            });
            if *cursor + 1 < ordered_targets.len() {
                *cursor += 1;
            }
        }
    }
    out
}

/// Word-wrap styled spans to `max_width` columns while preserving inline styles and
/// prepending `continuation_indent` on wrapped lines.
pub(super) fn wrap_styled_line(
    spans: Vec<Span<'static>>,
    max_width: usize,
    continuation_indent: &str,
) -> Vec<Line<'static>> {
    let width = max_width.max(12);
    let cont_w = continuation_indent.chars().count();
    let total_chars: usize = spans.iter().map(|s| s.content.chars().count()).sum();
    if total_chars <= width {
        return vec![Line::from(spans)];
    }

    // Tokenize into alternating word/whitespace chunks keeping original styles.
    let mut tokens: Vec<(String, Style, bool)> = Vec::new();
    for sp in spans {
        let style = sp.style;
        let mut buf = String::new();
        let mut is_ws: Option<bool> = None;
        for ch in sp.content.chars() {
            let ws = ch.is_whitespace();
            if is_ws.is_some() && is_ws != Some(ws) {
                tokens.push((std::mem::take(&mut buf), style, is_ws.unwrap_or(false)));
            }
            buf.push(ch);
            is_ws = Some(ws);
        }
        if !buf.is_empty() {
            tokens.push((buf, style, is_ws.unwrap_or(false)));
        }
    }

    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut cur: Vec<Span<'static>> = Vec::new();
    let mut cur_w = 0usize;

    for (tok, style, is_ws) in tokens {
        let tok_w = tok.chars().count();
        if cur_w > 0 && cur_w + tok_w > width {
            // Avoid trailing whitespace at end of wrapped line.
            if let Some(last) = cur.last()
                && last.content.chars().all(char::is_whitespace)
            {
                cur.pop();
            }
            lines.push(Line::from(std::mem::take(&mut cur)));
            cur_w = 0;
            if !continuation_indent.is_empty() {
                cur.push(Span::raw(continuation_indent.to_string()));
                cur_w = cont_w;
            }
            if is_ws {
                continue;
            }
        }
        // Hard-break a single token wider than the available width.
        if cur_w == cont_w && tok_w > width.saturating_sub(cont_w) && !is_ws {
            let avail = width.saturating_sub(cur_w).max(1);
            let mut chunk = String::new();
            let mut chunk_w = 0usize;
            for ch in tok.chars() {
                if chunk_w >= avail {
                    cur.push(Span::styled(std::mem::take(&mut chunk), style));
                    lines.push(Line::from(std::mem::take(&mut cur)));
                    cur_w = 0;
                    if !continuation_indent.is_empty() {
                        cur.push(Span::raw(continuation_indent.to_string()));
                        cur_w = cont_w;
                    }
                    chunk_w = 0;
                }
                chunk.push(ch);
                chunk_w += 1;
            }
            if !chunk.is_empty() {
                cur.push(Span::styled(chunk, style));
                cur_w += chunk_w;
            }
        } else {
            cur.push(Span::styled(tok, style));
            cur_w += tok_w;
        }
    }

    if !cur.is_empty() {
        lines.push(Line::from(cur));
    }
    if lines.is_empty() {
        lines.push(Line::from(""));
    }
    lines
}

pub(super) fn highlight_code(code: &str, lang: Option<&str>, theme: &Theme) -> Vec<Line<'static>> {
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

pub(super) fn highlight_search(
    line: Line<'static>,
    query_lower: Option<&str>,
    theme: &Theme,
) -> Line<'static> {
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
