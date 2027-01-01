//! Tab management operations for `AppState`.

use super::*;

impl AppState {
    /// Whether any non-special document tabs are open (saved files, scratch notes, viewers).
    pub fn has_open_documents(&self) -> bool {
        if self.is_workspace_mode() {
            return true;
        }
        self.tabs
            .iter()
            .any(|t| !t.is_special() && !t.is_empty_untitled())
    }

    /// True when the Welcome tab should appear on startup (no CLI paths).
    pub fn should_show_welcome_on_empty_launch(&self) -> bool {
        self.settings.show_welcome_on_empty_launch && !self.has_open_documents()
    }

    /// Remove default empty untitled placeholders before showing Welcome or
    /// before opening files passed on the command line.
    pub(crate) fn remove_empty_untitled_tabs(&mut self) {
        let mut i = 0;
        while i < self.tabs.len() {
            if self.tabs[i].is_empty_untitled() {
                self.tabs.remove(i);
                if self.active_tab_index > i {
                    self.active_tab_index -= 1;
                } else if self.active_tab_index >= self.tabs.len() && !self.tabs.is_empty() {
                    self.active_tab_index = self.tabs.len() - 1;
                }
            } else {
                i += 1;
            }
        }
    }

    /// Open the Welcome tab on empty launch, or activate it if it already exists.
    pub fn open_welcome_on_empty_launch(&mut self) {
        if !self.should_show_welcome_on_empty_launch() {
            return;
        }
        self.remove_empty_untitled_tabs();
        self.show_welcome_tab();
    }

    /// Open the Welcome tab, or activate it if it already exists.
    pub fn show_welcome_tab(&mut self) {
        // If Welcome tab already exists, just activate it.
        if let Some(i) = self
            .tabs
            .iter()
            .position(|t| matches!(&t.kind, TabKind::Special(SpecialTabKind::Welcome)))
        {
            self.active_tab_index = i;
            return;
        }

        // Otherwise create it (this should also set active, but we’ll be safe)
        self.open_special_tab(SpecialTabKind::Welcome);
    }

    /// View mode and split ratio to use when opening a file (saved per path, else global default).
    pub fn opening_view_prefs_for_path(&self, path: &std::path::Path) -> (ViewMode, f32) {
        self.settings
            .tab_info_for_path(path)
            .map(|i| (i.view_mode, i.split_ratio))
            .unwrap_or((self.settings.default_view_mode, 0.5))
    }

    /// Create a new empty tab and make it active.
    ///
    /// Returns the index of the new tab.
    /// Applies auto_save_enabled_default and default_view_mode from settings.
    pub fn new_tab(&mut self) -> usize {
        let auto_save_default = self.settings.auto_save_enabled_default;
        let default_view_mode = self.settings.default_view_mode;
        let tab = Tab::new_with_settings(self.next_tab_id, auto_save_default, default_view_mode);
        self.next_tab_id += 1;
        self.tabs.push(tab);
        self.active_tab_index = self.tabs.len() - 1;
        self.ui.find_state.clear();
        debug!(
            "Created new tab at index {} (auto-save: {}, view_mode: {:?})",
            self.active_tab_index, auto_save_default, default_view_mode
        );
        self.active_tab_index
    }

    /// Open a read-only scratch copy of content (used for comparing against
    /// the on-disk version after an external-change conflict).
    pub fn open_untitled_copy(&mut self, content: String, display_name: String) -> usize {
        let mut tab = Tab::new_with_settings(self.next_tab_id, false, crate::config::ViewMode::Raw);
        tab.replace_content_from_recovery(content);
        tab.untitled_display_name = Some(display_name);
        tab.mark_saved();
        self.next_tab_id += 1;
        self.tabs.push(tab);
        self.active_tab_index = self.tabs.len() - 1;
        self.ui.find_state.clear();
        self.active_tab_index
    }

    /// Open or focus a special tab (settings, about, etc.).
    ///
    /// If a tab of this kind already exists, it will be focused instead of
    /// creating a duplicate. Returns the index of the (new or existing) tab.
    pub fn open_special_tab(&mut self, special_kind: SpecialTabKind) -> usize {
        // Check if a tab of this kind already exists
        if let Some(index) = self
            .tabs
            .iter()
            .position(|t| matches!(&t.kind, TabKind::Special(k) if *k == special_kind))
        {
            self.active_tab_index = index;
            debug!(
                "Focused existing special tab {:?} at index {}",
                special_kind, index
            );
            return index;
        }

        // Create a new special tab
        let mut tab = Tab::new(self.next_tab_id);
        tab.kind = TabKind::Special(special_kind);
        tab.needs_focus = false; // Special tabs don't need editor focus
        self.next_tab_id += 1;
        self.tabs.push(tab);
        self.active_tab_index = self.tabs.len() - 1;
        debug!(
            "Created special tab {:?} at index {}",
            special_kind, self.active_tab_index
        );
        self.active_tab_index
    }

    /// Open an image file in an image viewer tab.
    ///
    /// If the same image is already open, focuses that tab instead.
    /// Returns the index of the (new or existing) tab.
    pub fn open_image_tab(&mut self, path: PathBuf, focus: bool) -> Result<usize, std::io::Error> {
        if let Some(index) = self.find_tab_by_path(&path) {
            if focus {
                self.active_tab_index = index;
            }
            return Ok(index);
        }

        let metadata = std::fs::metadata(&path)?;
        let file_size = metadata.len();
        let format_label = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|s| s.to_uppercase())
            .unwrap_or_else(|| "Unknown".to_string());

        let viewer_state = ImageViewerState {
            zoom: 1.0,
            dimensions: None,
            file_size,
            format_label,
            fitted: false,
        };

        let mut tab = Tab::new(self.next_tab_id);
        tab.kind = TabKind::ImageViewer(viewer_state);
        tab.set_path(path.clone());
        tab.needs_focus = false;
        self.next_tab_id += 1;
        self.tabs.push(tab);
        let new_index = self.tabs.len() - 1;

        if focus {
            self.active_tab_index = new_index;
            info!("Opened image viewer: {}", path.display());
        }
        Ok(new_index)
    }

    /// Open a PDF file in a PDF viewer tab.
    ///
    /// If the same PDF is already open, focuses that tab instead.
    /// Returns the index of the (new or existing) tab.
    pub fn open_pdf_tab(&mut self, path: PathBuf, focus: bool) -> Result<usize, std::io::Error> {
        if let Some(index) = self.find_tab_by_path(&path) {
            if focus {
                self.active_tab_index = index;
            }
            return Ok(index);
        }

        let metadata = std::fs::metadata(&path)?;
        let file_size = metadata.len();

        // Defer reading and parsing the PDF to the background thread in PdfViewer
        // so opening a PDF tab never blocks the UI thread.
        let viewer_state = PdfViewerState {
            current_page: 0,
            page_count: 0,
            zoom: 1.0,
            fitted: false,
            file_size,
            error: None,
            loading: true,
            ..Default::default()
        };

        let mut tab = Tab::new(self.next_tab_id);
        tab.kind = TabKind::PdfViewer(viewer_state);
        tab.set_path(path.clone());
        tab.needs_focus = false;
        self.next_tab_id += 1;
        self.tabs.push(tab);
        let new_index = self.tabs.len() - 1;

        if focus {
            self.active_tab_index = new_index;
            info!("Opened PDF viewer: {}", path.display());
        }
        Ok(new_index)
    }

    /// Open a file in a new tab.
    ///
    /// Returns the index of the new tab, or an error if the file couldn't be read.
    /// Pass `app_time` when available so a non-blocking performance warning toast
    /// can be shown for files larger than 10 MB.
    pub fn open_file(
        &mut self,
        path: PathBuf,
        app_time: Option<f64>,
    ) -> Result<usize, std::io::Error> {
        self.open_file_with_focus(path, true, app_time)
    }

    /// Open a file in a new tab with optional focus control.
    ///
    /// If `focus` is true, the new tab becomes active. If false, the file opens
    /// in the background without switching tabs.
    ///
    /// Returns the index of the new tab, or an error if the file couldn't be read.
    /// Pass `app_time` when available so a non-blocking performance warning toast
    /// can be shown for files larger than 10 MB.
    pub fn open_file_with_focus(
        &mut self,
        path: PathBuf,
        focus: bool,
        app_time: Option<f64>,
    ) -> Result<usize, std::io::Error> {
        // Check if file is already open
        if let Some(index) = self.find_tab_by_path(&path) {
            if focus {
                self.active_tab_index = index;
                info!("File already open, switching to tab {}", index);
            } else {
                info!("File already open at tab {} (no focus change)", index);
            }
            return Ok(index);
        }

        // Intercept image files before binary detection — open as image viewer
        if FileType::from_path(&path).is_image() {
            return self.open_image_tab(path, focus);
        }

        // Intercept PDF files before binary detection — open as PDF viewer
        if FileType::from_path(&path).is_pdf() {
            return self.open_pdf_tab(path, focus);
        }

        // Show non-blocking performance warning for large files before loading
        if let (Some(time), Ok(meta)) = (app_time, std::fs::metadata(&path)) {
            let len = meta.len();
            if len > LARGE_FILE_THRESHOLD_BYTES {
                let size_mb = len / (1024 * 1024);
                self.show_toast(
                    t!(
                        "notification.large_file_performance",
                        size = size_mb.to_string()
                    )
                    .to_string(),
                    time,
                    3.0,
                );
            }
        }

        // Read file as bytes for encoding detection
        let bytes = std::fs::read(&path)?;

        // Check for binary files - we can't edit binary data as text
        if is_binary_content(&bytes) {
            let reason = binary_detection_reason(&bytes);
            log::warn!("Cannot open binary file: {} ({})", path.display(), reason);
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "Binary file detected ({}). Use a specialized tool to edit this file.",
                    reason
                ),
            ));
        }

        // Create new tab: restore per-file view mode when known, else use global default
        let auto_save_default = self.settings.auto_save_enabled_default;
        let (view_mode, split_ratio) = self.opening_view_prefs_for_path(&path);
        let mut tab = Tab::with_file_bytes_and_settings(
            self.next_tab_id,
            path.clone(),
            bytes,
            auto_save_default,
            view_mode,
        );
        tab.split_ratio = split_ratio;

        // If view mode is Split but file type doesn't support it, fall back to Raw
        if tab.view_mode == ViewMode::Split && !tab.file_type().supports_split() {
            tab.view_mode = ViewMode::Raw;
        }

        let detected_encoding = tab.current_encoding;
        let opened_view_mode = tab.view_mode;
        self.next_tab_id += 1;
        self.tabs.push(tab);
        let new_index = self.tabs.len() - 1;

        if focus {
            self.active_tab_index = new_index;
            info!(
                "Opened file: {} (encoding: {}, auto-save: {}, view_mode: {:?})",
                path.display(),
                detected_encoding,
                auto_save_default,
                opened_view_mode
            );
        } else {
            info!(
                "Opened file: {} (encoding: {}, in background, auto-save: {}, view_mode: {:?})",
                path.display(),
                detected_encoding,
                auto_save_default,
                opened_view_mode
            );
        }

        // Update recent files and save immediately for persistence
        self.settings.add_recent_file(path.clone());
        self.settings_dirty = true;
        // Save immediately to survive app crashes/force-kills
        self.save_settings_if_dirty();

        Ok(new_index)
    }

    /// Create a loading-placeholder tab for a large file.
    ///
    /// The caller is responsible for spawning a background thread to read the
    /// file and calling `finish_loading()` on the tab when done.
    /// Returns `(tab_index, tab_id)` so the caller can track the loading task.
    pub fn open_file_loading(
        &mut self,
        path: PathBuf,
        file_size: u64,
        focus: bool,
    ) -> (usize, usize) {
        let tab_id = self.next_tab_id;
        let tab = Tab::new_loading(tab_id, path.clone(), file_size);
        self.next_tab_id += 1;
        self.tabs.push(tab);
        let new_index = self.tabs.len() - 1;

        if focus {
            self.active_tab_index = new_index;
        }

        info!(
            "Created loading tab for large file: {} ({:.1} MB)",
            path.display(),
            file_size as f64 / (1024.0 * 1024.0)
        );

        self.settings.add_recent_file(path);
        self.settings_dirty = true;
        self.save_settings_if_dirty();

        (new_index, tab_id)
    }

    /// Find a tab by file path.
    pub fn find_tab_by_path(&self, path: &PathBuf) -> Option<usize> {
        self.tabs.iter().position(|t| t.path.as_ref() == Some(path))
    }

    /// Swap two tabs by their indices, updating the active tab index if needed.
    ///
    /// Returns `true` if the swap was performed.
    pub fn swap_tabs(&mut self, a: usize, b: usize) -> bool {
        if a == b || a >= self.tabs.len() || b >= self.tabs.len() {
            return false;
        }
        self.tabs.swap(a, b);
        // Update active tab index to follow the moved tab
        if self.active_tab_index == a {
            self.active_tab_index = b;
        } else if self.active_tab_index == b {
            self.active_tab_index = a;
        }
        true
    }

    /// Set the active tab by index.
    ///
    /// Returns `true` if the index was valid and the tab was switched.
    pub fn set_active_tab(&mut self, index: usize) -> bool {
        if index < self.tabs.len() {
            let changed = self.active_tab_index != index;
            self.active_tab_index = index;
            if changed {
                self.ui.find_state.clear();
                self.ui.scroll_to_match = false;
                if self.ui.show_find_replace && !self.ui.find_state.search_term.is_empty() {
                    self.ui.find_search_pending = true;
                    self.ui.find_search_requested_at = Some(std::time::Instant::now());
                }
            }
            // Request focus for the newly active tab so user can type immediately
            if let Some(tab) = self.tabs.get_mut(index) {
                tab.needs_focus = true;
            }
            debug!("Switched to tab {}", index);
            true
        } else {
            warn!("Invalid tab index: {}", index);
            false
        }
    }

    /// Close a tab by index.
    ///
    /// Returns `true` if the tab was closed, `false` if it has unsaved changes
    /// (use `force_close_tab` to close anyway).
    ///
    /// # Save Prompt Logic
    ///
    /// A save prompt is shown when the tab has modifications that should be saved.
    /// However, empty untitled files (new tabs with no content) are closed silently
    /// since there's nothing meaningful to preserve.
    pub fn close_tab(&mut self, index: usize) -> bool {
        if let Some(tab) = self.tabs.get(index) {
            if tab.should_prompt_to_save(&self.settings, SavePromptContext::TabClose) {
                // Set up confirmation dialog
                self.ui.show_confirm_dialog = true;
                self.ui.confirm_dialog_message =
                    format!("'{}' has unsaved changes. Close anyway?", tab.title());
                self.ui.pending_action = Some(PendingAction::CloseTab(tab.id));
                return false;
            }
        }
        self.force_close_tab(index)
    }

    /// Force close a tab by its unique `tab_id`, ignoring unsaved changes.
    ///
    /// Returns `true` if the tab existed and was closed.
    pub fn force_close_tab_by_id(&mut self, tab_id: usize) -> bool {
        if let Some(index) = self.tabs.iter().position(|t| t.id == tab_id) {
            self.force_close_tab(index)
        } else {
            false
        }
    }

    /// Force close a tab by index, ignoring unsaved changes.
    ///
    /// Returns `true` if the tab existed and was closed.
    pub fn force_close_tab(&mut self, index: usize) -> bool {
        if index >= self.tabs.len() {
            return false;
        }

        let ephemeral_pdf_path = self.tabs.get(index).and_then(|t| {
            if let TabKind::PdfViewer(vs) = &t.kind {
                if vs.ephemeral_temp_file {
                    return t.path.clone();
                }
            }
            None
        });

        // Persist view mode (and other tab state) before removing so reopen uses it
        if let Some(tab) = self.tabs.get(index) {
            if !tab.is_special() {
                self.settings.upsert_tab_info(tab.to_tab_info());
                self.settings_dirty = true;
            }
        }

        // Clear any pending recovery conflict for this tab so the banner does
        // not reappear if the runtime id is later reused (task 106.5).
        if let Some(tab) = self.tabs.get(index) {
            self.recovery_conflicts.remove(&tab.id);
        }

        self.tabs.remove(index);

        if let Some(path) = ephemeral_pdf_path {
            if let Err(e) = std::fs::remove_file(&path) {
                log::warn!(
                    "Failed to delete ephemeral print-preview PDF {}: {}",
                    path.display(),
                    e
                );
            }
        }

        // Adjust active tab index
        if self.tabs.is_empty() {
            // Create a new empty tab if all tabs are closed
            self.new_tab();
        } else if self.active_tab_index >= self.tabs.len() {
            self.active_tab_index = self.tabs.len() - 1;
        } else if index < self.active_tab_index {
            self.active_tab_index -= 1;
        }

        debug!(
            "Closed tab {}, active is now {}",
            index, self.active_tab_index
        );
        true
    }

    /// Set the display-only title for a pathless document tab (persisted in session).
    pub fn apply_untitled_tab_rename(&mut self, index: usize, new_label: String) {
        let trimmed = new_label.trim().to_string();
        if let Some(tab) = self.tabs.get_mut(index) {
            if matches!(tab.kind, TabKind::Document) && tab.path.is_none() {
                tab.untitled_display_name =
                    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("untitled") {
                        None
                    } else {
                        Some(trimmed)
                    };
            }
        }
    }

    /// Close the active tab.
    pub fn close_active_tab(&mut self) -> bool {
        self.close_tab(self.active_tab_index)
    }

    /// Check if any tabs have unsaved changes that warrant a save prompt.
    ///
    /// Uses [`Tab::should_prompt_to_save`] with [`SavePromptContext::AppExit`] per tab.
    /// Empty untitled tabs never count. When **Quick note workflow** is enabled,
    /// modified pathless tabs are excluded so the app can exit without a dialog.
    pub fn has_unsaved_changes(&self) -> bool {
        self.tabs
            .iter()
            .any(|t| t.should_prompt_to_save(&self.settings, SavePromptContext::AppExit))
    }

    /// True if any editable document tab has unsaved content (for crash-recovery throttling).
    ///
    /// Wider than [`Self::has_unsaved_changes`]: includes pathless tabs when quick-note
    /// mode suppresses save prompts.
    pub fn any_modified_document_tab(&self) -> bool {
        self.tabs.iter().any(|t| {
            matches!(t.kind, TabKind::Document)
                && !t.is_loading()
                && !t.is_load_error()
                && t.is_modified()
        })
    }
}
