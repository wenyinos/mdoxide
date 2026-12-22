//! About and update settings section.

use super::*;

impl SettingsPanel {
    /// Show the About section with version info and update check.
    pub(super) fn show_about_section(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        // Poll for update check result if we have a pending check
        if let Some(rx) = &self.update_check_rx {
            if let Ok(result) = rx.try_recv() {
                match result {
                    UpdateCheckResult::UpToDate => {
                        self.update_state = UpdateState::UpToDate;
                    }
                    UpdateCheckResult::UpdateAvailable {
                        version,
                        release_url,
                        ..
                    } => {
                        self.update_state = UpdateState::UpdateAvailable {
                            version,
                            release_url,
                        };
                    }
                    UpdateCheckResult::Error(msg) => {
                        self.update_state = UpdateState::Error(msg);
                    }
                }
                self.update_check_rx = None;
            }
        }

        // Request repaint while checking so we poll the channel
        if matches!(self.update_state, UpdateState::Checking) {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }

        ui.heading(t!("settings.about.title"));
        ui.add_space(8.0);

        // Application info
        ui.horizontal(|ui| {
            ui.label(RichText::new("MDOxide").strong().size(16.0));
            ui.label(
                RichText::new(format!("v{}", update::current_version()))
                    .monospace()
                    .size(14.0),
            );
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(t!("settings.about.description"))
                .weak()
                .small(),
        );

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);

        // Check for Updates section
        ui.label(RichText::new(t!("settings.about.updates")).strong());
        ui.add_space(8.0);

        match &self.update_state {
            UpdateState::Idle => {
                if ui
                    .button(t!("settings.about.check_for_updates").to_string())
                    .clicked()
                {
                    self.update_state = UpdateState::Checking;
                    self.update_check_rx = Some(update::spawn_update_check());
                }
            }
            UpdateState::Checking => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(t!("settings.about.checking"));
                });
            }
            UpdateState::UpToDate => {
                let success_color = if ui.visuals().dark_mode {
                    Color32::from_rgb(75, 210, 100)
                } else {
                    Color32::from_rgb(40, 167, 69)
                };
                ui.horizontal(|ui| {
                    ui.label(phosphor_rich_text(CHECK, 14.0).color(success_color));
                    ui.label(
                        RichText::new(t!("settings.about.up_to_date").to_string())
                            .color(success_color),
                    );
                });
                ui.add_space(8.0);
                if ui.small_button(t!("settings.about.check_again")).clicked() {
                    self.update_state = UpdateState::Checking;
                    self.update_check_rx = Some(update::spawn_update_check());
                }
            }
            UpdateState::UpdateAvailable {
                version,
                release_url,
            } => {
                let version = version.clone();
                let url = release_url.clone();

                egui::Frame::NONE
                    .fill(ui.visuals().faint_bg_color)
                    .corner_radius(6.0)
                    .inner_margin(12.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(phosphor_rich_text(CONFETTI, 14.0).strong());
                            ui.label(
                                RichText::new(t!("settings.about.update_available").to_string())
                                    .strong()
                                    .size(14.0),
                            );
                        });
                        ui.add_space(4.0);
                        ui.label(format!(
                            "{}: v{} → v{}",
                            t!("settings.about.new_version"),
                            update::current_version(),
                            version
                        ));
                        ui.add_space(8.0);
                        if ui
                            .button(t!("settings.about.view_release").to_string())
                            .clicked()
                        {
                            let _ = open::that(&url);
                        }
                    });
                ui.add_space(8.0);
                if ui.small_button(t!("settings.about.check_again")).clicked() {
                    self.update_state = UpdateState::Checking;
                    self.update_check_rx = Some(update::spawn_update_check());
                }
            }
            UpdateState::Error(msg) => {
                ui.horizontal(|ui| {
                    ui.label(phosphor_rich_text(WARNING, 14.0).color(ui.visuals().error_fg_color));
                    ui.label(
                        RichText::new(t!("settings.about.check_failed").to_string())
                            .color(ui.visuals().error_fg_color),
                    );
                });
                ui.label(RichText::new(msg).small().weak());
                ui.add_space(8.0);
                if ui
                    .button(t!("settings.about.try_again").to_string())
                    .clicked()
                {
                    self.update_state = UpdateState::Checking;
                    self.update_check_rx = Some(update::spawn_update_check());
                }
            }
        }

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);

        // Links
        ui.label(RichText::new(t!("settings.about.links")).strong());
        ui.add_space(4.0);

        if ui
            .link(t!("settings.about.all_releases").to_string())
            .clicked()
        {
            let _ = open::that("https://github.com/wenyinos/mdoxide/releases");
        }
        if ui
            .link(format!("🐛 {}", t!("settings.about.report_issue")))
            .clicked()
        {
            let _ = open::that("https://github.com/wenyinos/mdoxide/issues");
        }
        if ui
            .link(format!("📖 {}", t!("settings.about.source_code")))
            .clicked()
        {
            let _ = open::that("https://github.com/wenyinos/mdoxide");
        }

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);

        // License
        ui.label(RichText::new(t!("settings.about.license")).small().weak());
    }
}
