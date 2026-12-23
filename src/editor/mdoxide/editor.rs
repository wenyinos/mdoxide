//! MDOxideEditor - Custom text editor widget for MDOxide.
//!
//! This module provides `MDOxideEditor`, a custom egui widget that integrates:
//! - `TextBuffer` for rope-based text storage
//! - `ViewState` for viewport tracking and virtual scrolling
//! - `LineCache` for efficient galley caching
//!
//! # Phase 1 Scope
//! - Basic text rendering with virtual scrolling
//! - Line number gutter
//! - Simple cursor (no selection yet)
//! - Keyboard input for text editing
//!
//! # Example
//! ```rust,ignore
//! use crate::editor::MDOxideEditor;
//!
//! let mut editor = MDOxideEditor::from_string("Hello, World!\nLine 2");
//!
//! // In your egui update loop:
//! egui::CentralPanel::default().show(ctx, |ui| {
//!     editor.ui(ctx, ui);
//! });
//! ```

use std::sync::Arc;

use egui::{Color32, Context, EventFilter, FontId, Response, Sense, Stroke, Ui, Vec2};

use super::buffer::TextBuffer;
use super::cursor::{Cursor, Selection};
use super::grapheme;
use super::input::{InputHandler, InputResult};
use super::line_cache::LineCache;
use super::rendering::{cursor as cursor_render, gutter, text as text_render};
use super::view::ViewState;

// Import syntax highlighting, font utilities, fold state, and nav buttons
use crate::config::EditorFont;
use crate::fonts;
use crate::state::{FoldState, LineEnding};
use crate::ui::{render_nav_buttons, NavAction};
use rust_i18n::t;

/// Default font size for the editor.
const DEFAULT_FONT_SIZE: f32 = 15.0;

/// Fixed line height for Phase 1 rendering.
/// This provides consistent vertical spacing regardless of font metrics.
const FIXED_LINE_HEIGHT: f32 = 24.0;

/// A search match with pre-computed metadata for efficient rendering.
///
/// Pre-computing the line number avoids O(n) string iteration on every frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchMatch {
    /// Start byte position in the buffer.
    pub start_byte: usize,
    /// End byte position in the buffer.
    pub end_byte: usize,
    /// Pre-computed line number (0-indexed) for efficient scroll-to-match.
    pub line: usize,
}

/// Custom text editor widget integrating Phase 1 modules.
///
/// `MDOxideEditor` provides a high-performance text editing widget with:
/// - Rope-based text storage for O(log n) operations
/// - Virtual scrolling (only renders visible lines)
/// - Galley caching to avoid expensive text layout every frame
/// - Operation-based undo/redo history
/// - Text selection with shift+arrow, click-drag, double/triple click
/// - Clipboard operations (Ctrl+A/C/X/V)
/// - Optional word wrap support
/// - Syntax highlighting for source code files
///
/// # Thread Safety
/// This struct is not thread-safe and should only be used from the UI thread.
#[derive(Debug, Clone)]
pub struct MDOxideEditor {
    /// The text content.
    pub(crate) buffer: TextBuffer,
    /// Dominant line ending used when inserting newlines.
    pub(crate) line_ending: LineEnding,
    /// Indent width in spaces (or tab stop when `use_spaces_for_tab` is false).
    pub(crate) tab_size: usize,
    /// Whether Tab inserts spaces instead of a hard tab.
    pub(crate) use_spaces_for_tab: bool,
    /// Linux middle-click primary-selection paste.
    pub(crate) middle_click_paste_enabled: bool,
    /// Last primary selection text published from this editor.
    pub(super) primary_last_published: Option<String>,
    /// Last primary selection character range `(start, end)` published or checked.
    pub(super) primary_last_range: Option<(usize, usize)>,
    /// Buffer content version when primary selection was last published.
    pub(super) primary_last_content_version: u64,
    /// When the last primary selection publish was attempted.
    pub(super) primary_last_publish: Option<std::time::Instant>,
    /// Viewport state for virtual scrolling.
    pub(crate) view: ViewState,
    /// Galley cache for efficient rendering.
    pub(crate) line_cache: LineCache,
    // ─────────────────────────────────────────────────────────────────────────
    // Multi-Cursor Support (Phase 3)
    // ─────────────────────────────────────────────────────────────────────────
    /// All active selections (sorted by anchor position, non-overlapping).
    /// Each selection includes cursor position as `selection.head`.
    /// A single cursor is represented as a Vec with one collapsed Selection.
    pub(crate) selections: Vec<Selection>,
    /// Index of the primary selection (for status bar display, scroll anchoring).
    pub(crate) primary_selection_index: usize,
    /// Font size for rendering.
    pub(crate) font_size: f32,
    /// Font family for rendering (from Settings).
    pub(crate) font_family: EditorFont,
    /// Whether content has changed since last render.
    pub(crate) content_dirty: bool,
    /// Accumulated dirty line range since last render.
    /// `Some((start, end))` where both are 0-indexed line numbers (inclusive).
    /// Grows via [`extend_dirty_range`] and is consumed on the next frame.
    dirty_range: Option<(usize, usize)>,
    /// Whether word wrap is enabled.
    pub(crate) wrap_enabled: bool,
    /// Maximum wrap width in pixels (when set, text wraps at this width or available width, whichever is smaller).
    pub(crate) max_wrap_width: Option<f32>,
    /// Preferred column for vertical cursor movement (preserved when moving up/down).
    pub(crate) preferred_column: Option<usize>,
    /// Last click time for double/triple click detection.
    pub(crate) last_click_time: Option<std::time::Instant>,
    /// Click count for double/triple click (1, 2, or 3).
    pub(crate) click_count: u8,
    /// Position of last click for multi-click detection.
    pub(crate) last_click_pos: Option<Cursor>,
    /// Position where mouse button was pressed (for accurate drag anchor).
    pub(crate) drag_start_cursor: Option<Cursor>,
    // ─────────────────────────────────────────────────────────────────────────
    // Syntax Highlighting (Phase 2)
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether syntax highlighting is enabled.
    pub(crate) syntax_enabled: bool,
    /// Language identifier for syntax highlighting (e.g., "rust", "python").
    pub(crate) syntax_language: Option<String>,
    /// Whether to use dark mode syntax theme.
    pub(crate) syntax_dark_mode: bool,
    /// Syntax theme name (e.g., "Dracula", "Nord"). None = use dark/light mode default.
    pub(crate) syntax_theme_name: Option<String>,
    /// Cached hash of the current syntax theme (for cache invalidation).
    pub(crate) syntax_theme_hash: u64,
    // ─────────────────────────────────────────────────────────────────────────
    // Search Highlights (Phase 2)
    // ─────────────────────────────────────────────────────────────────────────
    /// Search match positions with pre-computed line numbers.
    /// All matches are stored, but only up to MAX_DISPLAYED_MATCHES are rendered.
    pub(crate) search_matches: Vec<SearchMatch>,
    /// Index of the current/focused search match (for distinct highlighting).
    pub(crate) current_search_match: usize,
    /// Whether to scroll to the current search match on next render.
    pub(crate) scroll_to_search_match: bool,
    // ─────────────────────────────────────────────────────────────────────────
    // Bracket Matching (Phase 2)
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether bracket matching is enabled.
    pub(crate) bracket_matching_enabled: bool,
    /// Colors for bracket matching (bg_color, border_color). None = use theme defaults.
    pub(crate) bracket_colors: Option<(Color32, Color32)>,
    // ─────────────────────────────────────────────────────────────────────────
    // LSP Diagnostics
    // ─────────────────────────────────────────────────────────────────────────
    /// Diagnostics for the current file (set by the app layer each frame).
    pub(crate) diagnostics: Vec<crate::lsp::state::DiagnosticEntry>,
    // ─────────────────────────────────────────────────────────────────────────
    // IME/CJK Support (Phase 3)
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether IME is currently enabled/active.
    pub(crate) ime_enabled: bool,
    /// Current IME preedit (composition) text. None when no composition is active.
    pub(crate) ime_preedit: Option<String>,
    /// Cursor range saved when IME was enabled, used to restore state on commit.
    pub(crate) ime_cursor_range: Option<Selection>,
    /// Text committed via IME that may need CJK font loading.
    /// Cleared after being checked by the caller.
    pub(crate) ime_committed_text: Option<String>,
    /// Last font generation seen - used to invalidate cache when fonts change.
    pub(crate) last_font_generation: u64,
    /// Last zoom factor seen - used to invalidate cache when Ctrl+scroll zoom changes.
    /// Cached galleys are tied to pixels_per_point; stale galleys render as garbled text.
    pub(crate) last_zoom_factor: f32,
    // ─────────────────────────────────────────────────────────────────────────
    // Cursor Blink
    // ─────────────────────────────────────────────────────────────────────────
    /// Instant when cursor visibility was last toggled.
    pub(crate) cursor_blink_instant: std::time::Instant,
    /// Whether the cursor is currently visible (toggles for blink effect).
    pub(crate) cursor_visible: bool,
    // ─────────────────────────────────────────────────────────────────────────
    // Code Folding (Phase 3)
    // ─────────────────────────────────────────────────────────────────────────
    /// Fold state for collapsing/expanding regions of code.
    pub(crate) fold_state: FoldState,
    /// Whether to show fold indicators in the gutter.
    pub(crate) show_fold_indicators: bool,
    /// Line where fold was toggled this frame (for returning to caller).
    pub(crate) fold_toggle_line: Option<usize>,
    // ─────────────────────────────────────────────────────────────────────────
    // Gutter Display (Phase 3)
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether to show line numbers in the gutter.
    pub(crate) show_line_numbers: bool,
    // ─────────────────────────────────────────────────────────────────────────
    // Content Centering (Reading Column)
    // ─────────────────────────────────────────────────────────────────────────
    /// Horizontal offset for centering content (used in Zen Mode).
    /// When non-zero, the gutter and text are rendered with this horizontal offset,
    /// centering the reading column.
    pub(crate) content_offset_x: f32,
    // ─────────────────────────────────────────────────────────────────────────
    // Auto-Close Brackets
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether auto-close brackets is enabled (e.g., typing '(' inserts '()').
    pub(crate) auto_close_brackets: bool,
    // ─────────────────────────────────────────────────────────────────────────
    // Vim Mode
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether Vim modal editing is enabled.
    pub(crate) vim_mode_enabled: bool,
    /// Persistent Vim editing state (mode, yank register, pending operator).
    pub(crate) vim_state: super::vim::VimState,
}

impl Default for MDOxideEditor {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(dead_code)] // MDOxideEditor public API surface (widgets, tests, future crate extraction)
impl MDOxideEditor {
    /// Creates a new empty editor.
    ///
    /// # Example
    /// ```rust,ignore
    /// let editor = MDOxideEditor::new();
    /// assert!(editor.is_empty());
    /// ```
    #[must_use]
    pub fn new() -> Self {
        Self {
            buffer: TextBuffer::new(),
            line_ending: LineEnding::Lf,
            tab_size: 4,
            use_spaces_for_tab: true,
            middle_click_paste_enabled: true,
            primary_last_published: None,
            primary_last_range: None,
            primary_last_content_version: 0,
            primary_last_publish: None,
            view: ViewState::new(),
            line_cache: LineCache::new(),
            // Multi-cursor: start with single cursor at position 0
            selections: vec![Selection::start()],
            primary_selection_index: 0,
            font_size: DEFAULT_FONT_SIZE,
            font_family: EditorFont::default(),
            content_dirty: false,
            dirty_range: None,
            wrap_enabled: false,
            max_wrap_width: None,
            preferred_column: None,
            last_click_time: None,
            click_count: 0,
            last_click_pos: None,
            drag_start_cursor: None,
            // Syntax highlighting defaults
            syntax_enabled: false,
            syntax_language: None,
            syntax_dark_mode: true,
            syntax_theme_name: None,
            syntax_theme_hash: 0,
            // Search highlight defaults
            search_matches: Vec::new(),
            current_search_match: 0,
            scroll_to_search_match: false,
            // Bracket matching defaults
            bracket_matching_enabled: false,
            bracket_colors: None,
            diagnostics: Vec::new(),
            // IME defaults
            ime_enabled: false,
            ime_preedit: None,
            ime_cursor_range: None,
            ime_committed_text: None,
            // Font tracking
            last_font_generation: fonts::font_generation(),
            last_zoom_factor: 1.0,
            // Cursor blink defaults
            cursor_blink_instant: std::time::Instant::now(),
            cursor_visible: true,
            // Code folding defaults
            fold_state: FoldState::new(),
            show_fold_indicators: true,
            fold_toggle_line: None,
            // Gutter display defaults
            show_line_numbers: true,
            // Content centering (Zen Mode)
            content_offset_x: 0.0,
            // Auto-close brackets (default off, configured via EditorWidget)
            auto_close_brackets: false,
            // Vim mode (default off, configured via EditorWidget)
            vim_mode_enabled: false,
            vim_state: super::vim::VimState::new(),
        }
    }

    /// Creates an editor with initial content.
    ///
    /// # Arguments
    /// * `content` - The initial text content
    ///
    /// # Example
    /// ```rust,ignore
    /// let editor = MDOxideEditor::from_string("Hello\nWorld");
    /// assert_eq!(editor.line_count(), 2);
    /// ```
    #[must_use]
    pub fn from_string(content: &str) -> Self {
        Self {
            buffer: TextBuffer::from_string(content),
            line_ending: LineEnding::detect(content),
            tab_size: 4,
            use_spaces_for_tab: true,
            middle_click_paste_enabled: true,
            primary_last_published: None,
            primary_last_range: None,
            primary_last_content_version: 0,
            primary_last_publish: None,
            view: ViewState::new(),
            line_cache: LineCache::new(),
            // Multi-cursor: start with single cursor at position 0
            selections: vec![Selection::start()],
            primary_selection_index: 0,
            font_size: DEFAULT_FONT_SIZE,
            font_family: EditorFont::default(),
            content_dirty: true, // Mark dirty to ensure initial cache population
            dirty_range: None,
            wrap_enabled: false,
            max_wrap_width: None,
            preferred_column: None,
            last_click_time: None,
            click_count: 0,
            last_click_pos: None,
            drag_start_cursor: None,
            // Syntax highlighting defaults
            syntax_enabled: false,
            syntax_language: None,
            syntax_dark_mode: true,
            syntax_theme_name: None,
            syntax_theme_hash: 0,
            // Search highlight defaults
            search_matches: Vec::new(),
            current_search_match: 0,
            scroll_to_search_match: false,
            // Bracket matching defaults
            bracket_matching_enabled: false,
            bracket_colors: None,
            diagnostics: Vec::new(),
            // IME defaults
            ime_enabled: false,
            ime_preedit: None,
            ime_cursor_range: None,
            ime_committed_text: None,
            // Font tracking
            last_font_generation: fonts::font_generation(),
            last_zoom_factor: 1.0,
            // Cursor blink defaults
            cursor_blink_instant: std::time::Instant::now(),
            cursor_visible: true,
            // Code folding defaults
            fold_state: FoldState::new(),
            show_fold_indicators: true,
            fold_toggle_line: None,
            // Gutter display defaults
            show_line_numbers: true,
            // Content centering (Zen Mode)
            content_offset_x: 0.0,
            // Auto-close brackets (default off, configured via EditorWidget)
            auto_close_brackets: false,
            // Vim mode (default off, configured via EditorWidget)
            vim_mode_enabled: false,
            vim_state: super::vim::VimState::new(),
        }
    }

    /// Replace the buffer content while preserving editor state (view, syntax, etc.).
    ///
    /// This is used when external changes (e.g., WYSIWYG editing, file reload) modify
    /// tab.content and the MDOxideEditor needs to be updated without full recreation.
    /// Unlike `from_string()`, this preserves:
    /// - ViewState (scroll position, viewport)
    /// - Syntax highlighting configuration
    /// - Font settings
    /// - Fold state configuration (folds are cleared since content changed)
    /// - Search state
    ///
    /// The cursor is clamped to valid bounds after content replacement.
    pub fn set_content(&mut self, content: &str) {
        self.line_ending = LineEnding::detect(content);
        self.buffer = TextBuffer::from_string(content);
        self.line_cache.invalidate();
        self.content_dirty = true;
        self.fold_state = FoldState::new();
        // Clamp all selections to valid bounds
        let max_line = self.buffer.line_count().saturating_sub(1);
        for sel in &mut self.selections {
            sel.anchor.line = sel.anchor.line.min(max_line);
            sel.head.line = sel.head.line.min(max_line);
            let anchor_line_len = self
                .buffer
                .get_line(sel.anchor.line)
                .map(|l| l.trim_end_matches(['\r', '\n']).chars().count())
                .unwrap_or(0);
            sel.anchor.column = sel.anchor.column.min(anchor_line_len);
            let head_line_len = self
                .buffer
                .get_line(sel.head.line)
                .map(|l| l.trim_end_matches(['\r', '\n']).chars().count())
                .unwrap_or(0);
            sel.head.column = sel.head.column.min(head_line_len);
        }
    }

    /// Sets the font size for rendering.
    ///
    /// # Arguments
    /// * `size` - Font size in points (clamped to 8.0..=72.0)
    pub fn set_font_size(&mut self, size: f32) {
        let new_size = size.clamp(8.0, 72.0);
        if (self.font_size - new_size).abs() > 0.01 {
            self.font_size = new_size;
            // Font size change invalidates all cached galleys
            self.line_cache.invalidate();
        }
    }

    /// Returns the current font size.
    #[must_use]
    pub fn font_size(&self) -> f32 {
        self.font_size
    }

    /// Sets the font family for rendering.
    ///
    /// # Arguments
    /// * `font` - The font family to use (Inter, JetBrainsMono, or Custom)
    pub fn set_font_family(&mut self, font: EditorFont) {
        if self.font_family != font {
            self.font_family = font;
            // Font family change invalidates all cached galleys
            self.line_cache.invalidate();
        }
    }

    /// Returns the current font family.
    #[must_use]
    pub fn font_family(&self) -> &EditorFont {
        &self.font_family
    }

    /// Returns the number of lines in the buffer.
    #[must_use]
    pub fn line_count(&self) -> usize {
        self.buffer.line_count()
    }

    /// Returns `true` if the buffer is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    /// Returns a reference to the text buffer.
    #[must_use]
    pub fn buffer(&self) -> &TextBuffer {
        &self.buffer
    }

    /// Returns a mutable reference to the text buffer.
    ///
    /// Note: Modifications through this reference bypass undo/redo tracking.
    /// Use the editor's edit methods for tracked changes.
    pub fn buffer_mut(&mut self) -> &mut TextBuffer {
        self.content_dirty = true;
        &mut self.buffer
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Selection & Cursor Access (Multi-cursor aware)
    // ─────────────────────────────────────────────────────────────────────────

    /// Returns the current cursor position (head of primary selection).
    #[must_use]
    pub fn cursor(&self) -> Cursor {
        self.primary_selection().head
    }

    /// Sets the cursor position, collapsing any selection and clearing extra cursors.
    ///
    /// # Arguments
    /// * `cursor` - The new cursor position (will be clamped to valid range)
    pub fn set_cursor(&mut self, cursor: Cursor) {
        let clamped = self.clamp_cursor(cursor);
        self.selections = vec![Selection::collapsed(clamped)];
        self.primary_selection_index = 0;
    }

    /// Returns the primary selection.
    #[must_use]
    pub fn selection(&self) -> Selection {
        self.primary_selection()
    }

    /// Returns all selections (for multi-cursor support).
    #[must_use]
    pub fn selections(&self) -> &[Selection] {
        &self.selections
    }

    /// Returns the number of active cursors/selections.
    #[must_use]
    pub fn cursor_count(&self) -> usize {
        self.selections.len()
    }

    /// Resets the cursor blink state, making the cursor visible immediately.
    ///
    /// This should be called when the user performs any input action (typing, clicking)
    /// to provide immediate visual feedback. The cursor will then resume blinking
    /// after the blink interval has elapsed.
    pub fn reset_cursor_blink(&mut self) {
        self.cursor_visible = true;
        self.cursor_blink_instant = std::time::Instant::now();
    }

    /// Returns whether multiple cursors are active.
    #[must_use]
    pub fn has_multiple_cursors(&self) -> bool {
        self.selections.len() > 1
    }

    /// Returns the primary selection (the one used for scroll anchoring and status display).
    #[must_use]
    pub fn primary_selection(&self) -> Selection {
        self.selections
            .get(self.primary_selection_index)
            .copied()
            .unwrap_or_else(Selection::start)
    }

    /// Returns a mutable reference to the primary selection.
    pub(super) fn primary_selection_mut(&mut self) -> &mut Selection {
        // Ensure primary_selection_index is valid
        if self.primary_selection_index >= self.selections.len() {
            self.primary_selection_index = self.selections.len().saturating_sub(1);
        }
        if self.selections.is_empty() {
            self.selections.push(Selection::start());
        }
        &mut self.selections[self.primary_selection_index]
    }

    /// Sets the primary selection, clearing all other cursors.
    ///
    /// # Arguments
    /// * `selection` - The new selection (will be clamped to valid range)
    pub fn set_selection(&mut self, selection: Selection) {
        let anchor = self.clamp_cursor(selection.anchor);
        let head = self.clamp_cursor(selection.head);
        self.selections = vec![Selection::new(anchor, head)];
        self.primary_selection_index = 0;
    }

    /// Returns whether the primary selection has a non-empty range.
    #[must_use]
    pub fn has_selection(&self) -> bool {
        self.primary_selection().is_range()
    }

    /// Returns whether any selection has a non-empty range.
    #[must_use]
    pub fn has_any_selection(&self) -> bool {
        self.selections.iter().any(|s| s.is_range())
    }

    /// Clears all extra cursors, keeping only the primary.
    pub fn clear_extra_cursors(&mut self) {
        if self.selections.len() > 1 {
            let primary = self.primary_selection();
            self.selections = vec![primary];
            self.primary_selection_index = 0;
        }
    }

    /// Adds a new cursor at the given position.
    /// Returns the index of the new cursor.
    pub fn add_cursor(&mut self, cursor: Cursor) -> usize {
        let clamped = self.clamp_cursor(cursor);
        let new_selection = Selection::collapsed(clamped);
        self.selections.push(new_selection);
        self.merge_overlapping_selections();
        self.selections.len() - 1
    }

    /// Adds a new selection.
    /// Returns the index of the new selection.
    pub fn add_selection(&mut self, selection: Selection) -> usize {
        let anchor = self.clamp_cursor(selection.anchor);
        let head = self.clamp_cursor(selection.head);
        self.selections.push(Selection::new(anchor, head));
        self.merge_overlapping_selections();
        self.selections.len() - 1
    }

    /// Sorts selections by position and merges overlapping ones.
    pub(super) fn merge_overlapping_selections(&mut self) {
        if self.selections.len() <= 1 {
            return;
        }

        // Sort by start position
        self.selections.sort_by(|a, b| {
            let (a_start, _) = a.ordered();
            let (b_start, _) = b.ordered();
            a_start.cmp(&b_start)
        });

        // Merge overlapping selections
        let mut merged: Vec<Selection> = Vec::with_capacity(self.selections.len());
        let mut current = self.selections[0];

        for sel in self.selections.iter().skip(1) {
            let (_, current_end) = current.ordered();
            let (sel_start, sel_end) = sel.ordered();

            if sel_start <= current_end {
                // Overlap - merge by extending current to cover both
                let (current_start, _) = current.ordered();
                let new_end = current_end.max(sel_end);
                // Preserve anchor/head direction of the current selection
                if current.anchor <= current.head {
                    current = Selection::new(current_start, new_end);
                } else {
                    current = Selection::new(new_end, current_start);
                }
            } else {
                // No overlap - push current and start new
                merged.push(current);
                current = *sel;
            }
        }
        merged.push(current);

        // Update primary index if needed
        if self.primary_selection_index >= merged.len() {
            self.primary_selection_index = merged.len().saturating_sub(1);
        }

        self.selections = merged;
    }

    /// Returns selected text. With a single range, returns that range's text.
    /// With multiple non-empty selections (multi-cursor), returns each range joined by `\n`
    /// (VS Code-style clipboard for column / multi-line selections).
    #[must_use]
    pub fn selected_text(&self) -> String {
        let mut ranges: Vec<Selection> = self
            .selections
            .iter()
            .filter(|s| s.is_range())
            .copied()
            .collect();

        if ranges.is_empty() {
            return String::new();
        }

        if ranges.len() == 1 {
            let (start, end) = ranges[0].ordered();
            return self.get_text_range(start, end);
        }

        ranges.sort_by(|a, b| {
            let (a_start, _) = a.ordered();
            let (b_start, _) = b.ordered();
            a_start.cmp(&b_start)
        });

        ranges
            .iter()
            .map(|s| {
                let (start, end) = s.ordered();
                self.get_text_range(start, end)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Line span covering all selections (for syntax invalidation after cut/delete).
    fn selection_dirty_line_span(&self) -> Option<(usize, usize)> {
        let mut start_line = usize::MAX;
        let mut end_line = 0usize;
        let mut any = false;
        for sel in &self.selections {
            if sel.is_range() {
                any = true;
                start_line = start_line.min(sel.anchor.line.min(sel.head.line));
                end_line = end_line.max(sel.anchor.line.max(sel.head.line));
            }
        }
        any.then_some((start_line, end_line))
    }

    /// Gets text between two cursor positions.
    fn get_text_range(&self, start: Cursor, end: Cursor) -> String {
        if start == end {
            return String::new();
        }

        let mut result = String::new();

        for line_idx in start.line..=end.line {
            if let Some(line_content) = self.buffer.get_line(line_idx) {
                let line_chars: Vec<char> = line_content.chars().collect();

                let start_col = if line_idx == start.line {
                    start.column
                } else {
                    0
                };
                let end_col = if line_idx == end.line {
                    end.column
                } else {
                    line_chars.len()
                };

                let start_col = start_col.min(line_chars.len());
                let end_col = end_col.min(line_chars.len());

                for &ch in &line_chars[start_col..end_col] {
                    result.push(ch);
                }
            }
        }

        result
    }

    /// Clamps a cursor to the current buffer's valid line and column bounds.
    pub(super) fn clamp_cursor(&self, cursor: Cursor) -> Cursor {
        let line_count = self.buffer.line_count().max(1);
        let line = cursor.line.min(line_count - 1);
        let max_col = self
            .buffer
            .get_line(line)
            .map(|l| l.trim_end_matches(['\r', '\n']).chars().count())
            .unwrap_or(0);
        Cursor::new(line, cursor.column.min(max_col))
    }

    /// Drain operations recorded by local buffer edits (insert/remove).
    pub fn take_pending_ops(&mut self) -> Vec<super::history::EditOperation> {
        self.buffer.take_ops()
    }

    /// Moves all cursors in the specified direction.
    fn move_all_cursors(&mut self, key: egui::Key, modifiers: &egui::Modifiers) {
        let total_lines = self.buffer.line_count();
        let shift = modifiers.shift;

        for sel in &mut self.selections {
            let cursor = sel.head;
            let new_cursor = match key {
                egui::Key::ArrowLeft => {
                    if cursor.column > 0 {
                        let new_col = self
                            .buffer
                            .get_line(cursor.line)
                            .map(|l| {
                                let stripped = grapheme::line_text_stripped(&l);
                                grapheme::prev_grapheme_boundary(stripped, cursor.column)
                            })
                            .unwrap_or(cursor.column.saturating_sub(1));
                        Cursor::new(cursor.line, new_col)
                    } else if cursor.line > 0 {
                        let prev_line_len = self
                            .buffer
                            .get_line(cursor.line - 1)
                            .map(|l| l.trim_end_matches(['\r', '\n']).chars().count())
                            .unwrap_or(0);
                        Cursor::new(cursor.line - 1, prev_line_len)
                    } else {
                        cursor
                    }
                }
                egui::Key::ArrowRight => {
                    let line_len = self
                        .buffer
                        .get_line(cursor.line)
                        .map(|l| l.trim_end_matches(['\r', '\n']).chars().count())
                        .unwrap_or(0);
                    if cursor.column < line_len {
                        let new_col = self
                            .buffer
                            .get_line(cursor.line)
                            .map(|l| {
                                let stripped = grapheme::line_text_stripped(&l);
                                grapheme::next_grapheme_boundary(stripped, cursor.column)
                            })
                            .unwrap_or(cursor.column + 1);
                        Cursor::new(cursor.line, new_col)
                    } else if cursor.line + 1 < total_lines {
                        Cursor::new(cursor.line + 1, 0)
                    } else {
                        cursor
                    }
                }
                egui::Key::ArrowUp => {
                    if cursor.line > 0 {
                        let prev_line_len = self
                            .buffer
                            .get_line(cursor.line - 1)
                            .map(|l| l.trim_end_matches(['\r', '\n']).chars().count())
                            .unwrap_or(0);
                        Cursor::new(cursor.line - 1, cursor.column.min(prev_line_len))
                    } else {
                        Cursor::new(0, 0)
                    }
                }
                egui::Key::ArrowDown => {
                    if cursor.line + 1 < total_lines {
                        let next_line_len = self
                            .buffer
                            .get_line(cursor.line + 1)
                            .map(|l| l.trim_end_matches(['\r', '\n']).chars().count())
                            .unwrap_or(0);
                        Cursor::new(cursor.line + 1, cursor.column.min(next_line_len))
                    } else {
                        let line_len = self
                            .buffer
                            .get_line(cursor.line)
                            .map(|l| l.trim_end_matches(['\r', '\n']).chars().count())
                            .unwrap_or(0);
                        Cursor::new(cursor.line, line_len)
                    }
                }
                egui::Key::Home => Cursor::new(cursor.line, 0),
                egui::Key::End => {
                    let line_len = self
                        .buffer
                        .get_line(cursor.line)
                        .map(|l| l.trim_end_matches(['\r', '\n']).chars().count())
                        .unwrap_or(0);
                    Cursor::new(cursor.line, line_len)
                }
                _ => cursor,
            };

            if shift {
                // Extend selection
                *sel = sel.with_head(new_cursor);
            } else {
                // Move cursor (collapse selection)
                *sel = Selection::collapsed(new_cursor);
            }
        }

        self.merge_overlapping_selections();
    }

    /// Converts a character position to a cursor (line, column).
    ///
    /// Handles out-of-bounds positions gracefully by clamping to valid ranges.
    pub(super) fn char_pos_to_cursor(&self, char_pos: usize) -> Cursor {
        // Clamp char_pos to valid range to prevent panics
        let clamped_pos = char_pos.min(self.buffer.len());

        // Use try methods for safety
        let line = self
            .buffer
            .try_char_to_line(clamped_pos)
            .unwrap_or_else(|| self.buffer.line_count().saturating_sub(1));
        let line_start = self.buffer.try_line_to_char(line).unwrap_or(0);
        let column = clamped_pos.saturating_sub(line_start);
        Cursor::new(line, column)
    }

    /// Returns a reference to the view state.
    #[must_use]
    pub fn view(&self) -> &ViewState {
        &self.view
    }

    /// Returns a mutable reference to the view state.
    pub fn view_mut(&mut self) -> &mut ViewState {
        &mut self.view
    }

    /// Main egui widget method - renders the editor.
    ///
    /// This method:
    /// 1. Clears line cache if content changed
    /// 2. Calculates visible line range
    /// 3. Renders line number gutter
    /// 4. Renders text content using cached galleys (wrapped or unwrapped)
    ///
    /// # Arguments
    /// * `_ctx` - The egui context (for future use)
    /// * `ui` - The UI to render into
    ///
    /// # Returns
    /// An egui `Response` for interaction handling.
    pub fn ui(&mut self, _ctx: &Context, ui: &mut Ui) -> Response {
        // Check if fonts have changed (e.g., CJK fonts were lazily loaded)
        // If so, invalidate the cache to ensure text is re-rendered with new fonts
        let current_font_gen = fonts::font_generation();
        if current_font_gen != self.last_font_generation {
            log::debug!(
                "Font generation changed ({} -> {}), invalidating line cache",
                self.last_font_generation,
                current_font_gen
            );
            self.line_cache.invalidate();
            self.last_font_generation = current_font_gen;
        }

        let current_zoom = ui.ctx().zoom_factor();
        if (current_zoom - self.last_zoom_factor).abs() > f32::EPSILON {
            self.line_cache.invalidate();
            self.last_zoom_factor = current_zoom;
        }

        // Handle content changes: content-addressed LineCache preserves unchanged
        // lines automatically; only full mark_dirty() clears the entire cache.
        if self.content_dirty {
            if self.dirty_range.take().is_none() {
                self.line_cache.invalidate();
            }
            let current_lines = self.buffer.line_count();
            self.view.truncate_wrap_info(current_lines);
            self.content_dirty = false;
        }

        // Get available space
        let available_size = ui.available_size();

        // Calculate font based on font_family setting and use fixed line height for base calculations
        let font_family = fonts::get_base_font_family(&self.font_family);
        let font_id = FontId::new(self.font_size, font_family);
        let base_line_height = FIXED_LINE_HEIGHT;
        self.view.set_line_height(base_line_height);
        self.view.update_viewport(available_size.y);

        // Ensure scroll position is valid after viewport update (prevents edge cases)
        let total_lines = self.buffer.line_count();
        self.view.clamp_scroll_position(total_lines);

        // Configure for large file optimization - this sets uniform height mode
        // for files > 100k lines to avoid O(N) performance overhead
        self.view.configure_for_file_size(total_lines);

        // When uniform heights are active (very large files), word wrap is
        // force-disabled for this frame. Wrapped galleys can be much taller
        // than the uniform line_height, which causes the line overlap
        // regression that previously forced this feature to be disabled.
        let effective_wrap_enabled = self.wrap_enabled && !self.view.uses_uniform_heights();

        // Calculate gutter width based on what's enabled (line numbers and/or fold indicators)
        let gutter_width = gutter::calculate_gutter_width(
            ui,
            &font_id,
            self.buffer.line_count(),
            self.show_line_numbers,
            self.show_fold_indicators,
        );
        // Only add gutter padding if gutter has content
        let gutter_padding = if gutter_width > 0.0 {
            gutter::GUTTER_PADDING
        } else {
            0.0
        };
        let text_area_width = (available_size.x - gutter_width - gutter_padding).max(100.0);

        // Calculate effective wrap width (considering max_wrap_width setting)
        // Use the smaller of text_area_width and max_wrap_width (if set)
        let effective_wrap_width = if let Some(max_width) = self.max_wrap_width {
            log::debug!(
                "Word wrap: text_area_width={:.1}, max_wrap_width={:.1}, effective={:.1}",
                text_area_width,
                max_width,
                text_area_width.min(max_width)
            );
            text_area_width.min(max_width)
        } else {
            log::debug!(
                "Word wrap: text_area_width={:.1}, no max_wrap_width set",
                text_area_width
            );
            text_area_width
        };

        // Configure word wrap if enabled, otherwise ensure wrap state is cleared.
        // This prevents stale wrap_info from causing y-position mismatches between
        // rendering (which uses get_line_height()) and click detection (which uses pixel_to_line()).
        // Note: effective_wrap_enabled is false for large files in uniform-height mode.
        if effective_wrap_enabled {
            self.view.enable_wrap(effective_wrap_width);
        } else if self.view.is_wrap_enabled() {
            self.view.disable_wrap();
        }

        // Get visible line range (total_lines already calculated above)
        let (start_line, end_line) = self.view.get_visible_line_range(total_lines);

        // Scale cache capacity to the visible window so large viewports or
        // files keep a healthy hit rate without unbounded growth.
        let visible_lines = end_line.saturating_sub(start_line);
        self.line_cache.update_capacity(visible_lines);

        // Allocate painter for the entire editor area
        let desired_size = Vec2::new(available_size.x, available_size.y);
        let (response, painter) = ui.allocate_painter(desired_size, Sense::click_and_drag());
        let rect = response.rect;

        // Handle cursor blink timing - only blink when editor has focus
        // When not focused, cursor is hidden (cursor_visible = false when unfocused)
        if response.has_focus() {
            // Reset blink when focus is gained (cursor appears immediately)
            if response.gained_focus() {
                self.reset_cursor_blink();
            }

            let blink_interval =
                std::time::Duration::from_millis(cursor_render::CURSOR_BLINK_INTERVAL_MS);
            let elapsed = self.cursor_blink_instant.elapsed();
            if elapsed >= blink_interval {
                self.cursor_visible = !self.cursor_visible;
                self.cursor_blink_instant = std::time::Instant::now();
            }
            // Schedule repaint for next blink toggle
            let time_until_toggle = blink_interval.saturating_sub(elapsed);
            _ctx.request_repaint_after(time_until_toggle);
        } else {
            // Not focused - hide cursor and reset IME state
            self.cursor_visible = false;
            self.reset_ime_state();
        }

        // Get colors from the UI style
        let text_color = ui.visuals().text_color();
        let gutter_text_color = ui.visuals().weak_text_color();
        let gutter_bg_color = ui.visuals().extreme_bg_color;
        let separator_color = ui.visuals().widgets.noninteractive.bg_stroke.color;

        // Draw gutter background and separator (only if gutter has content).
        // The gutter rides along with the centered reading column.
        if gutter_width > 0.0 {
            let gutter_rect = egui::Rect::from_min_size(
                rect.min + Vec2::new(self.content_offset_x, 0.0),
                Vec2::new(gutter_width, rect.height()),
            );
            gutter::render_gutter_background(
                &painter,
                gutter_rect,
                gutter_width,
                gutter_bg_color,
                separator_color,
            );
        }

        // Render visible lines
        // Add content_offset_x for centering the reading column
        let text_start_x = rect.min.x + gutter_width + gutter_padding + self.content_offset_x;

        // Track max line width for horizontal scrollbar (only when word wrap is off)
        let mut max_line_width: f32 = 0.0;

        // Calculate y-positions incrementally for accurate placement
        // Start from first_visible_line and work backwards/forwards
        // IMPORTANT: Hidden lines (inside collapsed folds) should NOT add to the y position
        let first_visible = self.view.first_visible_line();

        // Calculate the y position where first_visible_line starts
        let first_visible_y = rect.min.y - self.view.scroll_offset_y();

        // Build a map of y-positions for all lines we need to render
        // This ensures consistent positioning regardless of cached state
        let mut line_y_positions: Vec<f32> =
            Vec::with_capacity(end_line.saturating_sub(start_line));

        // Calculate y for lines from start_line to end_line
        // First, calculate cumulative heights from first_visible backwards to start_line
        // Skip hidden lines - they don't contribute to layout height
        let mut y = first_visible_y;
        for line_idx in (start_line..first_visible).rev() {
            // Only subtract height for visible lines
            if !self.fold_state.is_line_hidden(line_idx) {
                let height = self.view.get_line_height(line_idx);
                y -= height;
            }
        }
        // Now y is the position for start_line (accounting for hidden lines)

        // Calculate positions for all lines
        // Hidden lines get the same y-position as the next visible line (they won't be rendered anyway)
        for line_idx in start_line..end_line {
            if line_idx < first_visible {
                // We already calculated this position above
                line_y_positions.push(y);
                // Only add height for visible lines
                if !self.fold_state.is_line_hidden(line_idx) {
                    y += self.view.get_line_height(line_idx);
                }
            } else if line_idx == first_visible {
                line_y_positions.push(first_visible_y);
                // Only add height if this line is visible
                if !self.fold_state.is_line_hidden(line_idx) {
                    y = first_visible_y + self.view.get_line_height(line_idx);
                } else {
                    y = first_visible_y;
                }
            } else {
                line_y_positions.push(y);
                // Only add height for visible lines
                if !self.fold_state.is_line_hidden(line_idx) {
                    y += self.view.get_line_height(line_idx);
                }
            }
        }

        for (i, line_idx) in (start_line..end_line).enumerate() {
            let y = line_y_positions[i];
            let line_height = self.view.get_line_height(line_idx);

            // Skip if line is above visible area
            if y + line_height < rect.min.y {
                continue;
            }
            // Stop if line is below visible area
            if y > rect.max.y {
                break;
            }

            // Skip hidden lines (inside collapsed folds)
            if self.fold_state.is_line_hidden(line_idx) {
                continue;
            }

            // Render fold indicator if this line starts a fold region and setting is enabled
            // Fold indicators are rendered at the left edge of the gutter
            if self.show_fold_indicators {
                if let Some(region) = self.fold_state.region_at_line(line_idx) {
                    gutter::render_fold_indicator(
                        &painter,
                        rect.min.x + self.content_offset_x + 2.0, // Left edge of gutter
                        y,
                        line_height,
                        region.collapsed,
                        gutter_text_color,
                    );
                }
            }

            // Render line number in gutter (only once per logical line)
            // Line numbers are right-aligned, offset by fold indicator width if fold indicators are shown
            if self.show_line_numbers {
                let line_num_x = if self.show_fold_indicators {
                    rect.min.x + self.content_offset_x + gutter::FOLD_INDICATOR_WIDTH
                } else {
                    rect.min.x + self.content_offset_x
                };
                let line_num_width = if self.show_fold_indicators {
                    gutter_width - gutter::FOLD_INDICATOR_WIDTH - 4.0
                } else {
                    gutter_width - 4.0
                };
                gutter::render_line_number(
                    &painter,
                    line_idx,
                    line_num_x,
                    y,
                    line_num_width,
                    &font_id,
                    gutter_text_color,
                );
            }

            // Render line content
            if let Some(line_content) = self.buffer.get_line(line_idx) {
                let display_content = line_content.trim_end_matches(['\r', '\n']);

                // Check if syntax highlighting is enabled for this line
                let use_syntax = self.syntax_enabled && self.syntax_language.is_some();

                if effective_wrap_enabled {
                    let galley = if use_syntax {
                        // Syntax-highlighted wrapped galley
                        // Check cache first to avoid expensive highlighting on every frame
                        let wrap_width_opt = Some(effective_wrap_width);
                        if let Some(cached) = self.line_cache.get_cached_highlighted_galley(
                            display_content,
                            &font_id,
                            text_color,
                            self.syntax_theme_hash,
                            wrap_width_opt,
                        ) {
                            cached
                        } else {
                            let lang = self.syntax_language.as_deref().unwrap();
                            let segments = self.highlight_line(display_content, lang);
                            self.line_cache.get_galley_highlighted(
                                display_content,
                                &segments,
                                &painter,
                                font_id.clone(),
                                text_color,
                                self.syntax_theme_hash,
                                wrap_width_opt,
                            )
                        }
                    } else {
                        // Plain wrapped galley
                        self.line_cache.get_galley_wrapped(
                            display_content,
                            &painter,
                            font_id.clone(),
                            text_color,
                            effective_wrap_width,
                        )
                    };

                    // Update wrap info for this line, recording where each visual
                    // row starts so Up/Down can keep the in-row column exactly.
                    let visual_rows = galley.rows.len();
                    let height = galley.size().y;
                    let row_starts: Vec<usize> = if visual_rows > 1 {
                        galley
                            .rows
                            .iter()
                            .map(|row| {
                                let y = row.pos.y + row.row.height() * 0.5;
                                galley.cursor_from_pos(egui::vec2(0.0, y)).index
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                    self.view.set_line_wrap_info_with_rows(
                        line_idx,
                        visual_rows,
                        height,
                        row_starts,
                    );

                    // Draw the wrapped galley
                    painter.galley(egui::Pos2::new(text_start_x, y), galley, text_color);
                } else {
                    // Apply horizontal scroll offset for non-wrapped mode
                    let x = text_start_x - self.view.horizontal_scroll();

                    if use_syntax {
                        // Syntax-highlighted non-wrapped galley
                        // Check cache first to avoid expensive highlighting on every frame
                        let galley = if let Some(cached) =
                            self.line_cache.get_cached_highlighted_galley(
                                display_content,
                                &font_id,
                                text_color,
                                self.syntax_theme_hash,
                                None,
                            ) {
                            cached
                        } else {
                            let lang = self.syntax_language.as_deref().unwrap();
                            let segments = self.highlight_line(display_content, lang);
                            self.line_cache.get_galley_highlighted(
                                display_content,
                                &segments,
                                &painter,
                                font_id.clone(),
                                text_color,
                                self.syntax_theme_hash,
                                None, // No wrap
                            )
                        };
                        // Track max line width for horizontal scrollbar
                        max_line_width = max_line_width.max(galley.size().x);
                        painter.galley(egui::Pos2::new(x, y), galley, text_color);
                    } else if let Some(shaped) = self.line_cache.get_shaped_line(
                        display_content,
                        &painter,
                        font_id.clone(),
                        text_color,
                    ) {
                        for cg in &shaped.clusters {
                            painter.galley(
                                egui::Pos2::new(x + cg.x_offset, y),
                                Arc::clone(&cg.galley),
                                text_color,
                            );
                        }
                        max_line_width = max_line_width.max(shaped.total_width);
                    } else {
                        // Plain non-wrapped galley (Latin / fallback)
                        let galley = text_render::render_line(
                            &painter,
                            &mut self.line_cache,
                            &line_content,
                            x,
                            y,
                            font_id.clone(),
                            text_color,
                        );
                        max_line_width = max_line_width.max(galley.size().x);
                    }
                }
            }
        }

        // Rebuild height cache after updating wrap info (only when wrap_info changed)
        // and advance scrollbar smoothing every frame for smooth transitions
        if effective_wrap_enabled {
            self.view.rebuild_height_cache(total_lines);
            self.view.advance_scrollbar_smoothing(total_lines);
        }

        // Render selection backgrounds (after text, before cursors).
        //
        // The overlay is drawn *on top* of the text galley (moving the draw
        // order is risky because per-line wrap heights are computed inside
        // the text loop), so we keep the fill partly transparent so syntax-
        // coloured glyphs stay legible through the highlight. This means the
        // theme's `selection.bg_fill` must be saturated enough to remain
        // visible at ~40% alpha on both light and dark backgrounds — see
        // `BaseColors::light()/dark()` for the values chosen to satisfy this
        // (issue #121).
        if self.has_any_selection() {
            let selection_base = ui.visuals().selection.bg_fill;
            let selection_color = Color32::from_rgba_unmultiplied(
                selection_base.r(),
                selection_base.g(),
                selection_base.b(),
                100, // ~40% alpha — lets text shine through in both themes
            );
            self.render_all_selections(
                &painter,
                rect,
                text_start_x,
                &font_id,
                effective_wrap_width,
                start_line,
                end_line,
                selection_color,
            );
        }

        // Render search match highlights
        if !self.search_matches.is_empty() {
            self.render_search_highlights(
                &painter,
                rect,
                text_start_x,
                &font_id,
                effective_wrap_width,
                start_line,
                end_line,
                ui.visuals().dark_mode,
            );
        }

        // Render bracket matching highlights
        if self.bracket_matching_enabled {
            self.render_bracket_matching(
                &painter,
                rect,
                text_start_x,
                &font_id,
                effective_wrap_width,
                start_line,
                end_line,
                ui.visuals().dark_mode,
            );
        }

        // Render diagnostic squiggles (errors/warnings from LSP)
        if !self.diagnostics.is_empty() {
            self.render_diagnostic_squiggles(
                &painter,
                rect,
                text_start_x,
                &font_id,
                effective_wrap_width,
                start_line,
                end_line,
                &line_y_positions,
                ui.visuals().dark_mode,
            );
        }

        // Handle scroll-to-match for search highlights
        if self.scroll_to_search_match && !self.search_matches.is_empty() {
            if let Some(search_match) = self.search_matches.get(self.current_search_match) {
                // Use pre-computed line number and center in viewport for better visibility
                self.view
                    .scroll_to_center_line(search_match.line, total_lines);
            }
            self.scroll_to_search_match = false;
        }

        // Render all cursors (multi-cursor support)
        // Use text color for cursor to match theme (blends well in both light/dark modes)
        let cursor_color = text_color;
        let primary_cursor = self.primary_selection().head;
        let mut cursor_rect_for_ime: Option<egui::Rect> = None;

        for (idx, sel) in self.selections.iter().enumerate() {
            let cursor = sel.head;
            if cursor.line >= start_line && cursor.line < end_line {
                // Use the pre-calculated y position from our line_y_positions array
                let cursor_y = line_y_positions[cursor.line - start_line];

                cursor_render::render_cursor(
                    &painter,
                    &self.buffer,
                    &cursor,
                    &self.view,
                    &font_id,
                    text_start_x,
                    cursor_y,
                    effective_wrap_width,
                    cursor_color,
                    self.cursor_visible,
                );

                // Calculate cursor position for IME (use primary cursor only)
                if idx == self.primary_selection_index {
                    let (ime_x, ime_y, ime_h) = cursor_render::get_cursor_position(
                        &painter,
                        &self.buffer,
                        &cursor,
                        &self.view,
                        &font_id,
                        text_start_x,
                        cursor_y,
                        effective_wrap_width,
                    );
                    cursor_rect_for_ime = Some(egui::Rect::from_min_size(
                        egui::Pos2::new(ime_x, ime_y),
                        egui::Vec2::new(2.0, ime_h),
                    ));
                }
            }
        }

        // Primary cursor reference for IME preedit
        let cursor = primary_cursor;

        // Render IME preedit (composition) text
        if let Some(ref preedit_text) = self.ime_preedit {
            if cursor.line >= start_line && cursor.line < end_line && !preedit_text.is_empty() {
                let line_top_y = line_y_positions[cursor.line - start_line];
                let (cursor_x, cursor_y, _) = cursor_render::get_cursor_position(
                    &painter,
                    &self.buffer,
                    &cursor,
                    &self.view,
                    &font_id,
                    text_start_x,
                    line_top_y,
                    effective_wrap_width,
                );

                // Create a galley for the preedit text
                let preedit_galley =
                    painter.layout_no_wrap(preedit_text.clone(), font_id.clone(), text_color);

                let preedit_width = preedit_galley.size().x;
                let preedit_height = preedit_galley.size().y;

                // Draw preedit background (subtle highlight)
                let preedit_rect = egui::Rect::from_min_size(
                    egui::Pos2::new(cursor_x, cursor_y),
                    egui::Vec2::new(preedit_width, preedit_height),
                );
                let ime_bg_color = if ui.visuals().dark_mode {
                    Color32::from_rgba_unmultiplied(100, 100, 150, 40)
                } else {
                    Color32::from_rgba_unmultiplied(100, 100, 200, 30)
                };
                painter.rect_filled(preedit_rect, 0.0, ime_bg_color);

                // Draw preedit text
                painter.galley(
                    egui::Pos2::new(cursor_x, cursor_y),
                    preedit_galley,
                    text_color,
                );

                // Draw underline to indicate composition in progress
                let underline_y = cursor_y + preedit_height - 2.0;
                let underline_color = if ui.visuals().dark_mode {
                    Color32::from_rgb(150, 150, 255)
                } else {
                    Color32::from_rgb(80, 80, 200)
                };
                painter.line_segment(
                    [
                        egui::Pos2::new(cursor_x, underline_y),
                        egui::Pos2::new(cursor_x + preedit_width, underline_y),
                    ],
                    Stroke::new(1.5, underline_color),
                );

                // Update cursor rect to be at end of preedit for IME candidate window positioning
                cursor_rect_for_ime = Some(egui::Rect::from_min_size(
                    egui::Pos2::new(cursor_x + preedit_width, cursor_y),
                    egui::Vec2::new(2.0, preedit_height),
                ));
            }
        }

        // Set IME cursor area for candidate window positioning (screen space for the OS).
        // Same as egui TextEdit: apply the layer's TSTransform so IME works with scaled layers
        // and custom chrome (local widget coords are not sufficient on Windows).
        if response.has_focus() {
            if let Some(cursor_rect) = cursor_rect_for_ime {
                let layer_transform = ui
                    .ctx()
                    .layer_transform_to_global(ui.layer_id())
                    .unwrap_or_default();
                ui.ctx().output_mut(|o| {
                    o.ime = Some(egui::output::IMEOutput {
                        rect: layer_transform * rect,
                        cursor_rect: layer_transform * cursor_rect,
                    });
                });
            }
        }

        // Handle mouse interactions for cursor and selection
        //
        // Key insight: egui's drag_started() fires AFTER the mouse has moved (to distinguish
        // from clicks), so interact_pointer_pos() at that moment is NOT the original click
        // position. We need to capture the position when the button first goes down.

        // Pre-calculate fold indicator area boundaries for click detection
        let fold_indicator_area_start = rect.min.x + self.content_offset_x;
        let fold_indicator_area_end = fold_indicator_area_start + gutter::FOLD_INDICATOR_WIDTH;

        // Helper to check if a position is in the fold indicator area.
        // Capture the flag by value so the closure never borrows `self`.
        let show_fold_indicators = self.show_fold_indicators;
        let is_in_fold_indicator_area = move |pos: egui::Pos2| -> bool {
            show_fold_indicators
                && pos.x >= fold_indicator_area_start
                && pos.x < fold_indicator_area_end
        };

        // Step 1: Capture the initial press position (before egui decides if it's a drag)
        // Skip capture if clicking in fold indicator area (fold clicks shouldn't move cursor)
        if response.is_pointer_button_down_on() && self.drag_start_cursor.is_none() {
            if let Some(pos) = response.interact_pointer_pos() {
                if !is_in_fold_indicator_area(pos) {
                    let press_cursor = self.pos_to_cursor(
                        pos,
                        rect,
                        text_start_x,
                        &font_id,
                        effective_wrap_width,
                        total_lines,
                        ui,
                    );
                    self.drag_start_cursor = Some(press_cursor);
                }
            }
        }

        // Step 2: When drag actually starts, use our stored position as the anchor
        // Only if we have a drag_start_cursor (i.e., not a fold indicator click)
        if response.drag_started() {
            if let Some(anchor_cursor) = self.drag_start_cursor {
                response.request_focus();
                self.reset_cursor_blink(); // Make cursor visible on click/drag

                // Check if shift is held (extend selection from existing anchor)
                let shift_held = ui.input(|i| i.modifiers.shift);

                if shift_held {
                    // Extend from existing anchor
                    *self.primary_selection_mut() =
                        self.primary_selection().with_head(anchor_cursor);
                } else {
                    // New selection starting point - use our captured press position
                    // Also clear extra cursors when starting a new drag
                    self.set_cursor(anchor_cursor);
                }

                // Reset click count for drag
                self.click_count = 1;
            }
        }

        // Step 3: Handle ongoing drag - update head while preserving anchor
        // Only if we have a drag_start_cursor (i.e., not a fold indicator click)
        if response.dragged() && self.drag_start_cursor.is_some() {
            if let Some(pos) = response.interact_pointer_pos() {
                let drag_cursor = self.pos_to_cursor(
                    pos,
                    rect,
                    text_start_x,
                    &font_id,
                    effective_wrap_width,
                    total_lines,
                    ui,
                );
                // Update only the head, anchor stays where we initially pressed
                *self.primary_selection_mut() = self.primary_selection().with_head(drag_cursor);
            }
        }

        // Step 4: Clear the drag start cursor when button is released
        if !response.is_pointer_button_down_on() {
            self.drag_start_cursor = None;
        }

        // Handle click (only fires when drag did NOT happen)
        if response.clicked() {
            response.request_focus();
            self.reset_cursor_blink(); // Make cursor visible on click

            if let Some(pos) = response.interact_pointer_pos() {
                // Check if click is in the fold indicator area (left side of gutter)
                // Note: fold indicator area bounds are already defined above
                let mut handled_fold_click = false;

                if is_in_fold_indicator_area(pos) {
                    // Click is in the fold indicator area - check if there's a fold on this line
                    let clicked_line = self.y_to_line(pos.y, rect.min.y, total_lines);
                    log::debug!(
                        "Fold indicator click: pos.x={:.1}, area_end={:.1}, line={}, has_region={}",
                        pos.x,
                        fold_indicator_area_end,
                        clicked_line,
                        self.fold_state.region_at_line(clicked_line).is_some()
                    );
                    if self.fold_state.region_at_line(clicked_line).is_some() {
                        // Toggle the fold
                        let toggled = self.fold_state.toggle_at_line(clicked_line);
                        log::debug!("Fold toggled: line={}, result={}", clicked_line, toggled);
                        self.fold_toggle_line = Some(clicked_line);
                        handled_fold_click = true;
                    }
                }

                // Only handle cursor positioning if we didn't handle a fold toggle
                if !handled_fold_click {
                    let clicked_cursor = self.pos_to_cursor(
                        pos,
                        rect,
                        text_start_x,
                        &font_id,
                        effective_wrap_width,
                        total_lines,
                        ui,
                    );

                    // Detect double/triple click
                    let now = std::time::Instant::now();
                    let is_same_pos = self.last_click_pos.map_or(false, |last| {
                        last.line == clicked_cursor.line
                            && (last.column as i32 - clicked_cursor.column as i32).abs() <= 2
                    });

                    let time_since_last = self
                        .last_click_time
                        .map_or(std::time::Duration::from_secs(10), |t| {
                            now.duration_since(t)
                        });

                    if is_same_pos && time_since_last < std::time::Duration::from_millis(400) {
                        self.click_count = (self.click_count % 3) + 1;
                    } else {
                        self.click_count = 1;
                    }

                    self.last_click_time = Some(now);
                    self.last_click_pos = Some(clicked_cursor);

                    // Check modifier keys
                    let shift_held = ui.input(|i| i.modifiers.shift);
                    let ctrl_held = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);

                    match self.click_count {
                        1 => {
                            // Single click
                            if ctrl_held && !shift_held {
                                // Ctrl+Click: add a new cursor (multi-cursor)
                                self.add_cursor(clicked_cursor);
                            } else if shift_held {
                                // Shift+Click: extend selection
                                *self.primary_selection_mut() =
                                    self.primary_selection().with_head(clicked_cursor);
                            } else {
                                // Regular click: new cursor position, clear extra cursors
                                self.set_cursor(clicked_cursor);
                            }
                        }
                        2 => {
                            // Double click: select word (clears extra cursors)
                            let (word_start, word_end) = self.find_word_boundaries(clicked_cursor);
                            self.set_selection(Selection::new(word_start, word_end));
                        }
                        3 => {
                            // Triple click: select line (clears extra cursors)
                            let line_start = Cursor::new(clicked_cursor.line, 0);
                            let line_end = if clicked_cursor.line + 1 < self.buffer.line_count() {
                                Cursor::new(clicked_cursor.line + 1, 0)
                            } else {
                                let line_len = self
                                    .buffer
                                    .get_line(clicked_cursor.line)
                                    .map(|l| l.trim_end_matches(['\r', '\n']).chars().count())
                                    .unwrap_or(0);
                                Cursor::new(clicked_cursor.line, line_len)
                            };
                            self.set_selection(Selection::new(line_start, line_end));
                        }
                        _ => {}
                    }
                }
            }
        }

        // Linux: middle-click pastes the primary selection at the click position.
        #[cfg(target_os = "linux")]
        if self.middle_click_paste_enabled
            && ui.input(|input| input.pointer.button_clicked(egui::PointerButton::Middle))
        {
            if let Some(pos) = ui.input(|input| input.pointer.interact_pos()) {
                if rect.contains(pos) {
                    if let Some(text) = crate::editor::read_primary_selection_text() {
                        let cursor = self.pos_to_cursor(
                            pos,
                            rect,
                            text_start_x,
                            &font_id,
                            effective_wrap_width,
                            total_lines,
                            ui,
                        );
                        self.set_cursor(cursor);
                        self.insert_text_at_all_cursors(&text);
                    }
                }
            }
        }

        // Diagnostic hover tooltips
        if !self.diagnostics.is_empty() {
            if let Some(hover_pos) = ui.input(|i| i.pointer.hover_pos()) {
                if rect.contains(hover_pos) {
                    let hover_cursor = self.pos_to_cursor(
                        hover_pos,
                        rect,
                        text_start_x,
                        &font_id,
                        effective_wrap_width,
                        total_lines,
                        ui,
                    );
                    let mut tooltip_parts: Vec<String> = Vec::new();
                    for diag in &self.diagnostics {
                        if self.cursor_in_diagnostic_range(&hover_cursor, diag) {
                            let sev = match diag.severity {
                                crate::lsp::state::DiagnosticSeverity::Error => "error",
                                crate::lsp::state::DiagnosticSeverity::Warning => "warning",
                                crate::lsp::state::DiagnosticSeverity::Information => "info",
                                crate::lsp::state::DiagnosticSeverity::Hint => "hint",
                            };
                            let src = diag.source.as_deref().unwrap_or("");
                            if src.is_empty() {
                                tooltip_parts.push(format!("[{}] {}", sev, diag.message));
                            } else {
                                tooltip_parts.push(format!("[{}/{}] {}", sev, src, diag.message));
                            }
                        }
                    }
                    if !tooltip_parts.is_empty() {
                        egui::Tooltip::always_open(
                            ui.ctx().clone(),
                            ui.layer_id(),
                            egui::Id::new("diag_tooltip"),
                            egui::PopupAnchor::Pointer,
                        )
                        .show(|ui| {
                            for part in &tooltip_parts {
                                ui.label(part);
                            }
                        });
                    }
                }
            }
        }

        // Handle mouse wheel scrolling when hovering (doesn't require focus)
        // Note: We use explicit pointer position check instead of response.hovered() because
        // smooth_scroll_delta is a global value that persists when scrolling in other panels
        // (like file tree or preview). Checking rect.contains(pointer_pos) ensures we only
        // process scroll events when the mouse is actually over this editor's area.
        let pointer_over_editor = ui
            .input(|i| i.pointer.hover_pos())
            .map(|pos| rect.contains(pos))
            .unwrap_or(false);

        if pointer_over_editor {
            let ctrl_scroll_zoom: Option<bool> = ui.input(|i| {
                if !i.modifiers.command {
                    return None;
                }
                for event in &i.events {
                    if let egui::Event::MouseWheel { delta, .. } = event {
                        if delta.y.abs() > 0.01 {
                            return Some(delta.y > 0.0);
                        }
                    }
                }
                None
            });

            if let Some(zoom_in) = ctrl_scroll_zoom {
                if zoom_in {
                    egui::gui_zoom::zoom_in(ui.ctx());
                } else {
                    egui::gui_zoom::zoom_out(ui.ctx());
                }
            } else if !ui.input(|i| i.modifiers.shift) {
                let scroll_delta = ui.input(|i| i.smooth_scroll_delta);
                if scroll_delta.y.abs() > 0.01 {
                    // smooth_scroll_delta is already in points (pixel-equivalent units)
                    // Just apply sensitivity multiplier (scroll_lines = 3.0 is typical)
                    let scroll_lines = 3.0;
                    let scroll_amount = -scroll_delta.y * scroll_lines;
                    self.view.scroll_by(scroll_amount, total_lines);
                }
            }
        }

        // Handle keyboard input when focused
        if response.has_focus() {
            // Lock focus to prevent arrow keys from navigating to other widgets
            // This is essential for text editors - we want arrow keys to move the cursor,
            // not move focus to buttons/panels
            let event_filter = EventFilter {
                horizontal_arrows: true, // Capture left/right arrow keys
                vertical_arrows: true,   // Capture up/down arrow keys
                tab: true, // Capture tab to insert tab character instead of focus cycling
                escape: true, // Capture escape (we might use it later)
            };
            ui.memory_mut(|m| m.set_focus_lock_filter(response.id, event_filter));

            let events: Vec<egui::Event> = ui.input(|i| i.events.clone());

            for event in &events {
                // Skip MouseWheel events when pointer is not over the editor
                // or when Ctrl is held (Ctrl+scroll = zoom, handled above).
                if let egui::Event::MouseWheel { modifiers, .. } = event {
                    if !pointer_over_editor || modifiers.command {
                        continue;
                    }
                }

                // Handle IME events first (for CJK input)
                if let egui::Event::Ime(ime_event) = event {
                    self.handle_ime_event(ime_event);
                    continue;
                }

                // Skip keyboard and text events during active IME composition.
                // When composing (e.g., Chinese pinyin), keys like Backspace modify the
                // composition buffer inside the IME — they must not also modify editor text.
                if self.ime_enabled && self.ime_preedit.as_ref().is_some_and(|p| !p.is_empty()) {
                    if matches!(event, egui::Event::Key { .. } | egui::Event::Text(_)) {
                        continue;
                    }
                }

                // Handle egui's Copy/Cut events (generated by OS or egui itself)
                match event {
                    egui::Event::Copy => {
                        if self.has_any_selection() {
                            let text = self.selected_text();
                            ui.copy_text(text);
                        }
                        continue;
                    }
                    egui::Event::Cut => {
                        if self.has_any_selection() {
                            let dirty_span = self.selection_dirty_line_span();
                            let text = self.selected_text();
                            ui.copy_text(text);
                            self.delete_selection();
                            if let Some((start_line, end_line)) = dirty_span {
                                self.mark_lines_dirty(start_line, end_line);
                            }
                            self.reset_cursor_blink();
                        }
                        continue;
                    }
                    _ => {}
                }

                // Handle clipboard operations via Key events (fallback)
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                {
                    let ctrl_or_cmd = modifiers.ctrl || modifiers.command;

                    // Handle Escape (without modifiers) - clear extra cursors
                    if *key == egui::Key::Escape
                        && !ctrl_or_cmd
                        && !modifiers.shift
                        && !modifiers.alt
                    {
                        if self.has_multiple_cursors() {
                            self.clear_extra_cursors();
                            continue;
                        }
                    }

                    if ctrl_or_cmd {
                        match key {
                            egui::Key::A => {
                                // Select all
                                self.select_all();
                                continue;
                            }
                            egui::Key::C => {
                                // Copy - fallback if Event::Copy wasn't received
                                if self.has_any_selection() {
                                    let text = self.selected_text();
                                    ui.copy_text(text);
                                }
                                continue;
                            }
                            egui::Key::X => {
                                // Cut - fallback if Event::Cut wasn't received
                                if self.has_any_selection() {
                                    let dirty_span = self.selection_dirty_line_span();
                                    let text = self.selected_text();
                                    ui.copy_text(text);
                                    self.delete_selection();
                                    if let Some((start_line, end_line)) = dirty_span {
                                        self.mark_lines_dirty(start_line, end_line);
                                    }
                                    self.reset_cursor_blink();
                                    self.view.ensure_line_visible(
                                        self.primary_selection().head.line,
                                        self.buffer.line_count(),
                                    );
                                }
                                continue;
                            }
                            egui::Key::V => {
                                // Paste - handled via egui::Event::Paste below
                                // But we can also check clipboard directly
                                continue;
                            }
                            _ => {}
                        }
                    }
                }

                // ── Vim mode interception ─────────────────────────────────────
                // When Vim mode is active, route key events through VimState first.
                // In Normal/Visual mode most keys are consumed by Vim; in Insert
                // mode, only Escape is consumed (everything else passes through).
                if self.vim_mode_enabled {
                    // Vim intercepts Key events
                    if let egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } = event
                    {
                        let idx = self
                            .primary_selection_index
                            .min(self.selections.len().saturating_sub(1));
                        let mut sel = self
                            .selections
                            .get(idx)
                            .copied()
                            .unwrap_or_else(Selection::start);

                        let vim_result = self.vim_state.handle_key(
                            *key,
                            modifiers,
                            &mut self.buffer,
                            &mut sel,
                            &mut self.view,
                        );

                        if let Some(s) = self.selections.get_mut(idx) {
                            *s = sel;
                        }

                        match vim_result {
                            super::vim::VimKeyResult::Handled(result) => {
                                match result {
                                    InputResult::TextChanged => {
                                        let line = self.primary_selection().head.line;
                                        self.mark_lines_dirty(line, line);
                                        self.reset_cursor_blink();
                                        self.view
                                            .ensure_line_visible(line, self.buffer.line_count());
                                    }
                                    InputResult::CursorMoved => {
                                        self.reset_cursor_blink();
                                        self.view.ensure_line_visible(
                                            self.primary_selection().head.line,
                                            self.buffer.line_count(),
                                        );
                                    }
                                    _ => {}
                                }
                                continue;
                            }
                            super::vim::VimKeyResult::Consumed => {
                                continue;
                            }
                            super::vim::VimKeyResult::Passthrough => {
                                // Fall through to normal handling below
                            }
                        }
                    }

                    // In Normal/Visual mode, suppress text insertion events
                    if let egui::Event::Text(_) = event {
                        if !self.vim_state.should_insert_text() {
                            continue;
                        }
                    }
                }

                // Handle paste event - multi-cursor paste
                if let egui::Event::Paste(text) = event {
                    self.insert_text_at_all_cursors(text);
                    continue;
                }

                // Handle text input event - multi-cursor text insertion
                if let egui::Event::Text(text) = event {
                    if !text.is_empty() && text != "\n" && text != "\r" {
                        // Check for auto-close brackets (single character only)
                        if text.chars().count() == 1 {
                            let ch = text.chars().next().unwrap();
                            if self.handle_auto_close(ch) {
                                continue;
                            }
                        }
                        self.insert_text_at_all_cursors(text);
                        continue;
                    }
                }

                // Handle keyboard input for all cursors
                // Text-modifying keys (Backspace, Delete, Enter, Tab) need special handling
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                {
                    // Check for text-modifying keys that need multi-cursor handling
                    let is_text_modifying = matches!(
                        key,
                        egui::Key::Backspace
                            | egui::Key::Delete
                            | egui::Key::Enter
                            | egui::Key::Tab
                    );

                    if is_text_modifying && !modifiers.ctrl && !modifiers.command {
                        match key {
                            egui::Key::Tab => {
                                // Tab also prevents focus from cycling to other widgets.
                                self.handle_tab_key(modifiers.shift);
                                continue;
                            }
                            egui::Key::Enter => {
                                let eol = self.line_ending.as_str();
                                self.insert_text_at_all_cursors(eol);
                                continue;
                            }
                            egui::Key::Backspace => {
                                self.backspace_at_all_cursors();
                                continue;
                            }
                            egui::Key::Delete => {
                                self.delete_at_all_cursors();
                                continue;
                            }
                            _ => {}
                        }
                    }

                    // Handle navigation keys for all cursors
                    let is_navigation = matches!(
                        key,
                        egui::Key::ArrowLeft
                            | egui::Key::ArrowRight
                            | egui::Key::ArrowUp
                            | egui::Key::ArrowDown
                            | egui::Key::Home
                            | egui::Key::End
                    );

                    if is_navigation && self.has_multiple_cursors() {
                        self.move_all_cursors(*key, modifiers);
                        self.view.ensure_line_visible(
                            self.primary_selection().head.line,
                            self.buffer.line_count(),
                        );
                        continue;
                    }
                }

                // Handle remaining keyboard input (navigation, etc.) for primary selection only
                // Note: We take the selection out temporarily to satisfy the borrow checker
                let idx = self
                    .primary_selection_index
                    .min(self.selections.len().saturating_sub(1));
                let mut primary_sel = self
                    .selections
                    .get(idx)
                    .copied()
                    .unwrap_or_else(Selection::start);

                let result = InputHandler::handle_event_with_selection(
                    event,
                    &mut self.buffer,
                    &mut primary_sel,
                    &mut self.view,
                );

                // Put the modified selection back
                if let Some(sel) = self.selections.get_mut(idx) {
                    *sel = primary_sel;
                }

                match result {
                    InputResult::TextChanged => {
                        let line = self.primary_selection().head.line;
                        self.mark_lines_dirty(line, line);
                        self.reset_cursor_blink();
                        self.view
                            .ensure_line_visible(line, self.buffer.line_count());
                    }
                    InputResult::CursorMoved => {
                        // Reset cursor blink so cursor is visible immediately after movement
                        self.reset_cursor_blink();
                        // Ensure cursor is visible after movement
                        self.view.ensure_line_visible(
                            self.primary_selection().head.line,
                            self.buffer.line_count(),
                        );
                    }
                    InputResult::ViewScrolled => {
                        // View scrolled (mouse wheel) - no cursor adjustment needed
                        // The view has already been updated by the input handler
                    }
                    InputResult::NoChange => {}
                }
            }
        }

        // ═══════════════════════════════════════════════════════════════════════
        // Render scrollbars (using egui's animation system for consistency)
        // Scrollbars fade out completely when mouse leaves the editor area
        // ═══════════════════════════════════════════════════════════════════════
        let viewport_height = self.view.viewport_height();
        // Use smoothed content height for scrollbar to prevent jumping
        let scrollbar_height = self.view.scrollbar_content_height(total_lines);

        // Request repaint while scrollbar height is still smoothing toward target
        let actual_height = self.view.total_content_height(total_lines);
        if (scrollbar_height - actual_height).abs() > 1.0 {
            ui.ctx().request_repaint();
        }

        // Check if mouse is over the editor area (for scrollbar visibility)
        let mouse_over_editor = ui.rect_contains_pointer(rect);

        // Only show vertical scrollbar if content exceeds viewport
        if scrollbar_height > viewport_height && viewport_height > 0.0 {
            super::rendering::scrollbar::render_scrollbar(
                ui,
                &painter,
                response.id.with("v_scrollbar"),
                rect,
                true, // vertical
                gutter_width + gutter_padding + self.content_offset_x,
                viewport_height,
                scrollbar_height,
                self.view.current_scroll_y(),
                mouse_over_editor,
                |target_scroll| {
                    self.view.scroll_to_absolute(target_scroll, total_lines);
                },
            );
        }

        // Horizontal scrollbar (only when word wrap is off and content is wider)
        let text_viewport_width = text_area_width;
        if !effective_wrap_enabled
            && max_line_width > text_viewport_width
            && text_viewport_width > 0.0
        {
            super::rendering::scrollbar::render_scrollbar(
                ui,
                &painter,
                response.id.with("h_scrollbar"),
                rect,
                false, // horizontal
                gutter_width + gutter_padding + self.content_offset_x,
                text_viewport_width,
                max_line_width,
                self.view.horizontal_scroll(),
                mouse_over_editor,
                |target_scroll| {
                    self.view.set_horizontal_scroll(target_scroll);
                },
            );
        }

        // Render navigation buttons overlay (top-left corner)
        // These buttons allow quick jumping to top, middle, or bottom of the document
        let is_dark_mode = ui.visuals().dark_mode;
        let nav_action = render_nav_buttons(ui, rect, is_dark_mode);

        // Handle navigation button actions
        match nav_action {
            NavAction::Top => {
                // Jump to top: scroll to line 0, cursor at start
                self.view.scroll_to_line(0);
                self.set_cursor(Cursor::new(0, 0));
            }
            NavAction::Middle => {
                // Jump to middle: scroll to middle of document, cursor at that line
                let middle_line = total_lines / 2;
                self.view.scroll_to_center_line(middle_line, total_lines);
                self.set_cursor(Cursor::new(middle_line, 0));
            }
            NavAction::Bottom => {
                // Jump to bottom: scroll to last line, cursor at end
                let last_line = total_lines.saturating_sub(1);
                let last_col = self
                    .buffer
                    .get_line(last_line)
                    .map(|l| l.trim_end_matches(['\r', '\n']).chars().count())
                    .unwrap_or(0);
                self.view.scroll_to_line(
                    last_line
                        .saturating_sub(
                            (self.view.viewport_height() / self.view.line_height()) as usize,
                        )
                        .min(last_line),
                );
                self.set_cursor(Cursor::new(last_line, last_col));
            }
            NavAction::None => {}
        }

        // Right-click menu: egui's TextEdit/custom editor has no built-in one.
        response.context_menu(|ui| {
            let has_selection = self.has_any_selection();
            if ui
                .add_enabled(has_selection, egui::Button::new(t!("context_menu.copy")))
                .clicked()
            {
                ui.ctx().copy_text(self.selected_text());
                ui.close();
            }
            if ui
                .add_enabled(has_selection, egui::Button::new(t!("context_menu.cut")))
                .clicked()
            {
                ui.ctx().copy_text(self.selected_text());
                self.delete_selection();
                ui.close();
            }
            if ui.button(t!("context_menu.paste")).clicked() {
                if let Some(text) = crate::editor::read_clipboard_text() {
                    self.paste_text(&text);
                }
                ui.close();
            }
            ui.separator();
            if ui.button(t!("context_menu.select_all")).clicked() {
                self.select_all();
                ui.close();
            }
        });

        response
    }

    /// Marks the content as dirty, causing cache invalidation on next render.
    ///
    /// This performs a **full** invalidation (no line range).
    /// Prefer [`mark_lines_dirty`] when the affected line range is known.
    pub fn mark_dirty(&mut self) {
        self.content_dirty = true;
        self.dirty_range = None;
    }

    /// Marks specific lines as dirty for targeted cache invalidation.
    ///
    /// Accumulates into a single `(start, end)` range across multiple
    /// edits within the same frame; consumed by the next `ui()` call.
    pub(super) fn mark_lines_dirty(&mut self, start_line: usize, end_line: usize) {
        self.content_dirty = true;
        if let Some((ref mut s, ref mut e)) = self.dirty_range {
            *s = (*s).min(start_line);
            *e = (*e).max(end_line);
        } else {
            self.dirty_range = Some((start_line, end_line));
        }
    }

    /// Returns whether the content has been modified since the last frame.
    ///
    /// This flag is reset at the start of each `ui()` call and set to `true`
    /// if any edits occur during the frame. Use this after `ui()` returns to
    /// check if content changed and needs to be synced.
    ///
    /// # Performance
    /// This avoids expensive string comparison/conversion for large files.
    /// Only sync content when this returns `true`.
    #[must_use]
    pub fn is_content_dirty(&self) -> bool {
        self.content_dirty
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // Word Wrap Support (Phase 2)
    // ─────────────────────────────────────────────────────────────────────────────

    /// Returns whether word wrap is enabled.
    #[must_use]
    pub fn is_wrap_enabled(&self) -> bool {
        self.wrap_enabled
    }

    /// Enables word wrap.
    ///
    /// When enabled, long lines will wrap to fit within the available width.
    /// Horizontal scrolling is disabled when word wrap is on.
    ///
    /// # Note
    /// This invalidates the line cache and recalculates wrap info on next render.
    pub fn enable_wrap(&mut self) {
        if !self.wrap_enabled {
            self.wrap_enabled = true;
            self.line_cache.invalidate();
            self.view.clear_wrap_info();
            self.content_dirty = true;
        }
    }

    /// Disables word wrap.
    ///
    /// When disabled, long lines extend horizontally and can be scrolled.
    ///
    /// # Note
    /// This invalidates the line cache.
    pub fn disable_wrap(&mut self) {
        if self.wrap_enabled {
            self.wrap_enabled = false;
            self.view.disable_wrap();
            self.line_cache.invalidate();
            self.content_dirty = true;
        }
    }

    /// Sets word wrap enabled/disabled.
    pub fn set_wrap_enabled(&mut self, enabled: bool) {
        if enabled {
            self.enable_wrap();
        } else {
            self.disable_wrap();
        }
    }

    /// Sets the maximum wrap width in pixels.
    ///
    /// When set, text will wrap at this width or the available width,
    /// whichever is smaller. This is used to implement the "max line width"
    /// setting (e.g., 80 characters, 100 characters).
    ///
    /// # Arguments
    /// * `width` - Maximum width in pixels, or None for no limit
    pub fn set_max_wrap_width(&mut self, width: Option<f32>) {
        self.max_wrap_width = width;
    }

    /// Returns the maximum wrap width in pixels.
    #[must_use]
    pub fn max_wrap_width(&self) -> Option<f32> {
        self.max_wrap_width
    }

    /// Sets the horizontal offset for centering the reading column.
    ///
    /// When set to a positive value, the gutter and text are shifted right by
    /// `content_offset_x`, effectively centering the content.
    ///
    /// # Arguments
    /// * `offset` - Horizontal offset in pixels (0.0 for no centering)
    pub fn set_content_offset_x(&mut self, offset: f32) {
        self.content_offset_x = offset;
    }

    /// Returns the preferred column for vertical movement.
    #[must_use]
    pub fn preferred_column(&self) -> Option<usize> {
        self.preferred_column
    }

    /// Sets the preferred column for vertical movement.
    pub fn set_preferred_column(&mut self, column: Option<usize>) {
        self.preferred_column = column;
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // Syntax Highlighting (Phase 2)
    // ─────────────────────────────────────────────────────────────────────────────
    // Code Folding API (Phase 3)
    // ─────────────────────────────────────────────────────────────────────────────

    /// Returns a reference to the fold state.
    #[must_use]
    pub fn fold_state(&self) -> &FoldState {
        &self.fold_state
    }

    /// Returns a mutable reference to the fold state.
    pub fn fold_state_mut(&mut self) -> &mut FoldState {
        &mut self.fold_state
    }

    /// Sets the fold state (typically from external fold detection).
    pub fn set_fold_state(&mut self, fold_state: FoldState) {
        self.fold_state = fold_state;
    }

    /// Sets whether to show fold indicators in the gutter.
    pub fn set_show_fold_indicators(&mut self, show: bool) {
        self.show_fold_indicators = show;
    }

    /// Sets whether to show line numbers in the gutter.
    pub fn set_show_line_numbers(&mut self, show: bool) {
        self.show_line_numbers = show;
    }

    /// Sets whether auto-close brackets is enabled.
    ///
    /// When enabled, typing an opening bracket/quote automatically inserts
    /// the matching closing character and positions the cursor between them.
    ///
    /// Supported pairs: `()`, `[]`, `{}`, `''`, `""`, ``` `` ```
    ///
    /// Smart handling for quotes: Won't auto-close after alphanumeric characters
    /// (to avoid interfering with contractions like "don't").
    pub fn set_auto_close_brackets(&mut self, enabled: bool) {
        self.auto_close_brackets = enabled;
    }

    /// Configure Tab/Shift+Tab indentation.
    pub fn set_indent_options(&mut self, tab_size: usize, use_spaces: bool) {
        self.tab_size = tab_size.max(1);
        self.use_spaces_for_tab = use_spaces;
    }

    /// Enable/disable Linux middle-click primary-selection paste.
    pub fn set_middle_click_paste(&mut self, enabled: bool) {
        self.middle_click_paste_enabled = enabled;
    }

    /// Enables or disables Vim modal editing mode.
    /// When enabled, the editor uses Normal/Insert/Visual modes with Vim keybindings.
    /// When transitioning from enabled to disabled, resets Vim state to Normal mode.
    pub fn set_vim_mode(&mut self, enabled: bool) {
        if self.vim_mode_enabled && !enabled {
            self.vim_state = super::vim::VimState::new();
        }
        self.vim_mode_enabled = enabled;
    }

    /// Returns the current Vim mode if Vim editing is enabled.
    pub fn vim_mode(&self) -> Option<super::vim::VimMode> {
        if self.vim_mode_enabled {
            Some(self.vim_state.mode)
        } else {
            None
        }
    }

    /// Takes the fold toggle line if a fold was toggled this frame.
    /// Returns the line number where a fold was toggled, or None.
    /// This clears the value after reading.
    pub fn take_fold_toggle_line(&mut self) -> Option<usize> {
        self.fold_toggle_line.take()
    }

    /// Checks if a line is hidden by any collapsed fold.
    #[must_use]
    pub fn is_line_folded(&self, line: usize) -> bool {
        self.fold_state.is_line_hidden(line)
    }

    /// Toggles fold state at the given line (if it's a fold start line).
    /// Returns `true` if a fold was toggled.
    pub fn toggle_fold(&mut self, line: usize) -> bool {
        self.fold_state.toggle_at_line(line)
    }

    /// Reveals a line by expanding any fold that hides it.
    /// Returns `true` if any fold was expanded.
    pub fn reveal_line(&mut self, line: usize) -> bool {
        self.fold_state.reveal_line(line)
    }

    /// Folds all fold regions.
    pub fn fold_all(&mut self) {
        self.fold_state.fold_all();
    }

    /// Unfolds all fold regions.
    pub fn unfold_all(&mut self) {
        self.fold_state.unfold_all();
    }

    /// Returns lines that should show fold indicators in the gutter.
    /// Each tuple is (line_number, is_collapsed).
    #[must_use]
    pub fn fold_indicator_lines(&self) -> Vec<(usize, bool)> {
        self.fold_state.fold_indicator_lines()
    }

    /// Returns the number of visible lines (accounting for collapsed folds).
    #[must_use]
    pub fn visible_line_count(&self) -> usize {
        let total = self.buffer.line_count();
        let mut visible = 0;
        for line in 0..total {
            if !self.fold_state.is_line_hidden(line) {
                visible += 1;
            }
        }
        visible
    }

    /// Converts a visual line (accounting for folds) to a document line.
    #[must_use]
    pub fn visual_to_document_line(&self, visual_line: usize) -> usize {
        self.fold_state.visual_to_document_line(visual_line)
    }

    /// Converts a document line to a visual line (accounting for folds).
    #[must_use]
    pub fn document_to_visual_line(&self, doc_line: usize) -> usize {
        self.fold_state.document_to_visual_line(doc_line)
    }

    /// Adjusts cursor position to skip folded regions.
    ///
    /// If the cursor is on a hidden line (inside a collapsed fold),
    /// moves it to the next visible line.
    pub fn adjust_cursor_for_folds(&mut self) {
        let cursor = self.primary_selection().head;
        if self.fold_state.is_line_hidden(cursor.line) {
            // Find the next visible line
            let total_lines = self.buffer.line_count();
            let mut new_line = cursor.line;

            // Try moving down first
            while new_line < total_lines && self.fold_state.is_line_hidden(new_line) {
                new_line += 1;
            }

            // If we hit the end, try moving up
            if new_line >= total_lines {
                new_line = cursor.line;
                while new_line > 0 && self.fold_state.is_line_hidden(new_line) {
                    new_line -= 1;
                }
            }

            // Clamp column to new line length
            let new_col = cursor.column.min(
                self.buffer
                    .get_line(new_line)
                    .map(|l| l.trim_end_matches(['\r', '\n']).chars().count())
                    .unwrap_or(0),
            );

            *self.primary_selection_mut() = Selection::collapsed(Cursor::new(new_line, new_col));
        }
    }

    /// Gets the next visible line after the given line (accounting for folds).
    /// Returns None if there is no visible line after.
    #[must_use]
    pub fn next_visible_line(&self, line: usize) -> Option<usize> {
        let total_lines = self.buffer.line_count();
        let mut next = line + 1;
        while next < total_lines {
            if !self.fold_state.is_line_hidden(next) {
                return Some(next);
            }
            next += 1;
        }
        None
    }

    /// Gets the previous visible line before the given line (accounting for folds).
    /// Returns None if there is no visible line before.
    #[must_use]
    pub fn prev_visible_line(&self, line: usize) -> Option<usize> {
        if line == 0 {
            return None;
        }
        let mut prev = line - 1;
        loop {
            if !self.fold_state.is_line_hidden(prev) {
                return Some(prev);
            }
            if prev == 0 {
                return None;
            }
            prev -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::editing::should_publish_primary;
    use super::*;
    use egui::ImeEvent;

    #[test]
    fn test_ime_preedit_then_commit_inserts_text() {
        let mut editor = MDOxideEditor::new();

        editor.handle_ime_event(&ImeEvent::Enabled);
        assert!(editor.ime_enabled);

        editor.handle_ime_event(&ImeEvent::Preedit("ni hao".to_string()));
        assert_eq!(editor.ime_preedit_text(), Some("ni hao"));
        assert!(editor.is_ime_active());
        assert_eq!(
            editor.buffer.to_string(),
            "",
            "preedit must not enter the buffer"
        );

        editor.handle_ime_event(&ImeEvent::Commit("你好".to_string()));
        assert!(!editor.ime_enabled);
        assert!(!editor.is_ime_active());
        assert_eq!(editor.ime_preedit_text(), None);
        assert_eq!(editor.buffer.to_string(), "你好");
        assert_eq!(editor.cursor(), Cursor::new(0, 2));
        assert_eq!(editor.take_ime_committed_text(), Some("你好".to_string()));
        assert_eq!(editor.take_ime_committed_text(), None);
    }

    #[test]
    fn test_ime_empty_preedit_cancels_composition_only() {
        let mut editor = MDOxideEditor::from_string("abc");

        editor.handle_ime_event(&ImeEvent::Enabled);
        editor.handle_ime_event(&ImeEvent::Preedit("ni".to_string()));
        assert!(editor.is_ime_active());

        editor.handle_ime_event(&ImeEvent::Preedit(String::new()));
        assert_eq!(editor.ime_preedit_text(), None);
        assert!(
            editor.ime_enabled,
            "cancelling a composition must not disable the IME"
        );
        assert_eq!(editor.buffer.to_string(), "abc");
    }

    #[test]
    fn test_ime_commit_replaces_selection() {
        let mut editor = MDOxideEditor::from_string("hello world");
        editor.set_selection(Selection::new(Cursor::new(0, 0), Cursor::new(0, 5)));

        editor.handle_ime_event(&ImeEvent::Enabled);
        editor.handle_ime_event(&ImeEvent::Preedit("ni".to_string()));
        editor.handle_ime_event(&ImeEvent::Commit("你好".to_string()));

        assert_eq!(editor.buffer.to_string(), "你好 world");
        assert_eq!(editor.cursor(), Cursor::new(0, 2));
        assert!(!editor.has_selection());
    }

    #[test]
    fn test_ime_disabled_clears_state_without_inserting() {
        let mut editor = MDOxideEditor::from_string("abc");
        editor.set_cursor(Cursor::new(0, 3));

        editor.handle_ime_event(&ImeEvent::Enabled);
        editor.handle_ime_event(&ImeEvent::Preedit("ni".to_string()));
        editor.handle_ime_event(&ImeEvent::Disabled);

        assert!(!editor.ime_enabled);
        assert_eq!(editor.ime_preedit_text(), None);
        assert_eq!(editor.buffer.to_string(), "abc");
    }

    #[test]
    fn test_ime_consecutive_compositions() {
        let mut editor = MDOxideEditor::new();

        // egui-winit sends Disabled after every Commit and Enabled again before
        // the next Preedit; two committed words must both reach the buffer.
        for committed in ["你好", "世界"] {
            editor.handle_ime_event(&ImeEvent::Enabled);
            editor.handle_ime_event(&ImeEvent::Preedit("shu ru".to_string()));
            editor.handle_ime_event(&ImeEvent::Commit(committed.to_string()));
            editor.handle_ime_event(&ImeEvent::Disabled);
        }

        assert_eq!(editor.buffer.to_string(), "你好世界");
        assert_eq!(editor.cursor(), Cursor::new(0, 4));
    }

    #[test]
    fn test_ime_ui_paints_preedit_and_sets_candidate_rect() {
        let ctx = egui::Context::default();
        let mut editor = MDOxideEditor::from_string("abc");
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let click_pos = egui::pos2(200.0, 120.0);

        let run_editor =
            |ctx: &egui::Context, editor: &mut MDOxideEditor, events: Vec<egui::Event>| {
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        let ctx = ui.ctx().clone();
                        egui::CentralPanel::default().show_inside(ui, |ui| {
                            editor.ui(&ctx, ui);
                        });
                    },
                )
            };

        // Frame 1: lay the editor out so egui knows its interact rect.
        let _ = run_editor(&ctx, &mut editor, Vec::new());

        // Frame 2: click inside the editor to give it keyboard focus.
        let _ = run_editor(
            &ctx,
            &mut editor,
            vec![
                egui::Event::PointerMoved(click_pos),
                egui::Event::PointerButton {
                    pos: click_pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::default(),
                },
                egui::Event::PointerButton {
                    pos: click_pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
        assert!(
            ctx.memory(|m| m.focused()).is_some(),
            "clicking the editor must focus it"
        );

        // Put the caret at the start so the commit position is deterministic.
        editor.set_cursor(Cursor::start());

        // Frame 3: start composing. Input events are handled after the paint
        // pass, so the preedit itself shows up in the next frame's shapes.
        let _ = run_editor(
            &ctx,
            &mut editor,
            vec![
                egui::Event::Ime(egui::ImeEvent::Enabled),
                egui::Event::Ime(egui::ImeEvent::Preedit("ni hao".to_string())),
            ],
        );
        assert!(editor.is_ime_active(), "preedit state should be active");

        // Frame 4: paint the preedit and publish the candidate-window rect.
        let output = run_editor(&ctx, &mut editor, Vec::new());

        fn shape_contains_text(shape: &egui::Shape, needle: &str) -> bool {
            match shape {
                egui::Shape::Text(text) => text.galley.text().contains(needle),
                egui::Shape::Vec(shapes) => shapes
                    .iter()
                    .any(|shape| shape_contains_text(shape, needle)),
                _ => false,
            }
        }

        let preedit_painted = output
            .shapes
            .iter()
            .any(|clipped| shape_contains_text(&clipped.shape, "ni hao"));
        assert!(preedit_painted, "preedit text should be painted");

        let ime_output = output
            .platform_output
            .ime
            .expect("IME output must carry a candidate-window rect");
        assert!(ime_output.rect.width() > 0.0);
        assert!(ime_output.cursor_rect.width() > 0.0);

        // Frame 5: commit. The text lands in the buffer exactly once.
        let _ = run_editor(
            &ctx,
            &mut editor,
            vec![egui::Event::Ime(egui::ImeEvent::Commit("你好".to_string()))],
        );

        assert_eq!(editor.buffer.to_string(), "你好abc");
        assert!(!editor.is_ime_active());
    }

    #[test]
    fn test_new_editor() {
        let editor = MDOxideEditor::new();
        assert!(editor.is_empty());
        assert_eq!(editor.line_count(), 1); // Empty buffer has 1 line
        assert_eq!(editor.cursor(), Cursor::start());
        assert!(!editor.has_selection());
    }

    #[test]
    fn test_from_string() {
        let editor = MDOxideEditor::from_string("Hello\nWorld\nTest");
        assert!(!editor.is_empty());
        assert_eq!(editor.line_count(), 3);
    }

    #[test]
    fn test_from_string_empty() {
        let editor = MDOxideEditor::from_string("");
        assert!(editor.is_empty());
        assert_eq!(editor.line_count(), 1);
    }

    #[test]
    fn test_default() {
        let editor = MDOxideEditor::default();
        assert!(editor.is_empty());
    }

    #[test]
    fn test_set_cursor() {
        let mut editor = MDOxideEditor::from_string("Hello\nWorld");

        // Normal set
        editor.set_cursor(Cursor::new(1, 3));
        assert_eq!(editor.cursor(), Cursor::new(1, 3));
        assert!(!editor.has_selection()); // set_cursor collapses selection

        // Clamp to valid line
        editor.set_cursor(Cursor::new(100, 0));
        assert_eq!(editor.cursor().line, 1); // Clamped to last line

        // Clamp to valid column
        editor.set_cursor(Cursor::new(0, 100));
        assert_eq!(editor.cursor().column, 5); // "Hello" has 5 chars
    }

    #[test]
    fn test_selection() {
        let mut editor = MDOxideEditor::from_string("Hello\nWorld");

        // Set a selection
        let sel = Selection::new(Cursor::new(0, 0), Cursor::new(0, 5));
        editor.set_selection(sel);

        assert!(editor.has_selection());
        assert_eq!(editor.selection().anchor, Cursor::new(0, 0));
        assert_eq!(editor.selection().head, Cursor::new(0, 5));
        assert_eq!(editor.cursor(), Cursor::new(0, 5)); // cursor is head
    }

    #[test]
    fn test_selected_text() {
        let mut editor = MDOxideEditor::from_string("Hello World");

        // No selection
        assert_eq!(editor.selected_text(), "");

        // Select "Hello"
        editor.set_selection(Selection::new(Cursor::new(0, 0), Cursor::new(0, 5)));
        assert_eq!(editor.selected_text(), "Hello");

        // Select "World"
        editor.set_selection(Selection::new(Cursor::new(0, 6), Cursor::new(0, 11)));
        assert_eq!(editor.selected_text(), "World");
    }

    #[test]
    fn test_selected_text_multiline() {
        let mut editor = MDOxideEditor::from_string("Hello\nWorld\nTest");

        // Select from "ello" to "Wor"
        editor.set_selection(Selection::new(Cursor::new(0, 1), Cursor::new(1, 3)));
        assert_eq!(editor.selected_text(), "ello\nWor");
    }

    #[test]
    fn test_selected_text_multi_cursor() {
        let mut editor = MDOxideEditor::from_string("alpha\nbeta\ngamma");

        editor.set_selection(Selection::new(Cursor::new(0, 0), Cursor::new(0, 5)));
        editor.add_selection(Selection::new(Cursor::new(1, 0), Cursor::new(1, 4)));
        editor.add_selection(Selection::new(Cursor::new(2, 0), Cursor::new(2, 5)));

        assert!(editor.has_multiple_cursors());
        assert!(editor.has_any_selection());
        assert_eq!(editor.selected_text(), "alpha\nbeta\ngamma");
    }

    #[test]
    fn test_delete_selection() {
        let mut editor = MDOxideEditor::from_string("Hello World");

        // No selection - should return false
        assert!(!editor.delete_selection());
        assert_eq!(editor.buffer().to_string(), "Hello World");

        // Select and delete "Hello "
        editor.set_selection(Selection::new(Cursor::new(0, 0), Cursor::new(0, 6)));
        assert!(editor.delete_selection());
        assert_eq!(editor.buffer().to_string(), "World");
        assert!(!editor.has_selection());
        assert_eq!(editor.cursor(), Cursor::new(0, 0));
    }

    #[test]
    fn test_set_font_size() {
        let mut editor = MDOxideEditor::new();

        editor.set_font_size(16.0);
        assert!((editor.font_size() - 16.0).abs() < 0.01);

        // Clamp to minimum
        editor.set_font_size(4.0);
        assert!((editor.font_size() - 8.0).abs() < 0.01);

        // Clamp to maximum
        editor.set_font_size(100.0);
        assert!((editor.font_size() - 72.0).abs() < 0.01);
    }

    #[test]
    fn test_buffer_access() {
        let mut editor = MDOxideEditor::from_string("Test");

        // Read access
        assert_eq!(editor.buffer().line_count(), 1);

        // Mutable access marks dirty
        {
            let _buffer = editor.buffer_mut();
        }
        // content_dirty is internal, but we can verify by checking the effect
    }

    #[test]
    fn test_view_access() {
        let mut editor = MDOxideEditor::new();

        // Default view
        assert_eq!(editor.view().first_visible_line(), 0);

        // Modify view
        editor.view_mut().scroll_to_line(5);
        assert_eq!(editor.view().first_visible_line(), 5);
    }

    #[test]
    fn test_mark_dirty() {
        let mut editor = MDOxideEditor::new();
        editor.mark_dirty();
        // Internal state change, verified by cache invalidation on next ui() call
    }

    #[test]
    fn test_large_buffer() {
        // Create a buffer with 1000 lines
        let content: String = (0..1000).map(|i| format!("Line {i}\n")).collect();
        let editor = MDOxideEditor::from_string(&content);

        assert_eq!(editor.line_count(), 1001); // 1000 lines + 1 from trailing newline
    }

    #[test]
    fn test_unicode_content() {
        let editor = MDOxideEditor::from_string("こんにちは\n世界\n🌍🌎🌏");
        assert_eq!(editor.line_count(), 3);
    }

    #[test]
    fn test_cursor_with_unicode() {
        let mut editor = MDOxideEditor::from_string("こんにちは");

        // Set cursor to middle of Japanese text
        editor.set_cursor(Cursor::new(0, 2));
        assert_eq!(editor.cursor().column, 2);

        // Set cursor beyond line length (should clamp)
        editor.set_cursor(Cursor::new(0, 100));
        assert_eq!(editor.cursor().column, 5); // 5 Japanese characters
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // Phase 1: Viewport Rendering Tests (Task 7)
    // ─────────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_fixed_line_height() {
        // 15px text at MarkText's 1.6 line-height
        assert!((FIXED_LINE_HEIGHT - 24.0).abs() < 0.01);
    }

    #[test]
    fn test_view_visible_line_range_large_file() {
        // Create a buffer with 100,000 lines (simulating large file)
        let content: String = (0..100_000).map(|i| format!("Line {i}\n")).collect();
        let mut editor = MDOxideEditor::from_string(&content);

        // Set up viewport: 400px height with 20px line height = ~20 visible lines
        editor.view.update_viewport(400.0);
        editor.view.set_line_height(FIXED_LINE_HEIGHT);

        let total_lines = editor.line_count();
        let (start, end) = editor.view.get_visible_line_range(total_lines);

        // With overscan of 5, we should have:
        // 20 visible lines + 5 overscan above + 5 overscan below = 25-30 lines max
        let rendered_lines = end - start;
        assert!(
            rendered_lines <= 30,
            "Should render ~20-30 lines, not {rendered_lines}"
        );
        assert!(
            rendered_lines >= 20,
            "Should render at least 20 lines for 400px viewport"
        );

        // Verify we're NOT rendering all 100k lines
        assert!(
            rendered_lines < 100,
            "Should only render visible lines, not all {total_lines}"
        );
    }

    #[test]
    fn test_view_visible_line_range_scrolled() {
        let content: String = (0..1000).map(|i| format!("Line {i}\n")).collect();
        let mut editor = MDOxideEditor::from_string(&content);

        // Set up viewport and scroll to middle
        editor.view.update_viewport(400.0);
        editor.view.set_line_height(FIXED_LINE_HEIGHT);
        editor.view.scroll_to_line(500);

        let total_lines = editor.line_count();
        let (start, end) = editor.view.get_visible_line_range(total_lines);

        // Verify we're rendering lines around position 500
        assert!(
            start >= 495 - 5,
            "Start should be near 495 (500 - overscan)"
        );
        assert!(
            end <= 520 + 5,
            "End should be near 520 (500 + visible + overscan)"
        );

        // Verify range makes sense
        assert!(start < end, "Start should be less than end");
        let rendered = end - start;
        assert!(rendered <= 35, "Should render ~30 lines with overscan");
    }

    #[test]
    fn test_horizontal_scroll_offset() {
        let mut editor = MDOxideEditor::from_string("Short line\nThis is a very long line that extends far to the right and would require horizontal scrolling to see fully");

        // Default horizontal scroll should be 0
        assert!((editor.view.horizontal_scroll() - 0.0).abs() < 0.01);

        // Set horizontal scroll
        editor.view.set_horizontal_scroll(150.0);
        assert!((editor.view.horizontal_scroll() - 150.0).abs() < 0.01);

        // Negative values should be clamped to 0
        editor.view.set_horizontal_scroll(-50.0);
        assert!((editor.view.horizontal_scroll() - 0.0).abs() < 0.01);
    }

    #[test]
    fn test_view_line_to_pixel_alignment() {
        let mut editor = MDOxideEditor::from_string("Line 1\nLine 2\nLine 3\nLine 4\nLine 5");

        editor.view.set_line_height(FIXED_LINE_HEIGHT);
        editor.view.scroll_to_line(0);

        // Line 0 should be at y=0
        assert!((editor.view.line_to_pixel(0) - 0.0).abs() < 0.01);

        // Line 1 should be at y=FIXED_LINE_HEIGHT
        assert!((editor.view.line_to_pixel(1) - FIXED_LINE_HEIGHT).abs() < 0.01);

        // Line 2 should be at y=2 * FIXED_LINE_HEIGHT
        assert!((editor.view.line_to_pixel(2) - 2.0 * FIXED_LINE_HEIGHT).abs() < 0.01);

        // Line 4 should be at y=4 * FIXED_LINE_HEIGHT
        assert!((editor.view.line_to_pixel(4) - 4.0 * FIXED_LINE_HEIGHT).abs() < 0.01);
    }

    #[test]
    fn test_view_pixel_to_line_conversion() {
        let mut editor = MDOxideEditor::from_string("Line 1\nLine 2\nLine 3");

        editor.view.set_line_height(FIXED_LINE_HEIGHT);
        editor.view.scroll_to_line(0);

        // Pixel 0 should be line 0
        assert_eq!(editor.view.pixel_to_line(0.0), 0);

        // Just above the second line still belongs to line 0
        assert_eq!(editor.view.pixel_to_line(FIXED_LINE_HEIGHT - 1.0), 0);

        // Exactly at the second line boundary
        assert_eq!(editor.view.pixel_to_line(FIXED_LINE_HEIGHT), 1);

        // Two lines down
        assert_eq!(editor.view.pixel_to_line(2.0 * FIXED_LINE_HEIGHT), 2);
    }

    #[test]
    fn test_long_lines_content() {
        // Create content with very long lines (simulating code with no wrapping)
        let long_line = "x".repeat(500); // 500 character line
        let content = format!("{long_line}\nShort\n{long_line}");
        let editor = MDOxideEditor::from_string(&content);

        assert_eq!(editor.line_count(), 3);

        // Verify the buffer stores long lines correctly
        if let Some(line) = editor.buffer.get_line(0) {
            let line_len = line.trim_end_matches(['\r', '\n']).chars().count();
            assert_eq!(line_len, 500, "First line should have 500 characters");
        }
    }

    #[test]
    fn test_ensure_line_visible() {
        let content: String = (0..100).map(|i| format!("Line {i}\n")).collect();
        let mut editor = MDOxideEditor::from_string(&content);

        // Set up a small viewport
        editor.view.update_viewport(200.0);
        editor.view.set_line_height(FIXED_LINE_HEIGHT); // 10 visible lines

        // Start at top
        editor.view.scroll_to_line(0);

        // Line 5 is visible, should return false (no scroll needed)
        let scrolled = editor.view.ensure_line_visible(5, 101);
        assert!(!scrolled, "Line 5 should be visible from line 0");

        // Line 50 is not visible, should scroll
        let scrolled = editor.view.ensure_line_visible(50, 101);
        assert!(scrolled, "Line 50 should require scrolling");
        assert!(
            editor.view.is_line_visible(50, 101),
            "Line 50 should now be visible"
        );
    }

    #[test]
    fn test_scroll_by_incremental() {
        let content: String = (0..100).map(|i| format!("Line {i}\n")).collect();
        let mut editor = MDOxideEditor::from_string(&content);

        editor.view.update_viewport(200.0);
        editor.view.set_line_height(FIXED_LINE_HEIGHT);
        editor.view.scroll_to_line(0);

        // Scroll down by one line
        editor.view.scroll_by(FIXED_LINE_HEIGHT, 101);
        assert_eq!(editor.view.first_visible_line(), 1);

        // Scroll down by 3 more lines
        editor.view.scroll_by(3.0 * FIXED_LINE_HEIGHT, 101);
        assert_eq!(editor.view.first_visible_line(), 4);

        // Scroll up by 2 lines
        editor.view.scroll_by(-2.0 * FIXED_LINE_HEIGHT, 101);
        assert_eq!(editor.view.first_visible_line(), 2);
    }

    #[test]
    fn test_primary_selection_publish_debounce() {
        use std::time::Duration;
        assert!(should_publish_primary(None, "hello", None));
        assert!(!should_publish_primary(Some("hello"), "hello", None));
        assert!(!should_publish_primary(None, "", None));
        assert!(!should_publish_primary(
            Some("old"),
            "new",
            Some(Duration::from_millis(100))
        ));
        assert!(should_publish_primary(
            Some("old"),
            "new",
            Some(Duration::from_millis(150))
        ));
    }

    #[test]
    fn test_tab_indents_selected_lines_without_replacing_text() {
        let mut editor = MDOxideEditor::from_string("a\nb");
        editor.set_indent_options(4, true);
        editor.selections = vec![Selection::new(
            Cursor { line: 0, column: 0 },
            Cursor { line: 1, column: 1 },
        )];

        editor.handle_tab_key(false);
        assert_eq!(editor.buffer.slice(0, editor.buffer.len()), "    a\n    b");
    }

    #[test]
    fn test_shift_tab_outdents_lines() {
        let mut editor = MDOxideEditor::from_string("    a\n\tb");
        editor.set_indent_options(4, true);
        editor.selections = vec![Selection::new(
            Cursor { line: 0, column: 0 },
            Cursor { line: 1, column: 2 },
        )];

        editor.handle_tab_key(true);
        assert_eq!(editor.buffer.slice(0, editor.buffer.len()), "a\nb");
    }

    #[test]
    fn test_tab_with_collapsed_caret_inserts_indent_unit() {
        let mut editor = MDOxideEditor::from_string("ab");
        editor.set_indent_options(2, true);
        editor.selections = vec![Selection::collapsed(Cursor { line: 0, column: 1 })];

        editor.handle_tab_key(false);
        assert_eq!(editor.buffer.slice(0, editor.buffer.len()), "a  b");
    }

    #[test]
    fn test_ime_commit_newline_clears_preedit_and_disables_ime() {
        let mut editor = MDOxideEditor::from_string("abc");
        editor.handle_ime_event(&ImeEvent::Enabled);
        editor.handle_ime_event(&ImeEvent::Preedit("ni".to_string()));
        assert!(editor.is_ime_active());

        editor.handle_ime_event(&ImeEvent::Commit("\n".to_string()));
        assert!(!editor.ime_enabled);
        assert_eq!(editor.ime_preedit_text(), None);
        assert!(!editor.is_ime_active());
        assert_eq!(editor.buffer.to_string(), "abc");

        editor.handle_ime_event(&ImeEvent::Enabled);
        editor.handle_ime_event(&ImeEvent::Preedit("hao".to_string()));
        editor.handle_ime_event(&ImeEvent::Commit("\r".to_string()));
        assert!(!editor.ime_enabled);
        assert_eq!(editor.ime_preedit_text(), None);
    }

    #[test]
    fn test_ime_reset_on_focus_loss() {
        let mut editor = MDOxideEditor::from_string("abc");
        editor.handle_ime_event(&ImeEvent::Enabled);
        editor.handle_ime_event(&ImeEvent::Preedit("zhong".to_string()));
        assert!(editor.is_ime_active());

        editor.reset_ime_state();
        assert!(!editor.ime_enabled);
        assert_eq!(editor.ime_preedit_text(), None);
        assert!(!editor.is_ime_active());
    }

    #[test]
    fn test_multi_cursor_insert_and_delete_coordinates() {
        let mut editor = MDOxideEditor::from_string("ab cd\nef gh");
        editor.selections = vec![
            Selection::collapsed(Cursor::new(0, 1)),
            Selection::collapsed(Cursor::new(0, 4)),
            Selection::collapsed(Cursor::new(1, 2)),
        ];
        editor.insert_text_at_all_cursors("XY");
        assert_eq!(editor.buffer.to_string(), "aXYb cXYd\nefXY gh");
        assert_eq!(editor.selections[0].head, Cursor::new(0, 3));
        assert_eq!(editor.selections[1].head, Cursor::new(0, 8));
        assert_eq!(editor.selections[2].head, Cursor::new(1, 4));
        assert!(editor.dirty_range.is_some());

        // Cross-line + same-line multi-selection deletion
        let mut editor2 = MDOxideEditor::from_string("hello\nworld\nabcdef");
        editor2.selections = vec![
            Selection::new(Cursor::new(0, 2), Cursor::new(1, 3)),
            Selection::new(Cursor::new(1, 4), Cursor::new(1, 5)),
        ];
        assert!(editor2.delete_selection());
        assert_eq!(editor2.buffer.to_string(), "hel\nabcdef");
        assert_eq!(editor2.selections[0].head, Cursor::new(0, 2));
        assert_eq!(editor2.selections[1].head, Cursor::new(0, 3));
    }

    #[test]
    fn test_handle_auto_close_wrap_selection() {
        let mut editor = MDOxideEditor::from_string("hello world");
        editor.set_auto_close_brackets(true);
        editor.selections = vec![Selection::new(Cursor::new(0, 0), Cursor::new(0, 5))];

        assert!(editor.handle_auto_close('*'));
        assert_eq!(editor.buffer.to_string(), "*hello* world");
        assert_eq!(
            editor.selections[0],
            Selection::new(Cursor::new(0, 1), Cursor::new(0, 6))
        );

        assert!(editor.handle_auto_close('*'));
        assert_eq!(editor.buffer.to_string(), "**hello** world");
        assert_eq!(
            editor.selections[0],
            Selection::new(Cursor::new(0, 2), Cursor::new(0, 7))
        );

        assert!(editor.handle_auto_close('('));
        assert_eq!(editor.buffer.to_string(), "**(hello)** world");
    }
}
