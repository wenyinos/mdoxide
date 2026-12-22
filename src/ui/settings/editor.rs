//! Editor settings section.

use super::*;

impl SettingsPanel {
    /// Show the Editor settings section with two-column layout for toggles.
    ///
    /// Returns true if any setting was changed.
    pub(super) fn show_editor_section(
        &mut self,
        ui: &mut Ui,
        settings: &mut Settings,
        workspace_root: Option<&std::path::Path>,
    ) -> bool {
        let mut changed = false;

        ui.heading(t!("settings.editor.title"));
        ui.add_space(8.0);

        // Two-column grid for basic toggles using egui::Grid for proper alignment
        egui::Grid::new("editor_toggles_grid")
            .num_columns(2)
            .spacing([24.0, 6.0])
            .min_col_width(180.0)
            .show(ui, |ui| {
                // Row 1: Word Wrap | Show Line Numbers
                if ui
                    .checkbox(&mut settings.word_wrap, t!("settings.editor.word_wrap"))
                    .on_hover_text(t!("settings.editor.word_wrap_tooltip"))
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(
                        &mut settings.linux_middle_click_paste,
                        t!("settings.editor.linux_middle_click_paste"),
                    )
                    .on_hover_text(t!("settings.editor.linux_middle_click_paste_tooltip"))
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(
                        &mut settings.typewriter_mode,
                        t!("settings.editor.typewriter"),
                    )
                    .on_hover_text(t!("settings.editor.typewriter_tooltip"))
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(&mut settings.focus_mode, t!("settings.editor.focus_mode"))
                    .on_hover_text(t!("settings.editor.focus_mode_tooltip"))
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(
                        &mut settings.bubble_toolbar,
                        t!("settings.editor.bubble_toolbar"),
                    )
                    .on_hover_text(t!("settings.editor.bubble_toolbar_tooltip"))
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(
                        &mut settings.show_line_numbers,
                        t!("settings.editor.show_line_numbers"),
                    )
                    .on_hover_text(t!("settings.editor.line_numbers_tooltip"))
                    .changed()
                {
                    changed = true;
                }
                ui.end_row();

                // Row 2: Show Minimap
                if ui
                    .checkbox(
                        &mut settings.minimap_enabled,
                        t!("settings.editor.show_minimap"),
                    )
                    .on_hover_text(t!("settings.editor.minimap_tooltip"))
                    .changed()
                {
                    changed = true;
                }
                ui.end_row();

                // Row 3: Highlight Brackets | Auto-close Brackets
                if ui
                    .checkbox(
                        &mut settings.highlight_matching_pairs,
                        t!("settings.editor.highlight_brackets"),
                    )
                    .on_hover_text(t!("settings.editor.brackets_tooltip"))
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(
                        &mut settings.auto_close_brackets,
                        t!("settings.editor.auto_close_brackets"),
                    )
                    .on_hover_text(t!("settings.editor.auto_close_tooltip"))
                    .changed()
                {
                    changed = true;
                }
                ui.end_row();

                // Row 4: Syntax Highlighting | Use Spaces
                if ui
                    .checkbox(
                        &mut settings.syntax_highlighting_enabled,
                        t!("settings.editor.syntax_highlighting"),
                    )
                    .on_hover_text(t!("settings.editor.syntax_tooltip"))
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(&mut settings.use_spaces, t!("settings.editor.use_spaces"))
                    .on_hover_text(t!("settings.editor.use_spaces_tooltip"))
                    .changed()
                {
                    changed = true;
                }
                ui.end_row();

                // Row 5: Vim Mode | Strict Line Breaks
                if ui
                    .checkbox(&mut settings.vim_mode, t!("settings.editor.vim_mode"))
                    .on_hover_text(t!("settings.editor.vim_mode_tooltip"))
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(
                        &mut settings.strict_line_breaks,
                        t!("settings.editor.strict_line_breaks").to_string(),
                    )
                    .on_hover_text(t!("settings.editor.strict_line_breaks_tooltip"))
                    .changed()
                {
                    changed = true;
                }
                ui.end_row();

                // Row 6: LSP (Language Server Protocol)
                if ui
                    .checkbox(
                        &mut settings.lsp_enabled,
                        t!("settings.editor.lsp_enabled").to_string(),
                    )
                    .on_hover_text(t!("settings.editor.lsp_enabled_tooltip"))
                    .changed()
                {
                    changed = true;
                }
                ui.end_row();
            });

        // Markdown code execution (opt-in local subprocess — settings for future runner)
        ui.add_space(16.0);
        ui.label(RichText::new(t!("settings.editor.code_execution_heading")).strong());
        ui.add_space(4.0);
        ui.label(
            RichText::new(t!("settings.editor.code_execution_warning"))
                .small()
                .color(ui.visuals().warn_fg_color),
        );
        ui.add_space(8.0);

        let prev_master = settings.enable_code_execution;
        if ui
            .checkbox(
                &mut settings.enable_code_execution,
                t!("settings.editor.code_execution_enable"),
            )
            .on_hover_text(t!("settings.editor.code_execution_enable_tooltip"))
            .changed()
        {
            changed = true;
            if settings.enable_code_execution && !prev_master {
                settings.allow_shell = true;
                settings.allow_python = true;
                settings.code_execution_consent_acknowledged = true;
            }
        }

        ui.add_space(4.0);
        let exec_on = settings.enable_code_execution;

        ui.horizontal(|ui| {
            ui.add_enabled_ui(exec_on, |ui| {
                if ui
                    .checkbox(
                        &mut settings.allow_shell,
                        t!("settings.editor.code_execution_allow_shell"),
                    )
                    .on_hover_text(t!("settings.editor.code_execution_allow_shell_tooltip"))
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(
                        &mut settings.allow_python,
                        t!("settings.editor.code_execution_allow_python"),
                    )
                    .on_hover_text(t!("settings.editor.code_execution_allow_python_tooltip"))
                    .changed()
                {
                    changed = true;
                }
            });
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_enabled_ui(exec_on, |ui| {
                ui.label(format!(
                    "{}: ",
                    t!("settings.editor.code_execution_timeout")
                ));
                if ui
                    .add(
                        egui::Slider::new(
                            &mut settings.code_execution_timeout_secs,
                            Settings::MIN_CODE_EXECUTION_TIMEOUT_SECS
                                ..=Settings::MAX_CODE_EXECUTION_TIMEOUT_SECS,
                        )
                        .suffix(format!(
                            " {}",
                            t!("settings.editor.code_execution_seconds_suffix")
                        )),
                    )
                    .on_hover_text(t!("settings.editor.code_execution_timeout_tooltip"))
                    .changed()
                {
                    changed = true;
                }
            });
        });

        ui.add_space(6.0);
        ui.add_enabled_ui(exec_on, |ui| {
            if ui
                .checkbox(
                    &mut settings.code_execution_show_inline_output,
                    t!("settings.editor.code_execution_show_inline_output"),
                )
                .on_hover_text(t!(
                    "settings.editor.code_execution_show_inline_output_tooltip"
                ))
                .changed()
            {
                changed = true;
            }
        });

        // Language server binary overrides (Editor section)
        ui.add_space(12.0);
        ui.label(RichText::new(t!("settings.editor.language_servers")).strong());
        ui.label(
            RichText::new(t!("settings.editor.language_servers_hint"))
                .weak()
                .small(),
        );
        ui.add_space(6.0);

        let root_buf = workspace_root.map(|p| p.to_path_buf());
        let needs_detect = match &self.cached_detected_servers {
            Some((cached_root, _)) => *cached_root != root_buf,
            None => true,
        };
        if needs_detect {
            let detected: Vec<String> = workspace_root
                .map(|root| {
                    crate::lsp::detect_servers_for_workspace(root)
                        .into_iter()
                        .map(|(k, _)| k)
                        .collect()
                })
                .unwrap_or_default();
            self.cached_detected_servers = Some((root_buf, detected));
        }
        let mut server_keys: Vec<String> = self
            .cached_detected_servers
            .as_ref()
            .map(|(_, keys)| keys.clone())
            .unwrap_or_default();
        for k in settings.lsp_server_overrides.keys() {
            if !server_keys.contains(k) {
                server_keys.push(k.clone());
            }
        }
        server_keys.sort();
        server_keys.dedup();

        if workspace_root.is_none() {
            ui.label(
                RichText::new(
                    "Open a folder workspace to detect language servers for this project.",
                )
                .italics()
                .weak(),
            );
        } else if server_keys.is_empty() {
            ui.label(
                RichText::new(
                    "No language servers detected for this workspace (add code files or set overrides below).",
                )
                .italics()
                .weak(),
            );
        }

        for key in &server_keys {
            let key = key.clone();
            ui.horizontal(|ui| {
                ui.label(format!("{}:", key));
                let mut path = settings
                    .lsp_server_overrides
                    .get(&key)
                    .cloned()
                    .unwrap_or_default();
                let desired = f32::max(120.0, f32::min(ui.available_width() - 72.0, 420.0));
                let te = egui::TextEdit::singleline(&mut path)
                    .desired_width(desired)
                    .hint_text(t!("settings.editor.language_server_default_path").to_string());
                if ui.add(te).changed() {
                    if path.trim().is_empty() {
                        settings.lsp_server_overrides.remove(&key);
                    } else {
                        settings.lsp_server_overrides.insert(key, path);
                    }
                    changed = true;
                }
            });
        }

        // Default language for syntax highlighting (only show when syntax highlighting is enabled)
        if settings.syntax_highlighting_enabled {
            ui.add_space(8.0);
            ui.label(RichText::new(t!("settings.editor.default_language")).strong());
            ui.label(
                RichText::new(t!("settings.editor.default_language_hint"))
                    .weak()
                    .small(),
            );
            ui.add_space(4.0);

            let languages = crate::markdown::syntax::get_available_languages();
            let current_display = if settings.default_syntax_language.is_empty() {
                t!("settings.editor.default_language_auto").to_string()
            } else {
                languages
                    .iter()
                    .find(|(id, _)| id == &settings.default_syntax_language)
                    .map(|(_, display)| display.clone())
                    .unwrap_or_else(|| settings.default_syntax_language.clone())
            };

            egui::ComboBox::from_id_salt("default_language_combo")
                .selected_text(&current_display)
                .width(200.0)
                .show_ui(ui, |ui| {
                    ui.set_min_width(200.0);
                    egui::ScrollArea::vertical()
                        .max_height(300.0)
                        .show(ui, |ui| {
                            // Auto option (empty string = no default)
                            if ui
                                .selectable_label(
                                    settings.default_syntax_language.is_empty(),
                                    t!("settings.editor.default_language_auto"),
                                )
                                .clicked()
                            {
                                settings.default_syntax_language = String::new();
                                changed = true;
                            }

                            ui.separator();

                            // List all available languages
                            for (lang_id, display_name) in &languages {
                                if ui
                                    .selectable_label(
                                        &settings.default_syntax_language == lang_id,
                                        display_name,
                                    )
                                    .clicked()
                                {
                                    settings.default_syntax_language = lang_id.clone();
                                    changed = true;
                                }
                            }
                        });
                });

            ui.add_space(4.0);
        }

        // Minimap mode selector (only show if minimap is enabled) - full width
        if settings.minimap_enabled {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(t!("settings.editor.minimap_mode")).small());
                ui.add_space(8.0);
                for mode in MinimapMode::all() {
                    let label = match mode {
                        MinimapMode::Auto => t!("settings.editor.minimap_mode_auto").to_string(),
                        MinimapMode::Semantic => {
                            t!("settings.editor.minimap_mode_semantic").to_string()
                        }
                        MinimapMode::Pixel => t!("settings.editor.minimap_mode_pixel").to_string(),
                    };
                    let desc = match mode {
                        MinimapMode::Auto => {
                            t!("settings.editor.minimap_mode_auto_desc").to_string()
                        }
                        MinimapMode::Semantic => {
                            t!("settings.editor.minimap_mode_semantic_desc").to_string()
                        }
                        MinimapMode::Pixel => {
                            t!("settings.editor.minimap_mode_pixel_desc").to_string()
                        }
                    };
                    if ui
                        .selectable_value(&mut settings.minimap_mode, *mode, &label)
                        .on_hover_text(&desc)
                        .changed()
                    {
                        changed = true;
                    }
                }
            });
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Tab size - compact horizontal layout
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("settings.editor.tab_size")).strong());
            ui.add_space(8.0);

            let mut tab_size_f32 = settings.tab_size as f32;
            let tab_slider = ui.add(
                egui::Slider::new(
                    &mut tab_size_f32,
                    Settings::MIN_TAB_SIZE as f32..=Settings::MAX_TAB_SIZE as f32,
                )
                .show_value(true)
                .suffix(format!(" {}", t!("settings.editor.spaces")))
                .step_by(1.0),
            );
            if tab_slider.changed() {
                settings.tab_size = tab_size_f32 as u8;
                changed = true;
            }

            ui.add_space(8.0);
            for size in [2u8, 4, 8] {
                if ui.small_button(format!("{}", size)).clicked() {
                    settings.tab_size = size;
                    changed = true;
                }
            }
        });

        ui.add_space(8.0);

        // Maximum Line Width - compact layout
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("settings.editor.max_line_width")).strong());
            ui.add_space(8.0);

            let current_display = settings.max_line_width.display_name();
            egui::ComboBox::from_id_salt("max_line_width_combo")
                .selected_text(current_display)
                .width(140.0)
                .show_ui(ui, |ui| {
                    for preset in MaxLineWidth::presets() {
                        let label = format!("{} - {}", preset.display_name(), preset.description());
                        if ui
                            .selectable_value(&mut settings.max_line_width, *preset, label)
                            .changed()
                        {
                            changed = true;
                        }
                    }
                    let is_custom = settings.max_line_width.is_custom();
                    let custom_label = t!("settings.editor.custom_width");
                    if ui
                        .selectable_label(is_custom, custom_label.to_string())
                        .clicked()
                        && !is_custom
                    {
                        settings.max_line_width = MaxLineWidth::Custom(800);
                        changed = true;
                    }
                });

            // Show inline numeric input when custom is selected
            if let MaxLineWidth::Custom(px) = &mut settings.max_line_width {
                let mut px_value = *px as f32;
                let drag = ui.add(
                    egui::DragValue::new(&mut px_value)
                        .speed(10.0)
                        .range(
                            Settings::MIN_CUSTOM_LINE_WIDTH as f32
                                ..=Settings::MAX_CUSTOM_LINE_WIDTH as f32,
                        )
                        .suffix("px"),
                );
                if drag.changed() {
                    *px = px_value as u32;
                    changed = true;
                }
            }
        });

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Code Folding section - compact two-column when enabled
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("settings.editor.code_folding")).strong());
            ui.add_space(8.0);
            if ui
                .checkbox(
                    &mut settings.folding_enabled,
                    t!("settings.editor.enable_folding"),
                )
                .on_hover_text(t!("settings.editor.folding_tooltip"))
                .changed()
            {
                changed = true;
            }
        });

        if settings.folding_enabled {
            ui.add_space(4.0);

            // Fold options in a grid
            ui.indent("fold_options", |ui| {
                egui::Grid::new("fold_options_grid")
                    .num_columns(2)
                    .spacing([24.0, 6.0])
                    .min_col_width(180.0)
                    .show(ui, |ui| {
                        // Row 1: Show indicators | Headings
                        if ui
                            .checkbox(
                                &mut settings.folding_show_indicators,
                                t!("settings.editor.show_fold_indicators"),
                            )
                            .on_hover_text(t!("settings.editor.fold_indicators_tooltip"))
                            .changed()
                        {
                            changed = true;
                        }
                        if ui
                            .checkbox(
                                &mut settings.fold_headings,
                                t!("settings.editor.fold_headings"),
                            )
                            .on_hover_text(t!("settings.editor.fold_headings_tooltip"))
                            .changed()
                        {
                            changed = true;
                        }
                        ui.end_row();

                        // Row 2: Code Blocks | Lists
                        if ui
                            .checkbox(
                                &mut settings.fold_code_blocks,
                                t!("settings.editor.fold_code_blocks"),
                            )
                            .on_hover_text(t!("settings.editor.fold_code_blocks_tooltip"))
                            .changed()
                        {
                            changed = true;
                        }
                        if ui
                            .checkbox(&mut settings.fold_lists, t!("settings.editor.fold_lists"))
                            .on_hover_text(t!("settings.editor.fold_lists_tooltip"))
                            .changed()
                        {
                            changed = true;
                        }
                        ui.end_row();

                        // Row 3: Indentation (single item)
                        if ui
                            .checkbox(
                                &mut settings.fold_indentation,
                                t!("settings.editor.fold_indentation"),
                            )
                            .on_hover_text(t!("settings.editor.fold_indentation_tooltip"))
                            .changed()
                        {
                            changed = true;
                        }
                        ui.end_row();
                    });
            });
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Snippets section - compact
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("settings.editor.snippets")).strong());
            ui.add_space(8.0);
            if ui
                .checkbox(
                    &mut settings.snippets_enabled,
                    t!("settings.editor.enable_snippets"),
                )
                .on_hover_text(t!("settings.editor.snippets_tooltip"))
                .changed()
            {
                changed = true;
            }
        });

        if settings.snippets_enabled {
            ui.add_space(4.0);
            ui.indent("snippets_info", |ui| {
                ui.label(RichText::new(t!("settings.editor.builtin_snippets")).small());
                // Two-column snippet display
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t!("settings.editor.snippet_date"))
                            .code()
                            .small(),
                    );
                    ui.add_space(16.0);
                    ui.label(
                        RichText::new(t!("settings.editor.snippet_time"))
                            .code()
                            .small(),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t!("settings.editor.snippet_datetime"))
                            .code()
                            .small(),
                    );
                    ui.add_space(16.0);
                    ui.label(
                        RichText::new(t!("settings.editor.snippet_now"))
                            .code()
                            .small(),
                    );
                });
            });
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // CJK Paragraph Indentation - compact
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("settings.editor.paragraph_indent")).strong());
            ui.add_space(8.0);

            use crate::config::ParagraphIndent;
            let current_display = settings.paragraph_indent.display_name();
            egui::ComboBox::from_id_salt("paragraph_indent_combo")
                .selected_text(current_display)
                .width(100.0)
                .show_ui(ui, |ui| {
                    for preset in ParagraphIndent::presets() {
                        let label = format!("{} - {}", preset.display_name(), preset.description());
                        if ui
                            .selectable_value(&mut settings.paragraph_indent, *preset, label)
                            .changed()
                        {
                            changed = true;
                        }
                    }
                    let is_custom = settings.paragraph_indent.is_custom();
                    let custom_label = t!("settings.editor.paragraph_indent_custom");
                    if ui
                        .selectable_label(
                            is_custom,
                            format!(
                                "{} - {}",
                                custom_label,
                                t!("settings.editor.paragraph_indent_custom_desc")
                            ),
                        )
                        .clicked()
                        && !is_custom
                    {
                        settings.paragraph_indent = ParagraphIndent::Custom(20);
                        changed = true;
                    }
                });

            // Show inline numeric input when custom is selected
            if let ParagraphIndent::Custom(tenths) = &mut settings.paragraph_indent {
                let mut em_value = *tenths as f32 / 10.0;
                let drag = ui.add(
                    egui::DragValue::new(&mut em_value)
                        .speed(0.1)
                        .range(0.5..=5.0)
                        .suffix("em"),
                );
                if drag.changed() {
                    *tenths = (em_value * 10.0).round() as u8;
                    changed = true;
                }
            }
        });

        // Hint text for paragraph indent
        ui.label(
            RichText::new(t!("settings.editor.paragraph_indent_hint"))
                .weak()
                .small(),
        );

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Header Spacing (Markdown Rendering)
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("settings.editor.header_spacing")).strong());
            ui.add_space(8.0);

            let current_display = settings.header_spacing.display_name();
            egui::ComboBox::from_id_salt("header_spacing_combo")
                .selected_text(current_display)
                .width(100.0)
                .show_ui(ui, |ui| {
                    for preset in HeaderSpacing::presets() {
                        let label = format!("{} - {}", preset.display_name(), preset.description());
                        if ui
                            .selectable_value(&mut settings.header_spacing, *preset, label)
                            .changed()
                        {
                            changed = true;
                        }
                    }
                });
        });

        ui.label(
            RichText::new(t!("settings.editor.header_spacing_hint"))
                .weak()
                .small(),
        );

        changed
    }
}
