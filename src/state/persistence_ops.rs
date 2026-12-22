//! File persistence operations (save, save-as, disk baseline checks) for `AppState`.

use super::*;

impl AppState {
    // ─────────────────────────────────────────────────────────────────────────
    // File Operations
    // ─────────────────────────────────────────────────────────────────────────

    /// Save the active tab to its file path.
    ///
    /// Returns an error if the tab has no path (use `save_as` instead), is a
    /// non-document tab, or the file changed on disk since it was opened.
    /// Uses the tab's current encoding for output.
    pub fn save_active_tab(&mut self) -> Result<(), crate::error::Error> {
        self.save_active_tab_with_force(false)
    }

    /// Like [`Self::save_active_tab`], but when `force` is true the on-disk
    /// baseline check is skipped (explicit user overwrite after a conflict).
    pub fn save_active_tab_with_force(&mut self, force: bool) -> Result<(), crate::error::Error> {
        let tab = self
            .active_tab_mut()
            .ok_or_else(|| crate::error::Error::Application("No active tab".to_string()))?;

        if !tab.can_save() {
            return Err(crate::error::Error::Application(
                "This tab cannot be saved".to_string(),
            ));
        }

        let path = tab.path.clone().ok_or_else(|| {
            crate::error::Error::Application("No file path set. Use 'Save As' instead.".to_string())
        })?;

        if !force {
            check_disk_baseline(&path, tab.disk_baseline_hash)?;
        }

        // Encode content using the tab's current encoding
        let encoded_bytes = tab
            .encode_content()
            .map_err(|encoding| crate::error::Error::LossyEncoding { encoding })?;
        let encoding = tab.current_encoding;

        crate::files::atomic::write_atomic(&path, &encoded_bytes).map_err(|e| {
            crate::error::Error::FileWrite {
                path: path.clone(),
                source: e,
            }
        })?;

        // Update disk baseline and (for non-large files) original_bytes
        tab.mark_saved_with_encoded_bytes(encoded_bytes);
        let tab_id = tab.id;
        // Drop the stale recovery file now that the on-disk version is current
        // — prevents the file from hijacking another tab that may inherit this
        // id in a future session (see `resolve_tab_content`).
        crate::config::delete_recovery_content(tab_id);
        info!("Saved file: {} (encoding: {})", path.display(), encoding);
        Ok(())
    }

    /// Save every modified tab that already has a path. Returns false if any
    /// save failed or conflicted. Untitled tabs are left for the caller to
    /// route through Save As.
    pub fn save_all_modified_path_tabs(&mut self) -> bool {
        let indices: Vec<usize> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, tab)| tab.can_save() && tab.is_modified() && tab.path.is_some())
            .map(|(index, _)| index)
            .collect();

        let original_active = self.active_tab_index;
        let mut all_saved = true;
        for index in indices {
            if index >= self.tabs.len() {
                continue;
            }
            let tab_id = self.tabs[index].id;
            self.set_active_tab(index);
            if let Err(error) = self.save_active_tab() {
                warn!("Failed to save tab {}: {}", index, error);
                if let crate::error::Error::ExternalChangeConflict { path } = &error {
                    if self.ui.external_conflict.is_none() {
                        self.ui.external_conflict = Some(ExternalChangeConflict {
                            tab_id,
                            path: path.clone(),
                        });
                        self.ui.show_external_conflict_dialog = true;
                    }
                }
                all_saved = false;
            }
        }
        if original_active < self.tabs.len() {
            self.set_active_tab(original_active);
        }
        all_saved
    }

    /// Index of the first modified tab without a path (needs Save As).
    pub fn first_modified_untitled_tab(&self) -> Option<usize> {
        self.tabs
            .iter()
            .position(|tab| !tab.is_special() && tab.is_modified() && tab.path.is_none())
    }

    /// Save the active tab to a new path.
    ///
    /// Uses the tab's current encoding for output. For "Save As" operations,
    /// the encoding is preserved from the original file or defaults to UTF-8.
    pub fn save_active_tab_as(&mut self, path: PathBuf) -> Result<(), crate::error::Error> {
        let tab = self
            .active_tab_mut()
            .ok_or_else(|| crate::error::Error::Application("No active tab".to_string()))?;

        if !tab.can_save() {
            return Err(crate::error::Error::Application(
                "This tab cannot be saved".to_string(),
            ));
        }

        // Saving back onto the same path is still subject to the baseline
        // check; a genuinely new target was confirmed by the save dialog.
        if tab.path.as_deref() == Some(path.as_path()) {
            check_disk_baseline(&path, tab.disk_baseline_hash)?;
        }

        // Encode content using the tab's current encoding
        let encoded_bytes = tab
            .encode_content()
            .map_err(|encoding| crate::error::Error::LossyEncoding { encoding })?;
        let encoding = tab.current_encoding;

        crate::files::atomic::write_atomic(&path, &encoded_bytes).map_err(|e| {
            crate::error::Error::FileWrite {
                path: path.clone(),
                source: e,
            }
        })?;

        tab.set_path(path.clone());
        // Update disk baseline and (for non-large files) original_bytes
        tab.mark_saved_with_encoded_bytes(encoded_bytes);
        let tab_id = tab.id;
        // Drop the stale recovery file now that the on-disk version is current
        // — see note in `save_active_tab`.
        crate::config::delete_recovery_content(tab_id);

        // Update recent files and save immediately for persistence
        self.settings.add_recent_file(path.clone());
        self.settings_dirty = true;
        // Save immediately to survive app crashes/force-kills
        self.save_settings_if_dirty();

        info!("Saved file as: {} (encoding: {})", path.display(), encoding);
        Ok(())
    }
}
