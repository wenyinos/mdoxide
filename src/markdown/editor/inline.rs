#![allow(dead_code)]
#![allow(unused_imports)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::only_used_in_recursion)]
#![allow(clippy::ptr_arg)]
#![allow(clippy::needless_range_loop)]

use super::*;

/// Build the `label -> number` map in first-reference order.
pub(super) fn build_footnote_numbers(
    root: &MarkdownNode,
) -> std::collections::HashMap<String, usize> {
    fn walk(node: &MarkdownNode, numbers: &mut std::collections::HashMap<String, usize>) {
        match &node.node_type {
            MarkdownNodeType::FootnoteReference(name) => {
                if !numbers.contains_key(name) {
                    let next = numbers.len() + 1;
                    numbers.insert(name.clone(), next);
                }
                return;
            }
            // References inside a definition do not assign numbers.
            MarkdownNodeType::FootnoteDefinition(_) => return,
            _ => {}
        }
        for child in &node.children {
            walk(child, numbers);
        }
    }

    let mut numbers = std::collections::HashMap::new();
    walk(root, &mut numbers);
    numbers
}

/// Display number for a footnote label; falls back to 0 when unreferenced.
pub(super) fn footnote_number(name: &str) -> usize {
    FOOTNOTE_NUMBERS.with(|cell| cell.borrow().get(name).copied().unwrap_or(0))
}

/// Quick-insert trigger: the edited paragraph is only `/` or `、` plus a short
/// filter token, matching MarkText's slash menu.
pub(super) fn quick_insert_query(text: &str) -> Option<String> {
    let trimmed = text.trim_end();
    let mut chars = trimmed.chars();
    let first = chars.next()?;
    if first != '/' && first != '\u{3001}' {
        return None;
    }
    let rest = chars.as_str();
    if rest.chars().any(char::is_whitespace) {
        return None;
    }
    Some(rest.to_lowercase())
}

/// Candidate blocks for the quick-insert menu: `(label, markdown to write)`.
pub(super) fn quick_insert_candidates() -> Vec<(String, &'static str)> {
    vec![
        (t!("shortcuts.commands.heading_1").to_string(), "# "),
        (t!("shortcuts.commands.heading_2").to_string(), "## "),
        (t!("shortcuts.commands.heading_3").to_string(), "### "),
        (t!("shortcuts.commands.bullet_list").to_string(), "- "),
        (t!("shortcuts.commands.numbered_list").to_string(), "1. "),
        (t!("shortcuts.commands.task_list").to_string(), "- [ ] "),
        (t!("shortcuts.commands.blockquote").to_string(), "> "),
        (
            t!("shortcuts.commands.code_block").to_string(),
            "```\n\n```",
        ),
        (
            t!("shortcuts.commands.insert_table").to_string(),
            "|   |   |\n| --- | --- |\n|   |   |",
        ),
        (t!("shortcuts.commands.math_block").to_string(), "$$\n\n$$"),
        (
            t!("format_toolbar.mermaid_flowchart").to_string(),
            "```mermaid\ngraph TD\n    A --> B\n```",
        ),
        (t!("shortcuts.commands.thematic_break").to_string(), "---"),
    ]
}

/// Emoji completion trigger: the buffer is `:` plus a short name prefix.
pub(super) fn emoji_query(text: &str) -> Option<String> {
    let trimmed = text.trim_end();
    let rest = trimmed.strip_prefix(':')?;
    if rest.is_empty() || rest.chars().any(|c| c.is_whitespace() || c == ':') {
        return None;
    }
    Some(rest.to_lowercase())
}

/// Matching emoji as `(glyph + name, shortcode snippet)` pairs.
pub(super) fn emoji_candidates(query: &str) -> Vec<(String, String)> {
    crate::markdown::emoji::entries()
        .iter()
        .filter(|(name, _)| name.contains(query))
        .take(24)
        .map(|(name, glyph)| (format!("{glyph}  :{name}:"), format!(":{name}: ")))
        .collect()
}

/// Filtered candidates for the inline menu (`/`, `、` blocks or `:` emoji).
pub(super) fn inline_menu_items(
    session: &RenderedEditSession,
    block_ref: BlockRef,
) -> Option<Vec<(String, String)>> {
    let text = &session.blocks.get(&block_ref)?.text;
    if let Some(query) = quick_insert_query(text) {
        let items: Vec<(String, String)> = quick_insert_candidates()
            .into_iter()
            .filter(|(label, _)| label.to_lowercase().contains(&query))
            .map(|(label, snippet)| (label, snippet.to_string()))
            .collect();
        if !items.is_empty() {
            return Some(items);
        }
    }
    if let Some(query) = emoji_query(text) {
        let items = emoji_candidates(&query);
        if !items.is_empty() {
            return Some(items);
        }
    }
    None
}

/// Write the chosen snippet over the block and commit it, ending block editing
/// so the re-parsed document shows the new block type on the next frame.
pub(super) fn apply_quick_insert(
    ui: &mut Ui,
    block_ref: BlockRef,
    markdown: &str,
    session: &mut RenderedEditSession,
    source: &mut String,
    edit_state: &mut EditState,
) {
    if let Some(state) = session.blocks.get_mut(&block_ref) {
        state.text = markdown.to_string();
        state.dirty = true;
    }
    let ctx = ui.ctx().clone();
    if let Some(state) = session.blocks.get(&block_ref) {
        commit_session_block(&ctx, block_ref, state, source, edit_state);
    }
    session.blocks.remove(&block_ref);
    session.active = None;
    ui.ctx().request_repaint();
}

/// Intercept Enter/Escape/arrow keys while the quick-insert menu is open.
/// Returns true when a snippet was applied (the block type changed).
pub(super) fn quick_insert_handle_keys(
    ui: &mut Ui,
    block_ref: BlockRef,
    session: &mut RenderedEditSession,
    source: &mut String,
    edit_state: &mut EditState,
) -> bool {
    let quick_id = block_ref.widget_id(ui).with("quick_insert");
    let Some(items) = inline_menu_items(session, block_ref) else {
        return false;
    };
    let buffer_text = session
        .blocks
        .get(&block_ref)
        .map(|s| s.text.clone())
        .unwrap_or_default();
    let dismissed: Option<String> = ui.memory(|m| m.data.get_temp(quick_id.with("dismissed")));
    if dismissed.as_deref() == Some(buffer_text.as_str()) {
        return false;
    }

    let mut selected: usize = ui.memory(|m| m.data.get_temp(quick_id).unwrap_or(0));
    selected = selected.min(items.len().saturating_sub(1));
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)) {
        selected = (selected + 1).min(items.len().saturating_sub(1));
    }
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)) {
        selected = selected.saturating_sub(1);
    }
    ui.memory_mut(|m| m.data.insert_temp(quick_id, selected));

    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        ui.memory_mut(|m| {
            m.data.insert_temp(quick_id.with("dismissed"), buffer_text);
        });
        return false;
    }
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
        let markdown = items[selected].1.clone();
        apply_quick_insert(ui, block_ref, &markdown, session, source, edit_state);
        return true;
    }
    false
}

/// Draw the open inline menu below the edited row, MarkText style.
/// Returns true when a snippet was applied via click.
pub(super) fn quick_insert_show_popup(
    ui: &mut Ui,
    block_ref: BlockRef,
    session: &mut RenderedEditSession,
    source: &mut String,
    edit_state: &mut EditState,
    font_size: f32,
) -> bool {
    let quick_id = block_ref.widget_id(ui).with("quick_insert");
    let Some(items) = inline_menu_items(session, block_ref) else {
        return false;
    };
    let buffer_text = session
        .blocks
        .get(&block_ref)
        .map(|s| s.text.clone())
        .unwrap_or_default();
    let dismissed: Option<String> = ui.memory(|m| m.data.get_temp(quick_id.with("dismissed")));
    if dismissed.as_deref() == Some(buffer_text.as_str()) {
        return false;
    }
    let selected: usize = ui
        .memory(|m| m.data.get_temp(quick_id).unwrap_or(0))
        .min(items.len().saturating_sub(1));

    // Anchor under the row being edited.
    let pos = ui.cursor().left_bottom() + egui::vec2(0.0, 4.0);
    let mut clicked: Option<String> = None;
    egui::Area::new(quick_id.with("popup"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_min_width(180.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                for (index, (label, markdown)) in items.iter().enumerate() {
                    let button = egui::Button::new(RichText::new(label).size(font_size * 0.85))
                        .selected(index == selected)
                        .min_size(egui::vec2(168.0, 22.0));
                    if ui.add(button).clicked() {
                        clicked = Some(markdown.clone());
                    }
                }
            });
        });

    if let Some(markdown) = clicked {
        apply_quick_insert(ui, block_ref, &markdown, session, source, edit_state);
        return true;
    }
    false
}

/// Plain-text projection across top-level blocks (headings/lists lose markers).
pub(super) fn document_plain_text(doc: &MarkdownDocument) -> String {
    let mut parts: Vec<String> = Vec::new();
    for node in &doc.root.children {
        let text = node.text_content();
        let text = text.trim();
        if !text.is_empty() {
            parts.push(text.to_string());
        }
    }
    parts.join("\n\n")
}

pub(super) fn range_bounds(range: egui::text::CCursorRange) -> (usize, usize) {
    let a = range.primary.index;
    let b = range.secondary.index;
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

pub(super) fn selected_text_in_range(text: &str, range: egui::text::CCursorRange) -> String {
    let (start, end) = range_bounds(range);
    text.chars()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect()
}

/// Replace a character range and return the new caret position.
pub(super) fn replace_char_range(
    text: &mut String,
    start: usize,
    end: usize,
    insert: &str,
) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let start = start.min(chars.len());
    let end = end.min(chars.len()).max(start);
    let mut out = String::with_capacity(text.len() + insert.len());
    out.extend(chars[..start].iter());
    out.push_str(insert);
    out.extend(chars[end..].iter());
    *text = out;
    start + insert.chars().count()
}

pub(super) fn add_document_copy_menu(ui: &mut Ui, source: &str) {
    ui.separator();
    if ui.button(t!("context_menu.copy_all_text")).clicked() {
        if let Some(text) = with_current_rendered_doc(document_plain_text) {
            ui.ctx().copy_text(text);
        }
        ui.close();
    }
    if ui.button(t!("context_menu.copy_as_markdown")).clicked() {
        ui.ctx().copy_text(source.to_string());
        ui.close();
    }
    if ui.button(t!("menu.file.export_clipboard")).clicked() {
        if let Err(error) = crate::export::copy_html_to_clipboard(source) {
            log::warn!("Copy as HTML from the rendered menu failed: {error}");
        }
        ui.close();
    }
}

/// Copy/cut/paste/select-all for one rendered TextEdit block.
/// Returns true when the menu changed the block text.
pub(super) fn add_text_edit_context_menu(
    _ui: &mut Ui,
    response: &Response,
    text: &mut String,
    cursor: &mut egui::text_selection::TextCursorState,
    source: &str,
) -> bool {
    let mut text_changed = false;
    response.context_menu(|ui| {
        let range = cursor.char_range();
        let selected = range.map(|r| selected_text_in_range(text.as_str(), r));
        let has_selection = selected.as_ref().is_some_and(|s| !s.is_empty());

        if ui
            .add_enabled(has_selection, egui::Button::new(t!("context_menu.copy")))
            .clicked()
        {
            if let Some(selected) = selected.as_ref() {
                ui.ctx().copy_text(selected.clone());
            }
            ui.close();
        }
        if ui
            .add_enabled(has_selection, egui::Button::new(t!("context_menu.cut")))
            .clicked()
        {
            if let Some(selected) = selected.as_ref() {
                ui.ctx().copy_text(selected.clone());
                if let Some(range) = range {
                    let (start, end) = range_bounds(range);
                    let caret = replace_char_range(text, start, end, "");
                    cursor.set_char_range(Some(egui::text::CCursorRange::one(
                        egui::text::CCursor::new(caret),
                    )));
                    text_changed = true;
                }
            }
            ui.close();
        }
        if ui.button(t!("context_menu.paste")).clicked() {
            if let Some(paste) = crate::editor::read_clipboard_text() {
                let (start, end) = range.map(range_bounds).unwrap_or_else(|| {
                    let pos = cursor.char_range().map(|r| r.primary.index).unwrap_or(0);
                    (pos, pos)
                });
                let caret = replace_char_range(text, start, end, &paste);
                cursor.set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(caret),
                )));
                text_changed = true;
            }
            ui.close();
        }
        ui.separator();
        if ui.button(t!("context_menu.select_all")).clicked() {
            let len = text.chars().count();
            cursor.set_char_range(Some(egui::text::CCursorRange {
                primary: egui::text::CCursor::new(len),
                secondary: egui::text::CCursor::new(0),
                h_pos: None,
            }));
            ui.close();
        }
        add_document_copy_menu(ui, source);
    });
    text_changed
}

// Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
// Text Style Accumulator
// Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

/// Accumulated text styles for nested formatting.
/// Tracks bold, italic, and strikethrough states that can be combined.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct TextStyle {
    /// Whether text should be bold
    pub(super) bold: bool,
    /// Whether text should be italic
    pub(super) italic: bool,
    /// Whether text should be strikethrough
    pub(super) strikethrough: bool,
}

impl TextStyle {
    /// Create a new default (unstyled) text style.
    pub(super) fn new() -> Self {
        Self::default()
    }

    /// Create a new style with bold enabled.
    pub(super) fn with_bold(mut self) -> Self {
        self.bold = true;
        self
    }

    /// Create a new style with italic enabled.
    pub(super) fn with_italic(mut self) -> Self {
        self.italic = true;
        self
    }

    /// Create a new style with strikethrough enabled.
    pub(super) fn with_strikethrough(mut self) -> Self {
        self.strikethrough = true;
        self
    }

    /// Apply this style to a RichText with proper font family.
    ///
    /// This uses explicit font families for bold/italic instead of relying
    /// on egui's `.strong()` method which may not work with all fonts.
    pub(super) fn apply(
        &self,
        text: RichText,
        font_size: f32,
        editor_font: &EditorFont,
    ) -> RichText {
        // Get the appropriate font family for the style combination
        let family = fonts::get_rendered_styled_font_family(self.bold, self.italic, editor_font);
        let mut styled = text.font(FontId::new(font_size, family)).line_height(Some(
            font_size * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR,
        ));

        // Strikethrough is a separate decoration, not a font variant
        if self.strikethrough {
            styled = styled.strikethrough();
        }
        styled
    }
}

/// Display formatted block content as a single galley (same layout path as click mapping).
///
/// Using one galley instead of per-span `ui.label()` widgets keeps painted widths aligned
/// with `compute_displayed_cursor_index` / `build_inline_markdown_layout_job`.
pub(super) fn show_formatted_block_galley_display(
    ui: &mut Ui,
    raw_text: &str,
    font_size: f32,
    editor_font: &EditorFont,
    colors: &EditorColors,
    wrap_width: f32,
    source: &str,
) -> Response {
    let job = build_inline_markdown_layout_job(
        raw_text,
        font_size,
        editor_font,
        colors.text,
        colors.link,
        colors.code_bg,
        wrap_width.max(1.0),
    );
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let size = galley.size();
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    ui.painter().galley(rect.min, galley, colors.text);
    add_display_block_context_menu(&response, raw_text, source);
    response
}

/// Context menu for a non-editing rendered block (painted galley).
/// The caller's click-sense widget sits on top, so callers attach this to
/// that response as well.
pub(super) fn add_display_block_context_menu(response: &Response, raw_text: &str, source: &str) {
    response.context_menu(|ui| {
        if ui.button(t!("context_menu.copy_block")).clicked() {
            ui.ctx().copy_text(raw_text.to_string());
            ui.close();
        }
        add_document_copy_menu(ui, source);
    });
}

/// Compute the character index in displayed text from a click position using egui's Galley.
///
/// This function uses proper font metrics via Galley layout to accurately map a screen
/// click position to a character index in the displayed text (text without formatting markers).
///
/// # Arguments
/// * `ui` - The egui UI context
/// * `displayed_text` - The text as shown to the user (without `**`, `*`, etc. markers)
/// * `click_pos` - The screen position of the click
/// * `text_rect` - The rectangle containing the rendered text
/// * `font_size` - The font size used for rendering
/// * `editor_font` - The font family used for rendering
///
/// # Returns
/// The character index in `displayed_text` where the click occurred (0 to displayed_text.len())
pub(super) fn compute_displayed_cursor_index(
    ui: &Ui,
    displayed_text: &str,
    click_pos: egui::Pos2,
    text_rect: egui::Rect,
    font_size: f32,
    editor_font: &EditorFont,
    raw_text: &str,
    leading_indent: f32,
    layout_wrap_width: f32,
) -> usize {
    if displayed_text.is_empty() {
        return 0;
    }

    let wrap_width = if raw_text != displayed_text {
        layout_wrap_width.max(1.0)
    } else {
        text_rect.width().max(1.0)
    };
    let local_pos = egui::Vec2::new(
        (click_pos.x - text_rect.min.x - leading_indent).max(0.0),
        click_pos.y - text_rect.min.y,
    );

    // Formatted blocks: build a LayoutJob from raw markdown so bold/italic/code
    // sections use the same font metrics as the painted display (table cells use
    // the same approach). Plain text (headings, etc.) keeps a single-font galley.
    let galley = if raw_text != displayed_text {
        let job = build_inline_markdown_layout_job(
            raw_text,
            font_size,
            editor_font,
            Color32::PLACEHOLDER,
            Color32::PLACEHOLDER,
            Color32::TRANSPARENT,
            wrap_width,
        );
        ui.fonts_mut(|f| f.layout_job(job))
    } else {
        let starts_with_bold = raw_text.starts_with("**") || raw_text.starts_with("__");
        let font_family =
            fonts::get_rendered_styled_font_family(starts_with_bold, false, editor_font);
        let font_id = FontId::new(font_size, font_family);
        ui.fonts_mut(|f| {
            f.layout(
                displayed_text.to_owned(),
                font_id,
                Color32::PLACEHOLDER,
                wrap_width,
            )
        })
    };

    let displayed_idx = galley.cursor_from_pos(local_pos).index;
    displayed_idx.min(displayed_text.chars().count())
}

/// Approximate the text ascender for the current font and size.
fn preview_text_ascent(ui: &Ui, font_size: f32, editor_font: &EditorFont) -> f32 {
    let family = fonts::get_rendered_styled_font_family(false, false, editor_font);
    let galley = ui.fonts_mut(|fonts| {
        fonts.layout_no_wrap(
            "Mg".to_owned(),
            FontId::new(font_size, family),
            Color32::PLACEHOLDER,
        )
    });
    galley
        .rows
        .first()
        .and_then(|row| row.glyphs.first().map(|glyph| glyph.pos.y))
        .filter(|ascent| ascent.is_finite() && *ascent > 0.0)
        .unwrap_or(font_size * 0.8)
}

/// Find the maximum inline-formula baseline so neighbouring text can align.
fn accumulate_inline_math_ascent(
    ui: &Ui,
    node: &MarkdownNode,
    font_size: f32,
    color: Color32,
    row_ascent: &mut f32,
) {
    match &node.node_type {
        MarkdownNodeType::Math {
            literal,
            display: false,
        } => {
            if let Some(baseline) =
                crate::markdown::math_widget::math_baseline(ui, literal, font_size, color)
            {
                *row_ascent = row_ascent.max(baseline);
            }
        }
        MarkdownNodeType::Math { display: true, .. } => {}
        _ => {
            for child in &node.children {
                accumulate_inline_math_ascent(ui, child, font_size, color, row_ascent);
            }
        }
    }
}

/// Paint a text run aligned to the formula baseline stored for the current row.
fn paint_text_on_math_baseline(
    ui: &mut Ui,
    text: &str,
    color: Color32,
    font_size: f32,
    editor_font: &EditorFont,
    style: TextStyle,
    styled: RichText,
) {
    let row_ascent = ui.ctx().data(|data| {
        data.get_temp::<f32>(crate::markdown::math_widget::math_row_ascent_id())
            .unwrap_or(0.0)
    });
    if row_ascent <= 0.0 {
        ui.label(styled);
        return;
    }

    let family = fonts::get_rendered_styled_font_family(style.bold, style.italic, editor_font);
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    job.append(
        text,
        0.0,
        egui::text::TextFormat {
            font_id: FontId::new(font_size, family),
            color,
            line_height: Some(font_size * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR),
            strikethrough: if style.strikethrough {
                egui::Stroke::new(1.0, color)
            } else {
                egui::Stroke::NONE
            },
            ..Default::default()
        },
    );
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let text_ascent = galley
        .rows
        .first()
        .and_then(|row| row.glyphs.first().map(|glyph| glyph.pos.y))
        .unwrap_or(0.0);
    let pad = (row_ascent - text_ascent).max(0.0);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(galley.size().x, pad + galley.size().y),
        egui::Sense::hover(),
    );
    ui.painter()
        .galley(rect.min + egui::vec2(0.0, pad), galley, color);
}

/// Render inline content (text, links, bold, italic, etc.) with proper formatting.
///
/// `leading_indent` is the horizontal offset before the first inline node.
pub(super) fn render_inline_content(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    colors: &EditorColors,
    font_size: f32,
    editor_font: &EditorFont,
    leading_indent: f32,
) {
    render_inline_content_with_color(
        ui,
        node,
        source,
        edit_state,
        colors,
        colors.text,
        TextStyle::new(),
        font_size,
        editor_font,
        leading_indent,
    );
}

/// Like [`render_inline_content`], but paints text/formula runs with `text_color`.
///
/// Headings pass `colors.heading` so inline formulas match the heading tint;
/// paragraphs and list items keep `colors.text`.
pub(super) fn render_inline_content_with_color(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    colors: &EditorColors,
    text_color: Color32,
    base_style: TextStyle,
    font_size: f32,
    editor_font: &EditorFont,
    leading_indent: f32,
) {
    let has_inline_math = node_has_inline_math(node);
    if has_inline_math {
        let text_ascent = preview_text_ascent(ui, font_size, editor_font);
        let mut row_ascent = text_ascent;
        accumulate_inline_math_ascent(ui, node, font_size, text_color, &mut row_ascent);
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                crate::markdown::math_widget::math_row_ascent_id(),
                row_ascent,
            );
        });
    }

    let paint = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(leading_indent);

        for child in &node.children {
            render_inline_node_with_color(
                ui,
                child,
                source,
                edit_state,
                colors,
                text_color,
                font_size,
                editor_font,
                base_style,
            );
        }
    };

    if has_inline_math {
        ui.with_layout(
            egui::Layout::left_to_right(egui::Align::TOP).with_main_wrap(true),
            paint,
        );
        ui.ctx().data_mut(|data| {
            data.remove::<f32>(crate::markdown::math_widget::math_row_ascent_id());
        });
    } else {
        ui.horizontal_wrapped(paint);
    }
}

/// Render a single inline node using `text_color` for text/formula runs.
fn render_inline_node_with_color(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    colors: &EditorColors,
    text_color: Color32,
    font_size: f32,
    editor_font: &EditorFont,
    style: TextStyle,
) {
    match &node.node_type {
        MarkdownNodeType::Text(text) => {
            let display = crate::markdown::emoji::replace_shortcodes(text);
            let rich_text = RichText::new(display.clone()).color(text_color);
            let styled = style.apply(rich_text, font_size, editor_font);
            paint_text_on_math_baseline(
                ui,
                &display,
                text_color,
                font_size,
                editor_font,
                style,
                styled,
            );
        }
        MarkdownNodeType::Math { literal, display } => {
            crate::markdown::math_widget::show_math_inline(
                ui, literal, *display, font_size, text_color,
            );
        }
        MarkdownNodeType::Strong | MarkdownNodeType::Emphasis | MarkdownNodeType::Strikethrough => {
            let new_style = match &node.node_type {
                MarkdownNodeType::Strong => style.with_bold(),
                MarkdownNodeType::Emphasis => style.with_italic(),
                MarkdownNodeType::Strikethrough => style.with_strikethrough(),
                _ => style,
            };
            for child in &node.children {
                render_inline_node_with_color(
                    ui,
                    child,
                    source,
                    edit_state,
                    colors,
                    text_color,
                    font_size,
                    editor_font,
                    new_style,
                );
            }
        }
        _ => {
            render_inline_node(
                ui,
                node,
                source,
                edit_state,
                colors,
                font_size,
                editor_font,
                style,
            );
        }
    }
}

/// Render a single inline node (text, link, bold, italic, etc.).
/// The `style` parameter accumulates formatting from parent nodes to handle nested emphasis.
pub(super) fn render_inline_node(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    colors: &EditorColors,
    font_size: f32,
    editor_font: &EditorFont,
    style: TextStyle,
) {
    match &node.node_type {
        MarkdownNodeType::Text(text) => {
            // Apply accumulated styles to the text.
            // GitHub-style emoji shortcodes are expanded for display only.
            let display = crate::markdown::emoji::replace_shortcodes(text);
            let rich_text = RichText::new(display.clone()).color(colors.text);
            let styled = style.apply(rich_text, font_size, editor_font);
            paint_text_on_math_baseline(
                ui,
                &display,
                colors.text,
                font_size,
                editor_font,
                style,
                styled,
            );
        }

        MarkdownNodeType::Link { url, title } => {
            // Render link as editable text with link styling
            // Note: links don't inherit text styles to maintain their distinct appearance
            render_link(ui, node, source, edit_state, colors, font_size, url, title);
        }

        MarkdownNodeType::Wikilink { target, display } => {
            render_wikilink(ui, colors, font_size, target, display.as_deref());
        }

        MarkdownNodeType::Strong => {
            // Add bold to the style and render children with accumulated styles
            let new_style = style.with_bold();
            for child in &node.children {
                render_inline_node(
                    ui,
                    child,
                    source,
                    edit_state,
                    colors,
                    font_size,
                    editor_font,
                    new_style,
                );
            }
        }

        MarkdownNodeType::Emphasis => {
            // Add italic to the style and render children with accumulated styles
            let new_style = style.with_italic();
            for child in &node.children {
                render_inline_node(
                    ui,
                    child,
                    source,
                    edit_state,
                    colors,
                    font_size,
                    editor_font,
                    new_style,
                );
            }
        }

        MarkdownNodeType::Strikethrough => {
            // Add strikethrough to the style and render children with accumulated styles
            let new_style = style.with_strikethrough();
            for child in &node.children {
                render_inline_node(
                    ui,
                    child,
                    source,
                    edit_state,
                    colors,
                    font_size,
                    editor_font,
                    new_style,
                );
            }
        }

        MarkdownNodeType::Superscript => {
            // Small glyph; egui has no baseline shift, so a reduced size keeps
            // the marker visually distinct from body text.
            let text = node.text_content();
            if !text.is_empty() {
                ui.label(
                    RichText::new(text)
                        .size((font_size * 0.72).max(8.0))
                        .color(colors.text),
                );
            }
        }

        MarkdownNodeType::FootnoteReference(name) => {
            let number = footnote_number(name);
            let label = if number > 0 {
                format!("[{number}]")
            } else {
                format!("[{name}]")
            };
            ui.label(
                RichText::new(label)
                    .size((font_size * 0.78).max(8.0))
                    .color(colors.link),
            )
            .on_hover_text(name);
        }

        MarkdownNodeType::Math { literal, display } => {
            crate::markdown::math_widget::show_math_inline(
                ui,
                literal,
                *display,
                font_size,
                colors.text,
            );
        }

        MarkdownNodeType::Code(code) => {
            // Inline code has its own styling - doesn't inherit text styles
            ui.label(
                RichText::new(code)
                    .color(colors.code_text)
                    .font(FontId::monospace(font_size * 0.9))
                    .background_color(colors.code_bg),
            );
        }

        MarkdownNodeType::Image { url, title, width } => {
            // Images break out of the inline flow - end the current row and render as block
            ui.end_row();
            render_image(
                ui, node, source, edit_state, colors, font_size, url, title, *width,
            );
        }

        MarkdownNodeType::SoftBreak => {
            let hardbreaks = ui.memory(|mem| {
                mem.data
                    .get_temp::<bool>(egui::Id::new("strict_line_breaks"))
                    .unwrap_or(false)
            });
            if hardbreaks {
                ui.end_row();
            } else {
                ui.label(" ");
            }
        }

        MarkdownNodeType::LineBreak => {
            ui.end_row();
        }

        _ => {
            // For other nodes with children, render them with current style
            if !node.children.is_empty() {
                for child in &node.children {
                    render_inline_node(
                        ui,
                        child,
                        source,
                        edit_state,
                        colors,
                        font_size,
                        editor_font,
                        style,
                    );
                }
            } else {
                // For leaf nodes, just render text content with current style
                let text = node.text_content();
                if !text.is_empty() {
                    let rich_text = RichText::new(&text).color(colors.text);
                    let styled = style.apply(rich_text, font_size, editor_font);
                    ui.label(styled);
                }
            }
        }
    }
}

/// Render a link as an editable widget with hover menu.
/// Shows a settings icon on hover that opens a popup for editing text/URL.
pub(super) fn render_link(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    colors: &EditorColors,
    font_size: f32,
    url: &str,
    title: &str,
) {
    let text = node.text_content();

    // Create a stable ID for this link using position info
    let tab_id = current_rendered_tab_id();
    let link_id = ui.id().with(("link", node.start_line, url));

    // Convert EditorColors to WidgetColors for the link widget
    let widget_colors = WidgetColors {
        text: colors.text,
        heading: colors.link, // Use link color as "heading" for the link widget
        code_bg: colors.code_bg,
        list_marker: colors.list_marker,
        muted: colors.quote_text,
    };

    // Get or create link state from the per-tab RenderedTabRuntime
    let link_key = (node.start_line, url.to_string());
    let mut link_state = ui.memory_mut(|mem| {
        let rt = mem
            .data
            .get_temp_mut_or_default::<RenderedTabRuntime>(RenderedTabRuntime::id_for_tab(tab_id));
        rt.links
            .entry(link_key.clone())
            .or_insert_with(|| RenderedLinkState::new(&text, url))
            .clone()
    });

    // Create and show the rendered link widget
    let output = RenderedLinkWidget::new(&mut link_state, title)
        .font_size(font_size)
        .colors(widget_colors)
        .id(link_id)
        .show(ui);

    // Update stored state
    ui.memory_mut(|mem| {
        let rt = mem
            .data
            .get_temp_mut_or_default::<RenderedTabRuntime>(RenderedTabRuntime::id_for_tab(tab_id));
        rt.links.insert(link_key, link_state);
    });

    // If the link consumed a click, store a flag so parent handlers can skip edit mode
    if output.click_consumed {
        ui.memory_mut(|mem| {
            mem.data
                .insert_temp(egui::Id::new("link_click_consumed_this_frame"), true);
        });
    }

    // Unlink: keep the visible text and drop the link syntax on this line.
    if output.unlink {
        commit_unlink_markup(
            ui.ctx(),
            source,
            edit_state,
            node.start_line,
            node.end_line,
            &text,
            url,
            title,
        );
    }

    // Handle changes - update the markdown source
    if output.changed {
        let mut updated = false;
        rendered_commit_undo::record_source_commit(ui.ctx(), source, |source| {
            let before = source.clone();
            // Update the link in the source
            update_link_in_source(
                source,
                node.start_line,
                node.end_line,
                &text,
                url,
                &output.text,
                &output.url,
                title,
                output.is_autolink,
            );
            updated = *source != before;
        });

        if updated {
            // Mark that something was modified in edit state
            let node_id =
                edit_state.add_node(output.markdown.clone(), node.start_line, node.end_line);
            if let Some(editable) = edit_state.get_node_mut(node_id) {
                editable.modified = true;
            }

            debug!(
                "Link at line {} modified: [{}]({}) -> [{}]({}), is_autolink={}",
                node.start_line, text, url, output.text, output.url, output.is_autolink
            );
        }
    }
}

/// Render a wikilink as a clickable label.
///
/// Wikilinks are rendered as colored, underlined text (like internal links).
/// If a `WikilinkContext` is available in egui memory, the target is checked
/// for existence â€” broken links are styled with a dimmed red color.
/// Clicking navigates to the target file. The target is stored in egui memory
/// and picked up by `MarkdownEditorOutput::wikilink_clicked`.
pub(super) fn render_wikilink(
    ui: &mut Ui,
    colors: &EditorColors,
    font_size: f32,
    target: &str,
    display: Option<&str>,
) {
    let label_text = display.unwrap_or(target);

    // Check if target file exists (using context stored in egui memory)
    let target_exists = ui
        .memory(|mem| {
            mem.data
                .get_temp::<WikilinkContext>(egui::Id::new("wikilink_resolution_context"))
        })
        .map(|ctx| {
            wikilink_target_exists(
                target,
                ctx.current_dir.as_deref(),
                ctx.workspace_root.as_deref(),
            )
        })
        .unwrap_or(true); // Default to "exists" if no context is available

    // Color: green-ish blue for valid links, dimmed red for broken links
    let wikilink_color = if target_exists {
        Color32::from_rgb(
            colors.link.r().saturating_sub(30),
            colors.link.g(),
            colors.link.b().saturating_add(20),
        )
    } else {
        // Broken link: dimmed red/orange
        Color32::from_rgb(200, 100, 100)
    };

    let mut rich = RichText::new(label_text)
        .color(wikilink_color)
        .font(FontId::proportional(font_size))
        .underline();

    if !target_exists {
        rich = rich.strikethrough();
    }

    let link_response = ui.add(egui::Label::new(rich).sense(egui::Sense::click()));

    let link_rect = link_response.rect;

    // Hand cursor on hover
    if link_response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    // Use manual pointer check (same pattern as RenderedLinkWidget) because
    // the parent paragraph's ui.interact() call swallows Label::clicked().
    let (primary_released, pointer_pos) =
        ui.input(|i| (i.pointer.primary_released(), i.pointer.interact_pos()));
    let was_clicked = primary_released && pointer_pos.is_some_and(|pos| link_rect.contains(pos));

    // Tooltip showing the target and status
    let tooltip = if !target_exists {
        if display.is_some() {
            format!("[[{}]]\nFile not found", target)
        } else {
            "File not found".to_string()
        }
    } else if display.is_some() {
        format!("[[{}]]\nClick to open", target)
    } else {
        "Click to open".to_string()
    };
    link_response.on_hover_text(tooltip);

    // On click: store target in egui memory for the output to pick up,
    // and also mark click as consumed so parent doesn't enter edit mode
    if was_clicked {
        let target_owned = target.to_string();
        ui.memory_mut(|mem| {
            mem.data
                .insert_temp(egui::Id::new("wikilink_clicked_target"), target_owned);
            mem.data
                .insert_temp(egui::Id::new("link_click_consumed_this_frame"), true);
        });
    }
}

/// Quick check whether a wikilink target can be resolved to an existing file.
/// Used during rendering to style broken links differently.
pub(super) fn wikilink_target_exists(
    target: &str,
    current_dir: Option<&std::path::Path>,
    workspace_root: Option<&std::path::Path>,
) -> bool {
    let target = target.trim();
    if target.is_empty() {
        return false;
    }

    let check = |dir: &std::path::Path| -> bool {
        let exact = dir.join(target);
        if exact.is_file() {
            return true;
        }
        if !target.to_lowercase().ends_with(".md") {
            let with_md = dir.join(format!("{}.md", target));
            if with_md.is_file() {
                return true;
            }
        }
        false
    };

    if let Some(dir) = current_dir {
        if check(dir) {
            return true;
        }
    }
    if let Some(root) = workspace_root {
        if check(root) {
            return true;
        }
    }
    false
}

/// Render inline content with accumulated text styles.
/// This handles nested emphasis like ***bold italic*** by propagating styles through children.
pub(super) fn render_styled_inline(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    colors: &EditorColors,
    font_size: f32,
    editor_font: &EditorFont,
    style: TextStyle,
) {
    // Render all children with the given style
    for child in &node.children {
        render_inline_node(
            ui,
            child,
            source,
            edit_state,
            colors,
            font_size,
            editor_font,
            style,
        );
    }
}
