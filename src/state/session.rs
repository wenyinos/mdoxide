//! Session persistence, crash recovery, and conflict resolution for `AppState`.

use super::*;

impl AppState {
    pub(crate) fn restore_tabs_from_settings(&mut self) {
        // Check if session restore is enabled
        if !self.settings.restore_session {
            debug!("Session restore disabled in settings, skipping tab restoration");
            return;
        }

        let tab_infos: Vec<TabInfo> = self.settings.last_open_tabs.clone();
        let saved_active_index = self.settings.active_tab_index;

        if tab_infos.is_empty() {
            debug!("No tabs to restore from previous session");
            return;
        }

        // Replace the placeholder empty tab created by the constructor.
        if self.tabs.len() == 1 && self.tabs[0].is_empty_untitled() {
            self.tabs.clear();
        }

        info!("Restoring {} tab(s) from previous session", tab_infos.len());

        let auto_save_default = self.settings.auto_save_enabled_default;

        for tab_info in &tab_infos {
            if let Some(path) = &tab_info.path {
                let file_type = FileType::from_path(path);

                // Viewer tabs: restore as viewer instead of document
                if file_type.is_image() {
                    match self.open_image_tab(path.clone(), false) {
                        Ok(_) => debug!("Restored image viewer tab: {}", path.display()),
                        Err(e) => warn!("Could not restore image tab '{}': {}", path.display(), e),
                    }
                    continue;
                }
                if file_type.is_pdf() {
                    match self.open_pdf_tab(path.clone(), false) {
                        Ok(_) => debug!("Restored PDF viewer tab: {}", path.display()),
                        Err(e) => warn!("Could not restore PDF tab '{}': {}", path.display(), e),
                    }
                    continue;
                }

                // Regular document tabs: read bytes for encoding detection
                match std::fs::read(path) {
                    Ok(bytes) => {
                        let tab = Tab::from_tab_info_with_bytes(
                            self.next_tab_id,
                            tab_info,
                            bytes,
                            auto_save_default,
                        );
                        let encoding = tab.current_encoding;
                        self.next_tab_id += 1;
                        self.tabs.push(tab);
                        debug!("Restored tab: {} (encoding: {})", path.display(), encoding);
                    }
                    Err(e) => {
                        warn!(
                            "Could not restore tab for '{}': {}. File may have been moved or deleted.",
                            path.display(),
                            e
                        );
                    }
                }
            } else {
                // Skip tabs without a path (unsaved documents)
                debug!("Skipping unsaved tab from session restore");
            }
        }

        // Restore active tab index (clamped to valid range)
        if !self.tabs.is_empty() {
            self.active_tab_index = saved_active_index.min(self.tabs.len() - 1);
            info!(
                "Restored {} tab(s), active tab index: {}",
                self.tabs.len(),
                self.active_tab_index
            );
        } else {
            self.new_tab();
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Session State Persistence (Crash Recovery)
    // ─────────────────────────────────────────────────────────────────────────

    /// Capture the current session state for persistence.
    ///
    /// This creates a complete snapshot of the current editor session,
    /// including all open tabs, their content state, and editor positions.
    pub fn capture_session_state(&self) -> crate::config::SessionState {
        use crate::config::{SessionAppMode, SessionState, SessionTabState};

        let active_tab_id = self.tabs.get(self.active_tab_index).map(|t| t.id);

        let tabs: Vec<SessionTabState> = self
            .tabs
            .iter()
            .filter(|tab| match &tab.kind {
                // Special tabs are UI panels — never persist (see docs/technical/ui/special-tabs.md).
                TabKind::Special(_) => false,
                TabKind::PdfViewer(vs) => !vs.ephemeral_temp_file,
                _ => true,
            })
            .map(|tab| {
                let file_mtime = tab.path.as_ref().and_then(|p| Self::get_file_mtime(p));

                let original_content_hash = if !tab.is_modified() {
                    Some(tab.content_hash())
                } else {
                    None
                };

                SessionTabState {
                    tab_id: tab.id,
                    path: tab.path.clone(),
                    display_title: tab.persisted_session_display_title(),
                    view_mode: tab.view_mode,
                    cursor_char_index: tab.cursors.primary().head,
                    cursor_position: tab.cursor_position,
                    selection: tab.cursors.selection_range(),
                    scroll_offset: tab.scroll_offset,
                    rendered_scroll_offset: 0.0, // Will be captured if in rendered mode
                    has_unsaved_content: tab.is_modified(),
                    file_mtime,
                    original_content_hash,
                    csv_delimiter: None, // Will be populated by inject_csv_delimiters in app.rs
                }
            })
            .collect();

        let app_mode = if let Some(root) = self.app_mode.workspace_root() {
            // Canonicalize and normalize the path to ensure consistent storage across restarts
            // normalize_path removes Windows \\?\ prefix from canonicalized paths
            let canonical_root = root
                .canonicalize()
                .map(crate::path_utils::normalize_path)
                .unwrap_or_else(|_| root.clone());
            debug!(
                "Capturing session state with workspace: {} (canonical: {})",
                root.display(),
                canonical_root.display()
            );
            SessionAppMode::Workspace {
                root: Some(canonical_root),
            }
        } else {
            debug!("Capturing session state in single-file mode");
            SessionAppMode::SingleFile
        };

        let active_tab_index = active_tab_id
            .and_then(|id| tabs.iter().position(|t| t.tab_id == id))
            .unwrap_or(0);

        SessionState {
            version: 1,
            saved_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
            clean_shutdown: true,
            tabs,
            active_tab_index,
            app_mode,
            zen_mode: self.ui.zen_mode,
        }
    }

    /// Save recovery content for tabs with unsaved changes.
    ///
    /// Captures each modified tab's current buffer along with its on-disk
    /// identity (`path` + hash of the content the tab was loaded from) so
    /// restore can reject recovery files whose tab id was reused for a
    /// different document or whose disk file was changed externally
    /// (task 106 — hardened session recovery).
    /// Collect modified tabs whose body changed since the last recovery write.
    ///
    /// The caller (UI thread) clones only changed bodies; JSON serialization
    /// and disk I/O run on the recovery writer thread.
    pub fn take_recovery_jobs(&mut self) -> Vec<crate::config::RecoveryTabJob> {
        let mut jobs = Vec::new();
        for tab in &mut self.tabs {
            if tab.is_special() {
                continue;
            }
            let modified = tab.is_modified_cached();
            if !modified {
                tab.set_last_recovery_version(Some(tab.content_version));
                continue;
            }
            if tab.last_recovery_version == Some(tab.content_version) {
                continue;
            }
            jobs.push(crate::config::RecoveryTabJob {
                tab_id: tab.id,
                content: tab.content.clone(),
                path: tab.path.clone(),
                disk_hash: tab.disk_content_hash(),
                content_version: tab.content_version,
            });
        }
        jobs
    }

    /// Advance `last_recovery_version` for tabs whose background recovery
    /// snapshot was confirmed written to disk.
    pub fn apply_recovery_acks(&mut self, acks: &[(usize, u64)]) {
        for &(tab_id, version) in acks {
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                if tab.content_version == version
                    || tab
                        .last_recovery_version
                        .map_or(true, |prev| version > prev)
                {
                    tab.set_last_recovery_version(Some(version));
                }
            }
        }
    }

    /// Synchronous recovery write used on shutdown (after the writer is flushed).
    ///
    /// Returns true only if every modified tab body was written successfully.
    pub fn save_recovery_content(&mut self) -> bool {
        use crate::config::save_recovery_content;

        // Clean tabs must not leave recovery/autosave files behind: a later
        // launch would otherwise offer to restore edits that no longer exist.
        for tab in &self.tabs {
            if tab.is_special() || tab.is_modified() {
                continue;
            }
            crate::config::delete_recovery_content(tab.id);
            crate::config::delete_auto_save(tab.id, tab.path.as_ref());
        }

        let mut all_saved = true;
        let mut acks = Vec::new();
        for job in self.take_recovery_jobs() {
            if save_recovery_content(job.tab_id, &job.content, job.path.as_deref(), job.disk_hash) {
                acks.push((job.tab_id, job.content_version));
            } else {
                warn!("Failed to save recovery content for tab {}", job.tab_id);
                all_saved = false;
            }
        }
        self.apply_recovery_acks(&acks);
        all_saved
    }

    /// Whether the given tab id currently has a recovery-vs-disk conflict.
    ///
    /// Used by the central panel to decide whether to render the conflict
    /// banner above the editor (task 106.5).
    pub fn has_recovery_conflict(&self, tab_id: usize) -> bool {
        self.recovery_conflicts.contains_key(&tab_id)
    }

    /// Read-only access to a recovery conflict (mostly for tests / UI).
    pub fn recovery_conflict(&self, tab_id: usize) -> Option<&RecoveryConflict> {
        self.recovery_conflicts.get(&tab_id)
    }

    /// Banner action: dismiss the recovery conflict, leaving the recovered
    /// buffer in place. The tab stays modified and the user can save manually
    /// (task 106.5). Returns `true` if a conflict was actually cleared.
    pub fn keep_recovered_buffer(&mut self, tab_id: usize) -> bool {
        let removed = self.recovery_conflicts.remove(&tab_id).is_some();
        if removed {
            log::info!(
                "Recovery conflict for tab {} resolved: kept recovered buffer",
                tab_id
            );
        }
        removed
    }

    /// Banner action: replace the tab's buffer with the on-disk content
    /// captured at restore time and mark the tab saved (no longer modified).
    /// Clears the conflict entry on success.
    ///
    /// Returns `true` if a conflict was found and the buffer was replaced.
    /// Untitled tabs and unknown tab ids return `false` without touching
    /// state. Used by the central panel banner (task 106.5).
    pub fn apply_reload_from_disk_for_conflict(&mut self, tab_id: usize) -> bool {
        let Some(conflict) = self.recovery_conflicts.remove(&tab_id) else {
            return false;
        };
        let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return false;
        };
        let Some(tab) = self.tabs.get_mut(idx) else {
            return false;
        };

        tab.reload_from_conflict(conflict.on_disk_content);

        // Clamp cursor to new content length so the user does not land past EOF.
        let max_chars = tab.content.chars().count();
        let cursor = tab.cursors.primary().head.min(max_chars);
        tab.pending_cursor_restore = Some(cursor);

        log::info!(
            "Recovery conflict for tab {} resolved: reloaded from disk",
            tab_id
        );
        true
    }

    /// Delete every `recovery/<tab_id>.json` whose id is NOT currently open
    /// AND every `untitled_<tab_id>.md.autosave` whose id is not in use
    /// (task 106.6 — autosave hardening).
    ///
    /// Call once after session restore is fully complete. Tab ids are
    /// reassigned every launch and both the recovery and autosave folders
    /// are append-only, so leftover files from previous sessions would
    /// otherwise sit there indefinitely and risk hijacking unrelated tabs
    /// in a future restore — see safety note on `resolve_tab_content`.
    pub fn prune_stale_recovery_files(&self) {
        use std::collections::HashSet;
        let valid_ids: HashSet<usize> = self
            .tabs
            .iter()
            .filter(|t| !t.is_special())
            .map(|t| t.id)
            .collect();
        crate::config::prune_recovery_dir(&valid_ids);
        crate::config::prune_auto_save_dir(&valid_ids);
    }

    /// Restore session from a SessionRestoreResult.
    ///
    /// This replaces the current tabs with those from the session state,
    /// optionally using recovered content for tabs with unsaved changes.
    ///
    /// Returns `true` if any tabs were restored.
    pub fn restore_from_session_result(
        &mut self,
        result: &crate::config::SessionRestoreResult,
    ) -> bool {
        let Some(session) = &result.session else {
            return false;
        };

        if session.tabs.is_empty() {
            return false;
        }

        // Build the restored set separately: only replace the current tabs
        // when at least one tab was restored. A failed session read must not
        // leave the user with an empty window.
        let old_tabs = std::mem::take(&mut self.tabs);
        let old_active_index = self.active_tab_index;

        let mut restored_count = 0;

        for session_tab in &session.tabs {
            // Viewer tabs: restore as viewer instead of document
            if let Some(path) = &session_tab.path {
                let file_type = FileType::from_path(path);
                if file_type.is_image() {
                    match self.open_image_tab(path.clone(), false) {
                        Ok(_) => {
                            restored_count += 1;
                        }
                        Err(e) => warn!("Could not restore image tab '{}': {}", path.display(), e),
                    }
                    continue;
                }
                if file_type.is_pdf() {
                    match self.open_pdf_tab(path.clone(), false) {
                        Ok(_) => {
                            restored_count += 1;
                        }
                        Err(e) => warn!("Could not restore PDF tab '{}': {}", path.display(), e),
                    }
                    continue;
                }
            }

            // Try to load content from various sources
            let resolved = self.resolve_tab_content(session_tab, result);

            // Extract the conflict (recovered + on-disk pair) before consuming
            // the resolved enum so the match arm below can apply the recovered
            // buffer the same way it does for plain `Recovered`. The conflict
            // is then stored in `self.recovery_conflicts` (task 106.5) keyed
            // by the tab id we are about to assign so the central panel banner
            // can render `Keep Recovered` / `Reload from Disk`.
            let pending_conflict: Option<(usize, RecoveryConflict)> = match &resolved {
                Some(ResolvedContent::RecoveredWithDiskDivergence {
                    content,
                    on_disk_content,
                }) => Some((
                    self.next_tab_id,
                    RecoveryConflict {
                        recovered_content: content.clone(),
                        on_disk_content: on_disk_content.clone(),
                    },
                )),
                _ => None,
            };

            if let Some(resolved) = resolved {
                let mut tab = match resolved {
                    ResolvedContent::Recovered(content) => {
                        // No divergence: try_apply_recovery already verified that
                        // either disk == content, or disk was unreadable. In both
                        // cases `original_content = content` is the only safe
                        // anchor we have, so `Tab::with_file` is correct here.
                        if let Some(path) = &session_tab.path {
                            let mut t =
                                Tab::with_file(self.next_tab_id, path.clone(), content.clone());
                            t.set_encoding_metadata(Some("utf-8"), "utf-8");
                            t
                        } else {
                            let mut t = Tab::new(self.next_tab_id);
                            t.replace_content_from_recovery(content.clone());
                            t
                        }
                    }
                    ResolvedContent::RecoveredWithDiskDivergence {
                        content,
                        on_disk_content,
                    } => {
                        // CRITICAL: original_content must be the on-disk text,
                        // NOT the recovered buffer. Otherwise the tab loses its
                        // identity link to the file on disk: `is_modified()`
                        // returns false and `disk_content_hash()` hashes the
                        // recovered buffer instead of disk, which poisons the
                        // next recovery snapshot's `original_content_hash`. The
                        // hash check in `try_apply_recovery` then rejects the
                        // recovery on the *following* launch and silently
                        // discards all edits made since the previous recovery
                        // (data-loss bug — see `docs/technical/files/
                        // session-persistence.md`, "Disk-hash anchoring across
                        // recovery cycles").
                        if let Some(path) = &session_tab.path {
                            let mut t = Tab::with_file(
                                self.next_tab_id,
                                path.clone(),
                                on_disk_content.clone(),
                            );
                            t.set_encoding_metadata(Some("utf-8"), "utf-8");
                            // Swap in the recovered buffer without losing the
                            // disk anchor. `set_content` records one undo entry
                            // (so Ctrl+Z brings the user back to disk if they
                            // want), bumps `content_version`, and ensures all
                            // is_modified caches see content != original_content.
                            t.set_content(content.clone());
                            t
                        } else {
                            // Untitled tabs cannot have divergence (no disk),
                            // but handle for completeness.
                            let mut t = Tab::new(self.next_tab_id);
                            t.replace_content_from_recovery(content.clone());
                            t
                        }
                    }
                    ResolvedContent::FromDisk {
                        content,
                        original_bytes,
                        encoding,
                        had_bom,
                    } => {
                        let disk_baseline_hash = Some(hash_bytes(&original_bytes));
                        if let Some(path) = &session_tab.path {
                            let file_type = FileType::from_path(path);
                            let is_large_file = content.len() >= LARGE_FILE_THRESHOLD;

                            let (original_content_str, original_content_hash, final_original_bytes) =
                                if is_large_file {
                                    log::info!(
                                    "Restoring large file from disk ({} bytes): using hash-based modification detection",
                                    content.len()
                                );
                                    (
                                        String::new(),
                                        Some(Tab::compute_content_hash(&content)),
                                        Vec::new(),
                                    )
                                } else {
                                    (content.clone(), None, original_bytes)
                                };

                            let edit_history = if is_large_file {
                                EditHistory::with_max_groups(LARGE_FILE_MAX_UNDO_GROUPS)
                            } else {
                                EditHistory::new()
                            };

                            let t = Tab {
                                document: Document {
                                    path: Some(path.clone()),
                                    line_ending: LineEnding::detect(&content),
                                    preview_locked: false,
                                    content,
                                    original_content: original_content_str,
                                    original_content_hash,
                                    is_large_file,
                                    edit_history,
                                    content_version: 0,
                                    source_epoch: 0,
                                    file_type,
                                    last_auto_save_content_hash: None,
                                    detected_encoding: Some(encoding),
                                    original_bytes: final_original_bytes,
                                    current_encoding: encoding,
                                    had_bom,
                                    pending_undo_snapshot: None,
                                    undo_snapshot_version: 0,
                                    cached_text_stats: TextStats::default(),
                                    cached_text_stats_version: u64::MAX,
                                    cached_is_modified: false,
                                    cached_is_modified_version: u64::MAX,
                                    save_version: 0,
                                    cached_is_modified_save_version: u64::MAX,
                                    cached_needs_cjk: false,
                                    cached_needs_cjk_version: u64::MAX,
                                    cached_needs_complex_script: false,
                                    cached_needs_complex_script_version: u64::MAX,
                                    last_auto_save_content_version: None,
                                    last_recovery_version: None,
                                    cached_content_hash: std::cell::Cell::new(None),
                                    disk_baseline_hash,
                                },
                                id: self.next_tab_id,
                                kind: TabKind::Document,
                                tab_content: TabContent::Ready,
                                untitled_display_name: None,
                                cursors: MultiCursor::new(),
                                cursor_position: (0, 0),
                                selection: None,
                                scroll_offset: 0.0,
                                content_height: 0.0,
                                viewport_height: 0.0,
                                pending_scroll_offset: None,
                                pending_cursor_restore: None,
                                pending_scroll_ratio: None,
                                rendered_line_mappings: Vec::new(),
                                raw_line_height: 20.0,
                                pending_scroll_to_line: None,
                                pending_scroll_anchor: None,
                                skip_cursor_sync: false,
                                view_mode: ViewMode::Raw,
                                needs_focus: false,
                                transient_highlight: TransientHighlight::new(),
                                auto_save_enabled: false,
                                last_edit_time: None,
                                fold_state: FoldState::new(),
                                split_ratio: 0.5,
                                pipeline_state: TabPipelineState::default(),
                            };
                            t
                        } else {
                            let mut t = Tab::new(self.next_tab_id);
                            t.replace_content_from_recovery(content.clone());
                            t
                        }
                    }
                };

                self.next_tab_id += 1;

                // Restore editor state
                tab.view_mode = session_tab.view_mode;
                tab.cursor_position = session_tab.cursor_position;
                tab.scroll_offset = session_tab.scroll_offset;

                // Restore cursor from char index
                tab.cursors.set_single(crate::state::Selection::cursor(
                    session_tab.cursor_char_index,
                ));
                if let Some((start, end)) = session_tab.selection {
                    tab.cursors
                        .set_single(crate::state::Selection::new(start, end));
                }
                tab.sync_cursor_from_primary();

                // If we loaded from recovery content, mark as modified
                if session_tab.has_unsaved_content
                    && result.recovered_content.contains_key(&session_tab.tab_id)
                {
                    // Content was recovered - it's modified relative to what's on disk
                    // The original_content field stays as the disk version
                }

                if session_tab.path.is_none() {
                    tab.untitled_display_name =
                        persisted_untitled_label_from_session(&session_tab.display_title);
                }

                self.tabs.push(tab);
                restored_count += 1;

                // If this tab was applied with a recovery-vs-disk divergence,
                // record the conflict so the central panel renders the
                // Keep Recovered / Reload from Disk banner above the editor
                // (task 106.5). Conflicts are keyed by the tab's runtime id.
                if let Some((tab_id, conflict)) = pending_conflict {
                    log::info!(
                        "Recovery conflict for tab {} ({}): recovered buffer differs \
                         from current disk content; banner will be shown.",
                        tab_id,
                        session_tab.display_title
                    );
                    self.recovery_conflicts.insert(tab_id, conflict);
                }

                debug!(
                    "Restored tab {} from session: {}",
                    session_tab.tab_id, session_tab.display_title
                );
            } else {
                warn!(
                    "Could not restore tab {}: {}",
                    session_tab.tab_id, session_tab.display_title
                );
            }
        }

        // Restore active tab index
        if !self.tabs.is_empty() {
            self.active_tab_index = session.active_tab_index.min(self.tabs.len() - 1);
        }

        // Restore Zen Mode state
        self.ui.zen_mode = session.zen_mode;

        // Restore workspace mode if it was active
        if let crate::config::SessionAppMode::Workspace { root: Some(root) } = &session.app_mode {
            // Validate the path is not empty
            if root.as_os_str().is_empty() {
                debug!(
                    "Session had workspace mode but path was empty, starting in single-file mode"
                );
            } else {
                debug!(
                    "Session had workspace mode active, attempting to restore: {}",
                    root.display()
                );

                // Try to canonicalize the path to resolve any relative paths or symlinks
                // normalize_path removes Windows \\?\ prefix from canonicalized paths
                let canonical_root = root
                    .canonicalize()
                    .map(crate::path_utils::normalize_path)
                    .unwrap_or_else(|e| {
                        debug!(
                            "Could not canonicalize workspace path {}: {}",
                            root.display(),
                            e
                        );
                        root.clone()
                    });

                if !canonical_root.exists() {
                    // Workspace path no longer exists - could be deleted or moved
                    warn!(
                        "Workspace folder no longer exists: {}. Starting in single-file mode.",
                        canonical_root.display()
                    );
                    debug!(
                        "The saved workspace path does not exist on disk. \
                         The folder may have been moved, renamed, or deleted. \
                         Original path: {}, canonical: {}",
                        root.display(),
                        canonical_root.display()
                    );
                } else if !canonical_root.is_dir() {
                    // Path exists but is not a directory - unlikely but handle it
                    warn!(
                        "Workspace path exists but is not a directory: {}. Starting in single-file mode.",
                        canonical_root.display()
                    );
                } else {
                    // Path exists and is a directory - try to open it
                    info!("Restoring workspace: {}", canonical_root.display());
                    match self.open_workspace(canonical_root.clone()) {
                        Ok(_) => {
                            debug!(
                                "Successfully restored workspace mode for: {}",
                                canonical_root.display()
                            );
                        }
                        Err(e) => {
                            warn!(
                                "Failed to restore workspace '{}': {}. Starting in single-file mode.",
                                canonical_root.display(),
                                e
                            );
                        }
                    }
                }
            }
        } else {
            debug!("Session was in single-file mode, no workspace to restore");
        }

        if restored_count == 0 {
            self.tabs = old_tabs;
            self.active_tab_index = old_active_index.min(self.tabs.len().saturating_sub(1));
            warn!("Session restore yielded no tabs; keeping the existing tab set");
            return false;
        }

        info!(
            "Restored {} of {} tabs from session{}{}",
            restored_count,
            session.tabs.len(),
            if session.zen_mode {
                " (Zen Mode enabled)"
            } else {
                ""
            },
            if self.app_mode.is_workspace() {
                " (Workspace mode)"
            } else {
                ""
            }
        );

        restored_count > 0
    }

    /// Identity-gated recovery application (task 106.4).
    ///
    /// Returns `Some(ResolvedContent)` only when the recovery file is safe to
    /// apply. Identity is verified in three layers:
    ///
    /// 1. **Legacy bypass** — pre-task-106 recovery files have neither `path`
    ///    nor `original_content_hash` set. Those fall back to the historical
    ///    "tab id only" matching (`has_unsaved_content` was already required
    ///    by the caller) so users upgrading from older MDOxide versions don't
    ///    silently lose recovered buffers. No conflict banner can be raised
    ///    in this branch because we have no identity to compare against.
    /// 2. **Path equality** — `recovered.path` must equal `session_tab.path`.
    ///    A mismatch indicates the `tab_id` was reused for an unrelated
    ///    document (the original "bleed" data-loss hazard). Untitled tabs are
    ///    covered by this check too: both sides must have `path == None`.
    /// 3. **Disk hash** — when the tab is path-backed, the file exists on
    ///    disk, and `recovered.original_content_hash` is `Some(want)`, the
    ///    current disk content is hashed (using the same algorithm as
    ///    [`crate::config::hash_content`]). A mismatch means the
    ///    file was edited externally between sessions; we reject the
    ///    recovery and fall through to a fresh disk load. If the file is
    ///    unreadable as UTF-8 we trust the path-only identity to avoid
    ///    losing the user's recovered edits to encoding edge cases.
    ///
    /// On a clean identity match the buffer is applied via either
    /// [`ResolvedContent::Recovered`] (no divergence — disk is byte-for-byte
    /// identical to the recovered buffer) or
    /// [`ResolvedContent::RecoveredWithDiskDivergence`] (disk has the same
    /// hash the recovery was anchored to but its current content differs
    /// from the recovered buffer — the user had unsaved edits we want to
    /// surface via the conflict banner from task 106.5).
    pub(super) fn try_apply_recovery(
        session_tab: &crate::config::SessionTabState,
        recovered: &crate::config::RecoveryContent,
    ) -> Option<ResolvedContent> {
        let is_legacy = recovered.path.is_none() && recovered.original_content_hash.is_none();

        if is_legacy {
            // Pre-task-106 recovery file with no identity to verify. An
            // identity-less buffer may only be restored to an untitled tab:
            // applying it to a path-backed tab is the exact cross-tab bleed
            // that silently overwrote a user's file (see
            // `test_recovery_identity_original_bleeding_repro_rejected`).
            if session_tab.path.is_some() {
                warn!(
                    "Rejecting legacy recovery for path-backed tab {} ({}): \
                     no identity to verify; recovery file will be pruned.",
                    session_tab.tab_id, session_tab.display_title
                );
                crate::diag::event(
                    "session_recovery_identity_mismatch",
                    format!(
                        "tab_id={} title={} session_path={:?} reason=legacy_no_identity",
                        session_tab.tab_id, session_tab.display_title, session_tab.path,
                    ),
                );
                return None;
            }
            // Preserve historical behaviour so upgrading users keep their
            // recovered buffers; the caller already required has_unsaved_content
            // and `prune_stale_recovery_files` cleans up dangling tab ids.
            debug!(
                "Applying legacy recovery (no identity) for tab {} ({})",
                session_tab.tab_id, session_tab.display_title
            );
            return Some(ResolvedContent::Recovered(recovered.content.clone()));
        }

        // Layer 2: path equality (covers untitled-tab case via None == None).
        if recovered.path != session_tab.path {
            warn!(
                "Rejecting recovery for tab {} ({}): recovered path {:?} \
                 does not match session path {:?}; recovery file is from a \
                 reused tab id and will be pruned.",
                session_tab.tab_id, session_tab.display_title, recovered.path, session_tab.path
            );
            crate::diag::event(
                "session_recovery_identity_mismatch",
                format!(
                    "tab_id={} title={} session_path={:?} recovered_path={:?} \
                     reason=path_mismatch",
                    session_tab.tab_id, session_tab.display_title, session_tab.path, recovered.path,
                ),
            );
            return None;
        }

        // Layer 3: disk hash check (path-backed tabs whose file exists).
        // We read the disk text once and reuse it for the divergence check
        // below to avoid two reads.
        let disk_content: Option<String> = session_tab
            .path
            .as_ref()
            .filter(|p| p.exists())
            .and_then(|p| std::fs::read_to_string(p).ok());

        if let (Some(want), Some(disk)) = (recovered.original_content_hash, disk_content.as_ref()) {
            let got = crate::config::hash_content(disk);
            if got != want && crate::config::hash_content_legacy(disk) != want {
                warn!(
                    "Rejecting recovery for tab {} ({}): disk content hash {:?} \
                     does not match recovered original_content_hash {:?}; the \
                     file changed externally between sessions.",
                    session_tab.tab_id, session_tab.display_title, got, want
                );
                crate::diag::event(
                    "session_recovery_identity_mismatch",
                    format!(
                        "tab_id={} title={} session_path={:?} recovered_path={:?} \
                         expected_hash={:?} disk_hash={:?} reason=hash_mismatch",
                        session_tab.tab_id,
                        session_tab.display_title,
                        session_tab.path,
                        recovered.path,
                        Some(want),
                        Some(got),
                    ),
                );
                return None;
            }
        }

        // Identity OK. If the path-backed tab has disk content that differs
        // from the recovered buffer, surface as RecoveredWithDiskDivergence so
        // the conflict banner can offer Keep Recovered / Reload from Disk.
        // If we couldn't read the disk (encoding failure, missing file), we
        // skip divergence detection — the banner is purely informational and
        // not safety-critical when identity already matched.
        let divergence = disk_content
            .as_deref()
            .filter(|disk| *disk != recovered.content.as_str())
            .map(|d| d.to_string());

        debug!(
            "Using recovered content for tab {} ({}) (divergent_disk={})",
            session_tab.tab_id,
            session_tab.display_title,
            divergence.is_some()
        );

        Some(match divergence {
            Some(on_disk_content) => ResolvedContent::RecoveredWithDiskDivergence {
                content: recovered.content.clone(),
                on_disk_content,
            },
            None => ResolvedContent::Recovered(recovered.content.clone()),
        })
    }

    /// Resolve content for a tab from various sources.
    ///
    /// Priority:
    /// 1. Recovery content (if the session itself flagged the tab as having
    ///    unsaved changes AND the recovery file's identity matches —
    ///    see [`Self::try_apply_recovery`])
    /// 2. File on disk (if path exists)
    /// 3. None (if file is missing and no recovery content)
    ///
    /// **Safety:** Recovery files live in `recovery/<tab_id>.json` and persist
    /// across launches, but the `tab_id` namespace is per-session and starts at
    /// 0 every launch. A leftover recovery file from a previous session can
    /// otherwise be applied to an unrelated tab in the current session that
    /// happens to be assigned the same id (silent data loss — the corrupted
    /// tab is presented as clean and a save would overwrite the real file).
    /// We therefore only consult recovery content when the session_tab itself
    /// declared `has_unsaved_content` AND the recovery file's `path` +
    /// `original_content_hash` line up with the tab's on-disk identity (task
    /// 106.4). Mismatched recovery is logged with a `session_recovery_*`
    /// diag event and pruned at startup by `prune_stale_recovery_files`.
    pub(super) fn resolve_tab_content(
        &self,
        session_tab: &crate::config::SessionTabState,
        result: &crate::config::SessionRestoreResult,
    ) -> Option<ResolvedContent> {
        use chardetng::EncodingDetector;

        // First, check if we have recovery content — but only trust it if the
        // session itself flagged the tab as having unsaved changes AND the
        // recovery file's identity matches the tab's on-disk identity (task
        // 106.4). Identity here means the recovery file's `path` and
        // `original_content_hash` are consistent with the session tab's path
        // and the current disk content.
        if let Some(recovered) = result.recovered_content.get(&session_tab.tab_id) {
            if !session_tab.has_unsaved_content {
                warn!(
                    "Ignoring stale recovery file for tab {} ({}): session reports no unsaved \
                     content. The recovery file is likely from a previous session that reused \
                     the same tab id; it will be pruned.",
                    session_tab.tab_id, session_tab.display_title
                );
                crate::diag::event(
                    "session_recovery_stale_ignored",
                    format!(
                        "tab_id={} title={} path={:?}",
                        session_tab.tab_id, session_tab.display_title, session_tab.path
                    ),
                );
            } else if let Some(resolved) = Self::try_apply_recovery(session_tab, recovered) {
                return Some(resolved);
            }
            // Identity rejected (or hash mismatch) — fall through to disk load
            // below. The stale recovery file is pruned at startup by
            // `prune_stale_recovery_files`.
        }

        // Next, try to load from disk with encoding detection
        if let Some(path) = &session_tab.path {
            if path.exists() {
                match std::fs::read(path) {
                    Ok(bytes) => {
                        // Detect encoding
                        let mut detector = EncodingDetector::new();
                        detector.feed(&bytes, true);
                        let detected = detector.guess(None, true);

                        // Check for BOM first
                        let (content, encoding, had_bom) = if let Some((bom_encoding, bom_len)) =
                            encoding_rs::Encoding::for_bom(&bytes)
                        {
                            // Use decode_without_bom_handling since we already handled the BOM
                            let (decoded, _had_errors) =
                                bom_encoding.decode_without_bom_handling(&bytes[bom_len..]);
                            (decoded.into_owned(), bom_encoding.name(), true)
                        } else {
                            let (decoded, _, _) = detected.decode(&bytes);
                            (decoded.into_owned(), detected.name(), false)
                        };

                        debug!(
                            "Loaded content from disk for tab {} (encoding: {}, had_bom: {})",
                            session_tab.tab_id, encoding, had_bom
                        );
                        return Some(ResolvedContent::FromDisk {
                            content,
                            original_bytes: bytes,
                            encoding,
                            had_bom,
                        });
                    }
                    Err(e) => {
                        warn!(
                            "Failed to read file for tab {}: {}: {}",
                            session_tab.tab_id,
                            path.display(),
                            e
                        );
                    }
                }
            }
        }

        if session_tab.path.is_none() && !session_tab.has_unsaved_content {
            return Some(ResolvedContent::Recovered(String::new()));
        }

        // For tabs without a path (unsaved documents), we need recovery content
        if session_tab.path.is_none() && session_tab.has_unsaved_content {
            debug!(
                "Unsaved document {} has no recovery content",
                session_tab.tab_id
            );
            return None;
        }

        None
    }

    /// Get file modification time as Unix timestamp.
    fn get_file_mtime(path: &std::path::Path) -> Option<u64> {
        std::fs::metadata(path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
    }
}
