//! User settings and preferences for MDOxide
//!
//! This module defines the `Settings` struct that holds all user-configurable
//! options, with serde support for JSON persistence.

// Allow dead code - this module contains complete API with methods for UI display
// labels and settings that may not all be used yet but provide consistent API
#![allow(dead_code)]

use eframe::egui;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

mod appearance;
mod shortcuts;

pub use appearance::*;
pub use shortcuts::*;

// ─────────────────────────────────────────────────────────────────────────────
// Window Size Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Window dimensions and position.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowSize {
    /// Window width in pixels
    pub width: f32,
    /// Window height in pixels
    pub height: f32,
    /// Window X position (optional, for restoring position)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    /// Window Y position (optional, for restoring position)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    /// Whether the window was maximized
    #[serde(default)]
    pub maximized: bool,
}

impl Default for WindowSize {
    fn default() -> Self {
        Self {
            width: 1200.0,
            height: 800.0,
            x: None,
            y: None,
            maximized: false,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Tab Information
// ─────────────────────────────────────────────────────────────────────────────

/// Information about an open tab for session restoration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabInfo {
    /// Path to the file (None for unsaved/new files)
    pub path: Option<PathBuf>,
    /// Whether this tab has unsaved changes (used for recovery)
    #[serde(default)]
    pub modified: bool,
    /// Cursor position (line, column)
    #[serde(default)]
    pub cursor_position: (usize, usize),
    /// Scroll position
    #[serde(default)]
    pub scroll_offset: f32,
    /// View mode for this tab (raw, rendered, or split)
    #[serde(default)]
    pub view_mode: ViewMode,
    /// Split view ratio (0.0 to 1.0, where ratio is the proportion for the left pane)
    /// Default is 0.5 (50/50 split). Only used when view_mode is Split.
    #[serde(default = "default_split_ratio")]
    pub split_ratio: f32,
}

/// Default split ratio for TabInfo (50/50 split)
fn default_split_ratio() -> f32 {
    0.5
}

impl Default for TabInfo {
    fn default() -> Self {
        Self {
            path: None,
            modified: false,
            cursor_position: (0, 0),
            scroll_offset: 0.0,
            view_mode: ViewMode::Raw, // New documents default to raw mode
            split_ratio: 0.5,         // Default to 50/50 split
        }
    }
}

impl TabInfo {
    /// Look up saved tab state for a file path (view mode, scroll, cursor, etc.).
    pub fn find_for_path<'a>(tabs: &'a [TabInfo], path: &std::path::Path) -> Option<&'a TabInfo> {
        let target = crate::path_utils::normalize_path(path.to_path_buf());
        tabs.iter().find(|info| {
            info.path
                .as_ref()
                .map(|p| crate::path_utils::normalize_path(p.clone()))
                == Some(target.clone())
        })
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Main Settings Struct
// ─────────────────────────────────────────────────────────────────────────────

/// Helper function for serde default that returns true
fn default_true() -> bool {
    true
}

/// Default timeout for markdown code-block execution (seconds).
fn default_code_execution_timeout_secs() -> u32 {
    30
}

/// Helper for serde default MDOxide accent RGB.
fn default_accent_color_rgb() -> [u8; 3] {
    crate::theme::accent::DEFAULT_ACCENT_RGB
}

/// User preferences and application settings.
///
/// This struct is serialized to JSON and persisted to the user's config directory.
/// All fields have sensible defaults via the `Default` trait and `#[serde(default)]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // ─────────────────────────────────────────────────────────────────────────
    // Appearance
    // ─────────────────────────────────────────────────────────────────────────
    /// Color theme (light, dark, or system)
    pub theme: Theme,
    /// Use the OS title bar instead of the custom frameless chrome (Linux, restart required).
    pub use_system_title_bar: bool,

    /// MDOxide accent RGB: rendered headings (H1–H6), checkboxes in preview, editor selection tint,
    /// and highlighted UI widgets. Markdown hyperlink color is fixed (standard blue) for readability.
    #[serde(default = "default_accent_color_rgb")]
    pub accent_color: [u8; 3],

    /// Editor view mode (editor only, preview only, or split view)
    pub view_mode: ViewMode,

    /// Whether to show line numbers in the editor
    pub show_line_numbers: bool,

    /// Font size for the editor (in points)
    pub font_size: f32,

    /// Global UI zoom factor (1.0 = 100%), changed with Ctrl+= / Ctrl+- / Ctrl+0
    /// or Ctrl+mouse wheel. Persisted so the zoom survives restarts.
    pub ui_zoom: f32,

    /// Font family for the editor
    pub font_family: EditorFont,
    /// Optional separate font for the rendered view; None = same as editor.
    pub rendered_font_family: Option<EditorFont>,

    /// CJK font preference for regional glyph variants.
    /// Controls which CJK font takes priority in the fallback chain.
    /// Important for users who need specific regional glyph variants.
    /// Reference: GitHub Issue #15
    pub cjk_font_preference: CjkFontPreference,

    /// Per-script font preferences for complex scripts (Arabic, Bengali, Devanagari, etc.).
    /// Keys: "arabic", "bengali", "devanagari", "thai", "hebrew", "tamil", "georgian",
    /// "armenian", "ethiopic", "other_indic", "southeast_asian". Values: system font family name.
    /// When set, the preferred font is tried first before falling back to platform defaults.
    #[serde(default)]
    pub complex_script_font_preferences: std::collections::BTreeMap<String, String>,

    // ─────────────────────────────────────────────────────────────────────────
    // Editor Behavior
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether to enable word wrap
    pub word_wrap: bool,

    /// Keep the cursor line vertically centred while typing (MarkText typewriter mode).
    #[serde(default)]
    pub typewriter_mode: bool,

    /// Dim every rendered block except the focused one (MarkText focus mode).
    #[serde(default)]
    pub focus_mode: bool,

    /// Show a floating format bar next to the selection (MarkText bubble bar).
    #[serde(default = "default_true")]
    pub bubble_toolbar: bool,
    /// Linux: publish selections to the primary clipboard and paste with middle-click.
    pub linux_middle_click_paste: bool,

    /// Tab size (number of spaces)
    pub tab_size: u8,

    /// Whether to use spaces instead of tabs
    pub use_spaces: bool,

    /// Default auto-save state for new tabs/documents
    /// When true, new documents will have auto-save enabled by default
    pub auto_save_enabled_default: bool,

    /// Auto-save delay in milliseconds after last edit before triggering save
    /// Uses temp-file based strategy to avoid overwriting main file prematurely
    /// Default is 15000ms (15 seconds)
    pub auto_save_delay_ms: u32,

    /// Notepad++-style quick notes: pathless tabs close and exit without save prompts;
    /// unsaved buffers persist via session recovery when **Restore session** is on.
    #[serde(default = "default_true")]
    pub quick_note_workflow: bool,

    // ─────────────────────────────────────────────────────────────────────────
    // Session & History
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether to restore the previous session on startup.
    /// When true, restores previously open tabs from the last session.
    /// When false, starts with a single empty tab.
    /// Session data is always saved regardless of this setting, so toggling
    /// it back on will restore the previous session.
    pub restore_session: bool,

    /// Show the Welcome tab when MDOxide launches with no documents open
    /// (only empty untitled placeholders). Disable via the checkbox on Welcome.
    #[serde(default = "default_true")]
    pub show_welcome_on_empty_launch: bool,

    /// Recently opened files (most recent first)
    pub recent_files: Vec<PathBuf>,

    /// Maximum number of recent files to remember
    pub max_recent_files: usize,

    /// Last open tabs for session restoration
    pub last_open_tabs: Vec<TabInfo>,

    /// Index of the active tab (for session restoration)
    pub active_tab_index: usize,

    // ─────────────────────────────────────────────────────────────────────────
    // Window State
    // ─────────────────────────────────────────────────────────────────────────
    /// Window size and position
    pub window_size: WindowSize,

    /// Split ratio for the editor/preview panes (0.0 to 1.0)
    pub split_ratio: f32,

    // ─────────────────────────────────────────────────────────────────────────
    // Syntax Highlighting
    // ─────────────────────────────────────────────────────────────────────────
    /// Syntax highlighting theme name
    pub syntax_theme: String,

    // ─────────────────────────────────────────────────────────────────────────
    // Format Toolbar
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether the format toolbar at the bottom of the raw editor is visible
    #[serde(default = "default_true")]
    pub format_toolbar_visible: bool,

    // ─────────────────────────────────────────────────────────────────────────
    // Outline Panel
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether the outline panel is visible
    pub outline_enabled: bool,

    /// Which side of the editor the outline panel appears on
    pub outline_side: OutlinePanelSide,

    /// Width of the outline panel in pixels
    pub outline_width: f32,

    // ─────────────────────────────────────────────────────────────────────────
    // Frontmatter Panel
    // ─────────────────────────────────────────────────────────────────────────
    // Sync Scrolling
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether synchronized scrolling between Raw and Rendered views is enabled
    pub sync_scroll_enabled: bool,
    /// When true, split-view sync follows scroll in both panes; when false, raw → rendered only.
    #[serde(default = "default_true")]
    pub sync_scroll_bidirectional: bool,

    // ─────────────────────────────────────────────────────────────────────────
    // Export Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Last directory used for HTML export
    pub last_export_directory: Option<std::path::PathBuf>,

    /// Whether to open exported files after export
    pub open_after_export: bool,

    /// Whether to embed images as base64 in exports
    pub export_embed_images: bool,

    /// Last directory used for PDF export.
    pub last_pdf_export_directory: Option<std::path::PathBuf>,

    /// Persisted HTML export options.
    #[serde(default)]
    pub html_export_options: crate::export::HtmlExportOptions,

    /// Persisted PDF export options.
    #[serde(default)]
    pub pdf_export_options: crate::export::PdfExportOptions,

    // ─────────────────────────────────────────────────────────────────────────
    // Workspace Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Recently opened workspaces (folders), most recent first
    pub recent_workspaces: Vec<PathBuf>,

    /// Maximum number of recent workspaces to remember
    pub max_recent_workspaces: usize,

    // ─────────────────────────────────────────────────────────────────────────
    // Zen Mode Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Maximum column width for Zen Mode (in characters, approx 70-90)
    pub zen_max_column_width: f32,

    /// Whether Zen Mode was enabled in the last session (for restore)
    pub zen_mode_enabled: bool,

    // ─────────────────────────────────────────────────────────────────────────
    // Code Folding Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether code folding is enabled globally
    pub folding_enabled: bool,

    /// Whether to show fold indicators in the gutter
    pub folding_show_indicators: bool,

    /// Whether to fold Markdown headings
    pub fold_headings: bool,

    /// Whether to fold fenced code blocks
    pub fold_code_blocks: bool,

    /// Whether to fold list hierarchies
    pub fold_lists: bool,

    /// Whether to use indentation-based folding for JSON/YAML
    pub fold_indentation: bool,

    // ─────────────────────────────────────────────────────────────────────────
    // Live Pipeline Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether the Live Pipeline feature is enabled (for JSON/YAML files)
    pub pipeline_enabled: bool,

    /// Debounce delay in milliseconds before auto-executing pipeline command
    pub pipeline_debounce_ms: u32,

    /// Maximum output size in bytes (to prevent memory issues)
    pub pipeline_max_output_bytes: u32,

    /// Maximum runtime in milliseconds before killing the process
    pub pipeline_max_runtime_ms: u32,

    /// Height of the pipeline panel in pixels
    pub pipeline_panel_height: f32,

    /// Recent pipeline commands (persisted across sessions)
    pub pipeline_recent_commands: Vec<String>,

    /// Recent command palette commands (persisted across sessions)
    #[serde(default)]
    pub command_palette_recent: Vec<ShortcutCommand>,

    // ─────────────────────────────────────────────────────────────────────────
    // Minimap Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether the minimap is enabled
    pub minimap_enabled: bool,

    /// Width of the minimap in pixels
    pub minimap_width: f32,

    /// Minimap display mode (Auto, Semantic, or Pixel)
    /// - Auto: Semantic for markdown files, pixel for code files (default)
    /// - Semantic: Always show structure-based minimap with headings
    /// - Pixel: Always show code overview minimap
    pub minimap_mode: MinimapMode,

    // ─────────────────────────────────────────────────────────────────────────
    // Bracket Matching Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether to highlight matching brackets and emphasis pairs when cursor is adjacent
    /// Supports (), [], {}, <>, and markdown emphasis ** and __
    pub highlight_matching_pairs: bool,

    /// Whether to automatically insert closing brackets and quotes when typing openers.
    /// When enabled:
    /// - Typing `(`, `[`, `{`, `"`, `'`, or `` ` `` inserts the closing pair
    /// - If text is selected, wraps the selection with the pair
    /// - Typing a closer when the next character is the same closer skips over it
    pub auto_close_brackets: bool,

    // ─────────────────────────────────────────────────────────────────────────
    // Syntax Highlighting Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether to enable syntax highlighting for source code files in raw editor mode
    /// Supports Rust, Python, JavaScript, TypeScript, and many other languages
    pub syntax_highlighting_enabled: bool,

    /// Default language for syntax highlighting when no language is detected from the file path.
    /// This applies to unsaved/new documents. Empty string means "Auto (none)".
    /// Examples: "markdown", "rust", "python", "javascript"
    #[serde(default)]
    pub default_syntax_language: String,

    // ─────────────────────────────────────────────────────────────────────────
    // Maximum Line Width Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Maximum line width for text content in the editor.
    /// When enabled, constrains text width and centers the text column.
    /// Applies to Raw, Rendered, Split, and Zen mode views.
    /// Reference: GitHub Issue #15
    pub max_line_width: MaxLineWidth,

    // ─────────────────────────────────────────────────────────────────────────
    // Logging Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Log level for controlling runtime log verbosity.
    /// Default is Warn. Can be overridden via --log-level CLI flag.
    /// Reference: GitHub Issue #11
    pub log_level: LogLevel,

    // ─────────────────────────────────────────────────────────────────────────
    // Default View Mode
    // ─────────────────────────────────────────────────────────────────────────
    /// Default view mode for new tabs.
    /// Controls whether new tabs open in Raw, Rendered, or Split view.
    /// Existing tabs retain their stored view mode (not overridden by this setting).
    /// Reference: GitHub Issue #3
    pub default_view_mode: ViewMode,

    // ─────────────────────────────────────────────────────────────────────────
    // Language Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// UI language for the application.
    /// Changes take effect immediately when selected in Settings.
    /// Persisted to config.json and loaded on startup.
    pub language: Language,
    /// True once the user has picked a language explicitly. While false the
    /// app follows the system locale on every start.
    pub language_explicit: bool,

    // ─────────────────────────────────────────────────────────────────────────
    // CSV Viewer Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether to apply subtle rainbow coloring to CSV columns.
    /// Uses perceptually uniform colors (Oklch) that work in both light and dark themes.
    /// Each column gets a slightly different background hue for easier visual tracking.
    pub csv_rainbow_columns: bool,

    // ─────────────────────────────────────────────────────────────────────────
    // CJK Paragraph Indentation Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Paragraph first-line indentation for CJK typography conventions.
    /// Chinese convention uses 2em (two full-width characters).
    /// Japanese convention uses 1em (one full-width character).
    /// Applies to Rendered/Preview mode and HTML export.
    /// Reference: GitHub Issue #20
    pub paragraph_indent: ParagraphIndent,

    // ─────────────────────────────────────────────────────────────────────────
    // Markdown Rendering Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Vertical spacing between markdown headers (H1-H6) in rendered view.
    /// Compact = less space, Normal = default, Relaxed = more space.
    #[serde(default)]
    pub header_spacing: HeaderSpacing,

    /// Treat single newlines as hard line breaks in rendered view.
    /// When false (default), adjacent lines in a paragraph flow together.
    /// When true, each newline produces a visible line break (`<br>`).
    #[serde(default)]
    pub strict_line_breaks: bool,

    // ─────────────────────────────────────────────────────────────────────────
    // Snippets Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether snippet expansion is enabled.
    /// When enabled, typing a trigger word followed by space/tab expands it.
    /// Built-in snippets: ;date, ;time, ;datetime, ;now
    /// Custom snippets can be added via ~/.config/mdoxide/snippets.json
    pub snippets_enabled: bool,

    // ─────────────────────────────────────────────────────────────────────────
    // Vim Mode Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether Vim keybinding mode is enabled.
    /// When enabled, the editor uses modal editing (Normal/Insert/Visual modes)
    /// with Vim-style keybindings (hjkl, dd, yy, p, i, Esc, v/V, /search).
    /// Default editing behavior is preserved when disabled.
    #[serde(default)]
    pub vim_mode: bool,

    // ─────────────────────────────────────────────────────────────────────────
    // Keyboard Shortcuts Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Custom keyboard shortcuts configuration.
    /// Only stores non-default bindings; defaults are used for unset commands.
    /// Reference: GitHub Issue #25
    pub keyboard_shortcuts: KeyboardShortcuts,

    // ─────────────────────────────────────────────────────────────────────────
    // Terminal Settings
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether the integrated terminal feature is enabled
    pub terminal_enabled: bool,

    /// Default height of the terminal panel in pixels
    pub terminal_panel_height: f32,

    /// Terminal font size in pixels
    pub terminal_font_size: f32,

    /// Optional terminal font family; None uses JetBrains Mono.
    pub terminal_font_family: Option<String>,

    /// Maximum scrollback lines for the terminal
    pub terminal_scrollback_lines: usize,

    /// Whether to automatically copy text to clipboard on selection
    pub terminal_copy_on_select: bool,

    /// Name of the terminal color theme
    pub terminal_theme_name: String,

    /// Terminal background opacity (0.0 to 1.0)
    pub terminal_opacity: f32,

    /// Command to run automatically when a new terminal is created
    pub terminal_startup_command: String,

    /// Custom regex patterns for prompt detection
    pub terminal_prompt_patterns: Vec<String>,

    /// Color for the breathing animation when waiting for input
    pub terminal_breathing_color: egui::Color32,

    /// Whether to automatically load terminal layout from project root
    pub terminal_auto_load_layout: bool,

    /// Whether to automatically save terminal layout to project root on close/switch
    #[serde(default = "default_true")]
    pub terminal_auto_save_layout: bool,

    /// Saved terminal macros
    pub terminal_macros: std::collections::HashMap<String, String>,

    /// Whether to play a sound when terminal prompt is detected (waiting for input)
    #[serde(default)]
    pub terminal_sound_enabled: bool,

    /// Optional custom sound file path (None = system beep)
    #[serde(default)]
    pub terminal_sound_file: Option<String>,

    /// Whether to automatically focus a terminal when it starts waiting for input
    /// (transitions from running to prompt). Only triggers once per run cycle.
    #[serde(default)]
    pub terminal_focus_on_detect: bool,

    // ─────────────────────────────────────────────────────────────────────────
    // LSP (Language Server Protocol)
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether the LSP client is enabled (auto-detect and spawn language servers).
    /// Default off so markdown-only users are unaffected.
    #[serde(default)]
    pub lsp_enabled: bool,

    /// Optional executable path per language server key (e.g. `"rust-analyzer"` → `/opt/bin/rust-analyzer`).
    /// Empty value means use the default program name on `PATH`.
    #[serde(default)]
    pub lsp_server_overrides: std::collections::HashMap<String, String>,

    // ─────────────────────────────────────────────────────────────────────────
    // Code execution (rendered markdown — opt-in, runs local processes)
    // ─────────────────────────────────────────────────────────────────────────
    /// Master switch: allow running code from markdown fenced blocks.
    /// Disabled by default; enabling runs subprocesses on your machine.
    #[serde(default)]
    pub enable_code_execution: bool,

    /// When `enable_code_execution`, allow shell/script blocks (e.g. `bash`, `sh`, `pwsh`).
    #[serde(default = "default_true")]
    pub allow_shell: bool,

    /// When `enable_code_execution`, allow `python` fenced blocks.
    #[serde(default = "default_true")]
    pub allow_python: bool,

    /// Hard limit in seconds for each code execution (clamped 5–300).
    #[serde(default = "default_code_execution_timeout_secs")]
    pub code_execution_timeout_secs: u32,

    /// Render captured output inline below the code block (transient panel).
    /// When `false`, completion falls back to a toast notification.
    #[serde(default = "default_true")]
    pub code_execution_show_inline_output: bool,

    /// User acknowledged code-execution risk (consent dialog or enabling via Settings).
    #[serde(default)]
    pub code_execution_consent_acknowledged: bool,

    // ─────────────────────────────────────────────────────────────────────────
    // Panel Visibility (Future Features)
    // ─────────────────────────────────────────────────────────────────────────
    /// Whether the AI assistant panel is visible
    #[serde(default)]
    pub ai_panel_visible: bool,

    /// Whether the database tools panel is visible
    #[serde(default)]
    pub database_panel_visible: bool,

    /// Whether the SSH sessions panel is visible
    #[serde(default)]
    pub ssh_panel_visible: bool,

    /// Whether the productivity hub (tasks/pomodoro/notes) panel is visible
    #[serde(default)]
    pub productivity_panel_visible: bool,

    /// Whether the productivity hub is docked in the outline panel (true) or floating (false)
    #[serde(default = "default_true")]
    pub productivity_panel_docked: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            // Appearance
            theme: Theme::default(),
            use_system_title_bar: false,
            accent_color: crate::theme::accent::DEFAULT_ACCENT_RGB,
            view_mode: ViewMode::default(),
            show_line_numbers: true,
            font_size: 15.0,
            ui_zoom: 1.0,
            font_family: EditorFont::default(),
            rendered_font_family: None,
            cjk_font_preference: CjkFontPreference::default(),
            complex_script_font_preferences: std::collections::BTreeMap::new(),

            // Editor Behavior
            word_wrap: true,
            typewriter_mode: false,
            focus_mode: false,
            bubble_toolbar: true,
            linux_middle_click_paste: true,
            tab_size: 4,
            use_spaces: true,
            auto_save_enabled_default: false,
            auto_save_delay_ms: 15000, // 15 seconds default
            quick_note_workflow: true,

            // Session & History
            restore_session: true, // Restore previous session by default
            show_welcome_on_empty_launch: true,
            recent_files: Vec::new(),
            max_recent_files: 20,
            last_open_tabs: Vec::new(),
            active_tab_index: 0,

            // Window State
            window_size: WindowSize::default(),
            split_ratio: 0.5,

            // Syntax Highlighting
            syntax_theme: String::from("base16-ocean.dark"),

            // Format Toolbar
            format_toolbar_visible: true, // Shown by default

            // Outline Panel
            outline_enabled: false, // Hidden by default
            outline_side: OutlinePanelSide::default(),
            outline_width: 300.0,

            sync_scroll_enabled: false,
            sync_scroll_bidirectional: true,

            // Export Settings
            last_export_directory: None,
            open_after_export: false,
            export_embed_images: true, // Standalone files by default
            last_pdf_export_directory: None,
            pdf_export_options: crate::export::PdfExportOptions::default(),
            html_export_options: crate::export::HtmlExportOptions::default(),

            // Workspace Settings
            recent_workspaces: Vec::new(),
            max_recent_workspaces: 10,

            // Zen Mode Settings
            zen_max_column_width: 80.0, // ~80 characters default
            zen_mode_enabled: false,

            // Code Folding Settings
            folding_enabled: true,          // Folding enabled by default
            folding_show_indicators: false, // Hide fold indicators by default (they don't collapse yet)
            fold_headings: true,            // Fold headings by default
            fold_code_blocks: true,         // Fold code blocks by default
            fold_lists: true,               // Fold lists by default
            fold_indentation: true,         // Indentation folding for JSON/YAML

            // Live Pipeline Settings
            pipeline_enabled: true,    // Feature enabled by default
            pipeline_debounce_ms: 500, // 500ms debounce
            pipeline_max_output_bytes: 1024 * 1024, // 1 MB max output
            pipeline_max_runtime_ms: 30000, // 30 seconds max runtime
            pipeline_panel_height: 200.0, // Default panel height
            pipeline_recent_commands: Vec::new(),
            command_palette_recent: Vec::new(),

            // Minimap Settings
            minimap_enabled: true,                // Minimap enabled by default
            minimap_width: 120.0,                 // Default semantic minimap width
            minimap_mode: MinimapMode::default(), // Auto mode by default

            // Bracket Matching Settings
            highlight_matching_pairs: true, // Bracket matching enabled by default
            auto_close_brackets: true,      // Auto-close brackets enabled by default

            // Syntax Highlighting Settings
            syntax_highlighting_enabled: true, // Syntax highlighting enabled by default
            default_syntax_language: String::new(), // Empty = no default language (auto)

            // Maximum Line Width Settings
            max_line_width: MaxLineWidth::Auto, // Adaptive centered reading column

            // Logging Settings
            log_level: LogLevel::default(), // Default to Warn level

            // Default View Mode
            default_view_mode: ViewMode::default(), // Default to Raw mode

            // Language Settings
            language: Language::default(),
            language_explicit: false,

            // CSV Viewer Settings
            csv_rainbow_columns: false, // Disabled by default for clean look

            // CJK Paragraph Indentation Settings
            paragraph_indent: ParagraphIndent::default(), // Off by default

            // Markdown Rendering Settings
            header_spacing: HeaderSpacing::default(), // Normal by default
            strict_line_breaks: false,                // Standard markdown: soft breaks are spaces

            // Snippets Settings
            snippets_enabled: true, // Snippet expansion enabled by default

            // Vim Mode Settings
            vim_mode: false, // Disabled by default (standard editing preserved)

            // Keyboard Shortcuts Settings
            keyboard_shortcuts: KeyboardShortcuts::default(),

            // Terminal Settings
            terminal_enabled: true, // Terminal feature enabled by default
            terminal_panel_height: 300.0, // Default panel height
            terminal_font_size: 14.0, // Default terminal font size
            terminal_font_family: None,
            terminal_scrollback_lines: 10000, // Default scrollback buffer size
            terminal_copy_on_select: false,   // Manual copy by default
            terminal_theme_name: String::from("MDOxide Dark"), // Default theme
            terminal_opacity: 1.0,            // Opaque by default
            terminal_startup_command: String::new(),
            terminal_prompt_patterns: vec![
                r"^>\s*$".to_string(),
                r"^\$\s*$".to_string(),
                r"^#\s*$".to_string(),
                r"^>>>\s*$".to_string(),
                r"PS.*>\s*$".to_string(),
            ],
            terminal_breathing_color: egui::Color32::from_rgb(100, 149, 237),
            terminal_auto_load_layout: false,
            terminal_auto_save_layout: true,
            terminal_macros: std::collections::HashMap::new(),
            terminal_sound_enabled: false, // Sound notification disabled by default
            terminal_sound_file: None,     // Use system beep by default
            terminal_focus_on_detect: false, // Auto-focus on prompt disabled by default

            // LSP
            lsp_enabled: false, // Disabled by default (markdown-only users unaffected)
            lsp_server_overrides: std::collections::HashMap::new(),

            // Code execution (future runtime will respect these flags)
            enable_code_execution: false,
            allow_shell: true,
            allow_python: true,
            code_execution_timeout_secs: 30,
            code_execution_show_inline_output: true,
            code_execution_consent_acknowledged: false,

            // Panel Visibility
            ai_panel_visible: false,
            database_panel_visible: false,
            ssh_panel_visible: false,
            productivity_panel_visible: false,
            productivity_panel_docked: true,
        }
    }
}

impl Settings {
    /// Create default settings with system locale detection.
    ///
    /// This should only be called on first run (when no config file exists).
    /// It detects the system locale and sets the language accordingly,
    /// falling back to English if the locale is not supported.
    ///
    /// For subsequent runs, use `Settings::default()` or load from config
    /// to respect the user's saved preference.
    pub fn default_with_system_locale() -> Self {
        let detected_language = Language::from_system_locale();
        log::info!(
            "First run: detected system language as {} ({})",
            detected_language.native_name(),
            detected_language.locale_code()
        );
        Self {
            language: detected_language,
            ..Self::default()
        }
    }

    /// Look up persisted tab state for a file (view mode, split ratio, scroll, etc.).
    pub fn tab_info_for_path(&self, path: &std::path::Path) -> Option<&TabInfo> {
        TabInfo::find_for_path(&self.last_open_tabs, path)
    }

    /// Insert or update persisted tab state for a file path (LRU capped at 100 entries).
    pub fn upsert_tab_info(&mut self, info: TabInfo) {
        let Some(path) = info.path.clone() else {
            return;
        };
        let target = crate::path_utils::normalize_path(path);
        if let Some(pos) = self.last_open_tabs.iter().position(|t| {
            t.path
                .as_ref()
                .map(|p| crate::path_utils::normalize_path(p.clone()))
                == Some(target.clone())
        }) {
            self.last_open_tabs.remove(pos);
        }
        self.last_open_tabs.push(info);
        if self.last_open_tabs.len() > Self::MAX_LAST_OPEN_TABS {
            let excess = self.last_open_tabs.len() - Self::MAX_LAST_OPEN_TABS;
            self.last_open_tabs.drain(..excess);
        }
    }

    /// User-selected MDOxide accent as [`egui::Color32`].
    #[inline]
    pub fn mdoxide_accent_rgb(&self) -> egui::Color32 {
        egui::Color32::from_rgb(
            self.accent_color[0],
            self.accent_color[1],
            self.accent_color[2],
        )
    }

    /// Add a file to the recent files list.
    ///
    /// If the file already exists in the list, it's moved to the front.
    /// The list is trimmed to `max_recent_files`.
    /// The path is normalized to remove Windows verbatim prefixes (\\?\).
    pub fn add_recent_file(&mut self, path: PathBuf) {
        // Normalize path to remove Windows \\?\ prefix
        let path = crate::path_utils::normalize_path(path);
        // Remove if already exists (check both normalized and original forms)
        self.recent_files
            .retain(|p| crate::path_utils::normalize_path(p.clone()) != path);
        // Add to front
        self.recent_files.insert(0, path);
        // Trim to max
        self.recent_files.truncate(self.max_recent_files);
    }

    /// Prune recent files that no longer exist on disk.
    ///
    /// Returns the number of files removed from the list.
    pub fn prune_stale_recent_files(&mut self) -> usize {
        let original_len = self.recent_files.len();
        self.recent_files.retain(|p| p.exists());
        let removed = original_len - self.recent_files.len();
        if removed > 0 {
            log::debug!("Pruned {} stale recent files", removed);
        }
        removed
    }

    /// Add a workspace (folder) to the recent workspaces list.
    ///
    /// If the workspace already exists in the list, it's moved to the front.
    /// The list is trimmed to `max_recent_workspaces`.
    /// The path is normalized to remove Windows verbatim prefixes (\\?\).
    pub fn add_recent_workspace(&mut self, path: PathBuf) {
        // Normalize path to remove Windows \\?\ prefix
        let path = crate::path_utils::normalize_path(path);
        // Remove if already exists (check both normalized and original forms)
        self.recent_workspaces
            .retain(|p| crate::path_utils::normalize_path(p.clone()) != path);
        // Add to front
        self.recent_workspaces.insert(0, path);
        // Trim to max
        self.recent_workspaces.truncate(self.max_recent_workspaces);
    }

    /// Prune recent workspaces that no longer exist on disk.
    ///
    /// Returns the number of workspaces removed from the list.
    pub fn prune_stale_recent_workspaces(&mut self) -> usize {
        let original_len = self.recent_workspaces.len();
        self.recent_workspaces.retain(|p| p.exists() && p.is_dir());
        let removed = original_len - self.recent_workspaces.len();
        if removed > 0 {
            log::debug!("Pruned {} stale recent workspaces", removed);
        }
        removed
    }

    /// Normalize all stored paths to remove Windows verbatim prefixes (\\?\).
    ///
    /// This fixes paths that were stored with the \\?\ prefix from previous
    /// versions that used canonicalize() without normalization. Also deduplicates
    /// paths that exist both with and without the prefix.
    ///
    /// Returns the number of paths that were normalized.
    pub fn normalize_stored_paths(&mut self) -> usize {
        let mut count = 0;

        // Normalize recent files and deduplicate
        let mut normalized_files: Vec<PathBuf> = Vec::new();
        for path in self.recent_files.drain(..) {
            let normalized = crate::path_utils::normalize_path(path.clone());
            if normalized != path {
                count += 1;
            }
            // Only add if not already in list (handles duplicates from mixed paths)
            if !normalized_files.contains(&normalized) {
                normalized_files.push(normalized);
            }
        }
        self.recent_files = normalized_files;

        // Normalize recent workspaces and deduplicate
        let mut normalized_workspaces: Vec<PathBuf> = Vec::new();
        for path in self.recent_workspaces.drain(..) {
            let normalized = crate::path_utils::normalize_path(path.clone());
            if normalized != path {
                count += 1;
            }
            // Only add if not already in list (handles duplicates from mixed paths)
            if !normalized_workspaces.contains(&normalized) {
                normalized_workspaces.push(normalized);
            }
        }
        self.recent_workspaces = normalized_workspaces;

        // Normalize tab paths
        for tab in &mut self.last_open_tabs {
            if let Some(path) = &tab.path {
                let normalized = crate::path_utils::normalize_path(path.clone());
                if &normalized != path {
                    tab.path = Some(normalized);
                    count += 1;
                }
            }
        }

        if count > 0 {
            log::debug!("Normalized {} paths (removed \\\\?\\ prefixes)", count);
        }

        count
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Validation Constants and Sanitization
    // ─────────────────────────────────────────────────────────────────────────

    /// Minimum allowed font size.
    pub const MIN_FONT_SIZE: f32 = 8.0;
    /// Maximum allowed font size.
    pub const MAX_FONT_SIZE: f32 = 72.0;
    /// Minimum UI zoom factor (matches egui's `gui_zoom` lower bound).
    pub const MIN_UI_ZOOM: f32 = 0.2;
    /// Maximum UI zoom factor (matches egui's `gui_zoom` upper bound).
    pub const MAX_UI_ZOOM: f32 = 5.0;
    /// Minimum allowed tab size.
    pub const MIN_TAB_SIZE: u8 = 1;
    /// Maximum allowed tab size.
    pub const MAX_TAB_SIZE: u8 = 8;
    /// Minimum window dimension.
    pub const MIN_WINDOW_SIZE: f32 = 200.0;
    /// Maximum window dimension.
    pub const MAX_WINDOW_SIZE: f32 = 10000.0;
    /// Minimum outline panel width.
    ///
    /// Sized to ensure the 5 tab labels (Outline / Stats / Links / FM / Hub)
    /// render without overlapping at the default font. Existing users whose
    /// persisted `outline_width` is below this value will be bumped up to it
    /// by `validate()` on next launch (hotfix for v0.2.8's cramped tabs).
    pub const MIN_OUTLINE_WIDTH: f32 = 260.0;
    /// Maximum outline panel width.
    pub const MAX_OUTLINE_WIDTH: f32 = 500.0;
    /// Minimum Zen Mode column width (characters).
    pub const MIN_ZEN_COLUMN_WIDTH: f32 = 50.0;
    /// Maximum Zen Mode column width (characters).
    pub const MAX_ZEN_COLUMN_WIDTH: f32 = 120.0;
    /// Minimum pipeline debounce in milliseconds.
    pub const MIN_PIPELINE_DEBOUNCE_MS: u32 = 100;
    /// Maximum pipeline debounce in milliseconds.
    pub const MAX_PIPELINE_DEBOUNCE_MS: u32 = 5000;
    /// Minimum pipeline output size in bytes (1 KB).
    pub const MIN_PIPELINE_OUTPUT_BYTES: u32 = 1024;
    /// Maximum pipeline output size in bytes (10 MB).
    pub const MAX_PIPELINE_OUTPUT_BYTES: u32 = 10 * 1024 * 1024;
    /// Minimum pipeline runtime in milliseconds (1 second).
    pub const MIN_PIPELINE_RUNTIME_MS: u32 = 1000;
    /// Maximum pipeline runtime in milliseconds (5 minutes).
    pub const MAX_PIPELINE_RUNTIME_MS: u32 = 300000;
    /// Minimum pipeline panel height.
    pub const MIN_PIPELINE_PANEL_HEIGHT: f32 = 100.0;
    /// Maximum pipeline panel height.
    pub const MAX_PIPELINE_PANEL_HEIGHT: f32 = 500.0;
    /// Maximum number of recent pipeline commands.
    pub const MAX_PIPELINE_RECENT_COMMANDS: usize = 20;
    /// Minimum minimap width.
    pub const MIN_MINIMAP_WIDTH: f32 = 80.0;
    /// Maximum minimap width.
    pub const MAX_MINIMAP_WIDTH: f32 = 200.0;
    /// Minimum custom line width in pixels.
    pub const MIN_CUSTOM_LINE_WIDTH: u32 = 400;
    /// Maximum number of persisted open-tab entries (LRU cap).
    pub const MAX_LAST_OPEN_TABS: usize = 100;
    /// Maximum custom line width in pixels.
    pub const MAX_CUSTOM_LINE_WIDTH: u32 = 2000;
    /// Minimum code execution timeout (seconds).
    pub const MIN_CODE_EXECUTION_TIMEOUT_SECS: u32 = 5;
    /// Maximum code execution timeout (seconds).
    pub const MAX_CODE_EXECUTION_TIMEOUT_SECS: u32 = 300;

    /// Sanitize settings by clamping values to valid ranges.
    ///
    /// This is useful after loading settings from a file that might have
    /// been manually edited with invalid values.
    pub fn sanitize(&mut self) {
        // Normalize stored paths (removes Windows \\?\ prefixes and deduplicates)
        self.normalize_stored_paths();

        // Enforce LRU cap on persisted tab entries
        if self.last_open_tabs.len() > Self::MAX_LAST_OPEN_TABS {
            let excess = self.last_open_tabs.len() - Self::MAX_LAST_OPEN_TABS;
            self.last_open_tabs.drain(..excess);
        }
        for tab in &mut self.last_open_tabs {
            tab.split_ratio = sanitize_f32(tab.split_ratio, 0.5, 0.0, 1.0);
        }

        // Clamp font size (guard against NaN/Inf)
        self.font_size = sanitize_f32(
            self.font_size,
            14.0,
            Self::MIN_FONT_SIZE,
            Self::MAX_FONT_SIZE,
        );

        // Clamp UI zoom (reset non-finite values from hand-edited configs)
        self.ui_zoom = sanitize_f32(self.ui_zoom, 1.0, Self::MIN_UI_ZOOM, Self::MAX_UI_ZOOM);

        // Clamp tab size
        self.tab_size = self.tab_size.clamp(Self::MIN_TAB_SIZE, Self::MAX_TAB_SIZE);

        // Clamp window size (guard against NaN/Inf)
        self.window_size.width = sanitize_f32(
            self.window_size.width,
            1200.0,
            Self::MIN_WINDOW_SIZE,
            Self::MAX_WINDOW_SIZE,
        );
        self.window_size.height = sanitize_f32(
            self.window_size.height,
            800.0,
            Self::MIN_WINDOW_SIZE,
            Self::MAX_WINDOW_SIZE,
        );

        // Validate window position - reset to None if invalid
        // Invalid positions can cause crashes on Windows when the window manager
        // tries to position a window at impossible coordinates (NaN, very large
        // negative values, or coordinates from a disconnected monitor).
        // Valid range: -10000 to 10000 should cover any reasonable monitor setup
        // while catching clearly invalid values.
        const MAX_POSITION: f32 = 10000.0;
        const MIN_POSITION: f32 = -10000.0;
        if let Some(x) = self.window_size.x {
            if !x.is_finite() || x < MIN_POSITION || x > MAX_POSITION {
                log::warn!("Invalid window X position {}, resetting to default", x);
                self.window_size.x = None;
            }
        }
        if let Some(y) = self.window_size.y {
            if !y.is_finite() || y < MIN_POSITION || y > MAX_POSITION {
                log::warn!("Invalid window Y position {}, resetting to default", y);
                self.window_size.y = None;
            }
        }

        // Clamp split ratio (guard against NaN/Inf)
        self.split_ratio = sanitize_f32(self.split_ratio, 0.5, 0.0, 1.0);

        // Ensure max_recent_files is reasonable
        if self.max_recent_files == 0 {
            self.max_recent_files = 10;
        } else if self.max_recent_files > 100 {
            self.max_recent_files = 100;
        }

        // Trim recent files to max
        self.recent_files.truncate(self.max_recent_files);

        // Ensure auto-save delay is reasonable (minimum 5 seconds, max 5 minutes)
        self.auto_save_delay_ms = self.auto_save_delay_ms.clamp(5000, 300000);

        // Ensure active_tab_index is valid
        if !self.last_open_tabs.is_empty() && self.active_tab_index >= self.last_open_tabs.len() {
            self.active_tab_index = self.last_open_tabs.len() - 1;
        }

        // Clamp outline width (guard against NaN/Inf)
        self.outline_width = sanitize_f32(
            self.outline_width,
            240.0,
            Self::MIN_OUTLINE_WIDTH,
            Self::MAX_OUTLINE_WIDTH,
        );

        // Clamp Zen Mode column width (guard against NaN/Inf)
        self.zen_max_column_width = sanitize_f32(
            self.zen_max_column_width,
            720.0,
            Self::MIN_ZEN_COLUMN_WIDTH,
            Self::MAX_ZEN_COLUMN_WIDTH,
        );

        // Clamp pipeline settings
        self.pipeline_debounce_ms = self.pipeline_debounce_ms.clamp(
            Self::MIN_PIPELINE_DEBOUNCE_MS,
            Self::MAX_PIPELINE_DEBOUNCE_MS,
        );
        self.pipeline_max_output_bytes = self.pipeline_max_output_bytes.clamp(
            Self::MIN_PIPELINE_OUTPUT_BYTES,
            Self::MAX_PIPELINE_OUTPUT_BYTES,
        );
        self.pipeline_max_runtime_ms = self
            .pipeline_max_runtime_ms
            .clamp(Self::MIN_PIPELINE_RUNTIME_MS, Self::MAX_PIPELINE_RUNTIME_MS);
        self.pipeline_panel_height = sanitize_f32(
            self.pipeline_panel_height,
            200.0,
            Self::MIN_PIPELINE_PANEL_HEIGHT,
            Self::MAX_PIPELINE_PANEL_HEIGHT,
        );
        self.pipeline_recent_commands
            .truncate(Self::MAX_PIPELINE_RECENT_COMMANDS);
        self.command_palette_recent.truncate(20);

        // Clamp minimap width (guard against NaN/Inf)
        self.minimap_width = sanitize_f32(
            self.minimap_width,
            100.0,
            Self::MIN_MINIMAP_WIDTH,
            Self::MAX_MINIMAP_WIDTH,
        );

        // Clamp custom line width if set
        if let MaxLineWidth::Custom(px) = self.max_line_width {
            let clamped = px.clamp(Self::MIN_CUSTOM_LINE_WIDTH, Self::MAX_CUSTOM_LINE_WIDTH);
            self.max_line_width = MaxLineWidth::Custom(clamped);
        }

        self.code_execution_timeout_secs = self.code_execution_timeout_secs.clamp(
            Self::MIN_CODE_EXECUTION_TIMEOUT_SECS,
            Self::MAX_CODE_EXECUTION_TIMEOUT_SECS,
        );

        // Custom("") means "picker not finalized"; normalize so saves and restarts don't persist a limbo state.
        if let EditorFont::Custom(ref name) = self.font_family {
            if name.trim().is_empty() {
                self.font_family = EditorFont::Inter;
            }
        }
    }

    /// Load settings and sanitize them to ensure validity.
    ///
    /// This is a convenience method that deserializes and then sanitizes.
    pub fn from_json_sanitized(json: &str) -> Result<Self, serde_json::Error> {
        let mut settings: Self = serde_json::from_str(json)?;
        settings.sanitize();
        Ok(settings)
    }
}

/// Sanitize a floating-point setting, replacing `NaN`/`Inf` with `default` and clamping to `[min, max]`.
fn sanitize_f32(value: f32, default: f32, min: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        default.clamp(min, max)
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_settings() {
        let settings = Settings::default();

        assert_eq!(settings.theme, Theme::Light);
        assert_eq!(settings.view_mode, ViewMode::Raw);
        assert!(settings.show_line_numbers);
        assert_eq!(settings.font_size, 15.0);
        assert!(settings.recent_files.is_empty());
        assert_eq!(settings.max_recent_files, 20);
        assert_eq!(settings.window_size.width, 1200.0);
        assert_eq!(settings.window_size.height, 800.0);
        assert_eq!(settings.split_ratio, 0.5);
        assert!(settings.linux_middle_click_paste);
        assert!(settings.terminal_font_family.is_none());
        assert!(!settings.use_system_title_bar);
    }

    #[test]
    fn test_editor_font_custom_name_skips_pending_empty() {
        assert!(EditorFont::Custom(String::new()).custom_name().is_none());
        assert!(EditorFont::Custom("  ".to_string()).custom_name().is_none());
        assert_eq!(
            EditorFont::Custom("Helvetica".to_string()).custom_name(),
            Some("Helvetica")
        );
    }

    #[test]
    fn test_add_recent_file() {
        let mut settings = Settings {
            max_recent_files: 3,
            ..Default::default()
        };

        settings.add_recent_file(PathBuf::from("/file1.md"));
        settings.add_recent_file(PathBuf::from("/file2.md"));
        settings.add_recent_file(PathBuf::from("/file3.md"));

        assert_eq!(settings.recent_files.len(), 3);
        assert_eq!(settings.recent_files[0], PathBuf::from("/file3.md"));
        assert_eq!(settings.recent_files[2], PathBuf::from("/file1.md"));

        // Add existing file - should move to front
        settings.add_recent_file(PathBuf::from("/file1.md"));
        assert_eq!(settings.recent_files[0], PathBuf::from("/file1.md"));
        assert_eq!(settings.recent_files.len(), 3);

        // Add new file - should trim oldest
        settings.add_recent_file(PathBuf::from("/file4.md"));
        assert_eq!(settings.recent_files.len(), 3);
        assert_eq!(settings.recent_files[0], PathBuf::from("/file4.md"));
        assert!(!settings.recent_files.contains(&PathBuf::from("/file2.md")));
    }

    #[test]
    fn test_prune_stale_recent_files() {
        use std::io::Write;

        let temp_dir = std::env::temp_dir();

        // Create a real temp file that exists
        let existing_file = temp_dir.join("test_prune_existing.md");
        {
            let mut file = std::fs::File::create(&existing_file).unwrap();
            writeln!(file, "test content").unwrap();
        }

        // Create a path that doesn't exist
        let nonexistent_file = temp_dir.join("nonexistent_file_12345.md");

        let mut settings = Settings {
            recent_files: vec![
                existing_file.clone(),
                nonexistent_file.clone(),
                PathBuf::from("/definitely/does/not/exist.md"),
            ],
            ..Default::default()
        };

        assert_eq!(settings.recent_files.len(), 3);

        // Prune stale files
        let removed = settings.prune_stale_recent_files();

        // Should have removed 2 non-existent files
        assert_eq!(removed, 2);
        assert_eq!(settings.recent_files.len(), 1);
        assert_eq!(settings.recent_files[0], existing_file);

        // Cleanup
        let _ = std::fs::remove_file(&existing_file);
    }

    #[test]
    fn test_prune_stale_recent_files_empty_list() {
        let mut settings = Settings {
            recent_files: Vec::new(),
            ..Default::default()
        };

        let removed = settings.prune_stale_recent_files();
        assert_eq!(removed, 0);
        assert!(settings.recent_files.is_empty());
    }

    #[test]
    fn test_prune_stale_recent_workspaces() {
        let temp_dir = std::env::temp_dir();

        // Create a real temp directory that exists
        let existing_dir = temp_dir.join("test_prune_workspace_existing");
        std::fs::create_dir_all(&existing_dir).unwrap();

        // Create a path that doesn't exist
        let nonexistent_dir = temp_dir.join("nonexistent_workspace_12345");

        let mut settings = Settings {
            recent_workspaces: vec![
                existing_dir.clone(),
                nonexistent_dir.clone(),
                PathBuf::from("/definitely/does/not/exist/folder"),
            ],
            ..Default::default()
        };

        assert_eq!(settings.recent_workspaces.len(), 3);

        // Prune stale workspaces
        let removed = settings.prune_stale_recent_workspaces();

        // Should have removed 2 non-existent folders
        assert_eq!(removed, 2);
        assert_eq!(settings.recent_workspaces.len(), 1);
        assert_eq!(settings.recent_workspaces[0], existing_dir);

        // Cleanup
        let _ = std::fs::remove_dir(&existing_dir);
    }

    #[test]
    fn test_prune_stale_recent_workspaces_empty_list() {
        let mut settings = Settings {
            recent_workspaces: Vec::new(),
            ..Default::default()
        };

        let removed = settings.prune_stale_recent_workspaces();
        assert_eq!(removed, 0);
        assert!(settings.recent_workspaces.is_empty());
    }

    #[test]
    fn test_prune_stale_recent_workspaces_file_not_dir() {
        use std::io::Write;
        let temp_dir = std::env::temp_dir();

        // Create a file (not a directory) - should be pruned
        let file_path = temp_dir.join("test_prune_workspace_file.txt");
        {
            let mut file = std::fs::File::create(&file_path).unwrap();
            writeln!(file, "test").unwrap();
        }

        let mut settings = Settings {
            recent_workspaces: vec![file_path.clone()],
            ..Default::default()
        };

        // Should prune because it's a file, not a directory
        let removed = settings.prune_stale_recent_workspaces();
        assert_eq!(removed, 1);
        assert!(settings.recent_workspaces.is_empty());

        // Cleanup
        let _ = std::fs::remove_file(&file_path);
    }

    #[test]
    fn test_theme_serialization() {
        assert_eq!(serde_json::to_string(&Theme::Light).unwrap(), "\"light\"");
        assert_eq!(serde_json::to_string(&Theme::Dark).unwrap(), "\"dark\"");
        assert_eq!(serde_json::to_string(&Theme::System).unwrap(), "\"system\"");
    }

    #[test]
    fn test_theme_deserialization() {
        assert_eq!(
            serde_json::from_str::<Theme>("\"light\"").unwrap(),
            Theme::Light
        );
        assert_eq!(
            serde_json::from_str::<Theme>("\"dark\"").unwrap(),
            Theme::Dark
        );
        assert_eq!(
            serde_json::from_str::<Theme>("\"system\"").unwrap(),
            Theme::System
        );
    }

    #[test]
    fn test_view_mode_serialization() {
        assert_eq!(serde_json::to_string(&ViewMode::Raw).unwrap(), "\"raw\"");
        assert_eq!(
            serde_json::to_string(&ViewMode::Rendered).unwrap(),
            "\"rendered\""
        );
        assert_eq!(
            serde_json::to_string(&ViewMode::Split).unwrap(),
            "\"split\""
        );
    }

    #[test]
    fn test_view_mode_toggle() {
        // Raw → Split → Rendered → Raw
        assert_eq!(ViewMode::Raw.toggle(), ViewMode::Split);
        assert_eq!(ViewMode::Split.toggle(), ViewMode::Rendered);
        assert_eq!(ViewMode::Rendered.toggle(), ViewMode::Raw);
    }

    #[test]
    fn test_view_mode_labels() {
        assert_eq!(ViewMode::Raw.label(), "Raw");
        assert_eq!(ViewMode::Rendered.label(), "Rendered");
        assert_eq!(ViewMode::Split.label(), "Split");
        assert_eq!(ViewMode::Raw.icon(), crate::ui::phosphor_icons::NOTE_PENCIL);
        assert_eq!(ViewMode::Rendered.icon(), crate::ui::phosphor_icons::EYE);
        assert_eq!(ViewMode::Split.icon(), crate::ui::phosphor_icons::COLUMNS);
    }

    #[test]
    fn test_view_mode_shows_raw_rendered() {
        assert!(ViewMode::Raw.shows_raw());
        assert!(!ViewMode::Raw.shows_rendered());
        assert!(!ViewMode::Rendered.shows_raw());
        assert!(ViewMode::Rendered.shows_rendered());
        assert!(ViewMode::Split.shows_raw());
        assert!(ViewMode::Split.shows_rendered());
    }

    #[test]
    fn test_view_mode_all() {
        let all = ViewMode::all();
        assert_eq!(all.len(), 3);
        assert!(all.contains(&ViewMode::Raw));
        assert!(all.contains(&ViewMode::Rendered));
        assert!(all.contains(&ViewMode::Split));
    }

    #[test]
    fn test_view_mode_description() {
        assert!(!ViewMode::Raw.description().is_empty());
        assert!(!ViewMode::Rendered.description().is_empty());
        assert!(!ViewMode::Split.description().is_empty());
        // Ensure descriptions are different
        assert_ne!(
            ViewMode::Raw.description(),
            ViewMode::Rendered.description()
        );
        assert_ne!(ViewMode::Raw.description(), ViewMode::Split.description());
    }

    #[test]
    fn test_settings_default_view_mode() {
        let settings = Settings::default();
        assert_eq!(settings.default_view_mode, ViewMode::Raw);
    }

    #[test]
    fn test_settings_backward_compatibility_default_view_mode() {
        // Old JSON without default_view_mode field should default to Raw
        let json = r#"{"theme": "dark"}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.default_view_mode, ViewMode::Raw);
    }

    #[test]
    fn test_settings_serialize_default_view_mode() {
        let settings = Settings {
            default_view_mode: ViewMode::Split,
            ..Default::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert!(json.contains("\"default_view_mode\":\"split\""));
    }

    #[test]
    fn test_settings_deserialize_default_view_mode() {
        let json = r#"{"default_view_mode": "rendered"}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.default_view_mode, ViewMode::Rendered);
    }

    #[test]
    fn test_settings_serialization_roundtrip() {
        let original = Settings::default();
        let json = serde_json::to_string_pretty(&original).unwrap();
        let deserialized: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(original, deserialized);
    }

    #[test]
    fn test_settings_deserialize_with_defaults() {
        // Minimal JSON - should fill in defaults
        let json = r#"{"theme": "dark"}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();

        assert_eq!(settings.theme, Theme::Dark);
        // All other fields should have defaults
        assert_eq!(settings.view_mode, ViewMode::Raw);
        assert!(settings.show_line_numbers);
        assert_eq!(settings.font_size, 15.0);
    }

    #[test]
    fn test_settings_deserialize_empty_json() {
        // Empty JSON object - should use all defaults
        let json = "{}";
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn test_window_size_default() {
        let size = WindowSize::default();
        assert_eq!(size.width, 1200.0);
        assert_eq!(size.height, 800.0);
        assert!(size.x.is_none());
        assert!(size.y.is_none());
        assert!(!size.maximized);
    }

    #[test]
    fn test_window_position_sanitization() {
        // Test that invalid window positions are reset to None
        // This prevents crashes on Windows when positions are corrupted
        // (GitHub Issue #57)

        // Valid positions should be preserved
        let mut settings = Settings::default();
        settings.window_size.x = Some(100.0);
        settings.window_size.y = Some(200.0);
        settings.sanitize();
        assert_eq!(settings.window_size.x, Some(100.0));
        assert_eq!(settings.window_size.y, Some(200.0));

        // NaN should be reset
        let mut settings = Settings::default();
        settings.window_size.x = Some(f32::NAN);
        settings.window_size.y = Some(f32::NAN);
        settings.sanitize();
        assert!(settings.window_size.x.is_none());
        assert!(settings.window_size.y.is_none());

        // Infinity should be reset
        let mut settings = Settings::default();
        settings.window_size.x = Some(f32::INFINITY);
        settings.window_size.y = Some(f32::NEG_INFINITY);
        settings.sanitize();
        assert!(settings.window_size.x.is_none());
        assert!(settings.window_size.y.is_none());

        // Very large values should be reset
        let mut settings = Settings::default();
        settings.window_size.x = Some(999999.0);
        settings.window_size.y = Some(-999999.0);
        settings.sanitize();
        assert!(settings.window_size.x.is_none());
        assert!(settings.window_size.y.is_none());

        // Reasonable negative positions (second monitor to the left) should be preserved
        let mut settings = Settings::default();
        settings.window_size.x = Some(-1920.0);
        settings.window_size.y = Some(0.0);
        settings.sanitize();
        assert_eq!(settings.window_size.x, Some(-1920.0));
        assert_eq!(settings.window_size.y, Some(0.0));
    }

    #[test]
    fn test_tab_info_default() {
        let tab = TabInfo::default();
        assert!(tab.path.is_none());
        assert!(!tab.modified);
        assert_eq!(tab.cursor_position, (0, 0));
        assert_eq!(tab.scroll_offset, 0.0);
    }

    #[test]
    fn test_tab_info_serialization() {
        let tab = TabInfo {
            path: Some(PathBuf::from("/test.md")),
            modified: true,
            cursor_position: (10, 5),
            scroll_offset: 100.0,
            view_mode: ViewMode::Rendered,
            split_ratio: 0.6,
        };

        let json = serde_json::to_string(&tab).unwrap();
        let deserialized: TabInfo = serde_json::from_str(&json).unwrap();
        assert_eq!(tab, deserialized);
    }

    #[test]
    fn test_tab_info_default_split_ratio() {
        let tab = TabInfo::default();
        assert_eq!(tab.split_ratio, 0.5); // Default to 50/50 split
    }

    #[test]
    fn test_tab_info_backward_compatibility_split_ratio() {
        // Old JSON without split_ratio field should default to 0.5
        let json = r#"{"path": "/test.md", "modified": false, "cursor_position": [0, 0], "scroll_offset": 0.0, "view_mode": "raw"}"#;
        let tab: TabInfo = serde_json::from_str(json).unwrap();
        assert_eq!(tab.split_ratio, 0.5);
    }

    #[test]
    fn test_tab_info_default_view_mode() {
        let tab = TabInfo::default();
        assert_eq!(tab.view_mode, ViewMode::Raw); // Default to raw mode
    }

    #[test]
    fn test_tab_info_find_for_path() {
        let path = std::path::PathBuf::from("/docs/note.md");
        let tabs = vec![TabInfo {
            path: Some(path.clone()),
            view_mode: ViewMode::Split,
            split_ratio: 0.65,
            ..TabInfo::default()
        }];
        let found = TabInfo::find_for_path(&tabs, &path).unwrap();
        assert_eq!(found.view_mode, ViewMode::Split);
        assert_eq!(found.split_ratio, 0.65);
    }

    #[test]
    fn test_settings_upsert_tab_info() {
        let path = std::path::PathBuf::from("/a.md");
        let mut settings = Settings::default();
        settings.upsert_tab_info(TabInfo {
            path: Some(path.clone()),
            view_mode: ViewMode::Split,
            ..TabInfo::default()
        });
        settings.upsert_tab_info(TabInfo {
            path: Some(path),
            view_mode: ViewMode::Rendered,
            split_ratio: 0.7,
            ..TabInfo::default()
        });
        assert_eq!(settings.last_open_tabs.len(), 1);
        assert_eq!(settings.last_open_tabs[0].view_mode, ViewMode::Rendered);
        assert_eq!(settings.last_open_tabs[0].split_ratio, 0.7);
    }

    #[test]
    fn test_tab_info_backward_compatibility() {
        // Old JSON without view_mode field should default to Raw
        let json = r#"{"path": "/test.md", "modified": false, "cursor_position": [0, 0], "scroll_offset": 0.0}"#;
        let tab: TabInfo = serde_json::from_str(json).unwrap();
        assert_eq!(tab.view_mode, ViewMode::Raw);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // LogLevel tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_log_level_default() {
        assert_eq!(LogLevel::default(), LogLevel::Warn);
    }

    #[test]
    fn test_log_level_serialization() {
        assert_eq!(
            serde_json::to_string(&LogLevel::Debug).unwrap(),
            "\"debug\""
        );
        assert_eq!(serde_json::to_string(&LogLevel::Info).unwrap(), "\"info\"");
        assert_eq!(serde_json::to_string(&LogLevel::Warn).unwrap(), "\"warn\"");
        assert_eq!(
            serde_json::to_string(&LogLevel::Error).unwrap(),
            "\"error\""
        );
        assert_eq!(serde_json::to_string(&LogLevel::Off).unwrap(), "\"off\"");
    }

    #[test]
    fn test_log_level_deserialization() {
        assert_eq!(
            serde_json::from_str::<LogLevel>("\"debug\"").unwrap(),
            LogLevel::Debug
        );
        assert_eq!(
            serde_json::from_str::<LogLevel>("\"info\"").unwrap(),
            LogLevel::Info
        );
        assert_eq!(
            serde_json::from_str::<LogLevel>("\"warn\"").unwrap(),
            LogLevel::Warn
        );
        assert_eq!(
            serde_json::from_str::<LogLevel>("\"error\"").unwrap(),
            LogLevel::Error
        );
        assert_eq!(
            serde_json::from_str::<LogLevel>("\"off\"").unwrap(),
            LogLevel::Off
        );
    }

    #[test]
    fn test_log_level_display_name() {
        assert_eq!(LogLevel::Debug.display_name(), "Debug");
        assert_eq!(LogLevel::Info.display_name(), "Info");
        assert_eq!(LogLevel::Warn.display_name(), "Warn");
        assert_eq!(LogLevel::Error.display_name(), "Error");
        assert_eq!(LogLevel::Off.display_name(), "Off");
    }

    #[test]
    fn test_log_level_all() {
        let all = LogLevel::all();
        assert_eq!(all.len(), 5);
        assert!(all.contains(&LogLevel::Debug));
        assert!(all.contains(&LogLevel::Info));
        assert!(all.contains(&LogLevel::Warn));
        assert!(all.contains(&LogLevel::Error));
        assert!(all.contains(&LogLevel::Off));
    }

    #[test]
    fn test_log_level_to_level_filter() {
        assert_eq!(LogLevel::Debug.to_level_filter(), log::LevelFilter::Debug);
        assert_eq!(LogLevel::Info.to_level_filter(), log::LevelFilter::Info);
        assert_eq!(LogLevel::Warn.to_level_filter(), log::LevelFilter::Warn);
        assert_eq!(LogLevel::Error.to_level_filter(), log::LevelFilter::Error);
        assert_eq!(LogLevel::Off.to_level_filter(), log::LevelFilter::Off);
    }

    #[test]
    fn test_settings_log_level_default() {
        let settings = Settings::default();
        assert_eq!(settings.log_level, LogLevel::Warn);
    }

    #[test]
    fn test_settings_backward_compatibility_log_level() {
        // Old JSON without log_level field should default to Warn
        let json = r#"{"theme": "dark"}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.log_level, LogLevel::Warn);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Sanitization tests
    // ─────────────────────────────────────────────────────────────────────────
    #[test]
    fn test_sanitize_font_size() {
        let mut settings = Settings {
            font_size: 4.0,
            ..Default::default()
        };
        settings.sanitize();
        assert_eq!(settings.font_size, Settings::MIN_FONT_SIZE);

        settings.font_size = 100.0;
        settings.sanitize();
        assert_eq!(settings.font_size, Settings::MAX_FONT_SIZE);
    }

    #[test]
    fn test_sanitize_tab_size() {
        let mut settings = Settings {
            tab_size: 0,
            ..Default::default()
        };
        settings.sanitize();
        assert_eq!(settings.tab_size, Settings::MIN_TAB_SIZE);

        settings.tab_size = 20;
        settings.sanitize();
        assert_eq!(settings.tab_size, Settings::MAX_TAB_SIZE);
    }

    #[test]
    fn test_sanitize_split_ratio() {
        let mut settings = Settings {
            split_ratio: -0.5,
            ..Default::default()
        };
        settings.sanitize();
        assert_eq!(settings.split_ratio, 0.0);

        settings.split_ratio = 1.5;
        settings.sanitize();
        assert_eq!(settings.split_ratio, 1.0);
    }

    #[test]
    fn test_sanitize_recent_files() {
        let mut settings = Settings {
            max_recent_files: 2,
            recent_files: vec![
                PathBuf::from("/file1.md"),
                PathBuf::from("/file2.md"),
                PathBuf::from("/file3.md"),
            ],
            ..Default::default()
        };
        settings.sanitize();
        assert_eq!(settings.recent_files.len(), 2);
    }

    #[test]
    fn test_sanitize_active_tab_index() {
        let mut settings = Settings {
            last_open_tabs: vec![TabInfo::default()],
            active_tab_index: 5,
            ..Default::default()
        };
        settings.sanitize();
        assert_eq!(settings.active_tab_index, 0);
    }

    #[test]
    fn test_from_json_sanitized() {
        let json = r#"{"font_size": 4.0, "split_ratio": 2.0}"#;
        let settings = Settings::from_json_sanitized(json).unwrap();
        assert_eq!(settings.font_size, Settings::MIN_FONT_SIZE);
        assert_eq!(settings.split_ratio, 1.0);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Code Folding Settings tests (GitHub Issue #12)
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_folding_show_indicators_default_false() {
        // Issue #12: Fold indicators are hidden by default because
        // they don't actually collapse yet (visual only)
        let settings = Settings::default();
        assert!(!settings.folding_show_indicators);
        // But folding detection is still enabled
        assert!(settings.folding_enabled);
    }

    #[test]
    fn test_folding_show_indicators_backward_compatibility() {
        // Old settings without folding_show_indicators should get the new default (false)
        let json = r#"{"theme": "dark"}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert!(!settings.folding_show_indicators);
    }

    #[test]
    fn test_folding_show_indicators_explicit_true() {
        // Users can still enable it via settings
        let json = r#"{"folding_show_indicators": true}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert!(settings.folding_show_indicators);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Auto-close Brackets tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_auto_close_brackets_default_true() {
        let settings = Settings::default();
        assert!(settings.auto_close_brackets);
    }

    #[test]
    fn test_auto_close_brackets_backward_compatibility() {
        // Old settings without auto_close_brackets should get the new default (true)
        let json = r#"{"theme": "dark"}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert!(settings.auto_close_brackets);
    }

    #[test]
    fn test_auto_close_brackets_explicit_false() {
        // Users can disable it via settings
        let json = r#"{"auto_close_brackets": false}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert!(!settings.auto_close_brackets);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // MaxLineWidth tests (GitHub Issue #15)
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_max_line_width_default() {
        assert_eq!(MaxLineWidth::default(), MaxLineWidth::Auto);
    }

    #[test]
    fn test_max_line_width_serialization() {
        assert_eq!(
            serde_json::to_string(&MaxLineWidth::Auto).unwrap(),
            "\"auto\""
        );
        assert_eq!(
            serde_json::to_string(&MaxLineWidth::Off).unwrap(),
            "\"off\""
        );
        assert_eq!(
            serde_json::to_string(&MaxLineWidth::Col80).unwrap(),
            "\"80\""
        );
        assert_eq!(
            serde_json::to_string(&MaxLineWidth::Col100).unwrap(),
            "\"100\""
        );
        assert_eq!(
            serde_json::to_string(&MaxLineWidth::Col120).unwrap(),
            "\"120\""
        );
        assert_eq!(
            serde_json::to_string(&MaxLineWidth::Custom(600)).unwrap(),
            "{\"custom\":600}"
        );
    }

    #[test]
    fn test_max_line_width_deserialization() {
        assert_eq!(
            serde_json::from_str::<MaxLineWidth>("\"auto\"").unwrap(),
            MaxLineWidth::Auto
        );
        assert_eq!(
            serde_json::from_str::<MaxLineWidth>("\"off\"").unwrap(),
            MaxLineWidth::Off
        );
        assert_eq!(
            serde_json::from_str::<MaxLineWidth>("\"80\"").unwrap(),
            MaxLineWidth::Col80
        );
        assert_eq!(
            serde_json::from_str::<MaxLineWidth>("\"100\"").unwrap(),
            MaxLineWidth::Col100
        );
        assert_eq!(
            serde_json::from_str::<MaxLineWidth>("\"120\"").unwrap(),
            MaxLineWidth::Col120
        );
        assert_eq!(
            serde_json::from_str::<MaxLineWidth>("{\"custom\":600}").unwrap(),
            MaxLineWidth::Custom(600)
        );
    }

    #[test]
    fn test_max_line_width_to_pixels() {
        let char_width = 10.0; // Example char width
        assert_eq!(MaxLineWidth::Off.to_pixels(char_width), None);
        assert_eq!(MaxLineWidth::Col80.to_pixels(char_width), Some(800.0));
        assert_eq!(MaxLineWidth::Col100.to_pixels(char_width), Some(1000.0));
        assert_eq!(MaxLineWidth::Col120.to_pixels(char_width), Some(1200.0));
        assert_eq!(MaxLineWidth::Custom(600).to_pixels(char_width), Some(600.0));
    }

    #[test]
    fn test_max_line_width_is_custom() {
        assert!(!MaxLineWidth::Off.is_custom());
        assert!(!MaxLineWidth::Col80.is_custom());
        assert!(!MaxLineWidth::Col100.is_custom());
        assert!(!MaxLineWidth::Col120.is_custom());
        assert!(MaxLineWidth::Custom(600).is_custom());
    }

    #[test]
    fn test_max_line_width_custom_value() {
        assert_eq!(MaxLineWidth::Off.custom_value(), None);
        assert_eq!(MaxLineWidth::Col80.custom_value(), None);
        assert_eq!(MaxLineWidth::Custom(600).custom_value(), Some(600));
    }

    #[test]
    fn test_settings_max_line_width_default() {
        let settings = Settings::default();
        // Adaptive centered reading column instead of a fixed 720 px column.
        assert_eq!(settings.max_line_width, MaxLineWidth::Auto);
    }

    #[test]
    fn test_settings_backward_compatibility_max_line_width() {
        // Old JSON without max_line_width keeps the adaptive default.
        let json = r#"{"theme": "dark"}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.max_line_width, MaxLineWidth::Auto);
    }

    #[test]
    fn test_max_line_width_auto_resolution() {
        let char_width = 10.0;
        // Narrow viewport: clamps to the 720 px lower bound.
        assert_eq!(
            MaxLineWidth::Auto.resolve_width(800.0, char_width),
            Some(720.0)
        );
        // Typical viewport: 70% of available width.
        assert_eq!(
            MaxLineWidth::Auto.resolve_width(1400.0, char_width),
            Some(980.0)
        );
        // Wide viewport: clamps to the 1200 px upper bound.
        assert_eq!(
            MaxLineWidth::Auto.resolve_width(2560.0, char_width),
            Some(1200.0)
        );
        // Fixed presets keep their pixel width.
        assert_eq!(
            MaxLineWidth::Col100.resolve_width(2560.0, char_width),
            Some(1000.0)
        );
        assert_eq!(MaxLineWidth::Off.resolve_width(2560.0, char_width), None);
    }

    #[test]
    fn test_settings_serialize_max_line_width() {
        let settings = Settings {
            max_line_width: MaxLineWidth::Col80,
            ..Default::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert!(json.contains("\"max_line_width\":\"80\""));
    }

    #[test]
    fn test_settings_deserialize_max_line_width() {
        let json = r#"{"max_line_width": "100"}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.max_line_width, MaxLineWidth::Col100);
    }

    #[test]
    fn test_settings_sanitize_custom_line_width() {
        // Test clamping of custom line width
        let mut settings = Settings {
            max_line_width: MaxLineWidth::Custom(100),
            ..Default::default()
        };

        // Below minimum
        settings.sanitize();
        assert_eq!(
            settings.max_line_width,
            MaxLineWidth::Custom(Settings::MIN_CUSTOM_LINE_WIDTH)
        );

        // Above maximum
        settings.max_line_width = MaxLineWidth::Custom(5000);
        settings.sanitize();
        assert_eq!(
            settings.max_line_width,
            MaxLineWidth::Custom(Settings::MAX_CUSTOM_LINE_WIDTH)
        );

        // Valid value unchanged
        settings.max_line_width = MaxLineWidth::Custom(800);
        settings.sanitize();
        assert_eq!(settings.max_line_width, MaxLineWidth::Custom(800));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Language tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_language_default() {
        assert_eq!(Language::default(), Language::English);
    }

    #[test]
    fn test_language_serialization() {
        assert_eq!(serde_json::to_string(&Language::English).unwrap(), "\"en\"");
        assert_eq!(serde_json::to_string(&Language::Spanish).unwrap(), "\"es\"");
    }

    #[test]
    fn test_language_deserialization() {
        assert_eq!(
            serde_json::from_str::<Language>("\"en\"").unwrap(),
            Language::English
        );
        assert_eq!(
            serde_json::from_str::<Language>("\"es\"").unwrap(),
            Language::Spanish
        );
    }

    #[test]
    fn test_language_locale_code() {
        assert_eq!(Language::English.locale_code(), "en");
        assert_eq!(Language::Spanish.locale_code(), "es");
    }

    #[test]
    fn test_language_native_name() {
        assert_eq!(Language::English.native_name(), "English");
    }

    #[test]
    fn test_language_all() {
        let all = Language::all();
        assert!(!all.is_empty());
        assert!(all.contains(&Language::English));
        assert!(all.contains(&Language::Spanish));
    }

    #[test]
    fn test_settings_language_default() {
        let settings = Settings::default();
        assert_eq!(settings.language, Language::English);
    }

    #[test]
    fn test_settings_backward_compatibility_language() {
        // Old JSON without language field should default to English
        let json = r#"{"theme": "dark"}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.language, Language::English);
    }

    #[test]
    fn test_settings_serialize_language() {
        let settings = Settings::default();
        let json = serde_json::to_string(&settings).unwrap();
        assert!(json.contains("\"language\":\"en\""));
    }

    #[test]
    fn test_settings_deserialize_language() {
        let json = r#"{"language": "en"}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.language, Language::English);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // System locale detection tests (Task 4)
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_language_from_locale_code_english_variants() {
        // Full locale with hyphen
        assert_eq!(Language::from_locale_code("en-US"), Some(Language::English));
        assert_eq!(Language::from_locale_code("en-GB"), Some(Language::English));
        assert_eq!(Language::from_locale_code("en-AU"), Some(Language::English));

        // Full locale with underscore
        assert_eq!(Language::from_locale_code("en_US"), Some(Language::English));
        assert_eq!(Language::from_locale_code("en_GB"), Some(Language::English));

        // Language only
        assert_eq!(Language::from_locale_code("en"), Some(Language::English));

        // Case-insensitive
        assert_eq!(Language::from_locale_code("EN"), Some(Language::English));
        assert_eq!(Language::from_locale_code("En-Us"), Some(Language::English));
        assert_eq!(Language::from_locale_code("EN_us"), Some(Language::English));
    }

    #[test]
    fn test_language_from_locale_code_unknown() {
        // Unknown locales should return None
        assert_eq!(Language::from_locale_code("unknown"), None);
        assert_eq!(Language::from_locale_code("xx-YY"), None);
        assert_eq!(Language::from_locale_code(""), None);

        // Currently unsupported locales
        assert_eq!(Language::from_locale_code("ko"), None);
        assert_eq!(Language::from_locale_code("fr"), None);
    }

    #[test]
    fn test_language_from_locale_code_supported_languages() {
        // Chinese Simplified
        assert_eq!(
            Language::from_locale_code("zh-CN"),
            Some(Language::ChineseSimplified)
        );
        assert_eq!(
            Language::from_locale_code("zh_Hans"),
            Some(Language::ChineseSimplified)
        );
        assert_eq!(
            Language::from_locale_code("zh"),
            Some(Language::ChineseSimplified)
        );

        // German
        assert_eq!(Language::from_locale_code("de"), Some(Language::German));
        assert_eq!(Language::from_locale_code("de-DE"), Some(Language::German));
        assert_eq!(Language::from_locale_code("de_AT"), Some(Language::German));

        // Spanish
        assert_eq!(Language::from_locale_code("es"), Some(Language::Spanish));
        assert_eq!(Language::from_locale_code("es-ES"), Some(Language::Spanish));
        assert_eq!(Language::from_locale_code("es_MX"), Some(Language::Spanish));

        // Japanese
        assert_eq!(Language::from_locale_code("ja"), Some(Language::Japanese));
        assert_eq!(
            Language::from_locale_code("ja-JP"),
            Some(Language::Japanese)
        );
    }

    #[test]
    fn test_language_from_system_locale_returns_valid_language() {
        // This test verifies that from_system_locale always returns a valid Language
        // (never panics, always falls back to English if needed)
        let detected = Language::from_system_locale();
        // Should be one of the available languages
        assert!(Language::all().contains(&detected));
    }

    #[test]
    fn test_settings_default_with_system_locale() {
        // Verify default_with_system_locale returns valid settings
        let settings = Settings::default_with_system_locale();

        // Language should be valid (will be English on most test systems)
        assert!(Language::all().contains(&settings.language));

        // All other fields should have their defaults
        assert_eq!(settings.theme, Theme::Light);
        assert_eq!(settings.font_size, 15.0);
        assert_eq!(settings.view_mode, ViewMode::Raw);
        assert!(settings.show_line_numbers);
    }

    #[test]
    fn test_settings_default_vs_default_with_system_locale() {
        // Both should return valid settings
        let default_settings = Settings::default();
        let locale_settings = Settings::default_with_system_locale();

        // All fields except language should be identical
        // (language in default_with_system_locale depends on system locale)
        assert_eq!(default_settings.theme, locale_settings.theme);
        assert_eq!(default_settings.font_size, locale_settings.font_size);
        assert_eq!(default_settings.view_mode, locale_settings.view_mode);
        assert_eq!(
            default_settings.show_line_numbers,
            locale_settings.show_line_numbers
        );
        assert_eq!(
            default_settings.max_recent_files,
            locale_settings.max_recent_files
        );
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // CSV Viewer Settings tests
    // ─────────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_csv_rainbow_columns_default() {
        let settings = Settings::default();
        assert!(
            !settings.csv_rainbow_columns,
            "Rainbow columns should be disabled by default"
        );
    }

    #[test]
    fn test_csv_rainbow_columns_backward_compatibility() {
        // Old JSON without csv_rainbow_columns field should default to false
        let json = r#"{"theme": "dark"}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert!(!settings.csv_rainbow_columns);
    }

    #[test]
    fn test_csv_rainbow_columns_serialization() {
        let settings = Settings {
            csv_rainbow_columns: true,
            ..Default::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert!(json.contains("\"csv_rainbow_columns\":true"));
    }

    #[test]
    fn test_csv_rainbow_columns_deserialization() {
        let json = r#"{"csv_rainbow_columns": true}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert!(settings.csv_rainbow_columns);
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // MinimapMode tests (Task 19)
    // ─────────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_minimap_mode_default() {
        assert_eq!(MinimapMode::default(), MinimapMode::Auto);
    }

    #[test]
    fn test_minimap_mode_serialization() {
        assert_eq!(
            serde_json::to_string(&MinimapMode::Auto).unwrap(),
            "\"auto\""
        );
        assert_eq!(
            serde_json::to_string(&MinimapMode::Semantic).unwrap(),
            "\"semantic\""
        );
        assert_eq!(
            serde_json::to_string(&MinimapMode::Pixel).unwrap(),
            "\"pixel\""
        );
    }

    #[test]
    fn test_minimap_mode_deserialization() {
        assert_eq!(
            serde_json::from_str::<MinimapMode>("\"auto\"").unwrap(),
            MinimapMode::Auto
        );
        assert_eq!(
            serde_json::from_str::<MinimapMode>("\"semantic\"").unwrap(),
            MinimapMode::Semantic
        );
        assert_eq!(
            serde_json::from_str::<MinimapMode>("\"pixel\"").unwrap(),
            MinimapMode::Pixel
        );
    }

    #[test]
    fn test_minimap_mode_display_name() {
        assert_eq!(MinimapMode::Auto.display_name(), "Auto");
        assert_eq!(MinimapMode::Semantic.display_name(), "Semantic");
        assert_eq!(MinimapMode::Pixel.display_name(), "Pixel");
    }

    #[test]
    fn test_minimap_mode_description() {
        // Verify descriptions are non-empty and different
        assert!(!MinimapMode::Auto.description().is_empty());
        assert!(!MinimapMode::Semantic.description().is_empty());
        assert!(!MinimapMode::Pixel.description().is_empty());
        assert_ne!(
            MinimapMode::Auto.description(),
            MinimapMode::Semantic.description()
        );
        assert_ne!(
            MinimapMode::Auto.description(),
            MinimapMode::Pixel.description()
        );
    }

    #[test]
    fn test_minimap_mode_all() {
        let all = MinimapMode::all();
        assert_eq!(all.len(), 3);
        assert!(all.contains(&MinimapMode::Auto));
        assert!(all.contains(&MinimapMode::Semantic));
        assert!(all.contains(&MinimapMode::Pixel));
    }

    #[test]
    fn test_minimap_mode_use_semantic() {
        // Auto mode: semantic for markdown, pixel for others
        assert!(MinimapMode::Auto.use_semantic(true)); // markdown -> semantic
        assert!(!MinimapMode::Auto.use_semantic(false)); // non-markdown -> pixel

        // Semantic mode: always semantic regardless of file type
        assert!(MinimapMode::Semantic.use_semantic(true));
        assert!(MinimapMode::Semantic.use_semantic(false));

        // Pixel mode: always pixel regardless of file type
        assert!(!MinimapMode::Pixel.use_semantic(true));
        assert!(!MinimapMode::Pixel.use_semantic(false));
    }

    #[test]
    fn test_settings_minimap_mode_default() {
        let settings = Settings::default();
        assert_eq!(settings.minimap_mode, MinimapMode::Auto);
    }

    #[test]
    fn test_settings_backward_compatibility_minimap_mode() {
        // Old JSON without minimap_mode field should default to Auto
        let json = r#"{"theme": "dark"}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.minimap_mode, MinimapMode::Auto);
    }

    #[test]
    fn test_settings_serialize_minimap_mode() {
        let settings = Settings {
            minimap_mode: MinimapMode::Semantic,
            ..Default::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert!(json.contains("\"minimap_mode\":\"semantic\""));
    }

    #[test]
    fn test_settings_deserialize_minimap_mode() {
        let json = r#"{"minimap_mode": "pixel"}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.minimap_mode, MinimapMode::Pixel);
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // Keyboard Shortcuts tests (Task 25)
    // ─────────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_key_modifiers_serialization() {
        let mods = KeyModifiers::ctrl_shift();
        let json = serde_json::to_string(&mods).unwrap();
        assert!(json.contains("\"ctrl\":true"));
        assert!(json.contains("\"shift\":true"));
        assert!(json.contains("\"alt\":false"));
    }

    #[test]
    fn test_key_modifiers_deserialization() {
        let json = r#"{"ctrl": true, "shift": false, "alt": true}"#;
        let mods: KeyModifiers = serde_json::from_str(json).unwrap();
        assert!(mods.ctrl);
        assert!(!mods.shift);
        assert!(mods.alt);
    }

    #[test]
    fn test_key_modifiers_display_string() {
        assert_eq!(KeyModifiers::none().display_string(), "");

        let ctrl_only = KeyModifiers::ctrl();
        let display = ctrl_only.display_string();
        // On macOS it's "Cmd", on others "Ctrl"
        assert!(display == "Ctrl" || display == "Cmd");

        let ctrl_shift = KeyModifiers::ctrl_shift();
        let display = ctrl_shift.display_string();
        assert!(display.contains("Shift"));
    }

    #[test]
    fn test_key_code_serialization() {
        assert_eq!(serde_json::to_string(&KeyCode::S).unwrap(), "\"s\"");
        assert_eq!(serde_json::to_string(&KeyCode::F1).unwrap(), "\"f1\"");
        assert_eq!(serde_json::to_string(&KeyCode::Tab).unwrap(), "\"tab\"");
        assert_eq!(serde_json::to_string(&KeyCode::Num1).unwrap(), "\"num1\"");
    }

    #[test]
    fn test_key_code_deserialization() {
        assert_eq!(
            serde_json::from_str::<KeyCode>("\"s\"").unwrap(),
            KeyCode::S
        );
        assert_eq!(
            serde_json::from_str::<KeyCode>("\"f11\"").unwrap(),
            KeyCode::F11
        );
        assert_eq!(
            serde_json::from_str::<KeyCode>("\"escape\"").unwrap(),
            KeyCode::Escape
        );
    }

    #[test]
    fn test_key_code_display_string() {
        assert_eq!(KeyCode::S.display_string(), "S");
        assert_eq!(KeyCode::F1.display_string(), "F1");
        assert_eq!(KeyCode::Tab.display_string(), "Tab");
        assert_eq!(KeyCode::ArrowUp.display_string(), "↑");
        assert_eq!(KeyCode::Backtick.display_string(), "`");
    }

    #[test]
    fn test_key_binding_display_string() {
        let binding = KeyBinding::new(KeyModifiers::ctrl(), KeyCode::S);
        let display = binding.display_string();
        assert!(display.contains("S"));

        let binding_no_mods = KeyBinding::new(KeyModifiers::none(), KeyCode::F11);
        assert_eq!(binding_no_mods.display_string(), "F11");
    }

    #[test]
    fn test_shortcut_command_default_binding() {
        let binding = ShortcutCommand::Save.default_binding();
        assert!(binding.modifiers.ctrl);
        assert!(!binding.modifiers.shift);
        assert_eq!(binding.key, KeyCode::S);

        let binding = ShortcutCommand::SaveAs.default_binding();
        assert!(binding.modifiers.ctrl);
        assert!(binding.modifiers.shift);
        assert_eq!(binding.key, KeyCode::S);

        let binding = ShortcutCommand::ToggleZenMode.default_binding();
        assert!(!binding.modifiers.ctrl);
        assert_eq!(binding.key, KeyCode::F11);
    }

    #[test]
    fn test_shortcut_command_all() {
        let all = ShortcutCommand::all();
        assert!(!all.is_empty());
        assert!(all.contains(&ShortcutCommand::Save));
        assert!(all.contains(&ShortcutCommand::Open));
        assert!(all.contains(&ShortcutCommand::FormatBold));
    }

    #[test]
    fn test_shortcut_command_category() {
        assert_eq!(ShortcutCommand::Save.category(), "File");
        assert_eq!(ShortcutCommand::Find.category(), "Search");
        assert_eq!(ShortcutCommand::FormatBold.category(), "Format");
        assert_eq!(ShortcutCommand::ToggleZenMode.category(), "View");
    }

    #[test]
    fn test_keyboard_shortcuts_default() {
        let shortcuts = KeyboardShortcuts::default();
        // Default shortcuts should return default bindings
        let save_binding = shortcuts.get(ShortcutCommand::Save);
        assert_eq!(save_binding.key, KeyCode::S);
        assert!(save_binding.modifiers.ctrl);
    }

    #[test]
    fn test_keyboard_shortcuts_custom_binding() {
        let mut shortcuts = KeyboardShortcuts::default();

        // Set a custom binding
        let custom = KeyBinding::new(KeyModifiers::alt(), KeyCode::S);
        shortcuts.set(ShortcutCommand::Save, custom);

        // Check it returns the custom binding
        let binding = shortcuts.get(ShortcutCommand::Save);
        assert!(binding.modifiers.alt);
        assert!(!binding.modifiers.ctrl);
        assert!(shortcuts.is_custom(ShortcutCommand::Save));
    }

    #[test]
    fn test_keyboard_shortcuts_reset() {
        let mut shortcuts = KeyboardShortcuts::default();

        // Set a custom binding
        shortcuts.set(
            ShortcutCommand::Save,
            KeyBinding::new(KeyModifiers::alt(), KeyCode::S),
        );
        assert!(shortcuts.is_custom(ShortcutCommand::Save));

        // Reset to default
        shortcuts.reset(ShortcutCommand::Save);
        assert!(!shortcuts.is_custom(ShortcutCommand::Save));

        // Should return default binding again
        let binding = shortcuts.get(ShortcutCommand::Save);
        assert!(binding.modifiers.ctrl);
    }

    #[test]
    fn test_keyboard_shortcuts_reset_all() {
        let mut shortcuts = KeyboardShortcuts::default();

        // Set some custom bindings
        shortcuts.set(
            ShortcutCommand::Save,
            KeyBinding::new(KeyModifiers::alt(), KeyCode::S),
        );
        shortcuts.set(
            ShortcutCommand::Open,
            KeyBinding::new(KeyModifiers::alt(), KeyCode::O),
        );

        // Reset all
        shortcuts.reset_all();

        // All should be defaults now
        assert!(!shortcuts.is_custom(ShortcutCommand::Save));
        assert!(!shortcuts.is_custom(ShortcutCommand::Open));
    }

    #[test]
    fn test_keyboard_shortcuts_conflict_detection() {
        let shortcuts = KeyboardShortcuts::default();

        // Get Save binding
        let save_binding = shortcuts.get(ShortcutCommand::Save);

        // There should be no conflict when checking against Save itself
        assert!(shortcuts
            .find_conflict(&save_binding, Some(ShortcutCommand::Save))
            .is_none());

        // If we don't exclude, Save should be found as using this binding
        assert_eq!(
            shortcuts.find_conflict(&save_binding, None),
            Some(ShortcutCommand::Save)
        );
    }

    #[test]
    fn test_keyboard_shortcuts_serialization() {
        let mut shortcuts = KeyboardShortcuts::default();
        shortcuts.set(
            ShortcutCommand::Save,
            KeyBinding::new(KeyModifiers::alt(), KeyCode::S),
        );

        let json = serde_json::to_string(&shortcuts).unwrap();
        assert!(json.contains("save"));
        assert!(json.contains("alt"));
    }

    #[test]
    fn test_keyboard_shortcuts_deserialization() {
        let json = r#"{"bindings": {"save": {"modifiers": {"ctrl": false, "shift": false, "alt": true}, "key": "s"}}}"#;
        let shortcuts: KeyboardShortcuts = serde_json::from_str(json).unwrap();

        let binding = shortcuts.get(ShortcutCommand::Save);
        assert!(binding.modifiers.alt);
        assert!(!binding.modifiers.ctrl);
    }

    #[test]
    fn test_settings_keyboard_shortcuts_default() {
        let settings = Settings::default();
        // Keyboard shortcuts should have default empty bindings map
        assert!(!settings.keyboard_shortcuts.is_custom(ShortcutCommand::Save));
    }

    #[test]
    fn test_settings_backward_compatibility_keyboard_shortcuts() {
        // Old JSON without keyboard_shortcuts field should default to empty bindings
        let json = r#"{"theme": "dark"}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert!(!settings.keyboard_shortcuts.is_custom(ShortcutCommand::Save));
    }

    #[test]
    fn test_commands_by_category() {
        let categories = KeyboardShortcuts::commands_by_category();

        // Should have multiple categories
        assert!(!categories.is_empty());

        // Each category should have at least one command
        for (name, commands) in &categories {
            assert!(!name.is_empty());
            assert!(!commands.is_empty());
        }

        // Find "File" category
        let file_cat = categories.iter().find(|(name, _)| *name == "File");
        assert!(file_cat.is_some());
        let (_, file_commands) = file_cat.unwrap();
        assert!(file_commands.contains(&ShortcutCommand::Save));
    }

    #[test]
    fn test_panel_visibility_defaults() {
        let settings = Settings::default();
        assert!(!settings.ai_panel_visible);
        assert!(!settings.database_panel_visible);
        assert!(!settings.ssh_panel_visible);
        assert!(!settings.productivity_panel_visible);
        assert!(settings.productivity_panel_docked);
    }

    #[test]
    fn test_settings_migration_old_config() {
        // Simulate old config without panel visibility fields
        let old_config = r#"{
            "theme": "dark",
            "font_size": 14.0
        }"#;

        let settings: Settings = serde_json::from_str(old_config).unwrap();
        // New fields should default to false
        assert!(!settings.ai_panel_visible);
    }

    #[test]
    fn test_settings_roundtrip() {
        let settings = Settings {
            ai_panel_visible: true,
            database_panel_visible: true,
            ..Default::default()
        };

        // Serialize
        let json = serde_json::to_string(&settings).unwrap();

        // Deserialize
        let loaded: Settings = serde_json::from_str(&json).unwrap();
        assert!(loaded.ai_panel_visible);
        assert!(loaded.database_panel_visible);
        assert!(!loaded.ssh_panel_visible);
    }

    #[test]
    fn test_code_execution_consent_defaults_and_roundtrip() {
        let s = Settings::default();
        assert!(!s.code_execution_consent_acknowledged);

        let settings = Settings {
            code_execution_consent_acknowledged: true,
            enable_code_execution: true,
            ..Default::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        let loaded: Settings = serde_json::from_str(&json).unwrap();
        assert!(loaded.code_execution_consent_acknowledged);
        assert!(loaded.enable_code_execution);
    }
}

#[test]
fn test_ui_zoom_default_and_old_config() {
    assert_eq!(Settings::default().ui_zoom, 1.0);
    // Old configs without ui_zoom deserialize to the default.
    let old_config = r#"{"theme":"dark","font_size":14.0}"#;
    let settings: Settings = serde_json::from_str(old_config).unwrap();
    assert_eq!(settings.ui_zoom, 1.0);
}

#[test]
fn test_ui_zoom_roundtrip_and_sanitize() {
    let custom = Settings {
        ui_zoom: 1.5,
        ..Settings::default()
    };
    let json = serde_json::to_string(&custom).unwrap();
    let loaded: Settings = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded.ui_zoom, 1.5);

    let mut s = Settings {
        ui_zoom: 42.0,
        ..Settings::default()
    };
    s.sanitize();
    assert_eq!(s.ui_zoom, Settings::MAX_UI_ZOOM);
    s.ui_zoom = 0.0;
    s.sanitize();
    assert_eq!(s.ui_zoom, Settings::MIN_UI_ZOOM);
    s.ui_zoom = f32::NAN;
    s.sanitize();
    assert_eq!(s.ui_zoom, 1.0);
}
