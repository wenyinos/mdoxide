//! WYSIWYG Markdown Editor Widget
//!
//! This module provides a WYSIWYG (What You See Is What You Get) markdown editor
//! that renders markdown as editable egui widgets, allowing users to edit content
//! directly in rendered view.
//!
//! # Features
//! - Parses markdown into AST using the parser from Task 19
//! - Renders each AST node as an editable egui widget
//! - Propagates edits back to markdown source
//! - Supports toggling between raw and rendered modes
//! - Theme-aware styling
//! - Word processor-like keyboard interactions (Enter, Backspace, Tab, Shift+Tab)
//!
//! # Keyboard Interactions (WYSIWYG Mode)
//! - **Enter in Paragraph**: Splits the paragraph at cursor into two paragraphs
//! - **Enter in List Item**: Splits the list item, inserting a new item after
//! - **Enter on Empty List Item**: Exits the list, creates a paragraph after
//! - **Enter in Heading**: Creates a new paragraph below the heading
//! - **Backspace at List Item Start**: Merges with previous item or converts to paragraph
//! - **Tab in List Item**: Indents to create nested list
//! - **Shift+Tab in Nested List**: Outdents to parent level
//!
//! # Example
//! ```ignore
//! let output = MarkdownEditor::new(&mut content)
//!     .with_settings(&settings)
//!     .show(ui);
//!
//! if output.changed {
//!     // Content was modified
//! }
//! ```

// Allow dead code and unused imports - this module has builder pattern methods and output fields for future extensibility
// - too_many_arguments: Rendering functions need many parameters for proper configuration
// - only_used_in_recursion: Recursive rendering functions pass context through
// - ptr_arg: Using &mut String for direct source modification
// - needless_range_loop: Index loops are clearer for line-by-line source manipulation
#![allow(dead_code)]
#![allow(unused_imports)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::only_used_in_recursion)]
#![allow(clippy::ptr_arg)]
#![allow(clippy::needless_range_loop)]

use crate::config::{EditorFont, HeaderSpacing, MaxLineWidth, ParagraphIndent, Settings, Theme};
use crate::fonts;
use crate::markdown::cache;
use crate::markdown::code_execution::CodeExecutionUi;
use crate::markdown::parser::{
    CalloutType, HeadingLevel, ListType, MarkdownDocument, MarkdownNode, MarkdownNodeType,
};
use crate::markdown::rendered_commit_undo;
use crate::markdown::rendered_session::{
    self, BlockRef, CommitPolicy, PendingActivation, RenderedEditSession,
};
use crate::markdown::widgets::{
    build_inline_markdown_layout_job, map_displayed_to_raw, CodeBlockData, EditableCodeBlock,
    EditableTable, MermaidBlock, MermaidBlockData, RenderedLinkState, RenderedLinkWidget,
    TableData, TableEditState, WidgetColors,
};
use crate::ui::{render_nav_buttons, NavAction};
use eframe::egui::{
    self, Color32, ColorImage, FontId, Key, Response, RichText, ScrollArea, TextEdit,
    TextureHandle, TextureOptions, Ui, Vec2,
};
use log::{debug, warn};
use rust_i18n::t;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

// Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
// Editor Mode
// Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

/// The editing mode for the markdown editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorMode {
    /// Raw markdown text editing mode
    #[default]
    Raw,
    /// WYSIWYG rendered editing mode
    Rendered,
}

// Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
// Editor Output
// Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

/// Result of showing the markdown editor widget.
/// egui temp-data key: source line of the block that currently owns the caret.
pub(in crate::markdown::editor) const FOCUS_LINE_ID: &str = "mdoxide.rendered.focus_line";
/// egui temp-data key: scroll offset to apply next frame for typewriter mode.
pub(in crate::markdown::editor) const TYPEWRITER_OFFSET_ID: &str =
    "mdoxide.rendered.typewriter_offset";

pub struct MarkdownEditorOutput {
    /// The egui response from the editor container.
    pub response: Response,
    /// Whether the content was modified.
    pub changed: bool,
    /// True when block-commit undo entries were queued this frame (see `rendered_commit_undo`).
    pub undo_recorded: bool,
    /// Current cursor position (line, column) - 0-indexed.
    pub cursor_position: (usize, usize),
    /// Current editing mode.
    pub mode: EditorMode,
    /// Focused element info for rendered mode (character range in source)
    pub focused_element: Option<FocusedElement>,
    /// Current scroll offset (for sync scrolling)
    pub scroll_offset: f32,
    /// Total content height inside the scroll area (for sync scrolling)
    pub content_height: f32,
    /// Viewport height of the scroll area (for sync scrolling)
    pub viewport_height: f32,
    /// Line-to-Y mappings for rendered mode (source_line -> rendered_y)
    /// Used for accurate scroll sync between Raw and Rendered modes
    pub line_mappings: Vec<LineMapping>,
    /// Wikilink target that was clicked (for navigation).
    /// When set, the caller should resolve this target to a file path and open it.
    pub wikilink_clicked: Option<String>,
}

/// Maps a source line range to a rendered Y position range.
/// Used for scroll synchronization between Raw and Rendered views.
#[derive(Debug, Clone, Default)]
pub struct LineMapping {
    /// Start line in source (1-indexed)
    pub start_line: usize,
    /// End line in source (1-indexed)  
    pub end_line: usize,
    /// Y position where this element starts in rendered view
    pub rendered_y: f32,
    /// Height of this element in rendered view (pixels)
    pub rendered_height: f32,
}

mod blocks;
mod cleanup;
mod culling;
mod image;
mod inline;
mod session_bridge;
mod source_patch;

pub use cleanup::{cleanup_rendered_editor_memory, cleanup_rendered_tab};
pub(crate) use source_patch::github_heading_slug;

pub(in crate::markdown::editor) use blocks::*;
pub(in crate::markdown::editor) use culling::*;
pub(in crate::markdown::editor) use image::*;
pub(in crate::markdown::editor) use inline::*;
pub(in crate::markdown::editor) use session_bridge::*;
pub(in crate::markdown::editor) use source_patch::{
    char_index_to_line_col, commit_unlink_markup, extract_line_prefix, format_heading,
    insert_output_block_after, line_to_char_index, rebuild_markdown, remove_link_markup,
    toggle_task_marker_in_line, update_code_block, update_link_in_source, update_source_line,
    update_source_range, update_table_in_source,
};

/// Information about the currently focused element in rendered mode.
#[derive(Debug, Clone)]
pub struct FocusedElement {
    /// Start character index in source markdown
    pub start_char: usize,
    /// End character index in source markdown
    pub end_char: usize,
    /// Selection within the element (relative to element start)
    pub selection: Option<(usize, usize)>,
}

// Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
// Theme Colors
// Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

/// Theme-aware colors for the WYSIWYG editor.
#[derive(Debug, Clone)]
pub struct EditorColors {
    /// Background color
    pub background: Color32,
    /// Primary text color
    pub text: Color32,
    /// Heading text color
    pub heading: Color32,
    /// Code background color
    pub code_bg: Color32,
    /// Code text color
    pub code_text: Color32,
    /// Block quote border color
    pub quote_border: Color32,
    /// Block quote text color
    pub quote_text: Color32,
    /// Link color
    pub link: Color32,
    /// Horizontal rule color
    pub hr: Color32,
    /// List bullet/number color
    pub list_marker: Color32,
    /// Task list checkbox color
    pub checkbox: Color32,
}

impl EditorColors {
    /// Create colors for the given theme and user accent. Hyperlink color stays standard blue.
    pub fn from_theme(theme: Theme, visuals: &egui::Visuals, accent: Color32) -> Self {
        let mut c = match theme {
            Theme::Dark => Self::dark(),
            Theme::Light => Self::light(),
            Theme::DuskfoxBlurred => Self::dark(),
            Theme::System => {
                if visuals.dark_mode {
                    Self::dark()
                } else {
                    Self::light()
                }
            }
        };
        let dark = match theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::DuskfoxBlurred => true,
            Theme::System => visuals.dark_mode,
        };
        if theme != Theme::DuskfoxBlurred {
            c.heading = accent;
            c.checkbox = accent;
        }
        c.link = crate::theme::accent::standard_link_color(dark);
        c
    }

    /// Dark theme colors (default accent/link before `from_theme` overrides).
    pub fn dark() -> Self {
        Self {
            background: Color32::from_rgb(30, 30, 30),
            text: Color32::from_rgb(220, 220, 220),
            heading: Color32::from_rgb(100, 180, 255),
            code_bg: Color32::from_rgb(45, 45, 45),
            code_text: Color32::from_rgb(200, 200, 150),
            quote_border: Color32::from_rgb(80, 80, 80),
            quote_text: Color32::from_rgb(180, 180, 180),
            link: Color32::from_rgb(100, 180, 255),
            hr: Color32::from_rgb(80, 80, 80),
            list_marker: Color32::from_rgb(150, 150, 150),
            checkbox: Color32::from_rgb(100, 180, 255),
        }
    }

    /// Light theme colors.
    pub fn light() -> Self {
        Self {
            background: Color32::from_rgb(255, 255, 255),
            text: Color32::from_rgb(30, 30, 30),
            heading: Color32::from_rgb(0, 100, 180),
            code_bg: Color32::from_rgb(245, 245, 245),
            code_text: Color32::from_rgb(80, 80, 80),
            quote_border: Color32::from_rgb(200, 200, 200),
            quote_text: Color32::from_rgb(100, 100, 100),
            link: Color32::from_rgb(0, 100, 180),
            hr: Color32::from_rgb(200, 200, 200),
            list_marker: Color32::from_rgb(100, 100, 100),
            checkbox: Color32::from_rgb(0, 100, 180),
        }
    }
}

// Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
// Editable Node State
// Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

/// State for an editable node in the WYSIWYG editor.
/// This tracks the text content and modification status of each editable element.
#[derive(Debug, Clone)]
pub(in crate::markdown::editor) struct EditableNode {
    /// Unique ID for this node
    pub(in crate::markdown::editor) id: usize,
    /// The text content being edited
    pub(in crate::markdown::editor) text: String,
    /// Start line in source (for mapping back)
    pub(in crate::markdown::editor) start_line: usize,
    /// End line in source (for mapping back)
    pub(in crate::markdown::editor) end_line: usize,
    /// Whether this node was modified
    pub(in crate::markdown::editor) modified: bool,
}

/// Tracks all editable nodes and their states.
#[derive(Debug, Clone, Default)]
pub(in crate::markdown::editor) struct EditState {
    /// All editable nodes indexed by their ID
    pub(in crate::markdown::editor) nodes: Vec<EditableNode>,
    /// Counter for generating unique node IDs
    next_id: usize,
    /// Currently focused node ID
    pub(in crate::markdown::editor) focused_node: Option<usize>,
    /// Selection within the focused node (start, end) - relative to node text
    focused_selection: Option<(usize, usize)>,
}

impl EditState {
    pub(in crate::markdown::editor) fn new() -> Self {
        Self::default()
    }

    pub(in crate::markdown::editor) fn add_node(
        &mut self,
        text: String,
        start_line: usize,
        end_line: usize,
    ) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.nodes.push(EditableNode {
            id,
            text,
            start_line,
            end_line,
            modified: false,
        });
        id
    }

    pub(in crate::markdown::editor) fn get_node_mut(
        &mut self,
        id: usize,
    ) -> Option<&mut EditableNode> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    pub(in crate::markdown::editor) fn any_modified(&self) -> bool {
        self.nodes.iter().any(|n| n.modified)
    }

    pub(in crate::markdown::editor) fn clear(&mut self) {
        self.nodes.clear();
        self.next_id = 0;
        self.focused_node = None;
        self.focused_selection = None;
    }

    /// Set the currently focused node and selection within it
    pub(in crate::markdown::editor) fn set_focus(
        &mut self,
        node_id: usize,
        selection: Option<(usize, usize)>,
    ) {
        self.focused_node = Some(node_id);
        self.focused_selection = selection;
    }

    /// Get focused element info for the output
    pub(in crate::markdown::editor) fn get_focused_element(
        &self,
        source: &str,
    ) -> Option<FocusedElement> {
        let node_id = self.focused_node?;
        let node = self.nodes.iter().find(|n| n.id == node_id)?;

        // Convert line numbers to character indices
        let start_char = line_to_char_index(source, node.start_line);
        let end_char = line_to_char_index(source, node.end_line + 1).min(source.len());

        Some(FocusedElement {
            start_char,
            end_char,
            selection: self.focused_selection,
        })
    }
}

// Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
// Markdown Editor Widget
// Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

/// A WYSIWYG markdown editor widget.
///
/// This widget provides two editing modes:
/// - **Raw mode**: Plain text editing of markdown source
/// - **Rendered mode**: Edit content through styled, semantic egui widgets
///
/// In rendered mode, each markdown element (headings, paragraphs, lists, etc.)
/// is rendered as an editable widget. Edits are synchronized back to the
/// underlying markdown source.
///
/// # Example
///
/// ```ignore
/// let output = MarkdownEditor::new(&mut content)
///     .mode(EditorMode::Rendered)
///     .font_size(14.0)
///     .show(ui);
/// ```
pub struct MarkdownEditor<'a> {
    /// The markdown content being edited
    content: &'a mut String,
    /// Current editing mode
    mode: EditorMode,
    /// Font size for the editor
    font_size: f32,
    /// Font family for the editor
    font_family: EditorFont,
    /// Whether word wrap is enabled
    word_wrap: bool,
    /// Theme for styling
    theme: Theme,
    /// User accent (matches Settings.accent_color)
    accent_rgb: [u8; 3],
    /// Custom ID for the editor
    id: Option<egui::Id>,
    /// Line number to scroll to (1-indexed, from outline navigation)
    scroll_to_line: Option<usize>,
    /// Pending scroll offset to apply (for sync scrolling on mode switch)
    pending_scroll_offset: Option<f32>,
    /// Maximum line width setting for centering text column
    max_line_width: MaxLineWidth,
    /// Whether Zen Mode is enabled (centered text column)
    zen_mode: bool,
    /// Dim non-focused blocks (focus mode)
    focus_mode: bool,
    /// Keep the focused block vertically centred while typing
    typewriter_mode: bool,
    /// Maximum column width in characters for Zen Mode centering
    zen_max_column_width: f32,
    /// CJK paragraph first-line indentation
    paragraph_indent: ParagraphIndent,
    /// Vertical spacing between headers in rendered view
    header_spacing: HeaderSpacing,
    /// File context for wikilink resolution (current file dir + workspace root)
    wikilink_context: Option<WikilinkContext>,
    /// Treat soft breaks as hard line breaks in rendered view
    strict_line_breaks: bool,
    /// Search match byte ranges for overlay highlighting in rendered view
    search_highlights: Option<Vec<(usize, usize)>>,
    /// Whether rendered preview editing is locked.
    preview_locked: bool,
    /// Directory used to resolve relative links.
    document_dir: Option<std::path::PathBuf>,
    /// Index of the currently focused search match
    current_search_match: usize,
    /// Gating and cwd for running fenced code from the preview (optional).
    code_execution: Option<CodeExecutionUi>,
    /// External-invalidation epoch from tab state; scopes rendered widget ids (see PRD).
    source_epoch: u64,
    /// Stable document id for revision-keyed AST caching (0 = uncached caller).
    document_id: usize,
    /// Document revision for revision-keyed AST caching.
    content_version: u64,
}

/// Context for resolving wikilinks to actual files during rendering.
/// Stored in egui memory per-frame so `render_wikilink` can check file existence.
#[derive(Debug, Clone)]
pub struct WikilinkContext {
    /// Directory of the currently open file (for relative resolution)
    pub current_dir: Option<PathBuf>,
    /// Workspace root (for workspace-wide resolution)
    pub workspace_root: Option<PathBuf>,
}

impl<'a> MarkdownEditor<'a> {
    /// Create a new markdown editor for the given content.
    pub fn new(content: &'a mut String) -> Self {
        Self {
            content,
            mode: EditorMode::Raw,
            font_size: 14.0,
            font_family: EditorFont::default(),
            word_wrap: true,
            theme: Theme::Light,
            accent_rgb: crate::theme::accent::DEFAULT_ACCENT_RGB,
            id: None,
            scroll_to_line: None,
            pending_scroll_offset: None,
            max_line_width: MaxLineWidth::Off,
            zen_mode: false,
            focus_mode: false,
            typewriter_mode: false,
            zen_max_column_width: 80.0,
            paragraph_indent: ParagraphIndent::Off,
            header_spacing: HeaderSpacing::default(),
            wikilink_context: None,
            strict_line_breaks: false,
            search_highlights: None,
            preview_locked: false,
            document_dir: None,
            current_search_match: 0,
            code_execution: None,
            source_epoch: 0,
            document_id: 0,
            content_version: 0,
        }
    }

    /// Set the editing mode.
    #[must_use]
    pub fn mode(mut self, mode: EditorMode) -> Self {
        self.mode = mode;
        self
    }

    /// Set the font size.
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

    /// Set the directory used to resolve relative links.
    #[must_use]
    pub fn document_dir(mut self, dir: Option<std::path::PathBuf>) -> Self {
        self.document_dir = dir;
        self
    }

    /// Lock rendered preview editing (raw/split-left stays editable).
    #[must_use]
    pub fn preview_locked(mut self, locked: bool) -> Self {
        self.preview_locked = locked;
        self
    }

    /// Set the theme.
    #[must_use]
    pub fn theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    /// Set the font family.
    #[must_use]
    pub fn font_family(mut self, font_family: EditorFont) -> Self {
        self.font_family = font_family;
        self
    }

    /// Set a custom ID for the editor.
    #[must_use]
    pub fn id(mut self, id: egui::Id) -> Self {
        self.id = Some(id);
        self
    }

    /// Set a line to scroll to (1-indexed, for outline navigation).
    #[must_use]
    pub fn scroll_to_line(mut self, line: Option<usize>) -> Self {
        self.scroll_to_line = line;
        self
    }

    /// Set a pending scroll offset to apply (for sync scrolling on mode switch).
    #[must_use]
    pub fn pending_scroll_offset(mut self, offset: Option<f32>) -> Self {
        self.pending_scroll_offset = offset;
        self
    }

    /// Set the maximum line width for text centering.
    ///
    /// When enabled and the viewport is wider than the specified width,
    /// text is constrained to that width and centered horizontally.
    #[must_use]
    pub fn max_line_width(mut self, width: MaxLineWidth) -> Self {
        self.max_line_width = width;
        self
    }

    /// Dim every block except the focused one.
    #[must_use]
    pub fn focus_mode(mut self, enabled: bool) -> Self {
        self.focus_mode = enabled;
        self
    }

    /// Keep the focused block vertically centred while typing.
    #[must_use]
    pub fn typewriter_mode(mut self, enabled: bool) -> Self {
        self.typewriter_mode = enabled;
        self
    }

    /// Enable Zen Mode with centered text column.
    ///
    /// When enabled, the text content is centered horizontally with a maximum
    /// column width (in characters), while the editor background fills the available space.
    /// Zen Mode takes priority over max_line_width setting.
    #[must_use]
    pub fn zen_mode(mut self, enabled: bool, max_column_width: f32) -> Self {
        self.zen_mode = enabled;
        self.zen_max_column_width = max_column_width;
        self
    }

    /// Set the CJK paragraph first-line indentation.
    ///
    /// When enabled, paragraphs in rendered view will have first-line indentation
    /// following Chinese (2em) or Japanese (1em) typography conventions.
    #[must_use]
    pub fn paragraph_indent(mut self, indent: ParagraphIndent) -> Self {
        self.paragraph_indent = indent;
        self
    }

    /// Set the vertical spacing between headers in rendered view.
    #[must_use]
    pub fn header_spacing(mut self, spacing: HeaderSpacing) -> Self {
        self.header_spacing = spacing;
        self
    }

    /// Set the wikilink resolution context (current file directory and workspace root).
    ///
    /// When provided, wikilinks that cannot be resolved to existing files are
    /// rendered with a distinct "broken link" visual style.
    #[must_use]
    pub fn wikilink_context(mut self, ctx: WikilinkContext) -> Self {
        self.wikilink_context = Some(ctx);
        self
    }

    #[must_use]
    pub fn accent_rgb(mut self, rgb: [u8; 3]) -> Self {
        self.accent_rgb = rgb;
        self
    }

    /// Set strict line breaks mode.
    ///
    /// When enabled, soft breaks (single newlines) in markdown source are
    /// rendered as hard line breaks instead of being collapsed to spaces.
    #[must_use]
    pub fn strict_line_breaks(mut self, enabled: bool) -> Self {
        self.strict_line_breaks = enabled;
        self
    }

    /// Set search highlights to render as overlays in the rendered view.
    #[must_use]
    pub fn search_highlights(mut self, matches: Vec<(usize, usize)>, current: usize) -> Self {
        self.search_highlights = Some(matches);
        self.current_search_match = current;
        self
    }

    /// Apply settings to the editor widget.
    #[must_use]
    pub fn with_settings(mut self, settings: &Settings) -> Self {
        self.font_size = settings.font_size;
        self.font_family = settings.font_family.clone();
        self.word_wrap = settings.word_wrap;
        self.theme = settings.theme;
        self.max_line_width = settings.max_line_width;
        self.paragraph_indent = settings.paragraph_indent;
        self.strict_line_breaks = settings.strict_line_breaks;
        self.accent_rgb = settings.accent_color;
        self.code_execution = Some(CodeExecutionUi::from_settings(settings));
        self
    }

    /// Snapshot for code-block **Run** (preview cwd, timeouts, and permission flags).
    #[must_use]
    pub fn code_execution(mut self, ctx: CodeExecutionUi) -> Self {
        self.code_execution = Some(ctx);
        self
    }

    /// Per-tab external invalidation epoch for stable rendered widget ids.
    ///
    /// Bumps only on raw edits, undo/redo, reload, etc. — not on rendered WYSIWYG commits.
    #[must_use]
    pub fn source_epoch(mut self, epoch: u64) -> Self {
        self.source_epoch = epoch;
        self
    }

    /// Set the stable document id used for revision-keyed AST caching.
    #[must_use]
    pub fn document_id(mut self, id: usize) -> Self {
        self.document_id = id;
        self
    }

    /// Set the document revision used for revision-keyed AST caching.
    #[must_use]
    pub fn content_version(mut self, version: u64) -> Self {
        self.content_version = version;
        self
    }

    /// Show the editor widget and return the output.
    pub fn show(self, ui: &mut Ui) -> MarkdownEditorOutput {
        let id = self.id.unwrap_or_else(|| ui.id().with("markdown_editor"));
        let accent = Color32::from_rgb(self.accent_rgb[0], self.accent_rgb[1], self.accent_rgb[2]);
        ui.ctx().data_mut(|d| {
            d.insert_temp(crate::markdown::markdown_accent_temp_id(), accent);
        });
        let colors = EditorColors::from_theme(self.theme, ui.visuals(), accent);

        match self.mode {
            EditorMode::Raw => self.show_raw_editor(ui, id),
            EditorMode::Rendered => self.show_rendered_editor(ui, id, &colors),
        }
    }

    /// Show the raw text editor (plain markdown editing).
    fn show_raw_editor(self, ui: &mut Ui, id: egui::Id) -> MarkdownEditorOutput {
        let font_size = self.font_size;
        let word_wrap = self.word_wrap;
        let editor_font = self.font_family.clone();

        let font_family = fonts::get_rendered_styled_font_family(false, false, &editor_font);

        let scroll_output = ScrollArea::vertical()
            .id_salt(id.with("scroll"))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let font_family_clone = font_family.clone();
                let mut layouter = move |ui: &Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
                    let text = buf.as_str();
                    let font_id = FontId::new(font_size, font_family_clone.clone());
                    let mut layout_job = egui::text::LayoutJob::default();
                    layout_job.wrap.max_width = if word_wrap { wrap_width } else { f32::INFINITY };
                    layout_job.append(
                        text,
                        0.0,
                        egui::text::TextFormat {
                            font_id,
                            color: ui.visuals().text_color(),
                            line_height: Some(
                                font_size * crate::markdown::RENDER_LINE_HEIGHT_FACTOR,
                            ),
                            ..Default::default()
                        },
                    );
                    ui.fonts_mut(|f| f.layout_job(layout_job))
                };

                TextEdit::multiline(self.content)
                    .id(id)
                    .frame(egui::Frame::NONE)
                    .font(FontId::new(font_size, font_family.clone()))
                    .desired_width(f32::INFINITY)
                    .layouter(&mut layouter)
                    .show(ui)
            });

        let text_output = scroll_output.inner;
        let changed = text_output.response.changed();

        let cursor_position = if let Some(cursor_range) = text_output.cursor_range {
            let cursor = cursor_range.primary;
            char_index_to_line_col(self.content, cursor.index)
        } else {
            (0, 0)
        };

        if changed {
            debug!("Raw editor content changed");
        }

        MarkdownEditorOutput {
            response: text_output.response.response,
            changed,
            undo_recorded: false,
            cursor_position,
            mode: EditorMode::Raw,
            focused_element: None, // Raw mode doesn't use element tracking
            scroll_offset: scroll_output.state.offset.y,
            content_height: scroll_output.content_size.y,
            viewport_height: scroll_output.inner_rect.height(),
            line_mappings: Vec::new(), // Raw mode doesn't need line mappings
            wikilink_clicked: None,    // Raw mode doesn't have clickable wikilinks
        }
    }

    /// Show the WYSIWYG rendered editor.
    ///
    /// Rendered block editing is coordinated by [`RenderedEditSession`](crate::markdown::rendered_session::RenderedEditSession).
    /// See `docs/technical/markdown/rendered-edit-session.md`.
    fn show_rendered_editor(
        self,
        ui: &mut Ui,
        id: egui::Id,
        colors: &EditorColors,
    ) -> MarkdownEditorOutput {
        rendered_commit_undo::begin_frame(ui.ctx());

        let mut edit_state = EditState::new();

        // Clear the link click consumed flag at start of each frame
        // This prevents stale flags from previous frames affecting edit mode entry
        ui.memory_mut(|mem| {
            mem.data
                .remove::<bool>(egui::Id::new("link_click_consumed_this_frame"));
        });

        // Store wikilink resolution context in egui memory so render_wikilink can access it
        if let Some(ctx) = &self.wikilink_context {
            ui.memory_mut(|mem| {
                mem.data
                    .insert_temp(egui::Id::new("wikilink_resolution_context"), ctx.clone());
            });
        }

        crate::markdown::widgets::set_link_base_dir(self.document_dir.clone());

        // Store strict line breaks flag in egui memory for render_inline_node
        ui.memory_mut(|mem| {
            mem.data
                .insert_temp(egui::Id::new("strict_line_breaks"), self.strict_line_breaks);
        });

        let code_exec_ctx = self
            .code_execution
            .clone()
            .unwrap_or_else(CodeExecutionUi::disabled);
        ui.memory_mut(|mem| {
            mem.data.insert_temp(
                crate::markdown::code_execution::code_execution_ctx_id(),
                code_exec_ctx,
            );
        });

        // Parse the markdown content (cached by blake3 hash â€” skips re-parse when unchanged)
        let doc = match cache::get_or_parse_versioned(
            self.document_id,
            self.content_version,
            self.content,
        ) {
            Ok(doc) => doc,
            Err(e) => {
                ui.colored_label(Color32::RED, format!("Parse error: {}", e));
                return self.show_raw_editor(ui, id);
            }
        };

        set_current_rendered_doc(&doc);

        // DEBUG: Document structure logging removed - was too verbose (every frame)
        // Enable manually if needed for debugging:
        // debug!("[LIST_DEBUG] Document has {} top-level nodes", doc.root.children.len());

        // Calculate scroll offset for outline navigation if needed
        // Uses same calculation as Raw mode for consistency:
        // - 1-indexed line input, converted to 0-indexed
        // - Position at 1/4 from top (better visibility than 1/3)
        let target_scroll_offset: Option<f32> = if let Some(target_line) = self.scroll_to_line {
            let font_id = FontId::new(
                self.font_size,
                fonts::get_rendered_styled_font_family(false, false, &self.font_family),
            );
            let line_height = ui.fonts_mut(|f| f.row_height(&font_id));
            let viewport_height = ui.available_height();
            // Convert 1-indexed to 0-indexed for calculation
            let line_index = target_line.saturating_sub(1);
            let target_y = line_index as f32 * line_height;
            // Position at 1/4 from top for better visibility tolerance
            Some((target_y - viewport_height * 0.25).max(0.0))
        } else {
            None
        };

        // Check for pending navigation scroll from nav buttons (stored in previous frame)
        let nav_scroll_id = id.with("nav_scroll_target");
        let pending_nav_scroll: Option<f32> = ui.memory(|mem| mem.data.get_temp(nav_scroll_id));
        if pending_nav_scroll.is_some() {
            // Clear the pending scroll after reading it
            ui.memory_mut(|mem| {
                mem.data.remove::<f32>(nav_scroll_id);
            });
        }

        // Ctrl+Scroll Zoom: detect before ScrollArea consumes the scroll events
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

        if let Some(is_zoom_in) = ctrl_scroll_zoom {
            if is_zoom_in {
                egui::gui_zoom::zoom_in(ui.ctx());
            } else {
                egui::gui_zoom::zoom_out(ui.ctx());
            }
            ui.input_mut(|i| {
                i.smooth_scroll_delta = egui::Vec2::ZERO;
                i.events.retain(|e| {
                    !matches!(e, egui::Event::MouseWheel { modifiers, .. } if modifiers.command)
                });
            });
        }

        // Ctrl+Home / Ctrl+End: jump to document start/end in Rendered view.
        // Inline TextEdits would otherwise consume these keys and only navigate
        // within the focused block, which is not what users expect.
        let (doc_jump_home, doc_jump_end) = ui.input(|i| {
            if !i.modifiers.command {
                return (false, false);
            }
            (i.key_pressed(Key::Home), i.key_pressed(Key::End))
        });
        let doc_edge_scroll: Option<f32> = if doc_jump_home {
            Some(0.0)
        } else if doc_jump_end {
            // Use cached content height from the prior frame's culling state so we
            // land precisely at the bottom. f32::INFINITY breaks egui's scrollbar
            // math; a finite fallback gets clamped to the real max by egui.
            let total_h: Option<f32> = ui.memory(|mem| {
                mem.data
                    .get_temp::<ViewportCullingState>(id.with("viewport_culling"))
                    .map(|s| s.total_height)
            });
            Some(total_h.unwrap_or(1.0e9))
        } else {
            None
        };
        if doc_edge_scroll.is_some() {
            ui.input_mut(|i| {
                i.events.retain(|e| {
                    !matches!(
                        e,
                        egui::Event::Key {
                            key: Key::Home | Key::End,
                            pressed: true,
                            modifiers,
                            ..
                        } if modifiers.command
                    )
                });
            });
        }

        let _tab_guard = RenderedTabScopeGuard::enter(self.document_id);

        // Previous frame's focused block line (focus mode dims the others).
        let focus_line_prev = ui.memory(|mem| mem.data.get_temp::<usize>(id.with(FOCUS_LINE_ID)));

        // Render the document in a scroll area
        let mut scroll_area = ScrollArea::vertical()
            .id_salt(id.with("rendered_scroll"))
            .auto_shrink([false, false]);

        let height_fixup_id = id.with("rendered_height_fixup");
        let scroll_cooldown_id = id.with("rendered_scroll_cooldown");
        let user_scrolling = is_active_scroll_input(ui);
        if user_scrolling {
            ui.memory_mut(|mem| {
                mem.data.insert_temp(scroll_cooldown_id, Instant::now());
            });
            ui.memory_mut(|mem| mem.data.remove::<f32>(height_fixup_id));
        } else if let Some(offset) = ui.memory(|mem| mem.data.get_temp::<f32>(height_fixup_id)) {
            ui.memory_mut(|mem| mem.data.remove::<f32>(height_fixup_id));
            scroll_area = scroll_area.vertical_scroll_offset(offset);
        }
        let within_scroll_cooldown = ui
            .memory(|mem| mem.data.get_temp::<Instant>(scroll_cooldown_id))
            .is_some_and(|t| t.elapsed() < Duration::from_millis(200));

        // Priority order for scroll offset:
        // 0. Ctrl+Home / Ctrl+End (highest — explicit user navigation)
        // 1. Nav button scroll (from previous frame)
        // 2. Pending scroll offset from mode switch
        // 3. Target scroll offset from outline navigation
        if let Some(offset) = doc_edge_scroll {
            scroll_area = scroll_area.vertical_scroll_offset(offset);
        } else if let Some(offset) = pending_nav_scroll {
            scroll_area = scroll_area.vertical_scroll_offset(offset);
            log::debug!(
                "Applied nav button scroll offset in rendered mode: {}",
                offset
            );
        } else if let Some(offset) = self.pending_scroll_offset {
            scroll_area = scroll_area.vertical_scroll_offset(offset);
            log::debug!("Applied pending scroll offset in rendered mode: {}", offset);
        } else if let Some(offset) = target_scroll_offset {
            scroll_area = scroll_area.vertical_scroll_offset(offset);
        } else if let Some(offset) =
            ui.memory(|mem| mem.data.get_temp::<f32>(id.with(TYPEWRITER_OFFSET_ID)))
        {
            ui.memory_mut(|mem| mem.data.remove::<f32>(id.with(TYPEWRITER_OFFSET_ID)));
            scroll_area = scroll_area.vertical_scroll_offset(offset);
        }

        // O(1) content revision key for viewport culling & footnote caching.
        // Avoids per-frame full-document DefaultHasher scans.
        let effective_content_version = if self.content_version != 0 {
            self.content_version
        } else {
            (self.content.len() as u64) ^ self.source_epoch.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        };
        let source_epoch = self.source_epoch;
        let mut rendered_session = rendered_session::load_for_epoch(ui, id, source_epoch);
        rendered_session.locked = self.preview_locked;
        if rendered_session.locked {
            rendered_session.active = None;
            rendered_session.block_cursor = None;
        }
        if rendered_session.active.is_some() {
            rendered_session.block_cursor = None;
        }

        // Keyboard block navigation: only collect `navigable_blocks` when a nav key
        // is pressed or a block cursor is already active.
        let nav_key_pressed = rendered_session.active.is_none()
            && !rendered_session.locked
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|input| {
                input.key_pressed(egui::Key::ArrowDown)
                    || input.key_pressed(egui::Key::ArrowUp)
                    || input.key_pressed(egui::Key::Enter)
            });

        if nav_key_pressed || rendered_session.block_cursor.is_some() {
            let folded_for_nav = rendered_session.folded_headings.clone();
            let hidden_for_nav = compute_hidden_blocks(&doc.root.children, &folded_for_nav);
            let mut navigable_blocks: Vec<BlockRef> = Vec::new();
            for (index, child) in doc.root.children.iter().enumerate() {
                if hidden_for_nav.get(index).copied().unwrap_or(false) {
                    continue;
                }
                collect_navigable_blocks(child, true, &mut navigable_blocks);
            }
            if nav_key_pressed {
                let forward = ui.input(|input| input.key_pressed(egui::Key::ArrowDown));
                let backward = ui.input(|input| input.key_pressed(egui::Key::ArrowUp));
                if forward || backward {
                    if let Some(index) = next_block_index(
                        rendered_session.block_cursor,
                        navigable_blocks.len(),
                        forward,
                    ) {
                        rendered_session.block_cursor = Some(index);
                        ui.ctx().request_repaint();
                        let key = if forward {
                            egui::Key::ArrowDown
                        } else {
                            egui::Key::ArrowUp
                        };
                        ui.input_mut(|input| {
                            input.consume_key(egui::Modifiers::NONE, key);
                        });
                    }
                }

                if ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    if let Some(block) = rendered_session
                        .block_cursor
                        .and_then(|index| navigable_blocks.get(index).copied())
                    {
                        rendered_session.switch_to(
                            block,
                            PendingActivation {
                                cursor_char_index: Some(0),
                                request_focus: true,
                            },
                            &mut |_block, _state| {},
                        );
                        if let Some(state) = rendered_session.blocks.get_mut(&block) {
                            state.formatted_editing = true;
                        }
                        ui.input_mut(|input| {
                            input.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
                        });
                    }
                }
            }
            set_current_block_cursor(
                rendered_session
                    .block_cursor
                    .and_then(|index| navigable_blocks.get(index).copied()),
            );
        } else {
            set_current_block_cursor(None);
        }

        // Collect line mappings during render for scroll sync
        let mut line_mappings: Vec<LineMapping> = Vec::new();

        // Calculate content width and centering margin
        // Both Zen mode and non-zen mode use max_line_width setting
        // Zen mode: centers content; Non-zen mode: left-aligned
        let char_width = self.font_size * 0.6; // Approximate average character width
        let outer_available_width = ui.available_width();

        let (content_margin, effective_content_width) =
            if let Some(max_width_px) = self.max_line_width.to_pixels(char_width) {
                // max_line_width is set - constrain width
                // Cap to available width to prevent overflow
                let effective_width = max_width_px.min(outer_available_width);

                if self.zen_mode {
                    // Zen mode: center the content
                    let margin = if outer_available_width > effective_width {
                        (outer_available_width - effective_width) / 2.0
                    } else {
                        0.0
                    };
                    (margin, Some(effective_width))
                } else {
                    // Non-zen mode: left-aligned (no margin)
                    (0.0, Some(effective_width))
                }
            } else {
                // No max_line_width set - use full available width, no centering
                (0.0, None)
            };

        // â”€â”€ Viewport culling state â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
        let culling_id = id.with("viewport_culling");
        let culling_state: Option<ViewportCullingState> =
            ui.memory(|mem| mem.data.get_temp(culling_id));
        let previous_total_height = culling_state.as_ref().map(|cs| cs.total_height);

        let block_count = doc.root.children.len();
        let block_line_ranges = block_line_ranges_from_nodes(&doc.root.children);
        // Footnote numbers are cached per tab by `effective_content_version`.
        let tab_id = self.document_id;
        let cached_footnotes = ui.memory_mut(|mem| {
            let rt = mem.data.get_temp_mut_or_default::<RenderedTabRuntime>(
                RenderedTabRuntime::id_for_tab(tab_id),
            );
            if let Some((ver, ref map)) = rt.footnote_cache {
                if ver == effective_content_version {
                    return map.clone();
                }
            }
            let built = build_footnote_numbers(&doc.root);
            rt.footnote_cache = Some((effective_content_version, built.clone()));
            built
        });
        FOOTNOTE_NUMBERS.with(|cell| {
            *cell.borrow_mut() = cached_footnotes;
        });
        // Menu "fold all / unfold all" applies to every top-level heading first.
        if let Some(fold) = take_fold_all_request() {
            rendered_session.folded_headings.clear();
            if fold {
                for child in &doc.root.children {
                    if matches!(child.node_type, MarkdownNodeType::Heading { .. }) {
                        rendered_session.folded_headings.insert(child.start_line);
                    }
                }
            }
        }
        // Folded heading sections: hidden blocks keep zero height in the culling
        // state so scroll offsets stay consistent across frames.
        let folded_headings = rendered_session.folded_headings.clone();
        let hidden_blocks = compute_hidden_blocks(&doc.root.children, &folded_headings);
        let current_fold_signature = fold_signature(&folded_headings);
        let block_structure_valid = culling_state.as_ref().map_or(false, |s| {
            s.block_heights.len() == block_count
                && (s.available_width - outer_available_width).abs() < 1.0
                && s.fold_signature == current_fold_signature
                && block_structure_matches(&s.block_line_ranges, &doc.root.children)
        });
        let has_valid_heights = culling_state.as_ref().map_or(false, |s| {
            s.content_version == effective_content_version
                && s.block_heights.len() == block_count
                && (s.available_width - outer_available_width).abs() < 1.0
                && (s.font_size - self.font_size).abs() < 0.01
                && s.fold_signature == current_fold_signature
        }) || (block_structure_valid
            && culling_state
                .as_ref()
                .is_some_and(|s| (s.font_size - self.font_size).abs() < 0.01));

        // Accumulator for the updated culling state (populated inside the closure).
        let mut new_culling: Option<ViewportCullingState> = None;

        let scroll_output = scroll_area.show_viewport(ui, |ui, viewport| {
            // Tell the scroll area the total content height so the scrollbar
            // range is correct even when most blocks are culled.
            if let Some(ref cs) = culling_state {
                if has_valid_heights {
                    ui.set_min_height(cs.total_height);
                }
            }

            ui.push_id(id, |ui| {
                ui.push_id(source_epoch, |ui| {
                    ui.memory_mut(|mem| {
                        mem.data.insert_temp(session_active_clicked_key(ui), false);
                    });
                    ui.horizontal(|ui| {
                        if content_margin > 0.0 {
                            ui.add_space(content_margin);
                        }

                        let content_width = effective_content_width.unwrap_or(ui.available_width());
                        ui.vertical(|ui| {
                            ui.set_max_width(content_width);
                            ui.spacing_mut().item_spacing = Vec2::new(4.0, BLOCK_ITEM_SPACING_Y);

                            if has_valid_heights && block_count > 0 {
                                // â”€â”€ Fast path: cull off-screen blocks â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
                                let cs = culling_state.as_ref().unwrap();

                                let vis_top = (viewport.min.y - VIEWPORT_OVERSCAN_PX).max(0.0);
                                let vis_bottom = viewport.max.y + VIEWPORT_OVERSCAN_PX;

                                let first_vis = cs
                                    .block_start_y
                                    .partition_point(|&y| y <= vis_top)
                                    .saturating_sub(1);
                                let last_vis = cs
                                    .block_start_y
                                    .partition_point(|&y| y < vis_bottom)
                                    .min(block_count)
                                    .saturating_sub(1);

                                if first_vis > 0 {
                                    let pre = (cs.block_start_y[first_vis] - BLOCK_ITEM_SPACING_Y)
                                        .max(0.0);
                                    ui.allocate_space(Vec2::new(content_width, pre));
                                }

                                // Track which visible blocks got newly measured so we
                                // can refine the culling state afterwards.
                                let mut updated_heights = cs.block_heights.clone();
                                let mut updated_measured = cs.block_measured.clone();
                                let mut new_measures_this_frame: usize = 0;
                                let mut heights_dirty = false;
                                let mut line_offsets: Option<Vec<usize>> = None;
                                let rp_hash =
                                    cache::render_params_hash(content_width, self.font_size);

                                let is_dark_mode = ui.visuals().dark_mode;

                                for i in first_vis..=last_vis.min(block_count.saturating_sub(1)) {
                                    if hidden_blocks.get(i).copied().unwrap_or(false) {
                                        updated_heights[i] = 0.0;
                                        updated_measured[i] = true;
                                        continue;
                                    }
                                    let node = &doc.root.children[i];
                                    let y_before = ui.cursor().top();
                                    let block_left = ui.cursor().left();

                                    let dim_block = self.focus_mode
                                        && focus_line_prev
                                            .is_some_and(|line| line != node.start_line);
                                    if dim_block {
                                        ui.set_opacity(0.32);
                                    }
                                    render_node(
                                        ui,
                                        node,
                                        self.content,
                                        &mut edit_state,
                                        &mut rendered_session,
                                        colors,
                                        self.font_size,
                                        &self.font_family,
                                        0,
                                        self.paragraph_indent,
                                        self.header_spacing,
                                    );
                                    if dim_block {
                                        ui.set_opacity(1.0);
                                    }

                                    let y_after = ui.cursor().top();
                                    let height = (y_after - y_before).max(1.0);

                                    // Paint search highlight overlays on this block
                                    if let Some(ref highlights) = self.search_highlights {
                                        let offsets = line_offsets.get_or_insert_with(|| {
                                            line_start_byte_offsets(self.content)
                                        });
                                        let is_table = matches!(
                                            node.node_type,
                                            MarkdownNodeType::Table { .. }
                                        );
                                        paint_rendered_search_highlights(
                                            ui,
                                            highlights,
                                            self.current_search_match,
                                            self.content,
                                            offsets,
                                            node.start_line,
                                            node.end_line,
                                            y_before,
                                            y_after,
                                            block_left,
                                            block_left + content_width,
                                            is_table,
                                            is_dark_mode,
                                        );
                                    }

                                    if !updated_measured[i] {
                                        let offsets = line_offsets.get_or_insert_with(|| {
                                            line_start_byte_offsets(self.content)
                                        });
                                        let s = block_source_slice(
                                            self.content,
                                            offsets,
                                            node.start_line,
                                            node.end_line,
                                        );
                                        cache::insert_block_height(s, rp_hash, height);
                                        updated_heights[i] = height;
                                        updated_measured[i] = true;
                                        new_measures_this_frame += 1;
                                        heights_dirty = true;
                                    } else if (height - updated_heights[i]).abs() > 0.5 {
                                        updated_heights[i] = height;
                                        heights_dirty = true;
                                    }

                                    line_mappings.push(LineMapping {
                                        start_line: node.start_line,
                                        end_line: node.end_line,
                                        rendered_y: cs.block_start_y[i],
                                        rendered_height: updated_heights[i],
                                    });
                                }

                                let after_idx = last_vis + 1;
                                if after_idx < block_count {
                                    let rendered_end =
                                        cs.block_start_y[last_vis] + updated_heights[last_vis];
                                    let post =
                                        (cs.total_height - rendered_end - BLOCK_ITEM_SPACING_Y)
                                            .max(0.0);
                                    ui.allocate_space(Vec2::new(content_width, post));
                                }

                                for i in 0..first_vis {
                                    line_mappings.push(LineMapping {
                                        start_line: doc.root.children[i].start_line,
                                        end_line: doc.root.children[i].end_line,
                                        rendered_y: cs.block_start_y[i],
                                        rendered_height: updated_heights[i],
                                    });
                                }
                                for i in (last_vis + 1)..block_count {
                                    line_mappings.push(LineMapping {
                                        start_line: doc.root.children[i].start_line,
                                        end_line: doc.root.children[i].end_line,
                                        rendered_y: cs.block_start_y[i],
                                        rendered_height: updated_heights[i],
                                    });
                                }

                                // If any heights changed, rebuild start_y and total_height.
                                if new_measures_this_frame > 0 || heights_dirty {
                                    let (start_y, total_height) =
                                        accumulate_block_offsets(&updated_heights, &hidden_blocks);
                                    new_culling = Some(ViewportCullingState {
                                        content_version: effective_content_version,
                                        available_width: outer_available_width,
                                        font_size: self.font_size,
                                        block_start_y: start_y,
                                        block_heights: updated_heights,
                                        total_height,
                                        block_measured: updated_measured,
                                        block_line_ranges: block_line_ranges.clone(),
                                        fold_signature: current_fold_signature,
                                    });
                                    // Still have unmeasured blocks â€” request another frame
                                    // so the progressive pass continues.
                                    if new_culling
                                        .as_ref()
                                        .unwrap()
                                        .block_measured
                                        .iter()
                                        .any(|&m| !m)
                                    {
                                        ui.ctx().request_repaint();
                                    }
                                }
                            } else {
                                // â”€â”€ Bootstrap / lazy measurement pass â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
                                // Build a ViewportCullingState immediately using a mix
                                // of block-height cache hits, heuristic estimates, and a
                                // limited number of real renders (budget-capped).
                                let line_offsets = line_start_byte_offsets(self.content);
                                let rp_hash =
                                    cache::render_params_hash(content_width, self.font_size);

                                let mut boot_heights: Vec<f32> = Vec::with_capacity(block_count);
                                let mut boot_measured: Vec<bool> = Vec::with_capacity(block_count);

                                // Phase 1: Determine height for every block from cache
                                // or heuristic, without rendering anything. Folded
                                // blocks stay at zero height.
                                for (index, node) in doc.root.children.iter().enumerate() {
                                    if hidden_blocks.get(index).copied().unwrap_or(false) {
                                        boot_heights.push(0.0);
                                        boot_measured.push(true);
                                        continue;
                                    }
                                    let cached_h = {
                                        let s = block_source_slice(
                                            self.content,
                                            &line_offsets,
                                            node.start_line,
                                            node.end_line,
                                        );
                                        cache::get_block_height(s, rp_hash)
                                    };
                                    match cached_h {
                                        Some(h) => {
                                            boot_heights.push(h);
                                            boot_measured.push(true);
                                        }
                                        None => {
                                            let est = estimate_block_height(
                                                node.start_line,
                                                node.end_line,
                                            );
                                            boot_heights.push(est);
                                            boot_measured.push(false);
                                        }
                                    }
                                }

                                // Phase 2: Build start_y from the heights.
                                let (boot_start_y, boot_total) =
                                    accumulate_block_offsets(&boot_heights, &hidden_blocks);

                                // Set the min height so the scrollbar approximates the
                                // full document even on the very first frame.
                                ui.set_min_height(boot_total);

                                // Phase 3: Render only the viewport-visible blocks,
                                // capped by the render budget.
                                // NOTE: When block_count == 0 (empty document) the inclusive
                                // range `first_vis..=last_vis` below would otherwise iterate
                                // once and panic on `doc.root.children[0]`. See issue #127.
                                let vis_top = (viewport.min.y - VIEWPORT_OVERSCAN_PX).max(0.0);
                                let vis_bottom = viewport.max.y + VIEWPORT_OVERSCAN_PX;

                                let first_vis = boot_start_y
                                    .partition_point(|&y| y <= vis_top)
                                    .saturating_sub(1);
                                let last_vis = boot_start_y
                                    .partition_point(|&y| y < vis_bottom)
                                    .min(block_count)
                                    .saturating_sub(1);

                                if block_count > 0 && first_vis > 0 {
                                    let pre =
                                        (boot_start_y[first_vis] - BLOCK_ITEM_SPACING_Y).max(0.0);
                                    ui.allocate_space(Vec2::new(content_width, pre));
                                }

                                let mut new_measures: usize = 0;
                                let boot_is_dark = ui.visuals().dark_mode;
                                // Use a half-open range so an empty document
                                // (block_count == 0) yields an empty iterator
                                // rather than accessing children[0].
                                let render_end = (last_vis + 1).min(block_count);
                                for i in first_vis..render_end {
                                    if hidden_blocks.get(i).copied().unwrap_or(false) {
                                        line_mappings.push(LineMapping {
                                            start_line: doc.root.children[i].start_line,
                                            end_line: doc.root.children[i].end_line,
                                            rendered_y: boot_start_y[i],
                                            rendered_height: 0.0,
                                        });
                                        continue;
                                    }
                                    let node = &doc.root.children[i];
                                    let y_before = ui.cursor().top();
                                    let block_left = ui.cursor().left();

                                    let within_budget =
                                        new_measures < MAX_NEW_MEASUREMENTS_PER_FRAME;

                                    if boot_measured[i] || within_budget {
                                        let dim_block = self.focus_mode
                                            && focus_line_prev
                                                .is_some_and(|line| line != node.start_line);
                                        if dim_block {
                                            ui.set_opacity(0.32);
                                        }
                                        render_node(
                                            ui,
                                            node,
                                            self.content,
                                            &mut edit_state,
                                            &mut rendered_session,
                                            colors,
                                            self.font_size,
                                            &self.font_family,
                                            0,
                                            self.paragraph_indent,
                                            self.header_spacing,
                                        );
                                        if dim_block {
                                            ui.set_opacity(1.0);
                                        }
                                        let y_after = ui.cursor().top();
                                        let h = (y_after - y_before).max(1.0);

                                        // Paint search highlight overlays on this block
                                        if let Some(ref highlights) = self.search_highlights {
                                            let is_table = matches!(
                                                node.node_type,
                                                MarkdownNodeType::Table { .. }
                                            );
                                            paint_rendered_search_highlights(
                                                ui,
                                                highlights,
                                                self.current_search_match,
                                                self.content,
                                                &line_offsets,
                                                node.start_line,
                                                node.end_line,
                                                y_before,
                                                y_after,
                                                block_left,
                                                block_left + content_width,
                                                is_table,
                                                boot_is_dark,
                                            );
                                        }

                                        if !boot_measured[i] {
                                            new_measures += 1;
                                        }
                                        let s = block_source_slice(
                                            self.content,
                                            &line_offsets,
                                            node.start_line,
                                            node.end_line,
                                        );
                                        cache::insert_block_height(s, rp_hash, h);
                                        boot_heights[i] = h;
                                        boot_measured[i] = true;
                                    } else {
                                        ui.allocate_space(Vec2::new(
                                            content_width,
                                            boot_heights[i],
                                        ));
                                    }

                                    line_mappings.push(LineMapping {
                                        start_line: node.start_line,
                                        end_line: node.end_line,
                                        rendered_y: boot_start_y[i],
                                        rendered_height: boot_heights[i],
                                    });
                                }

                                let after_idx = last_vis + 1;
                                if after_idx < block_count {
                                    let rendered_end =
                                        boot_start_y[last_vis] + boot_heights[last_vis];
                                    let post =
                                        (boot_total - rendered_end - BLOCK_ITEM_SPACING_Y).max(0.0);
                                    ui.allocate_space(Vec2::new(content_width, post));
                                }

                                // Off-screen line mappings for scroll sync.
                                for i in 0..first_vis {
                                    line_mappings.push(LineMapping {
                                        start_line: doc.root.children[i].start_line,
                                        end_line: doc.root.children[i].end_line,
                                        rendered_y: boot_start_y[i],
                                        rendered_height: boot_heights[i],
                                    });
                                }
                                for i in (last_vis + 1)..block_count {
                                    line_mappings.push(LineMapping {
                                        start_line: doc.root.children[i].start_line,
                                        end_line: doc.root.children[i].end_line,
                                        rendered_y: boot_start_y[i],
                                        rendered_height: boot_heights[i],
                                    });
                                }

                                // Rebuild start_y in case visible-block heights changed.
                                let (final_start_y, final_total) =
                                    accumulate_block_offsets(&boot_heights, &hidden_blocks);

                                new_culling = Some(ViewportCullingState {
                                    content_version: effective_content_version,
                                    available_width: outer_available_width,
                                    font_size: self.font_size,
                                    block_start_y: final_start_y,
                                    block_heights: boot_heights,
                                    total_height: final_total,
                                    block_measured: boot_measured,
                                    block_line_ranges: block_line_ranges.clone(),
                                    fold_signature: current_fold_signature,
                                });

                                if new_culling
                                    .as_ref()
                                    .unwrap()
                                    .block_measured
                                    .iter()
                                    .any(|&m| !m)
                                {
                                    ui.ctx().request_repaint();
                                }
                            }
                        });

                        if content_margin > 0.0 {
                            ui.add_space(content_margin);
                        }
                    });

                    session_dismiss_if_clicked_outside(
                        ui,
                        &mut rendered_session,
                        self.content,
                        &mut edit_state,
                    );

                    // Publish the focused block line for next frame's focus dimming,
                    // and centre the view when typewriter mode is on.
                    let focus_line = edit_state
                        .focused_node
                        .and_then(|id| edit_state.nodes.iter().find(|n| n.id == id))
                        .map(|n| n.start_line);
                    match focus_line {
                        Some(line) => ui.memory_mut(|mem| {
                            mem.data.insert_temp(id.with(FOCUS_LINE_ID), line);
                        }),
                        None => ui.memory_mut(|mem| {
                            mem.data.remove::<usize>(id.with(FOCUS_LINE_ID));
                        }),
                    }

                    if self.typewriter_mode {
                        if let Some(line) = focus_line {
                            let typing = ui.input(|i| {
                                i.events.iter().any(|e| {
                                    matches!(
                                        e,
                                        egui::Event::Text(_)
                                            | egui::Event::Key { pressed: true, .. }
                                    )
                                })
                            });
                            if typing {
                                if let Some(mapping) = line_mappings
                                    .iter()
                                    .find(|m| line >= m.start_line && line <= m.end_line)
                                {
                                    let viewport = ui.clip_rect().height();
                                    let target = (mapping.rendered_y - viewport / 2.0).max(0.0);
                                    ui.memory_mut(|mem| {
                                        mem.data.insert_temp(id.with(TYPEWRITER_OFFSET_ID), target);
                                    });
                                }
                            }
                        }
                    }

                    ui.allocate_response(Vec2::ZERO, egui::Sense::focusable_noninteractive())
                })
                .inner
            })
            .inner
        });

        rendered_session::save_for_epoch(ui, id, source_epoch, rendered_session);

        // â”€â”€ Persist culling state â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
        if let Some(cs) = new_culling {
            if let Some(old_total) = previous_total_height {
                if (old_total - cs.total_height).abs() > 1.0 {
                    let viewport_h = scroll_output.inner_rect.height();
                    let max_old = (old_total - viewport_h).max(0.0);
                    let max_new = (cs.total_height - viewport_h).max(0.0);
                    let cur = scroll_output.state.offset.y;
                    let still_scrolling = is_active_scroll_input(ui);
                    if !still_scrolling && !within_scroll_cooldown && max_old > 1.0 && max_new > 0.0
                    {
                        let ratio = (cur / max_old).clamp(0.0, 1.0);
                        let corrected = ratio * max_new;
                        if (corrected - cur).abs() > 1.5 {
                            ui.memory_mut(|mem| {
                                mem.data.insert_temp(height_fixup_id, corrected);
                            });
                            ui.ctx().request_repaint();
                        }
                    }
                }
            }
            ui.memory_mut(|mem| {
                mem.data.insert_temp(culling_id, cs);
            });
        } else if block_structure_valid {
            if let Some(ref cs) = culling_state {
                if cs.content_version != effective_content_version {
                    let mut updated = cs.clone();
                    updated.content_version = effective_content_version;
                    ui.memory_mut(|mem| {
                        mem.data.insert_temp(culling_id, updated);
                    });
                }
            }
        }

        // Render navigation buttons overlay (top-left corner of scroll area)
        // These buttons allow quick jumping to top, middle, or bottom of the document
        let is_dark_mode = ui.visuals().dark_mode;
        let nav_action = render_nav_buttons(ui, scroll_output.inner_rect, is_dark_mode);

        // Handle navigation button actions by storing target scroll offset in memory
        // This will be applied on the next frame
        if nav_action != NavAction::None {
            let content_height = scroll_output.content_size.y;
            let viewport_height = scroll_output.inner_rect.height();

            let target_offset = match nav_action {
                NavAction::Top => 0.0,
                NavAction::Middle => {
                    // Center the middle of the document in the viewport
                    let middle = content_height / 2.0;
                    (middle - viewport_height / 2.0).max(0.0)
                }
                NavAction::Bottom => {
                    // Scroll to show the bottom of the document
                    (content_height - viewport_height).max(0.0)
                }
                NavAction::None => 0.0, // unreachable
            };

            // Store the target offset in egui memory for the next frame
            ui.memory_mut(|mem| {
                mem.data.insert_temp(nav_scroll_id, target_offset);
            });

            // Request repaint to apply the scroll on the next frame
            ui.ctx().request_repaint();
        }

        // Check if any nodes were modified and rebuild markdown if needed
        let content_changed = edit_state.any_modified();
        if content_changed {
            rebuild_markdown(self.content, &edit_state, "");
            debug!("WYSIWYG editor content changed, rebuilt markdown");
        }

        let changed = content_changed;

        // Get focused element info for formatting commands
        let focused_element = edit_state.get_focused_element(self.content);

        // Check if a wikilink was clicked this frame
        let wikilink_id = egui::Id::new("wikilink_clicked_target");
        let wikilink_clicked = ui.memory(|mem| mem.data.get_temp::<String>(wikilink_id));
        if wikilink_clicked.is_some() {
            ui.memory_mut(|mem| {
                mem.data.remove::<String>(wikilink_id);
            });
        }

        MarkdownEditorOutput {
            response: scroll_output.inner,
            changed,
            undo_recorded: rendered_commit_undo::had_commits(ui.ctx()),
            cursor_position: (0, 0), // Position tracking is simplified in WYSIWYG mode
            mode: EditorMode::Rendered,
            focused_element,
            scroll_offset: scroll_output.state.offset.y,
            content_height: scroll_output.content_size.y,
            viewport_height: scroll_output.inner_rect.height(),
            line_mappings,
            wikilink_clicked,
        }
    }
}

// NOTE: Session-backed raw-markdown TextEdit for formatted blocks (paragraphs / list items).
// Renders the multiline TextEdit bound to `session.blocks[block_ref].text`, applies any
// `PendingActivation` (focus + cursor), and handles Enter (commit + return to display),
// Escape (discard + return to display), and lost_focus (commit). Caller is responsible
// for parent layout (horizontal row, indent space).

// ─────────────────────────────────────────────────────────────────────────────
// Rendered-mode context menu / clipboard helpers
// ─────────────────────────────────────────────────────────────────────────────

thread_local! {
    /// AST for the rendered editor being shown this frame. Used by "Copy All"
    /// so the plain-text projection is only built when the menu is used.
    pub(in crate::markdown::editor) static CURRENT_RENDERED_DOC: std::cell::RefCell<Option<std::sync::Arc<MarkdownDocument>>> =
        const { std::cell::RefCell::new(None) };
}

pub(in crate::markdown::editor) fn set_current_rendered_doc(
    doc: &std::sync::Arc<MarkdownDocument>,
) {
    CURRENT_RENDERED_DOC.with(|cell| {
        *cell.borrow_mut() = Some(std::sync::Arc::clone(doc));
    });
}

pub(in crate::markdown::editor) fn with_current_rendered_doc<R>(
    f: impl FnOnce(&MarkdownDocument) -> R,
) -> Option<R> {
    CURRENT_RENDERED_DOC.with(|cell| cell.borrow().as_ref().map(|doc| f(doc)))
}

thread_local! {
    /// Rendered block currently selected by keyboard navigation.
    pub(in crate::markdown::editor) static CURRENT_BLOCK_CURSOR: std::cell::RefCell<Option<BlockRef>> =
        const { std::cell::RefCell::new(None) };
    /// Footnote label -> display number for the document rendered this frame.
    ///
    /// Numbers follow first-reference order, matching GitHub/MarkText output.
    pub(in crate::markdown::editor) static FOOTNOTE_NUMBERS: std::cell::RefCell<std::collections::HashMap<String, usize>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    /// Pending "fold all headings" request from the menu (true = fold).
    pub(in crate::markdown::editor) static FOLD_ALL_REQUEST: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    /// Active tab id for the rendered editor currently on the call stack.
    pub(in crate::markdown::editor) static CURRENT_RENDERED_TAB_ID: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(in crate::markdown::editor) struct RenderedTabScopeGuard {
    prev: usize,
}

impl RenderedTabScopeGuard {
    pub(in crate::markdown::editor) fn enter(tab_id: usize) -> Self {
        let prev = CURRENT_RENDERED_TAB_ID.with(|c| {
            let old = c.get();
            c.set(tab_id);
            old
        });
        Self { prev }
    }
}

impl Drop for RenderedTabScopeGuard {
    fn drop(&mut self) {
        CURRENT_RENDERED_TAB_ID.with(|c| c.set(self.prev));
    }
}

pub(in crate::markdown::editor) fn current_rendered_tab_id() -> usize {
    CURRENT_RENDERED_TAB_ID.with(|c| c.get())
}

/// Per-tab rendered editor runtime container stored in `egui::Memory` under
/// a single `tab_id`-keyed slot. Closing a tab drops this container in one
/// operation without touching any other tab's widget state.
#[derive(Clone, Default)]
pub struct RenderedTabRuntime {
    pub code_blocks: std::collections::HashMap<usize, CodeBlockData>,
    pub mermaid_blocks: std::collections::HashMap<usize, MermaidBlockData>,
    pub tables: std::collections::HashMap<usize, TableData>,
    pub links: std::collections::HashMap<(usize, String), RenderedLinkState>,
    pub(in crate::markdown::editor) footnote_cache:
        Option<(u64, std::collections::HashMap<String, usize>)>,
}

impl RenderedTabRuntime {
    pub(in crate::markdown::editor) fn id_for_tab(tab_id: usize) -> egui::Id {
        egui::Id::new(("mdoxide_rendered_tab_runtime", tab_id))
    }
}

/// Ask the rendered view to fold (true) or unfold (false) every heading.
pub fn request_fold_all(fold: bool) {
    FOLD_ALL_REQUEST.with(|cell| cell.set(Some(fold)));
}

/// Consume a pending fold-all request.
pub(in crate::markdown::editor) fn take_fold_all_request() -> Option<bool> {
    FOLD_ALL_REQUEST.with(|cell| cell.take())
}

// Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
// Tests
// Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

#[cfg(test)]
mod tests {
    use super::*;

    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
    // EditorMode Tests
    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

    #[test]
    fn test_editor_mode_default() {
        let mode = EditorMode::default();
        assert_eq!(mode, EditorMode::Raw);
    }

    #[test]
    fn test_editor_mode_equality() {
        assert_eq!(EditorMode::Raw, EditorMode::Raw);
        assert_eq!(EditorMode::Rendered, EditorMode::Rendered);
        assert_ne!(EditorMode::Raw, EditorMode::Rendered);
    }

    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
    // EditorColors Tests
    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

    #[test]
    fn test_dark_theme_colors() {
        let colors = EditorColors::dark();
        assert!(colors.background.r() < 50); // Dark background
        assert!(colors.text.r() > 200); // Light text
    }

    #[test]
    fn test_light_theme_colors() {
        let colors = EditorColors::light();
        assert!(colors.background.r() > 200); // Light background
        assert!(colors.text.r() < 50); // Dark text
    }

    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
    // EditState Tests
    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

    #[test]
    fn test_edit_state_new() {
        let state = EditState::new();
        assert!(state.nodes.is_empty());
        assert_eq!(state.next_id, 0);
    }

    #[test]
    fn test_edit_state_add_node() {
        let mut state = EditState::new();
        let id = state.add_node("test".to_string(), 1, 1);
        assert_eq!(id, 0);
        assert_eq!(state.nodes.len(), 1);
        assert_eq!(state.next_id, 1);
    }

    #[test]
    fn test_edit_state_get_node_mut() {
        let mut state = EditState::new();
        let id = state.add_node("test".to_string(), 1, 1);

        let node = state.get_node_mut(id);
        assert!(node.is_some());
        assert_eq!(node.unwrap().text, "test");
    }

    #[test]
    fn test_edit_state_any_modified() {
        let mut state = EditState::new();
        state.add_node("test".to_string(), 1, 1);
        assert!(!state.any_modified());

        if let Some(node) = state.get_node_mut(0) {
            node.modified = true;
        }
        assert!(state.any_modified());
    }

    #[test]
    fn test_edit_state_clear() {
        let mut state = EditState::new();
        state.add_node("test".to_string(), 1, 1);
        state.clear();

        assert!(state.nodes.is_empty());
        assert_eq!(state.next_id, 0);
    }

    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
    // TextStyle Tests (for nested emphasis support)
    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

    #[test]
    fn test_text_style_default() {
        let style = TextStyle::new();
        assert!(!style.bold);
        assert!(!style.italic);
        assert!(!style.strikethrough);
    }

    #[test]
    fn test_text_style_with_bold() {
        let style = TextStyle::new().with_bold();
        assert!(style.bold);
        assert!(!style.italic);
        assert!(!style.strikethrough);
    }

    #[test]
    fn test_text_style_with_italic() {
        let style = TextStyle::new().with_italic();
        assert!(!style.bold);
        assert!(style.italic);
        assert!(!style.strikethrough);
    }

    #[test]
    fn test_text_style_with_strikethrough() {
        let style = TextStyle::new().with_strikethrough();
        assert!(!style.bold);
        assert!(!style.italic);
        assert!(style.strikethrough);
    }

    #[test]
    fn test_text_style_bold_and_italic() {
        // Simulates ***bold and italic*** or **_text_**
        let style = TextStyle::new().with_bold().with_italic();
        assert!(style.bold);
        assert!(style.italic);
        assert!(!style.strikethrough);
    }

    #[test]
    fn test_text_style_all_combined() {
        // All three styles combined
        let style = TextStyle::new()
            .with_bold()
            .with_italic()
            .with_strikethrough();
        assert!(style.bold);
        assert!(style.italic);
        assert!(style.strikethrough);
    }

    #[test]
    fn test_text_style_chaining_order_independent() {
        // Order shouldn't matter
        let style1 = TextStyle::new().with_bold().with_italic();
        let style2 = TextStyle::new().with_italic().with_bold();

        assert_eq!(style1.bold, style2.bold);
        assert_eq!(style1.italic, style2.italic);
    }

    #[test]
    fn test_text_style_apply_no_style() {
        let style = TextStyle::new();
        let text = RichText::new("test");
        let _styled = style.apply(text, 14.0, &EditorFont::Inter);
        // Just verify it doesn't panic; visual styling tested via egui
    }

    #[test]
    fn test_text_style_apply_with_styles() {
        let style = TextStyle::new().with_bold().with_italic();
        let text = RichText::new("test");
        let _styled = style.apply(text, 14.0, &EditorFont::Inter);
        // Just verify it doesn't panic; visual styling tested via egui
    }

    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
    // Format Heading Tests
    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

    #[test]
    fn test_format_heading_h1() {
        let result = format_heading("Hello World", HeadingLevel::H1);
        assert_eq!(result, "# Hello World");
    }

    #[test]
    fn test_format_heading_h3() {
        let result = format_heading("Test", HeadingLevel::H3);
        assert_eq!(result, "### Test");
    }

    #[test]
    fn test_format_heading_trims_whitespace() {
        let result = format_heading("  Spaced  ", HeadingLevel::H2);
        assert_eq!(result, "## Spaced");
    }

    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
    // Source Update Tests
    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

    #[test]
    fn test_navigable_block_registry_order_and_kinds() {
        let doc =
            crate::markdown::parser::parse_markdown("# Title\n\nBody\n\n> Quote\n\nBody **bold**")
                .unwrap();
        let mut blocks = Vec::new();
        collect_navigable_blocks(&doc.root, false, &mut blocks);
        assert_eq!(
            blocks,
            vec![
                BlockRef::Heading {
                    line: 1,
                    structural: true
                },
                BlockRef::Paragraph { line: 3 },
                BlockRef::Paragraph { line: 5 },
                BlockRef::FormattedParagraph {
                    line: 7,
                    structural: true
                },
            ]
        );
    }

    #[test]
    fn test_next_block_index_clamps_and_starts() {
        assert_eq!(next_block_index(None, 4, true), Some(0));
        assert_eq!(next_block_index(None, 4, false), Some(3));
        assert_eq!(next_block_index(Some(0), 4, false), Some(0));
        assert_eq!(next_block_index(Some(3), 4, true), Some(3));
        assert_eq!(next_block_index(Some(1), 4, true), Some(2));
        assert_eq!(next_block_index(Some(1), 0, true), None);
    }

    #[test]
    fn test_update_source_line() {
        let mut source = "Line 1\nLine 2\nLine 3".to_string();
        update_source_line(&mut source, 2, "Modified Line 2");
        assert_eq!(source, "Line 1\nModified Line 2\nLine 3");
    }

    #[test]
    fn test_update_source_line_first() {
        let mut source = "First\nSecond".to_string();
        update_source_line(&mut source, 1, "New First");
        assert_eq!(source, "New First\nSecond");
    }

    #[test]
    fn test_update_source_range() {
        let mut source = "Line 1\nLine 2\nLine 3\nLine 4".to_string();
        update_source_range(&mut source, 2, 3, "New Content");
        assert_eq!(source, "Line 1\nNew Content\nLine 4");
    }

    #[test]
    fn test_update_source_range_preserves_blockquote_prefix() {
        let mut source = "> quoted text\n> continues\n\nAfter".to_string();
        update_source_range(&mut source, 1, 2, "new quoted\nnew continues");
        assert_eq!(source, "> new quoted\n> new continues\n\nAfter");
    }

    #[test]
    fn test_update_source_line_preserves_blockquote_prefix() {
        let mut source = "> # Heading\nBody".to_string();
        update_source_line(&mut source, 1, "# New Heading");
        assert_eq!(source, "> # New Heading\nBody");
    }

    #[test]
    fn test_extract_paragraph_content_strips_nested_list_prefix() {
        let source = "  - nested text\n    continuation";
        assert_eq!(
            extract_paragraph_content(source, 1, 2),
            "nested text\ncontinuation"
        );
    }

    #[test]
    fn test_update_source_range_preserves_nested_list_prefix() {
        let mut source = "  - nested text\n    continuation".to_string();
        update_source_range(&mut source, 1, 2, "changed\nmore");
        assert_eq!(source, "  - changed\n    more");
    }

    #[test]
    fn test_update_source_range_preserves_quote_list_prefix() {
        let mut source = "> - item text".to_string();
        update_source_range(&mut source, 1, 1, "- new text");
        assert_eq!(source, "> - new text");
    }

    #[test]
    fn test_update_source_range_preserves_nested_quote_prefix() {
        let mut source = "> > nested quote\n> > second".to_string();
        update_source_range(&mut source, 1, 2, "changed\nstill quoted");
        assert_eq!(source, "> > changed\n> > still quoted");
    }

    #[test]
    fn test_update_source_range_preserves_bullet_list() {
        let mut source = "# Header\n- Item 1\n- Item 2".to_string();
        update_source_range(&mut source, 2, 2, "Modified Item");
        assert_eq!(source, "# Header\n- Modified Item\n- Item 2");
    }

    #[test]
    fn test_update_source_range_preserves_ordered_list() {
        let mut source = "# Header\n1. First\n2. Second".to_string();
        update_source_range(&mut source, 2, 2, "Modified First");
        assert_eq!(source, "# Header\n1. Modified First\n2. Second");
    }

    #[test]
    fn test_extract_line_prefix_bullet() {
        let (prefix, content) = extract_line_prefix("- Item text");
        assert_eq!(prefix, "- ");
        assert_eq!(content, "Item text");
    }

    #[test]
    fn test_extract_line_prefix_ordered() {
        let (prefix, content) = extract_line_prefix("1. First item");
        assert_eq!(prefix, "1. ");
        assert_eq!(content, "First item");
    }

    #[test]
    fn test_extract_line_prefix_indented_bullet() {
        let (prefix, content) = extract_line_prefix("  - Nested item");
        assert_eq!(prefix, "  - ");
        assert_eq!(content, "Nested item");
    }

    #[test]
    fn test_extract_line_prefix_task_unchecked() {
        let (prefix, content) = extract_line_prefix("- [ ] Todo item");
        assert_eq!(prefix, "- [ ] ");
        assert_eq!(content, "Todo item");
    }

    #[test]
    fn test_extract_line_prefix_task_checked() {
        let (prefix, content) = extract_line_prefix("- [x] Done item");
        assert_eq!(prefix, "- [x] ");
        assert_eq!(content, "Done item");
    }

    #[test]
    fn test_extract_line_prefix_no_prefix() {
        let (prefix, content) = extract_line_prefix("Regular paragraph");
        assert_eq!(prefix, "");
        assert_eq!(content, "Regular paragraph");
    }

    #[test]
    fn test_extract_line_prefix_blockquote() {
        let (prefix, content) = extract_line_prefix("> Quoted text");
        assert_eq!(prefix, "> ");
        assert_eq!(content, "Quoted text");
    }

    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
    // Char Index Conversion Tests
    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

    #[test]
    fn test_char_index_to_line_col_empty() {
        assert_eq!(char_index_to_line_col("", 0), (0, 0));
    }

    #[test]
    fn test_char_index_to_line_col_single_line() {
        let text = "Hello";
        assert_eq!(char_index_to_line_col(text, 0), (0, 0));
        assert_eq!(char_index_to_line_col(text, 3), (0, 3));
    }

    #[test]
    fn test_char_index_to_line_col_multiline() {
        let text = "Hello\nWorld";
        assert_eq!(char_index_to_line_col(text, 0), (0, 0));
        assert_eq!(char_index_to_line_col(text, 5), (0, 5));
        assert_eq!(char_index_to_line_col(text, 6), (1, 0));
        assert_eq!(char_index_to_line_col(text, 8), (1, 2));
    }

    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
    // MarkdownEditor Builder Tests
    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

    #[test]
    fn test_markdown_editor_builder() {
        let mut content = "# Test".to_string();
        let editor = MarkdownEditor::new(&mut content)
            .mode(EditorMode::Rendered)
            .font_size(16.0)
            .word_wrap(false)
            .theme(Theme::Dark);

        assert_eq!(editor.mode, EditorMode::Rendered);
        assert_eq!(editor.font_size, 16.0);
        assert!(!editor.word_wrap);
        assert_eq!(editor.theme, Theme::Dark);
    }

    #[test]
    fn test_markdown_editor_source_epoch_default() {
        let mut content = String::new();
        let editor = MarkdownEditor::new(&mut content);
        assert_eq!(editor.source_epoch, 0);
    }

    #[test]
    fn test_markdown_editor_source_epoch_builder() {
        let mut content = String::new();
        let editor = MarkdownEditor::new(&mut content).source_epoch(7);
        assert_eq!(editor.source_epoch, 7);
    }

    #[test]
    fn test_heading_level_from_source() {
        let source = "# One\n## Two\n### Three\n";
        assert_eq!(heading_level_from_source(source, 1), HeadingLevel::H1);
        assert_eq!(heading_level_from_source(source, 2), HeadingLevel::H2);
        assert_eq!(heading_level_from_source(source, 3), HeadingLevel::H3);
    }

    #[test]
    fn test_rendered_heading_widget_id_stable_under_push_id_epoch_scope() {
        use crate::markdown::rendered_session::{rendered_editor_id, BlockRef};
        use eframe::egui;

        let ctx = egui::Context::default();
        let editor_id = rendered_editor_id(42);
        let mut captured: Vec<egui::Id> = Vec::new();

        for _content in ["# Alpha\n", "# Alpha edited\n"] {
            let _ = ctx.run_ui(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show_inside(ctx, |ui| {
                    ui.push_id(editor_id, |ui| {
                        ui.push_id(0u64, |ui| {
                            captured.push(
                                BlockRef::Heading {
                                    line: 1,
                                    structural: false,
                                }
                                .widget_id(ui),
                            );
                        });
                    });
                });
            });
        }

        assert_eq!(captured.len(), 2);
        assert_eq!(captured[0], captured[1]);
    }

    #[test]
    fn test_rendered_heading_widget_id_changes_on_epoch_bump() {
        use crate::markdown::rendered_session::{rendered_editor_id, BlockRef};
        use eframe::egui;

        let ctx = egui::Context::default();
        let editor_id = rendered_editor_id(1);
        let mut ids = Vec::new();

        for epoch in [0u64, 1u64] {
            let _ = ctx.run_ui(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show_inside(ctx, |ui| {
                    ui.push_id(editor_id, |ui| {
                        ui.push_id(epoch, |ui| {
                            ids.push(
                                BlockRef::Heading {
                                    line: 1,
                                    structural: false,
                                }
                                .widget_id(ui),
                            );
                        });
                    });
                });
            });
        }

        assert_ne!(ids[0], ids[1]);
    }

    #[test]
    fn test_markdown_editor_default_values() {
        let mut content = String::new();
        let editor = MarkdownEditor::new(&mut content);

        assert_eq!(editor.mode, EditorMode::Raw);
        assert_eq!(editor.font_size, 14.0);
        assert!(editor.word_wrap);
        assert_eq!(editor.theme, Theme::Light);
    }

    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
    // Link Update Tests
    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

    #[test]
    fn test_update_link_in_source_simple() {
        let mut source = "Check out [Example](https://example.com) for more.".to_string();
        update_link_in_source(
            &mut source,
            1,
            1,
            "Example",
            "https://example.com",
            "New Text",
            "https://new-url.com",
            "",
            false, // not an autolink
        );
        assert_eq!(
            source,
            "Check out [New Text](https://new-url.com) for more."
        );
    }

    #[test]
    fn test_update_link_in_source_text_only() {
        let mut source = "Click [here](https://example.com) now.".to_string();
        update_link_in_source(
            &mut source,
            1,
            1,
            "here",
            "https://example.com",
            "this link",
            "https://example.com",
            "",
            false,
        );
        assert_eq!(source, "Click [this link](https://example.com) now.");
    }

    #[test]
    fn test_update_link_in_source_url_only() {
        let mut source = "Visit [Google](https://google.com) today.".to_string();
        update_link_in_source(
            &mut source,
            1,
            1,
            "Google",
            "https://google.com",
            "Google",
            "https://www.google.com",
            "",
            false,
        );
        assert_eq!(source, "Visit [Google](https://www.google.com) today.");
    }

    #[test]
    fn test_update_link_in_source_multiline() {
        let mut source = "Line 1\n[Link](https://url.com)\nLine 3".to_string();
        update_link_in_source(
            &mut source,
            2,
            2,
            "Link",
            "https://url.com",
            "Updated",
            "https://new.com",
            "",
            false,
        );
        assert_eq!(source, "Line 1\n[Updated](https://new.com)\nLine 3");
    }

    #[test]
    fn test_update_link_in_source_preserves_other_lines() {
        let mut source = "# Header\n\n[Old Link](https://old.com)\n\nParagraph text.".to_string();
        update_link_in_source(
            &mut source,
            3,
            3,
            "Old Link",
            "https://old.com",
            "New Link",
            "https://new.com",
            "",
            false,
        );
        assert_eq!(
            source,
            "# Header\n\n[New Link](https://new.com)\n\nParagraph text."
        );
    }

    #[test]
    fn test_update_link_in_source_multiple_links_same_line() {
        let mut source = "See [A](https://a.com) and [B](https://b.com) here.".to_string();
        // Update only the first link
        update_link_in_source(
            &mut source,
            1,
            1,
            "A",
            "https://a.com",
            "Alpha",
            "https://alpha.com",
            "",
            false,
        );
        assert!(source.contains("[Alpha](https://alpha.com)"));
        assert!(source.contains("[B](https://b.com)")); // B unchanged
    }

    #[test]
    fn test_update_link_in_source_autolink_url_change() {
        // Autolink: bare URL in source - only URL can be edited
        // This should just replace the URL, not inject markdown syntax
        let mut source = "Check out https://example.com for more info.".to_string();
        update_link_in_source(
            &mut source,
            1,
            1,
            "https://example.com",
            "https://example.com",
            "https://new-example.com", // text is ignored for autolinks
            "https://new-example.com",
            "",
            true, // IS an autolink
        );
        // Should just replace the URL, not inject [text](url) syntax
        assert_eq!(source, "Check out https://new-example.com for more info.");
    }

    #[test]
    fn test_update_link_in_source_autolink_preserves_format() {
        // Autolink should never inject markdown syntax
        let mut source = "Visit https://old-url.com today.".to_string();
        update_link_in_source(
            &mut source,
            1,
            1,
            "https://old-url.com",
            "https://old-url.com",
            "https://new-url.com",
            "https://new-url.com",
            "",
            true,
        );
        // Just URL replaced, no markdown syntax added
        assert_eq!(source, "Visit https://new-url.com today.");
    }

    // ─── Regression: consecutive fenced code blocks (issue #129) ────────────
    //
    // Documents the parser-level invariants the rendered-view viewport culling
    // and block-height cache rely on. The actual layout bug — only the first
    // fenced block visible because the inner horizontal `ScrollArea` claimed
    // the full available height (`auto_shrink([false, false])`) — was fixed in
    // `widgets.rs` and `editor.rs` by switching the perpendicular axis to
    // `auto_shrink_y = true`. These tests guard the data the layout depends
    // on so regressions in the AST or per-block source slicing surface early.

    fn consecutive_fenced_doc() -> &'static str {
        "```text\nfirst\nline 2\n```\n\n```python\ndef hello():\n    print(\"hi\")\n```\n\n```rust\nfn main() {}\n```\n"
    }

    #[test]
    fn consecutive_fenced_blocks_parse_as_separate_ast_nodes() {
        let doc = cache::get_or_parse(consecutive_fenced_doc()).expect("markdown parses");
        let code_blocks: Vec<_> = doc
            .root
            .children
            .iter()
            .filter(|n| matches!(n.node_type, MarkdownNodeType::CodeBlock { .. }))
            .collect();
        assert_eq!(
            code_blocks.len(),
            3,
            "three consecutive fenced blocks must parse as three separate AST nodes"
        );
        for b in &code_blocks {
            assert!(
                b.end_line >= b.start_line && b.start_line > 0,
                "block must have a valid 1-indexed line range (got {}..={})",
                b.start_line,
                b.end_line
            );
        }
    }

    #[test]
    fn block_source_slice_extracts_each_consecutive_block_independently() {
        let content = consecutive_fenced_doc();
        let doc = cache::get_or_parse(content).expect("markdown parses");
        let offsets = line_start_byte_offsets(content);

        let blocks: Vec<_> = doc.root.children.iter().collect();
        assert_eq!(blocks.len(), 3);

        let s1 = block_source_slice(content, &offsets, blocks[0].start_line, blocks[0].end_line);
        let s2 = block_source_slice(content, &offsets, blocks[1].start_line, blocks[1].end_line);
        let s3 = block_source_slice(content, &offsets, blocks[2].start_line, blocks[2].end_line);

        // Each block's source must contain its own fence language and not bleed
        // into the next block's content. Distinct sources keep the per-block
        // height cache (`cache::get_block_height`) keyed independently.
        assert!(s1.contains("```text"));
        assert!(s1.contains("first"));
        assert!(!s1.contains("def hello"));

        assert!(s2.contains("```python"));
        assert!(s2.contains("def hello"));
        assert!(!s2.contains("fn main"));

        assert!(s3.contains("```rust"));
        assert!(s3.contains("fn main"));
        assert!(!s3.contains("def hello"));
    }

    #[test]
    fn estimate_block_height_is_finite_and_positive_for_each_block() {
        let doc = cache::get_or_parse(consecutive_fenced_doc()).expect("markdown parses");
        for b in &doc.root.children {
            let h = estimate_block_height(b.start_line, b.end_line);
            assert!(
                h.is_finite() && h > 0.0,
                "estimate must be finite > 0 (block {}..={} → {})",
                b.start_line,
                b.end_line,
                h
            );
            // Heuristic must scale with line count, never collapse to a single
            // line (otherwise viewport culling would think the block is too
            // small to be visible and skip rendering it).
            let lines = b.end_line.saturating_sub(b.start_line) + 1;
            assert!(
                h >= ESTIMATED_LINE_HEIGHT_PX * lines as f32,
                "estimate must reflect block line count"
            );
        }
    }

    #[test]
    fn block_height_cache_keys_distinguish_consecutive_blocks() {
        // The per-block height cache hashes the block's source slice. Two
        // consecutive but textually different code blocks must hash to
        // different keys, otherwise the cache could pollute one block's
        // measured height with another's and the culling state would place
        // them at incorrect Y positions.
        let content = consecutive_fenced_doc();
        let offsets = line_start_byte_offsets(content);
        let doc = cache::get_or_parse(content).expect("markdown parses");
        let rp = cache::render_params_hash(800.0, 14.0);

        cache::clear_block_height_cache();
        for (i, b) in doc.root.children.iter().enumerate() {
            let s = block_source_slice(content, &offsets, b.start_line, b.end_line);
            // Use distinct, recognisable heights so a key collision would be
            // visible in the assertion below.
            cache::insert_block_height(s, rp, 100.0 + i as f32);
        }
        for (i, b) in doc.root.children.iter().enumerate() {
            let s = block_source_slice(content, &offsets, b.start_line, b.end_line);
            assert_eq!(
                cache::get_block_height(s, rp),
                Some(100.0 + i as f32),
                "block {} key collided with another block's cached height",
                i
            );
        }
    }
    #[test]
    fn replace_char_range_uses_char_indices() {
        let mut text = "aé中z".to_string();
        let caret = replace_char_range(&mut text, 1, 3, "XY");
        assert_eq!(text, "aXYz");
        assert_eq!(caret, 3);
    }

    #[test]
    fn document_plain_text_joins_top_level_blocks() {
        let doc =
            crate::markdown::parser::parse_markdown("# Title\n\nBody **bold**\n").expect("parse");
        let text = document_plain_text(&doc);
        assert!(text.contains("Title"));
        assert!(text.contains("Body bold"));
        assert!(text.contains("\n\n"));
    }

    fn first_image_node(doc: &crate::markdown::parser::MarkdownDocument) -> &MarkdownNode {
        fn walk<'a>(node: &'a MarkdownNode) -> Option<&'a MarkdownNode> {
            if matches!(node.node_type, MarkdownNodeType::Image { .. }) {
                return Some(node);
            }
            node.children.iter().find_map(walk)
        }
        walk(&doc.root).expect("image node")
    }

    #[test]
    fn test_write_image_width_from_markdown_image() {
        let mut source = "![shot](pic.png)\n".to_string();
        let doc = crate::markdown::parser::parse_markdown(&source).expect("parse");
        let node = first_image_node(&doc);
        assert!(write_image_width(&mut source, node, "pic.png", "shot", 300));
        assert_eq!(
            source,
            "<img src=\"pic.png\" alt=\"shot\" width=\"300\" />\n"
        );
    }

    #[test]
    fn test_write_image_width_updates_existing_html_img() {
        let mut source = "<img src=\"pic.png\" width=\"100\" />\n".to_string();
        let doc = crate::markdown::parser::parse_markdown(&source).expect("parse");
        let node = first_image_node(&doc);
        assert!(write_image_width(&mut source, node, "pic.png", "", 420));
        assert_eq!(source, "<img src=\"pic.png\" alt=\"\" width=\"420\" />\n");
    }

    #[test]
    fn test_github_heading_slug() {
        assert_eq!(github_heading_slug("Hello, World!"), "hello-world");
        assert_eq!(github_heading_slug("Mixed_Case-2"), "mixed_case-2");
        assert_eq!(
            github_heading_slug("\u{4e2d}\u{6587} \u{6807}\u{9898}"),
            "\u{4e2d}\u{6587}-\u{6807}\u{9898}"
        );
        // Punctuation-only headings collapse to their letters/digits.
        assert_eq!(github_heading_slug("C++ & Rust"), "c--rust");
    }

    #[test]
    fn test_remove_link_markup_keeps_text() {
        let mut source = "See [docs](https://example.com) here\n".to_string();
        assert!(remove_link_markup(
            &mut source,
            1,
            1,
            "docs",
            "https://example.com",
            ""
        ));
        assert_eq!(source, "See docs here\n");
    }

    #[test]
    fn test_remove_link_markup_title_form_keeps_prefix() {
        let mut source = "- [Rust](https://rust-lang.org \"site\")\n".to_string();
        assert!(remove_link_markup(
            &mut source,
            1,
            1,
            "Rust",
            "https://rust-lang.org",
            "site"
        ));
        assert_eq!(source, "- Rust\n");
    }

    #[test]
    fn test_remove_link_markup_missing_is_noop() {
        let mut source = "nothing here\n".to_string();
        assert!(!remove_link_markup(
            &mut source,
            1,
            1,
            "docs",
            "https://example.com",
            ""
        ));
        assert_eq!(source, "nothing here\n");
    }

    #[test]
    fn test_quick_insert_query_trigger() {
        assert_eq!(quick_insert_query("/"), Some(String::new()));
        assert_eq!(quick_insert_query("/h1"), Some("h1".to_string()));
        assert_eq!(
            quick_insert_query("\u{3001}\u{8868}"),
            Some("\u{8868}".to_string())
        );
        // Trailing whitespace is ignored, inner whitespace disables the menu.
        assert_eq!(quick_insert_query("/h1 "), Some("h1".to_string()));
        assert_eq!(quick_insert_query("/ h1"), None);
        assert_eq!(quick_insert_query("text /h1"), None);
        assert_eq!(quick_insert_query(""), None);
    }

    #[test]
    fn test_emoji_query_trigger() {
        assert_eq!(emoji_query(":sm"), Some("sm".to_string()));
        assert_eq!(emoji_query(":SMILE"), Some("smile".to_string()));
        // A completed shortcode must not keep the menu open.
        assert_eq!(emoji_query(":smile:"), None);
        assert_eq!(emoji_query(": sm"), None);
        assert_eq!(emoji_query("text :sm"), None);
        assert_eq!(emoji_query(":"), None);
    }

    #[test]
    fn test_emoji_candidates_match_prefix() {
        let items = emoji_candidates("smile");
        assert!(items
            .iter()
            .any(|(label, snippet)| label.contains("smile") && snippet == ":smile: "));
    }

    #[test]
    fn test_compute_hidden_blocks_folds_section() {
        let doc =
            crate::markdown::parser::parse_markdown("# A\ntext a\n## B\ntext b\n# C\ntext c\n")
                .expect("parse");
        let folded: std::collections::HashSet<usize> = [1].into_iter().collect();
        let hidden = compute_hidden_blocks(&doc.root.children, &folded);
        assert_eq!(hidden, vec![false, true, true, true, false, false]);
    }

    #[test]
    fn test_compute_hidden_blocks_nested_folds() {
        let doc =
            crate::markdown::parser::parse_markdown("## A\ntext a\n### B\ntext b\n## C\ntext c\n")
                .expect("parse");
        let folded: std::collections::HashSet<usize> = [1, 3].into_iter().collect();
        let hidden = compute_hidden_blocks(&doc.root.children, &folded);
        // B stays hidden under A's section; C ends it.
        assert_eq!(hidden, vec![false, true, true, true, false, false]);
    }

    #[test]
    fn test_accumulate_block_offsets_skips_hidden_spacing() {
        let heights = [10.0, 20.0, 30.0];
        let hidden = [false, true, false];
        let (start, total) = accumulate_block_offsets(&heights, &hidden);
        assert_eq!(start[0], 0.0);
        // Hidden block contributes no height; the visible blocks keep one spacing.
        assert_eq!(start[2], 10.0 + BLOCK_ITEM_SPACING_Y);
        assert_eq!(total, 10.0 + BLOCK_ITEM_SPACING_Y + 30.0);
    }

    #[test]
    fn test_fold_signature_order_independent() {
        let a: std::collections::HashSet<usize> = [3, 1, 2].into_iter().collect();
        let b: std::collections::HashSet<usize> = [1, 2, 3].into_iter().collect();
        let c: std::collections::HashSet<usize> = [1, 2].into_iter().collect();
        assert_eq!(fold_signature(&a), fold_signature(&b));
        assert_ne!(fold_signature(&a), fold_signature(&c));
    }

    #[test]
    fn test_footnote_numbers_follow_first_reference_order() {
        let doc = crate::markdown::parser::parse_markdown(
            "Alpha[^b] beta[^a].\n\n[^a]: first note\n[^b]: second note\n",
        )
        .expect("parse");
        let numbers = build_footnote_numbers(&doc.root);
        assert_eq!(numbers.len(), 2);
        // `b` is referenced first, so it gets number 1.
        assert_eq!(numbers.get("b"), Some(&1));
        assert_eq!(numbers.get("a"), Some(&2));
    }

    #[test]
    fn test_footnote_numbers_ignore_definitions() {
        let doc = crate::markdown::parser::parse_markdown("Only one[^x].\n\n[^x]: note body\n")
            .expect("parse");
        let numbers = build_footnote_numbers(&doc.root);
        assert_eq!(numbers.len(), 1);
        assert_eq!(numbers.get("x"), Some(&1));
    }

    #[test]
    fn test_footnote_definition_keeps_body_children() {
        let doc =
            crate::markdown::parser::parse_markdown("Ref[^x].\n\n[^x]: note body with **bold**\n")
                .expect("parse");
        let definition = doc
            .root
            .children
            .iter()
            .find(|n| matches!(n.node_type, MarkdownNodeType::FootnoteDefinition(_)))
            .expect("footnote definition node");
        assert!(
            !definition.children.is_empty(),
            "definition body must survive AST conversion"
        );
        let body = definition
            .children
            .iter()
            .map(|c| c.text_content())
            .collect::<String>();
        assert!(body.contains("note body"));
    }

    #[test]
    fn test_update_link_in_source_with_title_cjk_and_ascii() {
        let mut source = "See [文档链接](https://old.example \"旧标题\") and [docs](https://a.test \"old title\").\n".to_string();
        update_link_in_source(
            &mut source,
            1,
            1,
            "文档链接",
            "https://old.example",
            "新文档",
            "https://new.example",
            "旧标题",
            false,
        );
        assert!(source.contains("[新文档](https://new.example \"旧标题\")"));

        update_link_in_source(
            &mut source,
            1,
            1,
            "docs",
            "https://a.test",
            "guide",
            "https://b.test",
            "old title",
            false,
        );
        assert!(source.contains("[guide](https://b.test \"old title\")"));
    }

    #[test]
    fn test_toggle_task_marker_in_line_only_changes_prefix() {
        assert_eq!(
            toggle_task_marker_in_line("- [ ] Check [ ] in body", false).as_deref(),
            Some("- [x] Check [ ] in body")
        );
        assert_eq!(
            toggle_task_marker_in_line("  * [x] Keep [x] in body", true).as_deref(),
            Some("  * [ ] Keep [x] in body")
        );
        assert_eq!(
            toggle_task_marker_in_line("1. [X] Ordered [X] item", true).as_deref(),
            Some("1. [ ] Ordered [X] item")
        );
        assert_eq!(
            toggle_task_marker_in_line("Plain text with [ ] inside", false),
            None
        );
    }

    #[test]
    fn test_image_resize_and_unlink_mark_edit_state_modified() {
        let ctx = egui::Context::default();
        let _ = rendered_commit_undo::take_pending_commits(&ctx);

        let mut source = "![alt](img.png)\n".to_string();
        let mut edit_state = EditState::new();
        let node = MarkdownNode {
            node_type: MarkdownNodeType::Image {
                url: "img.png".to_string(),
                title: String::new(),
                width: None,
            },
            start_line: 1,
            end_line: 1,
            children: Vec::new(),
        };
        assert!(commit_image_resize(
            &ctx,
            &mut source,
            &mut edit_state,
            &node,
            "img.png",
            "alt",
            320,
        ));
        assert!(source.contains("width=\"320\""));
        assert!(edit_state.any_modified());
        assert!(rendered_commit_undo::had_commits(&ctx));
        let _ = rendered_commit_undo::take_pending_commits(&ctx);

        let mut link_source = "Click [label](https://example.com \"tip\").\n".to_string();
        let mut link_edit_state = EditState::new();
        assert!(commit_unlink_markup(
            &ctx,
            &mut link_source,
            &mut link_edit_state,
            1,
            1,
            "label",
            "https://example.com",
            "tip",
        ));
        assert_eq!(link_source, "Click label.\n");
        assert!(link_edit_state.any_modified());
        assert!(rendered_commit_undo::had_commits(&ctx));
        let _ = rendered_commit_undo::take_pending_commits(&ctx);
    }

    #[test]
    fn test_cleanup_rendered_tab_isolates_other_tabs() {
        let ctx = egui::Context::default();
        ctx.memory_mut(|mem| {
            let rt1 = mem
                .data
                .get_temp_mut_or_default::<RenderedTabRuntime>(RenderedTabRuntime::id_for_tab(1));
            rt1.code_blocks
                .insert(1, CodeBlockData::new("fn a() {}", "rust"));

            let rt2 = mem
                .data
                .get_temp_mut_or_default::<RenderedTabRuntime>(RenderedTabRuntime::id_for_tab(2));
            rt2.code_blocks
                .insert(1, CodeBlockData::new("fn b() {}", "rust"));
        });

        cleanup_rendered_tab(1, &ctx);

        ctx.memory(|mem| {
            assert!(mem
                .data
                .get_temp::<RenderedTabRuntime>(RenderedTabRuntime::id_for_tab(1))
                .is_none());
            let rt2 = mem
                .data
                .get_temp::<RenderedTabRuntime>(RenderedTabRuntime::id_for_tab(2))
                .expect("tab 2 runtime must remain intact");
            assert_eq!(rt2.code_blocks.get(&1).unwrap().code, "fn b() {}");
        });
    }

    #[test]
    fn test_bounded_image_cache_evicts_over_budget() {
        let mut cache = BoundedImageCache::default();
        let half_budget = MAX_IMAGE_CACHE_BYTES / 2;
        cache.set_entry(
            PathBuf::from("a.png"),
            ImageCacheState::Failed("dummy".to_string()),
            half_budget + 1024,
        );
        cache.set_entry(
            PathBuf::from("b.png"),
            ImageCacheState::Failed("dummy".to_string()),
            half_budget + 1024,
        );
        assert!(cache.total_bytes <= MAX_IMAGE_CACHE_BYTES);
        assert!(!cache.entries.contains_key(Path::new("a.png")));
        assert!(cache.entries.contains_key(Path::new("b.png")));
    }
}
