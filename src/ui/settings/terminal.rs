//! Terminal settings section.

use super::*;

impl SettingsPanel {
    /// Show the Terminal settings section.
    ///
    /// Returns true if any setting was changed.
    pub(super) fn show_terminal_section(&mut self, ui: &mut Ui, settings: &mut Settings) -> bool {
        let mut changed = false;

        ui.heading(t!("settings.terminal.title").to_string());
        ui.add_space(8.0);

        // Terminal Enabled
        if ui
            .checkbox(
                &mut settings.terminal_enabled,
                t!("settings.terminal.enable").to_string(),
            )
            .changed()
        {
            changed = true;
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Terminal Font Size
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("settings.terminal.font_size").to_string()).strong());
            ui.add_space(8.0);
            ui.label(format!("{}px", settings.terminal_font_size as u32));
        });
        ui.add_space(4.0);

        let font_slider = ui.add(
            egui::Slider::new(&mut settings.terminal_font_size, 10.0..=32.0)
                .show_value(false)
                .step_by(1.0),
        );
        if font_slider.changed() {
            changed = true;
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Terminal font family
        ui.label(RichText::new(t!("settings.terminal.font_family").to_string()).strong());
        ui.add_space(4.0);
        let selected_terminal_font = settings
            .terminal_font_family
            .clone()
            .unwrap_or_else(|| t!("settings.terminal.font_default").to_string());
        let system_fonts = fonts::list_system_fonts();
        egui::ComboBox::from_id_salt("terminal_font_family")
            .selected_text(selected_terminal_font)
            .width(220.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(
                        settings.terminal_font_family.is_none(),
                        t!("settings.terminal.font_default"),
                    )
                    .clicked()
                {
                    settings.terminal_font_family = None;
                    changed = true;
                }
                egui::ScrollArea::vertical()
                    .max_height(200.0)
                    .show(ui, |ui| {
                        for font_name in system_fonts.iter() {
                            let selected = settings.terminal_font_family.as_deref()
                                == Some(font_name.as_str());
                            if ui.selectable_label(selected, font_name).clicked() {
                                settings.terminal_font_family = Some(font_name.clone());
                                changed = true;
                            }
                        }
                    });
            });

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Scrollback Lines
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("settings.terminal.scrollback").to_string()).strong());
            ui.add_space(8.0);
            ui.label(format!("{}", settings.terminal_scrollback_lines));
        });
        ui.add_space(4.0);

        let mut scrollback_val = settings.terminal_scrollback_lines as f64;
        let scrollback_slider = ui.add(
            egui::Slider::new(&mut scrollback_val, 1000.0..=50000.0)
                .show_value(false)
                .step_by(1000.0),
        );
        if scrollback_slider.changed() {
            settings.terminal_scrollback_lines = scrollback_val as usize;
            changed = true;
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Copy on Select
        if ui
            .checkbox(
                &mut settings.terminal_copy_on_select,
                t!("settings.terminal.copy_selection").to_string(),
            )
            .on_hover_text(t!("settings.terminal.copy_selection_tooltip").to_string())
            .changed()
        {
            changed = true;
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Terminal Theme
        ui.label(RichText::new(t!("settings.terminal.theme").to_string()).strong());
        ui.add_space(4.0);

        egui::ComboBox::from_id_salt("terminal_theme_combo")
            .selected_text(&settings.terminal_theme_name)
            .show_ui(ui, |ui| {
                for theme in crate::terminal::TerminalTheme::all() {
                    if ui
                        .selectable_value(
                            &mut settings.terminal_theme_name,
                            theme.name.clone(),
                            &theme.name,
                        )
                        .changed()
                    {
                        changed = true;
                    }
                }
            });

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Terminal Opacity
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("settings.terminal.opacity").to_string()).strong());
            ui.add_space(8.0);
            ui.label(format!("{:.0}%", settings.terminal_opacity * 100.0));
        });
        ui.add_space(4.0);

        if ui
            .add(egui::Slider::new(&mut settings.terminal_opacity, 0.1..=1.0).show_value(false))
            .changed()
        {
            changed = true;
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Terminal Startup Command
        ui.label(RichText::new(t!("settings.terminal.startup_command").to_string()).strong());
        ui.label(
            RichText::new(t!("settings.terminal.startup_command_desc").to_string())
                .small()
                .weak(),
        );
        ui.add_space(4.0);

        if ui
            .add(
                egui::TextEdit::singleline(&mut settings.terminal_startup_command)
                    .hint_text(t!("settings.terminal.startup_command_hint").to_string()),
            )
            .changed()
        {
            changed = true;
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Monitor Information
        ui.label(RichText::new(t!("settings.terminal.monitors").to_string()).strong());
        ui.label(
            RichText::new(t!("settings.terminal.monitors_desc").to_string())
                .small()
                .weak(),
        );
        ui.add_space(4.0);

        if self.cached_monitor_info.is_none() {
            self.cached_monitor_info = Some(crate::terminal::detect_monitors());
        }
        let monitors = self.cached_monitor_info.as_ref().unwrap();

        egui::Frame::NONE
            .fill(ui.visuals().faint_bg_color)
            .corner_radius(4.0)
            .inner_margin(8.0)
            .show(ui, |ui| {
                for (i, m) in monitors.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(t!("settings.terminal.monitor_label", index = i + 1).to_string());
                        ui.label(RichText::new(&m.name).strong());
                        ui.label(
                            t!(
                                "settings.terminal.monitor_geometry",
                                width = m.width as u32,
                                height = m.height as u32,
                                x = m.x as i32,
                                y = m.y as i32
                            )
                            .to_string(),
                        );
                    });
                }
            });

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Breathing color
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("settings.terminal.breathing_color").to_string()).strong());
            ui.add_space(8.0);
            if ui
                .color_edit_button_srgba(&mut settings.terminal_breathing_color)
                .changed()
            {
                changed = true;
            }
        });

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Prompt patterns
        ui.label(RichText::new(t!("settings.terminal.prompt_patterns").to_string()).strong());
        ui.label(
            RichText::new(t!("settings.terminal.prompt_patterns_desc").to_string())
                .small()
                .weak(),
        );
        ui.add_space(4.0);

        let mut patterns_text = settings.terminal_prompt_patterns.join("\n");
        if ui
            .add(
                egui::TextEdit::multiline(&mut patterns_text)
                    .desired_rows(3)
                    .hint_text(t!("settings.terminal.prompt_patterns_hint").to_string()),
            )
            .changed()
        {
            settings.terminal_prompt_patterns = patterns_text
                .lines()
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty())
                .collect();
            changed = true;
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Auto-load
        if ui
            .checkbox(
                &mut settings.terminal_auto_load_layout,
                t!("settings.terminal.auto_load_layout").to_string(),
            )
            .on_hover_text(t!("settings.terminal.auto_load_layout_tooltip").to_string())
            .changed()
        {
            changed = true;
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Sound Notification
        ui.label(RichText::new(t!("settings.terminal.sound_notification").to_string()).strong());
        ui.label(
            RichText::new(t!("settings.terminal.sound_notification_desc").to_string())
                .small()
                .weak(),
        );
        ui.add_space(4.0);

        if ui
            .checkbox(
                &mut settings.terminal_sound_enabled,
                t!("settings.terminal.enable_sound").to_string(),
            )
            .on_hover_text(t!("settings.terminal.enable_sound_tooltip").to_string())
            .changed()
        {
            changed = true;
        }

        if settings.terminal_sound_enabled {
            ui.add_space(4.0);
            ui.indent("sound_file_settings", |ui| {
                ui.label(RichText::new(t!("settings.terminal.custom_sound").to_string()).small());
                let mut sound_path = settings.terminal_sound_file.clone().unwrap_or_default();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut sound_path)
                            .hint_text(t!("settings.terminal.custom_sound_hint").to_string()),
                    )
                    .changed()
                {
                    settings.terminal_sound_file = if sound_path.is_empty() {
                        None
                    } else {
                        Some(sound_path)
                    };
                    changed = true;
                }
            });
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Focus on Detect
        ui.label(RichText::new(t!("settings.terminal.auto_focus").to_string()).strong());
        ui.label(
            RichText::new(t!("settings.terminal.auto_focus_desc").to_string())
                .small()
                .weak(),
        );
        ui.add_space(4.0);

        if ui
            .checkbox(
                &mut settings.terminal_focus_on_detect,
                t!("settings.terminal.focus_on_prompt").to_string(),
            )
            .on_hover_text(t!("settings.terminal.focus_on_prompt_tooltip").to_string())
            .changed()
        {
            changed = true;
        }

        changed
    }
}
