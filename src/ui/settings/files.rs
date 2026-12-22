//! Files settings section.

use super::*;

impl SettingsPanel {
    /// Show the Files settings section.
    ///
    /// Returns true if any setting was changed.
    pub(super) fn show_files_section(&mut self, ui: &mut Ui, settings: &mut Settings) -> bool {
        let mut changed = false;

        ui.heading(t!("settings.files.title"));
        ui.add_space(8.0);

        // Session restore toggle
        if ui
            .checkbox(
                &mut settings.restore_session,
                t!("settings.general.restore_session"),
            )
            .on_hover_text(t!("settings.files.restore_session_tooltip"))
            .changed()
        {
            changed = true;
        }

        if ui
            .checkbox(
                &mut settings.quick_note_workflow,
                t!("settings.files.quick_note_workflow"),
            )
            .on_hover_text(t!("settings.files.quick_note_workflow_tooltip"))
            .changed()
        {
            changed = true;
        }
        ui.label(
            RichText::new(t!("settings.files.quick_note_workflow_hint"))
                .weak()
                .small(),
        );

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(8.0);

        // Auto-save toggle (default for new documents)
        if ui
            .checkbox(
                &mut settings.auto_save_enabled_default,
                t!("settings.files.enable_auto_save"),
            )
            .on_hover_text(t!("settings.files.auto_save_tooltip"))
            .changed()
        {
            changed = true;
        }

        ui.add_space(4.0);

        // Auto-save delay
        ui.horizontal(|ui| {
            ui.label(t!("settings.files.auto_save_delay"));
            ui.add_space(8.0);
            let secs = settings.auto_save_delay_ms / 1000;
            ui.label(t!("settings.files.seconds", count = secs));
        });
        ui.add_space(4.0);

        // Convert ms to seconds for slider display
        let mut delay_secs = (settings.auto_save_delay_ms / 1000) as f32;
        let delay_slider = ui.add(
            egui::Slider::new(&mut delay_secs, 5.0..=300.0)
                .show_value(false)
                .step_by(5.0),
        );
        if delay_slider.changed() {
            settings.auto_save_delay_ms = (delay_secs as u32) * 1000;
            changed = true;
        }

        // Delay presets
        ui.horizontal(|ui| {
            for (label, ms) in [("15s", 15000), ("30s", 30000), ("1m", 60000)] {
                if ui.small_button(label).clicked() {
                    settings.auto_save_delay_ms = ms;
                    changed = true;
                }
            }
        });

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);

        // Recent files count
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("settings.files.recent_files")).strong());
            ui.add_space(8.0);
            ui.label(t!(
                "settings.files.remember_files",
                count = settings.max_recent_files
            ));
        });
        ui.add_space(4.0);

        let mut recent_count_f32 = settings.max_recent_files as f32;
        let recent_slider = ui.add(
            egui::Slider::new(&mut recent_count_f32, 0.0..=20.0)
                .show_value(false)
                .step_by(1.0),
        );
        if recent_slider.changed() {
            settings.max_recent_files = recent_count_f32 as usize;
            changed = true;
        }

        ui.add_space(8.0);

        // Clear recent files button
        ui.horizontal(|ui| {
            if ui
                .button(t!("settings.files.clear_recent"))
                .on_hover_text(t!("settings.files.clear_recent_tooltip"))
                .clicked()
            {
                settings.recent_files.clear();
                changed = true;
            }

            if !settings.recent_files.is_empty() {
                ui.label(
                    RichText::new(t!(
                        "settings.files.files_count",
                        count = settings.recent_files.len()
                    ))
                    .small()
                    .weak(),
                );
            }
        });

        changed
    }
}
