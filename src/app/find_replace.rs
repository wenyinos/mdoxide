//! Find and replace coordination for the MDOxide application.
//!
//! This module contains handlers for opening find/replace panel,
//! navigating matches, selecting occurrences, and replacing text.

use super::MDOxideApp;
use eframe::egui;
use log::debug;
use rust_i18n::t;

impl MDOxideApp {
    /// Handle opening the find panel.
    ///
    /// Opens the find panel, optionally in replace mode.
    pub(crate) fn handle_open_find(&mut self, replace_mode: bool) {
        self.state.ui.show_find_replace = true;
        self.state.ui.find_state.is_replace_mode = replace_mode;
        self.find_replace_panel.request_focus();

        // Trigger initial search if there's already a search term
        if !self.state.ui.find_state.search_term.is_empty() {
            // Clone content to avoid borrow conflict with find_state
            // This is only called when opening find panel, not on every keystroke
            let active = self
                .state
                .active_tab()
                .map(|t| (t.id, t.content_version(), t.content.clone()));
            if let Some((tab_id, version, content)) = active {
                let count = self
                    .state
                    .ui
                    .find_state
                    .find_matches_for(tab_id, version, &content);
                if count > 0 {
                    self.state.ui.scroll_to_match = true;
                }
            }
        }

        debug!("Find panel opened, replace_mode: {}", replace_mode);
    }

    /// Handle find next match action.
    ///
    /// Works when find panel is open OR when there are existing matches from a previous search.
    /// This allows F3 to cycle through matches even after closing the find panel.
    pub(crate) fn handle_find_next(&mut self) {
        // Allow navigation if panel is open OR if there are matches from previous search
        if !self.state.ui.show_find_replace && self.state.ui.find_state.matches.is_empty() {
            return;
        }
        if self.find_matches_stale() {
            self.state.ui.find_state.clear();
            return;
        }

        if let Some(idx) = self.state.ui.find_state.next_match() {
            self.state.ui.scroll_to_match = true;
            debug!("Find next: moved to match {}", idx + 1);
        }
    }

    /// Handle find previous match action.
    ///
    /// Works when find panel is open OR when there are existing matches from a previous search.
    /// This allows Shift+F3 to cycle through matches even after closing the find panel.
    pub(crate) fn handle_find_prev(&mut self) {
        // Allow navigation if panel is open OR if there are matches from previous search
        if !self.state.ui.show_find_replace && self.state.ui.find_state.matches.is_empty() {
            return;
        }
        if self.find_matches_stale() {
            self.state.ui.find_state.clear();
            return;
        }

        if let Some(idx) = self.state.ui.find_state.prev_match() {
            self.state.ui.scroll_to_match = true;
            debug!("Find prev: moved to match {}", idx + 1);
        }
    }

    /// Whether cached matches no longer belong to the active tab/revision.
    fn find_matches_stale(&self) -> bool {
        match self.state.active_tab() {
            Some(tab) => {
                !self
                    .state
                    .ui
                    .find_state
                    .matches_bound_to(tab.id, tab.content_version())
            }
            None => true,
        }
    }

    /// Handle Ctrl+D: Select next occurrence of current word/selection.
    ///
    /// VS Code-style behavior:
    /// - If no selection: select the word under cursor
    /// - If selection exists: find next occurrence and add cursor there
    pub(crate) fn handle_select_next_occurrence(&mut self) {
        let Some(tab) = self.state.active_tab_mut() else {
            return;
        };

        // Get the text to search for
        let search_text = match tab.get_primary_selection_text() {
            Some(text) if !text.is_empty() => text,
            _ => {
                // No word at cursor, try to select word under cursor first
                let primary_pos = tab.cursors.primary().head;
                if let Some((start, end)) = tab.word_range_at_position(primary_pos) {
                    // Select the word under cursor
                    tab.set_selection(start, end);
                    debug!("Selected word at cursor: {}..{}", start, end);
                }
                return;
            }
        };

        // Get the last selection's end position to search from
        let search_from = {
            let selections = tab.cursors.selections();
            // Find the rightmost selection to search after
            selections.iter().map(|s| s.end()).max().unwrap_or(0)
        };

        // Find next occurrence that doesn't overlap with existing selections
        if let Some((start, end)) = tab.find_next_occurrence(&search_text, search_from) {
            // Check if this occurrence is already selected
            let already_selected = tab
                .cursors
                .selections()
                .iter()
                .any(|s| s.start() == start && s.end() == end);

            if !already_selected {
                // Add new selection
                tab.add_selection(start, end);
                debug!(
                    "Added selection at {}..{}, now {} cursor(s)",
                    start,
                    end,
                    tab.cursor_count()
                );
            } else {
                debug!("All occurrences already selected");
            }
        } else {
            debug!("No more occurrences found for '{}'", search_text);
        }
    }

    /// Refresh matches for the active tab when they are missing or stale.
    /// Returns `(tab_id, content, match_count)` for the editable active tab.
    fn ensure_active_find_matches(&mut self) -> Option<(usize, String, usize)> {
        let (tab_id, version, content, can_save) = self.state.active_tab().map(|t| {
            (t.id, t.content_version(), t.content.clone(), t.can_save())
        })?;
        if !can_save {
            return None;
        }
        let stale = !self
            .state
            .ui
            .find_state
            .matches_bound_to(tab_id, version);
        if stale {
            let count = self
                .state
                .ui
                .find_state
                .find_matches_for(tab_id, version, &content);
            return Some((tab_id, content, count));
        }
        let count = self.state.ui.find_state.match_count();
        Some((tab_id, content, count))
    }

    /// Handle replace current match action.
    ///
    /// Operates on the Tab's current text (the single source of truth) and
    /// records the change through the normal undo transaction. This keeps
    /// replacements correct across Raw/Rendered edits and supports undo/redo.
    pub(crate) fn handle_replace_current(&mut self, _ctx: &egui::Context) {
        let Some((tab_id, content, count)) = self.ensure_active_find_matches() else {
            return;
        };
        if count == 0 {
            return;
        }

        let Some(new_content) = self.state.ui.find_state.replace_current(&content) else {
            return;
        };
        if new_content == content {
            return;
        }

        let Some(tab) = self.state.tab_by_id_mut(tab_id) else {
            return;
        };
        tab.break_undo_group();
        tab.set_content(new_content);
        let new_version = tab.content_version();
        let new_text = tab.content.clone();

        let _ = self
            .state
            .ui
            .find_state
            .find_matches_for(tab_id, new_version, &new_text);

        let time = self.get_app_time();
        self.state
            .show_toast(t!("notification.replaced").to_string(), time, 1.5);
        debug!("Replaced current match");
    }

    /// Handle replace all matches action.
    ///
    /// Applies all replacements to the Tab's current text as one undo group.
    pub(crate) fn handle_replace_all(&mut self, _ctx: &egui::Context) {
        let Some((tab_id, content, count)) = self.ensure_active_find_matches() else {
            return;
        };
        if count == 0 {
            return;
        }

        let new_content = self.state.ui.find_state.replace_all(&content);
        if new_content == content {
            return;
        }

        let Some(tab) = self.state.tab_by_id_mut(tab_id) else {
            return;
        };
        tab.break_undo_group();
        tab.set_content(new_content);
        let new_version = tab.content_version();
        let new_text = tab.content.clone();

        let _ = self
            .state
            .ui
            .find_state
            .find_matches_for(tab_id, new_version, &new_text);

        let time = self.get_app_time();
        self.state.show_toast(
            t!(
                "notification.replaced_count",
                count = count,
                suffix = if count == 1 { "" } else { "s" }
            )
            .to_string(),
            time,
            2.0,
        );
        debug!("Replaced all {} matches", count);
    }
}
