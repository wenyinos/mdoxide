//! Formatting operations for the MDOxide application.
//!
//! This module contains markdown formatting commands, TOC insertion,
//! and structured document (JSON/YAML/TOML) format/validate.

use super::helpers::{char_index_to_line_col, line_col_to_char_index};
use super::MDOxideApp;
use crate::markdown::{apply_raw_format, insert_or_update_toc, MarkdownFormatCommand, TocOptions};
use crate::state::FileType;
use eframe::egui;
use log::{debug, info, warn};
use rust_i18n::t;

impl MDOxideApp {
    /// Handle a markdown formatting command.
    ///
    /// Uses `tab.content` as the single source of truth so Rendered-mode edits
    /// are never overwritten by a stale `MDOxideEditor` buffer. Records a
    /// range-based undo operation and advances `content_version`.
    pub(crate) fn handle_format_command(
        &mut self,
        ctx: &egui::Context,
        cmd: MarkdownFormatCommand,
    ) {
        self.apply_format_to_active_tab(ctx, cmd, None);
    }

    /// Handle a markdown formatting command with a pre-captured selection.
    ///
    /// This variant is used when the selection was captured at button-click time
    /// to ensure formatting is applied to the correct text even if focus changed.
    pub(crate) fn handle_format_command_with_selection(
        &mut self,
        ctx: &egui::Context,
        cmd: MarkdownFormatCommand,
        captured_selection: Option<(usize, usize)>,
    ) {
        self.apply_format_to_active_tab(ctx, cmd, captured_selection);
    }

    fn apply_format_to_active_tab(
        &mut self,
        ctx: &egui::Context,
        cmd: MarkdownFormatCommand,
        captured_selection: Option<(usize, usize)>,
    ) {
        use crate::editor::{get_mdoxide_editor_mut, EditOperation};

        // In Raw/Split mode, query MDOxideEditor read-only for the latest selection/cursor
        // if no explicit selection was captured — never read buffer text back from it.
        let editor_selection = if captured_selection.is_none()
            && self
                .state
                .active_tab()
                .is_some_and(|t| t.view_mode.shows_raw())
        {
            self.state.active_tab().and_then(|tab| {
                get_mdoxide_editor_mut(ctx, tab.id, |editor| {
                    if editor.has_selection() {
                        let sel = editor.selection();
                        let (start, end) = sel.ordered();
                        let start_char = editor.buffer().try_line_to_char(start.line).unwrap_or(0)
                            + start.column;
                        let end_char =
                            editor.buffer().try_line_to_char(end.line).unwrap_or(0) + end.column;
                        Some((start_char, end_char))
                    } else {
                        let cursor = editor.cursor();
                        let pos = editor.buffer().try_line_to_char(cursor.line).unwrap_or(0)
                            + cursor.column;
                        Some((pos, pos))
                    }
                })
                .flatten()
            })
        } else {
            None
        };

        let Some(tab) = self.state.active_tab_mut() else {
            return;
        };

        let selection = captured_selection
            .or(editor_selection)
            .or(tab.selection)
            .or_else(|| {
                let cursor_pos = tab.cursor_position;
                let char_index = line_col_to_char_index(&tab.content, cursor_pos.0, cursor_pos.1);
                Some((char_index, char_index))
            });

        let result = apply_raw_format(&tab.content, selection, cmd);

        if result.text != tab.content {
            // Compute minimal prefix/suffix range replacement on `tab.content`
            let old_bytes = tab.content.as_bytes();
            let new_bytes = result.text.as_bytes();
            let mut prefix_bytes = 0usize;
            let mut prefix_chars = 0usize;
            for (oc, nc) in tab.content.chars().zip(result.text.chars()) {
                if oc != nc {
                    break;
                }
                prefix_bytes += oc.len_utf8();
                prefix_chars += 1;
            }

            let mut suffix_bytes = 0usize;
            let old_rem = &old_bytes[prefix_bytes..];
            let new_rem = &new_bytes[prefix_bytes..];
            let max_suffix = old_rem.len().min(new_rem.len());
            while suffix_bytes < max_suffix
                && old_rem[old_rem.len() - 1 - suffix_bytes]
                    == new_rem[new_rem.len() - 1 - suffix_bytes]
            {
                suffix_bytes += 1;
            }
            // Snap suffix_bytes down to UTF-8 char boundaries in both strings
            while suffix_bytes > 0
                && (!tab
                    .content
                    .is_char_boundary(tab.content.len() - suffix_bytes)
                    || !result
                        .text
                        .is_char_boundary(result.text.len() - suffix_bytes))
            {
                suffix_bytes -= 1;
            }

            let old_end_bytes = tab.content.len() - suffix_bytes;
            let new_end_bytes = result.text.len() - suffix_bytes;
            let old_mid = tab.content[prefix_bytes..old_end_bytes].to_string();
            let new_mid = &result.text[prefix_bytes..new_end_bytes];

            let mut ops = Vec::with_capacity(2);
            if !old_mid.is_empty() {
                ops.push(EditOperation::Delete {
                    pos: prefix_chars,
                    text: old_mid,
                });
            }
            if !new_mid.is_empty() {
                ops.push(EditOperation::Insert {
                    pos: prefix_chars,
                    text: new_mid.to_string(),
                });
            }

            tab.apply_edit_range(prefix_bytes..old_end_bytes, new_mid);
            tab.record_operations_external(ops);
            tab.break_undo_group();
        }

        if let Some((sel_start, sel_end)) = result.selection {
            let (line, col) = char_index_to_line_col(&tab.content, sel_end);
            tab.cursor_position = (line, col);
            tab.selection = Some((sel_start, sel_end));
            tab.pending_cursor_restore = Some(sel_end);
        } else {
            let (line, col) = char_index_to_line_col(&tab.content, result.cursor);
            tab.cursor_position = (line, col);
            tab.selection = None;
            tab.pending_cursor_restore = Some(result.cursor);
        }

        debug!(
            "Applied formatting via tab.content: {:?}, applied={}, selection={:?}",
            cmd, result.applied, tab.selection
        );
    }

    /// Handle Table of Contents insertion/update.
    ///
    /// Finds an existing TOC block and updates it, or inserts a new one at the cursor.
    pub(crate) fn handle_insert_toc(&mut self) {
        // Check file type first (immutable borrow)
        let is_markdown = self
            .state
            .active_tab()
            .map(|t| t.file_type().is_markdown())
            .unwrap_or(false);

        if !is_markdown {
            let time = self.get_app_time();
            self.state
                .show_toast(t!("notification.toc_markdown_only").to_string(), time, 2.0);
            return;
        }

        // Get the data needed for TOC generation (immutable borrow)
        let (content, cursor_pos) = {
            let tab = match self.state.active_tab() {
                Some(t) => t,
                None => return,
            };
            (tab.content.clone(), tab.cursor_position)
        };

        // Get cursor position as character index for insertion point
        let cursor_char_index = line_col_to_char_index(&content, cursor_pos.0, cursor_pos.1);

        // Generate and insert/update TOC
        let options = TocOptions::default();
        let result = insert_or_update_toc(&content, cursor_char_index, &options);

        // Update content through tab to maintain undo history (mutable borrow)
        if let Some(tab) = self.state.active_tab_mut() {
            tab.set_content(result.text.clone());

            // Update cursor position to after the TOC
            let (line, col) = char_index_to_line_col(&result.text, result.cursor);
            tab.cursor_position = (line, col);
            tab.selection = None;
        }

        // Show feedback
        let time = self.get_app_time();
        let msg = if result.was_update {
            t!("notification.toc_updated", count = result.heading_count).to_string()
        } else if result.heading_count > 0 {
            t!("notification.toc_inserted", count = result.heading_count).to_string()
        } else {
            t!("notification.toc_inserted_empty").to_string()
        };
        self.state.show_toast(&msg, time, 2.0);

        debug!(
            "TOC {}: {} headings",
            if result.was_update {
                "updated"
            } else {
                "inserted"
            },
            result.heading_count
        );
    }

    /// Handle formatting/pretty-printing a structured data document (JSON/YAML/TOML).
    pub(crate) fn handle_format_structured_document(&mut self) {
        use crate::markdown::tree_viewer::{parse_structured_content, serialize_tree};

        let Some(tab) = self.state.active_tab() else {
            let time = self.get_app_time();
            self.state
                .show_toast(t!("notification.no_document_format").to_string(), time, 2.0);
            return;
        };

        let file_type = tab.file_type();
        if !file_type.is_structured() {
            let time = self.get_app_time();
            self.state
                .show_toast(t!("notification.not_structured").to_string(), time, 2.0);
            return;
        }

        let content = tab.content.clone();

        // Convert FileType to StructuredFileType
        let structured_type = match file_type {
            FileType::Json => crate::markdown::tree_viewer::StructuredFileType::Json,
            FileType::Yaml => crate::markdown::tree_viewer::StructuredFileType::Yaml,
            FileType::Toml => crate::markdown::tree_viewer::StructuredFileType::Toml,
            _ => return,
        };

        // Parse and reserialize to format
        match parse_structured_content(&content, structured_type) {
            Ok(tree) => {
                match serialize_tree(&tree, structured_type) {
                    Ok(formatted) => {
                        // Update the tab content
                        if let Some(tab) = self.state.active_tab_mut() {
                            let old_cursor = tab.cursors.primary().head;
                            tab.replace_content_with_undo(formatted, old_cursor);
                        }
                        let time = self.get_app_time();
                        self.state.show_toast(
                            t!("notification.document_formatted").to_string(),
                            time,
                            2.0,
                        );
                        info!("Formatted {} document", file_type.display_name());
                    }
                    Err(e) => {
                        let time = self.get_app_time();
                        self.state.show_toast(
                            t!("notification.format_failed", error = e.to_string()).to_string(),
                            time,
                            3.0,
                        );
                        warn!("Failed to serialize {}: {}", file_type.display_name(), e);
                    }
                }
            }
            Err(e) => {
                let time = self.get_app_time();
                self.state.show_toast(
                    t!("notification.parse_error", error = e.to_string()).to_string(),
                    time,
                    3.0,
                );
                warn!(
                    "Failed to parse {} for formatting: {}",
                    file_type.display_name(),
                    e
                );
            }
        }
    }

    /// Handle validating the syntax of a structured data document (JSON/YAML/TOML).
    pub(crate) fn handle_validate_structured_syntax(&mut self) {
        use crate::markdown::tree_viewer::parse_structured_content;

        let Some(tab) = self.state.active_tab() else {
            let time = self.get_app_time();
            self.state.show_toast(
                t!("notification.no_document_validate").to_string(),
                time,
                2.0,
            );
            return;
        };

        let file_type = tab.file_type();
        if !file_type.is_structured() {
            let time = self.get_app_time();
            self.state
                .show_toast(t!("notification.not_structured").to_string(), time, 2.0);
            return;
        }

        let content = tab.content.clone();

        // Convert FileType to StructuredFileType
        let structured_type = match file_type {
            FileType::Json => crate::markdown::tree_viewer::StructuredFileType::Json,
            FileType::Yaml => crate::markdown::tree_viewer::StructuredFileType::Yaml,
            FileType::Toml => crate::markdown::tree_viewer::StructuredFileType::Toml,
            _ => return,
        };

        // Try to parse to validate
        match parse_structured_content(&content, structured_type) {
            Ok(_) => {
                let time = self.get_app_time();
                self.state.show_toast(
                    t!(
                        "notification.valid_syntax",
                        file_type = file_type.display_name()
                    )
                    .to_string(),
                    time,
                    2.0,
                );
                info!("{} document is valid", file_type.display_name());
            }
            Err(e) => {
                let time = self.get_app_time();
                self.state.show_toast(
                    t!("notification.invalid_syntax", error = e.to_string()).to_string(),
                    time,
                    4.0,
                );
                warn!("{} validation failed: {}", file_type.display_name(), e);
            }
        }
    }
}
