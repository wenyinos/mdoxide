//! Central panel overlays, special tabs, banners, dialogs, and command palette dispatch.

use super::*;

impl MDOxideApp {
    pub(super) fn render_untitled_tab_rename_dialog(&mut self, ctx: &egui::Context) {
        let Some((tab_idx, mut buffer)) = self.state.ui.rename_untitled_tab.take() else {
            return;
        };
        let mut open = true;
        let mut apply_clicked = false;
        let mut cancel_clicked = false;
        egui::Window::new(t!("dialog.rename_untitled_tab.title"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(360.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancel_clicked = true;
                    ui.ctx().input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
                    });
                }

                ui.label(t!("dialog.rename_untitled_tab.hint"));
                ui.add_space(6.0);

                let text_response =
                    ui.add(egui::TextEdit::singleline(&mut buffer).desired_width(f32::INFINITY));
                text_response.request_focus();

                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    apply_clicked = true;
                    ui.ctx().input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
                    });
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(t!("dialog.rename_untitled_tab.apply")).clicked() {
                        apply_clicked = true;
                    }
                    if ui.button(t!("dialog.confirm.cancel")).clicked() {
                        cancel_clicked = true;
                    }
                });
            });
        if apply_clicked {
            self.state.apply_untitled_tab_rename(tab_idx, buffer);
        } else if open && !cancel_clicked {
            self.state.ui.rename_untitled_tab = Some((tab_idx, buffer));
        }
    }

    pub(super) fn render_central_overlays(&mut self, ctx: &egui::Context, is_dark: bool) {
        // Render dialogs
        self.render_dialogs(&ctx);

        // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
        // Quick File Switcher Overlay (Ctrl+P)
        // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
        if self.quick_switcher.is_open() {
            let workspace = self.state.workspace.clone();
            if let Some(workspace) = workspace {
                let files = self.workspace_files_for_search(&workspace);
                let recent_files = workspace.recent_files;
                let root_path = workspace.root_path;
                let index_progress = self.workspace_file_index.progress();

                let output = self.quick_switcher.show(
                    &ctx,
                    &files,
                    &recent_files,
                    &root_path,
                    is_dark,
                    index_progress,
                );

                // Handle file selection
                if let Some(file_path) = output.selected_file {
                    let time = self.get_app_time();
                    match self.open_file_smart(file_path.clone(), true, Some(time)) {
                        Ok(_) => {
                            self.pending_cjk_check = true;
                            debug!("Opened file from quick switcher: {}", file_path.display());
                            if let Some(workspace) = self.state.workspace_mut() {
                                workspace.add_recent_file(file_path);
                            }
                        }
                        Err(e) => {
                            warn!("Failed to open file: {}", e);
                            self.state.show_error(
                                t!("error.open_file_failed", error = e.to_string()).to_string(),
                            );
                        }
                    }
                }
            }
        }

        // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
        // Command Palette Overlay (Alt+Space)
        // Commands are NOT dispatched here during render — they are stored in
        // `pending_palette_command` and executed after render in update().
        if self.command_palette.is_open() {
            let shortcuts = self.state.settings.keyboard_shortcuts.clone();
            let palette_output = self.command_palette.show(&ctx, &shortcuts, is_dark);

            if let Some(cmd) = palette_output.selected_command {
                self.command_palette.record_recent(cmd);
                self.state.settings.command_palette_recent = self
                    .command_palette
                    .recent_commands()
                    .iter()
                    .copied()
                    .collect();
                self.state.mark_settings_dirty();
                self.pending_palette_command = Some(cmd);
            }
        }

        // File Operation Dialog (New File, Rename, Delete, etc.)
        if let Some(mut dialog) = self.file_operation_dialog.take() {
            let result = dialog.show(&ctx, is_dark);

            match result {
                FileOperationResult::None => {
                    // Dialog still open, put it back
                    self.file_operation_dialog = Some(dialog);
                }
                FileOperationResult::Cancelled => {
                    // Dialog was cancelled, do nothing
                    debug!("File operation dialog cancelled");
                }
                FileOperationResult::CreateFile(path) => {
                    self.handle_create_file(path);
                }
                FileOperationResult::CreateFolder(path) => {
                    self.handle_create_folder(path);
                }
                FileOperationResult::Rename { old, new } => {
                    self.handle_rename_file(old, new);
                }
                FileOperationResult::Delete(path) => {
                    self.handle_delete_file(path, Some(&ctx));
                }
            }
        }

        // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
        // Go to Line Dialog (Ctrl+G)
        // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
        if let Some(mut dialog) = self.state.ui.go_to_line_dialog.take() {
            let result = dialog.show(&ctx, is_dark);

            match result {
                GoToLineResult::None => {
                    // Dialog still open, put it back
                    self.state.ui.go_to_line_dialog = Some(dialog);
                }
                GoToLineResult::Cancelled => {
                    // Dialog was cancelled, do nothing
                    debug!("Go to Line dialog cancelled");
                }
                GoToLineResult::GoToLine(target_line) => {
                    // Navigate to the specified line
                    self.handle_go_to_line(target_line);
                }
            }
        }

        // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
        // Search in Files Panel (Ctrl+Shift+F)
        // ΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉΓòÉ
        if self.search_panel.is_open() {
            let workspace = self.state.workspace.clone();
            if let Some(workspace) = workspace {
                let files = self.workspace_files_for_search(&workspace);
                let workspace_root = workspace.root_path;
                let hidden_patterns = workspace.hidden_patterns;
                let index_progress = self.workspace_file_index.progress();

                let output = self
                    .search_panel
                    .show(&ctx, &workspace_root, is_dark, index_progress);

                // Trigger search when requested
                if output.should_search {
                    self.search_panel.search(&files, &hidden_patterns);
                }

                // Handle navigation to file
                if let Some(target) = output.navigate_to {
                    self.handle_search_navigation(target);
                }
            }
        }
    }

    /// Render the content for a special (non-editable) tab.
    ///
    /// This renders settings, about/help, or other special panel content
    /// directly in the central editor area instead of the document editor.
    pub(super) fn render_special_tab_content(&mut self, ui: &mut egui::Ui, kind: SpecialTabKind) {
        match kind {
            SpecialTabKind::Settings => {
                let is_dark = ui.visuals().dark_mode;
                let prev_font_family = self.state.settings.font_family.clone();
                let prev_rendered_font_family = self.state.settings.rendered_font_family.clone();
                let prev_terminal_font_family = self.state.settings.terminal_font_family.clone();
                let prev_cjk_preference = self.state.settings.cjk_font_preference;
                let prev_language = self.state.settings.language;

                let workspace_for_settings = self.state.workspace_root().map(|p| p.to_path_buf());
                let output = self.settings_panel.show_inline(
                    ui,
                    &mut self.state.settings,
                    is_dark,
                    workspace_for_settings.as_deref(),
                );

                if output.changed {
                    self.theme_manager.set_theme(self.state.settings.theme);
                    self.theme_manager
                        .sync_accent_rgb(self.state.settings.accent_color);
                    self.theme_manager.apply(ui.ctx());
                    self.state.mark_settings_dirty();

                    let font_changed = prev_font_family != self.state.settings.font_family
                        || prev_rendered_font_family != self.state.settings.rendered_font_family
                        || prev_terminal_font_family != self.state.settings.terminal_font_family
                        || prev_cjk_preference != self.state.settings.cjk_font_preference;

                    if font_changed {
                        crate::fonts::set_terminal_font_name(
                            self.state.settings.terminal_font_family.as_deref(),
                        );
                        let custom_font = self
                            .state
                            .settings
                            .font_family
                            .custom_name()
                            .map(|s| s.to_string());
                        let rendered_custom_font = self
                            .state
                            .settings
                            .rendered_font_family
                            .as_ref()
                            .and_then(|font| font.custom_name())
                            .map(str::to_string);
                        let load_err = crate::fonts::reload_fonts(
                            ui.ctx(),
                            custom_font.as_deref(),
                            rendered_custom_font.as_deref(),
                            self.state.settings.cjk_font_preference,
                            Some(&self.state.settings.complex_script_font_preferences),
                        );
                        if let Some(reason) = load_err {
                            self.state.settings.font_family = crate::config::EditorFont::default();
                            self.state.mark_settings_dirty();
                            let time = self.get_app_time();
                            self.state.show_toast(
                                t!("error.font_load_reverted", reason = reason).to_string(),
                                time,
                                5.0,
                            );
                            warn!("Custom font reverted to Inter: {}", reason);
                        } else {
                            info!("Font settings changed, reloaded fonts");
                        }
                    }

                    if prev_language != self.state.settings.language {
                        if let Some(cjk_pref) = self.state.settings.language.required_cjk_font() {
                            let custom_font = self
                                .state
                                .settings
                                .font_family
                                .custom_name()
                                .map(|s| s.to_string());
                            let rendered_custom_font = self
                                .state
                                .settings
                                .rendered_font_family
                                .as_ref()
                                .and_then(|font| font.custom_name())
                                .map(str::to_string);
                            crate::fonts::preload_explicit_cjk_font_with_custom(
                                ui.ctx(),
                                cjk_pref,
                                custom_font.as_deref(),
                                rendered_custom_font.as_deref(),
                            );
                            info!(
                                "Loaded CJK fonts for language: {:?}",
                                self.state.settings.language
                            );
                        }
                    }
                }

                if output.reset_requested {
                    let default_settings = crate::config::Settings::default();
                    self.state.settings = default_settings;
                    crate::fonts::set_terminal_font_name(None);
                    self.theme_manager.set_theme(self.state.settings.theme);
                    self.theme_manager
                        .sync_accent_rgb(self.state.settings.accent_color);
                    self.theme_manager.apply(ui.ctx());
                    self.state.mark_settings_dirty();

                    let _ = crate::fonts::reload_fonts(
                        ui.ctx(),
                        None,
                        None,
                        crate::config::CjkFontPreference::Auto,
                        None,
                    );

                    let time = self.get_app_time();
                    self.state
                        .show_toast(t!("notification.settings_reset").to_string(), time, 2.0);
                }
            }
            SpecialTabKind::About => {
                let is_dark = ui.visuals().dark_mode;
                self.about_panel.show_inline(ui, is_dark);
            }
            SpecialTabKind::Welcome => {
                let prev_language = self.state.settings.language;

                let changed = {
                    let settings = &mut self.state.settings;
                    self.welcome_panel.show_inline(ui, settings)
                };

                if changed {
                    self.theme_manager.set_theme(self.state.settings.theme);
                    self.theme_manager
                        .sync_accent_rgb(self.state.settings.accent_color);
                    self.theme_manager.apply(ui.ctx());
                    self.state.mark_settings_dirty(); // so it persists

                    // Load CJK fonts when switching to a CJK language so UI
                    // labels rendered via i18n don't show as squares.
                    if prev_language != self.state.settings.language {
                        if let Some(cjk_pref) = self.state.settings.language.required_cjk_font() {
                            let custom_font = self
                                .state
                                .settings
                                .font_family
                                .custom_name()
                                .map(|s| s.to_string());
                            let rendered_custom_font = self
                                .state
                                .settings
                                .rendered_font_family
                                .as_ref()
                                .and_then(|font| font.custom_name())
                                .map(str::to_string);
                            crate::fonts::preload_explicit_cjk_font_with_custom(
                                ui.ctx(),
                                cjk_pref,
                                custom_font.as_deref(),
                                rendered_custom_font.as_deref(),
                            );
                            info!(
                                "Loaded CJK fonts for language: {:?}",
                                self.state.settings.language
                            );
                        }
                    }

                    ui.ctx().request_repaint();
                }
            }
        }
    }

    // ─────────────────────────────────────────────────────────────────────
    // Loading / Error Tab Rendering
    // ─────────────────────────────────────────────────────────────────────

    /// Render a progress indicator for a tab whose file is still loading.
    pub(super) fn render_loading_tab(
        &self,
        ui: &mut egui::Ui,
        progress: &crate::state::LoadingProgress,
    ) {
        let avail = ui.available_size();

        ui.scope_builder(
            egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                ui.min_rect().min + egui::vec2(0.0, avail.y * 0.35),
                egui::vec2(avail.x, avail.y * 0.3),
            )),
            |ui| {
                ui.vertical_centered(|ui| {
                    let file_name = progress
                        .path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("file");

                    ui.add_space(8.0);
                    ui.spinner();
                    ui.add_space(12.0);

                    ui.label(
                        egui::RichText::new(t!("viewer.loading", name = file_name).to_string())
                            .size(18.0)
                            .strong(),
                    );
                    ui.add_space(8.0);

                    let fraction = progress.fraction();
                    let bar = egui::ProgressBar::new(fraction)
                        .text(format!(
                            "{:.1} / {:.1} MB  ({:.0}%)",
                            progress.mb_loaded(),
                            progress.mb_total(),
                            fraction * 100.0
                        ))
                        .desired_width(avail.x.min(400.0));
                    ui.add(bar);
                });
            },
        );
    }

    /// Render an error message for a tab whose file failed to load.
    pub(super) fn render_load_error_tab(ui: &mut egui::Ui, error: &str) {
        let avail = ui.available_size();

        ui.scope_builder(
            egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                ui.min_rect().min + egui::vec2(0.0, avail.y * 0.35),
                egui::vec2(avail.x, avail.y * 0.3),
            )),
            |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("\u{26A0}")
                            .size(32.0)
                            .color(egui::Color32::from_rgb(220, 80, 60)),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(t!("editor.file_load_failed"))
                            .size(18.0)
                            .strong(),
                    );
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(error).color(ui.visuals().warn_fg_color));
                });
            },
        );
    }

    /// Render the non-blocking recovery-vs-disk conflict banner above the
    /// active tab's editor when [`AppState::recovery_conflicts`] has an
    /// entry for it (task 106.5).
    ///
    /// The banner exposes two actions:
    /// * **Keep Recovered** clears the conflict; the buffer stays modified.
    /// * **Reload from Disk** replaces the buffer with the on-disk content
    ///   captured at restore time and marks the tab saved.
    ///
    /// Editing is allowed while the banner is visible — clicking outside the
    /// banner does not dismiss it; only the two action buttons do.

    pub(super) fn render_recovery_conflict_banner(&mut self, ui: &mut egui::Ui) {
        let Some(tab_id) = self.state.active_tab().map(|t| t.id) else {
            return;
        };
        if !self.state.has_recovery_conflict(tab_id) {
            return;
        }

        // Use a warning-tinted frame so the banner is visually distinct from
        // the editor without being modal.
        let warn_color = ui.visuals().warn_fg_color;
        let mut keep = false;
        let mut reload = false;

        egui::Frame::group(ui.style())
            .stroke(egui::Stroke::new(1.0, warn_color))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("\u{26A0}").size(16.0).color(warn_color));
                    ui.label(
                        egui::RichText::new(t!("recovery.conflict.banner_text").to_string())
                            .strong(),
                    );

                    // Push the buttons to the right edge of the frame.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(t!("recovery.conflict.reload_disk").to_string())
                            .on_hover_text(t!("recovery.conflict.reload_disk_tooltip").to_string())
                            .clicked()
                        {
                            reload = true;
                        }
                        if ui
                            .button(t!("recovery.conflict.keep_recovered").to_string())
                            .on_hover_text(
                                t!("recovery.conflict.keep_recovered_tooltip").to_string(),
                            )
                            .clicked()
                        {
                            keep = true;
                        }
                    });
                });
            });

        if keep {
            self.state.keep_recovered_buffer(tab_id);
        } else if reload {
            self.state.apply_reload_from_disk_for_conflict(tab_id);
        }
    }

    /// Dispatch a command selected from the command palette.
    ///
    /// Maps ShortcutCommand variants to the same handler methods used by
    /// the ribbon and keyboard shortcuts.

    pub(crate) fn dispatch_palette_command(&mut self, ctx: &egui::Context, cmd: ShortcutCommand) {
        use crate::markdown::MarkdownFormatCommand;

        debug!("Command palette: {}", cmd.display_name());

        match cmd {
            // File
            ShortcutCommand::Save => self.handle_save_file(),
            ShortcutCommand::SaveAs => self.handle_save_as_file(),
            ShortcutCommand::Open => self.handle_open_file(),
            ShortcutCommand::New | ShortcutCommand::NewTab => {
                self.state.new_tab();
            }
            ShortcutCommand::CloseTab => self.handle_close_current_tab(ctx),
            ShortcutCommand::OpenWorkspace => self.handle_open_workspace(),
            ShortcutCommand::CloseWorkspace => self.handle_close_workspace(),
            // Navigation
            ShortcutCommand::NextTab => self.handle_next_tab(),
            ShortcutCommand::PrevTab => self.handle_prev_tab(),
            ShortcutCommand::GoToLine => self.handle_open_go_to_line(),
            ShortcutCommand::QuickOpen => self.handle_quick_open(),
            // View
            ShortcutCommand::ToggleViewMode => self.handle_toggle_view_mode(),
            ShortcutCommand::CycleTheme => self.handle_cycle_theme(ctx),
            ShortcutCommand::ToggleZenMode => self.handle_toggle_zen_mode(),
            ShortcutCommand::ToggleFullscreen => self.handle_toggle_fullscreen(ctx),
            ShortcutCommand::ToggleOutline => self.handle_toggle_outline(),
            ShortcutCommand::ToggleFileTree => self.handle_toggle_file_tree(),
            ShortcutCommand::TogglePipeline => self.handle_toggle_pipeline(),
            ShortcutCommand::ToggleTerminal => self.handle_toggle_terminal(),
            ShortcutCommand::ToggleProductivityHub => {
                if self.state.settings.productivity_panel_docked {
                    if self.state.settings.outline_enabled
                        && self.outline_panel.active_tab()
                            == crate::ui::OutlinePanelTab::Productivity
                    {
                        self.state.settings.outline_enabled = false;
                    } else {
                        self.state.settings.outline_enabled = true;
                        self.outline_panel
                            .set_active_tab(crate::ui::OutlinePanelTab::Productivity);
                    }
                } else {
                    self.state.settings.productivity_panel_visible =
                        !self.state.settings.productivity_panel_visible;
                }
                self.state.mark_settings_dirty();
            }
            ShortcutCommand::ZoomIn => egui::gui_zoom::zoom_in(ctx),
            ShortcutCommand::ZoomOut => egui::gui_zoom::zoom_out(ctx),
            ShortcutCommand::ResetZoom => ctx.set_zoom_factor(1.0),
            // Edit
            ShortcutCommand::Undo => self.handle_undo(ctx),
            ShortcutCommand::Redo => self.handle_redo(ctx),
            ShortcutCommand::DeleteLine => self.handle_delete_line(),
            ShortcutCommand::DuplicateLine => self.handle_duplicate_line(),
            ShortcutCommand::MoveLineUp | ShortcutCommand::MoveLineDown => {
                // Move-line is handled via pre-render consumption; palette just records it
            }
            ShortcutCommand::SelectNextOccurrence => self.handle_select_next_occurrence(),
            // Search
            ShortcutCommand::Find => self.handle_open_find(false),
            ShortcutCommand::FindReplace => self.handle_open_find(true),
            ShortcutCommand::FindNext => self.handle_find_next(),
            ShortcutCommand::FindPrev => self.handle_find_prev(),
            ShortcutCommand::SearchInFiles => self.handle_search_in_files(),
            // Format
            ShortcutCommand::FormatBold => {
                self.handle_format_command(ctx, MarkdownFormatCommand::Bold)
            }
            ShortcutCommand::FormatItalic => {
                self.handle_format_command(ctx, MarkdownFormatCommand::Italic)
            }
            ShortcutCommand::FormatInlineCode => {
                self.handle_format_command(ctx, MarkdownFormatCommand::InlineCode)
            }
            ShortcutCommand::FormatCodeBlock => {
                self.handle_format_command(ctx, MarkdownFormatCommand::CodeBlock)
            }
            ShortcutCommand::FormatLink => {
                self.handle_format_command(ctx, MarkdownFormatCommand::Link)
            }
            ShortcutCommand::FormatImage => {
                self.handle_format_command(ctx, MarkdownFormatCommand::Image)
            }
            ShortcutCommand::FormatBlockquote => {
                self.handle_format_command(ctx, MarkdownFormatCommand::Blockquote)
            }
            ShortcutCommand::FormatBulletList => {
                self.handle_format_command(ctx, MarkdownFormatCommand::BulletList)
            }
            ShortcutCommand::FormatNumberedList => {
                self.handle_format_command(ctx, MarkdownFormatCommand::NumberedList)
            }
            ShortcutCommand::FormatHeading1 => {
                self.handle_format_command(ctx, MarkdownFormatCommand::Heading(1))
            }
            ShortcutCommand::FormatHeading2 => {
                self.handle_format_command(ctx, MarkdownFormatCommand::Heading(2))
            }
            ShortcutCommand::FormatHeading3 => {
                self.handle_format_command(ctx, MarkdownFormatCommand::Heading(3))
            }
            ShortcutCommand::FormatHeading4 => {
                self.handle_format_command(ctx, MarkdownFormatCommand::Heading(4))
            }
            ShortcutCommand::FormatHeading5 => {
                self.handle_format_command(ctx, MarkdownFormatCommand::Heading(5))
            }
            ShortcutCommand::FormatHeading6 => {
                self.handle_format_command(ctx, MarkdownFormatCommand::Heading(6))
            }
            // Folding
            ShortcutCommand::FoldAll => {
                if self.state.settings.folding_enabled {
                    if let Some(tab) = self.state.active_tab_mut() {
                        tab.fold_all();
                    }
                }
            }
            ShortcutCommand::UnfoldAll => {
                if self.state.settings.folding_enabled {
                    if let Some(tab) = self.state.active_tab_mut() {
                        tab.unfold_all();
                    }
                }
            }
            ShortcutCommand::ToggleFoldAtCursor => {
                if self.state.settings.folding_enabled {
                    if let Some(tab) = self.state.active_tab_mut() {
                        let cursor_line = tab.cursor_position.0;
                        tab.toggle_fold_at_line(cursor_line);
                    }
                }
            }
            // Other
            ShortcutCommand::CommandPalette => {} // Already open
            ShortcutCommand::OpenSettings => self.state.open_settings_tab(),
            ShortcutCommand::OpenAbout => self.state.toggle_about(),
            ShortcutCommand::ExportHtml => self.handle_open_html_export_dialog(),
            ShortcutCommand::ExportPdf => self.handle_open_pdf_export_dialog(),
            ShortcutCommand::PrintPreview => self.handle_print_preview(ctx),
            ShortcutCommand::InsertToc => self.handle_insert_toc(),
            ShortcutCommand::ToggleFrontmatter => {
                if !self.state.settings.outline_enabled {
                    self.state.settings.outline_enabled = true;
                }
                self.outline_panel
                    .set_active_tab(crate::ui::OutlinePanelTab::Frontmatter);
                self.state.mark_settings_dirty();
            }
        }
    }
}
