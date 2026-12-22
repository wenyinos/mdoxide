//! Raw editor view rendering (including minimap and semantic minimap).

use super::*;

impl MDOxideApp {
    pub(super) fn render_raw_view(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        vctx: EditorViewContext,
    ) -> Option<DeferredFormatAction> {
        let EditorViewContext {
            tab_id: _,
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
        let _ = (
            &rendered_font_family,
            theme,
            &structured_type,
            &tabular_type,
        );
        let mut deferred_format_action: Option<DeferredFormatAction> = None;
        // Raw mode: use the plain EditorWidget with optional minimap
        let zen_max_column_width = self.state.settings.zen_max_column_width;
        let max_line_width = self.state.settings.max_line_width;

        // Capture scroll offset before mutable borrow for scroll detection
        let prev_scroll_offset = self
            .state
            .active_tab()
            .map(|t| t.scroll_offset)
            .unwrap_or(0.0);

        // Get folding settings (before mutable borrow)
        let folding_enabled = self.state.settings.folding_enabled;
        let show_fold_indicators = self.state.settings.folding_show_indicators && folding_enabled;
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

        // Get minimap settings (hidden in Zen Mode)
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

        // Check if file is markdown (for auto mode minimap selection)
        // Check extension directly to avoid any caching issues
        let is_markdown_file = self
            .state
            .active_tab()
            .map(|tab| {
                match &tab.path {
                    Some(path) => {
                        // Check extension directly
                        let ext_result = path
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|ext| {
                                ext.eq_ignore_ascii_case("md")
                                    || ext.eq_ignore_ascii_case("markdown")
                            })
                            .unwrap_or(false); // No extension = not markdown
                        trace!(
                            "Minimap file type check: path={:?}, ext={:?}, is_markdown={}",
                            path.file_name(),
                            path.extension(),
                            ext_result
                        );
                        ext_result
                    }
                    None => {
                        trace!("Minimap file type check: unsaved file, defaulting to markdown");
                        true // Unsaved files default to markdown
                    }
                }
            })
            .unwrap_or(true);

        // Determine whether to use semantic minimap based on mode setting
        let use_semantic_minimap = minimap_mode.use_semantic(is_markdown_file);

        // Get tab data needed for minimap before mutable borrow
        // For semantic: structure-based minimap with headings
        // For pixel: code overview minimap
        // The semantic minimap outline only depends on the
        // document revision; cache it instead of re-parsing
        // the whole file on every frame.
        if minimap_enabled && use_semantic_minimap {
            if let Some(tab) = self.state.active_tab() {
                let key = (tab.id, tab.content_version());
                let stale = self
                    .cached_minimap_outline
                    .as_ref()
                    .map(|(id, ver, _)| (*id, *ver) != key)
                    .unwrap_or(true);
                if stale {
                    let outline =
                        crate::editor::extract_outline_for_file(&tab.content, tab.path.as_deref());
                    self.cached_minimap_outline = Some((key.0, key.1, outline));
                }
            }
        }
        let semantic_outline = self
            .cached_minimap_outline
            .as_ref()
            .map(|(_, _, outline)| outline.clone())
            .unwrap_or_default();
        let semantic_minimap_data = if minimap_enabled && use_semantic_minimap {
            self.state.active_tab().map(|t| {
                let outline = semantic_outline;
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

        let pixel_minimap_data = if minimap_enabled && !use_semantic_minimap {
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

        // Get search matches for pixel minimap visualization
        let minimap_search_matches: Vec<(usize, usize)> =
            if minimap_enabled && !use_semantic_minimap {
                self.state.ui.find_state.matches.clone()
            } else {
                Vec::new()
            };
        let minimap_current_match = self.state.ui.find_state.current_match;

        // Track minimap scroll request
        let mut minimap_nav_request: Option<HeadingNavRequest> = None;
        let mut minimap_scroll_to_offset: Option<f32> = None;
        let mut ime_text_for_font_loading: Option<String> = None;

        // Clone tab path before mutable borrow for syntax highlighting
        let tab_path_for_syntax = self.state.active_tab().and_then(|t| t.path.clone());

        // Collect diagnostics for the active tab's file (cloned to avoid borrow conflict)
        let mut tab_diagnostics: Vec<crate::lsp::state::DiagnosticEntry> = tab_path_for_syntax
            .as_ref()
            .and_then(|p| self.state.diagnostics.get(p))
            .map(|d| d.to_vec())
            .unwrap_or_default();

        // Append Mermaid parse-time validation diagnostics
        // for markdown files so the raw editor shows
        // squiggles under broken ```mermaid``` blocks.
        if is_markdown_file {
            tab_diagnostics.extend(mermaid_diagnostics.iter().cloned());
        }

        // Raw mode: MDOxideEditor owns undo via EditHistory
        // — no central-panel snapshot needed.

        // Format toolbar state (markdown files only, hidden in Zen Mode)
        let show_format_toolbar = is_markdown_file && !zen_mode;
        let format_toolbar_expanded = self.state.settings.format_toolbar_visible;
        let raw_formatting_state = if show_format_toolbar {
            self.state.active_tab().map(|tab| {
                get_formatting_state_for(&tab.content, tab.cursor_position.0, tab.cursor_position.1)
            })
        } else {
            None
        };
        let mut format_bar_toggled = false;
        let mut format_bar_action: Option<RibbonAction> = None;
        let mut vim_label_for_status: Option<&'static str> = None;
        let mut content_changed_in_editor = false;
        let typewriter_mode = self.state.settings.typewriter_mode;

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

            // Calculate format toolbar height
            let format_bar_height = if show_format_toolbar {
                if format_toolbar_expanded {
                    32.0
                } else {
                    18.0
                }
            } else {
                0.0
            };

            // Calculate layout for editor and minimap
            let total_rect = ui.available_rect_before_wrap();

            // Reserve space for format toolbar at the bottom
            let content_rect = egui::Rect::from_min_max(
                total_rect.min,
                egui::pos2(total_rect.max.x, total_rect.max.y - format_bar_height),
            );
            let format_bar_rect = if show_format_toolbar {
                Some(egui::Rect::from_min_max(
                    egui::pos2(total_rect.min.x, total_rect.max.y - format_bar_height),
                    total_rect.max,
                ))
            } else {
                None
            };

            let editor_width = if minimap_enabled {
                content_rect.width() - minimap_width
            } else {
                content_rect.width()
            };

            let editor_rect = egui::Rect::from_min_size(
                content_rect.min,
                egui::vec2(editor_width, content_rect.height()),
            );
            let minimap_rect = if minimap_enabled {
                Some(egui::Rect::from_min_size(
                    egui::pos2(content_rect.min.x + editor_width, content_rect.min.y),
                    egui::vec2(minimap_width, content_rect.height()),
                ))
            } else {
                None
            };

            // Allocate the total area
            ui.allocate_rect(total_rect, egui::Sense::hover());

            // Show editor in its region
            let mut editor_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(editor_rect)
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );

            let editor_widget_id = egui::Id::new("main_editor_raw").with(tab.id);
            let mut editor = EditorWidget::new(tab)
                .font_size(font_size)
                .font_family(font_family.clone())
                .word_wrap(word_wrap)
                .show_line_numbers(show_line_numbers && !zen_mode) // Hide line numbers in Zen Mode
                .show_fold_indicators(show_fold_indicators && !zen_mode) // Hide in Zen Mode
                .theme_colors(theme_colors.clone())
                .id(editor_widget_id)
                .scroll_to_line(scroll_to_line)
                .typewriter_mode(typewriter_mode)
                .zen_mode(zen_mode, zen_max_column_width)
                .max_line_width(max_line_width) // Apply when not in Zen Mode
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
                .middle_click_paste(linux_middle_click_paste)
                .middle_click_paste(linux_middle_click_paste)
                .vim_mode(vim_mode)
                .diagnostics(tab_diagnostics.clone());

            // Add search highlights if available
            if let Some(highlights) = search_highlights.clone() {
                editor = editor.search_highlights(highlights);
            }

            let editor_output = editor.show(&mut editor_ui);

            vim_label_for_status = editor_output.vim_mode_label;

            // NOTE: Fold toggle is handled internally by MDOxideEditor and synced
            // back to Tab in widget.rs. We just need to check if a fold was toggled
            // for any post-processing (currently none needed).
            if editor_output.fold_toggle_line.is_some() {
                // Fold state already synced from MDOxideEditor to Tab in widget.rs
                log::debug!("Fold toggled at line {:?}", editor_output.fold_toggle_line);
            }

            // Handle transient highlight expiry
            if tab.has_transient_highlight() {
                // Clear on edit
                if editor_output.changed {
                    tab.on_edit_event();
                    debug!("Cleared transient highlight due to edit");
                } else if
                // Clear on scroll (after the initial programmatic scroll)
                (tab.scroll_offset - prev_scroll_offset).abs() > 1.0 {
                    tab.on_scroll_event();
                    // Note: on_scroll_event handles the guard for initial scroll
                } else if
                // Clear on any mouse click in the editor
                ui.input(|i| i.pointer.any_click()) {
                    tab.on_click_event();
                    debug!("Cleared transient highlight due to click");
                }
            }

            if editor_output.changed {
                debug!("Content modified in raw editor");
                // MDOxideEditor records its own undo ops — no
                // central-panel record_edit_from_snapshot() here.
                if folding_enabled {
                    tab.mark_folds_dirty();
                }
                content_changed_in_editor = true;
            }

            // Capture IME committed text for font loading (processed after tab borrow ends)
            if editor_output.ime_committed_text.is_some() {
                ime_text_for_font_loading = editor_output.ime_committed_text.clone();
            }

            // Handle Ctrl+Click to add cursor
            if let Some(click_pos) = editor_output.ctrl_click_pos {
                tab.add_cursor(click_pos);
                debug!(
                    "{}+Click: added cursor at position {}, now {} cursor(s)",
                    modifier_symbol(),
                    click_pos,
                    tab.cursor_count()
                );
            }

            // Show minimap if enabled
            if let Some(minimap_rect) = minimap_rect {
                let mut minimap_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(minimap_rect)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                );

                // Use semantic minimap for markdown files
                if let Some((
                    outline,
                    scroll_offset,
                    content_height,
                    line_height,
                    current_line,
                    total_lines,
                )) = semantic_minimap_data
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
                } else if
                // Use pixel minimap for non-markdown files
                let Some((
                    content,
                    scroll_offset,
                    viewport_height,
                    content_height,
                    line_height,
                )) = pixel_minimap_data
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

                    // Add search highlights to pixel minimap
                    if !minimap_search_matches.is_empty() {
                        minimap = minimap
                            .search_highlights(&minimap_search_matches)
                            .current_match(minimap_current_match);
                    }

                    let minimap_output = minimap.show(&mut minimap_ui);

                    // Handle pixel minimap navigation
                    if let Some(target_offset) = minimap_output.scroll_to_offset {
                        minimap_scroll_to_offset = Some(target_offset);
                    }
                }
            }

            // Format toolbar at bottom of raw editor
            if let Some(bar_rect) = format_bar_rect {
                let mut bar_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(bar_rect)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                );
                let toolbar_output = FormatToolbar::show(
                    &mut bar_ui,
                    format_toolbar_expanded,
                    raw_formatting_state.as_ref(),
                    true,
                    is_dark,
                );
                if toolbar_output.toggle_visibility {
                    format_bar_toggled = true;
                }
                if toolbar_output.action.is_some() {
                    format_bar_action = toolbar_output.action;
                }
            }
        }

        // Update Vim mode indicator (after tab borrow ends)
        self.state.ui.vim_mode_indicator = vim_label_for_status;

        // Recompute search matches when content changes while find panel is open.
        // Byte positions in find_state.matches become stale after buffer edits.
        if content_changed_in_editor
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

        // Handle format toolbar toggle (after mutable borrow ends)
        if format_bar_toggled {
            self.state.settings.format_toolbar_visible =
                !self.state.settings.format_toolbar_visible;
            self.state.mark_settings_dirty();
        }

        // Handle format toolbar actions
        // IMPORTANT: Use deferred format action with pre-captured selection
        // to ensure formatting is applied correctly even if button click steals focus
        if let Some(action) = format_bar_action {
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

        // Apply minimap navigation request (after mutable borrow ends)
        if let Some(nav) = minimap_nav_request {
            self.navigate_to_heading(nav);
            ui.ctx().request_repaint();
        }
        if let Some(scroll_offset) = minimap_scroll_to_offset {
            if let Some(tab) = self.state.active_tab_mut() {
                tab.pending_scroll_offset = Some(scroll_offset);
                ui.ctx().request_repaint();
            }
        }

        // Load CJK / complex script fonts if IME committed text needs them
        if let Some(ref ime_text) = ime_text_for_font_loading {
            let _ = self.load_cjk_fonts_for_content(&ctx, ime_text);
            let _ = self.load_complex_script_fonts_for_content(&ctx, ime_text);
        }
        deferred_format_action
    }
}
