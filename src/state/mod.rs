//! Application state management for MDOxide
//!
//! This module defines the central `AppState` struct that manages all
//! application data and UI state, including the current file, open tabs,
//! settings, and editor state.

// Allow dead code - this module has many state management methods for future use
// - redundant_closure: Sometimes closure is clearer for method reference
#![allow(dead_code)]

use crate::config::{load_config, save_config_silent, Settings, TabInfo, ViewMode};
use crate::editor::{compute_edit_ops, EditHistory, EditOperation, TextStats};
use crate::ui::TabPipelineState;
use crate::workspaces::{filter_events, AppMode, Workspace, WorkspaceEvent, WorkspaceWatcher};
use log::{debug, info, warn};
use rust_i18n::t;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

mod document;
mod editor_session;
mod persistence_ops;
mod session;
mod tab_ops;
mod ui_state;
mod workspace;
mod workspace_lifecycle;

pub(crate) use document::LARGE_FILE_MAX_UNDO_GROUPS;
pub use document::*;
pub use editor_session::*;
pub use ui_state::*;
pub use workspace::*;

/// File size threshold (bytes) above which a performance warning toast is shown on open.
/// Kept as a constant for now; can be moved to settings later.
const LARGE_FILE_THRESHOLD_BYTES: u64 = crate::config::LARGE_FILE_WARNING_BYTES;

// ─────────────────────────────────────────────────────────────────────────────
// Content Hashing Helper
// ─────────────────────────────────────────────────────────────────────────────

/// Fast non-cryptographic in-memory content hash (FNV-1a 64-bit).
fn hash_content(content: &str) -> u64 {
    crate::string_utils::fnv1a_64(content.as_bytes())
}

/// Hash raw file bytes for the on-disk save baseline (FNV-1a 64-bit).
fn hash_bytes(bytes: &[u8]) -> u64 {
    crate::string_utils::fnv1a_64(bytes)
}

/// Refuse to overwrite a file that changed on disk since it was opened/saved.
fn check_disk_baseline(path: &Path, baseline: Option<u64>) -> Result<(), crate::error::Error> {
    let Some(baseline) = baseline else {
        return Ok(());
    };
    match std::fs::read(path) {
        Ok(bytes) if hash_bytes(&bytes) != baseline => {
            Err(crate::error::Error::ExternalChangeConflict {
                path: path.to_path_buf(),
            })
        }
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(crate::error::Error::Io(e)),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// File Type Detection
// ─────────────────────────────────────────────────────────────────────────────

/// File types supported by the editor for adaptive UI.
///
/// The editor uses this enum to determine which toolbar buttons and
/// menu items to display based on the active tab's file type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FileType {
    /// Markdown files (.md, .markdown)
    #[default]
    Markdown,
    /// JSON files (.json)
    Json,
    /// YAML files (.yaml, .yml)
    Yaml,
    /// TOML files (.toml)
    Toml,
    /// CSV files (.csv)
    Csv,
    /// TSV files (.tsv)
    Tsv,
    /// Image files (.png, .jpg, .jpeg, .gif, .webp, .bmp)
    Image,
    /// PDF files (.pdf)
    Pdf,
    /// Unknown or unsupported file type
    Unknown,
}

impl FileType {
    /// Detect file type from a file path based on extension.
    pub fn from_path(path: &Path) -> Self {
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(Self::from_extension)
            .unwrap_or(Self::Unknown)
    }

    /// Detect file type from file extension string.
    pub fn from_extension(ext: &str) -> Self {
        match ext.to_lowercase().as_str() {
            "md" | "markdown" => Self::Markdown,
            "json" => Self::Json,
            "yaml" | "yml" => Self::Yaml,
            "toml" => Self::Toml,
            "csv" => Self::Csv,
            "tsv" => Self::Tsv,
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => Self::Image,
            "pdf" => Self::Pdf,
            _ => Self::Unknown,
        }
    }

    /// Check if this is a markdown file type.
    pub fn is_markdown(&self) -> bool {
        matches!(self, Self::Markdown)
    }

    /// Check if this is a structured data file (JSON, YAML, or TOML).
    pub fn is_structured(&self) -> bool {
        matches!(self, Self::Json | Self::Yaml | Self::Toml)
    }

    /// Check if this is a tabular data file (CSV or TSV).
    pub fn is_tabular(&self) -> bool {
        matches!(self, Self::Csv | Self::Tsv)
    }

    /// Check if this is an image file type.
    pub fn is_image(&self) -> bool {
        matches!(self, Self::Image)
    }

    /// Check if this is a PDF file type.
    pub fn is_pdf(&self) -> bool {
        matches!(self, Self::Pdf)
    }

    /// Check if this file type supports split view (raw + rendered side-by-side).
    pub fn supports_split(&self) -> bool {
        self.is_markdown() || self.is_tabular()
    }

    /// Get a display name for this file type.
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Markdown => "Markdown",
            Self::Json => "JSON",
            Self::Yaml => "YAML",
            Self::Toml => "TOML",
            Self::Csv => "CSV",
            Self::Tsv => "TSV",
            Self::Image => "Image",
            Self::Pdf => "PDF",
            Self::Unknown => "Unknown",
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Binary File Detection
// ─────────────────────────────────────────────────────────────────────────────

/// Detect if file content appears to be binary (non-text) data.
///
/// This function uses heuristics to detect binary content:
/// 1. A BOM identifies text (UTF-8/UTF-16) before null-byte checks
/// 2. Presence of null bytes (strong indicator of binary data)
/// 3. High ratio of non-printable/control characters
///
/// Returns `true` if the content appears to be binary data.
pub fn is_binary_content(bytes: &[u8]) -> bool {
    // Empty files are not binary
    if bytes.is_empty() {
        return false;
    }

    // A BOM identifies the file as text before the null-byte heuristic runs.
    // UTF-16 text is full of 0x00 bytes in its ASCII range, so checking for
    // nulls first would misclassify every UTF-16 file as binary.
    if let Some((encoding, bom_len)) = encoding_rs::Encoding::for_bom(bytes) {
        let sample_end = bytes.len().min(bom_len.saturating_add(8192));
        let (decoded, _, _) = encoding.decode(&bytes[bom_len..sample_end]);
        let total = decoded.chars().count();
        if total == 0 {
            return false;
        }
        let non_printable = decoded
            .chars()
            .filter(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
            .count();
        return non_printable * 10 > total;
    }

    // Check for null bytes - strong indicator of binary data
    if bytes.contains(&0) {
        return true;
    }

    // Sample at most 8KB for large files
    let sample_size = bytes.len().min(8192);
    let sample = &bytes[..sample_size];

    // Count non-printable characters (excluding common whitespace)
    let non_printable_count = sample
        .iter()
        .filter(|&&b| {
            // Control characters other than common whitespace
            b < 0x20 && b != 0x09 && b != 0x0A && b != 0x0D
        })
        .count();

    // If more than 10% of sampled bytes are non-printable control chars, treat as binary
    let threshold = sample_size / 10;
    non_printable_count > threshold
}

/// Get a human-readable description of why content was detected as binary.
fn binary_detection_reason(bytes: &[u8]) -> &'static str {
    if bytes.contains(&0) {
        "contains null bytes"
    } else {
        "has too many non-printable characters"
    }
}

/// Convert character index to (line, column) position.
/// Both line and column are 0-indexed.
fn char_index_to_line_col(text: &str, char_index: usize) -> (usize, usize) {
    let mut line = 0;
    let mut col = 0;

    for (i, ch) in text.chars().enumerate() {
        if i >= char_index {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 0;
        } else {
            col += 1;
        }
    }

    (line, col)
}

/// Convert (line, column) position to character index.
/// Both line and column are 0-indexed.
/// Returns the closest valid index if position is out of bounds.
fn line_col_to_char_index(text: &str, line: usize, col: usize) -> usize {
    let mut current_line = 0;
    let mut current_col = 0;

    for (i, ch) in text.chars().enumerate() {
        if current_line == line && current_col == col {
            return i;
        }
        if ch == '\n' {
            if current_line == line {
                // Reached end of target line before reaching column
                return i;
            }
            current_line += 1;
            current_col = 0;
        } else if current_line == line {
            current_col += 1;
        }
    }

    // Return end of text if position is beyond
    text.chars().count()
}

/// True when a persisted session title matches a special tab (Settings, About, Welcome).
///
/// Legacy sessions incorrectly stored special tabs as pathless documents; skip those titles
/// when restoring custom untitled labels so they are not applied to document tabs.
fn is_reserved_special_tab_display_title(display_title: &str) -> bool {
    let s = display_title.trim().trim_end_matches('*').trim();
    [
        SpecialTabKind::Settings,
        SpecialTabKind::About,
        SpecialTabKind::Welcome,
    ]
    .into_iter()
    .any(|kind| {
        let with_icon = format!("{} {}", kind.icon(), kind.title());
        s == with_icon || s == kind.title()
    })
}

/// Parse persisted session title into an optional custom untitled tab label.
fn persisted_untitled_label_from_session(display_title: &str) -> Option<String> {
    let s = display_title.trim().trim_end_matches('*').trim();
    if s.is_empty()
        || s.eq_ignore_ascii_case("untitled")
        || is_reserved_special_tab_display_title(s)
    {
        None
    } else {
        Some(s.to_string())
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Application State
// ─────────────────────────────────────────────────────────────────────────────

// ─────────────────────────────────────────────────────────────────────────────
// Session Content Resolution
// ─────────────────────────────────────────────────────────────────────────────

/// Snapshot of a recovered-vs-disk mismatch surfaced via the conflict banner.
///
/// Stored in [`AppState::recovery_conflicts`] keyed by `tab_id` while a tab
/// has both a recovered buffer (already applied) and a meaningfully different
/// on-disk version. The user picks one of two actions in the banner:
///
/// * **Keep Recovered** — drop the conflict entry; the buffer is unchanged
///   so the tab simply stays modified relative to disk and the user can
///   save manually.
/// * **Reload from Disk** — replace the tab's buffer with `on_disk_content`
///   and mark the tab saved (no longer modified).
///
/// See task 106.5 (hardened session recovery banner).
#[derive(Debug, Clone)]
pub struct RecoveryConflict {
    /// The buffer that was applied to the tab during session restore.
    pub recovered_content: String,
    /// The current on-disk content captured at restore time. Used to
    /// replace the buffer if the user picks `Reload from Disk`; also kept
    /// so a future enhancement can render a diff.
    pub on_disk_content: String,
}

/// Result of resolving tab content from various sources.
/// Contains the content and optional encoding information for files loaded from disk.
#[derive(Debug)]
enum ResolvedContent {
    /// Content recovered from crash recovery (already UTF-8).
    ///
    /// Either the recovery file matched the tab's identity exactly (path +
    /// hash), or it is a legacy pre-task-106 file with no identity to verify.
    Recovered(String),
    /// Content recovered from crash recovery whose buffer differs from the
    /// current on-disk content even though the recovery file's identity
    /// (path + `original_content_hash`) matched at restore time.
    ///
    /// The caller applies `content` to the tab and uses `on_disk_content` to
    /// surface a non-blocking conflict banner so the user can pick
    /// `Keep Recovered` (do nothing) or `Reload from Disk` (replace with the
    /// disk version) instead of silently keeping one side. See task 106.5.
    RecoveredWithDiskDivergence {
        content: String,
        on_disk_content: String,
    },
    /// Content loaded from disk with encoding detection
    FromDisk {
        content: String,
        original_bytes: Vec<u8>,
        encoding: &'static str,
        had_bom: bool,
    },
}

#[derive(Debug)]
pub struct AppState {
    /// All open tabs
    tabs: Vec<Tab>,
    /// Index of the currently active tab
    active_tab_index: usize,
    /// Next tab ID (for unique identification)
    next_tab_id: usize,
    /// User settings (loaded from config)
    pub settings: Settings,
    /// UI-related state
    pub ui: UiState,
    /// Whether settings have been modified and need saving
    settings_dirty: bool,
    /// When settings were last marked dirty (for 500 ms debounced persistence).
    settings_dirty_since: Option<std::time::Instant>,
    /// Current application mode (single file or workspace)
    pub app_mode: AppMode,
    /// Active workspace (only populated when app_mode is Workspace)
    pub workspace: Option<Workspace>,
    /// File system watcher for workspace mode
    workspace_watcher: Option<WorkspaceWatcher>,
    /// Pending file events from the watcher that need to be processed
    pub pending_file_events: Vec<WorkspaceEvent>,
    /// Backlink index for tracking which files link to which
    pub backlink_index: BacklinkIndex,
    /// Optional toast message to display on the first frame (for startup errors).
    pub pending_toast: Option<String>,
    /// Active recovery-vs-disk conflicts keyed by `tab_id`.
    ///
    /// Populated during [`Self::restore_from_session_result`] when an
    /// identity-validated recovery file is applied but its buffer differs
    /// from the current disk content. The active tab's banner reads from
    /// here and clears the entry when the user picks `Keep Recovered` or
    /// `Reload from Disk` (task 106.5).
    pub recovery_conflicts: HashMap<usize, RecoveryConflict>,
}

impl AppState {
    /// Create a new AppState with settings loaded from config.
    ///
    /// This initializes the application state by:
    /// 1. Loading settings from the config file (with graceful fallback to defaults)
    /// 2. Restoring previously open tabs from session data (if available)
    /// 3. Creating an initial empty tab if no tabs were restored
    /// 4. Setting up default UI state
    pub fn new() -> Self {
        let settings = load_config();
        info!("AppState initialized with settings");
        debug!(
            "Theme: {:?}, View mode: {:?}",
            settings.theme, settings.view_mode
        );

        let mut state = Self {
            tabs: Vec::new(),
            active_tab_index: 0,
            next_tab_id: 0,
            settings,
            ui: UiState::default(),
            settings_dirty: false,
            settings_dirty_since: None,
            app_mode: AppMode::default(),
            workspace: None,
            workspace_watcher: None,
            pending_file_events: Vec::new(),
            backlink_index: BacklinkIndex::new(),
            pending_toast: None,
            recovery_conflicts: HashMap::new(),
        };

        // Tabs are restored explicitly by the app-level session coordinator
        // (session.json), so no implicit settings-based restore happens here.
        state.new_tab();

        state
    }

    /// Restore tabs from the previous session.
    ///
    /// This attempts to restore tabs from `settings.last_open_tabs`.
    /// Files that no longer exist are skipped with a warning.
    /// Unsaved tabs (no path) are not restored.
    ///
    /// If `settings.restore_session` is false, this method returns early
    /// without restoring any tabs (caller will create an empty tab).
    /// Create AppState with custom settings (useful for testing).
    ///
    /// This also restores tabs from `settings.last_open_tabs` if available.
    pub fn with_settings(settings: Settings) -> Self {
        let mut state = Self {
            tabs: Vec::new(),
            active_tab_index: 0,
            next_tab_id: 0,
            settings,
            ui: UiState::default(),
            settings_dirty: false,
            settings_dirty_since: None,
            app_mode: AppMode::default(),
            workspace: None,
            workspace_watcher: None,
            pending_file_events: Vec::new(),
            backlink_index: BacklinkIndex::new(),
            pending_toast: None,
            recovery_conflicts: HashMap::new(),
        };

        // Tabs are restored explicitly by the session coordinator.
        state.new_tab();

        state
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Tab Management
    // ─────────────────────────────────────────────────────────────────────────

    /// Warm per-frame caches (is_modified) for all tabs.
    /// Call once per frame before reading tab titles or is_modified via &self.
    pub fn warm_tab_caches(&mut self) {
        for tab in &mut self.tabs {
            tab.is_modified_cached();
        }
    }

    /// Get the number of open tabs.
    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// Get all tabs (read-only).
    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    /// Get the active tab index.
    pub fn active_tab_index(&self) -> usize {
        self.active_tab_index
    }

    /// Get a reference to the active tab.
    ///
    /// Returns `None` if there are no tabs.
    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active_tab_index)
    }

    /// Get a mutable reference to the active tab.
    ///
    /// Returns `None` if there are no tabs.
    pub fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active_tab_index)
    }

    /// Get a tab by index.
    pub fn tab(&self, index: usize) -> Option<&Tab> {
        self.tabs.get(index)
    }

    /// Get a mutable tab by index.
    pub fn tab_mut(&mut self, index: usize) -> Option<&mut Tab> {
        self.tabs.get_mut(index)
    }

    /// Find a tab by its unique ID.
    pub fn tab_by_id(&self, tab_id: usize) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == tab_id)
    }

    /// Find a tab by its unique ID and return a mutable reference.
    pub fn tab_by_id_mut(&mut self, tab_id: usize) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == tab_id)
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Settings Management
    // ─────────────────────────────────────────────────────────────────────────

    /// Update settings and mark as dirty.
    pub fn update_settings<F>(&mut self, f: F)
    where
        F: FnOnce(&mut Settings),
    {
        f(&mut self.settings);
        self.settings_dirty = true;
    }

    /// Mark settings as dirty (needing to be saved).
    pub fn mark_settings_dirty(&mut self) {
        self.settings_dirty = true;
        self.settings_dirty_since = Some(std::time::Instant::now());
    }

    /// Persist settings once the 500 ms debounce window has elapsed.
    pub fn tick_settings_autosave(&mut self) {
        if !self.settings_dirty {
            return;
        }
        let due = self
            .settings_dirty_since
            .map(|since| since.elapsed() >= std::time::Duration::from_millis(500))
            .unwrap_or(true);
        if due {
            self.save_settings_if_dirty();
        }
    }

    /// Save settings to config file if modified.
    ///
    /// Returns `true` if settings were saved.
    pub fn save_settings_if_dirty(&mut self) -> bool {
        if self.settings_dirty {
            // Merge open tabs into last_open_tabs (keep closed files' saved view modes)
            for info in self
                .tabs
                .iter()
                .filter(|t| !t.is_special())
                .map(|t| t.to_tab_info())
            {
                self.settings.upsert_tab_info(info);
            }
            self.settings.active_tab_index = self.active_tab_index;

            if save_config_silent(&self.settings) {
                self.settings_dirty = false;
                self.settings_dirty_since = None;
                info!("Settings saved");
                return true;
            }
            warn!("Failed to save settings");
        }
        false
    }

    /// Force save settings to config file.
    pub fn save_settings(&mut self) -> bool {
        self.settings_dirty = true;
        self.save_settings_if_dirty()
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Event Handling
    // ─────────────────────────────────────────────────────────────────────────

    /// Handle a confirmed pending action.
    pub fn handle_confirmed_action(&mut self) {
        if let Some(action) = self.ui.pending_action.take() {
            match action {
                PendingAction::CloseTab(tab_id) => {
                    self.force_close_tab_by_id(tab_id);
                }
                PendingAction::CloseAllTabs => {
                    self.tabs.clear();
                    self.new_tab();
                }
                PendingAction::Exit => {
                    // Caller should handle exit
                    debug!("Exit confirmed");
                }
                PendingAction::OpenFile(path) => {
                    if let Err(e) = self.open_file(path, None) {
                        self.show_error(format!("Failed to open file:\n{}", e));
                    }
                }
                PendingAction::NewDocument => {
                    self.new_tab();
                }
                PendingAction::ChangeEncoding { tab_id, encoding } => {
                    if let Err(error) = self.apply_encoding_change(tab_id, encoding) {
                        warn!("Failed to change encoding: {}", error);
                    }
                }
            }
        }
        self.ui.show_confirm_dialog = false;
        self.ui.confirm_dialog_message.clear();
    }

    /// Ask for confirmation before switching encoding on a dirty tab.
    pub fn request_encoding_change(&mut self, tab_id: usize, encoding: &'static str) {
        let current = self
            .tab_by_id(tab_id)
            .map(|tab| tab.encoding_display_name())
            .unwrap_or_else(|| "UTF-8".to_string());
        self.ui.confirm_dialog_message = t!(
            "dialog.encoding_change.message",
            current = current,
            encoding = encoding.to_uppercase()
        )
        .to_string();
        self.ui.pending_action = Some(PendingAction::ChangeEncoding { tab_id, encoding });
        self.ui.show_confirm_dialog = true;
    }

    /// Apply an encoding change by tab id. Fails if the tab was closed.
    pub fn apply_encoding_change(
        &mut self,
        tab_id: usize,
        encoding: &'static str,
    ) -> Result<(), String> {
        let index = self
            .tabs
            .iter()
            .position(|tab| tab.id == tab_id)
            .ok_or_else(|| "Tab is no longer open".to_string())?;
        self.set_active_tab(index);
        self.tabs[index].set_encoding(encoding)
    }

    /// Cancel the pending action.
    pub fn cancel_pending_action(&mut self) {
        self.ui.pending_action = None;
        self.ui.show_confirm_dialog = false;
        self.ui.confirm_dialog_message.clear();
    }

    /// Request application exit.
    ///
    /// Returns `true` if exit can proceed immediately, `false` if confirmation is needed.
    pub fn request_exit(&mut self) -> bool {
        if self.has_unsaved_changes() {
            self.ui.show_confirm_dialog = true;
            self.ui.confirm_dialog_message = "You have unsaved changes. Exit anyway?".to_string();
            self.ui.pending_action = Some(PendingAction::Exit);
            false
        } else {
            true
        }
    }

    /// Prepare state for application shutdown.
    ///
    /// This saves settings, workspace state, and performs any necessary cleanup.
    pub fn shutdown(&mut self) {
        // Save workspace state if in workspace mode
        if let Some(workspace) = &self.workspace {
            if let Err(e) = workspace.save_state() {
                warn!("Failed to save workspace state during shutdown: {}", e);
            }
        }

        self.save_settings();
        info!("AppState shutdown complete");
    }

    // ─────────────────────────────────────────────────────────────────────────
    // UI State Helpers
    // ─────────────────────────────────────────────────────────────────────────

    /// Set the status message.
    pub fn set_status(&mut self, message: impl Into<String>) {
        self.ui.status_message = Some(message.into());
    }

    /// Clear the status message.
    pub fn clear_status(&mut self) {
        self.ui.status_message = None;
    }

    /// Toggle the find/replace panel.
    pub fn toggle_find_replace(&mut self) {
        self.ui.show_find_replace = !self.ui.show_find_replace;
    }

    /// Toggle the about/help panel.
    ///
    /// If already viewing the About tab, closes it and returns to the previous tab.
    /// Otherwise, opens the About tab.
    pub fn toggle_about(&mut self) {
        // Check if we're already viewing the About tab
        if let Some(tab) = self.tabs.get(self.active_tab_index) {
            if matches!(&tab.kind, TabKind::Special(SpecialTabKind::About)) {
                // Close it
                self.force_close_tab(self.active_tab_index);
                return;
            }
        }
        self.open_special_tab(SpecialTabKind::About);
    }

    /// Open the settings panel as a tab.
    ///
    /// If already viewing the Settings tab, closes it.
    /// Otherwise, opens the Settings tab.
    pub fn open_settings_tab(&mut self) {
        // Check if we're already viewing the Settings tab
        if let Some(tab) = self.tabs.get(self.active_tab_index) {
            if matches!(&tab.kind, TabKind::Special(SpecialTabKind::Settings)) {
                self.force_close_tab(self.active_tab_index);
                return;
            }
        }
        self.open_special_tab(SpecialTabKind::Settings);
    }

    /// Toggle Zen Mode (distraction-free writing).
    pub fn toggle_zen_mode(&mut self) {
        self.ui.zen_mode = !self.ui.zen_mode;
    }

    /// Check if Zen Mode is enabled.
    pub fn is_zen_mode(&self) -> bool {
        self.ui.zen_mode
    }

    /// Show an error in a modal dialog.
    pub fn show_error(&mut self, message: impl Into<String>) {
        self.ui.error_message = message.into();
        self.ui.show_error_modal = true;
    }

    /// Dismiss the error modal.
    pub fn dismiss_error(&mut self) {
        self.ui.show_error_modal = false;
        self.ui.error_message.clear();
    }

    /// Show the portal error dialog with installation instructions.
    pub fn show_portal_error(&mut self, message: impl Into<String>, command: impl Into<String>) {
        self.ui.portal_error_message = message.into();
        self.ui.portal_error_command = command.into();
        self.ui.show_portal_error_dialog = true;
    }

    /// Dismiss the portal error dialog.
    pub fn dismiss_portal_error(&mut self) {
        self.ui.show_portal_error_dialog = false;
        self.ui.portal_error_message.clear();
        self.ui.portal_error_command.clear();
    }

    /// Show a temporary toast message (disappears after duration).
    ///
    /// `current_time` should be the current app time in seconds.
    /// `duration` is how long to show the message in seconds.
    pub fn show_toast(&mut self, message: impl Into<String>, current_time: f64, duration: f64) {
        self.ui.toast_message = Some(message.into());
        self.ui.toast_expires_at = Some(current_time + duration);
    }

    /// Update toast state - clears expired toasts.
    ///
    /// Call this each frame with the current time.
    pub fn update_toast(&mut self, current_time: f64) {
        if let Some(expires_at) = self.ui.toast_expires_at {
            if current_time >= expires_at {
                self.ui.toast_message = None;
                self.ui.toast_expires_at = None;
            }
        }
    }

    /// Clear any active toast message.
    pub fn clear_toast(&mut self) {
        self.ui.toast_message = None;
        self.ui.toast_expires_at = None;
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::workspace::{extract_links_from_content, normalize_filename};
    use super::*;
    use crate::config::Theme;
    use crate::editor::FindState;

    // ─────────────────────────────────────────────────────────────────────────
    // Tab Tests
    // ─────────────────────────────────────────────────────────────────────────

    // ─────────────────────────────────────────────────────────────────────────
    // FileType Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_file_type_from_extension() {
        assert_eq!(FileType::from_extension("md"), FileType::Markdown);
        assert_eq!(FileType::from_extension("markdown"), FileType::Markdown);
        assert_eq!(FileType::from_extension("MD"), FileType::Markdown);
        assert_eq!(FileType::from_extension("json"), FileType::Json);
        assert_eq!(FileType::from_extension("JSON"), FileType::Json);
        assert_eq!(FileType::from_extension("yaml"), FileType::Yaml);
        assert_eq!(FileType::from_extension("yml"), FileType::Yaml);
        assert_eq!(FileType::from_extension("toml"), FileType::Toml);
        assert_eq!(FileType::from_extension("csv"), FileType::Csv);
        assert_eq!(FileType::from_extension("CSV"), FileType::Csv);
        assert_eq!(FileType::from_extension("tsv"), FileType::Tsv);
        assert_eq!(FileType::from_extension("TSV"), FileType::Tsv);
        assert_eq!(FileType::from_extension("txt"), FileType::Unknown);
        assert_eq!(FileType::from_extension("rs"), FileType::Unknown);
    }

    #[test]
    fn test_file_type_from_path() {
        assert_eq!(
            FileType::from_path(Path::new("readme.md")),
            FileType::Markdown
        );
        assert_eq!(
            FileType::from_path(Path::new("config.json")),
            FileType::Json
        );
        assert_eq!(
            FileType::from_path(Path::new("docker-compose.yaml")),
            FileType::Yaml
        );
        assert_eq!(FileType::from_path(Path::new("Cargo.toml")), FileType::Toml);
        assert_eq!(FileType::from_path(Path::new("data.csv")), FileType::Csv);
        assert_eq!(FileType::from_path(Path::new("data.tsv")), FileType::Tsv);
        assert_eq!(FileType::from_path(Path::new("main.rs")), FileType::Unknown);
        assert_eq!(
            FileType::from_path(Path::new("no_extension")),
            FileType::Unknown
        );
    }

    #[test]
    fn test_file_type_helpers() {
        assert!(FileType::Markdown.is_markdown());
        assert!(!FileType::Json.is_markdown());

        assert!(FileType::Json.is_structured());
        assert!(FileType::Yaml.is_structured());
        assert!(FileType::Toml.is_structured());
        assert!(!FileType::Markdown.is_structured());
        assert!(!FileType::Csv.is_structured());
        assert!(!FileType::Tsv.is_structured());
        assert!(!FileType::Unknown.is_structured());

        assert!(FileType::Csv.is_tabular());
        assert!(FileType::Tsv.is_tabular());
        assert!(!FileType::Json.is_tabular());
        assert!(!FileType::Markdown.is_tabular());
        assert!(!FileType::Unknown.is_tabular());

        assert_eq!(FileType::Markdown.display_name(), "Markdown");
        assert_eq!(FileType::Json.display_name(), "JSON");
        assert_eq!(FileType::Yaml.display_name(), "YAML");
        assert_eq!(FileType::Toml.display_name(), "TOML");
        assert_eq!(FileType::Csv.display_name(), "CSV");
        assert_eq!(FileType::Tsv.display_name(), "TSV");
        assert_eq!(FileType::Unknown.display_name(), "Unknown");
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Binary File Detection Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_binary_detection_empty() {
        // Empty files are not binary
        assert!(!is_binary_content(b""));
    }

    #[test]
    fn test_binary_detection_null_bytes() {
        // Files with null bytes are binary
        assert!(is_binary_content(b"Hello\x00World"));
        assert!(is_binary_content(b"\x00"));
        assert!(is_binary_content(b"\x00\x00\x00"));
    }

    #[test]
    fn test_binary_detection_text() {
        // Plain text is not binary
        assert!(!is_binary_content(b"Hello, World!"));
        assert!(!is_binary_content(b"Line 1\nLine 2\nLine 3"));
        // Unicode text in regular string (not byte string)
        assert!(!is_binary_content("Special chars: äöü émoji 🎉".as_bytes()));
    }

    #[test]
    fn test_binary_detection_markdown() {
        // Markdown content is not binary
        let md = b"# Heading\n\nThis is **bold** and _italic_.\n\n- Item 1\n- Item 2";
        assert!(!is_binary_content(md));
    }

    #[test]
    fn test_binary_detection_json() {
        // JSON content is not binary
        let json = b"{\"name\": \"test\", \"value\": 123, \"nested\": {\"key\": \"value\"}}";
        assert!(!is_binary_content(json));
    }

    #[test]
    fn test_binary_detection_control_chars() {
        // Some control characters are allowed (tab, newline, carriage return)
        assert!(!is_binary_content(b"Tab:\t Newline:\n CR:\r"));

        // But many control characters indicate binary
        let binary_with_control = [
            0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x0B, 0x0C, 0x0E, 0x0F,
        ];
        assert!(is_binary_content(&binary_with_control));
    }

    #[test]
    fn test_binary_detection_utf16_bom_is_text() {
        let text = "UTF-16 text\n第二行 with émoji 🎉";
        let mut bytes = vec![0xFF, 0xFE];
        for unit in text.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        assert!(!is_binary_content(&bytes));

        // BE BOM too
        let mut be = vec![0xFE, 0xFF];
        for unit in text.encode_utf16() {
            be.extend_from_slice(&unit.to_be_bytes());
        }
        assert!(!is_binary_content(&be));
    }

    #[test]
    fn test_binary_detection_utf8_bom_is_text() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("# 标题\n\n正文".as_bytes());
        assert!(!is_binary_content(&bytes));
    }

    #[test]
    fn test_binary_detection_bom_does_not_hide_binary_payload() {
        // Valid UTF-8 BOM followed by binary control bytes is still binary.
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend(std::iter::repeat_n(0x01, 100));
        assert!(is_binary_content(&bytes));
    }

    #[test]
    fn test_binary_detection_simulated_image() {
        // Simulate PNG header - contains bytes that are control chars
        // PNG signature: 89 50 4E 47 0D 0A 1A 0A
        // 0x89, 0x1A are considered control characters (non-printable)
        let png_like = [
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D,
        ];
        assert!(is_binary_content(&png_like));

        // Simulate a binary file with high non-printable ratio
        // JPEG-like with lots of 0xFF bytes and other control chars
        let binary_data: Vec<u8> = (0..100)
            .map(|i| if i % 3 == 0 { 0xFF } else { i as u8 })
            .collect();
        assert!(is_binary_content(&binary_data));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Tab Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_tab_new() {
        let tab = Tab::new(1);
        assert_eq!(tab.id, 1);
        assert!(tab.path.is_none());
        assert!(tab.content.is_empty());
        assert!(!tab.is_modified());
        assert_eq!(tab.view_mode, ViewMode::Raw); // New tabs default to raw mode
        assert_eq!(tab.file_type(), FileType::Markdown); // New tabs default to markdown
    }

    #[test]
    fn test_tab_with_file() {
        let path = PathBuf::from("/test/file.md");
        let content = "# Hello".to_string();
        let tab = Tab::with_file(1, path.clone(), content.clone());

        assert_eq!(tab.id, 1);
        assert_eq!(tab.path, Some(path));
        assert_eq!(tab.content, content);
        assert!(!tab.is_modified());
        assert_eq!(tab.file_type(), FileType::Markdown);
    }

    #[test]
    fn test_tab_file_type_detection() {
        // Markdown file
        let md_tab = Tab::with_file(1, PathBuf::from("readme.md"), String::new());
        assert_eq!(md_tab.file_type(), FileType::Markdown);

        // JSON file
        let json_tab = Tab::with_file(2, PathBuf::from("config.json"), String::new());
        assert_eq!(json_tab.file_type(), FileType::Json);

        // YAML file
        let yaml_tab = Tab::with_file(3, PathBuf::from("docker-compose.yml"), String::new());
        assert_eq!(yaml_tab.file_type(), FileType::Yaml);

        // TOML file
        let toml_tab = Tab::with_file(4, PathBuf::from("Cargo.toml"), String::new());
        assert_eq!(toml_tab.file_type(), FileType::Toml);

        // Unknown file
        let rs_tab = Tab::with_file(5, PathBuf::from("main.rs"), String::new());
        assert_eq!(rs_tab.file_type(), FileType::Unknown);
    }

    #[test]
    fn test_tab_set_path_updates_file_type() {
        let mut tab = Tab::new(1);
        assert_eq!(tab.file_type(), FileType::Markdown);

        tab.set_path(PathBuf::from("config.json"));
        assert_eq!(tab.file_type(), FileType::Json);
        assert_eq!(tab.path, Some(PathBuf::from("config.json")));

        tab.set_path(PathBuf::from("data.yaml"));
        assert_eq!(tab.file_type(), FileType::Yaml);
    }

    #[test]
    fn test_tab_modification_tracking() {
        let mut tab = Tab::new(0);
        assert!(!tab.is_modified());

        tab.set_content("new content".to_string());
        assert!(tab.is_modified());

        tab.mark_saved();
        assert!(!tab.is_modified());
    }

    #[test]
    fn test_tab_disk_content_hash_untitled_returns_none() {
        let tab = Tab::new(0);
        assert!(
            tab.disk_content_hash().is_none(),
            "untitled empty tab has no disk hash"
        );
    }

    #[test]
    fn test_tab_disk_content_hash_path_backed_small_file() {
        // Small files store the disk text in `original_content`, so the hash
        // is computed on demand. It must equal the hash of that content using
        // the same DefaultHasher algorithm as session::hash_content.
        let path = PathBuf::from("/tmp/example.md");
        let body = "# Hello\n\nbody".to_string();
        let tab = Tab::with_file(1, path, body.clone());

        let got = tab.disk_content_hash().expect("path-backed tab has hash");
        assert_eq!(got, crate::config::hash_content(&body));
    }

    #[test]
    fn test_tab_disk_content_hash_does_not_track_in_memory_edits() {
        // The hash must reflect *disk* content, not the in-memory buffer,
        // so a recovery file written from a modified tab still references the
        // unmodified disk identity used to detect external changes.
        let path = PathBuf::from("/tmp/example.md");
        let original = "v1".to_string();
        let mut tab = Tab::with_file(1, path, original.clone());
        let pristine_hash = tab.disk_content_hash().unwrap();

        tab.set_content("v2 unsaved".to_string());
        assert!(tab.is_modified());
        assert_eq!(
            tab.disk_content_hash(),
            Some(pristine_hash),
            "edits in the buffer must not change the disk hash"
        );
    }

    #[test]
    fn test_tab_disk_content_hash_reflects_save() {
        // After mark_saved, the disk hash should follow the new content
        // (the file on disk is now what's in the buffer).
        let path = PathBuf::from("/tmp/example.md");
        let mut tab = Tab::with_file(1, path, "v1".to_string());

        tab.set_content("v2".to_string());
        tab.mark_saved();

        let expected = crate::config::hash_content("v2");
        assert_eq!(tab.disk_content_hash(), Some(expected));
    }

    // ─────────────────────────────────────────────────────────────────────
    // 106.4 — resolve_tab_content / try_apply_recovery identity gating
    // ─────────────────────────────────────────────────────────────────────

    /// Build a `SessionTabState` that resembles a path-backed tab the user
    /// closed with unsaved edits. Used by the recovery-identity tests below.
    fn session_tab(
        tab_id: usize,
        path: Option<PathBuf>,
        has_unsaved: bool,
    ) -> crate::config::SessionTabState {
        crate::config::SessionTabState {
            tab_id,
            path,
            display_title: format!("test-tab-{tab_id}"),
            has_unsaved_content: has_unsaved,
            ..Default::default()
        }
    }

    #[test]
    fn test_recovery_identity_path_match_no_hash_returns_recovered() {
        use crate::config::RecoveryContent;
        // Path matches and there's no `original_content_hash` to verify
        // (e.g. tab whose disk file went away between sessions). Identity
        // is trusted on path equality alone — buffer is applied as Recovered
        // (no disk to diff against, no banner).
        let path = PathBuf::from("/non/existent/identity-1.md");
        let st = session_tab(7, Some(path.clone()), true);
        let rc = RecoveryContent::new_with_identity(7, "buf".into(), Some(path), None);

        let resolved = AppState::try_apply_recovery(&st, &rc).expect("identity ok");
        assert!(
            matches!(resolved, ResolvedContent::Recovered(ref c) if c == "buf"),
            "path-only match must apply as Recovered, got: {resolved:?}"
        );
    }

    #[test]
    fn test_recovery_identity_path_mismatch_rejected() {
        use crate::config::RecoveryContent;
        // Original "tab id bleed": tab 10 in the previous session was a
        // markdown file; in this session tab 10 is a different file. The
        // recovery file's path must not be silently applied to it.
        let st = session_tab(10, Some(PathBuf::from("/notes/task_50.md")), true);
        let rc = RecoveryContent::new_with_identity(
            10,
            "asdasd".into(),
            None, // recovery was for an untitled tab
            None,
        );

        assert!(
            AppState::try_apply_recovery(&st, &rc).is_none(),
            "untitled recovery must NOT apply to path-backed tab with same id"
        );
    }

    #[test]
    fn test_recovery_identity_path_mismatch_different_files_rejected() {
        use crate::config::RecoveryContent;
        // Path-backed in both sessions but for two different files.
        let st = session_tab(3, Some(PathBuf::from("/work/b.md")), true);
        let rc = RecoveryContent::new_with_identity(
            3,
            "x".into(),
            Some(PathBuf::from("/work/a.md")),
            Some(0xabc),
        );

        assert!(
            AppState::try_apply_recovery(&st, &rc).is_none(),
            "differing recovered.path must reject"
        );
    }

    #[test]
    fn test_recovery_identity_legacy_file_path_backed_session_rejected() {
        use crate::config::RecoveryContent;
        // Pre-task-106 recovery file (no path, no hash) on a path-backed
        // session tab.
        //
        // These two shapes are indistinguishable from the cross-tab bleed
        // repro below (`new_with_identity(id, text, None, None)`), so applying
        // them is exactly how an unrelated buffer overwrote
        // `task_50_table_inline_formatting.md`. Safety wins over back-compat:
        // identity-less buffers only restore to untitled tabs, and the
        // recovery file is left on disk for manual inspection.
        let st = session_tab(4, Some(PathBuf::from("/legacy/notes.md")), true);
        let rc = RecoveryContent::new(4, "legacy buffer".into());
        assert!(rc.path.is_none() && rc.original_content_hash.is_none());

        assert!(
            AppState::try_apply_recovery(&st, &rc).is_none(),
            "identity-less recovery must not apply to a path-backed tab"
        );
    }

    #[test]
    fn test_recovery_identity_legacy_file_untitled_session_applied() {
        use crate::config::RecoveryContent;
        // Both sides have None paths. Same legacy fallback applies.
        let st = session_tab(8, None, true);
        let rc = RecoveryContent::new(8, "buf".into());
        let resolved = AppState::try_apply_recovery(&st, &rc).expect("legacy back-compat");
        assert!(matches!(resolved, ResolvedContent::Recovered(ref c) if c == "buf"));
    }

    #[test]
    fn test_recovery_identity_untitled_match_applied() {
        use crate::config::RecoveryContent;
        // Untitled tabs with explicit path=None on both sides match.
        let st = session_tab(11, None, true);
        let rc = RecoveryContent::new_with_identity(11, "buf".into(), None, None);
        let resolved = AppState::try_apply_recovery(&st, &rc).expect("untitled match");
        assert!(matches!(resolved, ResolvedContent::Recovered(ref c) if c == "buf"));
    }

    #[test]
    fn test_recovery_identity_hash_match_no_divergence_recovered() {
        use crate::config::RecoveryContent;
        // Path matches AND `original_content_hash` matches the disk content
        // AND the disk content is byte-for-byte identical to the recovery
        // buffer (i.e. the user had no unsaved edits when the recovery was
        // taken — unusual but possible). Apply as plain Recovered.
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("identity-eq.md");
        let body = "shared body";
        std::fs::write(&path, body).expect("write");

        let st = session_tab(12, Some(path.clone()), true);
        let want = crate::config::hash_content(body);
        let rc = RecoveryContent::new_with_identity(12, body.to_string(), Some(path), Some(want));

        let resolved = AppState::try_apply_recovery(&st, &rc).expect("identity ok");
        assert!(
            matches!(resolved, ResolvedContent::Recovered(ref c) if c == body),
            "identical buffer + identical disk must apply as Recovered, got: {resolved:?}"
        );
    }

    #[test]
    fn test_recovery_identity_hash_match_with_divergence_returns_divergence() {
        use crate::config::RecoveryContent;
        // Path matches, disk-hash matches the recorded `original_content_hash`,
        // but the recovered buffer has unsaved edits on top of disk. Surface
        // RecoveredWithDiskDivergence so 106.5's banner can offer Reload from
        // Disk vs Keep Recovered.
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("identity-divergent.md");
        let disk_body = "v1 disk";
        std::fs::write(&path, disk_body).expect("write");

        let st = session_tab(13, Some(path.clone()), true);
        let recovered_buffer = "v1 disk + unsaved edits";
        let rc = RecoveryContent::new_with_identity(
            13,
            recovered_buffer.to_string(),
            Some(path),
            Some(crate::config::hash_content(disk_body)),
        );

        let resolved = AppState::try_apply_recovery(&st, &rc).expect("identity ok");
        match resolved {
            ResolvedContent::RecoveredWithDiskDivergence {
                content,
                on_disk_content,
            } => {
                assert_eq!(content, recovered_buffer);
                assert_eq!(on_disk_content, disk_body);
            }
            other => panic!("expected divergence variant, got {other:?}"),
        }
    }

    #[test]
    fn test_recovery_identity_hash_mismatch_rejected() {
        use crate::config::RecoveryContent;
        // Path matches but disk has been edited externally between
        // sessions, so the disk hash no longer matches the recovery's
        // `original_content_hash`. Reject so the user does not silently
        // overwrite the new disk content with stale recovery.
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("identity-hashmiss.md");
        std::fs::write(&path, "external edit").expect("write");

        let st = session_tab(14, Some(path.clone()), true);
        // Recovery was anchored to a different disk content hash.
        let rc = RecoveryContent::new_with_identity(
            14,
            "stale recovery buffer".into(),
            Some(path),
            Some(crate::config::hash_content("recovery-time disk content")),
        );

        assert!(
            AppState::try_apply_recovery(&st, &rc).is_none(),
            "hash mismatch must reject so caller falls through to disk load"
        );
    }

    #[test]
    fn test_recovery_identity_original_bleeding_repro_rejected() {
        use crate::config::RecoveryContent;
        // Acceptance regression for task 106: a leftover recovery file from
        // a previous session named `asdasd` (untitled, tab_id=10) must not
        // bleed into a path-backed tab that happens to be assigned the same
        // tab_id in the new session. Without the path check this exact
        // scenario silently overwrote `task_50_table_inline_formatting.md`
        // with the unrelated text on save.
        let st = session_tab(
            10,
            Some(PathBuf::from("/notes/task_50_table_inline_formatting.md")),
            true,
        );
        let rc = RecoveryContent::new_with_identity(10, "asdasd".into(), None, None);

        assert!(
            AppState::try_apply_recovery(&st, &rc).is_none(),
            "cross-tab bleed must be rejected even when prune_recovery_dir is bypassed"
        );
    }

    /// Regression: restoring a path-backed tab from a divergent recovery
    /// snapshot must anchor `original_content` (and therefore
    /// `disk_content_hash()`) to the actual on-disk text, NOT to the
    /// recovered buffer. Previously, `Tab::with_file(path, recovered)` made
    /// `original_content == content`, so:
    ///
    /// * `is_modified()` returned false right after Restore
    /// * `disk_content_hash()` hashed the recovered buffer
    /// * the next crash snapshot wrote that wrong hash into
    ///   `recovery/<id>.json::original_content_hash`
    /// * on the *following* launch, `try_apply_recovery`'s disk-hash check
    ///   rejected the recovery file and the tab silently fell back to disk
    ///   content — destroying every edit made since the previous recovery.
    ///
    /// This is the exact data-loss path reported as: edit-raw → kill →
    /// recover (ok) → edit-rendered → kill → recover (jumps back to
    /// pre-first-edit, losing both edits).
    #[test]
    fn test_restore_with_divergence_anchors_original_to_disk() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("anchor-to-disk.md");
        let disk_body = "ORIG disk content\n";
        std::fs::write(&path, disk_body).expect("write disk");

        // Session captured one tab whose buffer had unsaved edits on top of disk.
        let recovered_buffer = "ORIG disk content\nedit1 from raw mode\n";

        let mut session_tab_state = session_tab(7, Some(path.clone()), true);
        session_tab_state.display_title = "anchor-to-disk.md".to_string();
        let session = crate::config::SessionState {
            version: 1,
            saved_at: 0,
            clean_shutdown: false,
            tabs: vec![session_tab_state],
            active_tab_index: 0,
            app_mode: crate::config::SessionAppMode::default(),
            zen_mode: false,
        };

        let mut recovered_content = std::collections::HashMap::new();
        recovered_content.insert(
            7,
            crate::config::RecoveryContent::new_with_identity(
                7,
                recovered_buffer.to_string(),
                Some(path.clone()),
                Some(crate::config::hash_content(disk_body)),
            ),
        );

        let result = crate::config::SessionRestoreResult {
            session: Some(session),
            is_crash_recovery: true,
            recovered_content,
            conflicted_tabs: Vec::new(),
            missing_file_tabs: Vec::new(),
        };

        let mut state = AppState::with_settings(Settings::default());
        assert!(state.restore_from_session_result(&result), "should restore");

        let tab = state
            .tabs
            .iter()
            .find(|t| t.path.as_deref() == Some(path.as_path()))
            .expect("restored tab present");

        // Buffer holds the recovered (divergent) text.
        assert_eq!(tab.content, recovered_buffer);

        // Disk anchor must be the actual disk content — NOT the recovered buffer.
        assert_eq!(
            tab.original_content, disk_body,
            "original_content must reflect disk text so disk_content_hash() returns hash(disk)"
        );

        // `is_modified()` must be true so subsequent recovery snapshots and
        // autosaves treat this tab as having unsaved changes.
        assert!(
            tab.is_modified(),
            "restored-with-divergence tab must report as modified"
        );

        // `disk_content_hash()` is the anchor written into future recovery
        // snapshots' `original_content_hash`; it must match the live disk.
        assert_eq!(
            tab.disk_content_hash(),
            Some(crate::config::hash_content(disk_body)),
            "disk_content_hash() must hash the on-disk text, not the recovered buffer"
        );
    }

    /// Regression cycle (the exact user repro): after a recovery cycle, a
    /// fresh edit + new recovery snapshot must still anchor to the live disk
    /// hash. Validates the failure mode by exercising the full
    /// `disk_content_hash()` API path that `save_recovery_content` reads.
    #[test]
    fn test_restore_then_edit_keeps_disk_hash_anchor() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("recover-cycle.md");
        let disk_body = "DISK only\n";
        std::fs::write(&path, disk_body).expect("write disk");

        let recovered_buffer = "DISK only\nfirst raw edit\n";

        let mut session_tab_state = session_tab(11, Some(path.clone()), true);
        session_tab_state.display_title = "recover-cycle.md".to_string();
        let session = crate::config::SessionState {
            version: 1,
            saved_at: 0,
            clean_shutdown: false,
            tabs: vec![session_tab_state],
            active_tab_index: 0,
            app_mode: crate::config::SessionAppMode::default(),
            zen_mode: false,
        };
        let mut recovered_content = std::collections::HashMap::new();
        recovered_content.insert(
            11,
            crate::config::RecoveryContent::new_with_identity(
                11,
                recovered_buffer.to_string(),
                Some(path.clone()),
                Some(crate::config::hash_content(disk_body)),
            ),
        );
        let result = crate::config::SessionRestoreResult {
            session: Some(session),
            is_crash_recovery: true,
            recovered_content,
            conflicted_tabs: Vec::new(),
            missing_file_tabs: Vec::new(),
        };

        let mut state = AppState::with_settings(Settings::default());
        state.restore_from_session_result(&result);

        // Simulate the rendered-mode commit path: tab.content gains another edit.
        let tab_idx = state
            .tabs
            .iter()
            .position(|t| t.path.as_deref() == Some(path.as_path()))
            .expect("restored tab present");
        let post_edit = "DISK only\nfirst raw edit\nsecond rendered edit\n";
        state.tabs[tab_idx].set_content(post_edit.to_string());

        let tab = &state.tabs[tab_idx];
        assert_eq!(tab.content, post_edit);
        // disk_content_hash() is what `save_recovery_content` writes into the
        // recovery file's `original_content_hash`. It MUST stay equal to the
        // live disk hash across the recovery cycle, otherwise the next launch
        // rejects the snapshot and falls back to disk (the data-loss bug).
        assert_eq!(
            tab.disk_content_hash(),
            Some(crate::config::hash_content(disk_body)),
            "disk hash anchor must survive a recover-then-edit cycle"
        );
    }

    // ─────────────────────────────────────────────────────────────────────
    // 106.5 — RecoveryConflict banner action handlers
    // ─────────────────────────────────────────────────────────────────────

    /// Build a fresh AppState with one path-backed document tab and a
    /// pre-populated recovery conflict for that tab. Returns (state, tab_id).
    fn state_with_conflict(recovered_buffer: &str, on_disk: &str) -> (AppState, usize) {
        let mut state = AppState::with_settings(Settings::default());
        // Reset to a known-clean tab list — `with_settings` always seeds an
        // empty untitled tab, but we want a single path-backed tab.
        state.tabs.clear();
        let tab_id = state.next_tab_id;
        let path = PathBuf::from("/tmp/conflict-test.md");
        let mut tab = Tab::with_file(tab_id, path, recovered_buffer.to_string());
        tab.set_encoding_metadata(Some("utf-8"), "utf-8");
        state.tabs.push(tab);
        state.next_tab_id += 1;
        state.active_tab_index = 0;

        state.recovery_conflicts.insert(
            tab_id,
            RecoveryConflict {
                recovered_content: recovered_buffer.to_string(),
                on_disk_content: on_disk.to_string(),
            },
        );

        (state, tab_id)
    }

    #[test]
    fn test_recovery_conflict_keep_recovered_clears_entry_keeps_buffer() {
        let (mut state, tab_id) = state_with_conflict("recovered", "on disk");
        assert!(state.has_recovery_conflict(tab_id));

        let cleared = state.keep_recovered_buffer(tab_id);
        assert!(cleared, "Keep Recovered should report a cleared conflict");
        assert!(!state.has_recovery_conflict(tab_id));

        // Buffer untouched, tab still modified relative to disk so user can save.
        let tab = state.tabs.iter().find(|t| t.id == tab_id).unwrap();
        assert_eq!(tab.content, "recovered");
    }

    #[test]
    fn test_recovery_conflict_reload_from_disk_replaces_buffer_and_marks_saved() {
        let (mut state, tab_id) = state_with_conflict("recovered + edits", "fresh disk content");
        assert!(state.has_recovery_conflict(tab_id));

        let applied = state.apply_reload_from_disk_for_conflict(tab_id);
        assert!(applied, "Reload should report success");
        assert!(!state.has_recovery_conflict(tab_id));

        let tab = state.tabs.iter().find(|t| t.id == tab_id).unwrap();
        assert_eq!(tab.content, "fresh disk content");
        assert!(
            !tab.is_modified(),
            "after reload, tab must not be marked modified"
        );
        assert!(
            tab.pending_cursor_restore.is_some(),
            "cursor should be clamped to new content"
        );
    }

    #[test]
    fn test_recovery_conflict_reload_unknown_tab_id_is_no_op() {
        let mut state = AppState::with_settings(Settings::default());
        // No conflict registered for this id.
        assert!(!state.apply_reload_from_disk_for_conflict(99_999));
        assert!(!state.keep_recovered_buffer(99_999));
    }

    #[test]
    fn test_force_close_tab_clears_recovery_conflict() {
        let (mut state, tab_id) = state_with_conflict("buf", "disk");
        let idx = state.tabs.iter().position(|t| t.id == tab_id).unwrap();
        assert!(state.has_recovery_conflict(tab_id));

        // force_close_tab should drop the conflict so the banner does not
        // resurrect on a future tab whose runtime id collides with `tab_id`.
        let closed = state.force_close_tab(idx);
        assert!(closed);
        assert!(!state.has_recovery_conflict(tab_id));
    }

    #[test]
    fn test_resolve_tab_content_no_recovery_no_disk_returns_none() {
        // When there's no recovery file *and* no disk path, untitled tabs
        // without unsaved content should resolve to an empty Recovered, while
        // untitled tabs with unsaved content but no recovery return None.
        let state = AppState::with_settings(Settings::default());

        let st_clean = session_tab(99, None, false);
        let result = crate::config::SessionRestoreResult {
            session: None,
            is_crash_recovery: false,
            recovered_content: std::collections::HashMap::new(),
            conflicted_tabs: Vec::new(),
            missing_file_tabs: Vec::new(),
        };
        let resolved = state.resolve_tab_content(&st_clean, &result);
        assert!(
            matches!(resolved, Some(ResolvedContent::Recovered(ref s)) if s.is_empty()),
            "untitled clean tab returns empty Recovered"
        );

        let st_dirty = session_tab(100, None, true);
        assert!(
            state.resolve_tab_content(&st_dirty, &result).is_none(),
            "untitled dirty tab without recovery cannot be resolved"
        );
    }

    #[test]
    fn test_tab_is_new_file() {
        // New tab has no path - is a new file
        let tab = Tab::new(0);
        assert!(tab.is_new_file());

        // Tab with file is not new
        let tab_with_file = Tab::with_file(1, PathBuf::from("test.md"), "content".to_string());
        assert!(!tab_with_file.is_new_file());

        // Setting path changes new file status
        let mut tab2 = Tab::new(2);
        assert!(tab2.is_new_file());
        tab2.set_path(PathBuf::from("saved.md"));
        assert!(!tab2.is_new_file());
    }

    #[test]
    fn test_tab_is_empty_untitled() {
        // New empty tab is empty untitled
        let tab = Tab::new(0);
        assert!(tab.is_empty_untitled());

        // New tab with content is not empty untitled
        let mut tab_with_content = Tab::new(1);
        tab_with_content.set_content("hello".to_string());
        assert!(!tab_with_content.is_empty_untitled());

        // Existing empty file is not empty untitled (it has a path)
        let existing_empty = Tab::with_file(2, PathBuf::from("empty.md"), String::new());
        assert!(!existing_empty.is_empty_untitled());

        // Content typed then deleted returns to empty untitled
        let mut tab_typed_deleted = Tab::new(3);
        tab_typed_deleted.set_content("hello".to_string());
        assert!(!tab_typed_deleted.is_empty_untitled());
        tab_typed_deleted.set_content(String::new());
        assert!(tab_typed_deleted.is_empty_untitled());
    }

    #[test]
    fn test_should_show_welcome_on_empty_launch() {
        let mut state = AppState::with_settings(Settings::default());
        assert!(state.should_show_welcome_on_empty_launch());

        state.settings.show_welcome_on_empty_launch = false;
        assert!(!state.should_show_welcome_on_empty_launch());

        state.settings.show_welcome_on_empty_launch = true;
        state.tabs[0].set_content("scratch note".to_string());
        assert!(!state.should_show_welcome_on_empty_launch());
    }

    #[test]
    fn test_open_welcome_on_empty_launch_replaces_placeholder_tab() {
        let mut state = AppState::with_settings(Settings::default());
        assert_eq!(state.tab_count(), 1);
        assert!(state.active_tab().unwrap().is_empty_untitled());

        state.open_welcome_on_empty_launch();

        assert_eq!(state.tab_count(), 1);
        assert!(matches!(
            state.active_tab().unwrap().kind,
            TabKind::Special(SpecialTabKind::Welcome)
        ));
    }

    #[test]
    fn test_remove_empty_untitled_tabs_keeps_non_empty_tabs() {
        let mut state = AppState::with_settings(Settings::default());
        state.new_tab();
        state.tabs[0].set_content("keep me".to_string());

        state.remove_empty_untitled_tabs();

        assert_eq!(state.tab_count(), 1);
        assert!(!state.tabs[0].is_empty_untitled());
    }

    #[test]
    fn test_remove_empty_untitled_tabs_removes_blank_untitled_only() {
        // Default state starts with one empty Untitled placeholder.
        let mut state = AppState::with_settings(Settings::default());
        assert_eq!(state.tab_count(), 1);
        assert!(state.tabs[0].is_empty_untitled());

        state.remove_empty_untitled_tabs();
        assert_eq!(state.tab_count(), 0);

        // With one blank + one non-empty document, only the blank is removed.
        let mut state = AppState::with_settings(Settings::default());
        state.new_tab(); // adds a second blank untitled tab (index 1, active)
        state.tabs[0].set_content("keep me".to_string());
        assert_eq!(state.tab_count(), 2);

        state.remove_empty_untitled_tabs();
        assert_eq!(state.tab_count(), 1);
        assert_eq!(state.tabs[0].content, "keep me");
    }

    #[test]
    fn test_persisted_untitled_label_rejects_special_tab_titles() {
        let settings_with_icon = format!(
            "{} {}",
            SpecialTabKind::Settings.icon(),
            SpecialTabKind::Settings.title()
        );
        assert!(persisted_untitled_label_from_session(&settings_with_icon).is_none());
        assert!(persisted_untitled_label_from_session("Settings*").is_none());

        let about_with_icon = format!(
            "{} {}",
            SpecialTabKind::About.icon(),
            SpecialTabKind::About.title()
        );
        assert!(persisted_untitled_label_from_session(&about_with_icon).is_none());

        assert_eq!(
            persisted_untitled_label_from_session("My quick note").as_deref(),
            Some("My quick note")
        );
    }

    #[test]
    fn test_capture_session_state_excludes_special_tabs() {
        let mut state = AppState::new();
        state.open_special_tab(SpecialTabKind::Settings);
        let session = state.capture_session_state();
        assert!(
            session
                .tabs
                .iter()
                .all(|t| !is_reserved_special_tab_display_title(&t.display_title)),
            "special tabs must not be written to session state"
        );
    }

    #[test]
    fn test_tab_should_prompt_to_save() {
        let settings = Settings::default();
        let settings_classic = Settings {
            quick_note_workflow: false,
            ..Default::default()
        };
        let tab_close = SavePromptContext::TabClose;
        let app_exit = SavePromptContext::AppExit;

        // Case 1: New file unmodified - NO prompt
        let new_unmodified = Tab::new(0);
        assert!(!new_unmodified.should_prompt_to_save(&settings, tab_close));

        // Case 2: New file with content - prompt on tab close; no prompt on app exit (quick note)
        let mut new_with_content = Tab::new(1);
        new_with_content.set_content("hello".to_string());
        assert!(!new_with_content.should_prompt_to_save(&settings, app_exit));
        assert!(new_with_content.should_prompt_to_save(&settings, tab_close));
        assert!(new_with_content.should_prompt_to_save(&settings_classic, tab_close));
        assert!(new_with_content.should_prompt_to_save(&settings_classic, app_exit));

        // Case 3: New file typed and deleted - NO prompt (back to empty)
        let mut new_typed_deleted = Tab::new(2);
        new_typed_deleted.set_content("hello".to_string());
        new_typed_deleted.set_content(String::new());
        assert!(!new_typed_deleted.should_prompt_to_save(&settings, tab_close));

        // Case 4: Saved file unmodified - NO prompt
        let saved_unmodified = Tab::with_file(3, PathBuf::from("test.md"), "content".to_string());
        assert!(!saved_unmodified.should_prompt_to_save(&settings, tab_close));

        // Case 5: Saved file modified - prompt
        let mut saved_modified = Tab::with_file(4, PathBuf::from("test.md"), "content".to_string());
        saved_modified.set_content("modified content".to_string());
        assert!(saved_modified.should_prompt_to_save(&settings, tab_close));

        // Case 6: Existing empty file (loaded from disk) unmodified - NO prompt
        let existing_empty = Tab::with_file(5, PathBuf::from("empty.md"), String::new());
        assert!(!existing_empty.should_prompt_to_save(&settings, tab_close));

        // Case 7: Existing empty file modified - prompt
        let mut existing_empty_modified =
            Tab::with_file(6, PathBuf::from("empty.md"), String::new());
        existing_empty_modified.set_content("now has content".to_string());
        assert!(existing_empty_modified.should_prompt_to_save(&settings, tab_close));

        // Case 8: Saved file, content deleted entirely - prompt (modified)
        let mut saved_then_cleared =
            Tab::with_file(7, PathBuf::from("content.md"), "original".to_string());
        saved_then_cleared.set_content(String::new());
        assert!(saved_then_cleared.should_prompt_to_save(&settings, tab_close));

        // Quick note (default): pathless modified — no prompt on exit, prompt on tab close
        let mut qn_tab = Tab::new(10);
        qn_tab.set_content("scratch".to_string());
        assert!(!qn_tab.should_prompt_to_save(&settings, app_exit));
        assert!(qn_tab.should_prompt_to_save(&settings, tab_close));
        // Saved files still prompt when modified
        let mut saved_qn = Tab::with_file(11, PathBuf::from("x.md"), "a".to_string());
        saved_qn.set_content("b".to_string());
        assert!(saved_qn.should_prompt_to_save(&settings, tab_close));
    }

    #[test]
    fn test_tab_title() {
        let mut tab = Tab::new(0);
        assert_eq!(tab.title(), "Untitled");

        tab.set_content("modified".to_string());
        assert_eq!(tab.title(), "Untitled ●");

        tab.set_path(PathBuf::from("/test/document.md"));
        assert_eq!(tab.title(), "document.md ●");

        tab.mark_saved();
        assert_eq!(tab.title(), "document.md");
    }

    #[test]
    fn test_tab_undo_redo() {
        let mut tab = Tab::new(0);
        tab.set_content("first".to_string());
        tab.break_undo_group();
        tab.set_content("second".to_string());
        tab.break_undo_group();
        tab.set_content("third".to_string());

        assert!(tab.can_undo());
        assert!(!tab.can_redo());

        tab.undo();
        assert_eq!(tab.content, "second");
        assert!(tab.can_redo());

        tab.undo();
        assert_eq!(tab.content, "first");

        tab.redo();
        assert_eq!(tab.content, "second");
    }

    #[test]
    fn test_tab_source_epoch_starts_at_zero() {
        let tab = Tab::new(0);
        assert_eq!(tab.source_epoch(), 0);
    }

    #[test]
    fn test_tab_bump_source_epoch_saturates() {
        let mut tab = Tab::new(0);
        tab.bump_source_epoch();
        assert_eq!(tab.source_epoch(), 1);
        tab.set_source_epoch_for_test(u64::MAX);
        tab.bump_source_epoch();
        assert_eq!(tab.source_epoch(), u64::MAX);
    }

    #[test]
    fn test_tab_set_content_bumps_source_epoch() {
        let mut tab = Tab::new(0);
        tab.set_content("hello".to_string());
        assert_eq!(tab.source_epoch(), 1);
        tab.set_content("hello".to_string());
        assert_eq!(tab.source_epoch(), 1);
    }

    #[test]
    fn test_tab_undo_redo_bumps_source_epoch() {
        let mut tab = Tab::new(0);
        tab.set_content("a".to_string());
        let after_edit = tab.source_epoch();
        tab.undo();
        assert_eq!(tab.source_epoch(), after_edit + 1);
        tab.redo();
        assert_eq!(tab.source_epoch(), after_edit + 2);
    }

    #[test]
    fn test_tab_record_edit_from_snapshot_rendered_no_epoch_bump() {
        let mut tab = Tab::new(0);
        tab.prepare_undo_snapshot_hashed();
        tab.edit_content_in_place(|c| *c = "rendered edit".to_string());
        tab.record_edit_from_snapshot();
        assert_eq!(tab.source_epoch(), 0);
    }

    #[test]
    fn test_tab_apply_rendered_commit_undo_entries_one_logical_step() {
        use crate::markdown::rendered_commit_undo::PendingRenderedCommitUndo;

        let mut tab = Tab::new(0);
        tab.replace_content_from_recovery("# Hello".to_string());
        tab.apply_rendered_commit_undo_entries([PendingRenderedCommitUndo {
            pre_commit_snapshot: "# Hi".to_string(),
            post_commit_snapshot: "# Hello".to_string(),
            break_group_before: false,
        }]);
        assert!(tab.can_undo());
        tab.undo();
        assert_eq!(tab.content, "# Hi");
    }

    #[test]
    fn test_tab_split_view_raw_and_rendered_undo_interleaved() {
        use crate::markdown::rendered_commit_undo::PendingRenderedCommitUndo;

        let mut tab = Tab::new(0);
        tab.replace_content_from_recovery("base".to_string());

        // A raw-pane edit recorded as its own undo group.
        let ops = compute_edit_ops("base", "raw edit");
        tab.apply_raw_ops(ops);

        // A rendered block commit on top of that raw edit.
        tab.apply_rendered_commit_undo_entries([PendingRenderedCommitUndo {
            pre_commit_snapshot: "raw edit".to_string(),
            post_commit_snapshot: "raw edit + rendered".to_string(),
            break_group_before: true,
        }]);

        tab.undo();
        assert_eq!(tab.content, "raw edit");
        tab.undo();
        assert_eq!(tab.content, "base");
    }

    #[test]
    fn test_tab_apply_rendered_commit_undo_entries_chained_blocks() {
        use crate::markdown::rendered_commit_undo::PendingRenderedCommitUndo;

        let mut tab = Tab::new(0);
        tab.replace_content_from_recovery("C".to_string());
        tab.apply_rendered_commit_undo_entries([
            PendingRenderedCommitUndo {
                pre_commit_snapshot: "A".to_string(),
                post_commit_snapshot: "B".to_string(),
                break_group_before: true,
            },
            PendingRenderedCommitUndo {
                pre_commit_snapshot: "B".to_string(),
                post_commit_snapshot: "C".to_string(),
                break_group_before: true,
            },
        ]);
        assert_eq!(tab.undo_count(), 2);
        tab.undo();
        assert_eq!(tab.content, "B");
        tab.undo();
        assert_eq!(tab.content, "A");
    }

    #[test]
    fn test_tab_record_external_edit_from_snapshot_bumps_epoch() {
        let mut tab = Tab::new(0);
        tab.prepare_undo_snapshot_hashed();
        tab.edit_content_in_place(|c| *c = "raw edit".to_string());
        tab.record_external_edit_from_snapshot();
        assert_eq!(tab.source_epoch(), 1);
    }

    #[test]
    fn test_tab_undo_clears_redo_on_edit() {
        let mut tab = Tab::new(0);
        tab.set_content("first".to_string());
        tab.break_undo_group();
        tab.set_content("second".to_string());

        tab.undo();
        assert!(tab.can_redo());

        tab.set_content("new edit".to_string());
        assert!(!tab.can_redo());
    }

    #[test]
    fn test_tab_record_edit() {
        let mut tab = Tab::new(0);

        let old_content = tab.content.clone();
        tab.edit_content_in_place(|c| *c = "first edit".to_string());
        tab.record_edit(old_content, 0);

        assert!(tab.can_undo());
        assert_eq!(tab.undo_count(), 1);

        tab.break_undo_group();

        let old_content = tab.content.clone();
        tab.edit_content_in_place(|c| *c = "second edit".to_string());
        tab.record_edit(old_content, 5);

        assert_eq!(tab.undo_count(), 2);
        assert!(!tab.can_redo());

        let cursor = tab.undo();
        assert_eq!(tab.content, "first edit");
        assert!(tab.can_redo());
        assert!(cursor.is_some());
    }

    #[test]
    fn test_tab_record_edit_no_change() {
        let mut tab = Tab::new(0);
        tab.replace_content_from_recovery("same content".to_string());

        let old_content = tab.content.clone();
        tab.record_edit(old_content, 0);

        assert!(!tab.can_undo());
        assert_eq!(tab.undo_count(), 0);
    }

    #[test]
    fn test_tab_record_edit_clears_redo() {
        let mut tab = Tab::new(0);
        tab.set_content("first".to_string());
        tab.break_undo_group();
        tab.set_content("second".to_string());
        tab.undo();

        assert!(tab.can_redo());

        let old_content = tab.content.clone();
        tab.edit_content_in_place(|c| *c = "new edit".to_string());
        tab.record_edit(old_content, 0);

        assert!(!tab.can_redo());
    }

    #[test]
    fn test_tab_undo_redo_counts() {
        let mut tab = Tab::new(0);

        assert_eq!(tab.undo_count(), 0);
        assert_eq!(tab.redo_count(), 0);

        tab.set_content("first".to_string());
        tab.break_undo_group();
        assert_eq!(tab.undo_count(), 1);
        assert_eq!(tab.redo_count(), 0);

        tab.set_content("second".to_string());
        assert_eq!(tab.undo_count(), 2);

        tab.undo();
        assert_eq!(tab.undo_count(), 1);
        assert_eq!(tab.redo_count(), 1);

        tab.undo();
        assert_eq!(tab.undo_count(), 0);
        assert_eq!(tab.redo_count(), 2);

        tab.redo();
        assert_eq!(tab.undo_count(), 1);
        assert_eq!(tab.redo_count(), 1);
    }

    #[test]
    fn test_tab_max_undo_groups() {
        let mut tab = Tab::new(0);
        // Default max groups is 500

        for i in 0..505 {
            tab.break_undo_group();
            tab.set_content(format!("edit {}", i));
        }

        assert_eq!(tab.undo_count(), 500);

        for _ in 0..500 {
            tab.undo();
        }

        assert_eq!(tab.content, "edit 4");
        assert!(!tab.can_undo());
    }

    #[test]
    fn test_tab_to_tab_info() {
        let mut tab = Tab::with_file(1, PathBuf::from("/test/file.md"), "content".to_string());
        tab.cursor_position = (10, 5);
        tab.scroll_offset = 100.0;
        tab.view_mode = ViewMode::Rendered;
        tab.split_ratio = 0.6;

        let info = tab.to_tab_info();
        assert_eq!(info.path, tab.path);
        assert!(!info.modified);
        assert_eq!(info.cursor_position, (10, 5));
        assert_eq!(info.scroll_offset, 100.0);
        assert_eq!(info.view_mode, ViewMode::Rendered);
        assert_eq!(info.split_ratio, 0.6);
    }

    #[test]
    fn test_tab_view_mode_toggle() {
        let mut tab = Tab::new(0);
        assert_eq!(tab.view_mode, ViewMode::Raw);

        // Raw → Split
        let new_mode = tab.toggle_view_mode();
        assert_eq!(new_mode, ViewMode::Split);
        assert_eq!(tab.view_mode, ViewMode::Split);

        // Split → Rendered
        let new_mode = tab.toggle_view_mode();
        assert_eq!(new_mode, ViewMode::Rendered);
        assert_eq!(tab.view_mode, ViewMode::Rendered);

        // Rendered → Raw
        let new_mode = tab.toggle_view_mode();
        assert_eq!(new_mode, ViewMode::Raw);
        assert_eq!(tab.view_mode, ViewMode::Raw);
    }

    #[test]
    fn test_tab_split_ratio() {
        let mut tab = Tab::new(0);
        assert_eq!(tab.get_split_ratio(), 0.5); // Default

        tab.set_split_ratio(0.7);
        assert_eq!(tab.get_split_ratio(), 0.7);

        // Test clamping
        tab.set_split_ratio(0.1);
        assert_eq!(tab.get_split_ratio(), 0.2); // Clamped to min

        tab.set_split_ratio(0.9);
        assert_eq!(tab.get_split_ratio(), 0.8); // Clamped to max
    }

    #[test]
    fn test_tab_view_mode_get_set() {
        let mut tab = Tab::new(0);
        assert_eq!(tab.get_view_mode(), ViewMode::Raw);

        tab.set_view_mode(ViewMode::Rendered);
        assert_eq!(tab.get_view_mode(), ViewMode::Rendered);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // AppState Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_appstate_new_has_one_tab() {
        let state = AppState::with_settings(Settings::default());
        assert_eq!(state.tab_count(), 1);
        assert_eq!(state.active_tab_index(), 0);
    }

    #[test]
    fn test_appstate_with_custom_settings() {
        let settings = Settings {
            theme: Theme::Dark,
            font_size: 18.0,
            ..Default::default()
        };

        let state = AppState::with_settings(settings);
        assert_eq!(state.settings.theme, Theme::Dark);
        assert_eq!(state.settings.font_size, 18.0);
    }

    #[test]
    fn test_appstate_new_tab() {
        let mut state = AppState::with_settings(Settings::default());
        assert_eq!(state.tab_count(), 1);

        let index = state.new_tab();
        assert_eq!(state.tab_count(), 2);
        assert_eq!(state.active_tab_index(), index);
    }

    #[test]
    fn test_appstate_set_active_tab() {
        let mut state = AppState::with_settings(Settings::default());
        state.new_tab();
        state.new_tab();

        assert!(state.set_active_tab(1));
        assert_eq!(state.active_tab_index(), 1);

        assert!(!state.set_active_tab(10)); // Invalid index
        assert_eq!(state.active_tab_index(), 1); // Unchanged
    }

    #[test]
    fn test_appstate_force_close_tab() {
        let mut state = AppState::with_settings(Settings::default());
        state.new_tab();
        state.new_tab();
        assert_eq!(state.tab_count(), 3);

        state.force_close_tab(1);
        assert_eq!(state.tab_count(), 2);
    }

    #[test]
    fn test_appstate_close_last_tab_creates_new() {
        let mut state = AppState::with_settings(Settings::default());
        assert_eq!(state.tab_count(), 1);

        state.force_close_tab(0);
        // Should have created a new empty tab
        assert_eq!(state.tab_count(), 1);
    }

    #[test]
    fn test_appstate_active_tab_mut() {
        let mut state = AppState::with_settings(Settings::default());
        if let Some(tab) = state.active_tab_mut() {
            tab.set_content("Hello, World!".to_string());
        }

        assert_eq!(state.active_tab().unwrap().content, "Hello, World!");
    }

    #[test]
    fn test_appstate_has_unsaved_changes() {
        let settings = Settings {
            quick_note_workflow: false,
            ..Default::default()
        };
        let mut state = AppState::with_settings(settings);
        assert!(!state.has_unsaved_changes());

        if let Some(tab) = state.active_tab_mut() {
            tab.set_content("modified".to_string());
        }
        assert!(state.has_unsaved_changes());
    }

    #[test]
    fn test_appstate_update_settings() {
        let mut state = AppState::with_settings(Settings::default());
        assert!(!state.settings_dirty);

        state.update_settings(|s| {
            s.theme = Theme::Dark;
        });

        assert_eq!(state.settings.theme, Theme::Dark);
        assert!(state.settings_dirty);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // UI State Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_ui_state_default() {
        let ui = UiState::default();
        assert!(!ui.show_file_dialog);
        assert!(!ui.show_confirm_dialog);
        assert!(!ui.show_code_execution_consent_dialog);
        assert!(ui.pending_code_run.is_none());
        assert!(ui.status_message.is_none());
    }

    #[test]
    fn test_pending_code_run_slot_stashes_and_clears() {
        let mut ui = UiState::default();
        let pending = PendingCodeRun {
            code: "echo hi".to_string(),
            language: "bash".to_string(),
            cwd: None,
            timeout_secs: 30,
            block_id: egui::Id::new(42_u64),
        };
        ui.pending_code_run = Some(pending.clone());
        assert_eq!(ui.pending_code_run, Some(pending));
        ui.pending_code_run = None;
        assert!(ui.pending_code_run.is_none());
    }

    #[test]
    fn test_appstate_open_settings_tab() {
        let mut state = AppState::with_settings(Settings::default());
        assert_eq!(state.tab_count(), 1);

        state.open_settings_tab();
        assert_eq!(state.tab_count(), 2);
        assert!(matches!(
            state.active_tab().map(|t| &t.kind),
            Some(TabKind::Special(SpecialTabKind::Settings))
        ));

        state.open_settings_tab();
        assert_eq!(state.tab_count(), 1);
    }

    #[test]
    fn test_appstate_set_status() {
        let mut state = AppState::with_settings(Settings::default());
        state.set_status("File saved");
        assert_eq!(state.ui.status_message, Some("File saved".to_string()));

        state.clear_status();
        assert!(state.ui.status_message.is_none());
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Event Handling Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_appstate_request_exit_clean() {
        let mut state = AppState::with_settings(Settings::default());
        // No modifications, should exit immediately
        assert!(state.request_exit());
    }

    #[test]
    fn test_appstate_request_exit_with_changes() {
        let settings = Settings {
            quick_note_workflow: false,
            ..Default::default()
        };
        let mut state = AppState::with_settings(settings);
        if let Some(tab) = state.active_tab_mut() {
            tab.set_content("modified".to_string());
        }

        // Has modifications, should show confirmation
        assert!(!state.request_exit());
        assert!(state.ui.show_confirm_dialog);
        assert_eq!(state.ui.pending_action, Some(PendingAction::Exit));
    }

    #[test]
    fn test_appstate_close_new_unmodified_tab_no_prompt() {
        let mut state = AppState::with_settings(Settings::default());
        // Initial tab is a new unmodified tab
        assert_eq!(state.tab_count(), 1);

        // Create another tab so we can test closing the first
        state.new_tab();
        assert_eq!(state.tab_count(), 2);

        // Close the first tab (new, unmodified) - should close without prompt
        let closed = state.close_tab(0);
        assert!(closed, "New unmodified tab should close without prompt");
        assert_eq!(state.tab_count(), 1);
        assert!(!state.ui.show_confirm_dialog);
    }

    #[test]
    fn test_appstate_quick_note_exit_without_prompt() {
        let mut state = AppState::with_settings(Settings::default());
        if let Some(tab) = state.active_tab_mut() {
            tab.set_content("scratch".to_string());
        }
        assert!(state.request_exit());
        assert!(!state.ui.show_confirm_dialog);
    }

    #[test]
    fn test_appstate_quick_note_close_modified_untitled_with_prompt() {
        let mut state = AppState::with_settings(Settings::default());
        let first_tab_id = state.tabs()[0].id;
        if let Some(tab) = state.active_tab_mut() {
            tab.set_content("x".to_string());
        }
        state.new_tab();
        assert!(!state.close_tab(0));
        assert!(state.ui.show_confirm_dialog);
        assert_eq!(
            state.ui.pending_action,
            Some(PendingAction::CloseTab(first_tab_id))
        );
    }

    #[test]
    fn test_appstate_close_new_modified_tab_prompts() {
        let settings = Settings {
            quick_note_workflow: false,
            ..Default::default()
        };
        let mut state = AppState::with_settings(settings);
        let first_tab_id = state.tabs()[0].id;

        // Modify the initial tab
        if let Some(tab) = state.active_tab_mut() {
            tab.set_content("user typed something".to_string());
        }

        // Create another tab so closing doesn't auto-create a new one
        state.new_tab();
        assert_eq!(state.tab_count(), 2);

        // Try to close the modified tab - should prompt
        let closed = state.close_tab(0);
        assert!(!closed, "Modified tab should show prompt, not close");
        assert!(state.ui.show_confirm_dialog);
        assert_eq!(
            state.ui.pending_action,
            Some(PendingAction::CloseTab(first_tab_id))
        );

        // Cancelling the close prompt must preserve the tab and its modified content
        state.cancel_pending_action();
        assert!(!state.ui.show_confirm_dialog);
        assert!(state.ui.pending_action.is_none());
        assert_eq!(state.tab_count(), 2);
        assert_eq!(
            state.tab_by_id(first_tab_id).map(|t| t.content.as_str()),
            Some("user typed something")
        );
    }

    #[test]
    fn test_appstate_close_empty_typed_deleted_tab_no_prompt() {
        let mut state = AppState::with_settings(Settings::default());

        // Type something then delete it
        if let Some(tab) = state.active_tab_mut() {
            tab.set_content("temporary content".to_string());
            tab.set_content(String::new()); // Delete all content
        }

        // Create another tab
        state.new_tab();
        assert_eq!(state.tab_count(), 2);

        // Close the first tab - should close without prompt (back to empty untitled)
        let closed = state.close_tab(0);
        assert!(closed, "Empty untitled tab should close without prompt");
        assert!(!state.ui.show_confirm_dialog);
    }

    #[test]
    fn test_appstate_quit_with_mixed_tabs() {
        let settings = Settings {
            quick_note_workflow: false,
            ..Default::default()
        };
        let mut state = AppState::with_settings(settings);

        // Tab 0: new unmodified (initial)
        // Tab 1: new with content (should trigger prompt)
        state.new_tab();
        if let Some(tab) = state.active_tab_mut() {
            tab.set_content("modified content".to_string());
        }

        // Tab 2: new unmodified
        state.new_tab();

        assert_eq!(state.tab_count(), 3);

        // has_unsaved_changes should be true because tab 1 has content
        assert!(state.has_unsaved_changes());

        // Quit should show prompt
        assert!(!state.request_exit());
        assert!(state.ui.show_confirm_dialog);
    }

    #[test]
    fn test_appstate_quit_with_only_empty_untitled_tabs() {
        let mut state = AppState::with_settings(Settings::default());

        // Create multiple empty untitled tabs
        state.new_tab();
        state.new_tab();
        assert_eq!(state.tab_count(), 3);

        // None of them should be considered as having unsaved changes
        assert!(!state.has_unsaved_changes());

        // Quit should proceed without prompt
        assert!(state.request_exit());
        assert!(!state.ui.show_confirm_dialog);
    }

    #[test]
    fn test_appstate_handle_confirmed_close_tab() {
        let mut state = AppState::with_settings(Settings::default());
        let first_tab_id = state.tabs()[0].id;
        state.new_tab();
        assert_eq!(state.tab_count(), 2);

        state.ui.pending_action = Some(PendingAction::CloseTab(first_tab_id));
        state.handle_confirmed_action();

        assert_eq!(state.tab_count(), 1);
        assert!(state.tab_by_id(first_tab_id).is_none());
        assert!(state.ui.pending_action.is_none());
    }

    #[test]
    fn test_appstate_cancel_pending_action() {
        let mut state = AppState::with_settings(Settings::default());
        state.ui.pending_action = Some(PendingAction::Exit);
        state.ui.show_confirm_dialog = true;

        state.cancel_pending_action();

        assert!(state.ui.pending_action.is_none());
        assert!(!state.ui.show_confirm_dialog);
    }

    #[test]
    fn test_pending_action_equality() {
        assert_eq!(PendingAction::Exit, PendingAction::Exit);
        assert_eq!(PendingAction::CloseTab(1), PendingAction::CloseTab(1));
        assert_ne!(PendingAction::CloseTab(1), PendingAction::CloseTab(2));
        assert_ne!(PendingAction::Exit, PendingAction::NewDocument);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Session Restoration Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_tab_from_tab_info() {
        let info = TabInfo {
            path: Some(PathBuf::from("/test/file.md")),
            modified: false,
            cursor_position: (10, 5),
            scroll_offset: 100.0,
            view_mode: ViewMode::Rendered, // Test restoring rendered mode
            split_ratio: 0.6,              // Test restoring split ratio
        };
        let content = "# Test Content".to_string();

        let tab = Tab::from_tab_info(42, &info, content.clone());

        assert_eq!(tab.id, 42);
        assert_eq!(tab.path, info.path);
        assert_eq!(tab.content, content);
        assert_eq!(tab.cursor_position, (10, 5));
        assert_eq!(tab.scroll_offset, 100.0);
        assert_eq!(tab.view_mode, ViewMode::Rendered); // View mode restored
        assert_eq!(tab.split_ratio, 0.6); // Split ratio restored
        assert!(!tab.is_modified()); // Content matches original
    }

    #[test]
    fn test_restore_session_tabs_empty_settings() {
        // When last_open_tabs is empty, should create one empty tab
        let settings = Settings::default();
        let mut state = AppState::with_settings(settings);
        state.restore_tabs_from_settings();

        assert_eq!(state.tab_count(), 1);
        assert!(state.active_tab().unwrap().path.is_none());
    }

    #[test]
    fn test_restore_session_tabs_with_missing_file() {
        // When a saved tab's file no longer exists, it should be skipped
        let settings = Settings {
            last_open_tabs: vec![TabInfo {
                path: Some(PathBuf::from("/nonexistent/file/that/does/not/exist.md")),
                modified: false,
                cursor_position: (0, 0),
                scroll_offset: 0.0,
                view_mode: ViewMode::Raw,
                split_ratio: 0.5,
            }],
            ..Default::default()
        };

        let mut state = AppState::with_settings(settings);
        state.restore_tabs_from_settings();

        // Should fall back to creating an empty tab since the file doesn't exist
        assert_eq!(state.tab_count(), 1);
        assert!(state.active_tab().unwrap().path.is_none());
    }

    #[test]
    fn test_restore_session_tabs_skips_unsaved() {
        // Tabs without a path (unsaved) should be skipped during restore
        let settings = Settings {
            last_open_tabs: vec![TabInfo {
                path: None, // Unsaved tab
                modified: true,
                cursor_position: (5, 10),
                scroll_offset: 50.0,
                view_mode: ViewMode::Raw,
                split_ratio: 0.5,
            }],
            ..Default::default()
        };

        let mut state = AppState::with_settings(settings);
        state.restore_tabs_from_settings();

        // Should fall back to creating an empty tab since unsaved tabs are skipped
        assert_eq!(state.tab_count(), 1);
        assert!(state.active_tab().unwrap().path.is_none());
    }

    #[test]
    fn test_restore_session_tabs_active_index_clamped() {
        // Active tab index should be clamped to valid range
        let settings = Settings {
            last_open_tabs: vec![], // No tabs to restore
            active_tab_index: 100,  // Invalid index
            ..Default::default()
        };

        let mut state = AppState::with_settings(settings);
        state.restore_tabs_from_settings();

        // Should create one empty tab and active_tab_index should be 0
        assert_eq!(state.tab_count(), 1);
        assert_eq!(state.active_tab_index(), 0);
    }

    #[test]
    fn test_restore_session_tabs_with_temp_file() {
        use std::io::Write;

        // Create a temporary file to test actual restoration
        let temp_dir = std::env::temp_dir();
        let temp_file = temp_dir.join("mdoxide_test_restore.md");
        let test_content = "# Test Restored Content\n\nThis is a test.";

        // Write the test file
        let mut file = std::fs::File::create(&temp_file).expect("Failed to create temp file");
        file.write_all(test_content.as_bytes())
            .expect("Failed to write temp file");
        drop(file);

        // Set up settings with this file (with Rendered view mode)
        let settings = Settings {
            last_open_tabs: vec![TabInfo {
                path: Some(temp_file.clone()),
                modified: false,
                cursor_position: (1, 5),
                scroll_offset: 25.0,
                view_mode: ViewMode::Rendered, // Test restoring view mode
                split_ratio: 0.5,
            }],
            active_tab_index: 0,
            ..Default::default()
        };

        let mut state = AppState::with_settings(settings);
        state.restore_tabs_from_settings();

        // Clean up temp file
        let _ = std::fs::remove_file(&temp_file);

        // Verify restoration
        assert_eq!(state.tab_count(), 1);
        let tab = state.active_tab().unwrap();
        assert_eq!(tab.path, Some(temp_file));
        assert_eq!(tab.content, test_content);
        assert_eq!(tab.cursor_position, (1, 5));
        assert_eq!(tab.scroll_offset, 25.0);
        assert_eq!(tab.view_mode, ViewMode::Rendered); // View mode restored
        assert!(!tab.is_modified());
    }

    #[test]
    fn test_restore_multiple_tabs_with_temp_files() {
        use std::io::Write;

        let temp_dir = std::env::temp_dir();
        let temp_file1 = temp_dir.join("mdoxide_test_restore1.md");
        let temp_file2 = temp_dir.join("mdoxide_test_restore2.md");

        // Write test files
        std::fs::File::create(&temp_file1)
            .unwrap()
            .write_all(b"# File 1")
            .unwrap();
        std::fs::File::create(&temp_file2)
            .unwrap()
            .write_all(b"# File 2")
            .unwrap();

        let settings = Settings {
            last_open_tabs: vec![
                TabInfo {
                    path: Some(temp_file1.clone()),
                    modified: false,
                    cursor_position: (0, 0),
                    scroll_offset: 0.0,
                    view_mode: ViewMode::Raw, // First tab in raw mode
                    split_ratio: 0.5,
                },
                TabInfo {
                    path: Some(temp_file2.clone()),
                    modified: false,
                    cursor_position: (0, 0),
                    scroll_offset: 0.0,
                    view_mode: ViewMode::Rendered, // Second tab in rendered mode
                    split_ratio: 0.5,
                },
            ],
            active_tab_index: 1, // Second tab active
            ..Default::default()
        };

        let mut state = AppState::with_settings(settings);
        state.restore_tabs_from_settings();

        // Clean up
        let _ = std::fs::remove_file(&temp_file1);
        let _ = std::fs::remove_file(&temp_file2);

        // Verify
        assert_eq!(state.tab_count(), 2);
        assert_eq!(state.active_tab_index(), 1);
        assert_eq!(state.tab(0).unwrap().content, "# File 1");
        assert_eq!(state.tab(0).unwrap().view_mode, ViewMode::Raw);
        assert_eq!(state.tab(1).unwrap().content, "# File 2");
        assert_eq!(state.tab(1).unwrap().view_mode, ViewMode::Rendered);
    }

    #[test]
    fn test_restore_partial_tabs_missing_file() {
        use std::io::Write;

        let temp_dir = std::env::temp_dir();
        let temp_file = temp_dir.join("mdoxide_test_restore_partial.md");

        // Write only one test file
        std::fs::File::create(&temp_file)
            .unwrap()
            .write_all(b"# Existing File")
            .unwrap();

        let settings = Settings {
            last_open_tabs: vec![
                TabInfo {
                    path: Some(PathBuf::from("/nonexistent/file.md")),
                    modified: false,
                    cursor_position: (0, 0),
                    scroll_offset: 0.0,
                    view_mode: ViewMode::Raw,
                    split_ratio: 0.5,
                },
                TabInfo {
                    path: Some(temp_file.clone()),
                    modified: false,
                    cursor_position: (0, 0),
                    scroll_offset: 0.0,
                    view_mode: ViewMode::Rendered,
                    split_ratio: 0.5,
                },
            ],
            active_tab_index: 1,
            ..Default::default()
        };

        let mut state = AppState::with_settings(settings);
        state.restore_tabs_from_settings();

        // Clean up
        let _ = std::fs::remove_file(&temp_file);

        // Only the existing file should be restored
        assert_eq!(state.tab_count(), 1);
        assert_eq!(state.active_tab_index(), 0); // Clamped since only 1 tab
        assert_eq!(state.active_tab().unwrap().content, "# Existing File");
        assert_eq!(state.active_tab().unwrap().view_mode, ViewMode::Rendered);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Open File with Focus Control Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_open_file_restores_saved_view_mode() {
        use std::io::Write;

        let temp_dir = std::env::temp_dir();
        let temp_file = temp_dir.join("mdoxide_test_open_view_mode.md");
        std::fs::File::create(&temp_file)
            .unwrap()
            .write_all(b"# Test")
            .unwrap();

        let settings = Settings {
            last_open_tabs: vec![TabInfo {
                path: Some(temp_file.clone()),
                view_mode: ViewMode::Split,
                split_ratio: 0.65,
                ..TabInfo::default()
            }],
            ..Default::default()
        };

        let mut state = AppState::with_settings(settings);
        state
            .open_file_with_focus(temp_file.clone(), true, None)
            .unwrap();
        let tab = state.active_tab().unwrap();
        assert_eq!(tab.view_mode, ViewMode::Split);
        assert_eq!(tab.split_ratio, 0.65);

        let _ = std::fs::remove_file(&temp_file);
    }

    #[test]
    fn test_close_tab_persists_view_mode_for_reopen() {
        use std::io::Write;

        let temp_dir = std::env::temp_dir();
        let temp_file = temp_dir.join("mdoxide_test_close_view_mode.md");
        std::fs::File::create(&temp_file)
            .unwrap()
            .write_all(b"# Test")
            .unwrap();

        let mut state = AppState::with_settings(Settings::default());
        state
            .open_file_with_focus(temp_file.clone(), true, None)
            .unwrap();
        state.active_tab_mut().unwrap().view_mode = ViewMode::Split;
        state.active_tab_mut().unwrap().split_ratio = 0.7;
        state.force_close_tab(0);

        state
            .open_file_with_focus(temp_file.clone(), true, None)
            .unwrap();
        let tab = state.active_tab().unwrap();
        assert_eq!(tab.view_mode, ViewMode::Split);
        assert_eq!(tab.split_ratio, 0.7);

        let _ = std::fs::remove_file(&temp_file);
    }

    #[test]
    fn test_open_file_with_focus_true() {
        use std::io::Write;

        let temp_dir = std::env::temp_dir();
        let temp_file = temp_dir.join("mdoxide_test_open_focus_true.md");
        std::fs::File::create(&temp_file)
            .unwrap()
            .write_all(b"# Test Content")
            .unwrap();

        let mut state = AppState::with_settings(Settings::default());
        let initial_tab_count = state.tab_count();

        // Open with focus=true
        let result = state.open_file_with_focus(temp_file.clone(), true, None);

        // Clean up
        let _ = std::fs::remove_file(&temp_file);

        assert!(result.is_ok());
        let new_index = result.unwrap();
        assert_eq!(state.tab_count(), initial_tab_count + 1);
        assert_eq!(state.active_tab_index(), new_index); // Should be focused
        assert_eq!(state.active_tab().unwrap().content, "# Test Content");
    }

    #[test]
    fn test_open_file_with_focus_false() {
        use std::io::Write;

        let temp_dir = std::env::temp_dir();
        let temp_file = temp_dir.join("mdoxide_test_open_focus_false.md");
        std::fs::File::create(&temp_file)
            .unwrap()
            .write_all(b"# Background File")
            .unwrap();

        let mut state = AppState::with_settings(Settings::default());
        let initial_active_index = state.active_tab_index();
        let initial_tab_count = state.tab_count();

        // Open with focus=false
        let result = state.open_file_with_focus(temp_file.clone(), false, None);

        // Clean up
        let _ = std::fs::remove_file(&temp_file);

        assert!(result.is_ok());
        let new_index = result.unwrap();
        assert_eq!(state.tab_count(), initial_tab_count + 1);
        // Active tab should NOT have changed
        assert_eq!(state.active_tab_index(), initial_active_index);
        // But the file should be in a new tab
        assert_eq!(state.tab(new_index).unwrap().content, "# Background File");
    }

    #[test]
    fn test_open_file_already_open_with_focus() {
        use std::io::Write;

        let temp_dir = std::env::temp_dir();
        let temp_file = temp_dir.join("mdoxide_test_already_open.md");
        std::fs::File::create(&temp_file)
            .unwrap()
            .write_all(b"# Already Open")
            .unwrap();

        let mut state = AppState::with_settings(Settings::default());

        // Open the file first
        let first_result = state.open_file_with_focus(temp_file.clone(), true, None);
        assert!(first_result.is_ok());
        let first_index = first_result.unwrap();

        // Create another tab to change active tab
        state.new_tab();
        assert_ne!(state.active_tab_index(), first_index);

        // Open the same file again with focus=true
        let second_result = state.open_file_with_focus(temp_file.clone(), true, None);

        // Clean up
        let _ = std::fs::remove_file(&temp_file);

        assert!(second_result.is_ok());
        let second_index = second_result.unwrap();
        // Should return the same index
        assert_eq!(first_index, second_index);
        // Should have switched focus to the existing tab
        assert_eq!(state.active_tab_index(), first_index);
    }

    #[test]
    fn test_open_file_already_open_without_focus() {
        use std::io::Write;

        let temp_dir = std::env::temp_dir();
        let temp_file = temp_dir.join("mdoxide_test_already_open_no_focus.md");
        std::fs::File::create(&temp_file)
            .unwrap()
            .write_all(b"# Already Open No Focus")
            .unwrap();

        let mut state = AppState::with_settings(Settings::default());

        // Open the file first
        let first_result = state.open_file_with_focus(temp_file.clone(), true, None);
        assert!(first_result.is_ok());
        let first_index = first_result.unwrap();

        // Create another tab to change active tab
        state.new_tab();
        let new_tab_index = state.active_tab_index();
        assert_ne!(new_tab_index, first_index);

        // Open the same file again with focus=false
        let second_result = state.open_file_with_focus(temp_file.clone(), false, None);

        // Clean up
        let _ = std::fs::remove_file(&temp_file);

        assert!(second_result.is_ok());
        let second_index = second_result.unwrap();
        // Should return the same index
        assert_eq!(first_index, second_index);
        // Should NOT have switched focus
        assert_eq!(state.active_tab_index(), new_tab_index);
    }

    #[test]
    fn test_open_file_updates_recent_files() {
        use std::io::Write;

        let temp_dir = std::env::temp_dir();
        let temp_file = temp_dir.join("mdoxide_test_recent_update.md");
        std::fs::File::create(&temp_file)
            .unwrap()
            .write_all(b"# Recent Test")
            .unwrap();

        let mut state = AppState::with_settings(Settings::default());
        assert!(state.settings.recent_files.is_empty());

        // Open file (either focus mode should update recent files)
        let result = state.open_file_with_focus(temp_file.clone(), false, None);

        // Clean up
        let _ = std::fs::remove_file(&temp_file);

        assert!(result.is_ok());
        // Recent files should now contain the opened file
        assert!(!state.settings.recent_files.is_empty());
        assert_eq!(state.settings.recent_files[0], temp_file);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Backlink Index Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_normalize_filename() {
        assert_eq!(normalize_filename("MyNote"), "mynote");
        assert_eq!(normalize_filename("MyNote.md"), "mynote");
        assert_eq!(normalize_filename("MyNote.markdown"), "mynote");
        assert_eq!(normalize_filename("  spaces  "), "spaces");
        assert_eq!(normalize_filename("UPPER.MD"), "upper");
    }

    #[test]
    fn test_extract_wikilinks_from_content() {
        let content = "Check [[note-a]] and [[note-b|Display Text]] for details.";
        let links = extract_links_from_content(content);
        assert_eq!(links.len(), 2);
        assert_eq!(links[0], "note-a");
        assert_eq!(links[1], "note-b");
    }

    #[test]
    fn test_extract_standard_links_from_content() {
        let content = "See [link](other.md) and [another](path/to/file.md) here.";
        let links = extract_links_from_content(content);
        assert_eq!(links.len(), 2);
        assert_eq!(links[0], "other.md");
        assert_eq!(links[1], "file.md");
    }

    #[test]
    fn test_extract_links_ignores_urls() {
        let content = "Visit [link](https://example.com) and [local](note.md).";
        let links = extract_links_from_content(content);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0], "note.md");
    }

    #[test]
    fn test_extract_links_ignores_anchors() {
        let content = "Jump to [section](#heading) and [file](doc.md).";
        let links = extract_links_from_content(content);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0], "doc.md");
    }

    #[test]
    fn test_extract_mixed_links() {
        let content = "[[wiki-link]] and [text](local.md) and [[another|display]]";
        let links = extract_links_from_content(content);
        assert_eq!(links.len(), 3);
        assert!(links.contains(&"wiki-link".to_string()));
        assert!(links.contains(&"local.md".to_string()));
        assert!(links.contains(&"another".to_string()));
    }

    #[test]
    fn test_extract_unclosed_wikilink() {
        let content = "This [[unclosed stays as text";
        let links = extract_links_from_content(content);
        assert!(links.is_empty());
    }

    #[test]
    fn test_extract_empty_wikilink() {
        let content = "Empty [[]] wikilink";
        let links = extract_links_from_content(content);
        assert!(links.is_empty());
    }

    #[test]
    fn test_backlink_index_get_and_build() {
        use std::io::Write;

        let temp_dir = std::env::temp_dir().join("mdoxide_backlink_test");
        let _ = std::fs::create_dir_all(&temp_dir);

        // Create test files
        let file_a = temp_dir.join("note-a.md");
        let file_b = temp_dir.join("note-b.md");
        let file_c = temp_dir.join("note-c.md");

        std::fs::File::create(&file_a)
            .unwrap()
            .write_all(b"# Note A\nLinks to [[note-b]] here.")
            .unwrap();
        std::fs::File::create(&file_b)
            .unwrap()
            .write_all(b"# Note B\nStandalone note.")
            .unwrap();
        std::fs::File::create(&file_c)
            .unwrap()
            .write_all(b"# Note C\nAlso links to [[note-b]] and [text](note-a.md).")
            .unwrap();

        let files = vec![file_a.clone(), file_b.clone(), file_c.clone()];

        let mut index = BacklinkIndex::new();
        index.build_from_files(&files);

        assert!(index.is_built);
        assert_eq!(index.file_count, 3);

        // note-b should have 2 backlinks (from note-a and note-c)
        let backlinks_b = index.get_backlinks("note-b");
        assert_eq!(backlinks_b.len(), 2);

        // note-a should have 1 backlink (from note-c via standard link)
        let backlinks_a = index.get_backlinks("note-a");
        assert_eq!(backlinks_a.len(), 1);
        assert_eq!(backlinks_a[0].source_path, file_c);

        // note-c should have 0 backlinks
        let backlinks_c = index.get_backlinks("note-c");
        assert!(backlinks_c.is_empty());

        // Clean up
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_backlink_index_update_file() {
        use std::io::Write;

        let temp_dir = std::env::temp_dir().join("mdoxide_backlink_update_test");
        let _ = std::fs::create_dir_all(&temp_dir);

        let file_a = temp_dir.join("note-a.md");
        let file_b = temp_dir.join("note-b.md");

        std::fs::File::create(&file_a)
            .unwrap()
            .write_all(b"# Note A\nLinks to [[note-b]].")
            .unwrap();
        std::fs::File::create(&file_b)
            .unwrap()
            .write_all(b"# Note B")
            .unwrap();

        let files = vec![file_a.clone(), file_b.clone()];

        let mut index = BacklinkIndex::new();
        index.build_from_files(&files);

        assert_eq!(index.get_backlinks("note-b").len(), 1);

        // Update file_a to remove the link
        std::fs::File::create(&file_a)
            .unwrap()
            .write_all(b"# Note A\nNo more links.")
            .unwrap();

        index.update_file(&file_a);

        // note-b should now have 0 backlinks
        assert_eq!(index.get_backlinks("note-b").len(), 0);

        // Clean up
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_backlink_scan_on_demand() {
        use std::io::Write;

        let temp_dir = std::env::temp_dir().join("mdoxide_backlink_ondemand_test");
        let _ = std::fs::create_dir_all(&temp_dir);

        let file_a = temp_dir.join("note-a.md");
        let file_b = temp_dir.join("note-b.md");
        let file_c = temp_dir.join("note-c.md");

        std::fs::File::create(&file_a)
            .unwrap()
            .write_all(b"# Note A\nLinks to [[note-c]].")
            .unwrap();
        std::fs::File::create(&file_b)
            .unwrap()
            .write_all(b"# Note B\nAlso links to [[note-c|See C]].")
            .unwrap();
        std::fs::File::create(&file_c)
            .unwrap()
            .write_all(b"# Note C\nTarget file.")
            .unwrap();

        let files = vec![file_a.clone(), file_b.clone(), file_c.clone()];

        let backlinks = BacklinkIndex::scan_on_demand("note-c", &files, Some(&file_c));
        assert_eq!(backlinks.len(), 2);

        // Clean up
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
    #[test]
    fn test_replace_from_disk_updates_anchor_and_revision() {
        let mut tab = Tab::new(1);
        let before = tab.content_version();
        tab.replace_from_disk(b"hello external".to_vec());
        assert_eq!(tab.content, "hello external");
        assert!(!tab.is_modified());
        assert!(tab.content_version() > before);
    }

    #[test]
    fn test_replace_from_disk_utf8_bom() {
        let mut tab = Tab::new(2);
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("bom text".as_bytes());
        tab.replace_from_disk(bytes);
        assert_eq!(tab.content, "bom text");
        assert!(tab.had_bom);
        assert_eq!(tab.current_encoding, "UTF-8");
    }

    #[test]
    fn test_replace_from_disk_equal_length_large_file() {
        let mut tab = Tab::new(3);
        let a = "a".repeat(crate::config::DOCUMENT_LARGE_BYTES + 32);
        tab.replace_from_disk(a.into_bytes());
        assert!(tab.is_large_file());
        let b = "b".repeat(crate::config::DOCUMENT_LARGE_BYTES + 32);
        tab.replace_from_disk(b.clone().into_bytes());
        assert_eq!(tab.content, b);
        assert!(!tab.is_modified());
    }

    #[test]
    fn test_line_ending_detection_and_document_storage() {
        assert_eq!(LineEnding::detect("a\nb\n"), LineEnding::Lf);
        assert_eq!(LineEnding::detect("a\r\nb\r\n"), LineEnding::CrLf);
        assert_eq!(LineEnding::detect("a\rb\r"), LineEnding::Cr);

        let tab = Tab::with_file(
            0,
            PathBuf::from("/tmp/crlf.md"),
            "line one\r\nline two\r\n".to_string(),
        );
        assert_eq!(tab.line_ending, LineEnding::CrLf);
        assert_eq!(tab.line_ending.as_str(), "\r\n");
    }

    #[test]
    fn test_lossy_encoding_save_is_refused() {
        let mut tab = Tab::new(0);
        tab.replace_content_from_recovery("emoji 🎉 and ü".to_string());
        tab.set_save_encoding("windows-1252");
        assert!(tab.encode_content().is_err());

        tab.set_save_encoding("UTF-8");
        assert!(tab.encode_content().is_ok());
    }

    #[test]
    fn test_apply_encoding_change_by_tab_id() {
        let mut state = AppState::with_settings(Settings::default());
        let tab_id = state.active_tab().unwrap().id;
        assert!(state.apply_encoding_change(tab_id, "UTF-8").is_ok());
        assert_eq!(state.active_tab().unwrap().current_encoding, "UTF-8");
        assert!(state.apply_encoding_change(usize::MAX, "UTF-8").is_err());
    }

    #[test]
    fn test_restore_failure_keeps_existing_tabs() {
        let mut state = AppState::with_settings(Settings::default());
        let existing_id = state.active_tab().unwrap().id;

        let mut session = crate::config::SessionState::default();
        session.tabs.push(crate::config::SessionTabState {
            tab_id: 99,
            path: Some(PathBuf::from("/nonexistent/mdoxide/restore.md")),
            ..Default::default()
        });
        let result = crate::config::SessionRestoreResult {
            session: Some(session),
            is_crash_recovery: false,
            recovered_content: std::collections::HashMap::new(),
            conflicted_tabs: Vec::new(),
            missing_file_tabs: Vec::new(),
        };

        assert!(!state.restore_from_session_result(&result));
        assert_eq!(state.tab_count(), 1);
        assert_eq!(state.active_tab().unwrap().id, existing_id);
    }

    #[test]
    fn test_save_rejects_preview_and_loading_tabs() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("doc.md");
        std::fs::write(&path, b"original").unwrap();

        let mut state = AppState::with_settings(Settings::default());
        let tab = state.active_tab_mut().unwrap();
        tab.kind = TabKind::ImageViewer(ImageViewerState::default());
        tab.set_path(path.clone());
        assert!(!tab.can_save());
        assert!(state.save_active_tab().is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"original");

        let other = dir.path().join("other.md");
        state.active_tab_mut().unwrap().tab_content = TabContent::Ready;
        assert!(state.save_active_tab_as(other.clone()).is_err());
        assert!(!other.exists());

        let tab = state.active_tab_mut().unwrap();
        tab.kind = TabKind::PdfViewer(PdfViewerState::default());
        assert!(!tab.can_save());
        assert!(state.save_active_tab().is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"original");

        let tab = state.active_tab_mut().unwrap();
        tab.kind = TabKind::Document;
        tab.tab_content = TabContent::Loading(LoadingProgress {
            path: path.clone(),
            bytes_loaded: 0,
            total_size: 8,
        });
        assert!(!tab.can_save());
        assert!(state.save_active_tab().is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"original");

        let tab = state.active_tab_mut().unwrap();
        tab.tab_content = TabContent::Error("load failed".into());
        assert!(!tab.can_save());
        assert!(state.save_active_tab().is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"original");

        let tab = state.active_tab_mut().unwrap();
        tab.tab_content = TabContent::Ready;
        tab.replace_content_from_recovery("saved".to_string());
        assert!(tab.can_save());
        state.save_active_tab().unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "saved");
    }

    #[test]
    fn test_save_detects_external_change_and_force_overwrites() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("doc.md");
        std::fs::write(&path, b"disk v1").unwrap();

        let mut state = AppState::with_settings(Settings::default());
        let id = state.active_tab().unwrap().id;
        let tab = state.active_tab_mut().unwrap();
        *tab = Tab::with_file_bytes(id, path.clone(), b"disk v1".to_vec());
        tab.set_content("local edit".to_string());

        std::fs::write(&path, b"disk v2").unwrap();
        assert!(matches!(
            state.save_active_tab(),
            Err(crate::error::Error::ExternalChangeConflict { .. })
        ));
        assert_eq!(std::fs::read(&path).unwrap(), b"disk v2");

        state.save_active_tab_with_force(true).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "local edit");
        // Baseline was updated by the forced save.
        std::fs::write(&path, b"disk v3").unwrap();
        assert!(matches!(
            state.save_active_tab(),
            Err(crate::error::Error::ExternalChangeConflict { .. })
        ));
    }

    #[test]
    fn test_batch_save_records_conflict() {
        let dir = tempfile::TempDir::new().unwrap();
        let p1 = dir.path().join("a.md");
        let p2 = dir.path().join("b.md");
        std::fs::write(&p1, b"a1").unwrap();
        std::fs::write(&p2, b"b1").unwrap();

        let mut state = AppState::with_settings(Settings::default());
        let id0 = state.active_tab().unwrap().id;
        {
            let tab = state.active_tab_mut().unwrap();
            *tab = Tab::with_file_bytes(id0, p1.clone(), b"a1".to_vec());
            tab.set_content("a-local".to_string());
        }
        let id1 = state.next_tab_id;
        let mut second = Tab::with_file_bytes(id1, p2.clone(), b"b1".to_vec());
        second.set_content("b-local".to_string());
        state.next_tab_id += 1;
        state.tabs.push(second);

        std::fs::write(&p1, b"a2").unwrap();
        assert!(!state.save_all_modified_path_tabs());
        assert!(state.ui.show_external_conflict_dialog);
        let conflict = state
            .ui
            .external_conflict
            .clone()
            .expect("recorded conflict");
        assert_eq!(conflict.tab_id, id0);
        assert_eq!(std::fs::read(&p1).unwrap(), b"a2");
        assert_eq!(std::fs::read(&p2).unwrap(), b"b-local");
    }

    #[test]
    fn test_encoding_change_resets_undo_history() {
        let mut tab = Tab::new(1);
        tab.seed_for_encoding_test(vec![b'a', 0, b'b', 0, b'c', 0], "old");
        tab.set_content("长文本内容".to_string());
        assert!(tab.can_undo());

        // Save-encoding-only change must preserve history.
        tab.set_save_encoding("utf-16le");
        assert!(tab.can_undo());

        // Re-decoding replaces text; old character offsets must not be replayed.
        tab.set_encoding("utf-16le").unwrap();
        assert_eq!(tab.content, "abc");
        assert!(!tab.can_undo());
        assert!(!tab.can_redo());
        tab.set_content("abc new".to_string());
        assert!(tab.undo().is_some());
        assert_eq!(tab.content, "abc");
    }

    #[test]
    fn test_replace_transaction_is_undoable() {
        let mut tab = Tab::new(1);
        tab.set_content("hello world hello".to_string());
        tab.break_undo_group();

        let mut find = FindState::default();
        find.search_term = "hello".to_string();
        find.case_sensitive = true;
        let count = find.find_matches_for(tab.id, tab.content_version(), &tab.content);
        assert_eq!(count, 2);
        let replaced = find.replace_current(&tab.content).unwrap();

        tab.break_undo_group();
        tab.set_content(replaced);
        assert_eq!(tab.content, " world hello");
        assert!(tab.undo().is_some());
        assert_eq!(tab.content, "hello world hello");
        assert!(tab.redo().is_some());
        assert_eq!(tab.content, " world hello");
    }
}
