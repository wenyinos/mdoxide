//! Editable code block widget, syntax highlighting, and code execution output panel.

use super::WidgetColors;
use crate::config::Theme;
use crate::markdown::ansi_render;
use crate::markdown::code_execution::{
    self as code_exec_mod, CodeExecutionUi, RunHandle, RunStatus,
};
use crate::terminal::TerminalTheme;
use crate::ui::phosphor_icons::{phosphor_rich_text, ARROWS_CLOCKWISE, CHECK, PLAY, STOP, X};
use eframe::egui::{self, FontId, RichText, TextEdit, Ui};
use rust_i18n::t;
use std::time::Duration;

// ─────────────────────────────────────────────────────────────────────────────
// Editable Code Block Widget
// ─────────────────────────────────────────────────────────────────────────────

/// Supported programming languages for code block syntax highlighting.
/// These match syntect's supported languages and common markdown code fence identifiers.
pub const SUPPORTED_LANGUAGES: &[&str] = &[
    "", // Plain text (no highlighting)
    "rust",
    "python",
    "javascript",
    "typescript",
    "jsx",
    "tsx",
    "go",
    "java",
    "c",
    "cpp",
    "csharp",
    "html",
    "css",
    "scss",
    "json",
    "yaml",
    "toml",
    "markdown",
    "bash",
    "powershell",
    "sql",
    "ruby",
    "php",
    "swift",
    "kotlin",
    "scala",
    "lua",
    "perl",
    "r",
    "haskell",
    "elixir",
    "clojure",
    "xml",
    "graphql",
    "dockerfile",
    "makefile",
    "diff",
];

/// Get the display name for a language code.
pub fn language_display_name(lang: &str) -> &str {
    match lang {
        "" => "Plain Text",
        "rust" => "Rust",
        "python" => "Python",
        "javascript" | "js" => "JavaScript",
        "typescript" | "ts" => "TypeScript",
        "jsx" => "JSX",
        "tsx" => "TSX",
        "go" => "Go",
        "java" => "Java",
        "c" => "C",
        "cpp" | "c++" => "C++",
        "csharp" | "cs" | "c#" => "C#",
        "html" => "HTML",
        "css" => "CSS",
        "scss" => "SCSS",
        "json" => "JSON",
        "yaml" | "yml" => "YAML",
        "toml" => "TOML",
        "markdown" | "md" => "Markdown",
        "bash" | "sh" | "shell" => "Bash",
        "powershell" | "ps1" => "PowerShell",
        "sql" => "SQL",
        "ruby" | "rb" => "Ruby",
        "php" => "PHP",
        "swift" => "Swift",
        "kotlin" | "kt" => "Kotlin",
        "scala" => "Scala",
        "lua" => "Lua",
        "perl" | "pl" => "Perl",
        "r" => "R",
        "haskell" | "hs" => "Haskell",
        "elixir" | "ex" => "Elixir",
        "clojure" | "clj" => "Clojure",
        "xml" => "XML",
        "graphql" | "gql" => "GraphQL",
        "dockerfile" | "docker" => "Dockerfile",
        "makefile" | "make" => "Makefile",
        "diff" | "patch" => "Diff",
        other => other,
    }
}

/// Normalize a language string to a canonical form.
pub fn normalize_language(lang: &str) -> &'static str {
    let lower = lang.to_lowercase();
    match lower.as_str() {
        "" => "",
        "rust" | "rs" => "rust",
        "python" | "py" => "python",
        "javascript" | "js" => "javascript",
        "typescript" | "ts" => "typescript",
        "jsx" => "jsx",
        "tsx" => "tsx",
        "go" | "golang" => "go",
        "java" => "java",
        "c" => "c",
        "cpp" | "c++" | "cxx" => "cpp",
        "csharp" | "cs" | "c#" => "csharp",
        "html" | "htm" => "html",
        "css" => "css",
        "scss" => "scss",
        "json" => "json",
        "yaml" | "yml" => "yaml",
        "toml" => "toml",
        "markdown" | "md" => "markdown",
        "bash" | "sh" | "shell" | "zsh" => "bash",
        "powershell" | "ps1" => "powershell",
        "sql" => "sql",
        "ruby" | "rb" => "ruby",
        "php" => "php",
        "swift" => "swift",
        "kotlin" | "kt" => "kotlin",
        "scala" => "scala",
        "lua" => "lua",
        "perl" | "pl" => "perl",
        "r" => "r",
        "haskell" | "hs" => "haskell",
        "elixir" | "ex" => "elixir",
        "clojure" | "clj" => "clojure",
        "xml" => "xml",
        "graphql" | "gql" => "graphql",
        "dockerfile" | "docker" => "dockerfile",
        "makefile" | "make" => "makefile",
        "diff" | "patch" => "diff",
        _ => "", // Unknown language falls back to plain text
    }
}

/// Data for an editable code block.
#[derive(Debug, Clone)]
pub struct CodeBlockData {
    /// The code content
    pub code: String,
    /// The programming language identifier
    pub language: String,
    /// Whether the code block is currently in edit mode
    pub is_editing: bool,
    /// Original language (to detect changes)
    original_language: String,
    /// Original code (to detect changes)
    original_code: String,
}

impl CodeBlockData {
    /// Create a new code block with the given content and language.
    pub fn new(code: impl Into<String>, language: impl Into<String>) -> Self {
        let code = code.into();
        let language = language.into();
        Self {
            original_code: code.clone(),
            original_language: language.clone(),
            code,
            language,
            is_editing: false,
        }
    }

    /// Check if the code block has been modified.
    pub fn is_modified(&self) -> bool {
        self.code != self.original_code || self.language != self.original_language
    }

    /// Reset the original values to match current values (after saving).
    pub fn mark_saved(&mut self) {
        self.original_code = self.code.clone();
        self.original_language = self.language.clone();
    }

    /// Generate the markdown for this code block.
    pub fn to_markdown(&self) -> String {
        if self.language.is_empty() {
            format!("```\n{}\n```", self.code)
        } else {
            format!("```{}\n{}\n```", self.language, self.code)
        }
    }
}

fn truncate_run_output(s: &str, max_chars: usize) -> String {
    let t = s.trim_end();
    let count = t.chars().count();
    if count <= max_chars {
        return t.to_string();
    }
    t.chars().take(max_chars).collect::<String>() + "…"
}

/// Output from the EditableCodeBlock widget.
#[derive(Debug, Clone)]
pub struct CodeBlockOutput {
    /// Whether the content or language was modified
    pub changed: bool,
    /// Whether the language was specifically changed
    pub language_changed: bool,
    /// The new markdown representation
    pub markdown: String,
    /// The current code content
    pub code: String,
    /// The current language
    pub language: String,
    /// User requested inserting the captured run output as a fenced block.
    /// Carries the plain-text body for the new ```output block.
    pub insert_output_below: Option<String>,
}

/// An editable code block widget with syntax highlighting and language selection.
///
/// This widget provides:
/// - View mode: Syntax-highlighted code with a Copy button
/// - Edit mode: Language dropdown + TextEdit for code editing
/// - Click to enter edit mode, blur to exit
/// - Automatic markdown synchronization
///
/// # Example
///
/// ```ignore
/// let mut data = CodeBlockData::new("fn main() {}", "rust");
///
/// let output = EditableCodeBlock::new(&mut data)
///     .font_size(14.0)
///     .dark_mode(true)
///     .show(ui);
///
/// if output.changed {
///     // output.markdown contains the updated code block
/// }
/// ```
pub struct EditableCodeBlock<'a> {
    /// The code block data
    data: &'a mut CodeBlockData,
    /// Font size for the code
    font_size: f32,
    /// Whether dark mode is active
    dark_mode: bool,
    /// Colors for styling
    colors: Option<WidgetColors>,
    /// Unique ID for this code block
    id: Option<egui::Id>,
    /// Optional owning tab ID for active process tracking.
    tab_id: Option<usize>,
    /// Stable key for storing RunHandle (independent of source_epoch).
    run_key: Option<egui::Id>,
}

impl<'a> EditableCodeBlock<'a> {
    /// Create a new editable code block widget.
    pub fn new(data: &'a mut CodeBlockData) -> Self {
        Self {
            data,
            font_size: 14.0,
            dark_mode: false,
            colors: None,
            id: None,
            tab_id: None,
            run_key: None,
        }
    }

    /// Set the owning tab ID for code execution lifecycle tracking.
    #[must_use]
    pub fn tab_id(mut self, tab_id: usize) -> Self {
        self.tab_id = Some(tab_id);
        self
    }

    /// Set a stable key for `RunHandle` persistence (detached from `source_epoch`).
    #[must_use]
    pub fn run_key(mut self, run_key: egui::Id) -> Self {
        self.run_key = Some(run_key);
        self
    }

    /// Set the font size.
    #[must_use]
    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = size;
        self
    }

    /// Set dark mode.
    #[must_use]
    pub fn dark_mode(mut self, dark: bool) -> Self {
        self.dark_mode = dark;
        self
    }

    /// Set the widget colors.
    #[must_use]
    pub fn colors(mut self, colors: WidgetColors) -> Self {
        self.colors = Some(colors);
        self
    }

    /// Set a custom ID for the code block.
    #[must_use]
    pub fn id(mut self, id: egui::Id) -> Self {
        self.id = Some(id);
        self
    }

    /// Show the code block widget and return the output.
    pub fn show(self, ui: &mut Ui) -> CodeBlockOutput {
        // Note: syntax highlighting uses `syntax::highlight_code_layout_job` directly.

        let colors = self
            .colors
            .unwrap_or_else(|| WidgetColors::resolved(ui, Theme::System));

        // Use the provided ID (required for uniqueness)
        let block_id = self.id.expect("EditableCodeBlock requires an explicit ID");

        let exec_ctx = ui
            .memory(|mem| {
                mem.data
                    .get_temp::<CodeExecutionUi>(code_exec_mod::code_execution_ctx_id())
            })
            .unwrap_or_else(CodeExecutionUi::disabled);

        // Per-block run handle (live state) and the toast-fallback flag for
        // when inline output is disabled in settings.
        let run_key = self.run_key.unwrap_or_else(|| block_id.with("run_handle"));
        let toast_emitted_key = run_key.with("run_toast_emitted");

        let run_handle: Option<RunHandle> =
            ui.memory(|mem| mem.data.get_temp::<RunHandle>(run_key));

        // Snapshot the live state once per frame for rendering.
        let run_snapshot: Option<RunSnapshot> = run_handle.as_ref().and_then(|h| {
            h.lock().ok().map(|s| RunSnapshot {
                status: s.status.clone(),
                stdout: s.stdout.clone(),
                stderr: s.stderr.clone(),
                output_rev: s.output_rev,
                elapsed: s.elapsed(),
                timeout_secs: s.timeout_secs,
                cancel_requested: s.cancel_requested(),
            })
        });

        // Toast fallback when inline output is disabled in settings.
        if !exec_ctx.show_inline_output {
            if let Some(ref snap) = run_snapshot {
                if !snap.status.is_running() {
                    let already = ui
                        .memory(|mem| mem.data.get_temp::<bool>(toast_emitted_key))
                        .unwrap_or(false);
                    if !already {
                        let msg = format_completion_toast(snap);
                        code_exec_mod::push_code_execution_toast(ui.ctx(), msg);
                        ui.memory_mut(|mem| mem.data.insert_temp(toast_emitted_key, true));
                    }
                }
            }
        }

        // Keep repainting while a run is in progress so streaming output and
        // elapsed time stay current.
        if run_snapshot.as_ref().is_some_and(|s| s.status.is_running()) {
            ui.ctx().request_repaint_after(Duration::from_millis(80));
        }

        let mut insert_output_below: Option<String> = None;
        let mut dismiss_run = false;
        let mut cancel_run = false;

        // Track changes
        let original_code = self.data.code.clone();
        let mut language_changed = false;

        // Styling based on dark mode
        let code_block_bg = if self.dark_mode {
            egui::Color32::from_rgb(35, 39, 46)
        } else {
            egui::Color32::from_rgb(233, 236, 239)
        };

        let border_color = if self.dark_mode {
            egui::Color32::from_rgb(55, 60, 68)
        } else {
            egui::Color32::from_rgb(195, 202, 210)
        };

        let code_text_color = if self.dark_mode {
            egui::Color32::from_rgb(200, 200, 150)
        } else {
            egui::Color32::from_rgb(80, 80, 80)
        };

        // Add some vertical spacing before code block
        ui.add_space(4.0);

        egui::Frame::new()
            .fill(code_block_bg)
            .stroke(egui::Stroke::new(1.0, border_color))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .corner_radius(6)
            .show(ui, |ui| {
                // Header row with language selector/label and buttons
                ui.horizontal(|ui| {
                    if self.data.is_editing {
                        // Language dropdown in edit mode - use unique ID
                        let current_display = language_display_name(&self.data.language);
                        egui::ComboBox::from_id_salt(block_id.with("lang"))
                            .selected_text(current_display)
                            .width(120.0)
                            .show_ui(ui, |ui| {
                                for &lang in SUPPORTED_LANGUAGES {
                                    let display = language_display_name(lang);
                                    if ui
                                        .selectable_label(self.data.language == lang, display)
                                        .clicked()
                                    {
                                        self.data.language = lang.to_string();
                                        language_changed = true;
                                    }
                                }
                            });
                    } else {
                        // Language label in view mode
                        let display = if self.data.language.is_empty() {
                            "Code"
                        } else {
                            language_display_name(&self.data.language)
                        };
                        ui.label(
                            RichText::new(display)
                                .color(colors.muted)
                                .font(FontId::monospace(self.font_size * 0.8))
                                .italics(),
                        );
                    }

                    // Push buttons to the right
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Copy button
                        if ui
                            .add(egui::Button::new(t!("common.copy").to_string()).small())
                            .on_hover_text(t!("widgets.code_block.copy_tooltip").to_string())
                            .clicked()
                        {
                            ui.ctx().copy_text(self.data.code.clone());
                            log::debug!("Code block copied to clipboard");
                        }

                        // Edit/Done button - ONLY way to toggle edit mode
                        let edit_text = if self.data.is_editing {
                            t!("widgets.code_block.done")
                        } else {
                            t!("widgets.code_block.edit")
                        };
                        if ui
                            .add(egui::Button::new(edit_text.to_string()).small())
                            .on_hover_text(if self.data.is_editing {
                                t!("widgets.code_block.finish_tooltip").to_string()
                            } else {
                                t!("widgets.code_block.edit_tooltip").to_string()
                            })
                            .clicked()
                        {
                            self.data.is_editing = !self.data.is_editing;
                        }

                        if code_exec_mod::run_button_visible(&exec_ctx, &self.data.language) {
                            let is_running =
                                run_snapshot.as_ref().is_some_and(|s| s.status.is_running());
                            let run_resp = ui
                                .horizontal(|ui| {
                                    ui.label(phosphor_rich_text(PLAY, 11.0));
                                    ui.add_enabled(
                                        !is_running,
                                        egui::Button::new(
                                            RichText::new(
                                                t!("widgets.code_block.run_label").to_string(),
                                            )
                                            .small(),
                                        )
                                        .small(),
                                    )
                                })
                                .inner
                                .on_hover_text(format!(
                                    "{} — {}",
                                    t!("widgets.code_block.run_label"),
                                    t!("widgets.code_block.run_tooltip")
                                ));
                            if run_resp.clicked() {
                                let timeout = Duration::from_secs(exec_ctx.timeout_secs as u64);
                                let ready = exec_ctx.consent_acknowledged && exec_ctx.enable;
                                if ready {
                                    let handle = code_exec_mod::spawn_run_for_tab(
                                        self.tab_id,
                                        self.data.code.clone(),
                                        self.data.language.clone(),
                                        exec_ctx.working_directory.clone(),
                                        timeout,
                                        ui.ctx().clone(),
                                    );
                                    ui.memory_mut(|mem| {
                                        mem.data.insert_temp(run_key, handle);
                                        mem.data.remove::<bool>(toast_emitted_key);
                                    });
                                } else {
                                    code_exec_mod::push_pending_code_execution_consent(
                                        ui.ctx(),
                                        crate::state::PendingCodeRun {
                                            code: self.data.code.clone(),
                                            language: self.data.language.clone(),
                                            cwd: exec_ctx.working_directory.clone(),
                                            timeout_secs: exec_ctx.timeout_secs,
                                            block_id,
                                        },
                                    );
                                }
                                ui.ctx().request_repaint();
                            }
                        }
                    });
                });

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);

                // Wrap code content in horizontal scroll area to prevent width overflow.
                // This ensures long code lines scroll horizontally instead of expanding
                // the parent layout and breaking max_line_width for subsequent content.
                // See: ROADMAP.md "Blockquote/code block overflow"
                //
                // auto_shrink: x=false (always fill width to allow horizontal scrolling),
                // y=true (size to content height). Setting y=false here would make the
                // perpendicular axis claim the full available height (egui's
                // `inner_size.max(content_size)` rule) and stretch a single code block
                // over the entire viewport, hiding subsequent fenced blocks (issue #129).
                egui::ScrollArea::horizontal()
                    .id_salt(block_id.with("scroll"))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if self.data.is_editing {
                            // Edit mode: show plain text editor with unique ID
                            ui.add(
                                TextEdit::multiline(&mut self.data.code)
                                    .id(block_id.with("editor"))
                                    .code_editor()
                                    .font(FontId::monospace(self.font_size))
                                    .text_color(code_text_color)
                                    .frame(egui::Frame::NONE)
                                    .desired_width(f32::INFINITY),
                            );
                            // No auto-exit - user must click "Done" button
                        } else {
                            // View mode: show cached syntax-highlighted LayoutJob
                            if self.data.code.is_empty() {
                                ui.label(
                                    RichText::new(" ")
                                        .font(FontId::monospace(self.font_size))
                                        .color(code_text_color),
                                );
                            } else {
                                let job = crate::markdown::syntax::highlight_code_layout_job(
                                    &self.data.code,
                                    &self.data.language,
                                    self.dark_mode,
                                    self.font_size,
                                );
                                ui.label(egui::WidgetText::LayoutJob(job));
                            }
                            // No click-to-edit - user must click "Edit" button
                        }
                    });

                // Inline output panel — rendered inside the same frame so
                // visual grouping ties the run to its source block.
                if exec_ctx.show_inline_output {
                    if let Some(snap) = run_snapshot.as_ref() {
                        let mut response = OutputPanelResponse::default();
                        render_run_output_panel(
                            ui,
                            block_id,
                            snap,
                            self.font_size,
                            self.dark_mode,
                            &colors,
                            &mut response,
                        );
                        if response.dismiss {
                            dismiss_run = true;
                        }
                        if response.stop {
                            cancel_run = true;
                        }
                        if let Some(body) = response.insert_output_below {
                            insert_output_below = Some(body);
                        }
                    }
                }
            });

        if cancel_run {
            if let Some(handle) = run_handle.as_ref() {
                code_exec_mod::cancel(handle);
                ui.ctx().request_repaint();
            }
        }

        if dismiss_run {
            ui.memory_mut(|mem| {
                mem.data.remove::<RunHandle>(run_key);
                mem.data.remove::<bool>(toast_emitted_key);
            });
        }

        // Add some vertical spacing after code block
        ui.add_space(4.0);

        // Determine if changed
        let code_changed = self.data.code != original_code;
        let changed = code_changed || language_changed;

        CodeBlockOutput {
            changed,
            language_changed,
            markdown: self.data.to_markdown(),
            code: self.data.code.clone(),
            language: self.data.language.clone(),
            insert_output_below,
        }
    }
}

/// Snapshot of a [`code_exec_mod::RunState`] taken once per frame for
/// rendering. Cloning a frozen view keeps the lock contention minimal.
struct RunSnapshot {
    status: RunStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    output_rev: u64,
    elapsed: Duration,
    /// Configured timeout, surfaced from `RunState.timeout_secs` so the panel
    /// can render `Timed out after Ns` without re-reading settings.
    timeout_secs: u32,
    /// True once Stop has been clicked, even if the worker has not yet
    /// observed the flag and transitioned to `RunStatus::Cancelled`.
    cancel_requested: bool,
}

#[derive(Clone)]
struct CachedAnsiOutput {
    output_rev: u64,
    font_size_tenths: u32,
    dark_mode: bool,
    jobs: std::sync::Arc<Vec<egui::text::LayoutJob>>,
}

#[derive(Default)]
struct OutputPanelResponse {
    dismiss: bool,
    /// User clicked the **Stop** button while the run was live.
    stop: bool,
    insert_output_below: Option<String>,
}

fn render_run_output_panel(
    ui: &mut Ui,
    block_id: egui::Id,
    snap: &RunSnapshot,
    font_size: f32,
    dark_mode: bool,
    widget_colors: &WidgetColors,
    response: &mut OutputPanelResponse,
) {
    let theme = if dark_mode {
        TerminalTheme::mdoxide_dark()
    } else {
        TerminalTheme::mdoxide_light()
    };
    let panel_bg = if dark_mode {
        egui::Color32::from_rgb(24, 28, 34)
    } else {
        egui::Color32::from_rgb(245, 247, 250)
    };
    let panel_border = if dark_mode {
        egui::Color32::from_rgb(55, 60, 68)
    } else {
        egui::Color32::from_rgb(205, 212, 220)
    };
    let muted = widget_colors.muted;

    ui.add_space(6.0);
    ui.separator();
    ui.add_space(4.0);

    let (status_glyph, status_text, status_color) = run_status_label(snap);
    let is_running = snap.status.is_running();
    // Subtle spinner rotation tied to elapsed time gives a visible cue that
    // the UI thread is still ticking even when the child produces no output.

    ui.horizontal(|ui| {
        if is_running {
            ui.label(
                RichText::new(running_spinner_frame(snap.elapsed))
                    .color(status_color)
                    .strong()
                    .small(),
            );
        } else {
            ui.label(
                phosphor_rich_text(status_glyph, 12.0)
                    .color(status_color)
                    .strong()
                    .small(),
            );
        }
        ui.label(
            RichText::new(status_text)
                .color(status_color)
                .strong()
                .small(),
        );
        ui.label(
            RichText::new(format!("· {}", format_duration(snap.elapsed)))
                .color(muted)
                .small(),
        );
        if matches!(&snap.status, RunStatus::Failed { .. }) {
            if let RunStatus::Failed { message } = &snap.status {
                ui.label(
                    RichText::new(format!("· {}", truncate_run_output(message, 200)))
                        .color(muted)
                        .small(),
                );
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Stop sits in the same slot as Dismiss while live; Dismiss is
            // hidden during a run so the user only ever sees the actionable
            // button for the current state.
            if is_running {
                let stop_enabled = !snap.cancel_requested;
                let stop_resp = ui
                    .horizontal(|ui| {
                        ui.label(phosphor_rich_text(STOP, 11.0));
                        ui.add_enabled(
                            stop_enabled,
                            egui::Button::new(
                                RichText::new(t!("widgets.code_block.run_stop").to_string())
                                    .small(),
                            )
                            .small(),
                        )
                    })
                    .inner
                    .on_hover_text(t!("widgets.code_block.run_stop_tooltip").to_string());
                if stop_resp.clicked() {
                    response.stop = true;
                }
            } else if ui
                .add(egui::Button::new(t!("widgets.code_block.run_dismiss").to_string()).small())
                .on_hover_text(t!("widgets.code_block.run_dismiss_tooltip").to_string())
                .clicked()
            {
                response.dismiss = true;
            }
            let no_output = snap.stdout.is_empty() && snap.stderr.is_empty();
            if !no_output {
                if ui
                    .add(
                        egui::Button::new(t!("widgets.code_block.run_copy_output").to_string())
                            .small(),
                    )
                    .on_hover_text(t!("widgets.code_block.run_copy_output_tooltip").to_string())
                    .clicked()
                {
                    let combined = combine_streams_plain(&snap.stdout, &snap.stderr);
                    ui.ctx().copy_text(combined);
                }
                if ui
                    .add(
                        egui::Button::new(t!("widgets.code_block.run_insert_output").to_string())
                            .small(),
                    )
                    .on_hover_text(t!("widgets.code_block.run_insert_output_tooltip").to_string())
                    .clicked()
                {
                    response.insert_output_below =
                        Some(combine_streams_plain(&snap.stdout, &snap.stderr));
                }
            }
        });
    });

    egui::Frame::new()
        .fill(panel_bg)
        .stroke(egui::Stroke::new(1.0, panel_border))
        .inner_margin(egui::Margin::symmetric(8, 6))
        .corner_radius(4)
        .show(ui, |ui| {
            let no_output = snap.stdout.is_empty() && snap.stderr.is_empty();

            if no_output && !snap.status.is_running() {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(t!("widgets.code_block.run_no_output").to_string())
                            .color(muted)
                            .italics()
                            .font(FontId::monospace(font_size)),
                    );
                    if matches!(&snap.status, RunStatus::Completed { exit_code: Some(0) }) {
                        ui.label(
                            RichText::new(t!("widgets.code_block.run_no_output_hint").to_string())
                                .color(muted)
                                .small()
                                .italics(),
                        );
                    }
                });
                return;
            }

            let font_size_tenths = (font_size * 10.0).round().max(10.0) as u32;
            let cache_id = block_id.with("ansi_output_cache");
            let cached_jobs: Option<std::sync::Arc<Vec<egui::text::LayoutJob>>> =
                ui.ctx().data_mut(|d| {
                    let entry = d.get_temp::<CachedAnsiOutput>(cache_id)?;
                    if entry.output_rev == snap.output_rev
                        && entry.font_size_tenths == font_size_tenths
                        && entry.dark_mode == dark_mode
                    {
                        Some(std::sync::Arc::clone(&entry.jobs))
                    } else {
                        None
                    }
                });

            let jobs = match cached_jobs {
                Some(jobs) => jobs,
                None => {
                    let mut combined = ansi_render::parse_to_layout_jobs(
                        &snap.stdout,
                        font_size,
                        theme.foreground,
                        theme.background,
                        &theme.ansi_colors,
                    );
                    let stderr_jobs = ansi_render::parse_to_layout_jobs(
                        &snap.stderr,
                        font_size,
                        theme.foreground,
                        theme.background,
                        &theme.ansi_colors,
                    );
                    if !stderr_jobs.is_empty() {
                        if !combined.is_empty() {
                            let mut sep = egui::text::LayoutJob::default();
                            sep.append(
                                &format!("── {} ──", t!("widgets.code_block.run_stderr_heading")),
                                0.0,
                                egui::text::TextFormat {
                                    font_id: FontId::proportional((font_size * 0.85).max(10.0)),
                                    color: muted,
                                    italics: true,
                                    ..Default::default()
                                },
                            );
                            combined.push(sep);
                        }
                        combined.extend(stderr_jobs);
                    }
                    let jobs = std::sync::Arc::new(combined);
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(
                            cache_id,
                            CachedAnsiOutput {
                                output_rev: snap.output_rev,
                                font_size_tenths,
                                dark_mode,
                                jobs: std::sync::Arc::clone(&jobs),
                            },
                        );
                    });
                    jobs
                }
            };

            let row_height = (font_size * 1.35).max(16.0);
            egui::ScrollArea::vertical()
                .id_salt(block_id.with("run_output_scroll"))
                .max_height(220.0)
                .auto_shrink([false, true])
                .show_rows(ui, row_height, jobs.len(), |ui, row_range| {
                    for idx in row_range {
                        ui.label(jobs[idx].clone());
                    }
                });
        });
}

fn run_status_label(snap: &RunSnapshot) -> (&'static str, String, egui::Color32) {
    match &snap.status {
        RunStatus::Running => (
            ARROWS_CLOCKWISE,
            t!("widgets.code_block.run_status_running").to_string(),
            egui::Color32::from_rgb(120, 170, 255),
        ),
        RunStatus::Completed { exit_code: Some(0) } => (
            CHECK,
            t!("widgets.code_block.run_status_success").to_string(),
            egui::Color32::from_rgb(120, 200, 130),
        ),
        RunStatus::Completed {
            exit_code: Some(code),
        } => (
            X,
            t!(
                "widgets.code_block.run_status_failure",
                code = code.to_string()
            )
            .to_string(),
            egui::Color32::from_rgb(230, 100, 100),
        ),
        RunStatus::Completed { exit_code: None } => (
            X,
            t!("widgets.code_block.run_status_failure_unknown").to_string(),
            egui::Color32::from_rgb(230, 100, 100),
        ),
        RunStatus::TimedOut => (
            X,
            t!(
                "widgets.code_block.run_status_timed_out",
                secs = snap.timeout_secs.to_string()
            )
            .to_string(),
            egui::Color32::from_rgb(230, 150, 70),
        ),
        RunStatus::Cancelled => (
            X,
            t!("widgets.code_block.run_status_cancelled").to_string(),
            egui::Color32::from_rgb(190, 190, 190),
        ),
        RunStatus::Failed { .. } => (
            X,
            t!("widgets.code_block.run_status_failed").to_string(),
            egui::Color32::from_rgb(230, 100, 100),
        ),
    }
}

/// Pick a Braille spinner frame from the run's elapsed time so the running
/// indicator visibly rotates without storing animation state in egui memory.
fn running_spinner_frame(elapsed: Duration) -> &'static str {
    const FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    let tick = (elapsed.as_millis() / 80) as usize;
    FRAMES[tick % FRAMES.len()]
}

fn format_duration(d: Duration) -> String {
    let total_ms = d.as_millis();
    if total_ms < 1000 {
        format!("{total_ms}ms")
    } else if total_ms < 60_000 {
        format!("{:.2}s", d.as_secs_f32())
    } else {
        let secs = d.as_secs();
        format!("{}m {}s", secs / 60, secs % 60)
    }
}

fn combine_streams_plain(stdout: &[u8], stderr: &[u8]) -> String {
    let mut out = String::new();
    if !stdout.is_empty() {
        out.push_str(&strip_ansi(&String::from_utf8_lossy(stdout)));
    }
    if !stderr.is_empty() {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&strip_ansi(&String::from_utf8_lossy(stderr)));
    }
    out
}

/// Best-effort ANSI escape stripping for clipboard / fence insertion.
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if let Some(&next) = chars.peek() {
                if next == '[' {
                    chars.next();
                    while let Some(&cc) = chars.peek() {
                        chars.next();
                        if cc.is_ascii_alphabetic() {
                            break;
                        }
                    }
                    continue;
                } else if next == ']' {
                    chars.next();
                    while let Some(&cc) = chars.peek() {
                        chars.next();
                        if cc == '\x07' {
                            break;
                        }
                    }
                    continue;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn format_completion_toast(snap: &RunSnapshot) -> String {
    let plain = combine_streams_plain(&snap.stdout, &snap.stderr);
    match &snap.status {
        RunStatus::Completed { exit_code: Some(0) } => t!(
            "widgets.code_block.run_finished",
            output = truncate_run_output(&plain, 2000)
        )
        .to_string(),
        RunStatus::Completed { exit_code } => {
            let code = exit_code.map_or_else(|| "?".to_string(), |c| c.to_string());
            t!(
                "widgets.code_block.run_failed",
                error = format!("Exited with code {code}.\n{plain}")
            )
            .to_string()
        }
        RunStatus::TimedOut => t!(
            "widgets.code_block.run_failed",
            error = t!(
                "widgets.code_block.run_status_timed_out",
                secs = snap.timeout_secs.to_string()
            )
            .to_string()
        )
        .to_string(),
        RunStatus::Cancelled => t!(
            "widgets.code_block.run_failed",
            error = t!("widgets.code_block.run_status_cancelled").to_string()
        )
        .to_string(),
        RunStatus::Failed { message } => {
            t!("widgets.code_block.run_failed", error = message).to_string()
        }
        RunStatus::Running => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_code_block_data_new() {
        let data = CodeBlockData::new("let x = 5;", "rust");
        assert_eq!(data.code, "let x = 5;");
        assert_eq!(data.language, "rust");
        assert!(!data.is_editing);
        assert!(!data.is_modified());
    }

    #[test]
    fn test_code_block_data_modification_detection() {
        let mut data = CodeBlockData::new("code", "rust");
        assert!(!data.is_modified());

        data.code = "modified code".to_string();
        assert!(data.is_modified());

        data.mark_saved();
        assert!(!data.is_modified());
    }

    #[test]
    fn test_code_block_data_language_change() {
        let mut data = CodeBlockData::new("code", "rust");
        assert!(!data.is_modified());

        data.language = "python".to_string();
        assert!(data.is_modified());
    }

    #[test]
    fn test_code_block_to_markdown_with_language() {
        let data = CodeBlockData::new("fn main() {}", "rust");
        assert_eq!(data.to_markdown(), "```rust\nfn main() {}\n```");
    }

    #[test]
    fn test_code_block_to_markdown_no_language() {
        let data = CodeBlockData::new("plain text", "");
        assert_eq!(data.to_markdown(), "```\nplain text\n```");
    }

    #[test]
    fn test_code_block_to_markdown_multiline() {
        let data = CodeBlockData::new("line1\nline2\nline3", "python");
        assert_eq!(data.to_markdown(), "```python\nline1\nline2\nline3\n```");
    }

    #[test]
    fn test_language_display_name() {
        assert_eq!(language_display_name("rust"), "Rust");
        assert_eq!(language_display_name("python"), "Python");
        assert_eq!(language_display_name("javascript"), "JavaScript");
        assert_eq!(language_display_name(""), "Plain Text");
        assert_eq!(language_display_name("cpp"), "C++");
        assert_eq!(language_display_name("csharp"), "C#");
    }

    #[test]
    fn test_normalize_language() {
        assert_eq!(normalize_language("rs"), "rust");
        assert_eq!(normalize_language("Rust"), "rust");
        assert_eq!(normalize_language("RUST"), "rust");
        assert_eq!(normalize_language("py"), "python");
        assert_eq!(normalize_language("js"), "javascript");
        assert_eq!(normalize_language("ts"), "typescript");
        assert_eq!(normalize_language("c++"), "cpp");
        assert_eq!(normalize_language("sh"), "bash");
        assert_eq!(normalize_language(""), "");
        assert_eq!(normalize_language("unknown_lang"), "");
    }

    #[test]
    fn test_supported_languages_contains_common() {
        assert!(SUPPORTED_LANGUAGES.contains(&"rust"));
        assert!(SUPPORTED_LANGUAGES.contains(&"python"));
        assert!(SUPPORTED_LANGUAGES.contains(&"javascript"));
        assert!(SUPPORTED_LANGUAGES.contains(&""));
    }

    #[test]
    fn test_code_block_output_fields() {
        let output = CodeBlockOutput {
            changed: true,
            language_changed: true,
            markdown: "```rust\ncode\n```".to_string(),
            code: "code".to_string(),
            language: "rust".to_string(),
            insert_output_below: None,
        };
        assert!(output.changed);
        assert!(output.language_changed);
        assert_eq!(output.code, "code");
        assert_eq!(output.language, "rust");
        assert!(output.insert_output_below.is_none());
    }
}
