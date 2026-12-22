//! Central panel rendering for the MDOxide application.
//!
//! This module renders the main editor content area including the tab bar,
//! editor widget (raw/rendered/split views), CSV viewer, tree viewer,
//! minimap, and navigation buttons.

use super::helpers::{get_formatting_state_for, modifier_symbol};
use super::types::{DeferredFormatAction, HeadingNavRequest};
use super::MDOxideApp;
use crate::config::{ShortcutCommand, ViewMode};
use crate::editor::{
    show_split_sync_footer, EditorWidget, Minimap, SearchHighlights, SemanticMinimap,
    SplitSyncFooterOutput, SPLIT_SYNC_FOOTER_HEIGHT,
};
use crate::markdown::{
    get_structured_file_type, get_tabular_file_type, rendered_editor_id, CodeExecutionUi,
    CsvViewer, EditorMode, MarkdownEditor, TreeViewer, WikilinkContext,
};
use crate::preview::{ScrollOrigin, SyncScrollState};
use crate::state::{SpecialTabKind, TabContent, TabKind};
use crate::theme::ThemeColors;
use crate::ui::phosphor_icons::{phosphor_font, X};
use crate::ui::{
    set_overlay_blocks_nav_buttons, FileOperationResult, FormatToolbar, GoToLineResult,
    RibbonAction,
};
use eframe::egui;
use log::{debug, info, trace, warn};
use rust_i18n::t;
use std::path::Path;

mod media_viewers;
mod overlays;
mod raw_view;
mod rendered_view;
mod split_view;
mod tab_bar;

pub(crate) use media_viewers::PdfTabRuntime;

/// Shared editor settings and per-frame context passed to view renderers.
pub(super) struct EditorViewContext {
    pub(super) tab_id: usize,
    pub(super) is_dark: bool,
    pub(super) zen_mode: bool,
    pub(super) font_size: f32,
    pub(super) font_family: crate::config::EditorFont,
    pub(super) rendered_font_family: crate::config::EditorFont,
    pub(super) word_wrap: bool,
    pub(super) theme: crate::config::Theme,
    pub(super) show_line_numbers: bool,
    pub(super) auto_close_brackets: bool,
    pub(super) tab_size: usize,
    pub(super) use_spaces_for_tab: bool,
    pub(super) linux_middle_click_paste: bool,
    pub(super) vim_mode: bool,
    pub(super) theme_colors: ThemeColors,
    pub(super) search_highlights: Option<SearchHighlights>,
    pub(super) scroll_to_line: Option<usize>,
    pub(super) transient_hl: Option<(usize, usize)>,
    pub(super) structured_type: Option<crate::markdown::tree_viewer::StructuredFileType>,
    pub(super) tabular_type: Option<crate::markdown::csv_viewer::TabularFileType>,
    pub(super) mermaid_diagnostics: Vec<crate::lsp::state::DiagnosticEntry>,
}

impl MDOxideApp {
    /// Render the central panel containing tabs and editor content.
    ///
    /// Returns a deferred format action if one was requested.
    pub(crate) fn render_central_panel(
        &mut self,
        ui: &mut egui::Ui,
        is_dark: bool,
    ) -> Option<DeferredFormatAction> {
        let ctx = ui.ctx().clone();
        let zen_mode = self.state.is_zen_mode();

        // Mermaid diagnostics only depend on the active document revision.
        // Compute once per revision instead of cloning + hashing the whole
        // buffer on every frame (the report's P1 per-frame scan).
        let active_is_markdown = self
            .state
            .active_tab()
            .map(|t| t.file_type() == crate::state::FileType::Markdown)
            .unwrap_or(false);
        if active_is_markdown {
            let key = self.state.active_tab().map(|t| (t.id, t.content_version()));
            if self.cached_mermaid_key != key {
                if let Some(tab) = self.state.active_tab() {
                    self.cached_mermaid_diagnostics =
                        crate::markdown::compute_mermaid_diagnostics(&tab.content);
                    self.cached_mermaid_key = key;
                }
            }
        } else {
            self.cached_mermaid_diagnostics.clear();
            self.cached_mermaid_key = None;
        }
        let mermaid_diagnostics = self.cached_mermaid_diagnostics.clone();

        let mut deferred_format_action: Option<DeferredFormatAction> = None;
        let mut pending_wikilink_target: Option<String> = None;

        let overlay_blocks_nav = self.quick_switcher.is_open()
            || self.command_palette.is_open()
            || self.search_panel.is_open();
        set_overlay_blocks_nav_buttons(&ctx, overlay_blocks_nav);

        self.render_untitled_tab_rename_dialog(&ctx);

        // Get the theme-appropriate fill color from the current visuals
        let fill_color = ctx.global_style().visuals.panel_fill;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::default()
                    .inner_margin(egui::Margin::ZERO)
                    .fill(fill_color),
            )
            .show_inside(ui, |ui| {
                self.render_tab_bar(ui, &ctx, is_dark);
                // Check if active tab is a special tab (settings, about, etc.)
                // If so, render the special tab content instead of the editor
                let active_tab_kind = self
                    .state
                    .active_tab()
                    .map(|t| t.kind.clone())
                    .unwrap_or(TabKind::Document);

                // Check if the active tab is loading or has a load error
                let active_tab_content = self.state.active_tab().map(|t| t.tab_content.clone());

                if let TabKind::Special(special_kind) = active_tab_kind {
                    self.render_special_tab_content(ui, special_kind);
                } else if matches!(active_tab_kind, TabKind::ImageViewer(_)) {
                    self.render_image_viewer_tab(ui, &ctx);
                } else if matches!(active_tab_kind, TabKind::PdfViewer(_)) {
                    self.render_pdf_viewer_tab(ui, &ctx);
                } else if let Some(crate::state::TabContent::Loading(ref progress)) =
                    active_tab_content
                {
                    self.render_loading_tab(ui, progress);
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                } else if let Some(crate::state::TabContent::Error(ref error)) = active_tab_content
                {
                    Self::render_load_error_tab(ui, error);
                } else {
                    // Recovery-vs-disk conflict banner (task 106.5).
                    // Rendered above the editor so the user can decide between
                    // `Keep Recovered` and `Reload from Disk` without it blocking
                    // input — they can keep typing while the banner is visible.
                    self.render_recovery_conflict_banner(ui);

                    // Editor widget - extract settings values to avoid borrow conflicts
                    let font_size = self.state.settings.font_size;
                    let font_family = self.state.settings.font_family.clone();
                    let rendered_font_family = self
                        .state
                        .settings
                        .rendered_font_family
                        .clone()
                        .unwrap_or_else(|| font_family.clone());
                    let word_wrap = self.state.settings.word_wrap;
                    let theme = self.state.settings.theme;
                    let show_line_numbers = self.state.settings.show_line_numbers;
                    let auto_close_brackets = self.state.settings.auto_close_brackets;
                    let tab_size = self.state.settings.tab_size as usize;
                    let use_spaces_for_tab = self.state.settings.use_spaces;
                    let linux_middle_click_paste = self.state.settings.linux_middle_click_paste;
                    let vim_mode = self.state.settings.vim_mode;

                    // Get theme colors for line number styling
                    let theme_colors = ThemeColors::from_theme(
                        theme,
                        ui.visuals(),
                        self.state.settings.mdoxide_accent_rgb(),
                    );

                    // Recompute search matches if their bound tab/revision no longer
                    // matches the active document.
                    if self.state.ui.show_find_replace
                        && !self.state.ui.find_state.matches.is_empty()
                    {
                        let stale = self.state.active_tab().and_then(|tab| {
                            if !self
                                .state
                                .ui
                                .find_state
                                .matches_bound_to(tab.id, tab.content_version())
                            {
                                Some((tab.id, tab.content_version(), tab.content.clone()))
                            } else {
                                None
                            }
                        });
                        if let Some((tab_id, version, content)) = stale {
                            self.state
                                .ui
                                .find_state
                                .find_matches_for(tab_id, version, &content);
                        }
                    }

                    // Prepare search highlights if find panel is open
                    let mut find_scroll_line: Option<usize> = None;
                    let search_highlights = if self.state.ui.show_find_replace
                        && !self.state.ui.find_state.matches.is_empty()
                    {
                        let highlights = SearchHighlights {
                            matches: self.state.ui.find_state.matches.clone(),
                            current_match: self.state.ui.find_state.current_match,
                            scroll_to_match: self.state.ui.scroll_to_match,
                        };
                        if self.state.ui.scroll_to_match {
                            if let Some(tab) = self.state.active_tab() {
                                if let Some((start, _)) = self
                                    .state
                                    .ui
                                    .find_state
                                    .matches
                                    .get(self.state.ui.find_state.current_match)
                                {
                                    // Clamp and back up to a UTF-8 boundary before slicing.
                                    let start = crate::string_utils::floor_char_boundary(
                                        &tab.content,
                                        (*start).min(tab.content.len()),
                                    );
                                    find_scroll_line =
                                        Some(tab.content[..start].matches('\n').count() + 1);
                                }
                            }
                            // Clear scroll flag after using it
                            self.state.ui.scroll_to_match = false;
                        }
                        Some(highlights)
                    } else {
                        None
                    };

                    // Extract pending scroll request before mutable borrow
                    let scroll_to_line = self.pending_scroll_to_line.take().or(find_scroll_line);

                    // Get tab metadata before mutable borrow
                    let tab_info = self.state.active_tab().map(|t| {
                        (
                            t.id,
                            t.view_mode,
                            t.path.as_ref().and_then(|p| get_structured_file_type(p)),
                            t.path.as_ref().and_then(|p| get_tabular_file_type(p)),
                            t.transient_highlight_range(),
                        )
                    });

                    if let Some((tab_id, view_mode, structured_type, tabular_type, transient_hl)) =
                        tab_info
                    {
                        let vctx = EditorViewContext {
                            tab_id,
                            is_dark,
                            zen_mode,
                            font_size,
                            font_family,
                            rendered_font_family,
                            word_wrap,
                            theme,
                            show_line_numbers,
                            auto_close_brackets,
                            tab_size,
                            use_spaces_for_tab,
                            linux_middle_click_paste,
                            vim_mode,
                            theme_colors,
                            search_highlights,
                            scroll_to_line,
                            transient_hl,
                            structured_type,
                            tabular_type,
                            mermaid_diagnostics,
                        };
                        match view_mode {
                            ViewMode::Raw => {
                                deferred_format_action = self.render_raw_view(ui, &ctx, vctx);
                            }
                            ViewMode::Split => {
                                let (df, wl) = self.render_split_view(ui, &ctx, vctx);
                                deferred_format_action = df;
                                pending_wikilink_target = wl;
                            }
                            ViewMode::Rendered => {
                                pending_wikilink_target = self.render_rendered_view(ui, &ctx, vctx);
                            }
                        }
                    }
                } // End of else block (document tab rendering)
            });

        self.render_central_overlays(&ctx, is_dark);
        // Handle wikilink navigation (deferred until after UI rendering completes)
        if let Some(target) = pending_wikilink_target {
            self.navigate_wikilink(&target);
        }

        // Return deferred format action to be handled after editor has captured selection
        deferred_format_action
    }
}
