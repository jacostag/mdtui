use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Scrollbar,
    ScrollbarOrientation, ScrollbarState,
};
use ratatui_image::StatefulImage;

use crate::app::{App, LayoutRects, Overlay, Pane};
use crate::kitty::Osc66Overlay;
use crate::markdown::VisualRowKind;
use crate::search;
use crate::theme::Theme;

/// Render the entire Mdtui frame and return queued Kitty OSC 66 heading overlays
/// to be flushed immediately after `terminal.draw()` completes.
pub fn render(frame: &mut Frame<'_>, app: &mut App) -> Vec<Osc66Overlay> {
    let area = frame.area();
    app.layout_rects = LayoutRects::default();

    // Base background
    frame.render_widget(
        Block::default().style(Style::default().bg(app.theme.bg)),
        area,
    );

    let root_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(area);

    let main_area = root_chunks[0];
    let status_area = root_chunks[1];

    // Dynamic horizontal split: [sidebar] | viewer | [outline]
    let mut constraints = Vec::new();
    let sidebar_idx = if app.sidebar_open {
        constraints.push(Constraint::Length(app.config.sidebar_width.min(44)));
        Some(constraints.len() - 1)
    } else {
        None
    };
    let viewer_idx = constraints.len();
    constraints.push(Constraint::Min(20));
    let outline_idx = if app.outline_open {
        constraints.push(Constraint::Length(app.config.outline_width.min(40)));
        Some(constraints.len() - 1)
    } else {
        None
    };

    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(constraints)
        .split(main_area);

    if let Some(i) = sidebar_idx {
        app.layout_rects.sidebar = Some(panes[i]);
        render_sidebar(frame, panes[i], app);
    }

    let viewer_area = panes[viewer_idx];
    app.layout_rects.viewer = Some(viewer_area);
    let osc66 = render_viewer(frame, viewer_area, app);

    if let Some(i) = outline_idx {
        app.layout_rects.outline = Some(panes[i]);
        render_outline(frame, panes[i], app);
    }

    render_status_bar(frame, status_area, app);
    render_overlay(frame, area, app);

    osc66
}

fn render_sidebar(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let border_color = if app.active_pane == Pane::Sidebar {
        app.theme.border_focused
    } else {
        app.theme.border
    };

    let active_path = app.doc.as_ref().map(|d| d.path.as_path());
    let items: Vec<ListItem<'_>> = app
        .tree
        .iter()
        .map(|entry| {
            let indent = "  ".repeat(entry.depth);
            let icon = if entry.is_dir {
                if app.expanded_dirs.contains(&entry.path) {
                    "▾ "
                } else {
                    "▸ "
                }
            } else {
                "  "
            };
            let is_active = active_path.is_some_and(|p| p == entry.path);
            let fg = if is_active {
                app.theme.accent
            } else if entry.is_dir {
                app.theme.headings[4]
            } else {
                app.theme.fg
            };
            let mut style = Style::default().fg(fg);
            if is_active || entry.is_dir {
                style = style.add_modifier(Modifier::BOLD);
            }
            ListItem::new(Line::from(Span::styled(
                format!("{indent}{icon}{}", entry.name),
                style,
            )))
        })
        .collect();

    let mut state = ListState::default();
    if !app.tree.is_empty() {
        state.select(Some(app.tree_selected.min(app.tree.len() - 1)));
    }

    let title = if app.config.show_dotfiles {
        " Files (.*) "
    } else {
        " Files "
    };

    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(border_color))
                .style(Style::default().bg(app.theme.bg))
                .title(Span::styled(title, Style::default().fg(app.theme.accent))),
        )
        .highlight_style(
            Style::default()
                .bg(app.theme.selection_bg)
                .fg(app.theme.selection_fg)
                .add_modifier(Modifier::BOLD),
        );

    frame.render_stateful_widget(list, area, &mut state);
}

fn render_outline(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let border_color = if app.active_pane == Pane::Outline {
        app.theme.border_focused
    } else {
        app.theme.border
    };

    let items: Vec<ListItem<'_>> = app
        .doc
        .as_ref()
        .map(|doc| {
            doc.headings
                .iter()
                .map(|h| {
                    let indent = "  ".repeat(h.level.saturating_sub(1) as usize);
                    let color = app.theme.heading_color(h.level);
                    ListItem::new(Line::from(Span::styled(
                        format!("{indent}{}", h.text),
                        Style::default().fg(color),
                    )))
                })
                .collect()
        })
        .unwrap_or_default();

    let mut state = ListState::default();
    if !items.is_empty() {
        state.select(Some(app.outline_selected.min(items.len() - 1)));
    }

    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(border_color))
                .style(Style::default().bg(app.theme.bg))
                .title(Span::styled(
                    " Outline ",
                    Style::default().fg(app.theme.accent),
                )),
        )
        .highlight_style(
            Style::default()
                .bg(app.theme.selection_bg)
                .fg(app.theme.selection_fg)
                .add_modifier(Modifier::BOLD),
        );

    frame.render_stateful_widget(list, area, &mut state);
}

fn render_viewer(frame: &mut Frame<'_>, area: Rect, app: &mut App) -> Vec<Osc66Overlay> {
    let border_color = if app.active_pane == Pane::Viewer {
        app.theme.border_focused
    } else {
        app.theme.border
    };

    let title = app
        .doc
        .as_ref()
        .map(|d| format!(" {} ", search::relative_display(&app.root, &d.path)))
        .unwrap_or_else(|| " Mdtui ".to_string());

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(app.theme.bg))
        .title(Span::styled(
            title,
            Style::default()
                .fg(app.theme.accent)
                .add_modifier(Modifier::BOLD),
        ));

    let raw_inner = block.inner(area);
    frame.render_widget(block, area);

    if raw_inner.width == 0 || raw_inner.height == 0 {
        return Vec::new();
    }

    if app.doc.is_none() {
        render_welcome_card(frame, raw_inner, &app.theme);
        return Vec::new();
    }

    // Reserve 2 columns for active-row gutter (`▍ `), apply reading padding & optional max width.
    let inner = centered_reading_area(
        raw_inner,
        app.config.reading_padding,
        app.config.max_reading_width,
    );
    app.layout_rects.viewer_inner = Some(inner);

    let gutter_w: u16 = if inner.width > 6 { 2 } else { 0 };
    let content_w = inner.width.saturating_sub(gutter_w).max(16);
    app.update_viewport(content_w, inner.height);

    let visible_count = inner.height as usize;
    let start = app.scroll.min(app.visual_rows.len());
    let end = (start + visible_count).min(app.visual_rows.len());

    let mut osc66_overlays = Vec::new();
    let mut image_draws: Vec<(Rect, std::path::PathBuf)> = Vec::new();
    let show_modal = !matches!(app.overlay, Overlay::None);

    let cursor_cfg = &app.config.cursor;
    let active_bg = if cursor_cfg.highlight_line {
        Some(
            cursor_cfg
                .highlight_color
                .as_deref()
                .and_then(crate::theme::parse_hex)
                .unwrap_or(app.theme.selection_bg),
        )
    } else {
        None
    };
    let mut cursor_pos: Option<(u16, u16)> = None;

    let mut visible_lines: Vec<Line<'static>> = Vec::with_capacity(visible_count);
    let selection_range = if app.active_pane == Pane::Viewer {
        app.visual_selection_range()
    } else {
        None
    };
    for (idx, row) in app.visual_rows[start..end].iter().enumerate() {
        let abs_idx = start + idx;
        let screen_row = inner.y + idx as u16;
        let is_active = abs_idx == app.active_row && app.active_pane == Pane::Viewer;
        let in_selection = selection_range.is_some_and(|(s, e)| abs_idx >= s && abs_idx <= e);
        let row_bg = if in_selection {
            Some(app.theme.selection_bg)
        } else if is_active {
            active_bg
        } else {
            None
        };
        let gutter_style = match row_bg {
            Some(bg) => Style::default().fg(app.theme.accent).bg(bg),
            None => Style::default().fg(app.theme.accent),
        };
        let gutter_span = if gutter_w == 2 {
            match row.kind {
                VisualRowKind::HeadingPad | VisualRowKind::ImagePlaceholder { .. } => {
                    match row_bg {
                        Some(bg) => Span::styled("  ", Style::default().bg(bg)),
                        None => Span::raw("  "),
                    }
                }
                _ if in_selection => Span::styled("▌ ", gutter_style),
                _ if is_active && cursor_cfg.show_indicator => Span::styled("▍ ", gutter_style),
                _ => match row_bg {
                    Some(bg) => Span::styled("  ", Style::default().bg(bg)),
                    None => Span::raw("  "),
                },
            }
        } else {
            Span::raw("")
        };

        if is_active && cursor_cfg.show_cursor && !show_modal {
            cursor_pos = Some((inner.x + gutter_w, screen_row));
        }

        let row_has_active_hint = app.link_hints_active
            && app.link_hints.iter().any(|h| {
                h.row_index == abs_idx
                    && (app.link_hint_input.is_empty() || h.label.starts_with(&app.link_hint_input))
            });

        match &row.kind {
            VisualRowKind::Heading {
                level, text, scale, ..
            } if !show_modal
                && !row_has_active_hint
                && app.kitty.text_sizing
                && scale.scale > 1 =>
            {
                // Leave the Ratatui cells blank on the scaled row; OSC 66 draws on top.
                osc66_overlays.push(Osc66Overlay {
                    col: inner.x + gutter_w,
                    row: screen_row,
                    max_cols: content_w,
                    text: text.clone(),
                    scale: *scale,
                    fg: app.theme.heading_color(*level),
                    bg: row_bg.unwrap_or(app.theme.bg),
                    bold: true,
                });
                let mut line = Line::from(gutter_span);
                if let Some(bg) = row_bg {
                    line = line.style(Style::default().bg(bg));
                }
                visible_lines.push(line);
            }
            VisualRowKind::ImagePlaceholder {
                path: Some(img_path),
                height_rows,
                row_offset: 0,
                ..
            } if !show_modal && app.kitty.images => {
                let avail = (inner.y + inner.height).saturating_sub(screen_row) as usize;
                let h = (*height_rows).min(avail) as u16;
                if h > 0 {
                    image_draws.push((
                        Rect::new(inner.x + gutter_w, screen_row, content_w, h),
                        img_path.clone(),
                    ));
                }
                visible_lines.push(Line::from(""));
            }
            _ => {
                let mut spans = Vec::with_capacity(row.line.spans.len() + 2);
                if gutter_w > 0 {
                    spans.push(gutter_span);
                }
                if let Some(bg) = row_bg {
                    let mut used = gutter_w as usize;
                    for sp in &row.line.spans {
                        used += sp.content.chars().count();
                        spans.push(Span::styled(sp.content.clone(), sp.style.bg(bg)));
                    }
                    if used < inner.width as usize {
                        spans.push(Span::styled(
                            " ".repeat(inner.width as usize - used),
                            Style::default().bg(bg),
                        ));
                    }
                    visible_lines.push(Line::from(spans).style(Style::default().bg(bg)));
                } else {
                    spans.extend(row.line.spans.iter().cloned());
                    visible_lines.push(Line::from(spans));
                }
            }
        }
    }

    let paragraph = Paragraph::new(visible_lines).style(Style::default().bg(app.theme.bg));
    frame.render_widget(paragraph, inner);
    if let Some((cx, cy)) = cursor_pos {
        frame.set_cursor_position((cx, cy));
    }

    // Subtle vertical scrollbar on the viewer's right border when content exceeds viewport.
    if app.visual_rows.len() > visible_count {
        let mut sb_state = ScrollbarState::new(app.visual_rows.len().saturating_sub(visible_count))
            .position(app.scroll);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(Some("│"))
            .thumb_symbol("┃")
            .track_style(Style::default().fg(app.theme.border))
            .thumb_style(Style::default().fg(app.theme.accent));
        frame.render_stateful_widget(scrollbar, area, &mut sb_state);
    }

    // Draw Kitty graphics images into reserved placeholder rects
    app.gif_overlays.clear();
    for (rect, path) in image_draws {
        if app.ensure_gif_animation(&path).is_some() {
            app.gif_overlays
                .push(crate::kitty::GifOverlay { rect, path });
        } else if let Some(proto) = app.ensure_image_protocol(&path) {
            let widget = StatefulImage::default();
            frame.render_stateful_widget(widget, rect, proto);
        }
    }

    // Overlay link hint badges (`fl`) directly on top of visible link targets.
    if app.link_hints_active && !show_modal {
        for hint in &app.link_hints {
            if !app.link_hint_input.is_empty() && !hint.label.starts_with(&app.link_hint_input) {
                continue;
            }
            if hint.row_index < start || hint.row_index >= end {
                continue;
            }
            let screen_y = inner.y + (hint.row_index - start) as u16;
            let screen_x = (inner.x + gutter_w).saturating_add(hint.col as u16);
            let badge_w = hint.label.chars().count() as u16;
            if screen_x + badge_w <= inner.x + inner.width && screen_y < inner.y + inner.height {
                let badge_rect = Rect::new(screen_x, screen_y, badge_w, 1);
                let mut spans = Vec::new();
                if !app.link_hint_input.is_empty() && hint.label.len() > app.link_hint_input.len() {
                    let (matched, rest) = hint.label.split_at(app.link_hint_input.len());
                    spans.push(Span::styled(
                        matched.to_string(),
                        Style::default()
                            .bg(app.theme.warning)
                            .fg(app.theme.bg)
                            .add_modifier(Modifier::BOLD),
                    ));
                    spans.push(Span::styled(
                        rest.to_string(),
                        Style::default()
                            .bg(app.theme.accent)
                            .fg(app.theme.bg)
                            .add_modifier(Modifier::BOLD),
                    ));
                } else {
                    spans.push(Span::styled(
                        hint.label.clone(),
                        Style::default()
                            .bg(app.theme.accent)
                            .fg(app.theme.bg)
                            .add_modifier(Modifier::BOLD),
                    ));
                }
                frame.render_widget(Paragraph::new(Line::from(spans)), badge_rect);
            }
        }
    }

    osc66_overlays
}

fn render_welcome_card(frame: &mut Frame<'_>, inner: Rect, theme: &Theme) {
    let card = Rect::new(
        inner.x + inner.width.saturating_sub(54) / 2,
        inner.y + inner.height.saturating_sub(11) / 2,
        inner.width.min(54),
        inner.height.min(11),
    );
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            "Mdtui",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            "No Markdown file selected.",
            Style::default().fg(theme.muted),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled(
                "ff",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" find files   ", Style::default().fg(theme.fg)),
            Span::styled(
                "fg",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" live grep", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled(
                "Ctrl+b",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" sidebar   ", Style::default().fg(theme.fg)),
            Span::styled(
                "?",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" shortcuts", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled(
                "SPC t",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" themes     ", Style::default().fg(theme.fg)),
            Span::styled(
                "q",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" quit", Style::default().fg(theme.fg)),
        ]),
    ];
    let p = Paragraph::new(lines).alignment(Alignment::Center).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(theme.border))
            .style(Style::default().bg(theme.bg_alt)),
    );
    frame.render_widget(p, card);
}

fn render_status_bar(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let theme = &app.theme;
    let base_style = Style::default().bg(theme.status_bg).fg(theme.status_fg);

    let build_segment = |token: &str, max_msg_w: usize| -> Option<Vec<Span<'static>>> {
        match token.trim().to_ascii_lowercase().as_str() {
            "theme" => Some(vec![Span::styled(
                format!(" {} ", theme.display_name),
                Style::default()
                    .bg(theme.accent)
                    .fg(theme.bg)
                    .add_modifier(Modifier::BOLD),
            )]),
            "stats" => {
                let stats_seg = app
                    .doc
                    .as_ref()
                    .map(|d| format!(" {}w · {}m ", d.word_count, d.read_time_minutes))
                    .unwrap_or_else(|| " 0w ".to_string());
                Some(vec![Span::styled(stats_seg, base_style.fg(theme.fg))])
            }
            "file" => {
                let name = app
                    .doc
                    .as_ref()
                    .map(|d| search::relative_display(&app.root, &d.path))
                    .unwrap_or_else(|| "no file".to_string());
                Some(vec![Span::styled(
                    format!(" {name} "),
                    base_style.fg(theme.fg),
                )])
            }
            "kitty" => {
                let kitty_badge = match (app.kitty.text_sizing, app.kitty.images) {
                    (true, true) => "OSC66+IMG",
                    (true, false) => "OSC66",
                    (false, true) => "IMG",
                    (false, false) => "TXT",
                };
                Some(vec![Span::styled(
                    format!(" {kitty_badge} "),
                    base_style.fg(theme.muted),
                )])
            }
            "harper" => {
                let mut err_count = 0usize;
                let mut warn_count = 0usize;
                for d in &app.diagnostics {
                    if d.is_error {
                        err_count += 1;
                    } else {
                        warn_count += 1;
                    }
                }
                if app.harper_loading {
                    Some(vec![Span::styled(
                        " harper… ".to_string(),
                        base_style.fg(theme.muted),
                    )])
                } else if app.harper_enabled {
                    if err_count == 0 && warn_count == 0 {
                        Some(vec![Span::styled(
                            " harper:✓ ".to_string(),
                            base_style.fg(theme.task_done),
                        )])
                    } else {
                        let mut v = vec![Span::styled(" ".to_string(), base_style)];
                        if err_count > 0 {
                            v.push(Span::styled(
                                format!("●{err_count}"),
                                base_style.fg(theme.lint_error).add_modifier(Modifier::BOLD),
                            ));
                            if warn_count > 0 {
                                v.push(Span::styled(" ".to_string(), base_style));
                            }
                        }
                        if warn_count > 0 {
                            v.push(Span::styled(
                                format!("▲{warn_count}"),
                                base_style.fg(theme.lint_warn).add_modifier(Modifier::BOLD),
                            ));
                        }
                        v.push(Span::styled(" ".to_string(), base_style));
                        Some(v)
                    }
                } else {
                    Some(vec![Span::styled(
                        " harper:off ".to_string(),
                        base_style.fg(theme.muted),
                    )])
                }
            }
            "position" => Some(vec![Span::styled(
                format!(
                    " {}% · L{}/{} ",
                    app.scroll_percent(),
                    app.current_source_line(),
                    app.total_source_lines()
                ),
                base_style.fg(theme.accent).add_modifier(Modifier::BOLD),
            )]),
            "percent" => Some(vec![Span::styled(
                format!(" {}% ", app.scroll_percent()),
                base_style.fg(theme.accent).add_modifier(Modifier::BOLD),
            )]),
            "line" => Some(vec![Span::styled(
                format!(" L{} ", app.current_source_line()),
                base_style.fg(theme.accent).add_modifier(Modifier::BOLD),
            )]),
            "total_lines" => Some(vec![Span::styled(
                format!(" {}L ", app.total_source_lines()),
                base_style.fg(theme.muted),
            )]),
            "line_total" => Some(vec![Span::styled(
                format!(
                    " L{}/{} ",
                    app.current_source_line(),
                    app.total_source_lines()
                ),
                base_style.fg(theme.accent).add_modifier(Modifier::BOLD),
            )]),
            "message" => {
                let msg = truncate_to_width(&app.status_message, max_msg_w);
                Some(vec![Span::styled(format!(" {msg}"), base_style)])
            }
            _ => None,
        }
    };

    let join_segments =
        |tokens: &[String], max_msg_w: usize, show_pending: bool| -> Vec<Span<'static>> {
            let mut out: Vec<Span<'static>> = Vec::new();
            for token in tokens {
                let Some(seg) = build_segment(token, max_msg_w) else {
                    continue;
                };
                if !out.is_empty() && token.trim() != "theme" {
                    out.push(Span::styled("│", base_style.fg(theme.border)));
                }
                out.extend(seg);
            }
            if show_pending && let Some(c) = app.pending_key {
                out.push(Span::styled(
                    format!(" [{c}]"),
                    base_style.fg(theme.accent).add_modifier(Modifier::BOLD),
                ));
            }
            out
        };

    let right_spans = join_segments(&app.config.statusbar.right, 24, false);
    let right_w: usize = right_spans.iter().map(|s| s.content.chars().count()).sum();

    // Measure non-message left segments to compute remaining budget for truncatable `message`.
    let fixed_left_spans = join_segments(
        &app.config
            .statusbar
            .left
            .iter()
            .filter(|t| t.trim() != "message")
            .cloned()
            .collect::<Vec<_>>(),
        0,
        true,
    );
    let fixed_left_w: usize = fixed_left_spans
        .iter()
        .map(|s| s.content.chars().count())
        .sum();
    let max_msg_w = (area.width as usize).saturating_sub(fixed_left_w + right_w + 3);

    let mut spans = join_segments(&app.config.statusbar.left, max_msg_w, true);
    let used_left: usize = spans.iter().map(|s| s.content.chars().count()).sum();
    let pad = (area.width as usize).saturating_sub(used_left + right_w);
    if pad > 0 {
        spans.push(Span::styled(" ".repeat(pad), base_style));
    }
    spans.extend(right_spans);

    frame.render_widget(Paragraph::new(Line::from(spans)).style(base_style), area);
}

fn render_overlay(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let theme = &app.theme;
    match &app.overlay {
        Overlay::None => {}
        Overlay::InFileSearch { query, .. } => {
            let popup = Rect::new(
                area.x + 2,
                area.height.saturating_sub(4),
                area.width.saturating_sub(4).min(64),
                3,
            );
            frame.render_widget(Clear, popup);
            let title = if query.trim().is_empty() {
                " Search in File ".to_string()
            } else if app.search_matches.is_empty() {
                " Search in File (no matches) ".to_string()
            } else {
                format!(
                    " Search in File ({}/{}) ",
                    app.match_cursor + 1,
                    app.search_matches.len()
                )
            };
            let p = Paragraph::new(format!("/{query}_")).block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(theme.border_focused))
                    .style(Style::default().bg(theme.bg_alt))
                    .title(title)
                    .title_bottom(
                        Line::from(Span::styled(
                            " Enter lock · Esc cancel ",
                            Style::default().fg(theme.muted),
                        ))
                        .centered(),
                    ),
            );
            frame.render_widget(p, popup);
        }
        Overlay::Search {
            mode,
            scope,
            query,
            hits,
            selected,
        } => {
            let use_split = app.config.search_preview && area.width >= 90;
            let popup = centered_rect(if use_split { 86 } else { 76 }, 68, area);
            frame.render_widget(Clear, popup);
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(3), Constraint::Min(3)])
                .split(popup);

            let input = Paragraph::new(format!("> {query}_")).block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(theme.border_focused))
                    .style(Style::default().bg(theme.bg_alt))
                    .title(format!(" {} [{}] ", mode.title(), scope.label())),
            );
            frame.render_widget(input, chunks[0]);

            let (list_area, preview_area) = if use_split {
                let split = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
                    .split(chunks[1]);
                (split[0], Some(split[1]))
            } else {
                (chunks[1], None)
            };

            let items: Vec<ListItem<'_>> = hits
                .iter()
                .map(|h| {
                    let mut spans = vec![Span::styled(
                        h.display.clone(),
                        Style::default().fg(theme.accent),
                    )];
                    if let Some(ref snip) = h.snippet {
                        spans.push(Span::styled(
                            format!("  {snip}"),
                            Style::default().fg(theme.muted),
                        ));
                    }
                    ListItem::new(Line::from(spans))
                })
                .collect();

            let mut state = ListState::default();
            if !items.is_empty() {
                state.select(Some((*selected).min(items.len() - 1)));
            }
            let list = List::new(items)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_type(BorderType::Rounded)
                        .border_style(Style::default().fg(theme.border))
                        .style(Style::default().bg(theme.bg_alt))
                        .title_bottom(
                            Line::from(Span::styled(
                                " ↑↓/C-j/k move · Enter open · Tab scope · Esc close ",
                                Style::default().fg(theme.muted),
                            ))
                            .centered(),
                        ),
                )
                .highlight_style(
                    Style::default()
                        .bg(theme.selection_bg)
                        .fg(theme.selection_fg)
                        .add_modifier(Modifier::BOLD),
                );
            frame.render_stateful_widget(list, list_area, &mut state);

            if let Some(p_area) = preview_area {
                frame.render_widget(Clear, p_area);
                let (p_title, p_lines) = match &app.search_preview_cache {
                    Some((path, _, lines)) => (
                        format!(" {} ", search::relative_display(&app.root, path)),
                        lines.clone(),
                    ),
                    None => (
                        " Preview ".to_string(),
                        vec![Line::from(Span::styled(
                            "Select a file to preview.",
                            Style::default().fg(theme.muted),
                        ))],
                    ),
                };
                let preview = Paragraph::new(p_lines).block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_type(BorderType::Rounded)
                        .border_style(Style::default().fg(theme.border))
                        .style(Style::default().bg(theme.bg))
                        .title(Span::styled(p_title, Style::default().fg(theme.muted))),
                );
                frame.render_widget(preview, p_area);
            }
        }
        Overlay::ThemePicker { themes, selected } => {
            let popup = centered_rect(44, 52, area);
            frame.render_widget(Clear, popup);
            let items: Vec<ListItem<'_>> = themes
                .iter()
                .map(|name| {
                    let t = Theme::by_name(name);
                    ListItem::new(Line::from(vec![
                        Span::styled("██ ", Style::default().fg(t.accent)),
                        Span::styled(t.display_name, Style::default().fg(theme.fg)),
                    ]))
                })
                .collect();
            let mut state = ListState::default();
            if !items.is_empty() {
                state.select(Some((*selected).min(items.len() - 1)));
            }
            let list = List::new(items)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_type(BorderType::Rounded)
                        .border_style(Style::default().fg(theme.border_focused))
                        .style(Style::default().bg(theme.bg_alt))
                        .title(" Themes ")
                        .title_bottom(
                            Line::from(Span::styled(
                                " j/k/↑↓ preview · Enter save · Esc close ",
                                Style::default().fg(theme.muted),
                            ))
                            .centered(),
                        ),
                )
                .highlight_style(
                    Style::default()
                        .bg(theme.selection_bg)
                        .fg(theme.selection_fg)
                        .add_modifier(Modifier::BOLD),
                );
            frame.render_stateful_widget(list, popup, &mut state);
        }
        Overlay::Tasks {
            filter,
            items,
            selected,
        } => {
            let popup = centered_rect(82, 74, area);
            frame.render_widget(Clear, popup);
            let visible: Vec<&crate::app::TaskEntry> =
                items.iter().filter(|t| filter.matches(t.state)).collect();
            let list_items: Vec<ListItem<'_>> = if visible.is_empty() {
                vec![ListItem::new(Line::from(Span::styled(
                    "  No matching tasks in current directory.",
                    Style::default().fg(theme.muted),
                )))]
            } else {
                visible
                    .iter()
                    .map(|t| {
                        let (badge, badge_color) = match t.state {
                            'x' => ("[✓] ", theme.task_done),
                            '?' => ("[?] ", theme.warning),
                            '/' => ("[/] ", theme.accent),
                            _ => ("[ ] ", theme.list_marker),
                        };
                        let loc = format!("  {}:{}", t.display, t.line);
                        ListItem::new(Line::from(vec![
                            Span::styled(
                                badge,
                                Style::default()
                                    .fg(badge_color)
                                    .add_modifier(Modifier::BOLD),
                            ),
                            Span::styled(t.text.clone(), Style::default().fg(theme.fg)),
                            Span::styled(loc, Style::default().fg(theme.muted)),
                        ]))
                    })
                    .collect()
            };
            let mut state = ListState::default();
            if !visible.is_empty() {
                state.select(Some((*selected).min(visible.len() - 1)));
            }
            let title = format!(" Tasks [{}] ({}) ", filter.label(), visible.len());
            let list = List::new(list_items)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_type(BorderType::Rounded)
                        .border_style(Style::default().fg(theme.border_focused))
                        .style(Style::default().bg(theme.bg_alt))
                        .title(title)
                        .title_bottom(
                            Line::from(Span::styled(
                                " j/k move · Enter toggle · Tab cycle · f filter · o open · Esc close ",
                                Style::default().fg(theme.muted),
                            ))
                            .centered(),
                        ),
                )
                .highlight_style(
                    Style::default()
                        .bg(theme.selection_bg)
                        .fg(theme.selection_fg)
                        .add_modifier(Modifier::BOLD),
                );
            frame.render_stateful_widget(list, popup, &mut state);
        }
        Overlay::Harper { selected } => {
            let popup = centered_rect(76, 60, area);
            frame.render_widget(Clear, popup);
            let items: Vec<ListItem<'_>> = if app.harper_loading {
                vec![ListItem::new(Span::styled(
                    "Running Harper grammar & spell check...",
                    Style::default().fg(theme.muted),
                ))]
            } else if app.diagnostics.is_empty() {
                vec![ListItem::new(Span::styled(
                    "No grammar or spelling issues found.",
                    Style::default().fg(theme.task_done),
                ))]
            } else {
                app.diagnostics
                    .iter()
                    .map(|d| {
                        let fix = d
                            .suggestions
                            .first()
                            .map(|s| format!(" → \"{s}\""))
                            .unwrap_or_default();
                        let badge_color = if d.is_error {
                            theme.lint_error
                        } else {
                            theme.lint_warn
                        };
                        ListItem::new(Line::from(vec![
                            Span::styled(
                                format!("L{}:{} [{}] ", d.line, d.col, d.kind),
                                Style::default()
                                    .fg(badge_color)
                                    .add_modifier(Modifier::BOLD),
                            ),
                            Span::styled(d.message.clone(), Style::default().fg(theme.fg)),
                            Span::styled(fix, Style::default().fg(theme.task_done)),
                        ]))
                    })
                    .collect()
            };
            let mut state = ListState::default();
            if !app.diagnostics.is_empty() {
                state.select(Some((*selected).min(app.diagnostics.len() - 1)));
            }
            let list = List::new(items)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_type(BorderType::Rounded)
                        .border_style(Style::default().fg(theme.border_focused))
                        .style(Style::default().bg(theme.bg_alt))
                        .title(" Harper Diagnostics ")
                        .title_bottom(
                            Line::from(Span::styled(
                                " j/k/↑↓ jump · Enter apply fix · a ignore word · Esc close ",
                                Style::default().fg(theme.muted),
                            ))
                            .centered(),
                        ),
                )
                .highlight_style(
                    Style::default()
                        .bg(theme.selection_bg)
                        .fg(theme.selection_fg)
                        .add_modifier(Modifier::BOLD),
                );
            frame.render_stateful_widget(list, popup, &mut state);
        }
        Overlay::Help => {
            let popup = centered_rect(68, 76, area);
            frame.render_widget(Clear, popup);
            let lines: Vec<Line<'_>> = app
                .config
                .help_entries()
                .into_iter()
                .map(|(k, desc)| {
                    Line::from(vec![
                        Span::styled(
                            format!("  {k:<18}"),
                            Style::default()
                                .fg(theme.accent)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(desc, Style::default().fg(theme.fg)),
                    ])
                })
                .collect();
            let p = Paragraph::new(lines).block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(theme.border_focused))
                    .style(Style::default().bg(theme.bg_alt))
                    .title(" Mdtui Shortcuts (live from config.toml) ")
                    .title_bottom(
                        Line::from(Span::styled(
                            " ? / q / Esc close ",
                            Style::default().fg(theme.muted),
                        ))
                        .centered(),
                    ),
            );
            frame.render_widget(p, popup);
        }
    }
}

/// Apply horizontal reading padding and optional centered max column width inside the viewer.
pub fn centered_reading_area(inner: Rect, padding: u16, max_width: u16) -> Rect {
    let pad = padding.min(inner.width / 4);
    let avail_w = inner.width.saturating_sub(pad * 2);
    let content_w = if max_width > 0 && avail_w > max_width {
        max_width
    } else {
        avail_w
    };
    let extra_left = avail_w.saturating_sub(content_w) / 2;
    Rect::new(
        inner.x + pad + extra_left,
        inner.y,
        content_w.max(1),
        inner.height,
    )
}

/// Truncate text cleanly with an ellipsis (`…`) so status bar badges never clip off-screen.
pub fn truncate_to_width(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    if max_chars == 1 {
        return "…".to_string();
    }
    let mut out: String = text.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vert[1])[1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_to_width_preserves_short_and_adds_ellipsis() {
        assert_eq!(truncate_to_width("hello", 10), "hello");
        assert_eq!(truncate_to_width("hello world", 6), "hello…");
        assert_eq!(truncate_to_width("abc", 1), "…");
        assert_eq!(truncate_to_width("abc", 0), "");
    }

    #[test]
    fn centered_reading_area_applies_padding_and_max_width() {
        let wide = Rect::new(0, 0, 140, 40);
        let centered = centered_reading_area(wide, 2, 96);
        assert_eq!(centered.width, 96);
        assert_eq!(centered.x, 22);

        let uncap = centered_reading_area(wide, 2, 0);
        assert_eq!(uncap.width, 136);
        assert_eq!(uncap.x, 2);
    }

    fn test_app() -> App {
        let mut cfg = crate::config::Config {
            use_terminal_theme: false,
            ..crate::config::Config::default()
        };
        cfg.kitty.images = crate::config::ProtocolMode::Off;
        cfg.kitty.text_sizing = crate::config::ProtocolMode::Off;
        App::new_from_text(
            "test.md",
            "# Title\n\nHello **world**\n\n- [ ] Task\n".to_string(),
            cfg,
        )
    }

    fn buffer_text(backend: &ratatui::backend::TestBackend) -> String {
        let buf = backend.buffer();
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn render_standard_and_narrow_layouts_without_panic() {
        let mut app = test_app();
        app.sidebar_open = true;
        app.outline_open = true;

        let mut wide = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30))
            .expect("wide terminal");
        wide.draw(|f| {
            let _ = render(f, &mut app);
        })
        .expect("render wide");
        assert!(buffer_text(wide.backend()).contains("Title"));

        let mut narrow = ratatui::Terminal::new(ratatui::backend::TestBackend::new(40, 12))
            .expect("narrow terminal");
        narrow
            .draw(|f| {
                let _ = render(f, &mut app);
            })
            .expect("render narrow");
    }

    #[test]
    fn render_all_overlays_without_panic() {
        let mut app = test_app();
        let overlays = [
            Overlay::Help,
            Overlay::ThemePicker {
                themes: Theme::all_names().to_vec(),
                selected: 0,
            },
            Overlay::InFileSearch {
                query: "world".to_string(),
                prev_query: None,
                prev_scroll: 0,
            },
            Overlay::Tasks {
                filter: crate::app::TaskFilter::All,
                items: Vec::new(),
                selected: 0,
            },
            Overlay::Harper { selected: 0 },
        ];
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24))
            .expect("test terminal");
        for overlay in overlays {
            app.overlay = overlay;
            term.draw(|f| {
                let _ = render(f, &mut app);
            })
            .expect("render overlay");
        }
    }
}
