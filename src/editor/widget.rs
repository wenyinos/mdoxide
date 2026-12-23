//! Text editor widget for MDOxide
//!
//! This module implements the main text editor widget using the custom
//! MDOxideEditor, which provides high performance for large files through
//! virtual scrolling and rope-based text storage.

use crate::config::{EditorFont, MaxLineWidth};
use crate::state::Tab;
use crate::theme::ThemeColors;
use eframe::egui::{self, Ui};
use log::debug;
use std::collections::HashMap;
use std::path::PathBuf;

use super::mdoxide::MDOxideEditor;

// ─────────────────────────────────────────────────────────────────────────────
// MDOxideEditor Storage
// ─────────────────────────────────────────────────────────────────────────────

/// Storage for MDOxideEditor instances, keyed by tab ID.
///
/// This is stored in egui's memory to persist across frames.
/// Each tab gets its own MDOxideEditor instance.
#[derive(Clone, Default)]
struct MDOxideEditorStorage {
    /// Map from tab ID to MDOxideEditor instance
    editors: HashMap<usize, MDOxideEditor>,
    /// Document revision each editor buffer was synced to.
    content_versions: HashMap<usize, u64>,
    /// Cached `matches_version` for each tab's `editor.search_matches`.
    search_matches_versions: HashMap<usize, u64>,
}

/// Computes a lightweight fingerprint for the current search match list.
fn hash_search_matches(content_version: u64, matches: &[(usize, usize)]) -> u64 {
    let mut h = content_version ^ (matches.len() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    for &(s, e) in matches {
        h = h.wrapping_mul(0x0000_0100_0000_01b3) ^ (s as u64);
        h = h.wrapping_mul(0x0000_0100_0000_01b3) ^ (e as u64);
    }
    h
}

/// Gets mutable access to a MDOxideEditor by tab ID.
///
/// This function provides a way to access and mutate a MDOxideEditor instance
/// from outside the widget rendering code (e.g., from app.rs handlers).
///
/// # Arguments
/// * `ctx` - The egui context (needed to access egui's data storage)
/// * `tab_id` - The ID of the tab whose editor to access
/// * `f` - A closure that receives mutable access to the editor
///
/// # Returns
/// `Some(R)` if the editor exists and the closure completed, `None` if no editor
/// exists for the given tab ID.
///
/// # Example
/// ```rust,ignore
/// let replaced = get_mdoxide_editor_mut(ctx, tab_id, |editor| {
///     editor.replace_current_match("replacement")
/// });
/// ```
pub fn get_mdoxide_editor_mut<R, F>(ctx: &egui::Context, tab_id: usize, f: F) -> Option<R>
where
    F: FnOnce(&mut MDOxideEditor) -> R,
{
    ctx.data_mut(|data| {
        let storage = data.get_temp_mut_or_default::<MDOxideEditorStorage>(egui::Id::NULL);
        storage.editors.get_mut(&tab_id).map(f)
    })
}

/// Updates the stored `content_version` for a tab's `MDOxideEditor`.
///
/// Call this after mutating `MDOxideEditor`'s buffer directly (e.g., replaying
/// undo/redo operations) so the next frame's `EditorWidget::show` recognizes
/// that the editor buffer already matches `tab.content_version()`.
pub fn sync_mdoxide_editor_version(ctx: &egui::Context, tab_id: usize, version: u64) {
    ctx.data_mut(|data| {
        let storage = data.get_temp_mut_or_default::<MDOxideEditorStorage>(egui::Id::NULL);
        storage.content_versions.insert(tab_id, version);
    });
}

/// Removes the MDOxideEditor instance for a closed tab, freeing its memory.
///
/// This should be called when a tab is closed to prevent memory retention.
/// Each MDOxideEditor contains:
/// - `TextBuffer` (rope-based storage, can be 100MB+ for large files)
/// - `LineCache` (up to 200 cached galleys)
/// - `EditHistory` (undo/redo operation stacks)
///
/// Without cleanup, these remain in egui's memory indefinitely.
///
/// # Arguments
/// * `ctx` - The egui context
/// * `tab_id` - The ID of the tab being closed
///
/// # Example
/// ```rust,ignore
/// // In tab close handler:
/// state.close_tab(index);
/// cleanup_mdoxide_editor(ctx, tab_id);
/// ```
pub fn cleanup_mdoxide_editor(ctx: &egui::Context, tab_id: usize) {
    ctx.data_mut(|data| {
        let storage = data.get_temp_mut_or_default::<MDOxideEditorStorage>(egui::Id::NULL);
        if let Some(mut editor) = storage.editors.remove(&tab_id) {
            let buffer_chars = editor.buffer.len();
            let cache_entries = editor.line_cache.len();

            // Explicitly clear large data structures before drop
            // This helps the allocator reclaim memory more efficiently
            editor.line_cache.invalidate();
            editor.search_matches.clear();
            editor.search_matches.shrink_to_fit();

            log::info!(
                "Cleaned up MDOxideEditor for tab {}: buffer={} chars, cache={} entries",
                tab_id,
                buffer_chars,
                cache_entries
            );
            // editor is dropped here, freeing TextBuffer (Rope) and remaining fields
        }
        storage.content_versions.remove(&tab_id);
        storage.search_matches_versions.remove(&tab_id);
    });
}

/// File size threshold above which some features are disabled (5MB)
const LARGE_FILE_THRESHOLD: usize = crate::config::EDITOR_LARGE_BYTES;

/// Result of showing the editor widget.
pub struct EditorOutput {
    /// Whether the content was modified.
    pub changed: bool,
    /// Whether Ctrl+Click was detected (for adding cursors).
    pub ctrl_click_pos: Option<usize>,
    /// Line where fold toggle was clicked (if any).
    pub fold_toggle_line: Option<usize>,
    /// Text committed via IME that may need CJK font loading.
    /// Caller should check this and load fonts if CJK characters are detected.
    pub ime_committed_text: Option<String>,
    // ─────────────────────────────────────────────────────────────────────────
    // Scroll Metrics (for sync scrolling)
    // ─────────────────────────────────────────────────────────────────────────
    /// Total scroll offset in pixels (wrap-aware absolute Y from ViewState).
    pub scroll_offset: f32,
    /// Top-of-viewport source line (1-indexed) for scroll sync anchors.
    pub scroll_anchor_line: usize,
    /// Fraction within the anchor line (0..1) for sub-line alignment.
    pub scroll_anchor_fraction: f32,
    /// Viewport height in pixels.
    pub viewport_height: f32,
    /// Total content height in pixels.
    pub content_height: f32,
    /// Current Vim mode label (None when Vim mode is disabled).
    pub vim_mode_label: Option<&'static str>,
}

/// Search match highlight information.
#[derive(Debug, Clone, Default)]
pub struct SearchHighlights {
    /// All matches as (start, end) byte positions
    pub matches: Vec<(usize, usize)>,
    /// Index of the current match (for distinct highlighting)
    pub current_match: usize,
    /// Whether to scroll to the current match
    pub scroll_to_match: bool,
}

/// A text editor widget that integrates with the Tab state.
///
/// This widget uses the custom MDOxideEditor for high-performance editing:
/// - Virtual scrolling (only renders visible lines)
/// - Rope-based text storage (O(log n) operations)
/// - Galley caching for efficient re-rendering
///
/// # Example
///
/// ```ignore
/// EditorWidget::new(&mut tab)
///     .font_size(settings.font_size)
///     .show_line_numbers(true)
///     .search_highlights(highlights)
///     .scroll_to_line(Some(42))
///     .zen_mode(true, 80.0)
///     .highlight_matching_pairs(true)
///     .syntax_highlighting(true, Some(path), is_dark)
///     .show(ui);
/// ```
pub struct EditorWidget<'a> {
    /// The tab being edited.
    tab: &'a mut Tab,
    /// Font size for the editor.
    font_size: f32,
    /// Whether word wrap is enabled.
    word_wrap: bool,
    /// ID for the editor (for state persistence).
    id: Option<egui::Id>,
    /// Whether to show line numbers.
    show_line_numbers: bool,
    /// Theme colors for styling line numbers.
    theme_colors: Option<ThemeColors>,
    /// Search match highlights to render.
    search_highlights: Option<SearchHighlights>,
    /// Font family for the editor.
    font_family: EditorFont,
    /// Line number to scroll to (1-indexed, from outline navigation).
    scroll_to_line: Option<usize>,
    /// Keep the cursor line centred while typing (typewriter mode)
    typewriter_mode: bool,
    /// Whether Zen Mode is enabled (centered text column).
    zen_mode: bool,
    /// Maximum column width in characters for Zen Mode centering.
    zen_max_column_width: f32,
    /// Transient highlight for search result navigation (char range).
    transient_highlight: Option<(usize, usize)>,
    /// Whether to show fold indicators in the gutter.
    show_fold_indicators: bool,
    /// Whether to highlight matching bracket/emphasis pairs.
    highlight_matching_pairs: bool,
    /// Whether syntax highlighting is enabled.
    syntax_highlighting: bool,
    /// File path for syntax detection (needed for determining language).
    file_path: Option<PathBuf>,
    /// Default language for syntax highlighting when no language is detected from file path.
    /// This is used for unsaved/new documents. Empty string means no default.
    default_syntax_language: String,
    /// Whether we're in dark mode (for syntax theme selection).
    is_dark_mode: bool,
    /// Maximum line width setting (applies when not in Zen Mode).
    max_line_width: MaxLineWidth,
    /// Syntax highlighting theme name (overrides dark/light mode auto-selection).
    syntax_theme: Option<String>,
    /// Pending scroll offset for sync scrolling (pixels from document top).
    /// When set, the editor will scroll to this absolute position.
    pending_sync_scroll_offset: Option<f32>,
    /// Whether auto-close brackets is enabled.
    auto_close_brackets: bool,
    /// Whether Vim modal editing is enabled.
    vim_mode: bool,
    /// LSP diagnostics for this file (set each frame from AppState).
    diagnostics: Vec<crate::lsp::state::DiagnosticEntry>,
    /// Indent width for Tab/Shift+Tab.
    tab_size: usize,
    /// Whether Tab inserts spaces instead of a hard tab.
    use_spaces_for_tab: bool,
    /// Linux middle-click primary-selection paste.
    middle_click_paste: bool,
}

impl<'a> EditorWidget<'a> {
    /// Create a new editor widget for the given tab.
    pub fn new(tab: &'a mut Tab) -> Self {
        Self {
            tab,
            font_size: 14.0,
            word_wrap: true,
            id: None,
            show_line_numbers: true,
            theme_colors: None,
            search_highlights: None,
            font_family: EditorFont::default(),
            scroll_to_line: None,
            typewriter_mode: false,
            zen_mode: false,
            zen_max_column_width: 80.0,
            transient_highlight: None,
            show_fold_indicators: true,
            highlight_matching_pairs: true,
            syntax_highlighting: false,
            file_path: None,
            default_syntax_language: String::new(),
            is_dark_mode: true,
            max_line_width: MaxLineWidth::Off,
            syntax_theme: None,
            pending_sync_scroll_offset: None,
            auto_close_brackets: false,
            diagnostics: Vec::new(),
            vim_mode: false,
            tab_size: 4,
            use_spaces_for_tab: true,
            middle_click_paste: true,
        }
    }

    /// Set the font size for the editor.
    #[must_use]
    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = size;
        self
    }

    /// Set whether word wrap is enabled.
    #[must_use]
    pub fn word_wrap(mut self, wrap: bool) -> Self {
        self.word_wrap = wrap;
        self
    }

    /// Set a custom ID for the editor.
    #[must_use]
    pub fn id(mut self, id: egui::Id) -> Self {
        self.id = Some(id);
        self
    }

    /// Set whether to show line numbers.
    #[must_use]
    pub fn show_line_numbers(mut self, show: bool) -> Self {
        self.show_line_numbers = show;
        self
    }

    /// Set theme colors for styling (used for line numbers).
    #[must_use]
    pub fn theme_colors(mut self, colors: ThemeColors) -> Self {
        self.theme_colors = Some(colors);
        self
    }

    /// Set search highlights to render.
    #[must_use]
    pub fn search_highlights(mut self, highlights: SearchHighlights) -> Self {
        self.search_highlights = Some(highlights);
        self
    }

    /// Set the font family for the editor.
    #[must_use]
    pub fn font_family(mut self, font_family: EditorFont) -> Self {
        self.font_family = font_family;
        self
    }

    /// Set a line to scroll to (1-indexed, for outline navigation).
    #[must_use]
    pub fn scroll_to_line(mut self, line: Option<usize>) -> Self {
        self.scroll_to_line = line;
        self
    }

    /// Keep the cursor line vertically centred while typing.
    #[must_use]
    pub fn typewriter_mode(mut self, enabled: bool) -> Self {
        self.typewriter_mode = enabled;
        self
    }

    /// Enable Zen Mode with centered text column.
    ///
    /// When enabled, the text content is centered horizontally with a maximum
    /// column width, while the editor background fills the available space.
    #[must_use]
    pub fn zen_mode(mut self, enabled: bool, max_column_width: f32) -> Self {
        self.zen_mode = enabled;
        self.zen_max_column_width = max_column_width;
        self
    }

    /// Set a transient highlight for search result navigation.
    ///
    /// This is rendered as a distinct background highlight that is independent
    /// of text selection. Used when navigating to search-in-files results.
    #[must_use]
    pub fn transient_highlight(mut self, range: Option<(usize, usize)>) -> Self {
        self.transient_highlight = range;
        self
    }

    /// Set whether to show fold indicators in the gutter.
    #[must_use]
    pub fn show_fold_indicators(mut self, show: bool) -> Self {
        self.show_fold_indicators = show;
        self
    }

    /// Set whether to highlight matching bracket/emphasis pairs.
    ///
    /// When enabled, positions the cursor adjacent to a bracket like `(`, `[`, `{`, `<`
    /// or their closing counterparts, or markdown emphasis markers `**` and `__`,
    /// will highlight both the delimiter and its matching counterpart.
    #[must_use]
    pub fn highlight_matching_pairs(mut self, enabled: bool) -> Self {
        self.highlight_matching_pairs = enabled;
        self
    }

    /// Enable syntax highlighting for source code files.
    ///
    /// When enabled and the file has a recognized extension (Rust, Python, JS, etc.),
    /// the editor will apply syntax-aware coloring to the text.
    ///
    /// # Arguments
    /// * `enabled` - Whether syntax highlighting is enabled
    /// * `file_path` - Optional file path for language detection
    /// * `is_dark` - Whether to use dark mode syntax colors
    #[must_use]
    pub fn syntax_highlighting(
        mut self,
        enabled: bool,
        file_path: Option<PathBuf>,
        is_dark: bool,
    ) -> Self {
        self.syntax_highlighting = enabled;
        self.file_path = file_path;
        self.is_dark_mode = is_dark;
        self
    }

    /// Set the default syntax language for unsaved/new documents.
    ///
    /// This language is used when no language can be detected from the file path,
    /// such as for unsaved documents. Set to empty string to disable default language.
    ///
    /// # Arguments
    /// * `language` - Language identifier (e.g., "markdown", "rust", "python")
    #[must_use]
    pub fn default_syntax_language(mut self, language: String) -> Self {
        self.default_syntax_language = language;
        self
    }

    /// Set the syntax highlighting theme.
    ///
    /// When set, this theme will be used instead of the automatic dark/light mode selection.
    /// If the theme is not found, falls back to the dark/light mode default.
    ///
    /// # Arguments
    /// * `theme` - Theme name (e.g., "Dracula", "Nord", "Solarized (dark)")
    #[must_use]
    pub fn syntax_theme(mut self, theme: Option<String>) -> Self {
        self.syntax_theme = theme;
        self
    }

    /// Set the maximum line width for text centering.
    ///
    /// When enabled and the viewport is wider than the specified width,
    /// text is constrained to that width and centered horizontally.
    /// This setting is used when NOT in Zen Mode (Zen Mode has its own width setting).
    #[must_use]
    pub fn max_line_width(mut self, width: MaxLineWidth) -> Self {
        self.max_line_width = width;
        self
    }

    /// Set a pending scroll offset for sync scrolling.
    ///
    /// When set, the editor will scroll to this absolute position (pixels from document top)
    /// on the next render. Used for bidirectional scroll synchronization in split view.
    #[must_use]
    pub fn pending_sync_scroll_offset(mut self, offset: Option<f32>) -> Self {
        self.pending_sync_scroll_offset = offset;
        self
    }

    /// Set whether auto-close brackets is enabled.
    ///
    /// When enabled, typing an opening bracket/quote automatically inserts
    /// the matching closing character and positions the cursor between them.
    ///
    /// Supported pairs: `()`, `[]`, `{}`, `''`, `""`, ``` `` ```
    #[must_use]
    pub fn auto_close_brackets(mut self, enabled: bool) -> Self {
        self.auto_close_brackets = enabled;
        self
    }

    /// Configure Tab/Shift+Tab indentation.
    #[must_use]
    pub fn indent_options(mut self, tab_size: usize, use_spaces: bool) -> Self {
        self.tab_size = tab_size;
        self.use_spaces_for_tab = use_spaces;
        self
    }

    /// Enable/disable Linux middle-click primary-selection paste.
    #[must_use]
    pub fn middle_click_paste(mut self, enabled: bool) -> Self {
        self.middle_click_paste = enabled;
        self
    }

    /// Set whether Vim modal editing is enabled.
    #[must_use]
    pub fn vim_mode(mut self, enabled: bool) -> Self {
        self.vim_mode = enabled;
        self
    }

    /// Set LSP diagnostics for this file.
    #[must_use]
    pub fn diagnostics(mut self, diags: Vec<crate::lsp::state::DiagnosticEntry>) -> Self {
        self.diagnostics = diags;
        self
    }

    /// Show the editor widget and return the output.
    ///
    /// This uses the custom MDOxideEditor which provides:
    /// - Virtual scrolling (only renders visible lines)
    /// - Rope-based text storage (O(log n) operations)
    /// - Galley caching for efficient re-rendering
    pub fn show(mut self, ui: &mut Ui) -> EditorOutput {
        let tab_id = self.tab.id;
        let _base_id = self.id.unwrap_or_else(|| ui.id().with("mdoxide_editor"));

        // Raw edits are recorded as operations by the buffer and replayed
        // into `tab.edit_history` after rendering; no pre-edit snapshot or
        // full-document diff is needed here.

        // Check if this is a large file (disable some features for performance)
        let content_len = self.tab.content.len();
        let is_large_file = content_len > LARGE_FILE_THRESHOLD;
        if is_large_file {
            debug!(
                "Large file detected ({}MB), some features may be disabled",
                content_len / (1024 * 1024)
            );
        }

        // Get or create MDOxideEditor from storage.
        //
        // Synchronization is revision-based: `Tab::content_version` changes on
        // every raw/rendered/external edit, so no per-frame hashing or length
        // heuristic is needed (the old large-file "assume unchanged" path could
        // silently keep a stale buffer after an equal-length external edit).
        let tab_version = self.tab.content_version();
        let (mut editor, needs_content_sync) = ui.ctx().data_mut(|data| {
            let storage = data.get_temp_mut_or_default::<MDOxideEditorStorage>(egui::Id::NULL);

            let has_editor = storage.editors.contains_key(&tab_id);
            let stored_version = storage.content_versions.get(&tab_id).copied();
            let needs_sync = has_editor && stored_version != Some(tab_version);

            if needs_sync {
                debug!(
                    "EditorWidget: syncing tab {} by revision ({:?} -> {})",
                    tab_id, stored_version, tab_version
                );
            }

            let editor = storage.editors.entry(tab_id).or_insert_with(|| {
                debug!("Creating new MDOxideEditor for tab {}", tab_id);
                MDOxideEditor::from_string(&self.tab.content)
            });
            storage.content_versions.insert(tab_id, tab_version);

            let editor_clone = std::mem::replace(editor, MDOxideEditor::new());
            (editor_clone, needs_sync)
        });

        // Sync content from Tab to MDOxideEditor after an external change.
        if needs_content_sync {
            debug!(
                "Syncing Tab content to MDOxideEditor for tab {} (content_len={}, scroll_offset={:.1}, cursor=({},{}))",
                tab_id, self.tab.content.len(), self.tab.scroll_offset,
                self.tab.cursor_position.0, self.tab.cursor_position.1
            );
            editor.set_content(&self.tab.content);

            // Restore cursor position from Tab
            let cursor_line = self.tab.cursor_position.0;
            let cursor_col = self.tab.cursor_position.1;
            editor.set_cursor(super::mdoxide::Cursor::new(cursor_line, cursor_col));

            // Restore viewport/scroll position from Tab if the view was reset
            // The set_content() method preserves ViewState, so only restore
            // if the current viewport seems wrong (e.g., editor was just created)
            let line_height = editor.view().line_height();
            if line_height > 0.0 && self.tab.scroll_offset > 0.0 {
                let current_first_line = editor.view().first_visible_line();
                let expected_first_line = (self.tab.scroll_offset / line_height) as usize;
                // Only restore if significantly off (more than 5 lines)
                if current_first_line.abs_diff(expected_first_line) > 5 {
                    let total_lines = editor.buffer().line_count();
                    editor
                        .view_mut()
                        .scroll_to_absolute(self.tab.scroll_offset, total_lines);
                    debug!(
                        "Restored viewport to absolute offset {:.1}px (line_height={:.1})",
                        self.tab.scroll_offset, line_height
                    );
                }
            }
        }

        // Apply settings from EditorWidget configuration
        editor.set_font_size(self.font_size);
        editor.set_font_family(self.font_family.clone());
        editor.set_wrap_enabled(self.word_wrap);
        editor.set_auto_close_brackets(self.auto_close_brackets);
        editor.set_indent_options(self.tab_size, self.use_spaces_for_tab);
        editor.set_middle_click_paste(self.middle_click_paste);
        editor.set_vim_mode(self.vim_mode);

        // Apply max line width setting (convert character count to pixels)
        // Use approximate character width based on font size
        let char_width = self.font_size * 0.6; // Approximate average character width
        let available_width = ui.available_width();
        let max_wrap_width_px = self
            .max_line_width
            .resolve_width(available_width, char_width);
        debug!(
            "MDOxideEditor max_line_width setting: {:?} -> {:?}px (available={:.1}, char_width={:.1})",
            self.max_line_width, max_wrap_width_px, available_width, char_width
        );
        editor.set_max_wrap_width(max_wrap_width_px);

        // Calculate centering offset for the reading column.
        // Any resolved max width (Auto, Custom or ColN) is centered in both
        // normal and Zen mode; only `Off` leaves the content left-aligned.
        let content_offset_x = if let Some(max_width) = max_wrap_width_px {
            // Center the content: (available - content_width) / 2
            let margin = (available_width - max_width).max(0.0) / 2.0;
            debug!(
                "Content centering: zen={}, available={:.1}, max_width={:.1}, margin={:.1}",
                self.zen_mode, available_width, max_width, margin
            );
            margin
        } else {
            0.0
        };
        editor.set_content_offset_x(content_offset_x);

        // Configure syntax highlighting
        // PERFORMANCE: Disable syntax highlighting for very large files (>10MB)
        // as even per-line highlighting has overhead from syntect parsing
        const SYNTAX_SIZE_LIMIT: usize = 10 * 1024 * 1024; // 10MB
        let syntax_enabled = self.syntax_highlighting && content_len < SYNTAX_SIZE_LIMIT;

        // Determine language from file path if syntax highlighting is enabled
        // Fall back to default language for unsaved/new documents
        let syntax_language = if syntax_enabled {
            self.file_path
                .as_ref()
                .and_then(|p| crate::markdown::syntax::language_from_path(p))
                .or_else(|| {
                    // Use default language if set and not empty
                    if self.default_syntax_language.is_empty() {
                        None
                    } else {
                        Some(self.default_syntax_language.clone())
                    }
                })
        } else {
            None
        };
        editor.configure_syntax(
            syntax_enabled && syntax_language.is_some(),
            syntax_language,
            self.is_dark_mode,
            self.syntax_theme.clone(),
        );

        // Configure search highlights (cached by matches_version to avoid per-frame O(M log N) rebuild)
        if let Some(ref highlights) = self.search_highlights {
            let matches_version = hash_search_matches(tab_version, &highlights.matches);
            let cached_version = ui.ctx().data(|data| {
                data.get_temp::<MDOxideEditorStorage>(egui::Id::NULL)
                    .and_then(|s| s.search_matches_versions.get(&tab_id).copied())
            });
            if cached_version == Some(matches_version)
                && editor.search_matches().len() == highlights.matches.len()
            {
                editor
                    .set_current_search_match(highlights.current_match, highlights.scroll_to_match);
            } else {
                editor.set_search_matches(
                    highlights.matches.clone(),
                    highlights.current_match,
                    highlights.scroll_to_match,
                );
                ui.ctx().data_mut(|data| {
                    let storage =
                        data.get_temp_mut_or_default::<MDOxideEditorStorage>(egui::Id::NULL);
                    storage
                        .search_matches_versions
                        .insert(tab_id, matches_version);
                });
            }
        } else {
            ui.ctx().data_mut(|data| {
                let storage = data.get_temp_mut_or_default::<MDOxideEditorStorage>(egui::Id::NULL);
                storage.search_matches_versions.remove(&tab_id);
            });
            editor.clear_search_matches();
        }

        // Configure bracket matching
        // Now uses windowed search (cursor ±100 lines), safe for any file size
        editor.set_bracket_matching_enabled(self.highlight_matching_pairs);

        // Pass LSP diagnostics for this file
        editor.diagnostics = std::mem::take(&mut self.diagnostics);

        // Set bracket colors from theme if available
        if let Some(ref colors) = self.theme_colors {
            editor.set_bracket_colors(Some((
                colors.ui.matching_bracket_bg,
                colors.ui.matching_bracket_border,
            )));
        }

        // Sync fold state from Tab to MDOxideEditor
        // This allows the editor to skip rendering folded lines and show fold indicators
        // Always sync fold state (not just when indicators are shown) because it affects
        // which lines are hidden from rendering
        let fold_region_count = self.tab.fold_state.regions().len();
        if fold_region_count > 0 {
            debug!(
                "Syncing {} fold regions to MDOxideEditor, show_indicators={}",
                fold_region_count, self.show_fold_indicators
            );
        }
        editor.set_fold_state(self.tab.fold_state.clone());
        editor.set_show_fold_indicators(self.show_fold_indicators);
        editor.set_show_line_numbers(self.show_line_numbers);

        // Handle pending scroll offset from Tab (absolute pixel position)
        if let Some(offset) = self.tab.pending_scroll_offset.take() {
            let total_lines = editor.buffer().line_count();
            editor.view_mut().scroll_to_absolute(offset, total_lines);
        }

        // Handle pending sync scroll offset (for bidirectional scroll sync in split view)
        // This sets an absolute scroll position without moving the cursor
        if let Some(offset) = self.pending_sync_scroll_offset {
            let total_lines = editor.buffer().line_count();
            editor.view_mut().scroll_to_absolute(offset, total_lines);
            debug!(
                "EditorWidget: sync scroll to absolute offset {:.1}px",
                offset
            );
        }

        // Wrap-aware anchor scroll from rendered preview (split sync)
        if let Some((line, fraction)) = self.tab.pending_scroll_anchor.take() {
            let total_lines = editor.buffer().line_count();
            let line_0 = line.saturating_sub(1).min(total_lines.saturating_sub(1));
            let line_start = editor.view().get_line_y_offset(line_0);
            let line_h = editor.view().get_line_height(line_0);
            let target_y = line_start + fraction.clamp(0.0, 1.0) * line_h;
            editor.view_mut().scroll_to_absolute(target_y, total_lines);
            debug!(
                "EditorWidget: sync anchor scroll line {} frac {:.2} → {:.1}px",
                line, fraction, target_y
            );
        }

        // Handle scroll_to_line from outline panel / minimap navigation
        // scroll_to_line is 1-indexed, ViewState expects 0-indexed
        if let Some(line_1indexed) = self.scroll_to_line {
            let line_0indexed = line_1indexed.saturating_sub(1);
            let total_lines = editor.buffer().line_count();
            debug!(
                "EditorWidget: scroll_to_line {} (0-indexed: {}), total_lines={}, cursor_before={:?}",
                line_1indexed, line_0indexed, total_lines, editor.cursor()
            );
            // Always put the target line at the TOP of the viewport.
            // Using scroll_to_line instead of ensure_line_visible because:
            // - ensure_line_visible puts line at bottom if below viewport
            // - For outline/minimap navigation, users expect the clicked item at the top
            editor.view_mut().scroll_to_line(line_0indexed);
            // Also move the cursor to that line so outline/minimap sync works
            use super::mdoxide::Cursor;
            editor.set_cursor(Cursor::new(line_0indexed, 0));
            debug!(
                "EditorWidget: after set_cursor, cursor_after={:?}",
                editor.cursor()
            );
        }

        // Render the MDOxideEditor
        // Clone the context to avoid borrow conflict
        let ctx = ui.ctx().clone();
        let response = editor.ui(&ctx, ui);
        #[cfg(target_os = "linux")]
        editor.publish_primary_selection_if_due();

        // Typewriter mode: keep the cursor line centred while typing, but not
        // while the user is merely wheel-scrolling (which would snap back).
        if self.typewriter_mode && response.has_focus() {
            let typing = ui.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Text(_) | egui::Event::Key { pressed: true, .. }
                    )
                })
            });
            if typing {
                let total_lines = editor.buffer().line_count();
                let line = editor.cursor().line.min(total_lines.saturating_sub(1));
                editor.view_mut().scroll_to_center_line(line, total_lines);
            }
        }

        // Handle auto-focus for new tabs
        // When needs_focus is set (new tab, newly opened file), request keyboard focus
        // so the user can start typing immediately without clicking
        if self.tab.needs_focus {
            response.request_focus();
            self.tab.needs_focus = false;
            debug!("EditorWidget: auto-focused tab {}", self.tab.id);
        }

        // Update Tab's scroll metrics from MDOxideEditor
        // These are used by the minimap and outline panel for position sync
        // Capture all scroll metrics at once to avoid borrow conflicts later
        let (line_height, viewport_height_val, content_height_val, absolute_scroll_y) = {
            let view = editor.view();
            let total_lines = editor.buffer().line_count();
            (
                view.line_height(),
                view.viewport_height(),
                view.total_content_height(total_lines),
                view.current_scroll_y(),
            )
        };
        self.tab.scroll_offset = absolute_scroll_y;
        self.tab.raw_line_height = line_height;
        self.tab.content_height = content_height_val;

        // Sync content from MDOxideEditor back to Tab
        // This is critical for find/replace, preview, and other features that read tab.content
        //
        // PERFORMANCE: Only convert rope to string when content actually changed!
        // Previously this was doing 80MB string allocation + comparison EVERY FRAME,
        // causing massive lag and memory pressure for large files.
        // Now we use MDOxideEditor's dirty flag (set during input processing) to
        // detect changes without any string operations.
        let changed = editor.is_content_dirty();
        // Raw edits are reported as operations by the buffer, so we replay
        // them into `Tab.content` instead of converting the whole rope to a
        // String and diffing full documents on every keystroke.
        let ops = editor.take_pending_ops();
        if !ops.is_empty() {
            self.tab.apply_raw_ops(ops);
            self.tab.mark_content_edited();
        } else if changed {
            // Safety net for a mutation path that forgot to record an op.
            self.tab
                .replace_from_raw_buffer(editor.buffer().to_string());
            self.tab.mark_content_edited();
        }

        // Sync cursor position for outline panel / minimap bidirectional sync
        // Skip if navigation just happened (to preserve the position set by navigate_to_heading)
        if self.tab.skip_cursor_sync {
            self.tab.skip_cursor_sync = false; // Clear flag for next frame
            debug!(
                "EditorWidget: skipping cursor sync (navigation in progress), keeping cursor at {:?}",
                self.tab.cursor_position
            );
        } else {
            // This is cheap (no string allocation) and needed for proper UI coordination
            let cursor = editor.cursor();
            let old_pos = self.tab.cursor_position;
            self.tab.cursor_position = (cursor.line, cursor.column);
            if old_pos != self.tab.cursor_position {
                debug!(
                    "EditorWidget: cursor sync changed: {:?} -> {:?}",
                    old_pos, self.tab.cursor_position
                );
            }
        }

        // Check for IME committed text (for CJK font loading)
        let ime_committed_text = editor.take_ime_committed_text();

        // Check for fold toggle events
        let fold_toggle_line = editor.take_fold_toggle_line();

        // Sync fold state back to Tab if a fold was toggled
        if fold_toggle_line.is_some() {
            self.tab.fold_state = editor.fold_state().clone();
        }

        // Use absolute scroll position for output (accounts for wrapped line heights)
        let scroll_total_offset = absolute_scroll_y;

        let (scroll_anchor_line, scroll_anchor_fraction) = {
            let view = editor.view();
            let line_0 = view.first_visible_line();
            let line_start = view.get_line_y_offset(line_0);
            let line_h = view.get_line_height(line_0);
            let fraction = if line_h > 0.0 {
                ((absolute_scroll_y - line_start) / line_h).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (line_0.saturating_add(1), fraction)
        };

        // Capture Vim mode label before storing editor back
        let vim_mode_label = editor.vim_mode().map(|m| m.label());

        // Store the editor back with the revision it now matches.
        let synced_version = self.tab.content_version();
        ui.ctx().data_mut(|data| {
            let storage = data.get_temp_mut_or_default::<MDOxideEditorStorage>(egui::Id::NULL);
            storage.editors.insert(tab_id, editor);
            storage.content_versions.insert(tab_id, synced_version);
        });

        EditorOutput {
            changed,
            ctrl_click_pos: None, // Multi-cursor handled internally by MDOxideEditor
            fold_toggle_line,
            ime_committed_text,
            scroll_offset: scroll_total_offset,
            scroll_anchor_line,
            scroll_anchor_fraction,
            viewport_height: viewport_height_val,
            content_height: content_height_val,
            vim_mode_label,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Helper Functions
// ─────────────────────────────────────────────────────────────────────────────

/// Convert a character index to (line, column) position.
///
/// Both line and column are 0-indexed.
#[cfg(test)]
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

/// Convert (line, column) position to a character index.
///
/// Both line and column are 0-indexed.
/// Returns the closest valid index if position is out of bounds.
#[cfg(test)]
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

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_char_index_to_line_col_empty() {
        assert_eq!(char_index_to_line_col("", 0), (0, 0));
    }

    #[test]
    fn test_char_index_to_line_col_single_line() {
        let text = "Hello, World!";
        assert_eq!(char_index_to_line_col(text, 0), (0, 0));
        assert_eq!(char_index_to_line_col(text, 5), (0, 5));
        assert_eq!(char_index_to_line_col(text, 13), (0, 13));
    }

    #[test]
    fn test_char_index_to_line_col_multiline() {
        let text = "Hello\nWorld\n!";
        assert_eq!(char_index_to_line_col(text, 0), (0, 0)); // 'H'
        assert_eq!(char_index_to_line_col(text, 5), (0, 5)); // '\n'
        assert_eq!(char_index_to_line_col(text, 6), (1, 0)); // 'W'
        assert_eq!(char_index_to_line_col(text, 11), (1, 5)); // '\n'
        assert_eq!(char_index_to_line_col(text, 12), (2, 0)); // '!'
    }

    #[test]
    fn test_line_col_to_char_index_empty() {
        assert_eq!(line_col_to_char_index("", 0, 0), 0);
    }

    #[test]
    fn test_line_col_to_char_index_single_line() {
        let text = "Hello, World!";
        assert_eq!(line_col_to_char_index(text, 0, 0), 0);
        assert_eq!(line_col_to_char_index(text, 0, 5), 5);
        assert_eq!(line_col_to_char_index(text, 0, 13), 13);
    }

    #[test]
    fn test_line_col_to_char_index_multiline() {
        let text = "Hello\nWorld\n!";
        assert_eq!(line_col_to_char_index(text, 0, 0), 0); // 'H'
        assert_eq!(line_col_to_char_index(text, 1, 0), 6); // 'W'
        assert_eq!(line_col_to_char_index(text, 2, 0), 12); // '!'
    }

    #[test]
    fn test_line_col_to_char_index_out_of_bounds() {
        let text = "Hi\nBye";
        // Column beyond line length
        assert_eq!(line_col_to_char_index(text, 0, 10), 2); // end of first line
                                                            // Line beyond text
        assert_eq!(line_col_to_char_index(text, 5, 0), 6); // end of text
    }

    #[test]
    fn test_roundtrip_conversion() {
        let text = "Line 1\nLine 2\nLine 3";

        // Test various positions
        for char_idx in [0, 3, 6, 7, 10, 13, 14, 17, 20] {
            if char_idx <= text.chars().count() {
                let (line, col) = char_index_to_line_col(text, char_idx);
                let back = line_col_to_char_index(text, line, col);
                assert_eq!(back, char_idx, "Roundtrip failed for index {}", char_idx);
            }
        }
    }

    #[test]
    fn test_sync_mdoxide_editor_version() {
        let ctx = egui::Context::default();
        sync_mdoxide_editor_version(&ctx, 42, 7);
        let stored = ctx.data(|data| {
            data.get_temp::<MDOxideEditorStorage>(egui::Id::NULL)
                .and_then(|storage| storage.content_versions.get(&42).copied())
        });
        assert_eq!(stored, Some(7));
    }
}
