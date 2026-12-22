//! Text editing, clipboard, indentation, and auto-close operations for `MDOxideEditor`.

use super::cursor::{Cursor, Selection};
use super::editor::MDOxideEditor;
use super::grapheme;
use super::input::InputHandler;

#[allow(dead_code)]
impl MDOxideEditor {
    /// Deletes text from all selections that have a range.
    /// Returns true if any text was deleted.
    ///
    /// Computes adjusted cursor coordinates in ascending order via accumulated
    /// `(line_delta, same_line_col_delta)` and clamps to valid buffer bounds.
    pub fn delete_selection(&mut self) -> bool {
        if !self.has_any_selection() {
            return false;
        }

        // Snapshot selections with original indices and char ranges BEFORE mutating buffer.
        let mut entries: Vec<(usize, Selection, usize, usize)> = self
            .selections
            .iter()
            .enumerate()
            .map(|(idx, &sel)| {
                let (start, end) = sel.ordered();
                let start_char = InputHandler::cursor_to_char_pos(&self.buffer, &start);
                let end_char = InputHandler::cursor_to_char_pos(&self.buffer, &end);
                (idx, sel, start_char, end_char)
            })
            .collect();

        // Sort ascending by ordered start position for delta accumulation.
        entries.sort_by(|a, b| a.1.ordered().0.cmp(&b.1.ordered().0));

        // Delete ranges in descending char order so earlier offsets stay valid.
        let mut delete_ranges: Vec<(usize, usize)> = entries
            .iter()
            .filter(|(_, sel, s, e)| sel.is_range() && e > s)
            .map(|(_, _, s, e)| (*s, *e))
            .collect();
        if delete_ranges.is_empty() {
            return false;
        }
        delete_ranges.sort_by(|a, b| b.0.cmp(&a.0));

        let mut last_deleted_start = usize::MAX;
        for (start_char, end_char) in delete_ranges {
            let clamped_end = end_char.min(last_deleted_start).min(self.buffer.len());
            if start_char < clamped_end {
                self.buffer.remove(start_char, clamped_end - start_char);
                last_deleted_start = start_char;
            }
        }

        // Accumulate (line_delta, same_line_col_delta) in ascending order.
        let mut line_delta: isize = 0;
        let mut last_edit_orig_line: Option<usize> = None;
        let mut same_line_col_delta: isize = 0;
        let mut new_selections: Vec<(usize, Selection)> = Vec::with_capacity(entries.len());
        let mut min_dirty_line = usize::MAX;
        let mut max_dirty_line = 0usize;

        for (orig_idx, sel, _, _) in entries {
            let (start, end) = sel.ordered();
            let new_line = (start.line as isize + line_delta).max(0) as usize;
            let new_col = if last_edit_orig_line == Some(start.line) {
                (start.column as isize + same_line_col_delta).max(0) as usize
            } else {
                start.column
            };
            let collapsed = self.clamp_cursor(Cursor::new(new_line, new_col));
            min_dirty_line = min_dirty_line.min(collapsed.line);
            max_dirty_line = max_dirty_line.max(collapsed.line);
            new_selections.push((orig_idx, Selection::collapsed(collapsed)));

            if sel.is_range() {
                if start.line == end.line {
                    let deleted_cols = end.column.saturating_sub(start.column) as isize;
                    if last_edit_orig_line == Some(end.line) {
                        same_line_col_delta -= deleted_cols;
                    } else {
                        last_edit_orig_line = Some(end.line);
                        same_line_col_delta = -deleted_cols;
                    }
                } else {
                    line_delta -= (end.line - start.line) as isize;
                    last_edit_orig_line = Some(end.line);
                    same_line_col_delta = collapsed.column as isize - end.column as isize;
                }
            }
        }

        let old_primary = self.primary_selection_index;
        let new_primary_pos = new_selections
            .iter()
            .position(|(orig_idx, _)| *orig_idx == old_primary)
            .unwrap_or(0);

        self.selections = new_selections.into_iter().map(|(_, s)| s).collect();
        if self.selections.is_empty() {
            self.selections.push(Selection::start());
            self.primary_selection_index = 0;
        } else {
            self.primary_selection_index = new_primary_pos.min(self.selections.len() - 1);
        }

        self.merge_overlapping_selections();
        if min_dirty_line <= max_dirty_line {
            self.mark_lines_dirty(min_dirty_line, max_dirty_line);
        }
        true
    }

    /// Paste text at all cursors (used by the context menu).
    pub fn paste_text(&mut self, text: &str) {
        self.insert_text_at_all_cursors(text);
    }

    /// Inserts text at all cursor positions, placing each cursor at `cursor_offset`
    /// characters from the start of the inserted text.
    ///
    /// Adjusts all cursor coordinates in ascending order using accumulated
    /// `(line_delta, same_line_col_delta)` and clamps to valid buffer bounds.
    pub(super) fn insert_text_at_all_cursors_with_offset(
        &mut self,
        text: &str,
        cursor_offset: usize,
    ) {
        if text.is_empty() {
            return;
        }

        // First delete any selections
        self.delete_selection();

        let text_chars = text.chars().count();
        let clamped_offset = cursor_offset.min(text_chars);
        let inserted_lines = text.bytes().filter(|&b| b == b'\n').count();
        let last_segment_chars = text.rsplit('\n').next().unwrap_or("").chars().count();

        // Compute prefix metrics for cursor placement when cursor_offset < text_chars
        let (offset_lines, offset_last_col) = if clamped_offset == text_chars {
            (inserted_lines, last_segment_chars)
        } else {
            let prefix_byte_end =
                crate::string_utils::char_index_to_byte_index(text, clamped_offset);
            let prefix = &text[..prefix_byte_end];
            (
                prefix.bytes().filter(|&b| b == b'\n').count(),
                prefix.rsplit('\n').next().unwrap_or("").chars().count(),
            )
        };

        // Snapshot cursors before mutating buffer
        let mut entries: Vec<(usize, Cursor, usize)> = self
            .selections
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let char_pos = InputHandler::cursor_to_char_pos(&self.buffer, &s.head);
                (i, s.head, char_pos)
            })
            .collect();

        // Sort descending by char_pos for buffer mutation
        entries.sort_by(|a, b| b.2.cmp(&a.2));
        for &(_, _, char_pos) in &entries {
            self.buffer.insert(char_pos, text);
        }

        // Sort ascending by cursor position for delta accumulation
        entries.sort_by(|a, b| a.1.cmp(&b.1));

        let mut line_delta: isize = 0;
        let mut last_edit_orig_line: Option<usize> = None;
        let mut same_line_col_delta: isize = 0;
        let mut min_dirty_line = usize::MAX;
        let mut max_dirty_line = 0usize;
        let mut updated: Vec<(usize, Selection)> = Vec::with_capacity(entries.len());

        for (orig_idx, orig_cursor, _) in entries {
            let ins_line = (orig_cursor.line as isize + line_delta).max(0) as usize;
            let ins_col = if last_edit_orig_line == Some(orig_cursor.line) {
                (orig_cursor.column as isize + same_line_col_delta).max(0) as usize
            } else {
                orig_cursor.column
            };

            let target_line = ins_line + offset_lines;
            let target_col = if offset_lines == 0 {
                ins_col + offset_last_col
            } else {
                offset_last_col
            };
            let new_cursor = self.clamp_cursor(Cursor::new(target_line, target_col));
            min_dirty_line = min_dirty_line.min(ins_line);
            max_dirty_line = max_dirty_line.max(ins_line + inserted_lines);
            updated.push((orig_idx, Selection::collapsed(new_cursor)));

            if inserted_lines == 0 {
                if last_edit_orig_line == Some(orig_cursor.line) {
                    same_line_col_delta += last_segment_chars as isize;
                } else {
                    last_edit_orig_line = Some(orig_cursor.line);
                    same_line_col_delta = last_segment_chars as isize;
                }
            } else {
                line_delta += inserted_lines as isize;
                last_edit_orig_line = Some(orig_cursor.line);
                same_line_col_delta = last_segment_chars as isize - orig_cursor.column as isize;
            }
        }

        for (sel_idx, sel) in updated {
            if let Some(slot) = self.selections.get_mut(sel_idx) {
                *slot = sel;
            }
        }

        self.merge_overlapping_selections();
        if min_dirty_line <= max_dirty_line {
            self.mark_lines_dirty(min_dirty_line, max_dirty_line);
        }
        self.view
            .ensure_line_visible(self.primary_selection().head.line, self.buffer.line_count());
    }

    /// Inserts text at all cursor positions with proper offset adjustment.
    pub(super) fn insert_text_at_all_cursors(&mut self, text: &str) {
        self.insert_text_at_all_cursors_with_offset(text, text.chars().count());
    }

    /// Indent (Tab) or outdent (Shift+Tab) the selected lines / current lines.
    ///
    /// - Any non-empty selection indents whole lines without replacing text.
    /// - Shift+Tab removes one leading hard tab, else up to `tab_size` spaces.
    /// - A collapsed caret with Tab inserts the configured indent unit at the caret.
    pub(super) fn handle_tab_key(&mut self, outdent: bool) {
        if !outdent && !self.selections.iter().any(|sel| sel.is_range()) {
            let unit = if self.use_spaces_for_tab {
                " ".repeat(self.tab_size.max(1))
            } else {
                "\t".to_string()
            };
            self.insert_text_at_all_cursors(&unit);
            return;
        }

        // Collect every line touched by a selection or caret.
        let mut lines: Vec<usize> = Vec::new();
        for sel in &self.selections {
            let (start, end) = sel.ordered();
            let start_line = start.line;
            let end_line = if sel.is_range() && end.column == 0 && end.line > start.line {
                end.line - 1
            } else {
                end.line
            };
            for line in start_line..=end_line {
                if !lines.contains(&line) {
                    lines.push(line);
                }
            }
        }
        lines.sort_unstable();

        let line_starts: Vec<(usize, usize)> = lines
            .iter()
            .filter_map(|&line| {
                self.buffer
                    .try_line_to_char(line)
                    .map(|start| (line, start))
            })
            .collect();

        // Measure removals before mutating.
        let mut removed: Vec<(usize, usize)> = Vec::new();
        if outdent {
            let tab_size = self.tab_size.max(1);
            for &(line, start) in &line_starts {
                let end = (start + tab_size + 1).min(self.buffer.len());
                let text = self.buffer.slice(start, end);
                let count = if text.starts_with('\t') {
                    1
                } else {
                    text.chars()
                        .take_while(|ch| *ch == ' ')
                        .take(tab_size)
                        .count()
                };
                if count > 0 {
                    removed.push((line, count));
                }
            }
        }

        // Mutate bottom-up so earlier line offsets stay valid.
        for &(line, start) in line_starts.iter().rev() {
            if outdent {
                let count = removed
                    .iter()
                    .find(|(removed_line, _)| *removed_line == line)
                    .map(|(_, count)| *count)
                    .unwrap_or(0);
                if count > 0 {
                    self.buffer.remove(start, count);
                }
            } else {
                let unit = if self.use_spaces_for_tab {
                    " ".repeat(self.tab_size.max(1))
                } else {
                    "\t".to_string()
                };
                self.buffer.insert(start, &unit);
            }
        }

        let indent_len = if self.use_spaces_for_tab {
            self.tab_size.max(1)
        } else {
            1
        };
        let adjust = |cursor: Cursor| -> Cursor {
            let column = if outdent {
                let count = removed
                    .iter()
                    .find(|(line, _)| *line == cursor.line)
                    .map(|(_, count)| *count)
                    .unwrap_or(0);
                cursor.column.saturating_sub(count)
            } else {
                cursor.column
                    + if line_starts.iter().any(|(line, _)| *line == cursor.line) {
                        indent_len
                    } else {
                        0
                    }
            };
            Cursor {
                line: cursor.line,
                column,
            }
        };

        self.selections = self
            .selections
            .iter()
            .map(|sel| Selection {
                anchor: adjust(sel.anchor),
                head: adjust(sel.head),
            })
            .collect();
        self.merge_overlapping_selections();
        if let (Some(&(first_line, _)), Some(&(last_line, _))) =
            (line_starts.first(), line_starts.last())
        {
            self.mark_lines_dirty(first_line, last_line);
        } else {
            let line = self.primary_selection().head.line;
            self.mark_lines_dirty(line, line);
        }
        self.view
            .ensure_line_visible(self.primary_selection().head.line, self.buffer.line_count());
    }

    /// Publish the current primary selection on Linux (150 ms debounce).
    #[cfg(target_os = "linux")]
    pub fn publish_primary_selection_if_due(&mut self) {
        let Some(selection) = self
            .selections
            .iter()
            .find(|selection| selection.is_range())
        else {
            return;
        };
        let (start, end) = selection.ordered();
        let start = InputHandler::cursor_to_char_pos(&self.buffer, &start);
        let end = InputHandler::cursor_to_char_pos(&self.buffer, &end);
        if start >= end || end > self.buffer.len() {
            return;
        }

        let current_version = self.buffer.version();
        let selection_changed = self.primary_last_range != Some((start, end));
        let content_version_changed = self.primary_last_content_version != current_version;
        if !selection_changed && !content_version_changed {
            return;
        }

        // Check debounce window before slicing buffer text.
        if let Some(last) = self.primary_last_publish {
            if last.elapsed() < std::time::Duration::from_millis(150) {
                return;
            }
        }

        let text = self.buffer.slice(start, end);
        if !should_publish_primary(
            self.primary_last_published.as_deref(),
            &text,
            self.primary_last_publish.map(|instant| instant.elapsed()),
        ) {
            self.primary_last_range = Some((start, end));
            self.primary_last_content_version = current_version;
            return;
        }

        use arboard::{Clipboard, LinuxClipboardKind, SetExtLinux};
        let Ok(mut clipboard) = Clipboard::new() else {
            return;
        };
        if clipboard
            .set()
            .clipboard(LinuxClipboardKind::Primary)
            .text(text.clone())
            .is_ok()
        {
            self.primary_last_published = Some(text);
            self.primary_last_range = Some((start, end));
            self.primary_last_content_version = current_version;
            self.primary_last_publish = Some(std::time::Instant::now());
        }
    }

    /// Performs backspace at all cursor positions with proper offset adjustment.
    ///
    /// Deletes the full grapheme cluster before each cursor, correctly handling
    /// multi-char clusters (emoji ZWJ, Bengali conjuncts, combining marks, etc.).
    pub(super) fn backspace_at_all_cursors(&mut self) {
        if self.selections.iter().any(|s| s.is_range()) {
            self.delete_selection();
            return;
        }

        // Capture original char positions BEFORE any modifications.
        let original_positions: Vec<(usize, usize)> = self
            .selections
            .iter()
            .enumerate()
            .map(|(idx, s)| (idx, InputHandler::cursor_to_char_pos(&self.buffer, &s.head)))
            .collect();

        // For each cursor compute the grapheme-aware deletion range:
        //   (delete_start_char_pos, delete_length)
        let mut delete_ranges: Vec<(usize, usize)> = Vec::new();
        for (_, char_pos) in &original_positions {
            if *char_pos == 0 {
                continue;
            }
            let cursor = self.char_pos_to_cursor(*char_pos);
            let grapheme_chars = if cursor.column > 0 {
                if let Some(line) = self.buffer.get_line(cursor.line) {
                    let stripped = grapheme::line_text_stripped(&line);
                    let prev = grapheme::prev_grapheme_boundary(stripped, cursor.column);
                    cursor.column - prev
                } else {
                    1
                }
            } else {
                // Join a full CRLF pair, not just the LF half.
                if *char_pos >= 2 && self.buffer.slice(*char_pos - 2, *char_pos) == "\r\n" {
                    2
                } else {
                    1
                }
            };
            let start = char_pos.saturating_sub(grapheme_chars);
            delete_ranges.push((start, grapheme_chars));
        }

        // Deduplicate overlapping ranges, sort descending to delete end-first.
        delete_ranges.sort_by(|a, b| b.0.cmp(&a.0));
        delete_ranges.dedup();

        for &(start, len) in &delete_ranges {
            let end = (start + len).min(self.buffer.len());
            if start < end {
                self.buffer.remove(start, end - start);
            }
        }

        // Sort ascending for offset calculation.
        delete_ranges.sort_by_key(|&(start, _)| start);

        let new_selections: Vec<Selection> = original_positions
            .iter()
            .map(|(_idx, original_pos)| {
                let total_deleted_before: usize = delete_ranges
                    .iter()
                    .filter(|(del_start, _)| *del_start < *original_pos)
                    .map(|(_, del_len)| del_len)
                    .sum();
                let new_char_pos = original_pos
                    .saturating_sub(total_deleted_before)
                    .min(self.buffer.len());
                Selection::collapsed(self.char_pos_to_cursor(new_char_pos))
            })
            .collect();

        self.selections = new_selections;
        self.merge_overlapping_selections();
        let min_line = self
            .selections
            .iter()
            .map(|s| s.head.line)
            .min()
            .unwrap_or(0);
        let max_line = self
            .selections
            .iter()
            .map(|s| s.head.line)
            .max()
            .unwrap_or(0)
            + 1;
        self.mark_lines_dirty(min_line, max_line);

        if !self.selections.is_empty() {
            let line = self
                .primary_selection()
                .head
                .line
                .min(self.buffer.line_count().saturating_sub(1));
            self.view
                .ensure_line_visible(line, self.buffer.line_count());
        }
    }

    /// Performs forward-delete at all cursor positions with proper offset adjustment.
    ///
    /// Deletes the full grapheme cluster at each cursor position.
    pub(super) fn delete_at_all_cursors(&mut self) {
        if self.selections.iter().any(|s| s.is_range()) {
            self.delete_selection();
            return;
        }

        let original_positions: Vec<(usize, usize)> = self
            .selections
            .iter()
            .enumerate()
            .map(|(idx, s)| (idx, InputHandler::cursor_to_char_pos(&self.buffer, &s.head)))
            .collect();

        // For each cursor compute the grapheme-aware deletion range at the cursor.
        let mut delete_ranges: Vec<(usize, usize)> = Vec::new();
        for (_, char_pos) in &original_positions {
            if *char_pos >= self.buffer.len() {
                continue;
            }
            let cursor = self.char_pos_to_cursor(*char_pos);
            let line_len = InputHandler::line_length(&self.buffer, cursor.line);
            let del_len = if cursor.column < line_len {
                if let Some(line) = self.buffer.get_line(cursor.line) {
                    let stripped = grapheme::line_text_stripped(&line);
                    grapheme::next_grapheme_boundary(stripped, cursor.column) - cursor.column
                } else {
                    1
                }
            } else if *char_pos + 2 <= self.buffer.len()
                && self.buffer.slice(*char_pos, *char_pos + 2) == "\r\n"
            {
                2
            } else {
                1
            };
            delete_ranges.push((*char_pos, del_len));
        }

        delete_ranges.sort_by(|a, b| b.0.cmp(&a.0));
        delete_ranges.dedup();

        for &(start, len) in &delete_ranges {
            let end = (start + len).min(self.buffer.len());
            if start < end {
                self.buffer.remove(start, end - start);
            }
        }

        delete_ranges.sort_by_key(|&(start, _)| start);

        // Forward delete: cursor stays at same logical position, adjusted only
        // by deletions that occurred before it in the buffer.
        let new_selections: Vec<Selection> = original_positions
            .iter()
            .map(|(_idx, original_pos)| {
                let total_deleted_before: usize = delete_ranges
                    .iter()
                    .filter(|(del_start, _)| *del_start < *original_pos)
                    .map(|(_, del_len)| del_len)
                    .sum();
                let new_char_pos = original_pos
                    .saturating_sub(total_deleted_before)
                    .min(self.buffer.len());
                Selection::collapsed(self.char_pos_to_cursor(new_char_pos))
            })
            .collect();

        self.selections = new_selections;
        self.merge_overlapping_selections();
        let min_line = self
            .selections
            .iter()
            .map(|s| s.head.line)
            .min()
            .unwrap_or(0);
        let max_line = self
            .selections
            .iter()
            .map(|s| s.head.line)
            .max()
            .unwrap_or(0)
            + 1;
        self.mark_lines_dirty(min_line, max_line);

        if !self.selections.is_empty() {
            let line = self
                .primary_selection()
                .head
                .line
                .min(self.buffer.line_count().saturating_sub(1));
            self.view
                .ensure_line_visible(line, self.buffer.line_count());
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Auto-Close Brackets
    // ─────────────────────────────────────────────────────────────────────────

    /// Gets the closing bracket/quote for an opening character.
    /// Returns None if the character is not an opener.
    #[must_use]
    fn get_closing_bracket(ch: char) -> Option<char> {
        match ch {
            '(' => Some(')'),
            '[' => Some(']'),
            '{' => Some('}'),
            '"' => Some('"'),
            '\'' => Some('\''),
            '`' => Some('`'),
            _ => None,
        }
    }

    /// Checks if a character is a closing bracket/quote.
    #[must_use]
    fn is_closing_bracket(ch: char) -> bool {
        matches!(ch, ')' | ']' | '}' | '"' | '\'' | '`')
    }

    /// Gets the character at the cursor position (if any).
    #[must_use]
    fn char_at_cursor(&self) -> Option<char> {
        let cursor = self.primary_selection().head;
        let line_content = self.buffer.get_line(cursor.line)?;
        line_content.chars().nth(cursor.column)
    }

    /// Gets the character before the cursor position (if any).
    #[must_use]
    fn char_before_cursor(&self) -> Option<char> {
        let cursor = self.primary_selection().head;
        if cursor.column == 0 {
            return None;
        }
        let line_content = self.buffer.get_line(cursor.line)?;
        line_content.chars().nth(cursor.column - 1)
    }

    /// Gets the `(opener, closer)` pair when wrapping a non-empty selection.
    #[must_use]
    fn get_wrap_pair(ch: char) -> Option<(char, char)> {
        match ch {
            '(' => Some(('(', ')')),
            '[' => Some(('[', ']')),
            '{' => Some(('{', '}')),
            '"' => Some(('"', '"')),
            '\'' => Some(('\'', '\'')),
            '`' => Some(('`', '`')),
            '*' => Some(('*', '*')),
            '_' => Some(('_', '_')),
            _ => None,
        }
    }

    /// Wraps all non-empty selections with `(opener, closer)` while keeping the
    /// inner text selected (so typing `*` twice produces `**selected**`).
    fn wrap_selections_with_pair(&mut self, opener: char, closer: char) {
        let opener_str = opener.to_string();
        let closer_str = closer.to_string();

        let mut entries: Vec<(usize, Selection, usize, usize)> = self
            .selections
            .iter()
            .enumerate()
            .map(|(idx, &sel)| {
                let (start, end) = sel.ordered();
                let start_char = InputHandler::cursor_to_char_pos(&self.buffer, &start);
                let end_char = InputHandler::cursor_to_char_pos(&self.buffer, &end);
                (idx, sel, start_char, end_char)
            })
            .collect();

        // Apply mutations in descending char order so earlier offsets stay valid.
        entries.sort_by(|a, b| b.2.cmp(&a.2));
        for &(_, sel, start_char, end_char) in &entries {
            if sel.is_range() && end_char > start_char {
                self.buffer.insert(end_char, &closer_str);
                self.buffer.insert(start_char, &opener_str);
            }
        }

        // Recompute coordinates in ascending order.
        entries.sort_by(|a, b| a.1.ordered().0.cmp(&b.1.ordered().0));

        let mut last_edit_orig_line: Option<usize> = None;
        let mut same_line_col_delta: isize = 0;
        let mut min_dirty_line = usize::MAX;
        let mut max_dirty_line = 0usize;
        let mut updated: Vec<(usize, Selection)> = Vec::with_capacity(entries.len());

        for (orig_idx, sel, _, _) in entries {
            let (start, end) = sel.ordered();
            let s_col_base = if last_edit_orig_line == Some(start.line) {
                (start.column as isize + same_line_col_delta).max(0) as usize
            } else {
                start.column
            };

            if sel.is_range() {
                let new_start = self.clamp_cursor(Cursor::new(start.line, s_col_base + 1));
                let new_end = if end.line == start.line {
                    let e_col_base = if last_edit_orig_line == Some(end.line) {
                        (end.column as isize + same_line_col_delta).max(0) as usize
                    } else {
                        end.column
                    };
                    self.clamp_cursor(Cursor::new(end.line, e_col_base + 1))
                } else {
                    self.clamp_cursor(Cursor::new(end.line, end.column))
                };
                min_dirty_line = min_dirty_line.min(new_start.line);
                max_dirty_line = max_dirty_line.max(new_end.line);
                updated.push((orig_idx, Selection::new(new_start, new_end)));

                if last_edit_orig_line == Some(end.line) {
                    same_line_col_delta += 2;
                } else {
                    last_edit_orig_line = Some(end.line);
                    same_line_col_delta = 2;
                }
            } else {
                let collapsed = self.clamp_cursor(Cursor::new(start.line, s_col_base));
                updated.push((orig_idx, Selection::collapsed(collapsed)));
            }
        }

        for (sel_idx, sel) in updated {
            if let Some(slot) = self.selections.get_mut(sel_idx) {
                *slot = sel;
            }
        }

        self.merge_overlapping_selections();
        if min_dirty_line <= max_dirty_line {
            self.mark_lines_dirty(min_dirty_line, max_dirty_line);
        }
        self.view
            .ensure_line_visible(self.primary_selection().head.line, self.buffer.line_count());
    }

    /// Handles auto-close bracket insertion, skip-over, and selection wrapping.
    ///
    /// Returns true if the character was handled (wrap, auto-close, or skip-over),
    /// false if normal insertion should proceed.
    pub(super) fn handle_auto_close(&mut self, ch: char) -> bool {
        if !self.auto_close_brackets {
            return false;
        }

        // Case 0: Wrap non-empty selection(s) with matching pair (including *, _, `, quotes, brackets)
        if self.has_any_selection() {
            if let Some((opener, closer)) = Self::get_wrap_pair(ch) {
                self.wrap_selections_with_pair(opener, closer);
                return true;
            }
        }

        // Case 1: Skip-over - typing a closer when next char is the same closer
        if Self::is_closing_bracket(ch) {
            if let Some(next_char) = self.char_at_cursor() {
                if next_char == ch {
                    // Just move cursor forward, don't insert
                    self.move_all_cursors_right();
                    return true;
                }
            }
        }

        // Case 2: Auto-pair insertion - typing an opener
        if let Some(closer) = Self::get_closing_bracket(ch) {
            // Smart handling for quotes: don't auto-close after alphanumeric
            // (to avoid interfering with contractions like "don't")
            if matches!(ch, '"' | '\'' | '`') {
                if let Some(prev_char) = self.char_before_cursor() {
                    if prev_char.is_alphanumeric() {
                        return false; // Let normal insertion handle it
                    }
                }
            }

            // Insert opener + closer, position cursor between them
            self.insert_text_at_all_cursors_with_offset(&format!("{}{}", ch, closer), 1);
            return true;
        }

        false
    }

    /// Moves all cursors one grapheme cluster to the right (for skip-over).
    fn move_all_cursors_right(&mut self) {
        for sel in &mut self.selections {
            let line_len = self
                .buffer
                .get_line(sel.head.line)
                .map(|l| l.trim_end_matches(['\r', '\n']).chars().count())
                .unwrap_or(0);

            if sel.head.column < line_len {
                let new_col = self
                    .buffer
                    .get_line(sel.head.line)
                    .map(|l| {
                        let stripped = grapheme::line_text_stripped(&l);
                        grapheme::next_grapheme_boundary(stripped, sel.head.column)
                    })
                    .unwrap_or(sel.head.column + 1);
                sel.head.column = new_col;
                sel.anchor = sel.head;
            }
        }
        self.view
            .ensure_line_visible(self.primary_selection().head.line, self.buffer.line_count());
    }
}

#[cfg(any(target_os = "linux", test))]
pub(super) fn should_publish_primary(
    last_published: Option<&str>,
    current: &str,
    elapsed: Option<std::time::Duration>,
) -> bool {
    !current.is_empty()
        && last_published != Some(current)
        && elapsed.map_or(true, |elapsed| {
            elapsed >= std::time::Duration::from_millis(150)
        })
}
