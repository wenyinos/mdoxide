//! Display/edit controller for paragraphs and list items that contain math.
//!
//! Text attempts to paint markdown through a single `LayoutJob`, which cannot
//! contain formula textures. Blocks with `$...$` or `$$...$$` therefore use the
//! AST inline renderer for display and the regular formatted TextEdit for
//! editing (source keeps the dollar delimiters).

use super::*;

/// Whether `node` contains a math span at any depth.
pub(super) fn node_contains_math(node: &MarkdownNode) -> bool {
    match &node.node_type {
        MarkdownNodeType::Math { .. } => true,
        _ => node.children.iter().any(node_contains_math),
    }
}

/// Whether `node` contains at least one inline (non-display) math span.
pub(super) fn node_has_inline_math(node: &MarkdownNode) -> bool {
    match &node.node_type {
        MarkdownNodeType::Math { display: false, .. } => true,
        MarkdownNodeType::Math { display: true, .. } => false,
        _ => node.children.iter().any(node_has_inline_math),
    }
}

/// Click-to-edit for a paragraph or list item that contains math.
///
/// Display paints the AST inline nodes (formula textures); editing shows the
/// raw source, dollar delimiters included.
#[allow(clippy::too_many_arguments)]
pub(super) fn render_math_formatted_session(
    ui: &mut Ui,
    block_ref: BlockRef,
    cold_text: String,
    paint_node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    session: &mut RenderedEditSession,
    colors: &EditorColors,
    font_size: f32,
    editor_font: &EditorFont,
    leading_indent: f32,
    strip_newlines: bool,
) {
    ensure_formatted_block_initialized(session, block_ref, cold_text.clone());
    let editing = session
        .blocks
        .get(&block_ref)
        .map(|state| state.formatted_editing)
        .unwrap_or(false);
    let node_id = edit_state.add_node(
        cold_text.clone(),
        paint_node.start_line,
        paint_node.end_line,
    );
    let font_family = fonts::get_rendered_styled_font_family(false, false, editor_font);
    let available_width = ui.available_width();

    if editing {
        let (has_focus, selection) = ui
            .horizontal(|ui| {
                ui.set_max_width(available_width);
                if leading_indent > 0.0 {
                    ui.add_space(leading_indent);
                }
                render_session_formatted_edit_text(
                    ui,
                    block_ref,
                    session,
                    source,
                    edit_state,
                    font_size,
                    font_family,
                    colors.text,
                    0.0,
                    editor_font,
                    strip_newlines,
                )
            })
            .inner;
        if has_focus {
            edit_state.set_focus(node_id, selection);
        }
        return;
    }

    let display = ui.horizontal(|ui| {
        ui.set_max_width(available_width);
        render_inline_content(
            ui,
            paint_node,
            source,
            edit_state,
            colors,
            font_size,
            editor_font,
            leading_indent,
        );
    });

    let sense_id = block_ref.widget_id(ui).with("math_display");
    let sense = ui.interact(display.response.rect, sense_id, egui::Sense::click());
    add_display_block_context_menu(&sense, &cold_text, source.as_str());

    let link_consumed = ui.memory(|mem| {
        mem.data
            .get_temp::<bool>(egui::Id::new("link_click_consumed_this_frame"))
            .unwrap_or(false)
    });
    if sense.clicked() && !link_consumed {
        enter_math_edit(ui, block_ref, session, source, edit_state);
    }
    if sense.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }
}

fn enter_math_edit(
    ui: &mut Ui,
    block_ref: BlockRef,
    session: &mut RenderedEditSession,
    source: &mut String,
    edit_state: &mut EditState,
) {
    session_switch_to_ui(
        ui,
        session,
        block_ref,
        PendingActivation {
            cursor_char_index: Some(0),
            request_focus: true,
        },
        source,
        edit_state,
    );
    if let Some(state) = session.blocks.get_mut(&block_ref) {
        state.formatted_editing = true;
    }
    mark_session_active_clicked_if_clicked(ui);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_inline_and_display_math_in_paragraphs() {
        let doc =
            crate::markdown::parser::parse_markdown("Inline $x^2$ and display $$\\frac{a}{b}$$")
                .expect("markdown parses");
        let paragraph = &doc.root.children[0];
        assert!(node_contains_math(paragraph));
        assert!(node_has_inline_math(paragraph));
    }

    #[test]
    fn reports_display_only_math_as_not_inline() {
        let doc =
            crate::markdown::parser::parse_markdown("$$\\frac{a}{b}$$").expect("markdown parses");
        let paragraph = &doc.root.children[0];
        assert!(node_contains_math(paragraph));
        assert!(!node_has_inline_math(paragraph));
    }
}
