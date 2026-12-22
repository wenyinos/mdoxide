//! Keyboard shortcuts settings section.

use super::*;

impl SettingsPanel {
    /// Show the Keyboard shortcuts settings section.
    ///
    /// Returns true if any setting was changed.
    pub(super) fn show_keyboard_section(&mut self, ui: &mut Ui, settings: &mut Settings) -> bool {
        let mut changed = false;

        ui.heading(t!("settings.keyboard.title"));
        ui.add_space(4.0);

        // Search/filter box
        ui.horizontal(|ui| {
            ui.label(phosphor_rich_text(MAGNIFYING_GLASS, 14.0));
            ui.add(
                egui::TextEdit::singleline(&mut self.keyboard_filter)
                    .hint_text(t!("settings.keyboard.search_hint"))
                    .desired_width(200.0),
            );
            if !self.keyboard_filter.is_empty() {
                if ui.small_button(phosphor_rich_text(X, 12.0)).clicked() {
                    self.keyboard_filter.clear();
                }
            }
        });

        ui.add_space(4.0);

        // Reset all button
        ui.horizontal(|ui| {
            if ui
                .button(t!("settings.keyboard.reset_all").to_string())
                .on_hover_text(t!("settings.keyboard.reset_all_tooltip"))
                .clicked()
            {
                settings.keyboard_shortcuts.reset_all();
                self.conflict_warning = None;
                changed = true;
            }
        });

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(4.0);

        // Show conflict warning if any
        if let Some((cmd, msg)) = &self.conflict_warning {
            let warn_color = ui.visuals().warn_fg_color;
            ui.horizontal(|ui| {
                ui.label(phosphor_rich_text(WARNING, 14.0).color(warn_color));
                ui.label(
                    RichText::new(format!("{}: {}", shortcut_command_name(cmd), msg))
                        .color(warn_color),
                );
            });
            ui.add_space(4.0);
        }

        // Key capture modal - clone state for use in closure
        let mut cancel_capture = false;
        let mut apply_capture: Option<(ShortcutCommand, KeyBinding)> = None;

        if let Some(capture) = &self.key_capture {
            let cmd_name = shortcut_command_name(&capture.command);
            let current_mods = capture.modifiers.display_string();
            let current_key = capture.key.map(|k| k.display_string()).unwrap_or("");
            let has_key = capture.key.is_some();
            let capture_cmd = capture.command;
            let capture_mods = capture.modifiers;
            let capture_key = capture.key;

            let display = if current_mods.is_empty() && current_key.is_empty() {
                t!("settings.keyboard.waiting").to_string()
            } else if current_key.is_empty() {
                format!("{}+...", current_mods)
            } else if current_mods.is_empty() {
                current_key.to_string()
            } else {
                format!("{}+{}", current_mods, current_key)
            };

            ui.group(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} \"{}\"...",
                        t!("settings.keyboard.press_key"),
                        cmd_name
                    ))
                    .strong(),
                );
                ui.add_space(4.0);

                ui.label(RichText::new(&display).monospace().size(16.0));
                ui.add_space(4.0);

                ui.horizontal(|ui| {
                    if ui.button(t!("settings.keyboard.cancel")).clicked() {
                        cancel_capture = true;
                    }
                    if has_key {
                        if ui.button(t!("settings.keyboard.apply")).clicked() {
                            if let Some(key) = capture_key {
                                apply_capture =
                                    Some((capture_cmd, KeyBinding::new(capture_mods, key)));
                            }
                        }
                    }
                });
            });
            ui.add_space(8.0);
        }

        // Handle deferred capture actions
        if cancel_capture {
            self.key_capture = None;
        }
        if let Some((cmd, binding)) = apply_capture {
            // Check for conflicts
            if let Some(conflict_cmd) = settings
                .keyboard_shortcuts
                .find_conflict(&binding, Some(cmd))
            {
                self.conflict_warning = Some((
                    cmd,
                    format!(
                        "{} \"{}\"",
                        t!("settings.keyboard.conflict_with"),
                        shortcut_command_name(&conflict_cmd)
                    ),
                ));
            } else {
                settings.keyboard_shortcuts.set(cmd, binding);
                self.conflict_warning = None;
                changed = true;
            }
            self.key_capture = None;
        }

        // Capture keyboard input when in capture mode
        let mut escape_pressed = false;
        let mut new_modifiers: Option<KeyModifiers> = None;
        let mut new_key: Option<KeyCode> = None;

        // Check if we already have a key captured (to latch modifiers)
        let key_already_captured = self
            .key_capture
            .as_ref()
            .map(|c| c.key.is_some())
            .unwrap_or(false);

        if self.key_capture.is_some() {
            ui.input(|i| {
                // Only update modifiers if no key captured yet (latch them once key is pressed)
                if !key_already_captured {
                    new_modifiers = Some(KeyModifiers::from_egui(&i.modifiers));
                }

                // Check for key press
                for event in &i.events {
                    if let egui::Event::Key {
                        key, pressed: true, ..
                    } = event
                    {
                        // Skip modifier-only keys
                        if matches!(key, egui::Key::Escape) {
                            escape_pressed = true;
                            return;
                        }
                        if let Some(key_code) = KeyCode::from_egui(*key) {
                            new_key = Some(key_code);
                            // Capture modifiers at the moment the key is pressed
                            new_modifiers = Some(KeyModifiers::from_egui(&i.modifiers));
                        }
                    }
                }
            });
        }

        // Apply captured input
        if escape_pressed {
            self.key_capture = None;
        } else if let Some(capture) = &mut self.key_capture {
            // Only update modifiers if no key captured yet, or if capturing new key with its modifiers
            if capture.key.is_none() {
                if let Some(mods) = new_modifiers {
                    capture.modifiers = mods;
                }
            }
            if let Some(key) = new_key {
                capture.key = Some(key);
                // Also latch the modifiers that came with the key press
                if let Some(mods) = new_modifiers {
                    capture.modifiers = mods;
                }
            }
        }

        // Scrollable area for shortcuts list
        // Uses available height - the outer container (modal or inline tab) handles overflow
        let filter_lower = self.keyboard_filter.to_lowercase();

        egui::ScrollArea::vertical().show(ui, |ui| {
            for (category, commands) in KeyboardShortcuts::commands_by_category() {
                // Filter commands by search term
                let filtered_commands: Vec<_> = commands
                    .iter()
                    .filter(|cmd| {
                        if filter_lower.is_empty() {
                            return true;
                        }
                        shortcut_command_name(cmd)
                            .to_lowercase()
                            .contains(&filter_lower)
                            || category.to_lowercase().contains(&filter_lower)
                    })
                    .collect();

                if filtered_commands.is_empty() {
                    continue;
                }

                // Category header
                ui.add_space(4.0);
                ui.label(RichText::new(category).strong().size(13.0));
                ui.add_space(2.0);

                for &cmd in &filtered_commands {
                    let binding = settings.keyboard_shortcuts.get(*cmd);
                    let is_custom = settings.keyboard_shortcuts.is_custom(*cmd);
                    let is_capturing = self
                        .key_capture
                        .as_ref()
                        .map(|c| c.command == *cmd)
                        .unwrap_or(false);

                    ui.horizontal(|ui| {
                        // Command name
                        let cmd_name = shortcut_command_name(cmd);
                        let name_text = if is_custom {
                            RichText::new(&cmd_name).italics()
                        } else {
                            RichText::new(&cmd_name)
                        };
                        ui.label(name_text);

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // Reset button (only if custom)
                            if is_custom {
                                if ui
                                    .small_button("↺")
                                    .on_hover_text(t!("settings.keyboard.reset_default"))
                                    .clicked()
                                {
                                    settings.keyboard_shortcuts.reset(*cmd);
                                    changed = true;
                                }
                            }

                            // Binding button
                            let btn_text = if is_capturing {
                                "...".to_string()
                            } else {
                                binding.display_string()
                            };
                            let btn = ui.add(
                                egui::Button::new(RichText::new(&btn_text).monospace())
                                    .min_size(egui::vec2(100.0, 0.0)),
                            );
                            if btn.clicked() && self.key_capture.is_none() {
                                self.key_capture = Some(KeyCaptureState {
                                    command: *cmd,
                                    modifiers: KeyModifiers::none(),
                                    key: None,
                                });
                                self.conflict_warning = None;
                            }
                            if btn.hovered() && !is_capturing {
                                btn.on_hover_text(t!("settings.keyboard.click_to_change"));
                            }
                        });
                    });
                }
            }
        });

        changed
    }
}
