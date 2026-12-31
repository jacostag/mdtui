use super::*;

impl App {
    pub fn handle_mouse(&mut self, mouse: MouseEvent) -> bool {
        let col = mouse.column;
        let row = mouse.row;
        let in_rect = |r: Option<Rect>| -> Option<Rect> {
            let rect = r?;
            if col >= rect.x
                && col < rect.x.saturating_add(rect.width)
                && row >= rect.y
                && row < rect.y.saturating_add(rect.height)
            {
                Some(rect)
            } else {
                None
            }
        };

        // Wheel events scroll the active modal or the hovered pane.
        match mouse.kind {
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let down = mouse.kind == MouseEventKind::ScrollDown;
                if !matches!(self.overlay, Overlay::None) {
                    let key = if down {
                        KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)
                    } else {
                        KeyEvent::new(KeyCode::Up, KeyModifiers::NONE)
                    };
                    self.handle_overlay_key(key);
                    return true;
                }
                if in_rect(self.layout_rects.sidebar).is_some() {
                    if !self.tree.is_empty() {
                        if down {
                            self.tree_selected = (self.tree_selected + 1).min(self.tree.len() - 1);
                        } else {
                            self.tree_selected = self.tree_selected.saturating_sub(1);
                        }
                        return true;
                    }
                    return false;
                }
                if in_rect(self.layout_rects.outline).is_some() {
                    let count = self.doc.as_ref().map(|d| d.headings.len()).unwrap_or(0);
                    if count > 0 {
                        if down {
                            self.outline_selected = (self.outline_selected + 1).min(count - 1);
                        } else {
                            self.outline_selected = self.outline_selected.saturating_sub(1);
                        }
                        return true;
                    }
                    return false;
                }
                self.scroll_by(if down { 3 } else { -3 });
                true
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if !matches!(self.overlay, Overlay::None) {
                    return false;
                }
                if let Some(rect) = in_rect(self.layout_rects.sidebar) {
                    self.active_pane = Pane::Sidebar;
                    let idx = row.saturating_sub(rect.y + 1) as usize;
                    if idx < self.tree.len() {
                        self.tree_selected = idx;
                        let entry = self.tree[idx].clone();
                        if entry.is_dir {
                            if !self.expanded_dirs.insert(entry.path.clone()) {
                                self.expanded_dirs.remove(&entry.path);
                            }
                            self.current_dir = entry.path;
                            self.rebuild_tree();
                        } else {
                            self.open_file(&entry.path, None, true);
                            if self.config.sidebar_autoclose {
                                self.sidebar_open = false;
                            }
                            self.active_pane = Pane::Viewer;
                        }
                    }
                    return true;
                }
                if let Some(rect) = in_rect(self.layout_rects.outline) {
                    self.active_pane = Pane::Outline;
                    let idx = row.saturating_sub(rect.y + 1) as usize;
                    if let Some(target_line) = self
                        .doc
                        .as_ref()
                        .and_then(|d| d.headings.get(idx))
                        .map(|h| h.source_line)
                    {
                        self.outline_selected = idx;
                        self.scroll_to_source_line(target_line);
                        self.active_pane = Pane::Viewer;
                    }
                    return true;
                }
                if let Some(inner) = in_rect(self.layout_rects.viewer_inner) {
                    self.active_pane = Pane::Viewer;
                    let clicked = self.scroll + row.saturating_sub(inner.y) as usize;
                    if clicked < self.visual_rows.len() {
                        self.active_row = clicked;
                        self.sync_outline_to_scroll();
                        let gutter_w: u16 = if inner.width > 6 { 2 } else { 0 };
                        let click_col = col.saturating_sub(inner.x + gutter_w) as usize;
                        let clicked_target = self.visual_rows[clicked]
                            .link_spans
                            .iter()
                            .find(|ls| click_col >= ls.start_col && click_col < ls.end_col)
                            .map(|ls| ls.target.clone());
                        if let Some(target) = clicked_target {
                            self.follow_link(&target);
                        }
                    }
                    return true;
                }
                if in_rect(self.layout_rects.viewer).is_some() {
                    self.active_pane = Pane::Viewer;
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> AppAction {
        // Clear pending multi-key prefix on Escape
        if key.code == KeyCode::Esc {
            self.pending_key = None;
            let prev_overlay = std::mem::replace(&mut self.overlay, Overlay::None);
            if let Overlay::InFileSearch {
                prev_query,
                prev_scroll,
                ..
            } = prev_overlay
            {
                self.in_file_query = prev_query;
                self.rebuild_visual_rows();
                self.scroll = prev_scroll.min(self.visual_rows.len().saturating_sub(1));
                self.active_row = self.scroll;
                self.needs_terminal_clear = true;
                return AppAction::None;
            }
            if !matches!(prev_overlay, Overlay::None) {
                self.needs_terminal_clear = true;
                return AppAction::None;
            }
            if self.visual_selection.take().is_some() {
                self.status_message = "Selection cleared".to_string();
                return AppAction::None;
            }
            if self.in_file_query.is_some() {
                self.in_file_query = None;
                self.search_matches.clear();
                self.rebuild_visual_rows();
                return AppAction::None;
            }
        }

        // Cancel link hints mode on Escape
        if key.code == KeyCode::Esc && self.link_hints_active {
            self.link_hints_active = false;
            self.link_hint_input.clear();
            self.link_hints.clear();
            self.status_message = "Link hints canceled".to_string();
            return AppAction::None;
        }

        // Route keys while link hints overlay is active
        if self.link_hints_active {
            match key.code {
                KeyCode::Backspace => {
                    self.link_hint_input.pop();
                }
                KeyCode::Char(c) if c.is_ascii_alphabetic() => {
                    self.link_hint_input.push(c.to_ascii_lowercase());
                    if let Some(target) = self
                        .link_hints
                        .iter()
                        .find(|h| h.label == self.link_hint_input)
                        .map(|h| h.target.clone())
                    {
                        self.link_hints_active = false;
                        self.link_hint_input.clear();
                        self.link_hints.clear();
                        self.follow_link(&target);
                    } else if !self
                        .link_hints
                        .iter()
                        .any(|h| h.label.starts_with(&self.link_hint_input))
                    {
                        self.link_hints_active = false;
                        self.link_hint_input.clear();
                        self.link_hints.clear();
                        self.status_message = "No matching link hint".to_string();
                    }
                }
                _ => {
                    self.link_hints_active = false;
                    self.link_hint_input.clear();
                    self.link_hints.clear();
                }
            }
            return AppAction::None;
        }

        // Route keys to active modal overlay first
        if !matches!(self.overlay, Overlay::None) {
            return self.handle_overlay_key(key);
        }

        // Global Ctrl shortcuts not represented in [keybindings]
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('c') => return AppAction::Quit,
                KeyCode::Tab => {
                    self.jump_forward();
                    return AppAction::None;
                }
                KeyCode::Char('d') => {
                    self.scroll_by((self.viewport_height / 2).max(1) as isize);
                    return AppAction::None;
                }
                KeyCode::Char('u') => {
                    self.scroll_by(-((self.viewport_height / 2).max(1) as isize));
                    return AppAction::None;
                }
                KeyCode::Char('h') => {
                    self.switch_pane_left();
                    return AppAction::None;
                }
                KeyCode::Char('l') => {
                    self.switch_pane_right();
                    return AppAction::None;
                }
                _ => {}
            }
        }

        // Handle pending multi-key sequences (`g`, `f`, `z`, ` `, `]`, `[`, or remapped prefixes)
        if let Some(prefix) = self.pending_key.take() {
            if (prefix, key.code) == (' ', KeyCode::Char(' ')) {
                self.jump_next_header();
                return AppAction::None;
            }
            if let Some(action) = self.config.keybindings.match_action(Some(prefix), key) {
                return self.dispatch_key_action(action);
            }
            return AppAction::None;
        }

        // Configurable bindings from [keybindings]
        if let Some(action) = self.config.keybindings.match_action(None, key) {
            return self.dispatch_key_action(action);
        }

        if !key.modifiers.contains(KeyModifiers::CONTROL)
            && let KeyCode::Char(c) = key.code
            && self.config.keybindings.is_prefix(c)
        {
            self.pending_key = Some(c);
            return AppAction::None;
        }

        // Single-key non-remapped global actions
        match key.code {
            KeyCode::Tab => {
                if !self.toggle_task_at_cursor(true) {
                    self.cycle_pane(true);
                }
                return AppAction::None;
            }
            KeyCode::BackTab => {
                self.cycle_pane(false);
                return AppAction::None;
            }
            KeyCode::Char('v') if self.active_pane == Pane::Viewer => {
                if self.visual_selection.is_some_and(|s| !s.linewise) {
                    self.visual_selection = None;
                    self.status_message = "Selection cleared".to_string();
                } else {
                    self.visual_selection = Some(VisualSelection {
                        anchor: self.active_row,
                        linewise: false,
                    });
                    self.status_message = "VISUAL: j/k move, y copy, Esc cancel".to_string();
                }
                return AppAction::None;
            }
            KeyCode::Char('V') if self.active_pane == Pane::Viewer => {
                if self.visual_selection.is_some_and(|s| s.linewise) {
                    self.visual_selection = None;
                    self.status_message = "Selection cleared".to_string();
                } else {
                    self.visual_selection = Some(VisualSelection {
                        anchor: self.active_row,
                        linewise: true,
                    });
                    self.status_message = "V-LINE: j/k move, y copy, Esc cancel".to_string();
                }
                return AppAction::None;
            }
            KeyCode::Char('y')
                if self.active_pane == Pane::Viewer && self.visual_selection.is_some() =>
            {
                self.yank_visual_selection();
                return AppAction::None;
            }
            KeyCode::Enter
                if self.active_pane == Pane::Viewer && self.visual_selection.is_some() =>
            {
                self.yank_visual_selection();
                return AppAction::None;
            }
            _ => {}
        }

        // Pane-specific navigation
        match self.active_pane {
            Pane::Sidebar => self.handle_sidebar_key(key),
            Pane::Outline => self.handle_outline_key(key),
            Pane::Viewer => self.handle_viewer_key(key),
        }

        AppAction::None
    }

    pub(super) fn dispatch_key_action(&mut self, action: KeyAction) -> AppAction {
        match action {
            KeyAction::Quit => return AppAction::Quit,
            KeyAction::Help => self.overlay = Overlay::Help,
            KeyAction::ToggleSidebar => self.toggle_sidebar(),
            KeyAction::ToggleOutline => self.toggle_outline(),
            KeyAction::ToggleDotfiles => {
                self.config.show_dotfiles = !self.config.show_dotfiles;
                self.rebuild_tree();
                self.status_message = if self.config.show_dotfiles {
                    "Showing dotfiles".to_string()
                } else {
                    "Hiding dotfiles".to_string()
                };
            }
            KeyAction::FindFiles => self.open_search(SearchMode::Files),
            KeyAction::LiveGrep => self.open_search(SearchMode::Grep),
            KeyAction::RecentFiles => self.open_search(SearchMode::Recent),
            KeyAction::TasksView => self.open_tasks_view(),
            KeyAction::SearchInFile => {
                self.overlay = Overlay::InFileSearch {
                    query: self.in_file_query.clone().unwrap_or_default(),
                    prev_query: self.in_file_query.clone(),
                    prev_scroll: self.scroll,
                };
            }
            KeyAction::NextMatch => self.jump_search_match(true),
            KeyAction::PrevMatch => self.jump_search_match(false),
            KeyAction::FoldToggle => self.toggle_fold_current(),
            KeyAction::FoldAll => self.fold_all(),
            KeyAction::UnfoldAll => self.unfold_all(),
            KeyAction::FoldLevel(level) => self.fold_to_level(level),
            KeyAction::ToggleHarper => self.toggle_harper(),
            KeyAction::ReloadConfig => self.reload_config(),
            KeyAction::OpenEditor => {
                if let Some(doc) = &self.doc {
                    let line = self.current_source_line();
                    return AppAction::OpenEditor {
                        path: doc.path.clone(),
                        line,
                    };
                }
            }
            KeyAction::YankSection => self.yank_current_section(),
            KeyAction::ThemePicker => self.open_theme_picker(),
            KeyAction::HistoryBack => self.jump_back(),
            KeyAction::HistoryForward => self.jump_forward(),
            KeyAction::Top => {
                self.scroll = 0;
                self.active_row = 0;
                self.sync_outline_to_scroll();
            }
            KeyAction::Bottom => self.scroll_to_bottom(),
            KeyAction::LinkHints => self.activate_link_hints(),
            KeyAction::NextHeader => self.jump_next_header(),
            KeyAction::PrevHeader => self.jump_prev_header(),
            KeyAction::CenterCursor => self.center_cursor(),
            KeyAction::ScrollViewportDown => self.scroll_viewport_only(1),
            KeyAction::ScrollViewportUp => self.scroll_viewport_only(-1),
        }
        AppAction::None
    }

    pub(super) fn handle_sidebar_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if !self.tree.is_empty() {
                    self.tree_selected = (self.tree_selected + 1).min(self.tree.len() - 1);
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.tree_selected = self.tree_selected.saturating_sub(1);
            }
            KeyCode::Char('l') | KeyCode::Right => {
                if let Some(entry) = self.tree.get(self.tree_selected).cloned() {
                    if entry.is_dir {
                        if !self.expanded_dirs.insert(entry.path.clone()) {
                            self.expanded_dirs.remove(&entry.path);
                        }
                        self.current_dir = entry.path;
                        self.rebuild_tree();
                    } else {
                        self.open_file(&entry.path, None, true);
                        self.active_pane = Pane::Viewer;
                    }
                }
            }
            KeyCode::Enter => {
                if let Some(entry) = self.tree.get(self.tree_selected).cloned() {
                    if entry.is_dir {
                        if !self.expanded_dirs.insert(entry.path.clone()) {
                            self.expanded_dirs.remove(&entry.path);
                        }
                        self.current_dir = entry.path;
                        self.rebuild_tree();
                    } else {
                        self.open_file(&entry.path, None, true);
                        if self.config.sidebar_autoclose {
                            self.sidebar_open = false;
                            self.needs_terminal_clear = true;
                        }
                        self.active_pane = Pane::Viewer;
                    }
                }
            }
            KeyCode::Char('h') | KeyCode::Left => {
                if let Some(entry) = self.tree.get(self.tree_selected).cloned()
                    && entry.is_dir
                    && self.expanded_dirs.contains(&entry.path)
                {
                    self.expanded_dirs.remove(&entry.path);
                    self.rebuild_tree();
                }
            }
            _ => {}
        }
    }

    pub(super) fn handle_outline_key(&mut self, key: KeyEvent) {
        let count = self.doc.as_ref().map(|d| d.headings.len()).unwrap_or(0);
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if count > 0 {
                    self.outline_selected = (self.outline_selected + 1).min(count - 1);
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.outline_selected = self.outline_selected.saturating_sub(1);
            }
            KeyCode::Enter => {
                if let Some(target_line) = self
                    .doc
                    .as_ref()
                    .and_then(|d| d.headings.get(self.outline_selected))
                    .map(|h| h.source_line)
                {
                    self.push_jump_history();
                    self.scroll_to_source_line(target_line);
                    self.active_pane = Pane::Viewer;
                }
            }
            _ => {}
        }
    }

    pub(super) fn handle_viewer_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.move_cursor_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_cursor_by(-1),
            KeyCode::Char('H') => self.move_cursor_screen_pos(0),
            KeyCode::Char('M') => self.move_cursor_screen_pos(1),
            KeyCode::Char('L') => self.move_cursor_screen_pos(2),
            KeyCode::PageDown => self.scroll_by(self.viewport_height.max(1) as isize),
            KeyCode::PageUp => self.scroll_by(-(self.viewport_height.max(1) as isize)),
            KeyCode::Enter => self.activate_link_at_cursor(),
            _ => {}
        }
    }

    pub(super) fn handle_overlay_key(&mut self, key: KeyEvent) -> AppAction {
        let mut reload_active = false;
        match &mut self.overlay {
            Overlay::Help => {
                if matches!(
                    key.code,
                    KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter | KeyCode::Esc
                ) {
                    self.overlay = Overlay::None;
                }
            }
            Overlay::InFileSearch { query, .. } => {
                let live_q = match key.code {
                    KeyCode::Enter => {
                        let q = query.trim().to_string();
                        self.in_file_query = if q.is_empty() { None } else { Some(q) };
                        self.overlay = Overlay::None;
                        self.rebuild_visual_rows();
                        if !self.search_matches.is_empty() {
                            self.jump_search_match(true);
                        }
                        None
                    }
                    KeyCode::Backspace => {
                        query.pop();
                        Some(query.trim().to_string())
                    }
                    KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                        query.push(c);
                        Some(query.trim().to_string())
                    }
                    _ => None,
                };
                if let Some(q) = live_q {
                    self.in_file_query = if q.is_empty() { None } else { Some(q) };
                    self.rebuild_visual_rows();
                    if let Some(&first) = self.search_matches.first() {
                        self.scroll = first;
                        self.active_row = first;
                        self.match_cursor = 0;
                        self.sync_outline_to_scroll();
                    }
                }
            }
            Overlay::ThemePicker { themes, selected } => {
                let is_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                let move_down = matches!(key.code, KeyCode::Down | KeyCode::Char('j'))
                    || (is_ctrl && key.code == KeyCode::Char('n'));
                let move_up = matches!(key.code, KeyCode::Up | KeyCode::Char('k'))
                    || (is_ctrl && key.code == KeyCode::Char('p'));
                if move_down {
                    if !themes.is_empty() {
                        *selected = (*selected + 1) % themes.len();
                        let name = themes[*selected];
                        self.theme =
                            Theme::by_name(name).with_overrides(&self.config.theme_overrides);
                        self.rebuild_visual_rows();
                    }
                } else if move_up {
                    if !themes.is_empty() {
                        *selected = if *selected == 0 {
                            themes.len() - 1
                        } else {
                            *selected - 1
                        };
                        let name = themes[*selected];
                        self.theme =
                            Theme::by_name(name).with_overrides(&self.config.theme_overrides);
                        self.rebuild_visual_rows();
                    }
                } else if key.code == KeyCode::Enter {
                    let name = themes[*selected].to_string();
                    self.config.theme = name.clone();
                    self.config.use_terminal_theme = false;
                    let _ = self.config.save();
                    self.status_message = format!("Theme set to {}", self.theme.display_name);
                    self.overlay = Overlay::None;
                }
            }
            Overlay::Tasks {
                filter,
                items,
                selected,
            } => {
                let is_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                let visible_idx: Vec<usize> = items
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| filter.matches(t.state))
                    .map(|(i, _)| i)
                    .collect();
                let move_down = matches!(key.code, KeyCode::Down | KeyCode::Char('j'))
                    || (is_ctrl && key.code == KeyCode::Char('n'));
                let move_up = matches!(key.code, KeyCode::Up | KeyCode::Char('k'))
                    || (is_ctrl && key.code == KeyCode::Char('p'));
                if move_down {
                    if !visible_idx.is_empty() {
                        *selected = (*selected + 1).min(visible_idx.len() - 1);
                    }
                } else if move_up {
                    *selected = selected.saturating_sub(1);
                } else {
                    match key.code {
                        KeyCode::Char('q') => {
                            self.overlay = Overlay::None;
                            self.needs_terminal_clear = true;
                        }
                        KeyCode::Char('f') => {
                            *filter = filter.cycle();
                            *selected = 0;
                        }
                        KeyCode::Char('o') => {
                            if let Some(&idx) = visible_idx.get(*selected) {
                                let target = items[idx].clone();
                                self.overlay = Overlay::None;
                                self.open_file(&target.path, Some(target.line), true);
                                self.active_pane = Pane::Viewer;
                            }
                        }
                        KeyCode::Enter | KeyCode::Tab => {
                            let cycle_all = key.code == KeyCode::Tab;
                            if let Some(&idx) = visible_idx.get(*selected) {
                                let path = items[idx].path.clone();
                                let line_no = items[idx].line;
                                let cur = items[idx].state;
                                let next = if cycle_all {
                                    match cur {
                                        ' ' => 'x',
                                        'x' => '?',
                                        '?' => '/',
                                        _ => ' ',
                                    }
                                } else if cur == 'x' {
                                    ' '
                                } else {
                                    'x'
                                };
                                if let Ok(raw) = fs::read_to_string(&path)
                                    && let Some(updated) =
                                        replace_task_marker_on_line(&raw, line_no, next)
                                    && fs::write(&path, updated).is_ok()
                                {
                                    items[idx].state = next;
                                    if self.doc.as_ref().is_some_and(|d| d.path == path) {
                                        reload_active = true;
                                    }
                                    self.status_message = format!("Task marked [{next}]");
                                    if !filter.matches(next) && *selected > 0 {
                                        *selected = selected.saturating_sub(1);
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            Overlay::Harper { selected } => {
                let is_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                let move_down = matches!(key.code, KeyCode::Down)
                    || matches!(key.code, KeyCode::Char('j'))
                    || (is_ctrl && key.code == KeyCode::Char('n'));
                let move_up = matches!(key.code, KeyCode::Up)
                    || matches!(key.code, KeyCode::Char('k'))
                    || (is_ctrl && key.code == KeyCode::Char('p'));
                if move_down {
                    if !self.diagnostics.is_empty() {
                        *selected = (*selected + 1).min(self.diagnostics.len() - 1);
                        let line = self.diagnostics[*selected].line;
                        self.scroll_to_source_line(line);
                    }
                } else if move_up {
                    if !self.diagnostics.is_empty() {
                        *selected = selected.saturating_sub(1);
                        let line = self.diagnostics[*selected].line;
                        self.scroll_to_source_line(line);
                    }
                } else {
                    match key.code {
                        KeyCode::Enter => {
                            let idx = *selected;
                            if let (Some(doc), Some(diag)) = (
                                self.doc.as_ref().map(|d| d.path.clone()),
                                self.diagnostics.get(idx).cloned(),
                            ) {
                                if let Some(fix) = diag.suggestions.first() {
                                    match harper::apply_quick_fix(&doc, &diag, fix) {
                                        Ok(_) => {
                                            self.status_message = format!(
                                                "Applied Harper fix: \"{}\" → \"{fix}\"",
                                                diag.original_text
                                            );
                                            self.reload_active_file();
                                            self.run_harper_async();
                                        }
                                        Err(e) => {
                                            self.status_message = format!("Harper fix failed: {e}");
                                        }
                                    }
                                } else {
                                    self.scroll_to_source_line(diag.line);
                                    self.overlay = Overlay::None;
                                }
                            }
                        }
                        KeyCode::Char('a') => {
                            if let Some(diag) = self.diagnostics.get(*selected).cloned() {
                                let dict_path = self
                                    .config
                                    .harper
                                    .user_dictionary
                                    .clone()
                                    .unwrap_or_else(Config::default_dictionary_path);
                                let _ =
                                    harper::add_to_user_dictionary(&dict_path, &diag.original_text);
                                self.status_message =
                                    format!("Added \"{}\" to user dictionary", diag.original_text);
                                self.run_harper_async();
                            }
                        }
                        KeyCode::Char('q') => {
                            self.overlay = Overlay::None;
                        }
                        _ => {}
                    }
                }
            }
            Overlay::Search {
                mode,
                scope,
                query,
                hits,
                selected,
            } => {
                let mut refresh = false;
                let mut selection_changed = false;
                let is_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                if key.code == KeyCode::Tab || (is_ctrl && key.code == KeyCode::Char('s')) {
                    *scope = scope.toggle();
                    refresh = true;
                } else if matches!(key.code, KeyCode::Down)
                    || (is_ctrl && matches!(key.code, KeyCode::Char('j') | KeyCode::Char('n')))
                {
                    if !hits.is_empty() {
                        *selected = (*selected + 1).min(hits.len() - 1);
                        selection_changed = true;
                    }
                } else if matches!(key.code, KeyCode::Up)
                    || (is_ctrl && matches!(key.code, KeyCode::Char('k') | KeyCode::Char('p')))
                {
                    let prev = *selected;
                    *selected = selected.saturating_sub(1);
                    selection_changed = *selected != prev;
                } else {
                    match key.code {
                        KeyCode::Enter => {
                            if let Some(hit) = hits.get(*selected).cloned() {
                                self.overlay = Overlay::None;
                                self.open_file(&hit.path, hit.line, true);
                                self.active_pane = Pane::Viewer;
                                return AppAction::None;
                            }
                        }
                        KeyCode::Backspace => {
                            query.pop();
                            refresh = true;
                        }
                        KeyCode::Char(c) if !is_ctrl => {
                            query.push(c);
                            refresh = true;
                        }
                        _ => {}
                    }
                }

                if refresh {
                    let scope_dir = match *scope {
                        SearchScope::RootFolder => None,
                        SearchScope::CurrentFolder => Some(self.current_dir.clone()),
                    };
                    match *mode {
                        SearchMode::Grep => {
                            if query.trim().is_empty() {
                                self.pending_grep = None;
                                hits.clear();
                                *selected = 0;
                                selection_changed = true;
                            } else {
                                self.pending_grep = Some((query.clone(), *scope, Instant::now()));
                            }
                        }
                        SearchMode::Files => {
                            let root = self.root.clone();
                            let engine = self
                                .search_engine
                                .get_or_insert_with(|| FffSearchEngine::new(root));
                            *hits = engine.find_files(query, &self.config, scope_dir.as_deref());
                            *selected = 0;
                            selection_changed = true;
                        }
                        SearchMode::Recent => {
                            let root = self.root.clone();
                            let engine = self
                                .search_engine
                                .get_or_insert_with(|| FffSearchEngine::new(root));
                            *hits = engine.recent_files(&self.config, scope_dir.as_deref());
                            *selected = 0;
                            selection_changed = true;
                        }
                    }
                }

                if selection_changed {
                    self.update_search_preview();
                }
            }
            Overlay::None => {}
        }
        if reload_active {
            self.reload_active_file();
        }
        AppAction::None
    }
}
