//! Central panel tab bar rendering and tab interaction handling.

use super::*;

impl MDOxideApp {
    pub(super) fn render_tab_bar(
        &mut self,
        ui: &mut egui::Ui,
        _ctx: &egui::Context,
        _is_dark: bool,
    ) {
        let mut tab_to_close: Option<usize> = None;
        let mut tab_swap: Option<(usize, usize)> = None;

        // Collect tab info first to avoid borrow issues
        let tab_count = self.state.tab_count();
        let active_index = self.state.active_tab_index();
        let tab_titles: Vec<(usize, String, bool, bool)> = (0..tab_count)
            .filter_map(|i| {
                self.state
                    .tab(i)
                    .map(|tab| (i, tab.title(), i == active_index, tab.is_modified()))
            })
            .collect();

        // Custom wrapping tab bar (MarkText: 28px strip, flat tabs,
        // active tab marked by a 2px accent underline)
        let available_width = ui.available_width();
        let tab_height = 28.0;
        let tab_spacing = 0.0;
        let close_btn_width = 20.0;
        let tab_padding = 18.0; // horizontal padding inside tab
        let min_text_width = 60.0;

        // Pre-calculate tab widths using actual text measurement
        // This ensures consistent sizing between layout and render passes
        let tab_widths: Vec<f32> = tab_titles
            .iter()
            .map(|(_, title, _, _)| {
                let text_galley = ui.fonts_mut(|f| {
                    f.layout_no_wrap(
                        title.clone(),
                        egui::FontId::proportional(12.0),
                        egui::Color32::WHITE, // color doesn't affect measurement
                    )
                });
                let text_width = text_galley.size().x.max(min_text_width);
                text_width + close_btn_width + tab_padding
            })
            .collect();

        // Calculate tab positions for layout
        let mut current_x = 0.0;
        let mut current_row = 0;
        let mut tab_positions: Vec<(f32, usize)> = Vec::new(); // (x position, row)

        for tab_width in &tab_widths {
            // Check if we need to wrap to next row
            if current_x + tab_width > available_width && current_x > 0.0 {
                current_x = 0.0;
                current_row += 1;
            }

            tab_positions.push((current_x, current_row));
            current_x += tab_width + tab_spacing;
        }

        // Add position for the + button
        let plus_btn_width = 24.0;
        if current_x + plus_btn_width > available_width && current_x > 0.0 {
            current_row += 1;
        }
        let total_rows = current_row + 1;
        let total_height = (total_rows as f32) * (tab_height + 2.0);

        // Allocate space for all tab rows
        let (tab_bar_rect, _) = ui.allocate_exact_size(
            egui::vec2(available_width, total_height),
            egui::Sense::hover(),
        );

        // With the native title bar the custom hamburger menu is gone;
        // keep the essential actions reachable from the tab strip.
        let use_system_title_bar =
            cfg!(target_os = "linux") && self.state.settings.use_system_title_bar;
        if use_system_title_bar {
            let menu_rect = egui::Rect::from_min_size(
                tab_bar_rect.min + egui::vec2(4.0, 4.0),
                egui::vec2(28.0, tab_height - 8.0),
            );
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(menu_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                |ui| {
                    ui.menu_button("☰", |ui| {
                        if ui
                            .button(t!("shortcuts.commands.new").to_string())
                            .clicked()
                        {
                            self.state.new_tab();
                            ui.close();
                        }
                        if ui
                            .button(t!("shortcuts.commands.open").to_string())
                            .clicked()
                        {
                            self.handle_open_file();
                            ui.close();
                        }
                        if ui.button(t!("menu.file.save").to_string()).clicked() {
                            self.handle_save_file();
                            ui.close();
                        }
                        if ui.button(t!("menu.file.save_as").to_string()).clicked() {
                            self.handle_save_as_file();
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .button(t!("shortcuts.commands.open_settings").to_string())
                            .clicked()
                        {
                            self.state.open_settings_tab();
                            ui.close();
                        }
                        if ui.button(t!("menu.file.exit").to_string()).clicked() {
                            if self.state.request_exit() {
                                self.should_exit = true;
                            }
                            ui.close();
                        }
                    });
                },
            );
        }

        // Compute the + button slot first: it participates in the last row's width.
        let (plus_x, plus_row) = if tab_positions.is_empty() || tab_widths.is_empty() {
            (0.0, 0usize)
        } else {
            let last_pos = tab_positions.last().unwrap();
            let last_width = *tab_widths.last().unwrap();
            if last_pos.0 + last_width + tab_spacing + plus_btn_width > available_width {
                (0.0, last_pos.1 + 1)
            } else {
                (last_pos.0 + last_width + tab_spacing, last_pos.1)
            }
        };

        // MarkText centers the tab strip: centre each row independently.
        let mut row_extents: Vec<f32> = vec![0.0; total_rows];
        for ((x_pos, row), tab_width) in tab_positions.iter().zip(tab_widths.iter()) {
            row_extents[*row] = row_extents[*row].max(*x_pos + *tab_width);
        }
        if let Some(extent) = row_extents.get_mut(plus_row) {
            *extent = extent.max(plus_x + plus_btn_width);
        }
        let row_offsets: Vec<f32> = row_extents
            .iter()
            .map(|width| ((available_width - width) / 2.0).max(0.0))
            .collect();

        // Render tabs
        let is_dark = ui.visuals().dark_mode;
        let selected_bg = ui.visuals().faint_bg_color;
        let hover_bg = ui.visuals().widgets.hovered.weak_bg_fill;
        let accent = self.state.settings.mdoxide_accent_rgb();
        let text_color = ui.visuals().text_color();
        let muted_text = egui::Color32::from_rgba_unmultiplied(
            text_color.r(),
            text_color.g(),
            text_color.b(),
            150,
        );

        for (idx, (((tab_idx, title, selected, modified), (x_pos, row)), tab_width)) in tab_titles
            .iter()
            .zip(tab_positions.iter())
            .zip(tab_widths.iter())
            .enumerate()
        {
            // Use pre-calculated tab width for consistency
            let tab_width = *tab_width;

            let row_offset = row_offsets.get(*row).copied().unwrap_or(0.0);
            let tab_rect = egui::Rect::from_min_size(
                tab_bar_rect.min
                    + egui::vec2(row_offset + *x_pos, (*row as f32) * (tab_height + 2.0)),
                egui::vec2(tab_width, tab_height),
            );

            // Tab interaction - support both click and drag for reordering
            let tab_response = ui.interact(
                tab_rect,
                egui::Id::new("tab").with(idx),
                egui::Sense::click_and_drag(),
            );

            if tab_response.double_clicked() {
                if let Some(tab) = self.state.tab(*tab_idx) {
                    if matches!(tab.kind, TabKind::Document)
                        && tab.path.is_none()
                        && matches!(tab.tab_content, TabContent::Ready)
                    {
                        self.state.ui.rename_untitled_tab =
                            Some((*tab_idx, tab.untitled_rename_buffer_initial()));
                    }
                }
            }

            // Handle drag-and-drop for tab reordering
            if tab_response.dragged() {
                egui::DragAndDrop::set_payload(ui.ctx(), *tab_idx);
                // Show drag cursor
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }

            // Check if another tab is being dropped on this one
            let mut is_drop_target = false;
            if tab_response.hovered() && ui.ctx().input(|i| i.pointer.any_released()) {
                if let Some(dragged_tab_idx) = egui::DragAndDrop::payload::<usize>(ui.ctx()) {
                    let dragged_idx = *dragged_tab_idx;
                    if dragged_idx != *tab_idx {
                        tab_swap = Some((dragged_idx, *tab_idx));
                    }
                }
            }
            if tab_response.hovered() {
                if let Some(_) = egui::DragAndDrop::payload::<usize>(ui.ctx()) {
                    is_drop_target = true;
                }
            }

            // Close button and unsaved dot share the same slot:
            // the dot is shown at rest, the close cross on hover.
            let close_rect = egui::Rect::from_min_size(
                egui::pos2(
                    tab_rect.right() - close_btn_width - 4.0,
                    tab_rect.top() + 4.0,
                ),
                egui::vec2(close_btn_width, tab_height - 8.0),
            );
            let close_response = ui.interact(
                close_rect,
                egui::Id::new("tab_close").with(idx),
                egui::Sense::click(),
            );
            let tab_hovered = tab_response.hovered() || close_response.hovered();
            let show_dot = *modified && !tab_hovered;
            let show_close = !show_dot && tab_hovered;

            // Draw tab background (flat, MarkText-style)
            if is_drop_target {
                // Show drop indicator
                let indicator_color = if is_dark {
                    egui::Color32::from_rgb(80, 120, 200)
                } else {
                    egui::Color32::from_rgb(100, 150, 230)
                };
                ui.painter().rect_filled(tab_rect, 0.0, indicator_color);
            } else if *selected {
                ui.painter().rect_filled(tab_rect, 0.0, selected_bg);
                // Active-tab underline
                let underline = egui::Rect::from_min_max(
                    egui::pos2(tab_rect.left(), tab_rect.bottom() - 2.0),
                    tab_rect.right_bottom(),
                );
                ui.painter().rect_filled(underline, 0.0, accent);
            } else if tab_response.hovered() {
                ui.painter().rect_filled(tab_rect, 0.0, hover_bg);
            }

            // Draw tab title (elided to the available width)
            let title_available_width = tab_width - close_btn_width - tab_padding;
            let title_rect = egui::Rect::from_min_size(
                tab_rect.min + egui::vec2(10.0, 0.0),
                egui::vec2(title_available_width, tab_height),
            );
            let title_color = if *selected { text_color } else { muted_text };
            let mut title_job = egui::text::LayoutJob::single_section(
                title.clone(),
                egui::text::TextFormat {
                    font_id: egui::FontId::proportional(12.0),
                    color: title_color,
                    ..Default::default()
                },
            );
            title_job.wrap.max_width = title_available_width;
            title_job.wrap.max_rows = 1;
            title_job.wrap.break_anywhere = true;
            title_job.wrap.overflow_character = Some('…');
            let title_galley = ui.fonts_mut(|f| f.layout_job(title_job));
            ui.painter().galley(
                egui::pos2(
                    title_rect.left(),
                    title_rect.center().y - title_galley.size().y / 2.0,
                ),
                title_galley,
                title_color,
            );

            if show_dot {
                ui.painter().circle_filled(
                    egui::pos2(close_rect.center().x, close_rect.center().y),
                    3.0,
                    accent,
                );
            } else if show_close {
                ui.painter().text(
                    close_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    X,
                    phosphor_font(12.0),
                    if close_response.hovered() {
                        egui::Color32::from_rgb(220, 80, 80)
                    } else {
                        muted_text
                    },
                );
            }

            // Handle interactions
            if tab_response.clicked() && !close_response.hovered() {
                self.state.set_active_tab(*tab_idx);
                self.pending_cjk_check = true;
            }
            if close_response.clicked() || tab_response.middle_clicked() {
                tab_to_close = Some(*tab_idx);
            }
            if close_response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            } else if tab_response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }

            tab_response.context_menu(|ui| {
                if ui
                    .button(t!("shortcuts.commands.new_tab").to_string())
                    .clicked()
                {
                    self.state.new_tab();
                    ui.close();
                }
                if ui
                    .button(t!("shortcuts.commands.close_tab").to_string())
                    .clicked()
                {
                    tab_to_close = Some(*tab_idx);
                    ui.close();
                }
                ui.separator();
                let path = self.state.tab(*tab_idx).and_then(|tab| tab.path.clone());
                if ui
                    .add_enabled(
                        path.is_some(),
                        egui::Button::new(t!("tab.copy_path").to_string()),
                    )
                    .clicked()
                {
                    if let Some(path) = &path {
                        ui.copy_text(path.display().to_string());
                    }
                    ui.close();
                }
                if ui
                    .add_enabled(
                        path.is_some(),
                        egui::Button::new(t!("tab.reveal_in_explorer").to_string()),
                    )
                    .clicked()
                {
                    if let Some(folder) = path.as_ref().and_then(|path| path.parent()) {
                        if let Err(error) = open::that(folder) {
                            log::warn!("Failed to reveal tab in file manager: {}", error);
                        }
                    }
                    ui.close();
                }
            });
        }

        // Draw + button in the centred last row
        let plus_offset = row_offsets.get(plus_row).copied().unwrap_or(0.0);
        let plus_rect = egui::Rect::from_min_size(
            tab_bar_rect.min
                + egui::vec2(plus_offset + plus_x, (plus_row as f32) * (tab_height + 2.0)),
            egui::vec2(plus_btn_width, tab_height),
        );
        let plus_response = ui.interact(
            plus_rect,
            egui::Id::new("new_tab_btn"),
            egui::Sense::click(),
        );

        if plus_response.hovered() {
            ui.painter().rect_filled(plus_rect, 4.0, hover_bg);
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        ui.painter().text(
            plus_rect.center(),
            egui::Align2::CENTER_CENTER,
            "+",
            egui::FontId::default(),
            text_color,
        );
        if plus_response.clicked() {
            self.state.new_tab();
        }
        plus_response.on_hover_text(t!("tooltip.new_tab").to_string());

        // Handle tab swap (drag-and-drop reorder)
        if let Some((from_idx, to_idx)) = tab_swap {
            if self.state.swap_tabs(from_idx, to_idx) {
                debug!("Reordered tabs: {} <-> {}", from_idx, to_idx);
            }
        }

        // Handle tab close action
        if let Some(index) = tab_to_close {
            // Capture tab_id and path before closing for viewer/autosave cleanup
            let tab_info = self.state.tabs().get(index).map(|t| (t.id, t.path.clone()));
            if self.state.close_tab(index) {
                if let Some((id, path)) = tab_info {
                    self.cleanup_tab_state(id, path.as_deref(), Some(ui.ctx()));
                }
            }
        }

        // Draw a visible separator line between tabs and editor
        // Uses stronger contrast than default egui separator for accessibility
        ui.add_space(2.0);
        {
            let separator_color = if is_dark {
                egui::Color32::from_rgb(60, 60, 60)
            } else {
                egui::Color32::from_rgb(160, 160, 160) // ~3.2:1 contrast on white
            };
            let rect = ui.available_rect_before_wrap();
            let y = rect.min.y;
            ui.painter().line_segment(
                [egui::pos2(rect.min.x, y), egui::pos2(rect.max.x, y)],
                egui::Stroke::new(1.0, separator_color),
            );
        }
        ui.add_space(3.0);
    }
}
