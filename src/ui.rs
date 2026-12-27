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
                .style(Style::default().bg(app.theme.bg_alt))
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
                .style(Style::default().bg(app.theme.bg_alt))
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

    let mut visible_lines: Vec<Line<'static>> = Vec::with_capacity(visible_count);
    for (idx, row) in app.visual_rows[start..end].iter().enumerate() {
        let abs_idx = start + idx;
        let screen_row = inner.y + idx as u16;
        let is_active = abs_idx == app.active_row && app.active_pane == Pane::Viewer;
        let gutter_span = if gutter_w == 2 {
            match row.kind {
                VisualRowKind::HeadingPad | VisualRowKind::ImagePlaceholder { .. } => {
                    Span::raw("  ")
                }
                _ if is_active => Span::styled("▍ ", Style::default().fg(app.theme.accent)),
                _ => Span::raw("  "),
            }
        } else {
            Span::raw("")
        };

        match &row.kind {
            VisualRowKind::Heading {
                level, text, scale, ..
            } if !show_modal && app.kitty.text_sizing && scale.scale > 1 => {
                // Leave the Ratatui cells blank on the scaled row; OSC 66 draws on top.
                osc66_overlays.push(Osc66Overlay {
                    col: inner.x + gutter_w,
                    row: screen_row,
                    max_cols: content_w,
                    text: text.clone(),
                    scale: *scale,
                    fg: app.theme.heading_color(*level),
                    bg: app.theme.bg,
                    bold: true,
                });
                visible_lines.push(Line::from(gutter_span));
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
                let mut spans = Vec::with_capacity(row.line.spans.len() + 1);
                if gutter_w > 0 {
                    spans.push(gutter_span);
                }
                spans.extend(row.line.spans.iter().cloned());
                visible_lines.push(Line::from(spans));
            }
        }
    }

    let paragraph = Paragraph::new(visible_lines).style(Style::default().bg(app.theme.bg));
    frame.render_widget(paragraph, inner);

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
    for (rect, path) in image_draws {
        if let Some(proto) = app.ensure_image_protocol(&path) {
            let widget = StatefulImage::default();
            frame.render_stateful_widget(widget, rect, proto);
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
            Span::styled("ff", Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)),
            Span::styled(" find files   ", Style::default().fg(theme.fg)),
            Span::styled("fg", Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)),
            Span::styled(" live grep", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("Ctrl+b", Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)),
            Span::styled(" sidebar   ", Style::default().fg(theme.fg)),
            Span::styled("?", Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)),
            Span::styled(" shortcuts", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("SPC t", Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)),
            Span::styled(" themes     ", Style::default().fg(theme.fg)),
            Span::styled("q", Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)),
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

    // Right-side fixed badges (always preserved on narrow terminals)
    let kitty_badge = match (app.kitty.text_sizing, app.kitty.images) {
        (true, true) => "OSC66+IMG",
        (true, false) => "OSC66",
        (false, true) => "IMG",
        (false, false) => "TXT",
    };

    let mut err_count = 0usize;
    let mut warn_count = 0usize;
    for d in &app.diagnostics {
        if d.is_error {
            err_count += 1;
        } else {
            warn_count += 1;
        }
    }

    let mut right_spans: Vec<Span<'static>> = Vec::new();
    let mut right_w = 0usize;

    let mut push_right = |text: String, style: Style| {
        right_w += text.chars().count();
        right_spans.push(Span::styled(text, style));
    };

    push_right(format!(" {kitty_badge} "), base_style.fg(theme.muted));
    push_right("│".to_string(), base_style.fg(theme.border));

    if app.harper_loading {
        push_right(" harper… ".to_string(), base_style.fg(theme.muted));
    } else if app.harper_enabled {
        if err_count == 0 && warn_count == 0 {
            push_right(" harper:✓ ".to_string(), base_style.fg(theme.task_done));
        } else {
            push_right(" ".to_string(), base_style);
            if err_count > 0 {
                push_right(
                    format!("●{err_count}"),
                    base_style
                        .fg(theme.lint_error)
                        .add_modifier(Modifier::BOLD),
                );
                if warn_count > 0 {
                    push_right(" ".to_string(), base_style);
                }
            }
            if warn_count > 0 {
                push_right(
                    format!("▲{warn_count}"),
                    base_style
                        .fg(theme.lint_warn)
                        .add_modifier(Modifier::BOLD),
                );
            }
            push_right(" ".to_string(), base_style);
        }
    } else {
        push_right(" harper:off ".to_string(), base_style.fg(theme.muted));
    }

    push_right("│".to_string(), base_style.fg(theme.border));
    let pos_text = format!(
        " {}% · L{} ",
        app.scroll_percent(),
        app.current_source_line()
    );
    push_right(pos_text, base_style.fg(theme.accent).add_modifier(Modifier::BOLD));

    // Left-side segments: theme pill + stats + truncatable status_message
    let theme_pill = format!(" {} ", theme.display_name);
    let stats_seg = app
        .doc
        .as_ref()
        .map(|d| format!(" {}w · {}m ", d.word_count, d.read_time_minutes))
        .unwrap_or_else(|| " 0w ".to_string());
    let pending = app
        .pending_key
        .map(|c| format!(" [{c}]"))
        .unwrap_or_default();

    let fixed_left_w = theme_pill.chars().count() + 1 + stats_seg.chars().count() + 1 + pending.chars().count();
    let max_msg_w = (area.width as usize).saturating_sub(fixed_left_w + right_w + 1);
    let msg = truncate_to_width(&app.status_message, max_msg_w);

    let mut spans: Vec<Span<'static>> = vec![
        Span::styled(
            theme_pill,
            Style::default()
                .bg(theme.accent)
                .fg(theme.bg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(stats_seg, base_style.fg(theme.fg)),
        Span::styled("│", base_style.fg(theme.border)),
        Span::styled(format!(" {msg}"), base_style),
    ];
    if !pending.is_empty() {
        spans.push(Span::styled(
            pending,
            base_style.fg(theme.accent).add_modifier(Modifier::BOLD),
        ));
    }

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
}
