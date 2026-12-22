//! Settings Panel Component for MDOxide
//!
//! This module implements a modal settings panel that allows users to configure
//! appearance, editor behavior, and file handling options with live preview.

use crate::config::{
    CjkFontPreference, EditorFont, HeaderSpacing, KeyBinding, KeyCode, KeyModifiers,
    KeyboardShortcuts, Language, MaxLineWidth, MinimapMode, Settings, ShortcutCommand, Theme,
    ViewMode,
};
use crate::fonts;
use crate::markdown::syntax::get_available_themes;
use crate::terminal::MonitorInfo;
use crate::ui::icons::phosphor_rich_text;
use crate::ui::phosphor_icons::{
    ARROWS_COUNTER_CLOCKWISE, CHECK, CONFETTI, DESKTOP, GEAR, GLOBE, MAGNIFYING_GLASS, MOON, SUN,
    WARNING, X,
};
use crate::update::{self, UpdateCheckResult, UpdateState};
use eframe::egui::{self, Color32, RichText, Ui};
use rust_i18n::{set_locale, t};
use std::sync::mpsc;

mod about;
mod appearance;
mod editor;
mod files;
mod keyboard;
mod terminal;

// ─────────────────────────────────────────────────────────────────────────────
// Localized Display Helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Get localized font description
fn font_description(font: &EditorFont) -> String {
    match font {
        EditorFont::Inter => t!("settings.editor.font_inter_desc").to_string(),
        EditorFont::JetBrainsMono => t!("settings.editor.font_jetbrains_desc").to_string(),
        EditorFont::Custom(_) => t!("settings.editor.custom_font_desc").to_string(),
    }
}

/// Get localized view mode description
fn view_mode_description(mode: &ViewMode) -> String {
    match mode {
        ViewMode::Raw => t!("view_mode.raw_desc").to_string(),
        ViewMode::Rendered => t!("view_mode.rendered_desc").to_string(),
        ViewMode::Split => t!("view_mode.split_desc").to_string(),
    }
}

/// Get localized shortcut command name
fn shortcut_command_name(cmd: &ShortcutCommand) -> String {
    match cmd {
        // File operations
        ShortcutCommand::Save => t!("shortcuts.commands.save").to_string(),
        ShortcutCommand::SaveAs => t!("shortcuts.commands.save_as").to_string(),
        ShortcutCommand::Open => t!("shortcuts.commands.open").to_string(),
        ShortcutCommand::New => t!("shortcuts.commands.new").to_string(),
        ShortcutCommand::NewTab => t!("shortcuts.commands.new_tab").to_string(),
        ShortcutCommand::CloseTab => t!("shortcuts.commands.close_tab").to_string(),
        // Navigation
        ShortcutCommand::NextTab => t!("shortcuts.commands.next_tab").to_string(),
        ShortcutCommand::PrevTab => t!("shortcuts.commands.prev_tab").to_string(),
        ShortcutCommand::GoToLine => t!("shortcuts.commands.go_to_line").to_string(),
        ShortcutCommand::QuickOpen => t!("shortcuts.commands.quick_open").to_string(),
        // View
        ShortcutCommand::ToggleViewMode => t!("shortcuts.commands.toggle_view_mode").to_string(),
        ShortcutCommand::CycleTheme => t!("shortcuts.commands.cycle_theme").to_string(),
        ShortcutCommand::ToggleZenMode => t!("shortcuts.commands.toggle_zen_mode").to_string(),
        ShortcutCommand::ToggleFullscreen => t!("shortcuts.commands.toggle_fullscreen").to_string(),
        ShortcutCommand::ToggleOutline => t!("shortcuts.commands.toggle_outline").to_string(),
        ShortcutCommand::ToggleFileTree => t!("shortcuts.commands.toggle_file_tree").to_string(),
        ShortcutCommand::TogglePipeline => t!("shortcuts.commands.toggle_pipeline").to_string(),
        // Edit
        ShortcutCommand::Undo => t!("shortcuts.commands.undo").to_string(),
        ShortcutCommand::Redo => t!("shortcuts.commands.redo").to_string(),
        ShortcutCommand::DeleteLine => t!("shortcuts.commands.delete_line").to_string(),
        ShortcutCommand::DuplicateLine => t!("shortcuts.commands.duplicate_line").to_string(),
        ShortcutCommand::MoveLineUp => t!("shortcuts.commands.move_line_up").to_string(),
        ShortcutCommand::MoveLineDown => t!("shortcuts.commands.move_line_down").to_string(),
        ShortcutCommand::SelectNextOccurrence => {
            t!("shortcuts.commands.select_next_occurrence").to_string()
        }
        // Search
        ShortcutCommand::Find => t!("shortcuts.commands.find").to_string(),
        ShortcutCommand::FindReplace => t!("shortcuts.commands.find_replace").to_string(),
        ShortcutCommand::FindNext => t!("shortcuts.commands.find_next").to_string(),
        ShortcutCommand::FindPrev => t!("shortcuts.commands.find_prev").to_string(),
        ShortcutCommand::SearchInFiles => t!("shortcuts.commands.search_in_files").to_string(),
        // Formatting
        ShortcutCommand::FormatBold => t!("shortcuts.commands.bold").to_string(),
        ShortcutCommand::FormatItalic => t!("shortcuts.commands.italic").to_string(),
        ShortcutCommand::FormatInlineCode => t!("shortcuts.commands.inline_code").to_string(),
        ShortcutCommand::FormatCodeBlock => t!("shortcuts.commands.code_block").to_string(),
        ShortcutCommand::FormatLink => t!("shortcuts.commands.link").to_string(),
        ShortcutCommand::FormatImage => t!("shortcuts.commands.image").to_string(),
        ShortcutCommand::FormatBlockquote => t!("shortcuts.commands.blockquote").to_string(),
        ShortcutCommand::FormatBulletList => t!("shortcuts.commands.bullet_list").to_string(),
        ShortcutCommand::FormatNumberedList => t!("shortcuts.commands.numbered_list").to_string(),
        ShortcutCommand::FormatHeading1 => t!("shortcuts.commands.heading_1").to_string(),
        ShortcutCommand::FormatHeading2 => t!("shortcuts.commands.heading_2").to_string(),
        ShortcutCommand::FormatHeading3 => t!("shortcuts.commands.heading_3").to_string(),
        ShortcutCommand::FormatHeading4 => t!("shortcuts.commands.heading_4").to_string(),
        ShortcutCommand::FormatHeading5 => t!("shortcuts.commands.heading_5").to_string(),
        ShortcutCommand::FormatHeading6 => t!("shortcuts.commands.heading_6").to_string(),
        // Folding
        ShortcutCommand::FoldAll => t!("shortcuts.commands.fold_all").to_string(),
        ShortcutCommand::UnfoldAll => t!("shortcuts.commands.unfold_all").to_string(),
        ShortcutCommand::ToggleFoldAtCursor => t!("shortcuts.commands.toggle_fold").to_string(),
        // Other
        ShortcutCommand::OpenSettings => t!("shortcuts.commands.open_settings").to_string(),
        ShortcutCommand::OpenAbout => t!("shortcuts.commands.open_about").to_string(),
        ShortcutCommand::ExportHtml => t!("shortcuts.commands.export_html").to_string(),
        ShortcutCommand::ExportPdf => t!("shortcuts.commands.export_pdf").to_string(),
        ShortcutCommand::PrintPreview => t!("shortcuts.commands.print_preview").to_string(),
        ShortcutCommand::InsertToc => t!("shortcuts.commands.insert_toc").to_string(),
        ShortcutCommand::ToggleTerminal => cmd.display_name().to_string(),
        ShortcutCommand::ToggleProductivityHub => cmd.display_name().to_string(),
        ShortcutCommand::ToggleFrontmatter => "Toggle Frontmatter Panel".to_string(),
        ShortcutCommand::ZoomIn => "Zoom In".to_string(),
        ShortcutCommand::ZoomOut => "Zoom Out".to_string(),
        ShortcutCommand::ResetZoom => "Reset Zoom".to_string(),
        ShortcutCommand::CommandPalette => "Command Palette".to_string(),
        ShortcutCommand::OpenWorkspace => "Open Workspace".to_string(),
        ShortcutCommand::CloseWorkspace => "Close Workspace".to_string(),
    }
}

/// Settings panel sections for navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsSection {
    #[default]
    Appearance,
    Editor,
    Files,
    Keyboard,
    Terminal,
    About,
}

impl SettingsSection {
    /// Get the display label for the section.
    pub fn label(&self) -> String {
        match self {
            SettingsSection::Appearance => t!("settings.appearance.title"),
            SettingsSection::Editor => t!("settings.editor.title"),
            SettingsSection::Files => t!("settings.files.title"),
            SettingsSection::Keyboard => t!("settings.keyboard.title"),
            SettingsSection::Terminal => t!("settings.terminal.title"),
            SettingsSection::About => t!("settings.about.title"),
        }
        .to_string()
    }

    /// Get the icon for the section.
    pub fn icon(&self) -> &'static str {
        use crate::ui::phosphor_icons::{
            FILES, INFO, KEYBOARD, NOTE_PENCIL, PALETTE, TERMINAL_WINDOW,
        };
        match self {
            SettingsSection::Appearance => PALETTE,
            SettingsSection::Editor => NOTE_PENCIL,
            SettingsSection::Files => FILES,
            SettingsSection::Keyboard => KEYBOARD,
            SettingsSection::Terminal => TERMINAL_WINDOW,
            SettingsSection::About => INFO,
        }
    }
}

const SETTINGS_SECTIONS: [SettingsSection; 6] = [
    SettingsSection::Appearance,
    SettingsSection::Editor,
    SettingsSection::Files,
    SettingsSection::Keyboard,
    SettingsSection::Terminal,
    SettingsSection::About,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingId {
    Theme,
    SystemTitleBar,
    AccentColor,
    Language,
    SyntaxTheme,
    FontFamily,
    RenderedFont,
    FontSize,
    WordWrap,
    MiddleClickPaste,
    TabSize,
    UseSpaces,
    LineNumbers,
    Minimap,
    AutoSave,
    BubbleToolbar,
    RecentFiles,
    TerminalFontSize,
    TerminalFontFamily,
    TerminalTheme,
    Keyboard,
    About,
}

struct SettingSearchEntry {
    id: SettingId,
    label_key: &'static str,
    keywords: &'static str,
    section: SettingsSection,
}

const SETTING_SEARCH_INDEX: &[SettingSearchEntry] = &[
    SettingSearchEntry {
        id: SettingId::Theme,
        label_key: "settings.appearance.theme",
        keywords: "theme dark light 主题 外观",
        section: SettingsSection::Appearance,
    },
    SettingSearchEntry {
        id: SettingId::SystemTitleBar,
        label_key: "settings.appearance.system_title_bar",
        keywords: "system title bar native decorations 系统标题栏",
        section: SettingsSection::Appearance,
    },
    SettingSearchEntry {
        id: SettingId::AccentColor,
        label_key: "settings.appearance.accent_color",
        keywords: "accent color 主题色",
        section: SettingsSection::Appearance,
    },
    SettingSearchEntry {
        id: SettingId::Language,
        label_key: "settings.appearance.language",
        keywords: "language locale 语言",
        section: SettingsSection::Appearance,
    },
    SettingSearchEntry {
        id: SettingId::SyntaxTheme,
        label_key: "settings.appearance.syntax_theme",
        keywords: "syntax highlight 语法高亮",
        section: SettingsSection::Appearance,
    },
    SettingSearchEntry {
        id: SettingId::FontFamily,
        label_key: "settings.editor.font_family",
        keywords: "font family 字体",
        section: SettingsSection::Editor,
    },
    SettingSearchEntry {
        id: SettingId::RenderedFont,
        label_key: "settings.editor.rendered_font",
        keywords: "font rendered preview 字体 渲染",
        section: SettingsSection::Editor,
    },
    SettingSearchEntry {
        id: SettingId::FontSize,
        label_key: "settings.editor.font_size",
        keywords: "font size zoom 字号 缩放",
        section: SettingsSection::Editor,
    },
    SettingSearchEntry {
        id: SettingId::WordWrap,
        label_key: "settings.editor.word_wrap",
        keywords: "word wrap 自动换行",
        section: SettingsSection::Editor,
    },
    SettingSearchEntry {
        id: SettingId::MiddleClickPaste,
        label_key: "settings.editor.linux_middle_click_paste",
        keywords: "middle click primary selection 中键 主选区",
        section: SettingsSection::Editor,
    },
    SettingSearchEntry {
        id: SettingId::TabSize,
        label_key: "settings.editor.tab_size",
        keywords: "tab indent 缩进 制表符",
        section: SettingsSection::Editor,
    },
    SettingSearchEntry {
        id: SettingId::UseSpaces,
        label_key: "settings.editor.use_spaces",
        keywords: "spaces indent 空格",
        section: SettingsSection::Editor,
    },
    SettingSearchEntry {
        id: SettingId::LineNumbers,
        label_key: "settings.editor.show_line_numbers",
        keywords: "line numbers 行号",
        section: SettingsSection::Editor,
    },
    SettingSearchEntry {
        id: SettingId::Minimap,
        label_key: "settings.editor.show_minimap",
        keywords: "minimap 小地图",
        section: SettingsSection::Editor,
    },
    SettingSearchEntry {
        id: SettingId::AutoSave,
        label_key: "settings.editor.enable_auto_save",
        keywords: "auto save 自动保存",
        section: SettingsSection::Editor,
    },
    SettingSearchEntry {
        id: SettingId::BubbleToolbar,
        label_key: "settings.editor.bubble_toolbar",
        keywords: "toolbar selection 工具栏",
        section: SettingsSection::Editor,
    },
    SettingSearchEntry {
        id: SettingId::RecentFiles,
        label_key: "settings.files.recent_files",
        keywords: "recent files 最近文件",
        section: SettingsSection::Files,
    },
    SettingSearchEntry {
        id: SettingId::TerminalFontSize,
        label_key: "settings.terminal.font_size",
        keywords: "terminal font 终端 字体",
        section: SettingsSection::Terminal,
    },
    SettingSearchEntry {
        id: SettingId::TerminalFontFamily,
        label_key: "settings.terminal.font_family",
        keywords: "terminal font family 终端字体",
        section: SettingsSection::Terminal,
    },
    SettingSearchEntry {
        id: SettingId::TerminalTheme,
        label_key: "settings.terminal.theme",
        keywords: "terminal theme 终端主题",
        section: SettingsSection::Terminal,
    },
    SettingSearchEntry {
        id: SettingId::Keyboard,
        label_key: "settings.keyboard.title",
        keywords: "shortcut keybinding 快捷键",
        section: SettingsSection::Keyboard,
    },
    SettingSearchEntry {
        id: SettingId::About,
        label_key: "settings.about.title",
        keywords: "about version update 版本 更新",
        section: SettingsSection::About,
    },
];

fn setting_matches_query(entry: &SettingSearchEntry, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    t!(entry.label_key).to_lowercase().contains(query)
        || entry.keywords.contains(query)
        || entry.section.label().to_lowercase().contains(query)
}

/// Result of showing the settings panel.
#[derive(Debug, Clone, Default)]
pub struct SettingsPanelOutput {
    /// Whether settings were modified.
    pub changed: bool,
    /// Whether a reset to defaults was requested.
    pub reset_requested: bool,
}

/// State for capturing a new key binding.
#[derive(Debug, Clone)]
pub struct KeyCaptureState {
    /// Which command is being rebound
    pub command: ShortcutCommand,
    /// Captured modifiers so far
    pub modifiers: KeyModifiers,
    /// Captured key (if any)
    pub key: Option<KeyCode>,
}

/// Settings panel state and rendering.
#[derive(Debug)]
pub struct SettingsPanel {
    /// Currently active settings section.
    active_section: SettingsSection,
    /// State for capturing a new key binding (None if not capturing)
    key_capture: Option<KeyCaptureState>,
    /// Search text for the whole settings panel
    search: String,
    /// Filter text for keyboard shortcuts search
    keyboard_filter: String,
    /// Conflict warning message (if any)
    conflict_warning: Option<(ShortcutCommand, String)>,
    /// Cached monitor info
    cached_monitor_info: Option<Vec<MonitorInfo>>,
    /// Cached sorted syntect theme list `(theme_name, display_name)`
    cached_syntax_themes: Option<Vec<(String, String)>>,
    /// Cached `detect_servers_for_workspace` result keyed by workspace root
    cached_detected_servers: Option<(Option<std::path::PathBuf>, Vec<String>)>,
    /// Current update check state
    update_state: UpdateState,
    /// Receiver for background update check result
    update_check_rx: Option<mpsc::Receiver<UpdateCheckResult>>,
}

impl Default for SettingsPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsPanel {
    /// Create a new settings panel instance.
    pub fn new() -> Self {
        Self {
            active_section: SettingsSection::default(),
            key_capture: None,
            search: String::new(),
            keyboard_filter: String::new(),
            conflict_warning: None,
            cached_monitor_info: None,
            cached_syntax_themes: None,
            cached_detected_servers: None,
            update_state: UpdateState::default(),
            update_check_rx: None,
        }
    }

    /// Render the settings panel inline within a tab (not as a modal window).
    ///
    /// This is used when settings are displayed as a special tab in the main
    /// editor area, giving more screen real estate than the modal version.
    pub fn show_inline(
        &mut self,
        ui: &mut Ui,
        settings: &mut Settings,
        is_dark: bool,
        workspace_root: Option<&std::path::Path>,
    ) -> SettingsPanelOutput {
        let mut output = SettingsPanelOutput::default();

        let available = ui.available_size();
        let sidebar_width = 160.0;

        ui.horizontal(|ui| {
            // Left side: Section tabs
            ui.vertical(|ui| {
                ui.set_min_width(sidebar_width);
                ui.set_max_width(sidebar_width);
                ui.set_min_height(available.y - 50.0);

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(phosphor_rich_text(GEAR, 16.0));
                    ui.label(RichText::new(t!("settings.title")).size(18.0).strong());
                });
                ui.add_space(12.0);

                let search_id = ui.make_persistent_id("settings_search");
                if ui.input(|input| input.modifiers.command && input.key_pressed(egui::Key::F)) {
                    ui.memory_mut(|memory| memory.request_focus(search_id));
                }
                let search_response = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .id(search_id)
                        .hint_text(t!("settings.search_hint"))
                        .desired_width(sidebar_width - 16.0),
                );
                if search_response.has_focus()
                    && ui.input(|input| input.key_pressed(egui::Key::Escape))
                {
                    self.search.clear();
                }
                ui.add_space(6.0);

                if self.search.trim().is_empty() {
                    for section in SETTINGS_SECTIONS {
                        let selected = self.active_section == section;
                        let text = format!("{} {}", section.icon(), section.label());

                        let btn = ui.add_sized(
                            [sidebar_width - 16.0, 32.0],
                            egui::Button::selectable(selected, RichText::new(text).size(14.0)),
                        );

                        if btn.clicked() {
                            self.active_section = section;
                            if section != SettingsSection::Keyboard {
                                self.key_capture = None;
                                self.conflict_warning = None;
                            }
                        }
                    }
                } else {
                    let query = self.search.trim().to_lowercase();
                    let mut matches = 0usize;
                    egui::ScrollArea::vertical()
                        .max_height(available.y - 180.0)
                        .show(ui, |ui| {
                            for entry in SETTING_SEARCH_INDEX {
                                if !setting_matches_query(entry, &query) {
                                    continue;
                                }
                                matches += 1;
                                if ui
                                    .add_sized(
                                        [sidebar_width - 16.0, 28.0],
                                        egui::Button::new(
                                            RichText::new(t!(entry.label_key).to_string())
                                                .size(12.0),
                                        ),
                                    )
                                    .on_hover_text(entry.section.label())
                                    .clicked()
                                {
                                    self.active_section = entry.section;
                                    self.search.clear();
                                }
                            }
                        });
                    if matches == 0 {
                        ui.label(
                            RichText::new(t!("settings.search_no_results").to_string())
                                .size(11.0)
                                .italics(),
                        );
                    }
                }

                // Reset button at the bottom of sidebar
                ui.add_space(16.0);
                ui.separator();
                ui.add_space(8.0);
                if ui
                    .add_sized(
                        [sidebar_width - 16.0, 28.0],
                        egui::Button::new(format!(
                            "{} {}",
                            ARROWS_COUNTER_CLOCKWISE,
                            t!("settings.reset_all")
                        )),
                    )
                    .on_hover_text(t!("settings.reset_tooltip"))
                    .clicked()
                {
                    output.reset_requested = true;
                }
            });

            ui.separator();

            // Right side: Section content (fills remaining space)
            ui.vertical(|ui| {
                let content_width = (available.x - sidebar_width - 24.0).max(300.0);
                ui.set_min_width(content_width);

                let searching = !self.search.trim().is_empty();
                let scroll_id = if searching {
                    "settings_search_results".to_string()
                } else {
                    format!("settings_inline_scroll_{:?}", self.active_section)
                };
                egui::ScrollArea::vertical()
                    .id_salt(scroll_id)
                    .show(ui, |ui| {
                        ui.set_min_width(content_width - 16.0);
                        ui.add_space(8.0);

                        if searching {
                            let query = self.search.trim().to_lowercase();
                            let mut any = false;
                            for entry in SETTING_SEARCH_INDEX {
                                if !setting_matches_query(entry, &query) {
                                    continue;
                                }
                                any = true;
                                if self.render_filtered_setting(ui, settings, entry, is_dark) {
                                    output.changed = true;
                                }
                                ui.separator();
                            }
                            // Keyboard shortcuts answer the same search box.
                            for cmd in ShortcutCommand::all() {
                                let name = shortcut_command_name(cmd);
                                let binding =
                                    settings.keyboard_shortcuts.get(*cmd).display_string();
                                let haystack =
                                    format!("{} {}", name.to_lowercase(), binding.to_lowercase());
                                if !haystack.contains(&query) {
                                    continue;
                                }
                                any = true;
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(name).size(12.0));
                                    ui.add_space(8.0);
                                    ui.label(RichText::new(binding).monospace().size(12.0).weak());
                                });
                                ui.separator();
                            }
                            if !any {
                                ui.label(
                                    RichText::new(t!("settings.search_no_results").to_string())
                                        .italics(),
                                );
                            }
                        } else {
                            match self.active_section {
                                SettingsSection::Appearance => {
                                    if self.show_appearance_section(ui, settings, is_dark) {
                                        output.changed = true;
                                    }
                                }
                                SettingsSection::Editor => {
                                    if self.show_editor_section(ui, settings, workspace_root) {
                                        output.changed = true;
                                    }
                                }
                                SettingsSection::Files => {
                                    if self.show_files_section(ui, settings) {
                                        output.changed = true;
                                    }
                                }
                                SettingsSection::Keyboard => {
                                    if self.show_keyboard_section(ui, settings) {
                                        output.changed = true;
                                    }
                                }
                                SettingsSection::Terminal => {
                                    if self.show_terminal_section(ui, settings) {
                                        output.changed = true;
                                    }
                                }
                                SettingsSection::About => {
                                    let ctx = ui.ctx().clone();
                                    self.show_about_section(ui, &ctx);
                                }
                            }
                        }
                    });
            });
        });

        output
    }

    /// Render one settings row in the filtered search results.
    fn render_filtered_setting(
        &mut self,
        ui: &mut Ui,
        settings: &mut Settings,
        entry: &SettingSearchEntry,
        _is_dark: bool,
    ) -> bool {
        let mut changed = false;
        ui.label(RichText::new(t!(entry.label_key)).strong());
        ui.add_space(4.0);

        match entry.id {
            SettingId::SystemTitleBar => {
                let supported = cfg!(target_os = "linux");
                let response = ui.add_enabled(
                    supported,
                    egui::Checkbox::new(
                        &mut settings.use_system_title_bar,
                        t!("settings.appearance.system_title_bar"),
                    ),
                );
                changed |= response.changed();
                response.on_hover_text(if supported {
                    t!("settings.appearance.system_title_bar_restart")
                } else {
                    t!("settings.appearance.system_title_bar_unsupported")
                });
            }
            SettingId::Theme => {
                ui.horizontal_wrapped(|ui| {
                    for (theme, key) in [
                        (Theme::Light, "settings.general.theme_light"),
                        (Theme::Dark, "settings.general.theme_dark"),
                        (Theme::System, "settings.general.theme_system"),
                        (
                            Theme::DuskfoxBlurred,
                            "settings.general.theme_duskfox_blurred",
                        ),
                    ] {
                        if ui
                            .selectable_value(&mut settings.theme, theme, t!(key))
                            .changed()
                        {
                            changed = true;
                        }
                    }
                });
            }
            SettingId::AccentColor => {
                let mut color = egui::Color32::from_rgb(
                    settings.accent_color[0],
                    settings.accent_color[1],
                    settings.accent_color[2],
                );
                if ui.color_edit_button_srgba(&mut color).changed() {
                    settings.accent_color = [color.r(), color.g(), color.b()];
                    changed = true;
                }
            }
            SettingId::Language => {
                egui::ComboBox::from_id_salt("filtered_language")
                    .selected_text(settings.language.selector_display_name())
                    .show_ui(ui, |ui| {
                        for language in Language::all() {
                            if ui
                                .selectable_value(
                                    &mut settings.language,
                                    *language,
                                    language.selector_display_name(),
                                )
                                .changed()
                            {
                                settings.language_explicit = true;
                                set_locale(settings.language.locale_code());
                                changed = true;
                            }
                        }
                    });
            }
            SettingId::SyntaxTheme => {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut settings.syntax_theme)
                            .hint_text(t!("settings.appearance.syntax_theme_auto")),
                    )
                    .changed();
            }
            SettingId::FontFamily => {
                egui::ComboBox::from_id_salt("filtered_font_family")
                    .selected_text(settings.font_family.display_name())
                    .show_ui(ui, |ui| {
                        for font in EditorFont::builtin_fonts() {
                            if ui
                                .selectable_value(
                                    &mut settings.font_family,
                                    font.clone(),
                                    font.display_name(),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                        }
                    });
            }
            SettingId::RenderedFont => {
                let mut same = settings.rendered_font_family.is_none();
                if ui
                    .checkbox(&mut same, t!("settings.editor.rendered_font_same"))
                    .changed()
                {
                    settings.rendered_font_family = if same {
                        None
                    } else {
                        Some(settings.font_family.clone())
                    };
                    changed = true;
                }
                if let Some(font) = settings.rendered_font_family.as_mut() {
                    egui::ComboBox::from_id_salt("filtered_rendered_font")
                        .selected_text(font.display_name())
                        .show_ui(ui, |ui| {
                            for option in EditorFont::builtin_fonts() {
                                if ui
                                    .selectable_label(*font == *option, option.display_name())
                                    .clicked()
                                {
                                    *font = option.clone();
                                    changed = true;
                                }
                            }
                            if ui
                                .selectable_label(
                                    font.is_custom(),
                                    t!("settings.editor.custom_font"),
                                )
                                .clicked()
                            {
                                *font = EditorFont::Custom(String::new());
                                changed = true;
                            }
                        });

                    if let EditorFont::Custom(name) = font {
                        let current = name.clone();
                        let system_fonts = fonts::list_system_fonts();
                        egui::ComboBox::from_id_salt("filtered_rendered_custom_font")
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
                                                changed = true;
                                            }
                                        }
                                    });
                            });
                    }
                }
            }
            SettingId::FontSize => {
                changed |= ui
                    .add(
                        egui::Slider::new(
                            &mut settings.font_size,
                            Settings::MIN_FONT_SIZE..=Settings::MAX_FONT_SIZE,
                        )
                        .suffix("px"),
                    )
                    .changed();
            }
            SettingId::WordWrap => {
                changed |= ui
                    .checkbox(&mut settings.word_wrap, t!("settings.editor.word_wrap"))
                    .changed();
            }
            SettingId::MiddleClickPaste => {
                changed |= ui
                    .checkbox(
                        &mut settings.linux_middle_click_paste,
                        t!("settings.editor.linux_middle_click_paste"),
                    )
                    .changed();
            }
            SettingId::TabSize => {
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut settings.tab_size)
                            .range(Settings::MIN_TAB_SIZE..=Settings::MAX_TAB_SIZE),
                    )
                    .changed();
            }
            SettingId::UseSpaces => {
                changed |= ui
                    .checkbox(&mut settings.use_spaces, t!("settings.editor.use_spaces"))
                    .changed();
            }
            SettingId::LineNumbers => {
                changed |= ui
                    .checkbox(
                        &mut settings.show_line_numbers,
                        t!("settings.editor.show_line_numbers"),
                    )
                    .changed();
            }
            SettingId::Minimap => {
                changed |= ui
                    .checkbox(
                        &mut settings.minimap_enabled,
                        t!("settings.editor.show_minimap"),
                    )
                    .changed();
            }
            SettingId::AutoSave => {
                changed |= ui
                    .checkbox(
                        &mut settings.auto_save_enabled_default,
                        t!("settings.editor.enable_auto_save"),
                    )
                    .changed();
            }
            SettingId::BubbleToolbar => {
                changed |= ui
                    .checkbox(
                        &mut settings.bubble_toolbar,
                        t!("settings.editor.bubble_toolbar"),
                    )
                    .changed();
            }
            SettingId::RecentFiles => {
                changed |= ui
                    .add(egui::DragValue::new(&mut settings.max_recent_files).range(0..=50))
                    .changed();
            }
            SettingId::TerminalFontFamily => {
                let selected = settings
                    .terminal_font_family
                    .clone()
                    .unwrap_or_else(|| t!("settings.terminal.font_default").to_string());
                let system_fonts = fonts::list_system_fonts();
                egui::ComboBox::from_id_salt("filtered_terminal_font_family")
                    .selected_text(selected)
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
            }
            SettingId::TerminalFontSize => {
                changed |= ui
                    .add(
                        egui::Slider::new(&mut settings.terminal_font_size, 10.0..=32.0)
                            .suffix("px"),
                    )
                    .changed();
            }
            SettingId::TerminalTheme => {
                changed |= ui
                    .add(egui::TextEdit::singleline(
                        &mut settings.terminal_theme_name,
                    ))
                    .changed();
            }
            SettingId::Keyboard | SettingId::About => {
                if ui.button(t!("settings.open_section").to_string()).clicked() {
                    self.active_section = entry.section;
                    self.search.clear();
                }
            }
        }

        ui.add_space(8.0);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_settings_panel_new() {
        let panel = SettingsPanel::new();
        assert_eq!(panel.active_section, SettingsSection::Appearance);
    }

    #[test]
    fn test_settings_panel_default() {
        let panel = SettingsPanel::default();
        assert_eq!(panel.active_section, SettingsSection::Appearance);
    }

    #[test]
    fn test_settings_section_label() {
        assert_eq!(SettingsSection::Appearance.label(), "Appearance");
        assert_eq!(SettingsSection::Editor.label(), "Editor");
        assert_eq!(SettingsSection::Files.label(), "Files");
        assert_eq!(SettingsSection::Terminal.label(), "Terminal");
        assert_eq!(SettingsSection::About.label(), "About");
    }

    #[test]
    fn test_settings_section_icon() {
        assert_eq!(
            SettingsSection::Appearance.icon(),
            crate::ui::phosphor_icons::PALETTE
        );
        assert_eq!(
            SettingsSection::Editor.icon(),
            crate::ui::phosphor_icons::NOTE_PENCIL
        );
        assert_eq!(
            SettingsSection::Files.icon(),
            crate::ui::phosphor_icons::FILES
        );
        assert_eq!(
            SettingsSection::Terminal.icon(),
            crate::ui::phosphor_icons::TERMINAL_WINDOW
        );
        assert_eq!(
            SettingsSection::About.icon(),
            crate::ui::phosphor_icons::INFO
        );
    }

    #[test]
    fn test_settings_section_default() {
        let section = SettingsSection::default();
        assert_eq!(section, SettingsSection::Appearance);
    }

    #[test]
    fn test_settings_panel_output_default() {
        let output = SettingsPanelOutput::default();
        assert!(!output.changed);
        assert!(!output.reset_requested);
    }

    fn filtered_ids(query: &str) -> Vec<SettingId> {
        let query = query.to_lowercase();
        SETTING_SEARCH_INDEX
            .iter()
            .filter(|entry| setting_matches_query(entry, &query))
            .map(|entry| entry.id)
            .collect()
    }

    #[test]
    fn test_setting_search_matches_keywords() {
        assert!(filtered_ids("zoom").contains(&SettingId::FontSize));
        assert!(filtered_ids("minimap").contains(&SettingId::Minimap));
        assert!(filtered_ids("language").contains(&SettingId::Language));
        assert!(filtered_ids("缩进").contains(&SettingId::TabSize));
    }

    #[test]
    fn test_setting_search_returns_all_matches_and_empty_result() {
        let matches = filtered_ids("font");
        assert!(matches.contains(&SettingId::FontFamily));
        assert!(matches.contains(&SettingId::FontSize));
        assert!(matches.contains(&SettingId::RenderedFont));
        assert!(filtered_ids("no-such-setting").is_empty());
    }
}
