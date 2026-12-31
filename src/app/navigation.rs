use super::*;

impl App {
    pub(super) fn toggle_sidebar(&mut self) {
        self.sidebar_open = !self.sidebar_open;
        self.needs_terminal_clear = true;
        if self.sidebar_open {
            self.active_pane = Pane::Sidebar;
        } else if self.active_pane == Pane::Sidebar {
            self.active_pane = Pane::Viewer;
        }
    }

    pub(super) fn switch_pane_left(&mut self) {
        match self.active_pane {
            Pane::Outline => self.active_pane = Pane::Viewer,
            Pane::Viewer if self.sidebar_open => self.active_pane = Pane::Sidebar,
            _ => {}
        }
    }

    pub(super) fn switch_pane_right(&mut self) {
        match self.active_pane {
            Pane::Sidebar => self.active_pane = Pane::Viewer,
            Pane::Viewer if self.outline_open => self.active_pane = Pane::Outline,
            _ => {}
        }
    }

    pub(super) fn cycle_pane(&mut self, forward: bool) {
        let mut panes = Vec::with_capacity(3);
        if self.sidebar_open {
            panes.push(Pane::Sidebar);
        }
        panes.push(Pane::Viewer);
        if self.outline_open {
            panes.push(Pane::Outline);
        }
        if panes.len() <= 1 {
            return;
        }
        let pos = panes
            .iter()
            .position(|&p| p == self.active_pane)
            .unwrap_or(0);
        let next = if forward {
            (pos + 1) % panes.len()
        } else {
            (pos + panes.len() - 1) % panes.len()
        };
        self.active_pane = panes[next];
    }

    pub(super) fn toggle_outline(&mut self) {
        self.outline_open = !self.outline_open;
        self.needs_terminal_clear = true;
        if !self.outline_open && self.active_pane == Pane::Outline {
            self.active_pane = Pane::Viewer;
        }
    }

    pub(super) fn toggle_fold_current(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        let path = doc.path.clone();
        let cur_idx = self
            .visual_rows
            .get(self.active_row)
            .map(|r| r.block_index)
            .unwrap_or(0);
        // Find the nearest heading at or above the active row.
        let heading_idx = doc
            .headings
            .iter()
            .rev()
            .find(|h| h.block_index <= cur_idx)
            .map(|h| h.block_index);
        if let Some(hidx) = heading_idx {
            let set = self.fold_state.entry(path).or_default();
            if !set.insert(hidx) {
                set.remove(&hidx);
            }
            self.rebuild_visual_rows();
        }
    }

    pub(super) fn fold_all(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        let set: HashSet<usize> = doc.headings.iter().map(|h| h.block_index).collect();
        self.fold_state.insert(doc.path.clone(), set);
        self.rebuild_visual_rows();
        self.status_message = "Folded all sections".to_string();
    }

    pub(super) fn unfold_all(&mut self) {
        if let Some(doc) = &self.doc {
            self.fold_state.remove(&doc.path);
            self.rebuild_visual_rows();
            self.status_message = "Unfolded all sections".to_string();
        }
    }

    pub(super) fn fold_to_level(&mut self, level: u8) {
        let Some(doc) = &self.doc else {
            return;
        };
        let set: HashSet<usize> = doc
            .headings
            .iter()
            .filter(|h| h.level >= level)
            .map(|h| h.block_index)
            .collect();
        self.fold_state.insert(doc.path.clone(), set);
        self.rebuild_visual_rows();
        self.status_message = format!("Folded headings level >= H{level}");
    }

    pub(super) fn scroll_by(&mut self, delta: isize) {
        let max_scroll = self.visual_rows.len().saturating_sub(1) as isize;
        let next = (self.scroll as isize + delta).clamp(0, max_scroll) as usize;
        self.scroll = next;
        self.active_row = next;
        self.sync_outline_to_scroll();
    }

    /// Move the active cursor row up/down, scrolling the viewport only when it hits an edge.
    pub fn move_cursor_by(&mut self, delta: isize) {
        if self.visual_rows.is_empty() {
            return;
        }
        let max_row = self.visual_rows.len().saturating_sub(1) as isize;
        let next = (self.active_row as isize + delta).clamp(0, max_row) as usize;
        self.active_row = next;

        let vh = self.viewport_height.max(1);
        if self.active_row < self.scroll {
            self.scroll = self.active_row;
        } else if self.active_row >= self.scroll + vh {
            self.scroll = self.active_row + 1 - vh;
        }
        self.sync_outline_to_scroll();
    }

    /// Scroll the viewport without moving the cursor unless it leaves the visible range.
    pub fn scroll_viewport_only(&mut self, delta: isize) {
        if self.visual_rows.is_empty() {
            return;
        }
        let vh = self.viewport_height.max(1);
        let max_scroll = self.visual_rows.len().saturating_sub(1) as isize;
        self.scroll = (self.scroll as isize + delta).clamp(0, max_scroll) as usize;

        if self.active_row < self.scroll {
            self.active_row = self.scroll;
        } else if self.active_row >= self.scroll + vh {
            self.active_row = (self.scroll + vh - 1).min(self.visual_rows.len().saturating_sub(1));
        }
        self.sync_outline_to_scroll();
    }

    /// Vertically center the active cursor row in the viewer viewport (`zz`).
    pub fn center_cursor(&mut self) {
        if self.visual_rows.is_empty() {
            return;
        }
        let vh = self.viewport_height.max(1);
        let max_scroll = self.visual_rows.len().saturating_sub(vh);
        self.scroll = self.active_row.saturating_sub(vh / 2).min(max_scroll);
    }

    /// Move cursor to top (0), middle (1), or bottom (2) of the visible viewport without scrolling (`H`/`M`/`L`).
    pub fn move_cursor_screen_pos(&mut self, pos: u8) {
        if self.visual_rows.is_empty() {
            return;
        }
        let last_row = self.visual_rows.len().saturating_sub(1);
        let vh = self.viewport_height.max(1);
        let bottom = self.scroll.saturating_add(vh - 1).min(last_row);
        self.active_row = match pos {
            0 => self.scroll.min(last_row),
            1 => (self.scroll + bottom) / 2,
            _ => bottom,
        };
        self.sync_outline_to_scroll();
    }

    /// Jump cursor to the next heading below the current active row (`]]`).
    pub fn jump_next_header(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        let cur_line = self.current_source_line();
        if let Some(target_line) = doc
            .headings
            .iter()
            .find(|h| h.source_line > cur_line)
            .map(|h| h.source_line)
        {
            self.scroll_to_source_line(target_line);
        }
    }

    /// Jump cursor to the previous heading above the current active row (`[[`).
    pub fn jump_prev_header(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        let cur_line = self.current_source_line();
        if let Some(target_line) = doc
            .headings
            .iter()
            .rev()
            .find(|h| h.source_line < cur_line)
            .map(|h| h.source_line)
        {
            self.scroll_to_source_line(target_line);
        }
    }

    pub(super) fn scroll_to_bottom(&mut self) {
        let end = self
            .visual_rows
            .len()
            .saturating_sub(self.viewport_height.max(1));
        self.scroll = end;
        self.active_row = self.visual_rows.len().saturating_sub(1);
        self.sync_outline_to_scroll();
    }

    pub(super) fn scroll_to_source_line(&mut self, line: usize) {
        if let Some(pos) = self.visual_rows.iter().position(|r| r.source_line >= line) {
            self.scroll = pos;
            self.active_row = pos;
            self.sync_outline_to_scroll();
        }
    }

    /// Highlight the Outline heading matching the current reading position.
    pub fn sync_outline_to_scroll(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        if doc.headings.is_empty() {
            return;
        }
        if self.active_row == 0 {
            self.outline_selected = 0;
            return;
        }
        // Skip blank/padding rows between headings so Outline never jumps back to start mid-document.
        if let Some(row) = self.visual_rows.get(self.active_row)
            && (matches!(row.kind, crate::markdown::VisualRowKind::HeadingPad)
                || row.plain_text.is_empty())
        {
            return;
        }
        let line = self.current_source_line();
        if let Some(idx) = active_outline_index(&doc.headings, line) {
            self.outline_selected = idx;
        }
    }

    pub fn current_source_line(&self) -> usize {
        self.visual_rows
            .get(self.active_row)
            .or_else(|| self.visual_rows.get(self.scroll))
            .map(|r| r.source_line)
            .unwrap_or(1)
    }

    pub fn total_source_lines(&self) -> usize {
        self.doc
            .as_ref()
            .map(|d| d.raw_text.lines().count().max(1))
            .unwrap_or(1)
    }

    pub fn scroll_percent(&self) -> u16 {
        let total = self.visual_rows.len();
        if total <= 1 {
            return 100;
        }
        let end = self.scroll.saturating_add(self.viewport_height).min(total);
        ((end as u32 * 100) / total as u32).clamp(1, 100) as u16
    }

    pub(super) fn recompute_in_file_matches(&mut self) {
        self.search_matches.clear();
        let Some(q) = self.in_file_query.as_deref() else {
            return;
        };
        let q_low = q.to_ascii_lowercase();
        if q_low.is_empty() {
            return;
        }
        for (idx, row) in self.visual_rows.iter().enumerate() {
            if row.plain_text.to_ascii_lowercase().contains(&q_low) {
                self.search_matches.push(idx);
            }
        }
        self.match_cursor = 0;
    }

    pub(super) fn jump_search_match(&mut self, forward: bool) {
        if self.search_matches.is_empty() {
            return;
        }
        if forward {
            self.match_cursor = (self.match_cursor + 1) % self.search_matches.len();
        } else {
            self.match_cursor = if self.match_cursor == 0 {
                self.search_matches.len() - 1
            } else {
                self.match_cursor - 1
            };
        }
        let target = self.search_matches[self.match_cursor];
        self.scroll = target;
        self.active_row = target;
        self.sync_outline_to_scroll();
        self.status_message = format!(
            "Match {}/{}",
            self.match_cursor + 1,
            self.search_matches.len()
        );
    }

    pub(super) fn current_jump_point(&self) -> Option<JumpPoint> {
        let doc = self.doc.as_ref()?;
        Some(JumpPoint {
            path: doc.path.clone(),
            source_line: self.current_source_line(),
            scroll: self.scroll,
            active_row: self.active_row,
        })
    }

    pub(super) fn push_jump_history(&mut self) {
        if let Some(jp) = self.current_jump_point() {
            self.history_back.push(jp);
            self.history_forward.clear();
        }
    }

    pub(super) fn restore_jump_point(&mut self, jp: JumpPoint) {
        let same_file = self.doc.as_ref().is_some_and(|d| d.path == jp.path);
        if !same_file {
            self.open_file(&jp.path, None, false);
        }
        let max_idx = self.visual_rows.len().saturating_sub(1);
        if jp.active_row <= max_idx && jp.scroll <= max_idx {
            self.scroll = jp.scroll;
            self.active_row = jp.active_row;
            self.sync_outline_to_scroll();
        } else {
            self.scroll_to_source_line(jp.source_line);
        }
    }

    pub(super) fn jump_back(&mut self) {
        if let Some(prev) = self.history_back.pop() {
            if let Some(cur) = self.current_jump_point() {
                self.history_forward.push(cur);
            }
            self.restore_jump_point(prev);
        }
    }

    pub(super) fn jump_forward(&mut self) {
        if let Some(next) = self.history_forward.pop() {
            if let Some(cur) = self.current_jump_point() {
                self.history_back.push(cur);
            }
            self.restore_jump_point(next);
        }
    }

    pub(super) fn toggle_task_at_cursor(&mut self, cycle_all: bool) -> bool {
        if self.active_pane != Pane::Viewer {
            return false;
        }
        let Some(row) = self.visual_rows.get(self.active_row) else {
            return false;
        };
        let Some(doc) = &self.doc else {
            return false;
        };
        let Some(DocBlock::ListItem {
            task: Some(cur),
            source_line,
            ..
        }) = doc.blocks.get(row.block_index)
        else {
            return false;
        };
        let next = if cycle_all {
            match *cur {
                ' ' => 'x',
                'x' => '?',
                '?' => '/',
                _ => ' ',
            }
        } else if *cur == 'x' {
            ' '
        } else {
            'x'
        };
        let path = doc.path.clone();
        let line_no = *source_line;
        let Ok(raw) = fs::read_to_string(&path) else {
            return false;
        };
        let Some(updated) = replace_task_marker_on_line(&raw, line_no, next) else {
            return false;
        };
        if fs::write(&path, updated).is_ok() {
            self.reload_active_file();
            self.status_message = format!("Task marked [{next}]");
            return true;
        }
        false
    }

    pub(super) fn activate_link_at_cursor(&mut self) {
        if self.toggle_task_at_cursor(false) {
            return;
        }
        let Some(row) = self
            .visual_rows
            .get(self.active_row)
            .or_else(|| self.visual_rows.get(self.scroll))
        else {
            return;
        };
        if let Some(link) = row
            .link_spans
            .first()
            .map(|l| l.target.clone())
            .or_else(|| row.links.first().cloned())
        {
            self.follow_link(&link);
        } else if matches!(row.kind, crate::markdown::VisualRowKind::Heading { .. }) {
            self.toggle_fold_current();
        }
    }

    pub fn follow_link(&mut self, link: &str) {
        if let Some(row_str) = link.strip_prefix("heading:") {
            if let Ok(row_idx) = row_str.parse::<usize>()
                && row_idx < self.visual_rows.len()
            {
                if self.active_row == row_idx {
                    self.toggle_fold_current();
                } else {
                    self.push_jump_history();
                    self.active_row = row_idx;
                    self.sync_outline_to_scroll();
                    self.status_message = "Jumped to heading".to_string();
                }
            }
            return;
        }

        if link.starts_with("http://") || link.starts_with("https://") {
            match open_external(link) {
                Ok(_) => self.status_message = format!("Opened link: {link}"),
                Err(e) => self.status_message = format!("Failed to open link ({e}): {link}"),
            }
            return;
        }

        if let Some(wiki_raw) = link.strip_prefix("wikilink:") {
            let (page_part, anchor_part) = match wiki_raw.split_once('#') {
                Some((p, a)) => (p.trim(), Some(a.trim()).filter(|s| !s.is_empty())),
                None => (wiki_raw.trim(), None),
            };
            if page_part.is_empty() {
                if let Some(anchor) = anchor_part {
                    self.push_jump_history();
                    self.jump_to_heading_anchor(anchor);
                }
                return;
            }
            if let Some(path) = self.resolve_wikilink(page_part) {
                self.open_file(&path, None, true);
                if let Some(anchor) = anchor_part {
                    self.jump_to_heading_anchor(anchor);
                }
                return;
            }
            self.status_message = format!("Wikilink not found: [[{wiki_raw}]]");
            return;
        }

        if let Some(anchor) = link.strip_prefix('#') {
            self.push_jump_history();
            self.jump_to_heading_anchor(&percent_decode(anchor));
            return;
        }

        let trimmed = link
            .trim()
            .strip_prefix('<')
            .and_then(|s| s.strip_suffix('>'))
            .unwrap_or(link.trim());
        let without_scheme = trimmed.strip_prefix("file://").unwrap_or(trimmed);
        let (raw_path, anchor_part) = match without_scheme.split_once('#') {
            Some((p, a)) => (p, Some(percent_decode(a)).filter(|s| !s.is_empty())),
            None => (without_scheme, None),
        };
        let clean = percent_decode(raw_path);
        let mut candidates = Vec::new();
        if Path::new(&clean).is_absolute() {
            candidates.push(PathBuf::from(&clean));
        } else {
            if let Some(doc) = &self.doc
                && let Some(parent) = doc.path.parent()
            {
                candidates.push(parent.join(&clean));
            }
            candidates.push(self.root.join(&clean));
        }

        // Case-insensitive filename fallback under root if exact path is missing.
        let found = candidates.into_iter().find(|c| c.is_file()).or_else(|| {
            let needle = clean.to_ascii_lowercase();
            let base = Path::new(&clean)
                .file_name()?
                .to_str()?
                .to_ascii_lowercase();
            search::walk_markdown_files(&self.root, &self.root, &self.config)
                .into_iter()
                .find(|p| {
                    p.to_string_lossy().to_ascii_lowercase().ends_with(&needle)
                        || p.file_name()
                            .and_then(|s| s.to_str())
                            .is_some_and(|s| s.to_ascii_lowercase() == base)
                })
        });

        if let Some(candidate) = found {
            if self.config.is_markdown_path(&candidate) {
                self.open_file(&candidate, None, true);
                if let Some(anchor) = anchor_part {
                    self.jump_to_heading_anchor(&anchor);
                }
            } else if is_external_open_ext(&candidate) {
                match open_external(&candidate) {
                    Ok(_) => {
                        self.status_message = format!("Opened externally: {}", candidate.display())
                    }
                    Err(e) => {
                        self.status_message =
                            format!("Failed to open ({e}): {}", candidate.display())
                    }
                }
            } else {
                self.pending_editor = Some((candidate, 1));
            }
            return;
        }
        self.status_message = format!("Link target not found: {link}");
    }

    pub(super) fn jump_to_heading_anchor(&mut self, anchor: &str) {
        let wanted = heading_slug(anchor);
        let found = self.doc.as_ref().and_then(|d| {
            d.headings
                .iter()
                .find(|h| heading_slug(&h.text) == wanted)
                .map(|h| h.source_line)
        });
        if let Some(line) = found {
            self.scroll_to_source_line(line);
            self.status_message = format!("Jumped to #{anchor}");
        } else {
            self.status_message = format!("Anchor not found: #{anchor}");
        }
    }

    pub(super) fn resolve_wikilink(&self, page: &str) -> Option<PathBuf> {
        let has_ext = Path::new(page).extension().is_some();
        let candidates = if has_ext {
            vec![page.to_string()]
        } else {
            let mut v = vec![format!("{page}.md")];
            for ext in &self.config.markdown_extensions {
                let c = format!("{page}.{ext}");
                if !v.contains(&c) {
                    v.push(c);
                }
            }
            v
        };

        // 1. Check relative to current document's directory first.
        if let Some(parent) = self.doc.as_ref().and_then(|d| d.path.parent()) {
            for name in &candidates {
                let p = parent.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
        }

        // 2. Check relative to workspace root.
        for name in &candidates {
            let p = self.root.join(name);
            if p.is_file() {
                return Some(p);
            }
        }

        // 3. Fallback search by filename stem across Markdown files under root.
        let needle = Path::new(page)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(page)
            .to_ascii_lowercase();
        let files = search::walk_markdown_files(&self.root, &self.root, &self.config);
        files.into_iter().find(|p| {
            p.file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case(&needle))
                || p.file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case(&needle))
        })
    }

    /// Populate 1- or 2-character home-row hint labels over all visible links and headings (`fl`).
    pub fn activate_link_hints(&mut self) {
        let start = self.scroll.min(self.visual_rows.len());
        let end = (start + self.viewport_height.max(1)).min(self.visual_rows.len());
        let mut raw_targets: Vec<(usize, usize, String)> = Vec::new();
        for (abs_idx, row) in self.visual_rows[start..end].iter().enumerate() {
            let row_idx = start + abs_idx;
            if matches!(row.kind, crate::markdown::VisualRowKind::Heading { .. })
                && row.link_spans.is_empty()
            {
                raw_targets.push((row_idx, 0, format!("heading:{row_idx}")));
            } else {
                for ls in &row.link_spans {
                    raw_targets.push((row_idx, ls.start_col, ls.target.clone()));
                }
            }
        }
        if raw_targets.is_empty() {
            self.link_hints_active = false;
            self.link_hints.clear();
            self.link_hint_input.clear();
            self.status_message = "No visible links".to_string();
            return;
        }
        let labels = generate_hint_labels(raw_targets.len());
        self.link_hints = raw_targets
            .into_iter()
            .zip(labels)
            .map(|((row_index, col, target), label)| LinkHint {
                row_index,
                col,
                target,
                label,
            })
            .collect();
        self.link_hint_input.clear();
        self.link_hints_active = true;
        self.status_message = "Hint mode: type label (Esc to cancel)".to_string();
    }

    pub(super) fn yank_current_section(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        let cur_idx = self
            .visual_rows
            .get(self.active_row)
            .map(|r| r.block_index)
            .unwrap_or(0);
        let start = doc.headings.iter().rev().find(|h| h.block_index <= cur_idx);
        let (start_idx, level) = match start {
            Some(h) => (h.block_index, h.level),
            None => (0, 0),
        };
        let end_idx = doc
            .headings
            .iter()
            .find(|h| h.block_index > start_idx && (level == 0 || h.level <= level))
            .map(|h| h.block_index)
            .unwrap_or(doc.blocks.len());
        let text = doc.blocks[start_idx..end_idx]
            .iter()
            .map(DocBlock::plain_text)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        self.copy_to_clipboard(&text, "Copied section to clipboard");
    }

    pub fn visual_selection_range(&self) -> Option<(usize, usize)> {
        let sel = self.visual_selection?;
        if self.visual_rows.is_empty() {
            return None;
        }
        let max_idx = self.visual_rows.len() - 1;
        let a = sel.anchor.min(max_idx);
        let b = self.active_row.min(max_idx);
        Some((a.min(b), a.max(b)))
    }

    pub(super) fn yank_visual_selection(&mut self) {
        let Some((start, end)) = self.visual_selection_range() else {
            self.visual_selection = None;
            return;
        };
        let text = extract_rows_plain_text(&self.visual_rows[start..=end]);
        let count = end - start + 1;
        self.visual_selection = None;
        let msg = if count == 1 {
            "Copied 1 line to clipboard".to_string()
        } else {
            format!("Copied {count} lines to clipboard")
        };
        self.copy_to_clipboard(&text, &msg);
    }

    pub(super) fn copy_to_clipboard(&mut self, text: &str, ok_msg: &str) {
        if let Some(cb) = &mut self.clipboard
            && cb.set_text(text.to_string()).is_ok()
        {
            self.status_message = ok_msg.to_string();
            return;
        }
        // Fallback: OSC 52 terminal clipboard escape sequence (works over SSH/headless Wayland).
        use std::io::Write;
        let osc52 = format_osc52(text);
        let mut stdout = std::io::stdout();
        if stdout.write_all(osc52.as_bytes()).is_ok() && stdout.flush().is_ok() {
            self.status_message = format!("{ok_msg} (OSC 52)");
            return;
        }
        self.status_message = "Clipboard unavailable in this environment".to_string();
    }
}

/// Find the outline heading index at or immediately above `source_line`.
pub fn active_outline_index(
    headings: &[crate::markdown::HeadingEntry],
    source_line: usize,
) -> Option<usize> {
    headings
        .iter()
        .enumerate()
        .rev()
        .find(|(_, h)| h.source_line <= source_line)
        .map(|(idx, _)| idx)
        .or_else(|| (!headings.is_empty()).then_some(0))
}

/// Replace a Markdown task checkbox marker (`[ ]`, `[x]`, `[?]`, `[/]`) on a 1-indexed line.
pub fn replace_task_marker_on_line(
    raw: &str,
    source_line: usize,
    new_state: char,
) -> Option<String> {
    let mut lines: Vec<String> = raw.split('\n').map(ToOwned::to_owned).collect();
    let line = lines.get_mut(source_line.checked_sub(1)?)?;
    for pat in ["[ ]", "[x]", "[X]", "[?]", "[/]"] {
        if let Some(pos) = line.find(pat) {
            line.replace_range(pos..pos + 3, &format!("[{new_state}]"));
            return Some(lines.join("\n"));
        }
    }
    None
}

/// Decode `%XX` sequences (e.g. `%20` → space) in local Markdown link paths/anchors.
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((h << 4) | l);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub(super) fn is_external_open_ext(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "pdf"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "svg"
            | "bmp"
            | "ico"
            | "mp3"
            | "mp4"
            | "mkv"
            | "webm"
            | "wav"
            | "ogg"
            | "zip"
            | "tar"
            | "gz"
            | "xz"
            | "7z"
            | "doc"
            | "docx"
            | "xls"
            | "xlsx"
            | "ppt"
            | "pptx"
            | "odt"
            | "ods"
            | "odp"
            | "epub"
    )
}

/// Convert a Markdown heading or fragment into a lowercase hyphenated anchor slug.
pub fn heading_slug(raw: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in raw.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            last_dash = false;
        } else if (ch.is_whitespace() || ch == '-' || ch == '_') && !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    slug
}

/// Assign 1-char home-row labels when `count <= 26`, otherwise 2-char home-row combinations.
pub fn generate_hint_labels(count: usize) -> Vec<String> {
    const KEYS: &[char] = &[
        'a', 's', 'd', 'f', 'j', 'k', 'l', 'g', 'h', 'q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o',
        'p', 'z', 'x', 'c', 'v', 'b', 'n', 'm',
    ];
    if count <= KEYS.len() {
        return KEYS.iter().take(count).map(|c| c.to_string()).collect();
    }
    let mut out = Vec::with_capacity(count);
    'outer: for a in KEYS {
        for b in KEYS {
            out.push(format!("{a}{b}"));
            if out.len() >= count {
                break 'outer;
            }
        }
    }
    out
}

/// Extract plain visible text from a slice of rendered `VisualRow`s.
pub(super) fn extract_rows_plain_text(rows: &[VisualRow]) -> String {
    use crate::markdown::VisualRowKind;
    rows.iter()
        .filter(|r| !matches!(r.kind, VisualRowKind::HeadingPad))
        .map(|row| match &row.kind {
            VisualRowKind::Heading { text, .. } => text.clone(),
            _ => row
                .line
                .spans
                .iter()
                .map(|s| s.content.as_ref())
                .collect::<String>()
                .trim_end()
                .to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Format an OSC 52 escape sequence for copying `text` to the system clipboard.
pub(super) fn format_osc52(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", base64_encode(text.as_bytes()))
}

pub(super) fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub(super) fn open_external(
    target: impl AsRef<std::ffi::OsStr>,
) -> std::io::Result<std::process::Child> {
    let cmd = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(cmd)
        .arg(target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
}
