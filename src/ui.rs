use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph};
use ratatui::Frame;
use ratatui_image::StatefulImage;

use crate::app::{App, Overlay, Pane};
use crate::kitty::Osc66Overlay;
use crate::markdown::VisualRowKind;
use crate::search;
use crate::theme::Theme;

/// Render the entire Mdtui frame and return queued Kitty OSC 66 heading overlays
/// to be flushed immediately after `terminal.draw()` completes.
pub fn render(frame: &mut Frame<'_>, app: &mut App) -> Vec<Osc66Overlay> {
    let area = frame.area();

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
        render_sidebar(frame, panes[i], app);
    }

    let viewer_area = panes[viewer_idx];
    let osc66 = render_viewer(frame, viewer_area, app);

    if let Some(i) = outline_idx {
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
                .border_style(Style::default().fg(border_color))
                .style(Style::default().bg(app.theme.bg_alt))
                .title(Span::styled(" Outline ", Style::default().fg(app.theme.accent))),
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
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(app.theme.bg))
        .title(Span::styled(
            title,
            Style::default()
                .fg(app.theme.accent)
                .add_modifier(Modifier::BOLD),
        ));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.width == 0 || inner.height == 0 {
        return Vec::new();
    }

    app.update_viewport(inner.width, inner.height);

    if app.doc.is_none() {
        let empty = Paragraph::new(vec![
            Line::from(""),
            Line::from(Span::styled(
                "No Markdown file selected.",
                Style::default().fg(app.theme.muted),
            )),
            Line::from(Span::styled(
                "Press ff to fuzzy-find Markdown files or ? for shortcuts.",
                Style::default().fg(app.theme.muted),
            )),
        ]);
        frame.render_widget(empty, inner);
        return Vec::new();
    }

    let visible_count = inner.height as usize;
    let start = app.scroll.min(app.visual_rows.len());
    let end = (start + visible_count).min(app.visual_rows.len());

    let mut osc66_overlays = Vec::new();
    let mut image_draws: Vec<(Rect, std::path::PathBuf)> = Vec::new();
    let show_modal = !matches!(app.overlay, Overlay::None);

    let mut visible_lines: Vec<Line<'static>> = Vec::with_capacity(visible_count);
    for (idx, row) in app.visual_rows[start..end].iter().enumerate() {
        let screen_row = inner.y + idx as u16;
        match &row.kind {
            VisualRowKind::Heading {
                level, text, scale, ..
            } if !show_modal && app.kitty.text_sizing && scale.scale > 1 => {
                // Leave the Ratatui cells blank on the scaled row; OSC 66 draws on top.
                osc66_overlays.push(Osc66Overlay {
                    col: inner.x,
                    row: screen_row,
                    max_cols: inner.width,
                    text: text.clone(),
                    scale: *scale,
                    fg: app.theme.heading_color(*level),
                    bg: app.theme.bg,
                    bold: true,
                });
                visible_lines.push(Line::from(""));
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
                        Rect::new(inner.x, screen_row, inner.width, h),
                        img_path.clone(),
                    ));
                }
                visible_lines.push(Line::from(""));
            }
            _ => {
                visible_lines.push(row.line.clone());
            }
        }
    }

    let paragraph = Paragraph::new(visible_lines).style(Style::default().bg(app.theme.bg));
    frame.render_widget(paragraph, inner);

    // Draw Kitty graphics images into reserved placeholder rects
    for (rect, path) in image_draws {
        if let Some(proto) = app.ensure_image_protocol(&path) {
            let widget = StatefulImage::default();
            frame.render_stateful_widget(widget, rect, proto);
        }
    }

    osc66_overlays
}

fn render_status_bar(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let stats = app
        .doc
        .as_ref()
        .map(|d| format!("{}w · {}m read", d.word_count, d.read_time_minutes))
        .unwrap_or_else(|| "0w".to_string());

    let kitty_badge = match (app.kitty.text_sizing, app.kitty.images) {
        (true, true) => "OSC66+IMG",
        (true, false) => "OSC66",
        (false, true) => "IMG",
        (false, false) => "TXT",
    };

    let harper_badge = if app.harper_loading {
        "harper…"
    } else if app.harper_enabled {
        if app.diagnostics.is_empty() {
            "harper:✓"
        } else {
            "harper:!"
        }
    } else {
        "harper:off"
    };

    let pending = app
        .pending_key
        .map(|c| format!(" [{c}]"))
        .unwrap_or_default();

    let line_info = format!(
        " L{} ",
        app.current_source_line()
    );

    let left = format!(
        " {} │ {} │ {}{pending}",
        app.theme.display_name, stats, app.status_message
    );
    let right = format!("{kitty_badge} │ {harper_badge} │{line_info}");

    let pad_len = (area.width as usize)
        .saturating_sub(left.chars().count() + right.chars().count());
    let full = format!("{left}{}{right}", " ".repeat(pad_len));

    let bar = Paragraph::new(Line::from(Span::styled(
        full,
        Style::default()
            .bg(app.theme.status_bg)
            .fg(app.theme.status_fg),
    )));
    frame.render_widget(bar, area);
}

fn render_overlay(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let theme = &app.theme;
    match &app.overlay {
        Overlay::None => {}
        Overlay::InFileSearch { query } => {
            let popup = Rect::new(
                area.x + 2,
                area.height.saturating_sub(4),
                area.width.saturating_sub(4).min(60),
                3,
            );
            frame.render_widget(Clear, popup);
            let p = Paragraph::new(format!("/{query}_")).block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(theme.border_focused))
                    .style(Style::default().bg(theme.bg_alt))
                    .title(" Search in File "),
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
            let popup = centered_rect(76, 65, area);
            frame.render_widget(Clear, popup);
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(3), Constraint::Min(3)])
                .split(popup);

            let input = Paragraph::new(format!("> {query}_")).block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(theme.border_focused))
                    .style(Style::default().bg(theme.bg_alt))
                    .title(format!(
                        " {} [{}] (Tab: toggle scope) ",
                        mode.title(),
                        scope.label()
                    )),
            );
            frame.render_widget(input, chunks[0]);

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
                        .border_style(Style::default().fg(theme.border))
                        .style(Style::default().bg(theme.bg_alt)),
                )
                .highlight_style(
                    Style::default()
                        .bg(theme.selection_bg)
                        .fg(theme.selection_fg)
                        .add_modifier(Modifier::BOLD),
                );
            frame.render_stateful_widget(list, chunks[1], &mut state);
        }
        Overlay::ThemePicker { themes, selected } => {
            let popup = centered_rect(42, 50, area);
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
                        .border_style(Style::default().fg(theme.border_focused))
                        .style(Style::default().bg(theme.bg_alt))
                        .title(" Themes (Enter to save) "),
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
                        .border_style(Style::default().fg(theme.border_focused))
                        .style(Style::default().bg(theme.bg_alt))
                        .title(" Harper Diagnostics (Enter: apply fix, a: ignore word) "),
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
                    .border_style(Style::default().fg(theme.border_focused))
                    .style(Style::default().bg(theme.bg_alt))
                    .title(" Mdtui Shortcuts (live from config.toml) "),
            );
            frame.render_widget(p, popup);
        }
    }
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
