//! Markdown parsing, rendering, and WYSIWYG editing module
//!
//! This module provides markdown parsing, HTML rendering, and WYSIWYG editing
//! functionality using the comrak library, a CommonMark + GFM compatible parser.
//!
//! # Features
//! - Parse markdown text to AST (Abstract Syntax Tree)
//! - Render markdown to HTML
//! - GitHub Flavored Markdown (GFM) support
//! - Configurable parsing options
//! - WYSIWYG editor widget for egui
//! - Syntax highlighting for code blocks using syntect
//!
//! # Example
//! ```ignore
//! use crate::markdown::{parse_markdown, render_to_html, MarkdownDocument};
//! use crate::markdown::{MarkdownEditor, EditorMode};
//! use crate::markdown::{highlight_code, SyntaxHighlighter};
//!
//! // Parsing
//! let markdown = "# Hello\n\nThis is **bold** text.";
//! let doc = parse_markdown(markdown)?;
//! let html = render_to_html(markdown)?;
//!
//! // WYSIWYG Editing
//! let output = MarkdownEditor::new(&mut content)
//!     .mode(EditorMode::Rendered)
//!     .show(ui);
//!
//! // Syntax Highlighting
//! let highlighted = highlight_code("fn main() {}", "rust", true);
//! ```

#[inline]
pub(crate) fn markdown_accent_temp_id() -> eframe::egui::Id {
    // Fixed id: MarkdownEditor stamps accent here each frame for widget fallbacks.
    eframe::egui::Id::new("__mdoxide_markdown_accent__")
}

/// Line-height multiplier for the raw markdown editor.
///
/// egui's font-derived line height is roughly 1.2×, which reads as cramped for
/// CJK prose; 1.6× matches MarkText's editor line height.
pub(crate) const RAW_LINE_HEIGHT_FACTOR: f32 = 1.6;

/// Line-height multiplier for rendered (V) mode text.
///
/// The rendered view uses a slightly looser rhythm than the raw editor so
/// paragraphs, lists, tables and inline formulas stay readable.
pub(crate) const RENDERED_LINE_HEIGHT_FACTOR: f32 = 1.8;

mod ansi_render;
pub mod cache;
mod code_execution;
pub mod csv_viewer;
mod editor;
pub mod emoji;
pub mod formatting;
pub mod math_render;
pub mod math_widget;
pub mod mermaid;
mod parser;
pub mod rendered_commit_undo;
pub mod rendered_session;
pub mod syntax;
pub mod toc;
pub mod tree_viewer;
mod widgets;

// Only export what's actually used by the app
pub use code_execution::{
    cancel_all, cancel_for_tab, drain_code_execution_toasts, spawn_run,
    take_pending_code_execution_consent, CodeExecutionUi,
};
pub use csv_viewer::{delimiter_display_name, get_tabular_file_type, CsvViewer, CsvViewerState};
#[allow(unused_imports)]
pub use editor::{
    cleanup_rendered_editor_memory, cleanup_rendered_tab, request_fold_all, EditorMode,
    LineMapping, MarkdownEditor, RenderedTabRuntime, WikilinkContext,
};
pub use formatting::{
    apply_raw_format, detect_raw_formatting_state, FormattingState, MarkdownFormatCommand,
};
pub use mermaid::compute_mermaid_diagnostics;
pub use rendered_session::rendered_editor_id;
pub use toc::{insert_or_update_toc, TocOptions};
pub use tree_viewer::{get_structured_file_type, TreeViewer, TreeViewerState};
pub use widgets::{detect_mermaid_diagram_type, MermaidDiagramType};
