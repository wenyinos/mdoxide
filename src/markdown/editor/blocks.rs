#![allow(dead_code)]
#![allow(unused_imports)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::only_used_in_recursion)]
#![allow(clippy::ptr_arg)]
#![allow(clippy::needless_range_loop)]

use super::*;

// Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
// Node Rendering
// Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

/// Render a markdown node as an editable egui widget.
/// (Legacy function for backward compatibility - without structural key handling)
pub(super) fn render_node(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    session: &mut RenderedEditSession,
    colors: &EditorColors,
    font_size: f32,
    editor_font: &EditorFont,
    indent_level: usize,
    paragraph_indent: ParagraphIndent,
    header_spacing: HeaderSpacing,
) {
    let nav_top = ui.cursor().top();
    let nav_rect = ui.available_rect_before_wrap();
    match &node.node_type {
        MarkdownNodeType::Heading { level, .. } => {
            render_heading(
                ui,
                node,
                source,
                edit_state,
                session,
                colors,
                font_size,
                editor_font,
                *level,
                header_spacing,
                false,
            );
        }
        MarkdownNodeType::Paragraph => {
            render_paragraph(
                ui,
                node,
                source,
                edit_state,
                session,
                colors,
                font_size,
                editor_font,
                indent_level,
                paragraph_indent,
            );
            ui.add_space(PARAGRAPH_TRAILING_SPACE_Y);
        }
        MarkdownNodeType::CodeBlock {
            language, literal, ..
        } => {
            render_code_block(
                ui, source, edit_state, colors, font_size, language, literal, node,
            );
        }
        MarkdownNodeType::BlockQuote => {
            render_blockquote(
                ui,
                node,
                source,
                edit_state,
                session,
                colors,
                font_size,
                editor_font,
                indent_level,
                paragraph_indent,
                header_spacing,
            );
        }
        MarkdownNodeType::Callout {
            callout_type,
            title,
            collapsed,
        } => {
            render_callout(
                ui,
                node,
                source,
                edit_state,
                session,
                colors,
                font_size,
                editor_font,
                indent_level,
                paragraph_indent,
                header_spacing,
                *callout_type,
                title.as_deref(),
                *collapsed,
            );
        }
        MarkdownNodeType::List { list_type, .. } => {
            render_list(
                ui,
                node,
                source,
                edit_state,
                session,
                colors,
                font_size,
                editor_font,
                indent_level,
                list_type,
            );
        }
        MarkdownNodeType::Math { literal, display } => {
            crate::markdown::math_widget::show_math(ui, literal, *display, font_size, colors.text);
        }
        MarkdownNodeType::ThematicBreak => {
            render_thematic_break(ui, colors);
        }
        MarkdownNodeType::Table { .. } => {
            render_table(
                ui,
                node,
                source,
                edit_state,
                session,
                colors,
                font_size,
                editor_font,
            );
        }
        MarkdownNodeType::AlignedDiv { align } => {
            render_aligned_div_block(
                ui,
                node,
                source,
                edit_state,
                session,
                colors,
                font_size,
                editor_font,
                indent_level,
                paragraph_indent,
                header_spacing,
                *align,
            );
        }
        MarkdownNodeType::Details { summary, open } => {
            render_details_block(
                ui,
                node,
                source,
                edit_state,
                session,
                colors,
                font_size,
                editor_font,
                indent_level,
                paragraph_indent,
                header_spacing,
                summary,
                *open,
            );
        }
        MarkdownNodeType::FrontMatter(content) => {
            render_front_matter(ui, colors, font_size, content);
        }
        MarkdownNodeType::HtmlBlock(html) => {
            // Hide HTML comments completely (standard markdown behavior)
            // HTML comments start with <!-- and end with -->
            let trimmed = html.trim();
            if trimmed.starts_with("<!--") && trimmed.ends_with("-->") {
                // HTML comment - don't render anything
            } else {
                // Other HTML blocks - show with subtle indicator
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Â«HTMLÂ»")
                            .color(colors.quote_text)
                            .small()
                            .italics(),
                    );
                });
            }
        }
        MarkdownNodeType::Link { url, title } => {
            render_link(ui, node, source, edit_state, colors, font_size, url, title);
        }
        MarkdownNodeType::Wikilink { target, display } => {
            render_wikilink(ui, colors, font_size, target, display.as_deref());
        }
        MarkdownNodeType::Strong => {
            // Render strong (bold) with proper style accumulation for nested formatting
            render_styled_inline(
                ui,
                node,
                source,
                edit_state,
                colors,
                font_size,
                editor_font,
                TextStyle::new().with_bold(),
            );
        }
        MarkdownNodeType::Emphasis => {
            // Render emphasis (italic) with proper style accumulation for nested formatting
            render_styled_inline(
                ui,
                node,
                source,
                edit_state,
                colors,
                font_size,
                editor_font,
                TextStyle::new().with_italic(),
            );
        }
        // Skip container nodes that are handled by their parents
        MarkdownNodeType::Document => {
            for child in &node.children {
                render_node(
                    ui,
                    child,
                    source,
                    edit_state,
                    session,
                    colors,
                    font_size,
                    editor_font,
                    indent_level,
                    paragraph_indent,
                    header_spacing,
                );
            }
        }
        MarkdownNodeType::Image { url, title, width } => {
            render_image(
                ui, node, source, edit_state, colors, font_size, url, title, *width,
            );
        }
        MarkdownNodeType::Item => {
            // Handled by render_list
        }
        MarkdownNodeType::FootnoteDefinition(name) => {
            render_footnote_definition(
                ui,
                node,
                source,
                edit_state,
                session,
                colors,
                font_size,
                editor_font,
                name,
                paragraph_indent,
                header_spacing,
            );
        }
        MarkdownNodeType::DescriptionList => {
            render_description_list(
                ui,
                node,
                source,
                edit_state,
                session,
                colors,
                font_size,
                editor_font,
                indent_level,
                paragraph_indent,
                header_spacing,
            );
        }
        MarkdownNodeType::DescriptionItem
        | MarkdownNodeType::DescriptionTerm
        | MarkdownNodeType::DescriptionDetails => {
            // Rendered by render_description_list
        }
        MarkdownNodeType::TableRow { .. } | MarkdownNodeType::TableCell => {
            // Handled by render_table
        }
        _ => {
            // For other inline nodes, render as text if they have content
            let text = node.text_content();
            if !text.is_empty() {
                ui.label(&text);
            }
        }
    }
    paint_block_cursor(
        ui,
        node,
        false,
        nav_top,
        nav_rect.left(),
        nav_rect.right(),
        colors.link,
    );
}

/// Get (top_margin, bottom_margin) in pixels for a heading level and spacing preset.
pub(super) fn header_margins(spacing: HeaderSpacing, level: HeadingLevel) -> (f32, f32) {
    let (base_top, base_bottom) = match level {
        HeadingLevel::H1 => (8.0, 0.0),
        HeadingLevel::H2 => (6.0, 0.0),
        _ => (4.0, 0.0),
    };
    match spacing {
        HeaderSpacing::Compact => (base_top * 0.5, 0.0),
        HeaderSpacing::Normal => (base_top, base_bottom),
        HeaderSpacing::Relaxed => (
            base_top * 1.5,
            match level {
                HeadingLevel::H1 => 6.0,
                HeadingLevel::H2 => 4.0,
                _ => 2.0,
            },
        ),
    }
}

/// Derive heading level from the `#` prefix on a source line (for session commits).
pub(super) fn heading_level_from_source(source: &str, line: usize) -> HeadingLevel {
    source
        .lines()
        .nth(line.saturating_sub(1))
        .map(|l| {
            let count = l.chars().take_while(|&c| c == '#').count().clamp(1, 6) as u8;
            HeadingLevel::from(count)
        })
        .unwrap_or(HeadingLevel::H1)
}

pub(super) fn set_current_block_cursor(block: Option<BlockRef>) {
    CURRENT_BLOCK_CURSOR.with(|cell| *cell.borrow_mut() = block);
}

pub(super) fn current_block_cursor() -> Option<BlockRef> {
    CURRENT_BLOCK_CURSOR.with(|cell| *cell.borrow())
}

/// Whether a paragraph/item needs the formatted inline renderer.
pub(super) fn paragraph_has_inline_elements(node: &MarkdownNode) -> bool {
    node.children.iter().any(|child| {
        matches!(
            child.node_type,
            MarkdownNodeType::Link { .. }
                | MarkdownNodeType::Wikilink { .. }
                | MarkdownNodeType::Strong
                | MarkdownNodeType::Emphasis
                | MarkdownNodeType::Strikethrough
                | MarkdownNodeType::Code(_)
                | MarkdownNodeType::Image { .. }
                | MarkdownNodeType::Math { .. }
        )
    })
}

/// BlockRef used by the render path for a heading/paragraph node.
pub(super) fn block_ref_for_node(node: &MarkdownNode, structural: bool) -> Option<BlockRef> {
    match &node.node_type {
        MarkdownNodeType::Heading { .. } => Some(BlockRef::Heading {
            line: node.start_line,
            structural,
        }),
        MarkdownNodeType::Paragraph => {
            if paragraph_has_inline_elements(node) {
                Some(BlockRef::FormattedParagraph {
                    line: node.start_line,
                    structural,
                })
            } else {
                Some(BlockRef::Paragraph {
                    line: node.start_line,
                })
            }
        }
        _ => None,
    }
}

/// Collect headings and paragraphs in document order for keyboard navigation.
pub(super) fn collect_navigable_blocks(
    node: &MarkdownNode,
    structural: bool,
    out: &mut Vec<BlockRef>,
) {
    if let Some(block) = block_ref_for_node(node, structural) {
        out.push(block);
        return;
    }
    match &node.node_type {
        MarkdownNodeType::BlockQuote
        | MarkdownNodeType::Callout { .. }
        | MarkdownNodeType::Details { .. }
        | MarkdownNodeType::AlignedDiv { .. } => {
            for child in &node.children {
                collect_navigable_blocks(child, false, out);
            }
        }
        MarkdownNodeType::Document => {
            for child in &node.children {
                collect_navigable_blocks(child, true, out);
            }
        }
        _ => {}
    }
}

pub(super) fn next_block_index(current: Option<usize>, len: usize, forward: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some(match (current, forward) {
        (Some(index), true) => (index + 1).min(len - 1),
        (Some(index), false) => index.saturating_sub(1),
        (None, true) => 0,
        (None, false) => len - 1,
    })
}

/// Draw the keyboard block cursor around the node just rendered.
pub(super) fn paint_block_cursor(
    ui: &Ui,
    node: &MarkdownNode,
    structural: bool,
    top: f32,
    left: f32,
    right: f32,
    color: egui::Color32,
) {
    let Some(block) = block_ref_for_node(node, structural) else {
        return;
    };
    if current_block_cursor() != Some(block) {
        return;
    }
    let bottom = ui.cursor().top();
    if bottom <= top || right <= left {
        return;
    }
    let rect = egui::Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom));
    ui.painter().rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.5, color),
        egui::StrokeKind::Inside,
    );
}

pub(super) fn heading_click_cursor(
    ui: &Ui,
    response: &Response,
    text: &str,
    font_size: f32,
    editor_font: &EditorFont,
) -> Option<usize> {
    let click_pos = ui.ctx().input(|i| i.pointer.interact_pos())?;
    Some(
        compute_displayed_cursor_index(
            ui,
            text,
            click_pos,
            response.rect,
            font_size,
            editor_font,
            text,
            0.0,
            response.rect.width(),
        )
        .min(text.chars().count()),
    )
}

/// Extract the raw heading content from source (keeps inline math `$...$`).
///
/// For ATX headings strips the leading `#` markers; for setext headings returns
/// the content line as-is (the underline stays untouched on commit).
pub(super) fn heading_raw_text(source: &str, line: usize) -> String {
    let Some(raw) = source.lines().nth(line.saturating_sub(1)) else {
        return String::new();
    };
    // Strip blockquote/list indentation first so `> # Heading` yields `Heading`.
    let content = extract_line_prefix(raw).1.trim_start();
    if content.starts_with('#') {
        let hashes = content.chars().take_while(|&c| c == '#').count();
        let after = &content[hashes..];
        if hashes <= 6 && (after.is_empty() || after.starts_with(' ') || after.starts_with('\t')) {
            return after.trim().to_string();
        }
    }
    content.trim().to_string()
}

/// Render a heading as an editable widget (session-backed; `structural` selects widget id path).
pub(super) fn render_heading(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    session: &mut RenderedEditSession,
    colors: &EditorColors,
    base_font_size: f32,
    editor_font: &EditorFont,
    level: HeadingLevel,
    header_spacing: HeaderSpacing,
    structural: bool,
) {
    let source_text = node.text_content();
    let has_math = node_contains_math(node);
    let raw_heading = if has_math {
        heading_raw_text(source, node.start_line)
    } else {
        source_text.clone()
    };
    let node_id = edit_state.add_node(source_text.clone(), node.start_line, node.end_line);
    let block_ref = BlockRef::Heading {
        line: node.start_line,
        structural,
    };

    let font_size = match level {
        HeadingLevel::H1 => base_font_size * 1.8,
        HeadingLevel::H2 => base_font_size * 1.5,
        HeadingLevel::H3 => base_font_size * 1.3,
        HeadingLevel::H4 => base_font_size * 1.15,
        HeadingLevel::H5 => base_font_size * 1.05,
        HeadingLevel::H6 => base_font_size,
    };

    let font_family = fonts::get_rendered_styled_font_family(true, false, editor_font);
    let (top_margin, bottom_margin) = header_margins(header_spacing, level);
    ui.add_space(top_margin);

    let widget_id = block_ref.widget_id(ui);
    if !session.blocks.contains_key(&block_ref) {
        if has_math {
            ensure_formatted_block_initialized(session, block_ref, raw_heading.clone());
        } else {
            session.on_text_changed(block_ref, source_text.clone());
        }
    }
    let is_heading_active = session.active == Some(block_ref);

    let available_width = ui.available_width();
    // MarkText fades the source marker in only while the block is being edited.
    let show_marker = session.active == Some(block_ref);
    let marker = "#".repeat(match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    });
    // MarkText-style fold chevron: transient section folding, never written back.
    let folded = session.folded_headings.contains(&node.start_line);
    let mut fold_toggle = false;

    let (has_focus, selection) = ui
        .horizontal(|ui| {
            ui.set_max_width(available_width);
            ui.add_space(4.0);

            let chevron = if folded { "\u{25B8}" } else { "\u{25BE}" };
            let fold_button = ui.add(
                egui::Button::new(
                    RichText::new(chevron)
                        .size((font_size * 0.6).max(9.0))
                        .color(colors.quote_text.gamma_multiply(0.75)),
                )
                .frame(false)
                .min_size(egui::vec2(14.0, 14.0)),
            );
            if fold_button.clicked() {
                fold_toggle = true;
            }

            // Anchor link: reserved slot, click copies `#github-slug`.
            let (_, anchor_rect) = ui.allocate_space(egui::vec2(14.0, 14.0));
            let anchor_response =
                ui.interact(anchor_rect, widget_id.with("anchor"), egui::Sense::click());
            let anchor_color = if anchor_response.hovered() {
                colors.link
            } else {
                colors.quote_text.gamma_multiply(0.6)
            };
            ui.painter().text(
                anchor_rect.center(),
                egui::Align2::CENTER_CENTER,
                "#",
                egui::FontId::new((font_size * 0.55).max(8.0), font_family.clone()),
                anchor_color,
            );
            if anchor_response
                .on_hover_text(t!("heading.copy_anchor"))
                .clicked()
            {
                let slug = github_heading_slug(&source_text);
                ui.ctx().copy_text(format!("#{slug}"));
            }

            if show_marker {
                ui.label(
                    RichText::new(format!("{marker} "))
                        .font(FontId::new(font_size * 0.75, font_family.clone()))
                        .color(colors.quote_text.gamma_multiply(0.55)),
                );
            }

            if has_math && !is_heading_active {
                // Display state: render the heading AST inline so formulas appear
                // as images; clicking enters edit mode with the raw `$...$` source.
                let raw_snapshot = session
                    .blocks
                    .get(&block_ref)
                    .map(|s| s.text.clone())
                    .unwrap_or_default();
                let wrap_w = ui.available_width();
                let display = ui.horizontal(|ui| {
                    ui.set_max_width(wrap_w);
                    render_inline_content_with_color(
                        ui,
                        node,
                        source,
                        edit_state,
                        colors,
                        colors.heading,
                        TextStyle::new().with_bold(),
                        font_size,
                        editor_font,
                        0.0,
                    );
                });
                let sense_id = widget_id.with("math_display");
                let sense = ui.interact(display.response.rect, sense_id, egui::Sense::click());
                add_display_block_context_menu(&sense, &raw_snapshot, source.as_str());
                let link_consumed = ui.memory(|mem| {
                    mem.data
                        .get_temp::<bool>(egui::Id::new("link_click_consumed_this_frame"))
                        .unwrap_or(false)
                });
                if sense.clicked() && !link_consumed {
                    let click_cursor = ui.ctx().input(|i| i.pointer.interact_pos()).map(|pos| {
                        let displayed = node.text_content();
                        compute_displayed_cursor_index(
                            ui,
                            &displayed,
                            pos,
                            display.response.rect,
                            font_size,
                            editor_font,
                            &raw_snapshot,
                            0.0,
                            wrap_w,
                        )
                        .min(raw_snapshot.chars().count())
                    });
                    session_switch_to_ui(
                        ui,
                        session,
                        block_ref,
                        PendingActivation {
                            cursor_char_index: click_cursor,
                            request_focus: true,
                        },
                        source,
                        edit_state,
                    );
                    mark_session_active_clicked_if_clicked(ui);
                }
                if sense.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
                }
                return (false, None);
            }

            let mut output = {
                let block_state = session
                    .blocks
                    .get_mut(&block_ref)
                    .expect("heading block initialized above");
                TextEdit::singleline(&mut block_state.text)
                    .id(widget_id)
                    .font(FontId::new(font_size, font_family))
                    .text_color(colors.heading)
                    .frame(egui::Frame::NONE)
                    .margin(egui::vec2(0.0, 0.0))
                    .desired_width(ui.available_width())
                    .show(ui)
            };

            let response = &output.response;
            let buffer_snapshot = session
                .blocks
                .get(&block_ref)
                .map(|s| s.text.clone())
                .unwrap_or_default();

            if response.has_focus() {
                if session.active != Some(block_ref) {
                    session_switch_to_ui(
                        ui,
                        session,
                        block_ref,
                        PendingActivation {
                            cursor_char_index: None,
                            request_focus: false,
                        },
                        source,
                        edit_state,
                    );
                }
            } else if session.active.is_some_and(|a| a != block_ref)
                && (response.clicked()
                    || (response.hovered() && ui.input(|i| i.pointer.primary_pressed())))
            {
                let cursor_idx =
                    heading_click_cursor(ui, response, &buffer_snapshot, font_size, editor_font);
                session_switch_to_ui(
                    ui,
                    session,
                    block_ref,
                    PendingActivation {
                        cursor_char_index: cursor_idx,
                        request_focus: true,
                    },
                    source,
                    edit_state,
                );
                response.request_focus();
            }

            if let Some(activation) = session
                .blocks
                .get_mut(&block_ref)
                .and_then(|s| s.pending_activation.take())
            {
                if activation.request_focus {
                    response.request_focus();
                }
                if let Some(pos) = activation.cursor_char_index {
                    let ccursor = egui::text::CCursor::new(pos);
                    output
                        .state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(ccursor)));
                    output.state.store(ui.ctx(), widget_id);
                }
            }

            if response.changed() {
                if let Some(text) = session.blocks.get(&block_ref).map(|s| s.text.clone()) {
                    session.on_text_changed(block_ref, text);
                }
            }

            let ctx = ui.ctx().clone();
            let mut commit_heading = |block: BlockRef, state: &rendered_session::BlockEditState| {
                commit_session_block(&ctx, block, state, source, edit_state);
            };

            if session.active == Some(block_ref) && response.lost_focus() {
                session.close_active_ui(ui, CommitPolicy::SaveIfDirty, &mut commit_heading);
            }

            note_session_active_clicked(ui, block_ref, session, response);

            let has_focus = response.has_focus();
            let selection = if has_focus {
                output.cursor_range.map(|range| {
                    let primary = range.primary.index;
                    let secondary = range.secondary.index;
                    if primary < secondary {
                        (primary, secondary)
                    } else {
                        (secondary, primary)
                    }
                })
            } else {
                None
            };

            (has_focus, selection)
        })
        .inner;

    if fold_toggle {
        if folded {
            session.folded_headings.remove(&node.start_line);
        } else {
            session.folded_headings.insert(node.start_line);
        }
    }

    if has_focus {
        edit_state.set_focus(node_id, selection);
    }
    if bottom_margin > 0.0 {
        ui.add_space(bottom_margin);
    }
}

/// Collapse/expand chevrons for callout title rows (Unicode escapes avoid source encoding issues).
pub(super) const CALLOUT_ARROW_COLLAPSED: &str = "\u{25B6}"; // ▶
pub(super) const CALLOUT_ARROW_EXPANDED: &str = "\u{25BC}"; // ▼

/// Paint the callout background wash and left accent bar.
///
/// Uses the scroll/content rect for height so the fill does not bleed over
/// subsequent blocks when the outer horizontal layout claims extra vertical space.
pub(super) fn paint_callout_chrome(
    group_rect: egui::Rect,
    content_rect: egui::Rect,
    base_indent: f32,
    border_width: f32,
    border_color: Color32,
    bg_color: Color32,
    painter: &egui::Painter,
) {
    let paint_rect = if content_rect.is_positive() {
        egui::Rect::from_min_max(
            egui::pos2(group_rect.min.x + base_indent, content_rect.min.y),
            egui::pos2(group_rect.max.x, content_rect.max.y),
        )
    } else {
        egui::Rect::from_min_size(
            egui::pos2(group_rect.min.x + base_indent, group_rect.min.y),
            Vec2::new(group_rect.width() - base_indent, group_rect.height()),
        )
    };

    painter.rect_filled(paint_rect, 4.0, bg_color);

    let border_rect = egui::Rect::from_min_size(
        egui::pos2(group_rect.min.x + base_indent, paint_rect.min.y),
        Vec2::new(border_width, paint_rect.height()),
    );
    painter.rect_filled(border_rect, 2.0, border_color);
}

/// Get the color scheme for a callout type.
/// Returns (border_color, background_color, icon_color) for both dark and light themes.
pub(super) fn callout_colors(
    callout_type: CalloutType,
    is_dark: bool,
) -> (Color32, Color32, Color32) {
    // Background uses from_rgba_unmultiplied for correct subtle tinting.
    // Alpha ~25 out of 255 gives a gentle wash behind the content.
    match callout_type {
        CalloutType::Note => {
            if is_dark {
                (
                    Color32::from_rgb(56, 132, 244),                   // border
                    Color32::from_rgba_unmultiplied(56, 132, 244, 25), // bg
                    Color32::from_rgb(88, 166, 255),                   // icon/title
                )
            } else {
                (
                    Color32::from_rgb(9, 105, 218),
                    Color32::from_rgba_unmultiplied(9, 105, 218, 20),
                    Color32::from_rgb(9, 105, 218),
                )
            }
        }
        CalloutType::Tip => {
            if is_dark {
                (
                    Color32::from_rgb(63, 185, 80),
                    Color32::from_rgba_unmultiplied(63, 185, 80, 25),
                    Color32::from_rgb(63, 185, 80),
                )
            } else {
                (
                    Color32::from_rgb(26, 127, 55),
                    Color32::from_rgba_unmultiplied(26, 127, 55, 20),
                    Color32::from_rgb(26, 127, 55),
                )
            }
        }
        CalloutType::Warning => {
            if is_dark {
                (
                    Color32::from_rgb(210, 153, 34),
                    Color32::from_rgba_unmultiplied(210, 153, 34, 25),
                    Color32::from_rgb(210, 153, 34),
                )
            } else {
                (
                    Color32::from_rgb(154, 103, 0),
                    Color32::from_rgba_unmultiplied(154, 103, 0, 20),
                    Color32::from_rgb(154, 103, 0),
                )
            }
        }
        CalloutType::Caution => {
            if is_dark {
                (
                    Color32::from_rgb(218, 190, 36),
                    Color32::from_rgba_unmultiplied(218, 190, 36, 25),
                    Color32::from_rgb(218, 190, 36),
                )
            } else {
                (
                    Color32::from_rgb(155, 130, 10),
                    Color32::from_rgba_unmultiplied(155, 130, 10, 20),
                    Color32::from_rgb(155, 130, 10),
                )
            }
        }
        CalloutType::Important => {
            if is_dark {
                (
                    Color32::from_rgb(219, 97, 109),
                    Color32::from_rgba_unmultiplied(219, 97, 109, 25),
                    Color32::from_rgb(219, 97, 109),
                )
            } else {
                (
                    Color32::from_rgb(191, 57, 67),
                    Color32::from_rgba_unmultiplied(191, 57, 67, 20),
                    Color32::from_rgb(191, 57, 67),
                )
            }
        }
    }
}

/// Render a paragraph as an editable widget.
pub(super) fn render_paragraph(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    session: &mut RenderedEditSession,
    colors: &EditorColors,
    font_size: f32,
    editor_font: &EditorFont,
    indent_level: usize,
    paragraph_indent: ParagraphIndent,
) {
    // Check if paragraph contains any special inline elements (links, formatting, images)
    let has_inline_elements = node.children.iter().any(|c| {
        matches!(
            c.node_type,
            MarkdownNodeType::Link { .. }
                | MarkdownNodeType::Wikilink { .. }
                | MarkdownNodeType::Strong
                | MarkdownNodeType::Emphasis
                | MarkdownNodeType::Strikethrough
                | MarkdownNodeType::Code(_)
                | MarkdownNodeType::Image { .. }
        )
    });

    // Get font family for regular (non-styled) text
    let font_family = fonts::get_rendered_styled_font_family(false, false, editor_font);

    // Calculate CJK paragraph indentation (only for top-level paragraphs)
    let cjk_indent = if indent_level == 0 {
        paragraph_indent.to_pixels(font_size).unwrap_or(0.0)
    } else {
        0.0
    };

    if node_contains_math(node) {
        let cold_text = extract_paragraph_content(source, node.start_line, node.end_line);
        render_math_formatted_session(
            ui,
            BlockRef::FormattedParagraph {
                line: node.start_line,
                structural: false,
            },
            cold_text,
            node,
            source,
            edit_state,
            session,
            colors,
            font_size,
            editor_font,
            4.0 + indent_level as f32 * 20.0 + cjk_indent,
            false,
        );
        return;
    }

    if has_inline_elements {
        // Formatted paragraphs (non-structural): session-backed click-to-edit.
        let block_ref = BlockRef::FormattedParagraph {
            line: node.start_line,
            structural: false,
        };
        let cold_text = extract_paragraph_content(source, node.start_line, node.end_line);
        let node_id = edit_state.add_node(cold_text.clone(), node.start_line, node.end_line);
        ensure_formatted_block_initialized(session, block_ref, cold_text);

        let editing = session
            .blocks
            .get(&block_ref)
            .map(|s| s.formatted_editing)
            .unwrap_or(false);
        let base_indent = 4.0 + indent_level as f32 * 20.0;
        let available_width = ui.available_width();

        if editing {
            // Slash menu: keys are consumed before the TextEdit sees them.
            if quick_insert_handle_keys(ui, block_ref, session, source, edit_state) {
                return;
            }
            let (has_focus, selection) = ui
                .horizontal(|ui| {
                    ui.set_max_width(available_width);
                    ui.add_space(base_indent);
                    render_session_formatted_edit_text(
                        ui,
                        block_ref,
                        session,
                        source,
                        edit_state,
                        font_size,
                        font_family.clone(),
                        colors.text,
                        cjk_indent,
                        editor_font,
                        false,
                    )
                })
                .inner;
            if has_focus {
                edit_state.set_focus(node_id, selection);
            }
            let _ = quick_insert_show_popup(ui, block_ref, session, source, edit_state, font_size);
        } else {
            let raw_display = session
                .blocks
                .get(&block_ref)
                .map(|s| s.text.as_str())
                .unwrap_or("");
            let (display_response, layout_wrap_w) = ui
                .horizontal(|ui| {
                    ui.set_max_width(available_width);
                    ui.add_space(base_indent);

                    if cjk_indent > 0.0 {
                        ui.add_space(cjk_indent);
                    }
                    let wrap_w = ui.available_width();
                    (
                        show_formatted_block_galley_display(
                            ui,
                            raw_display,
                            font_size,
                            editor_font,
                            colors,
                            wrap_w,
                            source.as_str(),
                        ),
                        wrap_w,
                    )
                })
                .inner;

            let sense_id = block_ref.widget_id(ui).with("display_sense");
            let sense_response = ui.interact(display_response.rect, sense_id, egui::Sense::click());
            add_display_block_context_menu(&sense_response, raw_display, source.as_str());

            if sense_response.clicked() {
                let displayed_plaintext = node.text_content();
                enter_formatted_edit_on_display_click(
                    ui,
                    block_ref,
                    session,
                    source,
                    edit_state,
                    display_response.rect,
                    &displayed_plaintext,
                    font_size,
                    editor_font,
                    layout_wrap_w,
                );
            }
            if sense_response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
            }
        }
    } else {
        // Simple text-only paragraph — session-backed buffer.
        let text = node.text_content();
        let node_id = edit_state.add_node(text.clone(), node.start_line, node.end_line);
        let block_ref = BlockRef::Paragraph {
            line: node.start_line,
        };
        let source_text = extract_paragraph_content(source, node.start_line, node.end_line);

        let available_width = ui.available_width();
        let (has_focus, selection) = ui
            .horizontal(|ui| {
                ui.set_max_width(available_width);
                ui.add_space(4.0 + indent_level as f32 * 20.0);

                render_session_plain_text_block(
                    ui,
                    block_ref,
                    session,
                    source,
                    edit_state,
                    node.end_line,
                    source_text,
                    font_size,
                    font_family.clone(),
                    colors.text,
                    cjk_indent,
                    editor_font,
                    false,
                )
            })
            .inner;

        if has_focus {
            edit_state.set_focus(node_id, selection);
        }
    }
}

/// Render a code block as an editable widget with syntax highlighting and language selection.
///
/// This function detects mermaid code blocks and routes them to the specialized
/// mermaid rendering widget for diagram visualization.
pub(super) fn render_code_block(
    ui: &mut Ui,
    source: &mut String,
    edit_state: &mut EditState,
    colors: &EditorColors,
    font_size: f32,
    language: &str,
    literal: &str,
    node: &MarkdownNode,
) {
    // Base left indent to align with paragraphs and headers
    const BASE_INDENT: f32 = 4.0;

    // Check if this is a mermaid diagram block
    // Mermaid blocks get special rendering with diagram type detection
    if language.eq_ignore_ascii_case("mermaid") {
        render_mermaid_block(ui, source, edit_state, colors, font_size, literal, node);
        ui.add_space(PARAGRAPH_TRAILING_SPACE_Y);
        return;
    }

    // Determine if we're in dark mode based on the background color
    let dark_mode = colors.background.r() < 128;

    let tab_id = current_rendered_tab_id();
    let code_block_id = ui.id().with(("codeblock", node.start_line));
    let run_key = egui::Id::new(("mdoxide_code_run", tab_id, node.start_line));

    // Convert EditorColors to WidgetColors for the code block widget
    let widget_colors = WidgetColors {
        text: colors.text,
        heading: colors.heading,
        code_bg: colors.code_bg,
        list_marker: colors.list_marker,
        muted: colors.quote_text,
    };

    // Store the code block data in the per-tab RenderedTabRuntime
    let mut code_data = ui.memory_mut(|mem| {
        let rt = mem
            .data
            .get_temp_mut_or_default::<RenderedTabRuntime>(RenderedTabRuntime::id_for_tab(tab_id));
        rt.code_blocks
            .entry(node.start_line)
            .or_insert_with(|| CodeBlockData::new(literal, language))
            .clone()
    });

    // CRITICAL: Check if the source content has changed (e.g., edited in raw mode)
    // If so, update the cached data to match the current parsed content.
    // This fixes the bug where editing a code block in raw mode wouldn't update
    // the rendered view because the cached CodeBlockData was stale.
    if code_data.code != literal || code_data.language != language {
        code_data = CodeBlockData::new(literal, language);
    }

    // Add left indent and show code block widget.
    // Note: The EditableCodeBlock widget has its own internal horizontal scroll area
    // for the code content, so we don't need an outer scroll wrapper here.
    // We use ui.indent() to add the base indent while preserving proper layout.
    let output = ui
        .indent(code_block_id.with("indent"), |ui| {
            // Override indent amount (default is 18.0 which is too much)
            let saved_indent = ui.spacing().indent;
            ui.spacing_mut().indent = BASE_INDENT;

            let result = EditableCodeBlock::new(&mut code_data)
                .font_size(font_size)
                .dark_mode(dark_mode)
                .colors(widget_colors)
                .id(code_block_id)
                .tab_id(tab_id)
                .run_key(run_key)
                .show(ui);

            ui.spacing_mut().indent = saved_indent;
            result
        })
        .inner;

    // Update stored data
    ui.memory_mut(|mem| {
        let rt = mem
            .data
            .get_temp_mut_or_default::<RenderedTabRuntime>(RenderedTabRuntime::id_for_tab(tab_id));
        rt.code_blocks.insert(node.start_line, code_data);
    });

    ui.add_space(PARAGRAPH_TRAILING_SPACE_Y);

    // Handle changes
    if output.changed {
        let mut updated = false;
        rendered_commit_undo::record_source_commit(ui.ctx(), source, |source| {
            let before = source.clone();
            // Update the source with the new code and/or language
            update_code_block(
                source,
                node.start_line,
                node.end_line,
                &output.language,
                &output.code,
            );
            updated = *source != before;
        });

        if updated {
            // Mark that something was modified in edit state
            let node_id = edit_state.add_node(output.code.clone(), node.start_line, node.end_line);
            if let Some(editable) = edit_state.get_node_mut(node_id) {
                editable.modified = true;
            }

            debug!(
                "Code block at line {} modified (language: {})",
                node.start_line, output.language
            );
        }
    }

    // Handle "Insert as block" requests from the run output panel — append a
    // fenced ```output block right after the current code block.
    if let Some(body) = output.insert_output_below {
        let mut inserted = false;
        rendered_commit_undo::record_source_commit(ui.ctx(), source, |source| {
            let before = source.clone();
            insert_output_block_after(source, node.end_line, &body);
            inserted = *source != before;
        });
        if inserted {
            let node_id = edit_state.add_node(output.code.clone(), node.start_line, node.end_line);
            if let Some(editable) = edit_state.get_node_mut(node_id) {
                editable.modified = true;
            }
        }
    }
}

/// Render a mermaid diagram block with specialized visualization.
///
/// Mermaid blocks are detected by the `mermaid` language tag and rendered
/// with diagram type indicators and styled source view. This provides better
/// UX than treating them as regular code blocks.
///
/// # Features
/// - Automatic diagram type detection (flowchart, sequence, class, etc.)
/// - Visual indicator showing the diagram type
/// - Syntax-highlighted source code view
/// - Distinct styling to differentiate from regular code blocks
///
/// # Future Enhancements
/// - SVG rendering via kroki.io API integration
/// - Caching of rendered diagrams
/// - Real-time preview updates
pub(super) fn render_mermaid_block(
    ui: &mut Ui,
    _source: &mut String,
    _edit_state: &mut EditState,
    colors: &EditorColors,
    font_size: f32,
    literal: &str,
    node: &MarkdownNode,
) {
    // Base left indent to align with paragraphs and headers
    const BASE_INDENT: f32 = 4.0;

    // Determine if we're in dark mode based on the background color
    let dark_mode = colors.background.r() < 128;

    // Create a stable ID for this mermaid block using position info
    let tab_id = current_rendered_tab_id();
    let mermaid_block_id = ui.id().with(("mermaid_block", node.start_line));

    // Convert EditorColors to WidgetColors for the mermaid widget
    let widget_colors = WidgetColors {
        text: colors.text,
        heading: colors.heading,
        code_bg: colors.code_bg,
        list_marker: colors.list_marker,
        muted: colors.quote_text,
    };

    // Store the mermaid block data in the per-tab RenderedTabRuntime
    let mut mermaid_data = ui.memory_mut(|mem| {
        let rt = mem
            .data
            .get_temp_mut_or_default::<RenderedTabRuntime>(RenderedTabRuntime::id_for_tab(tab_id));
        rt.mermaid_blocks
            .entry(node.start_line)
            .or_insert_with(|| MermaidBlockData::new(literal))
            .clone()
    });

    // Check if the source content has changed (e.g., edited in raw mode)
    // If so, update the cached data to match the current parsed content while
    // preserving the last successfully rendered source (so a transient parse
    // failure during typing keeps the previous diagram visible).
    if mermaid_data.source != literal {
        let preserved_good = mermaid_data.last_good_source.clone();
        let preserved_err = mermaid_data.last_error.clone();
        mermaid_data = MermaidBlockData::new(literal);
        mermaid_data.last_good_source = preserved_good;
        mermaid_data.last_error = preserved_err;
    }

    // Add left indent and show mermaid block widget.
    // Note: The MermaidBlock widget has its own internal horizontal scroll area
    // for the diagram content, so we don't need an outer scroll wrapper here.
    let output = ui
        .indent(mermaid_block_id.with("indent"), |ui| {
            // Override indent amount (default is 18.0 which is too much)
            let saved_indent = ui.spacing().indent;
            ui.spacing_mut().indent = BASE_INDENT;

            let result = MermaidBlock::new(&mut mermaid_data)
                .font_size(font_size)
                .dark_mode(dark_mode)
                .colors(widget_colors)
                .id(mermaid_block_id)
                .show(ui);

            ui.spacing_mut().indent = saved_indent;
            result
        })
        .inner;

    // Update stored data
    ui.memory_mut(|mem| {
        let rt = mem
            .data
            .get_temp_mut_or_default::<RenderedTabRuntime>(RenderedTabRuntime::id_for_tab(tab_id));
        rt.mermaid_blocks.insert(node.start_line, mermaid_data);
    });

    // Log if changes were detected (for debugging)
    if output.changed {
        debug!(
            "Mermaid block at line {} detected change (type: {:?})",
            node.start_line, output.diagram_type
        );
    }
}

/// Render a block quote.
pub(super) fn render_blockquote(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    session: &mut RenderedEditSession,
    colors: &EditorColors,
    font_size: f32,
    editor_font: &EditorFont,
    indent_level: usize,
    paragraph_indent: ParagraphIndent,
    header_spacing: HeaderSpacing,
) {
    // Base left indent to align with paragraphs and headers
    const BASE_INDENT: f32 = 4.0;
    const BORDER_WIDTH: f32 = 4.0;
    const BORDER_GAP: f32 = 8.0;

    // Create a stable ID for this blockquote's scroll area
    let blockquote_id = ui.id().with(("blockquote", node.start_line));

    let available_width = ui.available_width();
    let group_response = ui.horizontal(|ui| {
        ui.set_max_width(available_width);
        ui.add_space(BASE_INDENT + BORDER_WIDTH + BORDER_GAP);

        // See issue #129: auto_shrink y must be true on horizontal-only scroll
        // areas so the perpendicular axis sizes to content height instead of
        // claiming all remaining viewport height (egui's `max(inner, content)`
        // rule for scroll_enabled=false / auto_shrink=false).
        egui::ScrollArea::horizontal()
            .id_salt(blockquote_id)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    for child in &node.children {
                        render_node(
                            ui,
                            child,
                            source,
                            edit_state,
                            session,
                            colors,
                            font_size,
                            editor_font,
                            indent_level + 1,
                            paragraph_indent,
                            header_spacing,
                        );
                    }
                });
            });
    });

    // Paint the quote border using the actual rendered content height
    let rect = group_response.response.rect;
    let border_rect = egui::Rect::from_min_size(
        egui::pos2(rect.min.x + BASE_INDENT, rect.min.y),
        Vec2::new(BORDER_WIDTH, rect.height()),
    );
    ui.painter()
        .rect_filled(border_rect, 0.0, colors.quote_border);
}

/// Render a callout (GitHub-style admonition) in non-structural mode.
pub(super) fn render_callout(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    session: &mut RenderedEditSession,
    colors: &EditorColors,
    font_size: f32,
    editor_font: &EditorFont,
    indent_level: usize,
    paragraph_indent: ParagraphIndent,
    header_spacing: HeaderSpacing,
    callout_type: CalloutType,
    custom_title: Option<&str>,
    default_collapsed: bool,
) {
    const BASE_INDENT: f32 = 4.0;
    const BORDER_WIDTH: f32 = 4.0;
    const BORDER_GAP: f32 = 8.0;

    let is_dark = colors.background.r() < 128;
    let (border_color, bg_color, title_color) = callout_colors(callout_type, is_dark);

    // Scope all child widget IDs under a unique ID to prevent collisions
    let scope_id = ("callout_render", node.start_line, node.end_line);

    let mut content_paint_rect = egui::Rect::NOTHING;
    let group_response = ui.push_id(scope_id, |ui| {
        let callout_id = ui.make_persistent_id("collapsed");
        let is_collapsed = ui.data_mut(|d| *d.get_persisted_mut_or(callout_id, default_collapsed));

        let title_text = custom_title.unwrap_or(callout_type.display_name());
        let icon = callout_type.icon();

        let available_width = ui.available_width();
        let inner = ui.horizontal(|ui| {
            ui.set_max_width(available_width);
            ui.add_space(BASE_INDENT + BORDER_WIDTH + BORDER_GAP);

            // See issue #129: auto_shrink y must be true so this horizontal
            // scroll area shrinks to fit its content vertically and does not
            // monopolise the viewport height (which would push the next block
            // off-screen).
            let scroll_out = egui::ScrollArea::horizontal()
                .id_salt("scroll")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        // Title row with icon and collapse toggle
                        let title_row = ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(icon)
                                    .color(title_color)
                                    .font(FontId::proportional(font_size)),
                            );

                            let arrow = if is_collapsed {
                                CALLOUT_ARROW_COLLAPSED
                            } else {
                                CALLOUT_ARROW_EXPANDED
                            };
                            ui.label(
                                RichText::new(arrow)
                                    .color(title_color)
                                    .font(FontId::proportional(font_size * 0.7)),
                            );

                            ui.label(
                                RichText::new(title_text)
                                    .color(title_color)
                                    .font(FontId::proportional(font_size))
                                    .strong(),
                            );
                        });

                        // Place a clickable rect over the title row for collapse toggle
                        let title_rect = title_row.response.rect;
                        let click_response = ui.allocate_rect(title_rect, egui::Sense::click());
                        if click_response.clicked() {
                            ui.data_mut(|d| {
                                let val = d.get_persisted_mut_or(callout_id, default_collapsed);
                                *val = !*val;
                            });
                        }
                        // Show pointer cursor on hover
                        if click_response.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }

                        if !is_collapsed {
                            ui.add_space(2.0);
                            for child in &node.children {
                                render_node(
                                    ui,
                                    child,
                                    source,
                                    edit_state,
                                    session,
                                    colors,
                                    font_size,
                                    editor_font,
                                    indent_level + 1,
                                    paragraph_indent,
                                    header_spacing,
                                );
                            }
                        }
                    });
                    ui.min_rect()
                });
            content_paint_rect = scroll_out.inner;
        });
        inner.response
    });

    paint_callout_chrome(
        group_response.response.rect,
        content_paint_rect,
        BASE_INDENT,
        BORDER_WIDTH,
        border_color,
        bg_color,
        ui.painter(),
    );
}

/// Render a list (ordered or unordered).
pub(super) fn render_list(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    session: &mut RenderedEditSession,
    colors: &EditorColors,
    font_size: f32,
    editor_font: &EditorFont,
    indent_level: usize,
    list_type: &ListType,
) {
    // Add small top margin for top-level lists to separate from preceding content
    // This helps ensure clicks on the first list item don't accidentally hit the element above
    if indent_level == 0 {
        ui.add_space(4.0);
    }

    let mut item_number = match list_type {
        ListType::Ordered { start, .. } => *start,
        ListType::Bullet => 0,
    };

    for (child_idx, child) in node.children.iter().enumerate() {
        // Handle both regular list items (Item) and task list items (TaskItem)
        // Note: In some markdown AST structures, task lists have TaskItem as direct
        // children of List, not wrapped in an Item node
        let should_render = matches!(
            &child.node_type,
            MarkdownNodeType::Item | MarkdownNodeType::TaskItem { .. }
        );

        if should_render {
            render_list_item(
                ui,
                child,
                source,
                edit_state,
                session,
                colors,
                font_size,
                editor_font,
                indent_level,
                list_type,
                item_number,
                child_idx,
            );
            item_number += 1;
        }
    }

    // Add small spacing after top-level lists
    if indent_level == 0 {
        ui.add_space(4.0);
    }
}

/// Extract the raw content text from a source line (removes list marker prefix).
pub(super) fn extract_list_item_content(source: &str, start_line: usize) -> String {
    let lines: Vec<&str> = source.lines().collect();
    if start_line > 0 && start_line <= lines.len() {
        let line = lines[start_line - 1];
        let (_, content) = extract_line_prefix(line);
        content.to_string()
    } else {
        String::new()
    }
}

/// Extract raw paragraph content from source lines.
pub(super) fn extract_paragraph_content(
    source: &str,
    start_line: usize,
    end_line: usize,
) -> String {
    let lines: Vec<&str> = source.lines().collect();
    if start_line > 0 && start_line <= lines.len() {
        let end = end_line.min(lines.len());
        let first_prefix = extract_line_prefix(lines[start_line - 1]).0;
        let marker = first_prefix.trim_start();
        let is_list = marker.starts_with("- ")
            || marker.starts_with("* ")
            || marker.starts_with("+ ")
            || marker
                .find(|ch: char| !ch.is_ascii_digit())
                .map(|index| {
                    index > 0
                        && (marker.as_bytes().get(index) == Some(&b'.')
                            || marker.as_bytes().get(index) == Some(&b')'))
                })
                .unwrap_or(false);
        let continuation_strip = if is_list && !first_prefix.contains('>') {
            first_prefix
                .chars()
                .take_while(|ch| ch.is_whitespace())
                .count()
                + 2
        } else {
            0
        };
        lines[(start_line - 1)..end]
            .iter()
            .enumerate()
            .map(|(index, line)| {
                if index == 0 {
                    extract_line_prefix(line).1.to_string()
                } else {
                    // Strip the list continuation indent so the edit session
                    // shows text, while update_source_range restores it.
                    let strip = if continuation_strip > 0 {
                        format!("{:width$}", "", width = continuation_strip)
                    } else {
                        String::new()
                    };
                    if !strip.is_empty() {
                        line.strip_prefix(&strip).unwrap_or(line).to_string()
                    } else {
                        line.to_string()
                    }
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        String::new()
    }
}

/// Render a single list item.
pub(super) fn render_list_item(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    session: &mut RenderedEditSession,
    colors: &EditorColors,
    font_size: f32,
    editor_font: &EditorFont,
    indent_level: usize,
    list_type: &ListType,
    item_number: u32,
    item_index: usize,
) {
    // Check if this node IS a TaskItem (direct child of List) or CONTAINS a TaskItem child
    let (is_task, task_checked) = if let MarkdownNodeType::TaskItem { checked } = &node.node_type {
        // The node itself is a TaskItem (task list structure)
        (true, *checked)
    } else {
        // Regular Item - check if it has a TaskItem child
        let task_child = node.children.iter().find_map(|c| {
            if let MarkdownNodeType::TaskItem { checked } = &c.node_type {
                Some(*checked)
            } else {
                None
            }
        });
        (task_child.is_some(), task_child.unwrap_or(false))
    };

    // Find the paragraph node (contains the list item content)
    // For TaskItem nodes, the Paragraph is a direct child
    // For Item nodes, the Paragraph is also a direct child (sibling of TaskItem marker)
    let para_node = node
        .children
        .iter()
        .find(|c| matches!(c.node_type, MarkdownNodeType::Paragraph));

    // Note: Verbose per-frame debug logging removed to fix CPU usage issues on Intel Macs.
    // The original [LIST_ITEM_DEBUG] statements were causing ~50,000 log lines per 22 seconds.

    // Collect nested lists to render separately
    let nested_lists: Vec<&MarkdownNode> = node
        .children
        .iter()
        .filter(|c| matches!(c.node_type, MarkdownNodeType::List { .. }))
        .collect();

    // Check if paragraph has inline formatting (bold, italic, images, line breaks, etc.)
    // LineBreak must be included here because single-line TextEdit cannot render newlines,
    // and would display them as replacement characters (â–¡). See GitHub issue #41.
    let has_inline_formatting = para_node
        .map(|p| {
            p.children.iter().any(|c| {
                matches!(
                    c.node_type,
                    MarkdownNodeType::Strong
                        | MarkdownNodeType::Emphasis
                        | MarkdownNodeType::Strikethrough
                        | MarkdownNodeType::Link { .. }
                        | MarkdownNodeType::Wikilink { .. }
                        | MarkdownNodeType::Code(_)
                        | MarkdownNodeType::Image { .. }
                        | MarkdownNodeType::LineBreak
                        | MarkdownNodeType::Math { .. }
                )
            })
        })
        .unwrap_or(false);

    // For simple text (no inline formatting), register editable node BEFORE the layout
    let simple_text_node_id = if !has_inline_formatting {
        if let Some(para) = para_node {
            let text = para.text_content();
            if !text.is_empty() {
                Some((
                    edit_state.add_node(text.clone(), para.start_line, para.end_line),
                    para.start_line,
                    para.end_line,
                ))
            } else {
                None
            }
        } else {
            let text: String = node
                .children
                .iter()
                .filter(|c| {
                    !matches!(
                        c.node_type,
                        MarkdownNodeType::List { .. } | MarkdownNodeType::TaskItem { .. }
                    )
                })
                .map(|c| c.text_content())
                .collect::<Vec<_>>()
                .join("");
            if !text.is_empty() {
                Some((
                    edit_state.add_node(text.clone(), node.start_line, node.end_line),
                    node.start_line,
                    node.end_line,
                ))
            } else {
                None
            }
        }
    } else {
        None
    };

    // Base indentation to align with content area + nested indent
    // Use 4.0 to match BASE_INDENT used by headings, paragraphs, code blocks, etc.
    let base_indent = 4.0;
    let nested_indent = indent_level as f32 * 20.0;
    let font_family = fonts::get_rendered_styled_font_family(false, false, editor_font);

    let available_width = ui.available_width();
    let focus_info: (bool, Option<(usize, usize)>, Option<usize>) =     ui.horizontal(|ui| {
        ui.set_max_width(available_width);

        // Total indentation: base + nested
        ui.add_space(base_indent + nested_indent);

        // Render list marker (bullet, number, or checkbox for tasks)
        if is_task {
            // Use egui Checkbox for task list items - now clickable!
            let mut checked = task_checked;
            let checkbox_response = ui.checkbox(&mut checked, "");

            // Handle checkbox click - toggle the source
            if checkbox_response.changed() {
                let mut toggled = false;
                rendered_commit_undo::record_source_commit(ui.ctx(), source, |source| {
                    if let Some(new_line) = source
                        .lines()
                        .nth(node.start_line.saturating_sub(1))
                        .and_then(|line| toggle_task_marker_in_line(line, task_checked))
                    {
                        let before = source.clone();
                        update_source_line(source, node.start_line, &new_line);
                        toggled = *source != before;
                    }
                });

                if toggled {
                    // Mark as modified
                    let node_id = edit_state.add_node(
                        para_node.map(|p| p.text_content()).unwrap_or_default(),
                        node.start_line,
                        node.end_line,
                    );
                    if let Some(editable) = edit_state.get_node_mut(node_id) {
                        editable.modified = true;
                    }
                }
            }
            ui.add_space(2.0);
        } else {
            let marker = match list_type {
                ListType::Bullet => {
                    if indent_level == 0 {
                        "\u{2022}" // bullet â€¢
                    } else {
                        "\u{25E6}" // white bullet â—¦
                    }
                }
                .to_string(),
                ListType::Ordered { delimiter, .. } => format!("{}{}", item_number, delimiter),
            };

            ui.label(
                RichText::new(&marker)
                    .color(colors.list_marker)
                    .font(FontId::new(font_size, font_family.clone())),
            );
            ui.add_space(4.0);
        }

        // Render item content
        if has_inline_formatting {
            if let Some(para) = para_node {
                if node_contains_math(para) {
                    let cold_text = extract_list_item_content(source, para.start_line);
                    render_math_formatted_session(
                        ui,
                        BlockRef::FormattedListItem {
                            line: para.start_line,
                            item: item_number,
                            structural: false,
                        },
                        cold_text,
                        para,
                        source,
                        edit_state,
                        session,
                        colors,
                        font_size,
                        editor_font,
                        0.0,
                        true,
                    );
                } else {
                    // Formatted list items (non-structural): session-backed click-to-edit.
                    let block_ref = BlockRef::FormattedListItem {
                        line: para.start_line,
                        item: item_number,
                        structural: false,
                    };
                    let cold_text = extract_list_item_content(source, para.start_line);
                    let node_id = edit_state.add_node(cold_text.clone(), para.start_line, para.end_line);
                    ensure_formatted_block_initialized(session, block_ref, cold_text);

                    let editing = session
                        .blocks
                        .get(&block_ref)
                        .map(|s| s.formatted_editing)
                        .unwrap_or(false);

                    if editing {
                        let (has_focus, selection) = render_session_formatted_edit_text(
                            ui,
                            block_ref,
                            session,
                            source,
                            edit_state,
                            font_size,
                            font_family.clone(),
                            colors.text,
                            0.0,
                            editor_font,
                            true,
                        );
                        if has_focus {
                            edit_state.set_focus(node_id, selection);
                        }
                    } else {
                        let raw_display = session
                            .blocks
                            .get(&block_ref)
                            .map(|s| s.text.as_str())
                            .unwrap_or("");
                        let layout_wrap_w = ui.available_width();
                        let display_response = show_formatted_block_galley_display(
                            ui,
                            raw_display,
                            font_size,
                            editor_font,
                            colors,
                            layout_wrap_w,
                            source.as_str(),
                        );

                        let sense_id = block_ref.widget_id(ui).with("display_sense");
                        let sense_response =
                            ui.interact(display_response.rect, sense_id, egui::Sense::click());
                        add_display_block_context_menu(
                            &sense_response,
                            raw_display,
                            source.as_str(),
                        );

                        if sense_response.clicked() {
                            let displayed_plaintext = para.text_content();
                            enter_formatted_edit_on_display_click(
                                ui,
                                block_ref,
                                session,
                                source,
                                edit_state,
                                display_response.rect,
                                &displayed_plaintext,
                                font_size,
                                editor_font,
                                layout_wrap_w,
                            );
                        }
                        if sense_response.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
                        }
                    }
                }
            }
        } else if let Some((node_id, start_line, end_line)) = simple_text_node_id {
            // Simple text — session-backed buffer
            let block_ref = BlockRef::ListItem {
                line: start_line,
                item: item_index as u32,
            };
            let cold_text = extract_list_item_content(source, start_line);
            let (has_focus, selection) = render_session_plain_text_block(
                ui,
                block_ref,
                session,
                source,
                edit_state,
                end_line,
                cold_text,
                font_size,
                font_family.clone(),
                colors.text,
                0.0,
                editor_font,
                true,
            );
            return (has_focus, selection, Some(node_id));
        } else {
            // Neither inline formatting path nor simple text path was taken.
            // This can happen with unusual list structures (e.g., list items containing
            // only nested lists, or empty list items). Use debug level since this fires
            // every frame and the fallback handles it gracefully.
            debug!(
                "List item at line {} has no paragraph: has_inline_formatting={}, simple_text_node_id={}, para_node={}, is_task={}",
                node.start_line,
                has_inline_formatting,
                simple_text_node_id.is_some(),
                para_node.is_some(),
                is_task
            );
            // Fallback: try to render any text content we can find
            let fallback_text = node.text_content();
            if !fallback_text.is_empty() {
                debug!(
                    "Fallback render for list item at line {} with text: '{}'",
                    node.start_line,
                    fallback_text.chars().take(50).collect::<String>()
                );
                ui.label(
                    RichText::new(&fallback_text)
                        .color(colors.text)
                        .font(FontId::new(font_size, font_family)),
                );
            }
        }
        (false, None, None)
    }).inner;

    // Track focus for list item
    if focus_info.0 {
        if let Some(node_id) = focus_info.2 {
            edit_state.set_focus(node_id, focus_info.1);
        }
    }

    // Render any nested lists with increased indentation
    for nested_list in nested_lists {
        if let MarkdownNodeType::List {
            list_type: nested_type,
            ..
        } = &nested_list.node_type
        {
            render_list(
                ui,
                nested_list,
                source,
                edit_state,
                session,
                colors,
                font_size,
                editor_font,
                indent_level + 1,
                nested_type,
            );
        }
    }
}

/// Render a thematic break (horizontal rule).
pub(super) fn render_thematic_break(ui: &mut Ui, colors: &EditorColors) {
    // Base left indent to align with paragraphs and headers
    const BASE_INDENT: f32 = 4.0;

    ui.add_space(4.0); // Vertical spacing above
    ui.horizontal(|ui| {
        ui.add_space(BASE_INDENT); // Horizontal indent
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 0.0, colors.hr);
    });
    ui.add_space(4.0); // Vertical spacing below
}

/// Render a table as an editable widget.
pub(super) fn render_table(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    session: &mut RenderedEditSession,
    colors: &EditorColors,
    font_size: f32,
    editor_font: &EditorFont,
) {
    // Base left indent to align with paragraphs and headers
    const BASE_INDENT: f32 = 4.0;

    // Create a unique ID for this table based on its position
    let table_id = ui.id().with("table").with(node.start_line);

    // Convert EditorColors to WidgetColors for the table widget
    let widget_colors = WidgetColors {
        text: colors.text,
        heading: colors.heading,
        code_bg: colors.code_bg,
        list_marker: colors.list_marker,
        muted: colors.quote_text,
    };

    // Store the table data in the per-tab RenderedTabRuntime
    let tab_id = current_rendered_tab_id();
    let mut table_data = ui.memory_mut(|mem| {
        let rt = mem
            .data
            .get_temp_mut_or_default::<RenderedTabRuntime>(RenderedTabRuntime::id_for_tab(tab_id));
        rt.tables
            .entry(node.start_line)
            .or_insert_with(|| TableData::from_node(node))
            .clone()
    });

    // Capture available width BEFORE any layout changes
    let table_avail_width = (ui.available_width() - BASE_INDENT).max(100.0);

    let output = EditableTable::new(&mut table_data)
        .font_size(font_size)
        .colors(widget_colors)
        .with_controls(true)
        .with_alignment_controls(true)
        .id(table_id)
        .source_line(node.start_line)
        .tab_id(tab_id)
        .max_width(table_avail_width)
        .editor_font(editor_font.clone())
        .show(ui);

    // Sync RenderedEditSession.active with cell focus so cross-block switches commit
    // the table (via the force-commit signal written by commit_session_block) and
    // intra-table movement stays in the table without firing per-cell commits.
    sync_table_cell_session_active(ui, node.start_line, session, source, edit_state, &output);

    // Update stored data if changed
    if output.changed {
        let ctx = ui.ctx().clone();
        let markdown = output.markdown.clone();
        rendered_commit_undo::record_source_commit(&ctx, source, |source| {
            update_table_in_source(source, node.start_line, node.end_line, &markdown);
        });

        // Update the stored table data
        ui.memory_mut(|mem| {
            let rt = mem.data.get_temp_mut_or_default::<RenderedTabRuntime>(
                RenderedTabRuntime::id_for_tab(tab_id),
            );
            rt.tables.insert(node.start_line, table_data);
        });

        // Mark that something was modified
        let node_id = edit_state.add_node(output.markdown.clone(), node.start_line, node.end_line);
        if let Some(editable) = edit_state.get_node_mut(node_id) {
            editable.modified = true;
        }

        debug!("Table at line {} modified", node.start_line);
    } else {
        // Still update stored data to keep cell edits
        ui.memory_mut(|mem| {
            let rt = mem.data.get_temp_mut_or_default::<RenderedTabRuntime>(
                RenderedTabRuntime::id_for_tab(tab_id),
            );
            rt.tables.insert(node.start_line, table_data);
        });
    }
}

/// Render a footnote definition: `[n] label` followed by its blocks.
#[allow(clippy::too_many_arguments)]
pub(super) fn render_footnote_definition(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    session: &mut RenderedEditSession,
    colors: &EditorColors,
    font_size: f32,
    editor_font: &EditorFont,
    name: &str,
    paragraph_indent: ParagraphIndent,
    header_spacing: HeaderSpacing,
) {
    let number = footnote_number(name);
    ui.horizontal(|ui| {
        let badge = if number > 0 {
            format!("[{number}]")
        } else {
            "[?]".to_string()
        };
        ui.label(
            RichText::new(badge)
                .size((font_size * 0.8).max(8.0))
                .color(colors.link)
                .strong(),
        );
        ui.label(
            RichText::new(name)
                .size((font_size * 0.8).max(8.0))
                .color(colors.quote_text),
        );
    });
    ui.indent(node.start_line, |ui| {
        for child in &node.children {
            render_node(
                ui,
                child,
                source,
                edit_state,
                session,
                colors,
                font_size,
                editor_font,
                1,
                paragraph_indent,
                header_spacing,
            );
        }
    });
    ui.add_space(PARAGRAPH_TRAILING_SPACE_Y);
}

/// Render a Pandoc description list (`term` / `: definition`).
#[allow(clippy::too_many_arguments)]
pub(super) fn render_description_list(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    session: &mut RenderedEditSession,
    colors: &EditorColors,
    font_size: f32,
    editor_font: &EditorFont,
    indent_level: usize,
    paragraph_indent: ParagraphIndent,
    header_spacing: HeaderSpacing,
) {
    for item in &node.children {
        for child in &item.children {
            match &child.node_type {
                MarkdownNodeType::DescriptionTerm => {
                    ui.horizontal_wrapped(|ui| {
                        for inline in &child.children {
                            render_inline_node(
                                ui,
                                inline,
                                source,
                                edit_state,
                                colors,
                                font_size,
                                editor_font,
                                TextStyle::new().with_bold(),
                            );
                        }
                    });
                }
                MarkdownNodeType::DescriptionDetails => {
                    ui.indent(child.start_line, |ui| {
                        for block in &child.children {
                            render_node(
                                ui,
                                block,
                                source,
                                edit_state,
                                session,
                                colors,
                                font_size,
                                editor_font,
                                indent_level + 1,
                                paragraph_indent,
                                header_spacing,
                            );
                        }
                    });
                }
                _ => {}
            }
        }
        ui.add_space(PARAGRAPH_TRAILING_SPACE_Y);
    }
}

/// Render front matter (YAML/TOML header).
#[allow(clippy::too_many_arguments)]
pub(super) fn render_aligned_div_block(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    session: &mut RenderedEditSession,
    colors: &EditorColors,
    font_size: f32,
    editor_font: &EditorFont,
    indent_level: usize,
    paragraph_indent: ParagraphIndent,
    header_spacing: HeaderSpacing,
    align: crate::markdown::parser::DivAlign,
) {
    use crate::markdown::parser::DivAlign;
    let egui_align = match align {
        DivAlign::Left => egui::Align::Min,
        DivAlign::Center => egui::Align::Center,
        DivAlign::Right => egui::Align::Max,
    };
    ui.with_layout(egui::Layout::top_down(egui_align), |ui| {
        ui.set_width(ui.available_width());
        for child in &node.children {
            render_node(
                ui,
                child,
                source,
                edit_state,
                session,
                colors,
                font_size,
                editor_font,
                indent_level + 1,
                paragraph_indent,
                header_spacing,
            );
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_details_block(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    session: &mut RenderedEditSession,
    colors: &EditorColors,
    font_size: f32,
    editor_font: &EditorFont,
    indent_level: usize,
    paragraph_indent: ParagraphIndent,
    header_spacing: HeaderSpacing,
    summary: &str,
    open: bool,
) {
    let id = ui.id().with(("details_block", node.start_line));
    egui::CollapsingHeader::new(
        RichText::new(summary)
            .color(colors.text)
            .font(FontId::proportional(font_size)),
    )
    .id_salt(id)
    .default_open(open)
    .show(ui, |ui| {
        for child in &node.children {
            render_node(
                ui,
                child,
                source,
                edit_state,
                session,
                colors,
                font_size,
                editor_font,
                indent_level + 1,
                paragraph_indent,
                header_spacing,
            );
        }
    });
}

pub(super) fn render_front_matter(
    ui: &mut Ui,
    colors: &EditorColors,
    font_size: f32,
    content: &str,
) {
    const BASE_INDENT: f32 = 4.0;

    let raw = content.trim();
    let raw = raw.strip_prefix("---").unwrap_or(raw);
    let raw = raw.strip_suffix("---").unwrap_or(raw).trim();

    let available_width = ui.available_width();
    ui.horizontal(|ui| {
        ui.set_max_width(available_width);
        ui.add_space(BASE_INDENT);

        egui::Frame::new()
            .fill(colors.code_bg)
            .inner_margin(8)
            .corner_radius(4)
            .show(ui, |ui| {
                ui.label(
                    RichText::new(t!("markdown.properties").to_string())
                        .color(colors.quote_text)
                        .font(FontId::proportional(font_size * 0.8))
                        .strong(),
                );
                ui.add_space(4.0);

                let parsed = serde_yaml::from_str::<serde_yaml::Value>(raw);
                match parsed {
                    Ok(serde_yaml::Value::Mapping(mapping)) if !mapping.is_empty() => {
                        for (key, value) in mapping {
                            ui.horizontal_wrapped(|ui| {
                                let key_text = match key {
                                    serde_yaml::Value::String(key) => key,
                                    other => yaml_scalar_text(&other),
                                };
                                ui.label(
                                    RichText::new(format!("{}:", key_text))
                                        .color(colors.quote_text)
                                        .font(FontId::proportional(font_size * 0.85)),
                                );
                                match value {
                                    serde_yaml::Value::Bool(flag) => {
                                        ui.label(
                                            RichText::new(if flag { "true" } else { "false" })
                                                .color(colors.link)
                                                .font(FontId::proportional(font_size * 0.85)),
                                        );
                                    }
                                    serde_yaml::Value::Sequence(items) => {
                                        for item in items {
                                            ui.label(
                                                RichText::new(yaml_scalar_text(&item))
                                                    .color(colors.code_text)
                                                    .font(FontId::proportional(font_size * 0.85))
                                                    .background_color(
                                                        colors.text.gamma_multiply(0.08),
                                                    ),
                                            );
                                        }
                                    }
                                    serde_yaml::Value::Null => {
                                        ui.label(
                                            RichText::new("—")
                                                .color(colors.quote_text)
                                                .font(FontId::proportional(font_size * 0.85)),
                                        );
                                    }
                                    other => {
                                        ui.label(
                                            RichText::new(yaml_scalar_text(&other))
                                                .color(colors.code_text)
                                                .font(FontId::proportional(font_size * 0.85)),
                                        );
                                    }
                                }
                            });
                        }
                    }
                    _ => {
                        // Not a mapping (or empty): keep the raw, read-only view.
                        ui.add(
                            TextEdit::multiline(&mut raw.to_string())
                                .code_editor()
                                .font(FontId::monospace(font_size * 0.9))
                                .text_color(colors.code_text)
                                .frame(egui::Frame::NONE)
                                .desired_width(ui.available_width())
                                .interactive(false),
                        );
                    }
                }
            });
    });
}

/// Render a YAML scalar compactly for the frontmatter properties card.
pub(super) fn yaml_scalar_text(value: &serde_yaml::Value) -> String {
    match value {
        serde_yaml::Value::String(text) => text.clone(),
        serde_yaml::Value::Number(number) => number.to_string(),
        serde_yaml::Value::Bool(flag) => flag.to_string(),
        serde_yaml::Value::Null => "—".to_string(),
        other => serde_yaml::to_string(other)
            .map(|text| text.trim().replace('\n', " "))
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_raw_text_strips_atx_markers() {
        assert_eq!(heading_raw_text("# Title $x^2$", 1), "Title $x^2$");
        assert_eq!(heading_raw_text("### Deep $$a+b$$", 1), "Deep $$a+b$$");
        assert_eq!(heading_raw_text("#NoSpace", 1), "#NoSpace");
    }

    #[test]
    fn heading_raw_text_preserves_setext_and_blockquote_content() {
        assert_eq!(heading_raw_text("Setext $x$\n---", 1), "Setext $x$");
        assert_eq!(heading_raw_text("> ## Quote $y$", 1), "Quote $y$");
        assert_eq!(heading_raw_text("", 3), "");
    }

    #[test]
    fn heading_math_node_detected() {
        let doc = crate::markdown::parser::parse_markdown("# Inline $x^2$ heading").unwrap();
        let heading = &doc.root.children[0];
        assert!(node_contains_math(heading));
        assert!(node_has_inline_math(heading));
    }
}
