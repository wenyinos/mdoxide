//! Rendered view rendering (Markdown editor, CSV viewer, and tree viewer).

use super::*;

impl MDOxideApp {
    pub(super) fn render_rendered_view(
        &mut self,
        ui: &mut egui::Ui,
        _ctx: &egui::Context,
        vctx: EditorViewContext,
    ) -> Option<String> {
        let EditorViewContext {
            tab_id,
            is_dark,
            zen_mode,
            font_size,
            font_family: _,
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
            is_dark,
            show_line_numbers,
            auto_close_brackets,
            tab_size,
            use_spaces_for_tab,
            linux_middle_click_paste,
            vim_mode,
            &theme_colors,
            transient_hl,
            &mermaid_diagnostics,
        );
        let mut pending_wikilink_target: Option<String> = None;
        // Check if this is a tabular file (CSV, TSV)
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
                        .show(ui)
                });

                if output.content_changed {
                    tab.record_edit_from_snapshot();
                    tab.mark_content_edited();
                }

                tab.scroll_offset = output.scroll_offset;
            }
        } else if let Some(file_type) = structured_type {
            // Structured file (JSON, YAML, TOML): use the TreeViewer
            // Note: For structured files, the outline panel shows statistics
            // rather than navigation, so scroll_to_line is not used here.
            let tree_state = self.tree_viewer_states.entry(tab_id).or_default();

            if let Some(tab) = self.state.active_tab_mut() {
                tab.prepare_undo_snapshot_hashed();

                let output = tab.edit_content_in_place(|content| {
                    TreeViewer::new(content, file_type, tree_state)
                        .font_size(font_size)
                        .show(ui)
                });

                if output.changed {
                    tab.record_external_edit_from_snapshot();
                    tab.mark_content_edited();
                    debug!("Content modified in tree viewer, recorded for undo");
                }

                // Update scroll offset for sync scrolling
                tab.scroll_offset = output.scroll_offset;
            }
        } else {
            // Markdown file: use the WYSIWYG MarkdownEditor
            // Capture settings before mutable borrow
            let max_line_width = self.state.settings.max_line_width;
            let zen_max_column_width = self.state.settings.zen_max_column_width;
            let focus_mode = self.state.settings.focus_mode;
            let typewriter_mode = self.state.settings.typewriter_mode;
            let paragraph_indent = self.state.settings.paragraph_indent;
            let header_spacing = self.state.settings.header_spacing;
            let accent_rgb = self.state.settings.accent_color;

            // Collect workspace root before mutable borrow
            let ws_root = self.state.workspace_root().cloned();
            let mut rendered_content_changed = false;
            let code_exec = CodeExecutionUi::from_settings_with_workdir(
                &self.state.settings,
                self.state.active_tab().and_then(|t| {
                    t.path
                        .as_ref()
                        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
                }),
            );
            let sync_on = self.state.settings.sync_scroll_enabled;
            if let Some(tab) = self.state.active_tab_mut() {
                tab.prepare_undo_snapshot_hashed();

                if !sync_on {
                    tab.clear_sync_pending_scroll();
                }

                // Handle scroll sync: check for pending scroll ratio or offset
                let pending_offset = if sync_on {
                    tab.pending_scroll_offset.take()
                } else {
                    tab.pending_scroll_offset = None;
                    None
                };
                let pending_ratio = if sync_on {
                    tab.pending_scroll_ratio.take()
                } else {
                    tab.pending_scroll_ratio = None;
                    None
                };

                // Build wikilink context from current file and workspace
                let wl_ctx = WikilinkContext {
                    current_dir: tab
                        .path
                        .as_ref()
                        .and_then(|p| p.parent().map(|d| d.to_path_buf())),
                    workspace_root: ws_root,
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

                let editor_output = tab.edit_content_in_place(|content| {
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
                        .scroll_to_line(scroll_to_line)
                        .pending_scroll_offset(pending_offset);
                    if let Some(ref sh) = search_highlights {
                        md_editor =
                            md_editor.search_highlights(sh.matches.clone(), sh.current_match);
                    }
                    md_editor.show(ui)
                });

                tab.apply_rendered_commit_undo_entries(
                    crate::markdown::rendered_commit_undo::take_pending_commits(ui.ctx()),
                );

                if editor_output.changed {
                    tab.mark_content_edited();
                    if !editor_output.undo_recorded {
                        tab.record_edit_from_snapshot();
                    }
                    rendered_content_changed = true;
                    debug!("Content modified in rendered editor, recorded for undo");
                }

                // Update cursor position from rendered editor
                tab.cursor_position = editor_output.cursor_position;

                // Update scroll metrics for sync scrolling
                tab.scroll_offset = editor_output.scroll_offset;
                tab.content_height = editor_output.content_height;
                tab.viewport_height = editor_output.viewport_height;

                // Store line mappings for scroll sync (source_line ΓåÆ rendered_y)
                tab.rendered_line_mappings = editor_output
                    .line_mappings
                    .iter()
                    .map(|m| (m.start_line, m.end_line, m.rendered_y))
                    .collect();

                // Handle pending scroll to line: convert to offset using FRESH line mappings
                // This provides accurate content-based sync using interpolation
                if sync_on {
                    if let Some(target_line) = tab.pending_scroll_to_line.take() {
                        if let Some(rendered_y) = Self::find_rendered_y_for_line_interpolated(
                            &tab.rendered_line_mappings,
                            target_line,
                            editor_output.content_height,
                        ) {
                            tab.pending_scroll_offset = Some(rendered_y);
                            debug!(
                                                "Converted line {} to rendered offset {:.1} (interpolated, {} mappings)",
                                                target_line,
                                                rendered_y,
                                                tab.rendered_line_mappings.len()
                                            );
                            ui.ctx().request_repaint();
                        } else {
                            debug!(
                                "No mapping for line {} ({} mappings), falling back to ratio",
                                target_line,
                                tab.rendered_line_mappings.len()
                            );
                            // Fallback: estimate based on line ratio
                            let total_lines = tab.content.lines().count().max(1);
                            let line_ratio =
                                ((target_line as f32) / (total_lines as f32)).clamp(0.0, 1.0);
                            let max_scroll = (editor_output.content_height
                                - editor_output.viewport_height)
                                .max(0.0);
                            tab.pending_scroll_offset = Some(line_ratio * max_scroll);
                            ui.ctx().request_repaint();
                        }
                    }
                } else {
                    let _ = tab.pending_scroll_to_line.take();
                }

                // Handle pending scroll ratio: convert to offset now that we have content_height
                if sync_on {
                    if let Some(ratio) = pending_ratio {
                        let max_scroll =
                            (editor_output.content_height - editor_output.viewport_height).max(0.0);
                        if max_scroll > 0.0 {
                            let target_offset = ratio * max_scroll;
                            tab.pending_scroll_offset = Some(target_offset);
                            debug!(
                                                "Converted scroll ratio {:.3} to offset {:.1} (content_height={}, viewport_height={})",
                                                ratio,
                                                target_offset,
                                                editor_output.content_height,
                                                editor_output.viewport_height
                                            );
                            // Request repaint to apply the offset on next frame
                            ui.ctx().request_repaint();
                        }
                    }
                }

                // Update selection from focused element (for rendered mode formatting)
                if let Some(focused) = editor_output.focused_element {
                    // Only update selection if there's an actual text selection within the element
                    if let Some((sel_start, sel_end)) = focused.selection {
                        if sel_start != sel_end {
                            // Actual selection within the focused element
                            let abs_start = focused.start_char + sel_start;
                            let abs_end = focused.start_char + sel_end;
                            tab.selection = Some((abs_start, abs_end));
                        } else {
                            // Just cursor, no selection
                            tab.selection = None;
                        }
                    } else {
                        // No selection info
                        tab.selection = None;
                    }
                } else {
                    // No focused element
                    tab.selection = None;
                }

                // Handle wikilink navigation
                if let Some(target) = editor_output.wikilink_clicked {
                    pending_wikilink_target = Some(target);
                }
            }

            // Recompute search matches when content changes in rendered editor
            if rendered_content_changed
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
        }
        pending_wikilink_target
    }
}
