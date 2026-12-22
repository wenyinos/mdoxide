//! Appearance settings section.

use super::*;

impl SettingsPanel {
    /// Show the Appearance settings section.
    ///
    /// Returns true if any setting was changed.
    pub(super) fn show_appearance_section(
        &mut self,
        ui: &mut Ui,
        settings: &mut Settings,
        _is_dark: bool,
    ) -> bool {
        let mut changed = false;

        ui.heading(t!("settings.appearance.title"));
        ui.add_space(8.0);

        // Theme selection
        ui.label(RichText::new(t!("settings.general.theme")).strong());
        ui.add_space(4.0);

        ui.horizontal_wrapped(|ui| {
            for theme in [
                Theme::Light,
                Theme::Dark,
                Theme::System,
                Theme::DuskfoxBlurred,
            ] {
                let label = match theme {
                    Theme::Light => format!("{} {}", SUN, t!("settings.general.theme_light")),
                    Theme::Dark => format!("{} {}", MOON, t!("settings.general.theme_dark")),
                    Theme::System => format!("{} {}", DESKTOP, t!("settings.general.theme_system")),
                    Theme::DuskfoxBlurred => {
                        format!("{} {}", MOON, t!("settings.general.theme_duskfox_blurred"))
                    }
                };
                if ui
                    .selectable_value(&mut settings.theme, theme, label)
                    .changed()
                {
                    changed = true;
                }
            }
        });

        ui.add_space(10.0);
        ui.label(RichText::new(t!("settings.appearance.accent_color")).strong());
        ui.add_space(4.0);
        ui.label(
            RichText::new(t!("settings.appearance.accent_color_hint"))
                .weak()
                .small(),
        );
        ui.horizontal(|ui| {
            let mut c = egui::Color32::from_rgb(
                settings.accent_color[0],
                settings.accent_color[1],
                settings.accent_color[2],
            );
            if ui.color_edit_button_srgba(&mut c).changed() {
                settings.accent_color = [c.r(), c.g(), c.b()];
                changed = true;
            }
            ui.add_space(8.0);
            if ui
                .small_button(t!("settings.appearance.accent_reset"))
                .clicked()
            {
                settings.accent_color = crate::theme::accent::DEFAULT_ACCENT_RGB;
                changed = true;
            }
        });

        ui.add_space(16.0);

        // Syntax highlighting theme
        ui.label(RichText::new(t!("settings.appearance.syntax_theme")).strong());
        ui.add_space(4.0);
        ui.label(
            RichText::new(t!("settings.appearance.syntax_theme_hint"))
                .weak()
                .small(),
        );
        ui.add_space(4.0);

        let themes = self
            .cached_syntax_themes
            .get_or_insert_with(get_available_themes);
        let current_display = if settings.syntax_theme.is_empty() {
            t!("settings.appearance.syntax_theme_auto").to_string()
        } else {
            themes
                .iter()
                .find(|(name, _)| name == &settings.syntax_theme)
                .map(|(_, display)| display.clone())
                .unwrap_or_else(|| settings.syntax_theme.clone())
        };

        egui::ComboBox::from_id_salt("syntax_theme_combo")
            .selected_text(&current_display)
            .width(200.0)
            .show_ui(ui, |ui| {
                ui.set_min_width(200.0);
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        // Auto option (empty string = use dark/light default)
                        if ui
                            .selectable_label(
                                settings.syntax_theme.is_empty(),
                                t!("settings.appearance.syntax_theme_auto"),
                            )
                            .clicked()
                        {
                            settings.syntax_theme = String::new();
                            changed = true;
                        }

                        ui.separator();

                        // List all available themes
                        for (theme_name, display_name) in themes.iter() {
                            if ui
                                .selectable_label(
                                    &settings.syntax_theme == theme_name,
                                    display_name,
                                )
                                .clicked()
                            {
                                settings.syntax_theme = theme_name.clone();
                                changed = true;
                            }
                        }
                    });
            });

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);

        // Language selection
        ui.label(RichText::new(t!("settings.appearance.language")).strong());
        ui.add_space(4.0);
        ui.label(
            RichText::new(t!("settings.appearance.language_hint"))
                .weak()
                .small(),
        );
        ui.add_space(4.0);

        let current_lang = settings.language;
        egui::ComboBox::from_id_salt("language_combo")
            .selected_text(format!(
                "{} {}",
                GLOBE,
                current_lang.selector_display_name()
            ))
            .show_ui(ui, |ui| {
                for lang in Language::all() {
                    if ui
                        .selectable_value(
                            &mut settings.language,
                            *lang,
                            lang.selector_display_name(),
                        )
                        .changed()
                    {
                        // Apply language change immediately
                        settings.language_explicit = true;
                        set_locale(settings.language.locale_code());
                        changed = true;
                    }
                }
            });

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);

        // Default View Mode selection
        ui.label(RichText::new(t!("settings.preview.default_view")).strong());
        ui.add_space(4.0);
        ui.label(
            RichText::new(t!("settings.default_view_hint"))
                .weak()
                .small(),
        );
        ui.add_space(4.0);

        for view_mode in ViewMode::all() {
            ui.horizontal(|ui| {
                if ui
                    .selectable_value(
                        &mut settings.default_view_mode,
                        *view_mode,
                        format!("{} {}", view_mode.icon(), view_mode.label()),
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.label(
                    RichText::new(view_mode_description(view_mode))
                        .weak()
                        .small(),
                );
            });
        }

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);

        // Font family selection
        ui.label(RichText::new(t!("settings.editor.font_family")).strong());
        ui.add_space(4.0);

        // Built-in fonts
        for font in EditorFont::builtin_fonts() {
            ui.horizontal(|ui| {
                if ui
                    .selectable_value(&mut settings.font_family, font.clone(), font.display_name())
                    .changed()
                {
                    changed = true;
                }
                ui.label(RichText::new(font_description(font)).weak().small());
            });
        }

        // Custom font option
        let is_custom = settings.font_family.is_custom();
        let custom_label = t!("settings.editor.custom_font");
        ui.horizontal(|ui| {
            if ui
                .selectable_label(is_custom, custom_label.to_string())
                .clicked()
                && !is_custom
            {
                // Defer loading until the user picks a family — the first sorted name from
                // enumeration may not resolve via font-kit on some macOS setups (GitHub #133).
                settings.font_family = EditorFont::Custom(String::new());
                changed = true;
            }
            ui.label(
                RichText::new(t!("settings.editor.custom_font_desc"))
                    .weak()
                    .small(),
            );
        });

        // Show system font picker when Custom is selected
        if let EditorFont::Custom(current_font) = &settings.font_family {
            // Clone the current font name to avoid borrow conflicts
            let current_font_name = current_font.clone();
            let system_fonts = fonts::list_system_fonts();
            let font_found = !current_font_name.trim().is_empty()
                && system_fonts.iter().any(|f| f == &current_font_name);

            ui.add_space(4.0);
            ui.indent("custom_font_picker", |ui| {
                ui.label(RichText::new(t!("settings.editor.select_system_font")).small());
                ui.add_space(2.0);

                let combo_label = if current_font_name.trim().is_empty() {
                    t!("settings.editor.custom_font_pick_placeholder").to_string()
                } else {
                    current_font_name.clone()
                };

                egui::ComboBox::from_id_salt("system_font_combo")
                    .selected_text(combo_label)
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        ui.set_min_width(200.0);
                        egui::ScrollArea::vertical()
                            .max_height(200.0)
                            .show(ui, |ui| {
                                for font_name in system_fonts {
                                    if ui
                                        .selectable_label(
                                            font_name == &current_font_name,
                                            font_name,
                                        )
                                        .clicked()
                                    {
                                        settings.font_family =
                                            EditorFont::Custom(font_name.to_string());
                                        changed = true;
                                    }
                                }
                            });
                    });

                // Font preview
                ui.add_space(4.0);
                ui.label(RichText::new(t!("settings.editor.font_preview")).small());
                ui.label(
                    RichText::new("The quick brown fox jumps over the lazy dog. 0123456789")
                        .size(14.0),
                );
                if !current_font_name.trim().is_empty() && !font_found {
                    ui.label(
                        RichText::new(t!("settings.editor.font_not_found"))
                            .color(ui.visuals().error_fg_color)
                            .small(),
                    );
                }
            });
        }

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);

        // Rendered view font (separate from the raw editor)
        ui.label(RichText::new(t!("settings.editor.rendered_font")).strong());
        let mut same_as_editor = settings.rendered_font_family.is_none();
        if ui
            .checkbox(
                &mut same_as_editor,
                t!("settings.editor.rendered_font_same"),
            )
            .changed()
        {
            settings.rendered_font_family = if same_as_editor {
                None
            } else {
                Some(settings.font_family.clone())
            };
        }
        if let Some(font) = settings.rendered_font_family.as_mut() {
            egui::ComboBox::from_id_salt("rendered_font_family")
                .selected_text(font.display_name())
                .show_ui(ui, |ui| {
                    for option in EditorFont::builtin_fonts() {
                        if ui
                            .selectable_label(*font == *option, option.display_name())
                            .clicked()
                        {
                            *font = option.clone();
                        }
                    }
                    if ui
                        .selectable_label(font.is_custom(), t!("settings.editor.custom_font"))
                        .clicked()
                    {
                        *font = EditorFont::Custom(String::new());
                    }
                });

            if let EditorFont::Custom(name) = font {
                let current = name.clone();
                let system_fonts = fonts::list_system_fonts();
                egui::ComboBox::from_id_salt("rendered_system_font_combo")
                    .selected_text(if current.trim().is_empty() {
                        t!("settings.editor.custom_font_pick_placeholder").to_string()
                    } else {
                        current.clone()
                    })
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(200.0)
                            .show(ui, |ui| {
                                for font_name in system_fonts.iter() {
                                    if ui
                                        .selectable_label(font_name == &current, font_name)
                                        .clicked()
                                    {
                                        *name = font_name.clone();
                                    }
                                }
                            });
                    });
            }
        }

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);

        // Font size slider
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("settings.editor.font_size")).strong());
            ui.add_space(8.0);
            ui.label(format!("{}px", settings.font_size as u32));
        });
        ui.add_space(4.0);

        let font_slider = ui.add(
            egui::Slider::new(
                &mut settings.font_size,
                Settings::MIN_FONT_SIZE..=Settings::MAX_FONT_SIZE,
            )
            .show_value(false)
            .step_by(1.0),
        );
        if font_slider.changed() {
            changed = true;
        }

        // Font size presets
        ui.horizontal(|ui| {
            for (label, size) in [
                (t!("settings.font_size.small"), 12.0),
                (t!("settings.font_size.medium"), 14.0),
                (t!("settings.font_size.large"), 18.0),
            ] {
                if ui.small_button(label).clicked() {
                    settings.font_size = size;
                    changed = true;
                }
            }
        });

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);

        // Additional Scripts (complex script font preferences)
        ui.label(RichText::new(t!("settings.editor.complex_scripts")).strong());
        ui.add_space(4.0);
        ui.label(
            RichText::new(t!("settings.editor.complex_scripts_hint"))
                .weak()
                .small(),
        );
        ui.add_space(4.0);

        const COMPLEX_SCRIPTS: &[(&str, &str)] = &[
            ("arabic", "Arabic"),
            ("bengali", "Bengali"),
            ("devanagari", "Devanagari"),
            ("thai", "Thai"),
            ("hebrew", "Hebrew"),
            ("tamil", "Tamil"),
            ("georgian", "Georgian"),
            ("armenian", "Armenian"),
            ("ethiopic", "Ethiopic"),
            ("other_indic", "Other Indic"),
            ("southeast_asian", "Southeast Asian"),
        ];

        for (key, display_name) in COMPLEX_SCRIPTS {
            let current = settings
                .complex_script_font_preferences
                .get(*key)
                .cloned()
                .unwrap_or_default();
            let display = if current.is_empty() {
                t!("settings.editor.complex_script_default").to_string()
            } else {
                current.clone()
            };

            ui.horizontal(|ui| {
                ui.label(RichText::new(*display_name).small());
                ui.add_space(8.0);
                egui::ComboBox::from_id_salt(format!("complex_script_{}", key))
                    .selected_text(&display)
                    .width(180.0)
                    .show_ui(ui, |ui| {
                        ui.set_min_width(180.0);
                        if ui
                            .selectable_label(
                                current.is_empty(),
                                t!("settings.editor.complex_script_default"),
                            )
                            .clicked()
                        {
                            settings.complex_script_font_preferences.remove(*key);
                            changed = true;
                        }
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .max_height(200.0)
                            .show(ui, |ui| {
                                for font_name in fonts::list_system_fonts() {
                                    if ui
                                        .selectable_label(font_name == &current, font_name)
                                        .clicked()
                                    {
                                        settings
                                            .complex_script_font_preferences
                                            .insert((*key).to_string(), font_name.clone());
                                        changed = true;
                                    }
                                }
                            });
                    });
            });
        }

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);

        // CJK Font Preference
        ui.label(RichText::new(t!("settings.editor.cjk_preference")).strong());
        ui.add_space(4.0);
        ui.label(
            RichText::new(t!("settings.editor.cjk_preference_hint"))
                .weak()
                .small(),
        );
        ui.add_space(4.0);

        egui::ComboBox::from_id_salt("cjk_preference_combo")
            .selected_text(
                settings
                    .cjk_font_preference
                    .selector_display_name()
                    .to_string(),
            )
            .show_ui(ui, |ui| {
                for pref in CjkFontPreference::all() {
                    let label =
                        format!("{} - {}", pref.selector_display_name(), pref.description());
                    if ui
                        .selectable_value(&mut settings.cjk_font_preference, *pref, label)
                        .changed()
                    {
                        changed = true;
                    }
                }
            });

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);

        // Native system title bar (Linux only; restart required)
        let system_title_bar_supported = cfg!(target_os = "linux");
        let response = ui.add_enabled(
            system_title_bar_supported,
            egui::Checkbox::new(
                &mut settings.use_system_title_bar,
                t!("settings.appearance.system_title_bar"),
            ),
        );
        if response.changed() {
            changed = true;
        }
        response.on_hover_text(if system_title_bar_supported {
            t!("settings.appearance.system_title_bar_restart")
        } else {
            t!("settings.appearance.system_title_bar_unsupported")
        });

        changed
    }
}
