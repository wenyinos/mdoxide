//! Markdown Widgets
//!
//! This module provides specialized widgets for markdown elements
//! (code blocks, tables, Mermaid diagrams, links, and inline layout).

// Allow dead code for WYSIWYG widgets that are designed but not yet fully integrated
#![allow(dead_code)]

mod code_block;
mod inline_parser;
mod link;
mod mermaid_block;
mod table;

#[allow(unused_imports)]
pub use code_block::{
    language_display_name, normalize_language, CodeBlockData, CodeBlockOutput, EditableCodeBlock,
    SUPPORTED_LANGUAGES,
};
pub(crate) use inline_parser::{build_inline_markdown_layout_job, map_displayed_to_raw};
#[allow(unused_imports)]
pub use inline_parser::{
    format_bold, format_inline_code, format_italic, format_strikethrough, is_bold, is_italic,
    toggle_bold, toggle_italic, unwrap_bold, unwrap_italic,
};
pub(crate) use link::set_link_base_dir;
#[allow(unused_imports)]
pub use link::{LinkData, RenderedLinkOutput, RenderedLinkState, RenderedLinkWidget};
#[allow(unused_imports)]
pub use mermaid_block::{
    detect_mermaid_diagram_type, MermaidBlock, MermaidBlockData, MermaidBlockOutput,
    MermaidDiagramType,
};
#[allow(unused_imports)]
pub use table::{
    signal_table_force_commit, EditableTable, TableCellData, TableData, TableEditState,
};

use crate::config::Theme;
use eframe::egui::{self, Color32, Ui};

// ─────────────────────────────────────────────────────────────────────────────
// Widget Output
// ─────────────────────────────────────────────────────────────────────────────

/// Output from an editable markdown widget.
#[derive(Debug, Clone)]
pub struct WidgetOutput {
    /// Whether the content was modified
    pub changed: bool,
    /// The new markdown text for this element
    pub markdown: String,
    /// Whether any cell currently has focus (for tables)
    pub has_focus: bool,
    /// For tables: which cell is currently being interacted with (focus or pending focus).
    /// Lets callers synchronize external state (e.g. [`crate::markdown::rendered_session::RenderedEditSession`])
    /// with the user's effective edit target without parsing widget internals.
    pub focused_cell: Option<(usize, usize)>,
}

impl WidgetOutput {
    /// Create an unchanged output with the given markdown.
    pub fn unchanged(markdown: String) -> Self {
        Self {
            changed: false,
            markdown,
            has_focus: false,
            focused_cell: None,
        }
    }

    /// Create a changed output with the new markdown.
    pub fn modified(markdown: String) -> Self {
        Self {
            changed: true,
            markdown,
            has_focus: false,
            focused_cell: None,
        }
    }

    /// Set the focus state.
    pub fn with_focus(mut self, has_focus: bool) -> Self {
        self.has_focus = has_focus;
        self
    }

    /// Set the focused cell coordinates (tables only).
    pub fn with_focused_cell(mut self, cell: Option<(usize, usize)>) -> Self {
        self.focused_cell = cell;
        self
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Theme-aware Colors
// ─────────────────────────────────────────────────────────────────────────────

/// Colors for markdown widgets based on theme.
#[derive(Debug, Clone)]
pub struct WidgetColors {
    pub text: Color32,
    pub heading: Color32,
    pub code_bg: Color32,
    pub list_marker: Color32,
    pub muted: Color32,
}

impl WidgetColors {
    /// Create colors for the given theme. `accent` is used for heading text in widgets.
    pub fn from_theme(theme: Theme, visuals: &egui::Visuals, accent: Color32) -> Self {
        let is_dark = match theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::DuskfoxBlurred => true,
            Theme::System => visuals.dark_mode,
        };

        if is_dark {
            Self {
                text: Color32::from_rgb(220, 220, 220),
                heading: accent,
                code_bg: Color32::from_rgb(45, 45, 45),
                list_marker: Color32::from_rgb(150, 150, 150),
                muted: Color32::from_rgb(120, 120, 120),
            }
        } else {
            Self {
                text: Color32::from_rgb(30, 30, 30),
                heading: accent,
                code_bg: Color32::from_rgb(245, 245, 245),
                list_marker: Color32::from_rgb(100, 100, 100),
                muted: Color32::from_rgb(150, 150, 150),
            }
        }
    }

    /// Resolve colors using markdown frame accent when set (see [`crate::markdown::MarkdownEditor`]).
    pub fn resolved(ui: &Ui, theme: Theme) -> Self {
        let accent = ui
            .ctx()
            .data(|d| d.get_temp::<Color32>(crate::markdown::markdown_accent_temp_id()))
            .unwrap_or_else(|| crate::theme::accent::default_accent());
        Self::from_theme(theme, ui.visuals(), accent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ─────────────────────────────────────────────────────────────────────────
    // Widget Output Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_widget_output_unchanged() {
        let output = WidgetOutput::unchanged("test".to_string());
        assert!(!output.changed);
        assert_eq!(output.markdown, "test");
    }

    #[test]
    fn test_widget_output_modified() {
        let output = WidgetOutput::modified("test".to_string());
        assert!(output.changed);
        assert_eq!(output.markdown, "test");
    }

    #[test]
    fn test_widget_output_with_focused_cell() {
        let none = WidgetOutput::unchanged(String::new());
        assert_eq!(none.focused_cell, None);

        let some = WidgetOutput::modified(String::new()).with_focused_cell(Some((2, 3)));
        assert_eq!(some.focused_cell, Some((2, 3)));
    }

    #[test]
    fn test_widget_colors_from_theme() {
        // Just verify colors are created without panic
        let dark = WidgetColors::from_theme(
            Theme::Dark,
            &egui::Visuals::dark(),
            crate::theme::accent::default_accent(),
        );
        let light = WidgetColors::from_theme(
            Theme::Light,
            &egui::Visuals::light(),
            crate::theme::accent::default_accent(),
        );

        assert!(dark.text.r() > 200); // Light text on dark
        assert!(light.text.r() < 50); // Dark text on light
    }
}
