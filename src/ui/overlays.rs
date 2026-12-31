use super::*;

pub(super) fn render_overlay(frame: &mut Frame<'_>, area: Rect, app: &App) {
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
