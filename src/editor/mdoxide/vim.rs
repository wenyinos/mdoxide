//! Vim modal editing support for MDOxideEditor.
//!
//! Provides Normal/Insert/Visual mode keybindings with mode indicator.
//! Activated via the `vim_mode` setting. When disabled, the editor
//! uses standard (non-modal) keybindings.

use egui::Key;

use super::buffer::TextBuffer;
use super::cursor::{Cursor, Selection};
use super::grapheme::{line_text_stripped, next_grapheme_boundary, prev_grapheme_boundary};
use super::input::{InputHandler, InputResult};
use super::view::ViewState;

/// Maximum numeric repeat prefix allowed for Vim commands to prevent hangs.
const MAX_VIM_COUNT: usize = 10_000;

/// Active Vim editing mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VimMode {
    Normal,
    Insert,
    Visual,
    VisualLine,
}

impl VimMode {
    /// Display label for the status bar indicator.
    pub fn label(&self) -> &'static str {
        match self {
            VimMode::Normal => "NORMAL",
            VimMode::Insert => "INSERT",
            VimMode::Visual => "VISUAL",
            VimMode::VisualLine => "V-LINE",
        }
    }
}

/// Pending operator in Normal mode (e.g. `d` waiting for a motion).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingOperator {
    Delete,
    Yank,
    Change,
}

/// Persistent Vim state across frames.
#[derive(Debug, Clone)]
pub struct VimState {
    pub mode: VimMode,
    /// Yank register (clipboard internal to vim).
    pub yank_register: String,
    /// Whether the yanked content is line-wise (dd/yy/p behaviour).
    pub yank_linewise: bool,
    /// Pending operator waiting for a motion key.
    pending_op: Option<PendingOperator>,
    /// Numeric repeat prefix (e.g. `3j` = move down 3 lines).
    repeat_count: Option<usize>,
}

impl Default for VimState {
    fn default() -> Self {
        Self {
            mode: VimMode::Normal,
            yank_register: String::new(),
            yank_linewise: false,
            pending_op: None,
            repeat_count: None,
        }
    }
}

/// Result of processing a Vim key event.
pub enum VimKeyResult {
    /// The key was consumed and produced a buffer/cursor change.
    Handled(InputResult),
    /// The key should be forwarded to normal (Insert-mode) input handling.
    Passthrough,
    /// The key was consumed but produced no visible change (e.g. mode switch feedback).
    Consumed,
}

impl VimState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns effective repeat count (at least 1, capped at MAX_VIM_COUNT), then resets it.
    fn take_count(&mut self) -> usize {
        self.repeat_count
            .take()
            .unwrap_or(1)
            .clamp(1, MAX_VIM_COUNT)
    }

    /// Process a key event in the current Vim mode.
    ///
    /// Returns how the event should be handled by the caller.
    pub fn handle_key(
        &mut self,
        key: Key,
        modifiers: &egui::Modifiers,
        buffer: &mut TextBuffer,
        selection: &mut Selection,
        view: &mut ViewState,
    ) -> VimKeyResult {
        match self.mode {
            VimMode::Insert => self.handle_insert_mode(key, modifiers),
            VimMode::Normal => self.handle_normal_mode(key, modifiers, buffer, selection, view),
            VimMode::Visual | VimMode::VisualLine => {
                self.handle_visual_mode(key, modifiers, buffer, selection, view)
            }
        }
    }

    /// Process text input (character insertion).
    /// Returns true if the text should be inserted (Insert mode),
    /// false if it should be suppressed (Normal/Visual mode).
    pub fn should_insert_text(&self) -> bool {
        self.mode == VimMode::Insert
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Insert Mode
    // ─────────────────────────────────────────────────────────────────────────

    fn handle_insert_mode(&mut self, key: Key, _modifiers: &egui::Modifiers) -> VimKeyResult {
        if key == Key::Escape {
            self.mode = VimMode::Normal;
            self.pending_op = None;
            self.repeat_count = None;
            return VimKeyResult::Consumed;
        }
        VimKeyResult::Passthrough
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Normal Mode
    // ─────────────────────────────────────────────────────────────────────────

    fn handle_normal_mode(
        &mut self,
        key: Key,
        modifiers: &egui::Modifiers,
        buffer: &mut TextBuffer,
        selection: &mut Selection,
        _view: &mut ViewState,
    ) -> VimKeyResult {
        // Numeric prefix accumulation (1-9 start, 0 only extends)
        if let Some(digit) = key_to_digit(key) {
            if digit != 0 || self.repeat_count.is_some() {
                let current = self.repeat_count.unwrap_or(0);
                self.repeat_count = Some(
                    current
                        .saturating_mul(10)
                        .saturating_add(digit)
                        .min(MAX_VIM_COUNT),
                );
                return VimKeyResult::Consumed;
            }
        }

        let count = self.take_count();

        // Handle pending operator + motion
        if let Some(op) = self.pending_op.take() {
            return self.handle_operator_motion(op, key, count, buffer, selection);
        }

        match key {
            // ── Mode switches ────────────────────────────────────────────
            Key::I if !modifiers.shift => {
                self.mode = VimMode::Insert;
                VimKeyResult::Consumed
            }
            Key::I if modifiers.shift => {
                // I (shift) → insert at line start
                selection.head.column = 0;
                *selection = Selection::collapsed(selection.head);
                self.mode = VimMode::Insert;
                VimKeyResult::Handled(InputResult::CursorMoved)
            }
            Key::A if !modifiers.shift => {
                // a → append after cursor
                let line_text = buffer.line(selection.head.line);
                let stripped = line_text_stripped(&line_text);
                let next_col = next_grapheme_boundary(stripped, selection.head.column);
                if next_col > selection.head.column {
                    selection.head.column = next_col;
                    *selection = Selection::collapsed(selection.head);
                }
                self.mode = VimMode::Insert;
                VimKeyResult::Handled(InputResult::CursorMoved)
            }
            Key::A if modifiers.shift => {
                // A → append at end of line
                selection.head.column = InputHandler::line_length(buffer, selection.head.line);
                *selection = Selection::collapsed(selection.head);
                self.mode = VimMode::Insert;
                VimKeyResult::Handled(InputResult::CursorMoved)
            }
            Key::O if !modifiers.shift => {
                // o → open line below
                let line_len = InputHandler::line_length(buffer, selection.head.line);
                let mut cursor = Cursor {
                    line: selection.head.line,
                    column: line_len,
                };
                let pos = InputHandler::cursor_to_char_pos(buffer, &cursor);
                buffer.insert(pos, "\n");
                cursor.line += 1;
                cursor.column = 0;
                *selection = Selection::collapsed(cursor);
                self.mode = VimMode::Insert;
                VimKeyResult::Handled(InputResult::TextChanged)
            }
            Key::O if modifiers.shift => {
                // O → open line above
                let mut cursor = Cursor {
                    line: selection.head.line,
                    column: 0,
                };
                let pos = InputHandler::cursor_to_char_pos(buffer, &cursor);
                buffer.insert(pos, "\n");
                cursor.column = 0;
                *selection = Selection::collapsed(cursor);
                self.mode = VimMode::Insert;
                VimKeyResult::Handled(InputResult::TextChanged)
            }
            Key::V if !modifiers.shift => {
                // v → visual mode (character-wise)
                self.mode = VimMode::Visual;
                // Anchor at current position
                *selection = Selection {
                    anchor: selection.head,
                    head: selection.head,
                };
                VimKeyResult::Consumed
            }
            Key::V if modifiers.shift => {
                // V → visual line mode
                self.mode = VimMode::VisualLine;
                let line = selection.head.line;
                let line_end = InputHandler::line_length(buffer, line);
                *selection = Selection {
                    anchor: Cursor { line, column: 0 },
                    head: Cursor {
                        line,
                        column: line_end,
                    },
                };
                VimKeyResult::Consumed
            }

            // ── Motion keys ──────────────────────────────────────────────
            Key::H => {
                let line_text = buffer.line(selection.head.line);
                let stripped = line_text_stripped(&line_text);
                for _ in 0..count.min(MAX_VIM_COUNT) {
                    if selection.head.column == 0 {
                        break;
                    }
                    selection.head.column = prev_grapheme_boundary(stripped, selection.head.column);
                }
                *selection = Selection::collapsed(selection.head);
                VimKeyResult::Handled(InputResult::CursorMoved)
            }
            Key::J => {
                let last_line = buffer.line_count().saturating_sub(1);
                selection.head.line = selection
                    .head
                    .line
                    .saturating_add(count.min(MAX_VIM_COUNT))
                    .min(last_line);
                clamp_column(buffer, &mut selection.head);
                *selection = Selection::collapsed(selection.head);
                VimKeyResult::Handled(InputResult::CursorMoved)
            }
            Key::K => {
                selection.head.line = selection.head.line.saturating_sub(count.min(MAX_VIM_COUNT));
                clamp_column(buffer, &mut selection.head);
                *selection = Selection::collapsed(selection.head);
                VimKeyResult::Handled(InputResult::CursorMoved)
            }
            Key::L => {
                let line_text = buffer.line(selection.head.line);
                let stripped = line_text_stripped(&line_text);
                for _ in 0..count.min(MAX_VIM_COUNT) {
                    let next_col = next_grapheme_boundary(stripped, selection.head.column);
                    if next_col == selection.head.column {
                        break;
                    }
                    selection.head.column = next_col;
                }
                *selection = Selection::collapsed(selection.head);
                VimKeyResult::Handled(InputResult::CursorMoved)
            }
            Key::W => {
                // w → word forward
                for _ in 0..count.min(MAX_VIM_COUNT) {
                    let prev = selection.head;
                    move_word_forward(buffer, &mut selection.head);
                    if selection.head == prev {
                        break;
                    }
                }
                *selection = Selection::collapsed(selection.head);
                VimKeyResult::Handled(InputResult::CursorMoved)
            }
            Key::B => {
                // b → word backward
                for _ in 0..count.min(MAX_VIM_COUNT) {
                    let prev = selection.head;
                    move_word_backward(buffer, &mut selection.head);
                    if selection.head == prev {
                        break;
                    }
                }
                *selection = Selection::collapsed(selection.head);
                VimKeyResult::Handled(InputResult::CursorMoved)
            }

            // 0 → beginning of line (only when no repeat count pending)
            Key::Num0 => {
                selection.head.column = 0;
                *selection = Selection::collapsed(selection.head);
                VimKeyResult::Handled(InputResult::CursorMoved)
            }

            // $ → end of line (egui doesn't have a $ key, use End)
            Key::End => {
                selection.head.column = InputHandler::line_length(buffer, selection.head.line);
                *selection = Selection::collapsed(selection.head);
                VimKeyResult::Handled(InputResult::CursorMoved)
            }

            // G → go to last line / gg → go to first line
            Key::G if modifiers.shift => {
                let last_line = buffer.line_count().saturating_sub(1);
                selection.head.line = last_line;
                clamp_column(buffer, &mut selection.head);
                *selection = Selection::collapsed(selection.head);
                VimKeyResult::Handled(InputResult::CursorMoved)
            }

            // ── Operators ────────────────────────────────────────────────
            Key::D => {
                if modifiers.shift {
                    // D → delete to end of line
                    let line_len = InputHandler::line_length(buffer, selection.head.line);
                    if selection.head.column < line_len {
                        let start = InputHandler::cursor_to_char_pos(buffer, &selection.head);
                        let end_cursor = Cursor {
                            line: selection.head.line,
                            column: line_len,
                        };
                        let end = InputHandler::cursor_to_char_pos(buffer, &end_cursor);
                        self.yank_register = buffer.slice(start, end);
                        self.yank_linewise = false;
                        buffer.remove(start, end - start);
                    }
                    VimKeyResult::Handled(InputResult::TextChanged)
                } else {
                    self.pending_op = Some(PendingOperator::Delete);
                    self.repeat_count = if count > 1 { Some(count) } else { None };
                    VimKeyResult::Consumed
                }
            }
            Key::Y => {
                if modifiers.shift {
                    // Y → yank to end of line
                    let line_len = InputHandler::line_length(buffer, selection.head.line);
                    let start = InputHandler::cursor_to_char_pos(buffer, &selection.head);
                    let end_cursor = Cursor {
                        line: selection.head.line,
                        column: line_len,
                    };
                    let end = InputHandler::cursor_to_char_pos(buffer, &end_cursor);
                    self.yank_register = buffer.slice(start, end);
                    self.yank_linewise = false;
                    VimKeyResult::Consumed
                } else {
                    self.pending_op = Some(PendingOperator::Yank);
                    self.repeat_count = if count > 1 { Some(count) } else { None };
                    VimKeyResult::Consumed
                }
            }
            Key::C => {
                if !modifiers.ctrl && !modifiers.command {
                    self.pending_op = Some(PendingOperator::Change);
                    self.repeat_count = if count > 1 { Some(count) } else { None };
                    VimKeyResult::Consumed
                } else {
                    VimKeyResult::Passthrough
                }
            }

            // ── Put (paste) ──────────────────────────────────────────────
            Key::P if !modifiers.shift => {
                if !self.yank_register.is_empty() {
                    let result = self.put_after(buffer, selection);
                    return VimKeyResult::Handled(result);
                }
                VimKeyResult::Consumed
            }
            Key::P if modifiers.shift => {
                if !self.yank_register.is_empty() {
                    let result = self.put_before(buffer, selection);
                    return VimKeyResult::Handled(result);
                }
                VimKeyResult::Consumed
            }

            // ── Undo/Redo (passthrough to normal Ctrl+Z/Y handling) ──────
            Key::U => VimKeyResult::Consumed, // TODO: wire to undo

            // ── x → delete char under cursor ─────────────────────────────
            Key::X if !modifiers.shift => {
                for _ in 0..count.min(MAX_VIM_COUNT) {
                    let line_text = buffer.line(selection.head.line);
                    let stripped = line_text_stripped(&line_text);
                    let line_len = stripped.chars().count();
                    if selection.head.column >= line_len {
                        break;
                    }
                    let start_col = selection.head.column;
                    let end_col = next_grapheme_boundary(stripped, start_col);
                    if end_col <= start_col {
                        break;
                    }
                    let start_pos = InputHandler::cursor_to_char_pos(
                        buffer,
                        &Cursor {
                            line: selection.head.line,
                            column: start_col,
                        },
                    );
                    let end_pos = InputHandler::cursor_to_char_pos(
                        buffer,
                        &Cursor {
                            line: selection.head.line,
                            column: end_col,
                        },
                    );
                    if end_pos > start_pos {
                        self.yank_register = buffer.slice(start_pos, end_pos);
                        self.yank_linewise = false;
                        buffer.remove(start_pos, end_pos - start_pos);
                    } else {
                        break;
                    }
                }
                clamp_column(buffer, &mut selection.head);
                *selection = Selection::collapsed(selection.head);
                VimKeyResult::Handled(InputResult::TextChanged)
            }

            // ── Escape resets pending state ──────────────────────────────
            Key::Escape => {
                self.pending_op = None;
                self.repeat_count = None;
                *selection = Selection::collapsed(selection.head);
                VimKeyResult::Consumed
            }

            _ => VimKeyResult::Consumed,
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Operator + Motion (dd, yy, cc, dw, etc.)
    // ─────────────────────────────────────────────────────────────────────────

    fn handle_operator_motion(
        &mut self,
        op: PendingOperator,
        key: Key,
        count: usize,
        buffer: &mut TextBuffer,
        selection: &mut Selection,
    ) -> VimKeyResult {
        match (op, key) {
            // dd → delete line(s)
            (PendingOperator::Delete, Key::D) => {
                self.delete_lines(count, buffer, selection);
                VimKeyResult::Handled(InputResult::TextChanged)
            }
            // yy → yank line(s)
            (PendingOperator::Yank, Key::Y) => {
                self.yank_lines(count, buffer, selection);
                VimKeyResult::Consumed
            }
            // cc → change line(s)
            (PendingOperator::Change, Key::C) => {
                self.delete_lines(count, buffer, selection);
                self.mode = VimMode::Insert;
                VimKeyResult::Handled(InputResult::TextChanged)
            }
            // dw → delete word
            (PendingOperator::Delete, Key::W) => {
                for _ in 0..count.min(MAX_VIM_COUNT) {
                    let before_len = buffer.len();
                    self.delete_word_forward(buffer, selection);
                    if buffer.len() == before_len {
                        break;
                    }
                }
                VimKeyResult::Handled(InputResult::TextChanged)
            }
            // cw → change word
            (PendingOperator::Change, Key::W) => {
                for _ in 0..count.min(MAX_VIM_COUNT) {
                    let before_len = buffer.len();
                    self.delete_word_forward(buffer, selection);
                    if buffer.len() == before_len {
                        break;
                    }
                }
                self.mode = VimMode::Insert;
                VimKeyResult::Handled(InputResult::TextChanged)
            }
            _ => {
                // Unknown motion — discard the operator
                VimKeyResult::Consumed
            }
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Visual Mode
    // ─────────────────────────────────────────────────────────────────────────

    fn handle_visual_mode(
        &mut self,
        key: Key,
        modifiers: &egui::Modifiers,
        buffer: &mut TextBuffer,
        selection: &mut Selection,
        _view: &mut ViewState,
    ) -> VimKeyResult {
        match key {
            Key::Escape => {
                self.mode = VimMode::Normal;
                *selection = Selection::collapsed(selection.head);
                VimKeyResult::Consumed
            }
            // Motion extends selection
            Key::H => {
                let line_text = buffer.line(selection.head.line);
                let stripped = line_text_stripped(&line_text);
                selection.head.column = prev_grapheme_boundary(stripped, selection.head.column);
                if self.mode == VimMode::VisualLine {
                    expand_to_full_lines(buffer, selection);
                }
                VimKeyResult::Handled(InputResult::CursorMoved)
            }
            Key::J => {
                let last_line = buffer.line_count().saturating_sub(1);
                if selection.head.line < last_line {
                    selection.head.line += 1;
                    clamp_column(buffer, &mut selection.head);
                }
                if self.mode == VimMode::VisualLine {
                    expand_to_full_lines(buffer, selection);
                }
                VimKeyResult::Handled(InputResult::CursorMoved)
            }
            Key::K => {
                if selection.head.line > 0 {
                    selection.head.line -= 1;
                    clamp_column(buffer, &mut selection.head);
                }
                if self.mode == VimMode::VisualLine {
                    expand_to_full_lines(buffer, selection);
                }
                VimKeyResult::Handled(InputResult::CursorMoved)
            }
            Key::L => {
                let line_text = buffer.line(selection.head.line);
                let stripped = line_text_stripped(&line_text);
                selection.head.column = next_grapheme_boundary(stripped, selection.head.column);
                if self.mode == VimMode::VisualLine {
                    expand_to_full_lines(buffer, selection);
                }
                VimKeyResult::Handled(InputResult::CursorMoved)
            }
            // d → delete selection
            Key::D | Key::X => {
                self.delete_selection(buffer, selection);
                self.mode = VimMode::Normal;
                VimKeyResult::Handled(InputResult::TextChanged)
            }
            // y → yank selection
            Key::Y => {
                self.yank_selection(buffer, selection);
                self.mode = VimMode::Normal;
                *selection = Selection::collapsed(selection.start_pos());
                VimKeyResult::Consumed
            }
            // c → change (delete + insert mode)
            Key::C if !modifiers.ctrl && !modifiers.command => {
                self.delete_selection(buffer, selection);
                self.mode = VimMode::Insert;
                VimKeyResult::Handled(InputResult::TextChanged)
            }
            _ => VimKeyResult::Consumed,
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Line operations
    // ─────────────────────────────────────────────────────────────────────────

    fn delete_lines(&mut self, count: usize, buffer: &mut TextBuffer, selection: &mut Selection) {
        let start_line = selection.head.line;
        let last_line = buffer.line_count().saturating_sub(1);
        let end_line = start_line
            .saturating_add(count.saturating_sub(1))
            .min(last_line);

        // Build yanked text
        let mut yanked = String::new();
        for line_idx in start_line..=end_line {
            if let Some(line_text) = buffer.get_line(line_idx) {
                yanked.push_str(line_text.trim_end_matches(['\r', '\n']));
            }
            if line_idx < end_line {
                yanked.push('\n');
            }
        }
        self.yank_register = yanked;
        self.yank_linewise = true;

        // Calculate char range to delete
        let start_char = buffer.line_to_char(start_line);
        let end_char = if end_line + 1 < buffer.line_count() {
            buffer.line_to_char(end_line + 1)
        } else if start_line > 0 {
            // Deleting last line(s): include preceding newline
            let buf_len = buffer.len();
            let remove_from = buffer.line_to_char(start_line);
            let _ = remove_from;
            buf_len
        } else {
            buffer.len()
        };

        let remove_start = if end_line + 1 >= buffer.line_count() && start_line > 0 {
            // Remove preceding newline too (we're deleting through the end)
            let prev_line_end = buffer.line_to_char(start_line);
            prev_line_end.saturating_sub(1)
        } else {
            start_char
        };

        if end_char > remove_start {
            buffer.remove(remove_start, end_char - remove_start);
        }

        // Position cursor
        let cursor_line = start_line.min(buffer.line_count().saturating_sub(1));
        let cursor = Cursor {
            line: cursor_line,
            column: 0,
        };
        *selection = Selection::collapsed(cursor);
    }

    fn yank_lines(&mut self, count: usize, buffer: &TextBuffer, selection: &Selection) {
        let start_line = selection.head.line;
        let last_line = buffer.line_count().saturating_sub(1);
        let end_line = start_line
            .saturating_add(count.saturating_sub(1))
            .min(last_line);

        let mut yanked = String::new();
        for line_idx in start_line..=end_line {
            if let Some(line_text) = buffer.get_line(line_idx) {
                yanked.push_str(line_text.trim_end_matches(['\r', '\n']));
            }
            if line_idx < end_line {
                yanked.push('\n');
            }
        }
        self.yank_register = yanked;
        self.yank_linewise = true;
    }

    fn delete_word_forward(&mut self, buffer: &mut TextBuffer, selection: &mut Selection) {
        let start = selection.head;
        let mut end = start;
        move_word_forward(buffer, &mut end);
        let start_pos = InputHandler::cursor_to_char_pos(buffer, &start);
        let end_pos = InputHandler::cursor_to_char_pos(buffer, &end);
        if end_pos > start_pos {
            self.yank_register = buffer.slice(start_pos, end_pos);
            self.yank_linewise = false;
            buffer.remove(start_pos, end_pos - start_pos);
        }
        *selection = Selection::collapsed(start);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Selection operations (Visual mode)
    // ─────────────────────────────────────────────────────────────────────────

    fn delete_selection(&mut self, buffer: &mut TextBuffer, selection: &mut Selection) {
        let (start, end) = selection.ordered();
        let start_pos = InputHandler::cursor_to_char_pos(buffer, &start);
        let end_pos = InputHandler::cursor_to_char_pos(buffer, &end);
        if end_pos > start_pos {
            self.yank_register = buffer.slice(start_pos, end_pos);
            self.yank_linewise = self.mode == VimMode::VisualLine;
            buffer.remove(start_pos, end_pos - start_pos);
        }
        *selection = Selection::collapsed(start);
    }

    fn yank_selection(&mut self, buffer: &TextBuffer, selection: &Selection) {
        let (start, end) = selection.ordered();
        let start_pos = InputHandler::cursor_to_char_pos(buffer, &start);
        let end_pos = InputHandler::cursor_to_char_pos(buffer, &end);
        if end_pos > start_pos {
            self.yank_register = buffer.slice(start_pos, end_pos);
            self.yank_linewise = self.mode == VimMode::VisualLine;
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Put (paste) operations
    // ─────────────────────────────────────────────────────────────────────────

    fn put_after(&self, buffer: &mut TextBuffer, selection: &mut Selection) -> InputResult {
        if self.yank_linewise {
            let line = selection.head.line;
            let last_line = buffer.line_count().saturating_sub(1);
            let insert_pos = if line >= last_line {
                // At last line: append newline + text at end
                let end_col = InputHandler::line_length(buffer, line);
                let pos = InputHandler::cursor_to_char_pos(
                    buffer,
                    &Cursor {
                        line,
                        column: end_col,
                    },
                );
                let text = format!("\n{}", self.yank_register);
                buffer.insert(pos, &text);
                selection.head.line = line + 1;
                selection.head.column = 0;
                *selection = Selection::collapsed(selection.head);
                return InputResult::TextChanged;
            } else {
                let next_line = Cursor {
                    line: line + 1,
                    column: 0,
                };
                InputHandler::cursor_to_char_pos(buffer, &next_line)
            };
            let text = format!("{}\n", self.yank_register);
            buffer.insert(insert_pos, &text);
            selection.head.line = line + 1;
            selection.head.column = 0;
            *selection = Selection::collapsed(selection.head);
        } else {
            let line_text = buffer.line(selection.head.line);
            let stripped = line_text_stripped(&line_text);
            selection.head.column = next_grapheme_boundary(stripped, selection.head.column);
            let pos = InputHandler::cursor_to_char_pos(buffer, &selection.head);
            buffer.insert(pos, &self.yank_register);
            *selection = Selection::collapsed(selection.head);
        }
        InputResult::TextChanged
    }

    fn put_before(&self, buffer: &mut TextBuffer, selection: &mut Selection) -> InputResult {
        if self.yank_linewise {
            let line = selection.head.line;
            let insert_cursor = Cursor { line, column: 0 };
            let pos = InputHandler::cursor_to_char_pos(buffer, &insert_cursor);
            let text = format!("{}\n", self.yank_register);
            buffer.insert(pos, &text);
            selection.head.line = line;
            selection.head.column = 0;
            *selection = Selection::collapsed(selection.head);
        } else {
            let pos = InputHandler::cursor_to_char_pos(buffer, &selection.head);
            buffer.insert(pos, &self.yank_register);
            *selection = Selection::collapsed(selection.head);
        }
        InputResult::TextChanged
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Helper functions
// ─────────────────────────────────────────────────────────────────────────────

fn key_to_digit(key: Key) -> Option<usize> {
    match key {
        Key::Num0 => Some(0),
        Key::Num1 => Some(1),
        Key::Num2 => Some(2),
        Key::Num3 => Some(3),
        Key::Num4 => Some(4),
        Key::Num5 => Some(5),
        Key::Num6 => Some(6),
        Key::Num7 => Some(7),
        Key::Num8 => Some(8),
        Key::Num9 => Some(9),
        _ => None,
    }
}

fn clamp_column(buffer: &TextBuffer, cursor: &mut Cursor) {
    let line_len = InputHandler::line_length(buffer, cursor.line);
    if cursor.column > line_len {
        cursor.column = line_len;
    }
}

fn move_word_forward(buffer: &TextBuffer, cursor: &mut Cursor) {
    let line_count = buffer.line_count();
    let line_len = InputHandler::line_length(buffer, cursor.line);

    if cursor.column >= line_len {
        if cursor.line + 1 < line_count {
            cursor.line += 1;
            cursor.column = 0;
        }
        return;
    }

    let line_text = buffer.line(cursor.line);
    let stripped = line_text.trim_end_matches(['\r', '\n']);
    let chars: Vec<char> = stripped.chars().collect();
    let mut col = cursor.column.min(chars.len());

    // Skip current word characters
    while col < chars.len() && !chars[col].is_whitespace() {
        col += 1;
    }
    // Skip whitespace
    while col < chars.len() && chars[col].is_whitespace() {
        col += 1;
    }

    cursor.column = col;
}

fn move_word_backward(buffer: &TextBuffer, cursor: &mut Cursor) {
    if cursor.column == 0 {
        if cursor.line > 0 {
            cursor.line -= 1;
            cursor.column = InputHandler::line_length(buffer, cursor.line);
        }
        return;
    }

    let line_text = buffer.line(cursor.line);
    let stripped = line_text.trim_end_matches(['\r', '\n']);
    let chars: Vec<char> = stripped.chars().collect();
    let mut col = cursor.column.min(chars.len());

    // Skip whitespace backward
    while col > 0 && chars[col - 1].is_whitespace() {
        col -= 1;
    }
    // Skip word characters backward
    while col > 0 && !chars[col - 1].is_whitespace() {
        col -= 1;
    }

    cursor.column = col;
}

fn expand_to_full_lines(buffer: &TextBuffer, selection: &mut Selection) {
    let (start, end) = selection.ordered();
    let start_col = 0;
    let end_col = InputHandler::line_length(buffer, end.line);
    let is_forward = selection.anchor.line <= selection.head.line;
    if is_forward {
        selection.anchor = Cursor {
            line: start.line,
            column: start_col,
        };
        selection.head = Cursor {
            line: end.line,
            column: end_col,
        };
    } else {
        selection.anchor = Cursor {
            line: end.line,
            column: end_col,
        };
        selection.head = Cursor {
            line: start.line,
            column: start_col,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vim_numeric_count_is_capped_at_max_vim_count() {
        let mut vim = VimState::new();
        let mut buf = TextBuffer::from_string("hello\nworld\n");
        let mut sel = Selection::collapsed(Cursor::new(0, 0));
        let mut view = ViewState::new();
        let mods = egui::Modifiers::NONE;

        for _ in 0..8 {
            vim.handle_key(Key::Num9, &mods, &mut buf, &mut sel, &mut view);
        }
        assert_eq!(vim.repeat_count, Some(MAX_VIM_COUNT));

        // 10000j on 3-line buffer clamps to last line without hanging
        vim.handle_key(Key::J, &mods, &mut buf, &mut sel, &mut view);
        assert_eq!(sel.head.line, 2);
    }

    #[test]
    fn vim_visual_line_upward_selection_vk() {
        let mut vim = VimState::new();
        let mut buf = TextBuffer::from_string("line0\nline1\nline2");
        let mut sel = Selection::collapsed(Cursor::new(2, 2));
        let mut view = ViewState::new();
        let shift = egui::Modifiers::SHIFT;
        let none = egui::Modifiers::NONE;

        vim.handle_key(Key::V, &shift, &mut buf, &mut sel, &mut view);
        assert_eq!(vim.mode, VimMode::VisualLine);

        vim.handle_key(Key::K, &none, &mut buf, &mut sel, &mut view);
        assert_eq!(sel.anchor, Cursor::new(2, 5));
        assert_eq!(sel.head, Cursor::new(1, 0));

        vim.handle_key(Key::K, &none, &mut buf, &mut sel, &mut view);
        assert_eq!(sel.anchor, Cursor::new(2, 5));
        assert_eq!(sel.head, Cursor::new(0, 0));
    }

    #[test]
    fn vim_word_forward_dw_and_insert_crlf_safe() {
        let mut vim = VimState::new();
        let mut buf = TextBuffer::from_string("hello world\r\nnext");
        let mut sel = Selection::collapsed(Cursor::new(0, 0));
        let mut view = ViewState::new();
        let mods = egui::Modifiers::NONE;

        // w moves to "world"
        vim.handle_key(Key::W, &mods, &mut buf, &mut sel, &mut view);
        assert_eq!(sel.head, Cursor::new(0, 6));

        // dw deletes "world" without touching \r\n
        vim.handle_key(Key::D, &mods, &mut buf, &mut sel, &mut view);
        vim.handle_key(Key::W, &mods, &mut buf, &mut sel, &mut view);
        assert_eq!(buf.slice(0, buf.len()), "hello \r\nnext");

        // i enters insert mode
        vim.handle_key(Key::I, &mods, &mut buf, &mut sel, &mut view);
        assert_eq!(vim.mode, VimMode::Insert);
        assert!(vim.should_insert_text());
    }

    #[test]
    fn vim_move_word_backward_clamps_out_of_bounds_col() {
        let buf = TextBuffer::from_string("abc def\r\n");
        let mut cursor = Cursor::new(0, 999);
        move_word_backward(&buf, &mut cursor);
        assert_eq!(cursor, Cursor::new(0, 4));
    }

    #[test]
    fn vim_999999999j_saturates_count_and_does_not_overflow_or_hang() {
        let mut vim = VimState::new();
        let mut buf = TextBuffer::from_string("a\nb\nc");
        let mut sel = Selection::collapsed(Cursor::new(0, 0));
        let mut view = ViewState::new();
        let mods = egui::Modifiers::NONE;

        for _ in 0..9 {
            vim.handle_key(Key::Num9, &mods, &mut buf, &mut sel, &mut view);
        }
        assert_eq!(vim.repeat_count, Some(MAX_VIM_COUNT));

        vim.handle_key(Key::J, &mods, &mut buf, &mut sel, &mut view);
        assert_eq!(sel.head.line, 2);
        assert_eq!(vim.repeat_count, None);

        // 999999999k also saturates and clamps cleanly to line 0
        for _ in 0..9 {
            vim.handle_key(Key::Num9, &mods, &mut buf, &mut sel, &mut view);
        }
        vim.handle_key(Key::K, &mods, &mut buf, &mut sel, &mut view);
        assert_eq!(sel.head.line, 0);
    }

    #[test]
    fn vim_visual_line_reverse_and_forward_anchor_preservation() {
        let mut vim = VimState::new();
        let mut buf = TextBuffer::from_string("row0\r\nrow11\r\nrow222");
        let mut sel = Selection::collapsed(Cursor::new(1, 2));
        let mut view = ViewState::new();
        let shift = egui::Modifiers::SHIFT;
        let none = egui::Modifiers::NONE;

        vim.handle_key(Key::V, &shift, &mut buf, &mut sel, &mut view);
        assert_eq!(vim.mode, VimMode::VisualLine);

        // V+k reverses selection: anchor at end of line 1 (len 5, excluding \r\n), head at (0, 0)
        vim.handle_key(Key::K, &none, &mut buf, &mut sel, &mut view);
        assert_eq!(sel.anchor, Cursor::new(1, 5));
        assert_eq!(sel.head, Cursor::new(0, 0));

        // Moving back down past anchor flips direction cleanly
        vim.handle_key(Key::J, &none, &mut buf, &mut sel, &mut view);
        vim.handle_key(Key::J, &none, &mut buf, &mut sel, &mut view);
        assert_eq!(sel.anchor, Cursor::new(1, 0));
        assert_eq!(sel.head, Cursor::new(2, 6));
    }

    #[test]
    fn vim_crlf_word_forward_backward_and_col_clamp() {
        let buf = TextBuffer::from_string("你好 世界\r\n下一行");
        // Line 0 stripped chars: ['你', '好', ' ', '世', '界'] (len = 5)
        let mut cursor = Cursor::new(0, 999);
        clamp_column(&buf, &mut cursor);
        assert_eq!(cursor, Cursor::new(0, 5));

        // At end of CRLF line, move_word_forward lands on (1, 0) without landing on '\r'
        move_word_forward(&buf, &mut cursor);
        assert_eq!(cursor, Cursor::new(1, 0));

        // move_word_backward from (1, 0) returns to end of line 0 (col 5, excluding '\r')
        move_word_backward(&buf, &mut cursor);
        assert_eq!(cursor, Cursor::new(0, 5));

        // Next move_word_backward moves to start of "世界" (col 3)
        move_word_backward(&buf, &mut cursor);
        assert_eq!(cursor, Cursor::new(0, 3));
    }
}
