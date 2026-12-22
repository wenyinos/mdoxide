//! Markdown formatting helpers for `MDOxideEditor`.

use super::cursor::Selection;
use super::editor::MDOxideEditor;
use super::input::InputHandler;

#[allow(dead_code)]
impl MDOxideEditor {
    /// Applies a markdown formatting command to the current selection or cursor position.
    ///
    /// This method integrates with the markdown formatting module to apply formatting
    /// like bold, italic, headings, lists, etc. It handles:
    /// - Selection wrapping (e.g., selecting "text" and pressing Bold → "**text**")
    /// - Cursor insertion (e.g., no selection + heading → adds "# " at line start)
    /// - Toggle behavior (e.g., selecting "**text**" and pressing Bold → "text")
    ///
    /// # Arguments
    /// * `cmd` - The markdown formatting command to apply
    ///
    /// # Returns
    /// `true` if the formatting was applied, `false` if not (e.g., no selection for inline formats)
    ///
    /// # Example
    /// ```rust,ignore
    /// use crate::markdown::formatting::MarkdownFormatCommand;
    ///
    /// // Apply bold formatting to selected text
    /// editor.set_selection(Selection::new(Cursor::new(0, 0), Cursor::new(0, 5)));
    /// editor.apply_markdown_format(MarkdownFormatCommand::Bold);
    /// ```
    pub fn apply_markdown_format(
        &mut self,
        cmd: crate::markdown::formatting::MarkdownFormatCommand,
    ) -> bool {
        use crate::markdown::formatting::apply_raw_format;

        // Get the full text content
        let content = self.buffer.to_string();

        // Get selection as character indices, then convert to byte indices
        // (apply_raw_format works with byte indices for string slicing)
        let selection = self.primary_selection();
        let (start_cursor, end_cursor) = selection.ordered();
        let start_char = InputHandler::cursor_to_char_pos(&self.buffer, &start_cursor);
        let end_char = InputHandler::cursor_to_char_pos(&self.buffer, &end_cursor);

        // Convert character indices to byte indices for the formatting function
        let start_byte = crate::string_utils::char_index_to_byte_index(&content, start_char);
        let end_byte = crate::string_utils::char_index_to_byte_index(&content, end_char);

        // Apply the formatting (uses byte indices)
        let result = apply_raw_format(&content, Some((start_byte, end_byte)), cmd);

        // If formatting was not applied (e.g., no selection for inline format), return early
        if !result.applied && result.text == content {
            return false;
        }

        // Replace buffer content
        let old_len = self.buffer.len();
        if old_len > 0 {
            self.buffer.remove(0, old_len);
        }
        self.buffer.insert(0, &result.text);

        // Update cursor/selection based on result
        // IMPORTANT: result.cursor and result.selection are in BYTE positions,
        // but char_pos_to_cursor expects CHARACTER positions. Convert first!
        if let Some((sel_start_byte, sel_end_byte)) = result.selection {
            // Convert byte positions to character positions
            let sel_start_char =
                crate::string_utils::byte_index_to_char_index(&result.text, sel_start_byte);
            let sel_end_char =
                crate::string_utils::byte_index_to_char_index(&result.text, sel_end_byte);
            let start_cursor = self.char_pos_to_cursor(sel_start_char);
            let end_cursor = self.char_pos_to_cursor(sel_end_char);
            self.set_selection(Selection::new(start_cursor, end_cursor));
        } else {
            // Convert byte position to character position
            let cursor_char =
                crate::string_utils::byte_index_to_char_index(&result.text, result.cursor);
            let new_cursor = self.char_pos_to_cursor(cursor_char);
            self.set_cursor(new_cursor);
        }

        // Ensure the cursor is visible
        self.view
            .ensure_line_visible(self.primary_selection().head.line, self.buffer.line_count());

        self.content_dirty = true;
        true
    }

    /// Applies a markdown formatting command using a pre-captured selection.
    ///
    /// This variant is used when the selection was captured earlier (e.g., at button click time)
    /// to avoid issues where the selection might have changed by the time formatting is applied.
    ///
    /// # Arguments
    /// * `cmd` - The markdown formatting command to apply
    /// * `captured_selection` - Pre-captured selection as (start_char, end_char)
    ///
    /// # Returns
    /// `true` if the formatting was applied, `false` if not
    pub fn apply_markdown_format_with_selection(
        &mut self,
        cmd: crate::markdown::formatting::MarkdownFormatCommand,
        captured_selection: (usize, usize),
    ) -> bool {
        use crate::markdown::formatting::apply_raw_format;

        // Get the full text content
        let content = self.buffer.to_string();

        // Use the pre-captured selection (in BYTE indices)
        let (start_byte, end_byte) = captured_selection;

        // Debug: show what we're formatting (using safe slicing)
        let selected_preview =
            if start_byte < content.len() && end_byte <= content.len() && start_byte <= end_byte {
                crate::string_utils::safe_slice(&content, start_byte, end_byte.min(start_byte + 30))
            } else {
                "<invalid range>"
            };
        log::debug!(
            "apply_markdown_format_with_selection: cmd={:?}, bytes={}..{}, preview='{}', content_len={}",
            cmd, start_byte, end_byte, selected_preview, content.len()
        );

        // Apply the formatting (uses byte indices)
        let result = apply_raw_format(&content, Some((start_byte, end_byte)), cmd);

        log::debug!(
            "Format result: applied={}, result_len={}, cursor={}, result_preview='{}'",
            result.applied,
            result.text.len(),
            result.cursor,
            crate::string_utils::safe_slice(&result.text, 0, 50)
        );

        // If formatting was not applied (e.g., no selection for inline format), return early
        if !result.applied && result.text == content {
            return false;
        }

        // Replace buffer content
        let old_len = self.buffer.len();
        if old_len > 0 {
            self.buffer.remove(0, old_len);
        }
        self.buffer.insert(0, &result.text);

        // Update cursor/selection based on result
        // IMPORTANT: result.cursor and result.selection are in BYTE positions,
        // but char_pos_to_cursor expects CHARACTER positions. Convert first!
        if let Some((sel_start_byte, sel_end_byte)) = result.selection {
            // Convert byte positions to character positions
            let sel_start_char =
                crate::string_utils::byte_index_to_char_index(&result.text, sel_start_byte);
            let sel_end_char =
                crate::string_utils::byte_index_to_char_index(&result.text, sel_end_byte);
            let start_cursor = self.char_pos_to_cursor(sel_start_char);
            let end_cursor = self.char_pos_to_cursor(sel_end_char);
            self.set_selection(Selection::new(start_cursor, end_cursor));
        } else {
            // Convert byte position to character position
            let cursor_char =
                crate::string_utils::byte_index_to_char_index(&result.text, result.cursor);
            let new_cursor = self.char_pos_to_cursor(cursor_char);
            self.set_cursor(new_cursor);
        }

        self.view
            .ensure_line_visible(self.primary_selection().head.line, self.buffer.line_count());

        self.content_dirty = true;
        true
    }
}
