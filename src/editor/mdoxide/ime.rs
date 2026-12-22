//! IME composition, preedit handling, and cursor coordinate helpers for `MDOxideEditor`.

use egui::{Color32, FontId, ImeEvent};

use super::cursor::{Cursor, Selection};
use super::editor::MDOxideEditor;

#[allow(dead_code)]
impl MDOxideEditor {
    /// Calculates the X coordinate of the cursor position.
    ///
    /// This is used for IME preedit rendering and candidate window positioning.
    /// Handles both wrapped and non-wrapped text modes.
    ///
    /// # Arguments
    /// * `cursor` - The cursor position to calculate X for
    /// * `font_id` - Font used for text measurement
    /// * `text_start_x` - X coordinate where text area begins (after gutter)
    /// * `painter` - Painter for layout calculations
    pub(super) fn calculate_cursor_x(
        &self,
        cursor: &Cursor,
        font_id: &FontId,
        text_start_x: f32,
        painter: &egui::Painter,
    ) -> f32 {
        // Use the view's wrap state which accounts for uniform-height override
        let wrap_active = self.view.is_wrap_enabled();

        if cursor.column == 0 {
            if wrap_active {
                text_start_x
            } else {
                text_start_x - self.view.horizontal_scroll()
            }
        } else if let Some(line_content) = self.buffer.get_line(cursor.line) {
            let display_content = line_content.trim_end_matches(['\r', '\n']);

            if wrap_active {
                let effective_wrap_width = self
                    .view
                    .wrap_width()
                    .or(self.max_wrap_width)
                    .unwrap_or(f32::INFINITY);
                let galley = painter.layout(
                    display_content.to_string(),
                    font_id.clone(),
                    Color32::WHITE,
                    effective_wrap_width,
                );
                let char_count = display_content.chars().count();
                let cursor_col = cursor.column.min(char_count);
                let ccursor = egui::text::CCursor::new(cursor_col);
                let cursor_rect = galley.pos_from_cursor(ccursor);
                text_start_x + cursor_rect.min.x
            } else if crate::fonts::needs_complex_script_fonts(display_content) {
                let font_bytes = crate::fonts::ttf_bytes_for_font_id_shaping(font_id);
                if let Some(x) = super::shaping::shaped_column_to_x(
                    display_content,
                    font_bytes,
                    font_id.size,
                    cursor.column,
                ) {
                    text_start_x + x - self.view.horizontal_scroll()
                } else {
                    let chars_before: String =
                        display_content.chars().take(cursor.column).collect();
                    let galley =
                        painter.layout_no_wrap(chars_before, font_id.clone(), Color32::WHITE);
                    text_start_x + galley.size().x - self.view.horizontal_scroll()
                }
            } else {
                let chars_before: String = display_content.chars().take(cursor.column).collect();
                let galley = painter.layout_no_wrap(chars_before, font_id.clone(), Color32::WHITE);
                text_start_x + galley.size().x - self.view.horizontal_scroll()
            }
        } else if wrap_active {
            text_start_x
        } else {
            text_start_x - self.view.horizontal_scroll()
        }
    }

    /// Applies one IME event to the editor state.
    ///
    /// Preedit text is only drawn over the buffer, not inserted into it; the
    /// committed text is what eventually lands in the document.
    pub(super) fn handle_ime_event(&mut self, ime_event: &ImeEvent) {
        match ime_event {
            ImeEvent::Enabled => {
                self.ime_enabled = true;
                self.ime_cursor_range = Some(self.primary_selection());
            }
            ImeEvent::Preedit(text_mark) => {
                if text_mark == "\n" || text_mark == "\r" {
                    return;
                }

                if text_mark.is_empty() {
                    // Empty preedit = composition cancelled (backspace/escape during IME)
                    self.ime_preedit = None;
                } else {
                    // Store preedit text for rendering
                    self.ime_preedit = Some(text_mark.clone());
                }
            }
            ImeEvent::Commit(prediction) => {
                self.ime_enabled = false;
                self.ime_preedit = None;

                if prediction == "\n" || prediction == "\r" {
                    return;
                }

                if !prediction.is_empty() {
                    // Store committed text for CJK font loading check
                    self.ime_committed_text = Some(prediction.clone());

                    // Delete selection first if any
                    self.delete_selection();

                    // Insert committed text at primary cursor
                    let mut cursor = self.primary_selection().head;
                    let start_line = cursor.line;
                    super::input::keyboard::insert_text(&mut self.buffer, &mut cursor, prediction);
                    *self.primary_selection_mut() = Selection::collapsed(cursor);
                    self.mark_lines_dirty(start_line, cursor.line);
                    self.reset_cursor_blink();
                    self.view
                        .ensure_line_visible(cursor.line, self.buffer.line_count());
                }
            }
            ImeEvent::Disabled => {
                self.ime_enabled = false;
                self.ime_preedit = None;
            }
        }
    }

    /// Resets IME composition state (e.g., when editor loses focus).
    pub(crate) fn reset_ime_state(&mut self) {
        self.ime_enabled = false;
        self.ime_preedit = None;
    }

    /// Returns whether IME composition is currently active.
    #[must_use]
    pub fn is_ime_active(&self) -> bool {
        self.ime_enabled && self.ime_preedit.is_some()
    }

    /// Returns the current IME preedit text, if any.
    #[must_use]
    pub fn ime_preedit_text(&self) -> Option<&str> {
        self.ime_preedit.as_deref()
    }

    /// Takes the last IME committed text, clearing it after retrieval.
    ///
    /// This is used by the caller to check if CJK fonts need to be loaded.
    /// Returns `None` if no text was recently committed via IME.
    pub fn take_ime_committed_text(&mut self) -> Option<String> {
        self.ime_committed_text.take()
    }
}
