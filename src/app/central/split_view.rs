//! Split view rendering (raw editor + live rendered preview).

use super::*;

impl MDOxideApp {
    pub(super) fn render_split_view(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        vctx: EditorViewContext,
    ) -> (Option<DeferredFormatAction>, Option<String>) {
        let EditorViewContext {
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
        } = vctx;
        let _ = linux_middle_click_paste;
        let mut deferred_format_action: Option<DeferredFormatAction> = None;
        let mut pending_wikilink_target: Option<String> = None;
        // Split view: raw editor on left, rendered preview on right
        // Not available for structured files

        if structured_type.is_some() {
            // Structured (JSON/YAML/TOML) files don't support split view,
            // switch to Raw mode. CSV/TSV files DO support split view.
            if let Some(tab) = self.state.active_tab_mut() {
                tab.view_mode = ViewMode::Raw;
            }
        } else {
            // Get split ratio before mutable borrow
            let split_ratio = self
                .state
                .active_tab()
                .map(|t| t.split_ratio)
                .unwrap_or(0.5);
            let available_width = ui.available_width();
            let _available_height = ui.available_height(); // For reference (using rect-based layout)
            let splitter_width = 8.0; // Width of the draggable splitter area

            // Get Zen Mode settings
            let zen_max_column_width = self.state.settings.zen_max_column_width;
            let focus_mode = self.state.settings.focus_mode;
            let typewriter_mode = self.state.settings.typewriter_mode;

            // Get minimap settings (hidden in Zen Mode for distraction-free editing)
            // Disable minimap for large files to avoid per-frame content iteration
            let is_tab_large_file = self
                .state
                .active_tab()
                .map(|t| t.is_large_file())
                .unwrap_or(false);
            let minimap_enabled =
                self.state.settings.minimap_enabled && !zen_mode && !is_tab_large_file;
            let minimap_width = self.state.settings.minimap_width;
            let minimap_mode = self.state.settings.minimap_mode;
            let effective_minimap_width = if minimap_enabled { minimap_width } else { 0.0 };

            // Calculate widths: left pane gets split_ratio of (total - splitter - minimap)
            let content_width = available_width - splitter_width - effective_minimap_width;
            let left_width = content_width * split_ratio;
            let right_width = content_width * (1.0 - split_ratio);

            // Get folding settings (fold indicators hidden in Zen Mode)
            let folding_enabled = self.state.settings.folding_enabled;
            let show_fold_indicators =
                self.state.settings.folding_show_indicators && folding_enabled && !zen_mode;
            let fold_headings = self.state.settings.fold_headings;
            let fold_code_blocks = self.state.settings.fold_code_blocks;
            let fold_lists = self.state.settings.fold_lists;
            let fold_indentation = self.state.settings.fold_indentation;

            // Get bracket matching setting
            let highlight_matching_pairs = self.state.settings.highlight_matching_pairs;

            // Get syntax highlighting settings
            let syntax_highlighting_enabled = self.state.settings.syntax_highlighting_enabled;
            let syntax_theme = if self.state.settings.syntax_theme.is_empty() {
                None
            } else {
                Some(self.state.settings.syntax_theme.clone())
            };
            let default_syntax_language = self.state.settings.default_syntax_language.clone();

            // Get line width setting
            let max_line_width = self.state.settings.max_line_width;

            // Get paragraph indent setting (CJK typography)
            let paragraph_indent = self.state.settings.paragraph_indent;

            // Get header spacing setting (Markdown rendering)
            let header_spacing = self.state.settings.header_spacing;

            // Get path for syntax highlighting
            let tab_path_for_syntax = self.state.active_tab().and_then(|t| t.path.clone());

            // Collect diagnostics for the active tab's file
            let mut tab_diagnostics: Vec<crate::lsp::state::DiagnosticEntry> = tab_path_for_syntax
                .as_ref()
                .and_then(|p| self.state.diagnostics.get(p))
                .map(|d| d.to_vec())
                .unwrap_or_default();

            // Append Mermaid parse-time validation diagnostics
            // for markdown files so the raw editor shows
            // squiggles under broken ```mermaid``` blocks.
            {
                let is_md = self
                    .state
                    .active_tab()
                    .map(|tab| match &tab.path {
                        Some(path) => path
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|ext| {
                                ext.eq_ignore_ascii_case("md")
                                    || ext.eq_ignore_ascii_case("markdown")
                            })
                            .unwrap_or(false),
                        None => true,
                    })
                    .unwrap_or(true);
                if is_md {
                    tab_diagnostics.extend(mermaid_diagnostics.iter().cloned());
                }
            }

            // Check if file is markdown (for auto mode minimap selection)
            let is_markdown_file_split = self
                .state
                .active_tab()
                .map(|tab| {
                    match &tab.path {
                        Some(path) => path
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|ext| {
                                ext.eq_ignore_ascii_case("md")
                                    || ext.eq_ignore_ascii_case("markdown")
                            })
                            .unwrap_or(false),
                        None => true, // Unsaved files default to markdown
                    }
                })
                .unwrap_or(true);

            // Determine whether to use semantic minimap based on mode setting
            let use_semantic_minimap_split = minimap_mode.use_semantic(is_markdown_file_split);

            // Get tab data for semantic minimap (when using semantic mode)
            let semantic_minimap_data_split = if minimap_enabled && use_semantic_minimap_split {
                self.state.active_tab().map(|t| {
                    let outline =
                        crate::editor::extract_outline_for_file(&t.content, t.path.as_deref());
                    let total_lines = t.content.lines().count();
                    (
                        outline,
                        t.scroll_offset,
                        t.content_height,
                        t.raw_line_height,
                        t.cursor_position.0 + 1, // Convert 0-indexed to 1-indexed line
                        total_lines,
                    )
                })
            } else {
                None
            };

            // Get tab data for pixel minimap (when using pixel mode)
            let pixel_minimap_data_split = if minimap_enabled && !use_semantic_minimap_split {
                self.state.active_tab().map(|t| {
                    (
                        t.content.clone(),
                        t.scroll_offset,
                        t.viewport_height,
                        t.content_height,
                        t.raw_line_height,
                    )
                })
            } else {
                None
            };

            // Track minimap navigation request
            let mut minimap_nav_request: Option<HeadingNavRequest> = None;
            let mut ime_text_for_font_loading_split: Option<String> = None;

            // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
            // Sync Scroll Setup (DISABLED - deferred to v0.3.0)
            // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
            let sync_scroll_enabled =
                self.state.settings.sync_scroll_enabled && is_markdown_file_split;

            if !sync_scroll_enabled {
                if let Some(tab) = self.state.active_tab_mut() {
                    tab.clear_sync_pending_scroll();
                }
            }

            let sync_state = self
                .sync_scroll_states
                .entry(tab_id)
                .or_insert_with(SyncScrollState::for_split_view);
            sync_state.set_enabled(sync_scroll_enabled);

            // Get pending scroll offsets for each pane (from previous frame's sync)
            let pending_editor_scroll = if sync_scroll_enabled {
                sync_state.get_animated_raw_offset()
            } else {
                None
            };
            // For preview, read and clear tab.pending_scroll_offset (set by sync code)
            let pending_preview_scroll = if sync_scroll_enabled {
                self.state
                    .active_tab_mut()
                    .and_then(|t| t.pending_scroll_offset.take())
            } else {
                None
            };

            let mut split_vim_label: Option<&'static str> = None;
            let mut split_content_changed = false;

            // Track scroll outputs from both panes
            let mut editor_scroll_offset: Option<f32> = None;
            let mut editor_content_height: Option<f32> = None;
            let mut editor_viewport_height: Option<f32> = None;
            let mut preview_scroll_offset: Option<f32> = None;
            let mut preview_content_height: Option<f32> = None;
            let mut preview_viewport_height: Option<f32> = None;
            let mut preview_line_mappings: Vec<crate::markdown::LineMapping> = Vec::new();
            let mut editor_scroll_anchor_line: usize = 1;
            let mut editor_scroll_anchor_fraction: f32 = 0.0;
            let mut split_sync_footer = SplitSyncFooterOutput::default();

            // Split left pane is Raw (MDOxideEditor) — no
            // central-panel undo snapshot needed for it.

            // Format toolbar state for split view (markdown only)
            let show_format_toolbar_split = is_markdown_file_split && !zen_mode;
            let format_toolbar_expanded_split = self.state.settings.format_toolbar_visible;
            let split_formatting_state = if show_format_toolbar_split {
                self.state.active_tab().map(|tab| {
                    get_formatting_state_for(
                        &tab.content,
                        tab.cursor_position.0,
                        tab.cursor_position.1,
                    )
                })
            } else {
                None
            };
            let mut format_bar_toggled_split = false;
            let mut format_bar_action_split: Option<RibbonAction> = None;

            // Calculate format toolbar height for split view
            let format_bar_height_split = if show_format_toolbar_split {
                if format_toolbar_expanded_split {
                    32.0
                } else {
                    18.0
                }
            } else {
                0.0
            };

            // Calculate explicit rectangles for split view layout
            // Layout: [Editor] [Minimap] [Splitter] [Preview]
            //         [Format Toolbar (bottom of left pane)]
            let total_rect = ui.available_rect_before_wrap();
            let left_editor_height = total_rect.height() - format_bar_height_split;
            let left_rect = egui::Rect::from_min_size(
                total_rect.min,
                egui::vec2(left_width, left_editor_height),
            );
            let split_format_bar_rect = if show_format_toolbar_split {
                Some(egui::Rect::from_min_size(
                    egui::pos2(total_rect.min.x, total_rect.min.y + left_editor_height),
                    egui::vec2(left_width, format_bar_height_split),
                ))
            } else {
                None
            };
            let minimap_rect = if minimap_enabled {
                Some(egui::Rect::from_min_size(
                    egui::pos2(total_rect.min.x + left_width, total_rect.min.y),
                    egui::vec2(minimap_width, total_rect.height()),
                ))
            } else {
                None
            };
            let splitter_rect = egui::Rect::from_min_size(
                egui::pos2(
                    total_rect.min.x + left_width + effective_minimap_width,
                    total_rect.min.y,
                ),
                egui::vec2(splitter_width, total_rect.height()),
            );
            let right_rect = egui::Rect::from_min_size(
                egui::pos2(
                    total_rect.min.x + left_width + effective_minimap_width + splitter_width,
                    total_rect.min.y,
                ),
                egui::vec2(right_width, total_rect.height()),
            );

            // Allocate the entire area so egui knows we're using it
            ui.allocate_rect(total_rect, egui::Sense::hover());

            // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
            // Left pane: Raw editor
            // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
            let mut left_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(left_rect)
                    .layout(egui::Layout::top_down(egui::Align::LEFT))
                    .id_salt("split_left_pane"),
            );
            if let Some(tab) = self.state.active_tab_mut() {
                // Update folds if dirty
                if folding_enabled && tab.folds_dirty() {
                    tab.update_folds(
                        fold_headings,
                        fold_code_blocks,
                        fold_lists,
                        fold_indentation,
                    );
                }

                let editor_widget_id = egui::Id::new("split_editor_raw").with(tab.id);
                let mut editor = EditorWidget::new(tab)
                    .font_size(font_size)
                    .font_family(font_family.clone())
                    .word_wrap(word_wrap)
                    .show_line_numbers(show_line_numbers && !zen_mode) // Hide in Zen Mode
                    .show_fold_indicators(show_fold_indicators)
                    .theme_colors(theme_colors.clone())
                    .id(editor_widget_id)
                    .scroll_to_line(scroll_to_line)
                    .max_line_width(max_line_width)
                    .zen_mode(zen_mode, zen_max_column_width)
                    .typewriter_mode(typewriter_mode) // Apply Zen Mode centering
                    .transient_highlight(transient_hl)
                    .highlight_matching_pairs(highlight_matching_pairs)
                    .syntax_highlighting(
                        syntax_highlighting_enabled,
                        tab_path_for_syntax.clone(),
                        is_dark,
                    )
                    .default_syntax_language(default_syntax_language.clone())
                    .syntax_theme(syntax_theme.clone())
                    .auto_close_brackets(auto_close_brackets)
                    .indent_options(tab_size, use_spaces_for_tab)
                    .vim_mode(vim_mode)
                    .diagnostics(tab_diagnostics.clone())
                    .pending_sync_scroll_offset(pending_editor_scroll);

                // Add search highlights if available
                if let Some(highlights) = search_highlights.clone() {
                    editor = editor.search_highlights(highlights);
                }

                let editor_output = editor.show(&mut left_ui);

                split_vim_label = editor_output.vim_mode_label;

                // Capture scroll metrics for sync scrolling
                editor_scroll_offset = Some(editor_output.scroll_offset);
                editor_content_height = Some(editor_output.content_height);
                editor_viewport_height = Some(editor_output.viewport_height);
                editor_scroll_anchor_line = editor_output.scroll_anchor_line;
                editor_scroll_anchor_fraction = editor_output.scroll_anchor_fraction;

                // NOTE: Fold toggle is handled internally by MDOxideEditor and synced
                // back to Tab in widget.rs. We just need to check if a fold was toggled
                // for any post-processing (currently none needed).
                if editor_output.fold_toggle_line.is_some() {
                    // Fold state already synced from MDOxideEditor to Tab in widget.rs
                    log::debug!("Fold toggled at line {:?}", editor_output.fold_toggle_line);
                }

                // Handle transient highlight expiry
                if tab.has_transient_highlight() {
                    if editor_output.changed {
                        tab.on_edit_event();
                    } else if left_ui.input(|i| i.pointer.any_click()) {
                        tab.on_click_event();
                    }
                }

                if editor_output.changed {
                    // MDOxideEditor records its own undo ops.
                    if folding_enabled {
                        tab.mark_folds_dirty();
                    }
                    split_content_changed = true;
                }

                // Capture IME committed text for font loading (processed after tab borrow ends)
                ime_text_for_font_loading_split = editor_output.ime_committed_text.clone();
            }

            // Update Vim mode indicator (after tab borrow ends)
            self.state.ui.vim_mode_indicator = split_vim_label;

            // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
            // Minimap (between editor and splitter)
            // Uses semantic minimap for markdown, pixel minimap for others
            // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
            if let Some(mm_rect) = minimap_rect {
                let sync_footer_h = if is_markdown_file_split {
                    SPLIT_SYNC_FOOTER_HEIGHT
                } else {
                    0.0
                };
                let map_h = (mm_rect.height() - sync_footer_h).max(0.0);
                let map_rect =
                    egui::Rect::from_min_size(mm_rect.min, egui::vec2(mm_rect.width(), map_h));

                let mut minimap_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(map_rect)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                );

                // Semantic minimap for markdown files
                if let Some((
                    outline,
                    scroll_offset,
                    content_height,
                    line_height,
                    current_line,
                    total_lines,
                )) = semantic_minimap_data_split
                {
                    let semantic_minimap = SemanticMinimap::new(&outline.items)
                        .width(minimap_width)
                        .scroll_offset(scroll_offset)
                        .content_height(content_height)
                        .line_height(line_height)
                        .current_line(Some(current_line))
                        .total_lines(total_lines)
                        .theme_colors(theme_colors.clone());

                    let minimap_output = semantic_minimap.show(&mut minimap_ui);

                    // Handle semantic minimap navigation with text matching
                    if let Some(target_line) = minimap_output.scroll_to_line {
                        minimap_nav_request = Some(HeadingNavRequest {
                            line: target_line,
                            title: minimap_output.scroll_to_title,
                        });
                    }

                    if sync_footer_h > 0.0 {
                        let footer_rect = egui::Rect::from_min_size(
                            egui::pos2(mm_rect.min.x, mm_rect.min.y + map_h),
                            egui::vec2(mm_rect.width(), sync_footer_h),
                        );
                        let mut footer_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(footer_rect)
                                .layout(egui::Layout::top_down(egui::Align::LEFT)),
                        );
                        split_sync_footer = show_split_sync_footer(
                            &mut footer_ui,
                            sync_scroll_enabled,
                            self.state.settings.sync_scroll_bidirectional,
                            &t!("settings.preview.split_sync_scroll"),
                            &t!("settings.preview.split_sync_scroll_tooltip"),
                            &t!("settings.preview.split_sync_bidirectional"),
                            &t!("settings.preview.split_sync_bidirectional_tooltip"),
                        );
                    }
                } else if
                // Pixel minimap for non-markdown files
                let Some((
                    content,
                    scroll_offset,
                    viewport_height,
                    content_height,
                    line_height,
                )) = pixel_minimap_data_split
                {
                    let mut minimap = Minimap::new(&content)
                        .width(minimap_width)
                        .scroll_offset(scroll_offset)
                        .viewport_height(viewport_height)
                        .content_height(content_height)
                        .line_height(line_height)
                        .theme_colors(theme_colors.clone());
                    if let Some(cv) = self.state.active_tab().map(|t| t.content_version()) {
                        minimap = minimap.content_version(cv);
                    }

                    let minimap_output = minimap.show(&mut minimap_ui);

                    // Handle pixel minimap scroll
                    if let Some(offset) = minimap_output.scroll_to_offset {
                        if let Some(tab) = self.state.active_tab_mut() {
                            tab.pending_scroll_offset = Some(offset);
                        }
                        ui.ctx().request_repaint();
                    }
                }
            }

            // Apply minimap navigation request
            if let Some(nav) = minimap_nav_request {
                self.navigate_to_heading(nav);
                ui.ctx().request_repaint();
            }

            // Format toolbar at bottom of left (raw) pane in split view
            if let Some(bar_rect) = split_format_bar_rect {
                let mut bar_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(bar_rect)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                );
                let toolbar_output = FormatToolbar::show(
                    &mut bar_ui,
                    format_toolbar_expanded_split,
                    split_formatting_state.as_ref(),
                    true,
                    is_dark,
                );
                if toolbar_output.toggle_visibility {
                    format_bar_toggled_split = true;
                }
                if toolbar_output.action.is_some() {
                    format_bar_action_split = toolbar_output.action;
                }
            }

            // Handle format toolbar toggle/actions (split view)
            // IMPORTANT: Use deferred format action with pre-captured selection
            // to ensure formatting is applied correctly even if button click steals focus
            if format_bar_toggled_split {
                self.state.settings.format_toolbar_visible =
                    !self.state.settings.format_toolbar_visible;
                self.state.mark_settings_dirty();
            }
            if let Some(action) = format_bar_action_split {
                match action {
                    RibbonAction::Format(cmd) => {
                        // Capture selection now before any focus changes
                        use crate::editor::get_mdoxide_editor_mut;
                        let tab_id = self.state.active_tab().map(|t| t.id);
                        let selection = tab_id.and_then(|id| {
                            get_mdoxide_editor_mut(&ctx, id, |editor| {
                                let sel = editor.selection();
                                let (start, end) = sel.ordered();
                                let line_count = editor.buffer().line_count();
                                let start_line = start.line.min(line_count.saturating_sub(1));
                                let end_line = end.line.min(line_count.saturating_sub(1));
                                let start_line_char =
                                    editor.buffer().try_line_to_char(start_line).unwrap_or(0);
                                let end_line_char =
                                    editor.buffer().try_line_to_char(end_line).unwrap_or(0);
                                let start_char = start_line_char + start.column;
                                let end_char = end_line_char + end.column;
                                (start_char, end_char)
                            })
                        });
                        deferred_format_action = Some(DeferredFormatAction { cmd, selection });
                    }
                    RibbonAction::InsertToc => {
                        self.handle_insert_toc();
                    }
                    _ => {}
                }
            }

            // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
            // Splitter (draggable)
            // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
            let splitter_response = ui.interact(
                splitter_rect,
                egui::Id::new("split_splitter"),
                egui::Sense::click_and_drag(),
            );

            // Draw splitter visual
            let is_dark = ui.visuals().dark_mode;
            let splitter_color = if splitter_response.hovered() || splitter_response.dragged() {
                if is_dark {
                    egui::Color32::from_rgb(100, 100, 120)
                } else {
                    egui::Color32::from_rgb(140, 140, 160)
                }
            } else if is_dark {
                egui::Color32::from_rgb(60, 60, 70)
            } else {
                egui::Color32::from_rgb(180, 180, 190)
            };

            ui.painter().rect_filled(splitter_rect, 0.0, splitter_color);

            // Draw grip lines in the center
            let grip_color = if is_dark {
                egui::Color32::from_rgb(120, 120, 140)
            } else {
                egui::Color32::from_rgb(100, 100, 120)
            };
            let center_x = splitter_rect.center().x;
            let center_y = splitter_rect.center().y;
            for i in -2..=2 {
                let y = center_y + (i as f32) * 6.0;
                ui.painter().line_segment(
                    [egui::pos2(center_x - 2.0, y), egui::pos2(center_x + 2.0, y)],
                    egui::Stroke::new(1.0, grip_color),
                );
            }

            // Handle drag to resize
            // Calculate ratio based on content_width (excluding minimap and splitter)
            if splitter_response.dragged() {
                if let Some(pointer_pos) = ui.ctx().pointer_interact_pos() {
                    // The draggable area is content_width, and minimap is between editor and splitter
                    // So we need to calculate ratio of (pointer - left - minimap) / content_width
                    let drag_pos = pointer_pos.x - total_rect.left();
                    // If minimap is enabled, the left pane ends at the minimap
                    // The ratio should be based on how much of content_width is on the left
                    let new_ratio = (drag_pos
                        / (content_width + effective_minimap_width + splitter_width))
                        .clamp(0.15, 0.85);
                    if let Some(tab) = self.state.active_tab_mut() {
                        tab.set_split_ratio(new_ratio);
                    }
                }
            }
            if splitter_response.drag_stopped() {
                self.state.mark_settings_dirty();
            }

            // Set resize cursor
            if splitter_response.hovered() || splitter_response.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }

            // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
            // Right pane: Rendered preview (fully editable)
            // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
            let mut right_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(right_rect)
                    .layout(egui::Layout::top_down(egui::Align::LEFT))
                    .id_salt("split_right_pane"),
            );

            // Check if this is a CSV/TSV file for the right pane
            if let Some(file_type) = tabular_type {
                // Tabular file: use the CsvViewer (read-only table view)
                let csv_state = self.csv_viewer_states.entry(tab_id).or_default();
                let rainbow_columns = self.state.settings.csv_rainbow_columns;

                if let Some(tab) = self.state.active_tab_mut() {
                    tab.prepare_undo_snapshot_hashed();
                    let output = tab.edit_content_in_place(|content| {
                        CsvViewer::new(content, file_type, csv_state)
                            .font_size(font_size)
                            .rainbow_columns(rainbow_columns)
                            .show(&mut right_ui)
                    });
                    if output.content_changed {
                        tab.record_edit_from_snapshot();
                        tab.mark_content_edited();
                    }
                }
            } else {
                // Rendered pane - fully editable like the main Rendered mode
                // Edits here modify tab.content directly, with proper undo/redo support
                // Collect workspace root before mutable borrow
                let ws_root = self.state.workspace_root().cloned();
                let accent_rgb = self.state.settings.accent_color;
                let code_exec = CodeExecutionUi::from_settings_with_workdir(
                    &self.state.settings,
                    self.state.active_tab().and_then(|t| {
                        t.path
                            .as_ref()
                            .and_then(|p| p.parent().map(|p| p.to_path_buf()))
                    }),
                );

                if let Some(tab) = self.state.active_tab_mut() {
                    tab.prepare_undo_snapshot_hashed();

                    // Build wikilink context from current file and workspace
                    let wl_ctx = WikilinkContext {
                        current_dir: tab
                            .path
                            .as_ref()
                            .and_then(|p| p.parent().map(|d| d.to_path_buf())),
                        workspace_root: ws_root.clone(),
                    };
                    let source_epoch = tab.source_epoch();
                    let tab_id = tab.id;
                    let content_version = tab.content_version();
                    let preview_locked = tab.preview_locked;
                    let document_dir = tab
                        .path
                        .as_ref()
                        .and_then(|path| path.parent())
                        .map(|path| path.to_path_buf());

                    let md_editor_output = tab.edit_content_in_place(|content| {
                        let mut md_editor = MarkdownEditor::new(content)
                            .mode(EditorMode::Rendered)
                            .preview_locked(preview_locked)
                            .document_dir(document_dir)
                            .document_id(tab_id)
                            .content_version(content_version)
                            .font_size(font_size)
                            .font_family(rendered_font_family.clone())
                            .word_wrap(word_wrap)
                            .theme(theme)
                            .accent_rgb(accent_rgb)
                            .max_line_width(max_line_width)
                            .zen_mode(zen_mode, zen_max_column_width)
                            .focus_mode(focus_mode)
                            .typewriter_mode(typewriter_mode)
                            .paragraph_indent(paragraph_indent)
                            .header_spacing(header_spacing)
                            .wikilink_context(wl_ctx)
                            .code_execution(code_exec)
                            .source_epoch(source_epoch)
                            .id(rendered_editor_id(tab_id))
                            .pending_scroll_offset(pending_preview_scroll);
                        if let Some(ref sh) = search_highlights {
                            md_editor =
                                md_editor.search_highlights(sh.matches.clone(), sh.current_match);
                        }
                        md_editor.show(&mut right_ui)
                    });

                    tab.apply_rendered_commit_undo_entries(
                        crate::markdown::rendered_commit_undo::take_pending_commits(right_ui.ctx()),
                    );

                    // Capture scroll metrics for sync scrolling
                    preview_scroll_offset = Some(md_editor_output.scroll_offset);
                    preview_content_height = Some(md_editor_output.content_height);
                    preview_viewport_height = Some(md_editor_output.viewport_height);
                    preview_line_mappings = md_editor_output.line_mappings.clone();

                    if md_editor_output.changed {
                        tab.mark_content_edited();
                        if !md_editor_output.undo_recorded {
                            tab.record_edit_from_snapshot();
                        }
                        split_content_changed = true;
                        debug!("Content modified in split rendered pane, recorded for undo");
                    }

                    // Don't update cursor_position in Split mode - the raw editor (left pane)
                    // already maintains it via sync_cursor_from_primary(). Overwriting it here
                    // would break line operations (delete line, move line) when editing the raw pane.
                    // cursor_position is only needed for Rendered-only mode.

                    // Update selection from focused element (for formatting toolbar)
                    if let Some(focused) = md_editor_output.focused_element {
                        if let Some((sel_start, sel_end)) = focused.selection {
                            if sel_start != sel_end {
                                let abs_start = focused.start_char + sel_start;
                                let abs_end = focused.start_char + sel_end;
                                tab.selection = Some((abs_start, abs_end));
                            } else {
                                tab.selection = None;
                            }
                        } else {
                            tab.selection = None;
                        }
                    }

                    // Handle wikilink navigation
                    if let Some(target) = md_editor_output.wikilink_clicked {
                        pending_wikilink_target = Some(target);
                    }
                }
            }

            // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
            // Bidirectional Scroll Sync (after both panes render)
            // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
            // DEBOUNCED sync: Only sync AFTER scrolling stops to avoid
            // fighting egui's scroll physics. Track scroll state and sync
            // once when user stops scrolling.
            //
            // Strategy:
            // 1. While scrolling: track which pane is being scrolled
            // 2. After scroll stops (~100ms): do a single sync jump
            // ΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇ
            // Viewport-Based Scroll Sync (Task 36)
            // Uses binary search + interpolation for smooth, accurate sync
            // ΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇ
            if split_sync_footer.sync_toggled {
                self.state.settings.sync_scroll_enabled = !self.state.settings.sync_scroll_enabled;
                self.state.mark_settings_dirty();
                if !self.state.settings.sync_scroll_enabled {
                    if let Some(tab) = self.state.active_tab_mut() {
                        tab.clear_sync_pending_scroll();
                    }
                    if let Some(state) = self.sync_scroll_states.get_mut(&tab_id) {
                        state.reset_on_disable();
                    }
                }
            }
            if split_sync_footer.bidirectional_toggled {
                self.state.settings.sync_scroll_bidirectional =
                    !self.state.settings.sync_scroll_bidirectional;
                self.state.mark_settings_dirty();
            }

            if sync_scroll_enabled && !preview_line_mappings.is_empty() {
                let sync_bidirectional = self.state.settings.sync_scroll_bidirectional;
                let wheel_delta_y = ui.input(|i| i.smooth_scroll_delta.y);
                let mouse_pos = ui.input(|i| i.pointer.hover_pos());
                let editor_area = egui::Rect::from_min_max(
                    left_rect.min,
                    egui::pos2(splitter_rect.min.x, left_rect.max.y),
                );
                let mouse_over_editor = mouse_pos.map(|p| editor_area.contains(p)).unwrap_or(false);
                let mouse_over_preview = mouse_pos.map(|p| right_rect.contains(p)).unwrap_or(false);

                let raw_off = editor_scroll_offset.unwrap_or(0.0);
                let pv_off = preview_scroll_offset.unwrap_or(0.0);
                let ed_ch = editor_content_height.unwrap_or(0.0);
                let ed_vh = editor_viewport_height.unwrap_or(0.0);
                let pv_ch = preview_content_height.unwrap_or(0.0);
                let pv_vh = preview_viewport_height.unwrap_or(0.0);

                let sync_state = self
                    .sync_scroll_states
                    .entry(tab_id)
                    .or_insert_with(SyncScrollState::for_split_view);

                if let Some(origin) = sync_state.note_scroll_activity(
                    raw_off,
                    pv_off,
                    wheel_delta_y,
                    mouse_over_editor,
                    mouse_over_preview,
                    sync_bidirectional,
                ) {
                    match origin {
                        ScrollOrigin::Raw => {
                            sync_state.store_raw_anchor(
                                editor_scroll_anchor_line,
                                editor_scroll_anchor_fraction,
                            );
                        }
                        ScrollOrigin::Rendered => {
                            sync_state.store_preview_y(pv_off);
                        }
                        _ => {}
                    }
                }

                sync_state.track_pane_offsets(raw_off, pv_off);

                if !sync_state.is_programmatic() && sync_state.is_scroll_idle() {
                    let mut applied = false;
                    match sync_state.scroll_origin() {
                        ScrollOrigin::Raw => {
                            let target_y = if SyncScrollState::is_at_top(raw_off) {
                                Some(0.0)
                            } else if SyncScrollState::is_at_bottom(raw_off, ed_ch, ed_vh) {
                                Some((pv_ch - pv_vh).max(0.0))
                            } else if let Some((line, frac)) = sync_state.stored_raw_anchor() {
                                Some(SyncScrollState::source_anchor_to_preview_y(
                                    line,
                                    frac,
                                    &preview_line_mappings,
                                ))
                            } else {
                                None
                            };
                            if let Some(y) = target_y {
                                if let Some(tab) = self.state.active_tab_mut() {
                                    tab.pending_scroll_offset = Some(y);
                                }
                                applied = true;
                            }
                        }
                        ScrollOrigin::Rendered if sync_bidirectional => {
                            // Top/bottom must target the raw editor via
                            // `set_raw_target` — `tab.pending_scroll_offset`
                            // is consumed by the preview pane next frame.
                            if SyncScrollState::is_at_top(pv_off) {
                                sync_state.set_raw_target(0.0);
                                applied = true;
                            } else if SyncScrollState::is_at_bottom(pv_off, pv_ch, pv_vh) {
                                sync_state.set_raw_target((ed_ch - ed_vh).max(0.0));
                                applied = true;
                            } else if let Some(pv_y) = sync_state.stored_preview_y() {
                                let (line, frac) = SyncScrollState::preview_y_to_source_anchor(
                                    pv_y,
                                    &preview_line_mappings,
                                );
                                if let Some(tab) = self.state.active_tab_mut() {
                                    tab.pending_scroll_anchor = Some((line, frac));
                                }
                                applied = true;
                            }
                        }
                        _ => {}
                    }
                    if applied {
                        sync_state.mark_programmatic();
                        sync_state.clear_stored_anchors();
                        ui.ctx().request_repaint();
                    }
                }
            }

            // Recompute search matches when content changes in either split pane
            if split_content_changed
                && self.state.ui.show_find_replace
                && !self.state.ui.find_state.search_term.is_empty()
            {
                let active = self
                    .state
                    .active_tab()
                    .map(|t| (t.id, t.content_version(), t.content.clone()));
                if let Some((tab_id, version, content)) = active {
                    self.state
                        .ui
                        .find_state
                        .find_matches_for(tab_id, version, &content);
                }
            }

            // Load CJK / complex script fonts if IME committed text needs them
            if let Some(ref ime_text) = ime_text_for_font_loading_split {
                let _ = self.load_cjk_fonts_for_content(&ctx, ime_text);
                let _ = self.load_complex_script_fonts_for_content(&ctx, ime_text);
            }
        }
        (deferred_format_action, pending_wikilink_target)
    }
}
